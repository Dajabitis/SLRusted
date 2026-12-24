//! The damage vertical slice: admission → BeforeDamage → validation → commit →
//! AfterDamage, mirroring the C# `SLForge.NextGen.Runtime.Events.DamagePipeline`.
//!
//! Differences from the C# runtime, all structural:
//! - Rust has no owner-thread guard in this mirror (`DamageRequest` is an ordinary
//!   value; the caller is responsible for calling from the owner thread).
//! - Rust handlers never receive the bus, so there is no reentrant dispatch path
//!   and no depth-limit failure to report. The bus still enforces its ceiling.
//! - Command idempotency is not in this pipeline in either language; it belongs to
//!   the command processor.

use crate::event::{
    AfterDispatch, BeforeDispatch, EventBus, EventFault, HandlerInvocation, MAX_DISPATCH_DEPTH,
};
use crate::payload::{
    AfterDamageArgs, BeforeDamageArgs, DamageCommit, DamageCommitRequest, DamageOutcome,
    DamageRequest, DamageSnapshot, EntityId,
};
use crate::result::{
    ErrorCode, OperationError, OperationOutcome, OperationResult, OperationStatus,
};
use crate::revision::Revision;

/// The authoritative damageable state.
///
/// `read` must not mutate. `try_apply_damage` is the single compare-and-apply
/// operation: it must apply the damage at most once, only when the entity still
/// exists at the request generation and round, is alive, and is still at
/// `expected_revision`; on success it advances the victim revision and returns the
/// post-commit revision. A failure must leave the world and revision untouched.
pub trait DamageWorld {
    /// Reads the current victim snapshot, or `None` when no live entity occupies the id.
    fn read(&self, id: EntityId) -> Option<DamageSnapshot>;

    /// Atomically checks generation, round epoch and revision, then applies the damage
    /// exactly once. Returns a typed result; it must not throw for stale/mismatch.
    fn try_apply_damage(&mut self, request: &DamageCommitRequest) -> OperationResult<DamageCommit>;
}

/// Why a damage action failed pre-commit invariant validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DamageInvariantFailure {
    /// All invariants hold.
    None,
    /// No live entity currently occupies the victim id.
    EntityNotFound,
    /// The victim slot has been reused; the request's generation is stale.
    StaleEntity,
    /// The victim is no longer alive.
    VictimDead,
    /// The request targets a round epoch that is no longer current.
    RoundExpired,
    /// The observed revision does not satisfy the revision precondition.
    RevisionMismatch,
    /// The final amount is NaN, infinite, negative or above the maximum.
    InvalidAmount,
    /// The final damage type is missing or too long.
    InvalidDamageType,
}

/// Result of pre-commit invariant validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DamageValidationResult {
    failure: DamageInvariantFailure,
    message: Option<String>,
}

impl DamageValidationResult {
    /// True when the action may be committed.
    pub const fn is_valid(&self) -> bool {
        matches!(self.failure, DamageInvariantFailure::None)
    }

    /// The failed invariant, or `None` when valid.
    pub const fn failure(&self) -> DamageInvariantFailure {
        self.failure
    }

    /// Human-readable explanation, `None` when valid.
    pub fn message(&self) -> Option<&str> {
        self.message.as_deref()
    }

    fn valid() -> Self {
        DamageValidationResult {
            failure: DamageInvariantFailure::None,
            message: None,
        }
    }

    fn invalid(failure: DamageInvariantFailure, message: impl Into<String>) -> Self {
        DamageValidationResult {
            failure,
            message: Some(message.into()),
        }
    }
}

/// Pre-commit invariant checks for the damage pipeline.
#[derive(Debug, Clone)]
pub struct DamageValidator {
    /// Inclusive upper bound for a single damage amount.
    pub max_damage_amount: f64,
    /// Inclusive maximum length of the damage type label.
    pub max_damage_type_length: usize,
}

impl Default for DamageValidator {
    fn default() -> Self {
        DamageValidator {
            max_damage_amount: 1_000_000.0,
            max_damage_type_length: 128,
        }
    }
}

impl DamageValidator {
    /// A validator with the default bounds (1,000,000 and 128).
    pub fn new() -> Self {
        Self::default()
    }

    /// Validates the final amount/type against a fresh victim snapshot.
    ///
    /// `effective_expected_revision` is the revision the commit targets: the
    /// request's explicit revision when present, otherwise the revision captured at
    /// admission (before pre-handlers ran), so a handler that mutates the world
    /// cannot slip a stale commit through. `effective_expected_round_epoch` is the
    /// pinned round epoch (request's explicit epoch, otherwise the admission epoch);
    /// a handler or concurrent actor that advances the round makes the commit stale.
    pub fn validate(
        &self,
        request: &DamageRequest,
        amount: f64,
        damage_type: &str,
        snapshot: Option<&DamageSnapshot>,
        effective_expected_revision: Revision,
        effective_expected_round_epoch: Option<u64>,
    ) -> DamageValidationResult {
        let Some(snapshot) = snapshot else {
            return DamageValidationResult::invalid(
                DamageInvariantFailure::EntityNotFound,
                format!("victim {} does not exist", request.victim),
            );
        };

        if snapshot.generation != request.victim_generation {
            return DamageValidationResult::invalid(
                DamageInvariantFailure::StaleEntity,
                format!(
                    "victim {} is at generation {}, but the action was produced for generation {}",
                    request.victim, snapshot.generation, request.victim_generation
                ),
            );
        }

        if !snapshot.alive {
            return DamageValidationResult::invalid(
                DamageInvariantFailure::VictimDead,
                format!(
                    "victim {} at generation {} is not alive",
                    request.victim, snapshot.generation
                ),
            );
        }

        let expected_round_epoch = effective_expected_round_epoch.or(request.expected_round_epoch);
        if let Some(epoch) = expected_round_epoch
            && snapshot.round_epoch != epoch
        {
            return DamageValidationResult::invalid(
                DamageInvariantFailure::RoundExpired,
                format!(
                    "victim {} is in round epoch {}, but the action targets round epoch {}",
                    request.victim, snapshot.round_epoch, epoch
                ),
            );
        }

        if snapshot.revision != effective_expected_revision {
            return DamageValidationResult::invalid(
                DamageInvariantFailure::RevisionMismatch,
                format!(
                    "victim {} is at revision {}, but revision {} was expected",
                    request.victim,
                    snapshot.revision.value(),
                    effective_expected_revision.value()
                ),
            );
        }

        // Finite, non-negative and bounded. Zero is a valid revisioned no-op commit.
        if !amount.is_finite() || amount < 0.0 || amount > self.max_damage_amount {
            return DamageValidationResult::invalid(
                DamageInvariantFailure::InvalidAmount,
                format!(
                    "damage amount {amount} must be a finite value in [0, {}]",
                    self.max_damage_amount
                ),
            );
        }

        // Length is measured in UTF-16 code units, matching C# `string.Length`
        // (the C# validator's bound), not in Unicode scalar values. A non-BMP
        // character therefore counts twice, exactly as it does in C#.
        if damage_type.trim().is_empty()
            || damage_type.encode_utf16().count() > self.max_damage_type_length
        {
            return DamageValidationResult::invalid(
                DamageInvariantFailure::InvalidDamageType,
                format!(
                    "damage type must be non-empty and at most {} characters",
                    self.max_damage_type_length
                ),
            );
        }

        DamageValidationResult::valid()
    }
}

/// Owns an event bus and a world and runs complete damage actions.
pub struct DamagePipeline<W: DamageWorld> {
    bus: EventBus,
    world: W,
    validator: DamageValidator,
    damage_counter: u64,
}

impl<W: DamageWorld> DamagePipeline<W> {
    /// Creates a pipeline with the default validator.
    pub fn new(bus: EventBus, world: W) -> Self {
        DamagePipeline {
            bus,
            world,
            validator: DamageValidator::new(),
            damage_counter: 0,
        }
    }

    /// Replaces the validator.
    pub fn with_validator(mut self, validator: DamageValidator) -> Self {
        self.validator = validator;
        self
    }

    /// The bus (subscribe handlers here before applying damage).
    pub fn bus(&self) -> &EventBus {
        &self.bus
    }

    /// The bus, mutably (to subscribe or revoke).
    pub fn bus_mut(&mut self) -> &mut EventBus {
        &mut self.bus
    }

    /// The world.
    pub fn world(&self) -> &W {
        &self.world
    }

    /// The world, mutably (for test setup/inspection).
    pub fn world_mut(&mut self) -> &mut W {
        &mut self.world
    }

    /// The validator.
    pub fn validator(&self) -> &DamageValidator {
        &self.validator
    }

    /// Runs one damage action through admission, pre-handlers, validation, commit
    /// and (only on success) post-handlers. See the module docs for the phase order.
    pub fn apply_damage(&mut self, request: &DamageRequest) -> OperationOutcome<DamageOutcome> {
        let damage_id = match request.damage_id.as_deref() {
            Some(id) if !id.trim().is_empty() => id.to_owned(),
            _ => {
                self.damage_counter += 1;
                format!("dmg-{:08}", self.damage_counter)
            }
        };
        let mut state = OutcomeState::new(request, damage_id, request.damage_type.clone());

        // 1. Admission read: consistency pre-check before any handler observes the action.
        let Some(admitted) = self.world.read(request.victim) else {
            state.expected_revision = request.expected_revision.unwrap_or(Revision::INITIAL);
            return reject(
                state,
                OperationStatus::NotFound,
                OperationError::new(
                    ErrorCode::EntityNotFound,
                    format!("victim {} does not exist", request.victim),
                )
                .with_detail("victim", request.victim.value().to_string()),
            );
        };

        state.revision = admitted.revision;
        state.expected_revision = request.expected_revision.unwrap_or(admitted.revision);
        state.round_epoch = admitted.round_epoch;
        // Pin the round so an action admitted in one round cannot commit after the
        // world advances; an explicit request epoch wins when present.
        state.expected_round_epoch = request.expected_round_epoch.or(Some(admitted.round_epoch));

        if admitted.generation != request.victim_generation {
            let error = OperationError::new(
                ErrorCode::StaleEntity,
                format!(
                    "victim {} is at generation {}, but the action was produced for generation {}",
                    request.victim, admitted.generation, request.victim_generation
                ),
            )
            .with_detail("expectedGeneration", request.victim_generation.to_string())
            .with_detail("actualGeneration", admitted.generation.to_string());
            return reject(state, OperationStatus::Stale, error);
        }

        if !admitted.alive {
            let error = OperationError::new(
                ErrorCode::Rejected,
                format!(
                    "victim {} at generation {} is not alive",
                    request.victim, admitted.generation
                ),
            )
            .with_detail("offendingInvariant", "VictimDead");
            return reject(state, OperationStatus::Rejected, error);
        }

        if let Some(epoch) = request.expected_round_epoch
            && admitted.round_epoch != epoch
        {
            let error = OperationError::new(
                ErrorCode::Expired,
                format!(
                    "victim {} is in round epoch {}, but the action targets round epoch {}",
                    request.victim, admitted.round_epoch, epoch
                ),
            )
            .with_detail("expectedRoundEpoch", epoch.to_string())
            .with_detail("actualRoundEpoch", admitted.round_epoch.to_string());
            return reject(state, OperationStatus::Stale, error);
        }

        if let Some(expected) = request.expected_revision
            && admitted.revision != expected
        {
            let error = OperationError::new(
                ErrorCode::RevisionMismatch,
                format!(
                    "victim {} is at revision {}, but revision {} was expected",
                    request.victim,
                    admitted.revision.value(),
                    expected.value()
                ),
            )
            .with_detail("expectedRevision", expected.value().to_string())
            .with_detail("actualRevision", admitted.revision.value().to_string());
            return reject(state, OperationStatus::RevisionMismatch, error);
        }

        // 2. BeforeDamage: detached working copy, deterministic order, isolated panics.
        let mut args = BeforeDamageArgs::new(
            state.damage_id.clone(),
            request.victim,
            request.attacker,
            request.amount,
            request.damage_type.clone(),
        );
        let BeforeDispatch {
            invocations,
            faults,
            depth_exceeded,
        } = self.bus.dispatch_before(&mut args);
        state.before = invocations;
        state.faults = faults;
        state.damage_type = args.damage_type().to_owned();

        if depth_exceeded {
            let error = OperationError::new(
                ErrorCode::CallbackDepthExceeded,
                format!(
                    "BeforeDamage dispatch for '{}' exceeded the reentrancy limit of {MAX_DISPATCH_DEPTH}; \
                     no handler ran and nothing was committed",
                    state.damage_id
                ),
            )
            .with_detail("maxDispatchDepth", MAX_DISPATCH_DEPTH.to_string());
            return reject(state, OperationStatus::CallbackDepthExceeded, error);
        }

        if args.is_cancelled() {
            state.was_cancelled = true;
            state.cancel_reason = args.cancel_reason().map(str::to_owned);
            // C# always emits this detail, using the empty string when no reason
            // was supplied; the Rust mirror must do the same for detail parity.
            let error = OperationError::new(
                ErrorCode::Cancelled,
                format!(
                    "damage action '{}' on victim {} was cancelled before commit",
                    state.damage_id, request.victim
                ),
            )
            .with_detail(
                "cancelReason",
                state.cancel_reason.clone().unwrap_or_default(),
            );
            return reject(state, OperationStatus::Cancelled, error);
        }

        // 3. Validate the final proposal against a fresh read. The world repeats the
        // authoritative checks atomically at commit.
        let current = self.world.read(request.victim);
        if let Some(snapshot) = &current {
            state.revision = snapshot.revision;
            state.round_epoch = snapshot.round_epoch;
        }

        let validation = self.validator.validate(
            request,
            args.amount(),
            args.damage_type(),
            current.as_ref(),
            state.expected_revision,
            state.expected_round_epoch,
        );
        if !validation.is_valid() {
            let failure = validation.failure();
            let error = error_for(
                failure,
                request,
                &state,
                validation.message(),
                current.as_ref(),
            );
            return reject(state, status_for(failure), error);
        }

        // 4. Commit exactly once. The world is the single authority for compare-and-apply.
        let commit_request = DamageCommitRequest {
            damage_id: state.damage_id.clone(),
            attacker: request.attacker,
            victim: request.victim,
            victim_generation: request.victim_generation,
            expected_revision: state.expected_revision,
            expected_round_epoch: state.expected_round_epoch,
            amount: args.amount(),
            damage_type: args.damage_type().to_owned(),
        };
        let commit_result = self.world.try_apply_damage(&commit_request);

        let committed_value = commit_result.value().copied();
        let Some(commit) = committed_value else {
            // No commit happened (or the world broke its contract by not returning a
            // value on success): no post event, revision not advanced by us.
            let status = if commit_result.is_applied() {
                OperationStatus::Rejected
            } else {
                commit_result.status()
            };
            let error = commit_result.error().cloned().unwrap_or_else(|| {
                OperationError::new(ErrorCode::Rejected, "the world rejected the commit")
            });
            state.committed = false;
            if let Some(snapshot) = &current {
                state.revision = snapshot.revision;
            }
            let damage_id = state.damage_id.clone();
            let outcome = state.freeze();
            return OperationOutcome::failure(
                status,
                error.with_detail("damageId", damage_id),
                Some(outcome),
            );
        };

        state.committed = true;
        state.killed = commit.killed;
        state.applied_amount = commit.applied_amount;
        state.revision = commit.revision;

        // 5. AfterDamage: exactly once, after commit, from an immutable post snapshot.
        let after_args = AfterDamageArgs::new(
            state.damage_id.clone(),
            request.victim,
            request.attacker,
            args.original_amount(),
            commit.applied_amount,
            args.damage_type().to_owned(),
            commit.revision.value(),
            commit.killed,
        );
        let AfterDispatch {
            invocations,
            faults,
            depth_exceeded,
        } = self.bus.dispatch_after(&after_args);
        state.after = invocations;
        let before_faults = std::mem::take(&mut state.faults);
        state.faults = combine(before_faults, faults);
        state.post_dispatch_truncated = depth_exceeded;

        OperationOutcome::success(state.freeze())
    }
}

fn reject(
    state: OutcomeState,
    status: OperationStatus,
    error: OperationError,
) -> OperationOutcome<DamageOutcome> {
    let error = error.with_detail("damageId", state.damage_id.clone());
    let outcome = state.freeze();
    OperationOutcome::failure(status, error, Some(outcome))
}

fn status_for(failure: DamageInvariantFailure) -> OperationStatus {
    match failure {
        DamageInvariantFailure::EntityNotFound => OperationStatus::NotFound,
        DamageInvariantFailure::StaleEntity | DamageInvariantFailure::RoundExpired => {
            OperationStatus::Stale
        }
        DamageInvariantFailure::RevisionMismatch => OperationStatus::RevisionMismatch,
        DamageInvariantFailure::InvalidAmount | DamageInvariantFailure::InvalidDamageType => {
            OperationStatus::ValidationFailed
        }
        // VictimDead observed after admission (for example a pre-handler killed the victim).
        _ => OperationStatus::Rejected,
    }
}

fn error_for(
    failure: DamageInvariantFailure,
    request: &DamageRequest,
    state: &OutcomeState,
    message: Option<&str>,
    current: Option<&DamageSnapshot>,
) -> OperationError {
    let text = message
        .map(str::to_owned)
        .unwrap_or_else(|| format!("damage validation failed: {failure:?}"));
    match failure {
        DamageInvariantFailure::RevisionMismatch => {
            OperationError::new(ErrorCode::RevisionMismatch, text)
                .with_detail(
                    "expectedRevision",
                    state.expected_revision.value().to_string(),
                )
                .with_detail(
                    "actualRevision",
                    current
                        .map_or(state.revision.value(), |s| s.revision.value())
                        .to_string(),
                )
        }
        DamageInvariantFailure::EntityNotFound => {
            OperationError::new(ErrorCode::EntityNotFound, text)
                .with_detail("victim", request.victim.value().to_string())
        }
        DamageInvariantFailure::StaleEntity => OperationError::new(ErrorCode::StaleEntity, text)
            .with_detail("expectedGeneration", request.victim_generation.to_string())
            .with_detail(
                "actualGeneration",
                current.map_or(0, |s| s.generation).to_string(),
            ),
        DamageInvariantFailure::RoundExpired => OperationError::new(ErrorCode::Expired, text)
            .with_detail(
                "expectedRoundEpoch",
                state.expected_round_epoch.unwrap_or(0).to_string(),
            )
            .with_detail(
                "actualRoundEpoch",
                current.map_or(0, |s| s.round_epoch).to_string(),
            ),
        DamageInvariantFailure::VictimDead => OperationError::new(ErrorCode::Rejected, text)
            .with_detail("offendingInvariant", "VictimDead"),
        _ => OperationError::new(ErrorCode::ValidationFailed, text)
            .with_detail("offendingInvariant", format!("{failure:?}")),
    }
}

fn combine(first: Vec<EventFault>, second: Vec<EventFault>) -> Vec<EventFault> {
    if first.is_empty() {
        return second;
    }
    if second.is_empty() {
        return first;
    }
    let mut combined = Vec::with_capacity(first.len() + second.len());
    combined.extend(first);
    combined.extend(second);
    combined
}

/// Mutable accumulator used to build the immutable outcome on every exit path.
struct OutcomeState {
    damage_id: String,
    damage_type: String,
    applied_amount: f64,
    expected_revision: Revision,
    revision: Revision,
    round_epoch: u64,
    expected_round_epoch: Option<u64>,
    killed: bool,
    committed: bool,
    was_cancelled: bool,
    cancel_reason: Option<String>,
    before: Vec<HandlerInvocation>,
    after: Vec<HandlerInvocation>,
    faults: Vec<EventFault>,
    post_dispatch_truncated: bool,
    // Kept last so the immutable outcome can be built from the request fields.
    request: DamageRequest,
}

impl OutcomeState {
    fn new(request: &DamageRequest, damage_id: String, damage_type: String) -> Self {
        OutcomeState {
            damage_id,
            damage_type,
            applied_amount: 0.0,
            expected_revision: request.expected_revision.unwrap_or(Revision::INITIAL),
            revision: Revision::INITIAL,
            round_epoch: 0,
            expected_round_epoch: None,
            killed: false,
            committed: false,
            was_cancelled: false,
            cancel_reason: None,
            before: Vec::new(),
            after: Vec::new(),
            faults: Vec::new(),
            post_dispatch_truncated: false,
            request: request.clone(),
        }
    }

    fn freeze(self) -> DamageOutcome {
        DamageOutcome::new(
            self.damage_id,
            self.request.attacker,
            self.request.victim,
            self.request.victim_generation,
            self.request.amount,
            self.applied_amount,
            self.damage_type,
            self.expected_revision,
            self.revision,
            self.round_epoch,
            self.killed,
            self.committed,
            self.was_cancelled,
            self.cancel_reason,
            self.before,
            self.after,
            self.faults,
            self.post_dispatch_truncated,
        )
    }
}
