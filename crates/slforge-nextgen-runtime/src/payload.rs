//! Damage payload, request, snapshot, commit and outcome types.
//!
//! This is the Rust mirror of the C# `SLForge.NextGen.Runtime.Events` damage
//! types. Handler execution order, staged/veto semantics and the commit protocol
//! are matched by `event.rs` and `pipeline.rs`; the observables documented in
//! `docs/nextgen/DECISIONS.md` (D-004..D-007, D-011) are the parity target.

use std::fmt;

use crate::event::{EventFault, HandlerInvocation};
use crate::revision::Revision;

/// Stable entity identity. Zero is the default/empty identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct EntityId(u64);

impl EntityId {
    /// The default/empty identity.
    pub const NONE: EntityId = EntityId(0);

    /// Wraps a raw opaque value.
    pub const fn new(value: u64) -> Self {
        EntityId(value)
    }

    /// The raw opaque value.
    pub const fn value(self) -> u64 {
        self.0
    }

    /// True when the identity is the default/empty identity.
    pub const fn is_none(self) -> bool {
        self.0 == 0
    }
}

impl fmt::Display for EntityId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Mutable working state for the pre-damage event.
///
/// A handler never receives the authoritative baseline directly: the dispatcher
/// gives each handler a private clone. Mutations are merged back only when the
/// handler returns normally. A veto via [`BeforeDamageArgs::cancel`] (or
/// `set_allowed(false)`) is sticky and the first non-empty reason wins.
#[derive(Debug, Clone)]
pub struct BeforeDamageArgs {
    damage_id: String,
    victim: EntityId,
    attacker: EntityId,
    original_amount: f64,
    amount: f64,
    damage_type: String,
    cancelled: bool,
    cancel_reason: Option<String>,
}

impl BeforeDamageArgs {
    /// Creates a proposal whose working amount starts equal to `original_amount`.
    pub fn new(
        damage_id: impl Into<String>,
        victim: EntityId,
        attacker: EntityId,
        original_amount: f64,
        damage_type: impl Into<String>,
    ) -> Self {
        BeforeDamageArgs {
            damage_id: damage_id.into(),
            victim,
            attacker,
            original_amount,
            amount: original_amount,
            damage_type: damage_type.into(),
            cancelled: false,
            cancel_reason: None,
        }
    }

    /// Correlation id shared with the post-event.
    pub fn damage_id(&self) -> &str {
        &self.damage_id
    }

    /// The victim.
    pub const fn victim(&self) -> EntityId {
        self.victim
    }

    /// The attacker.
    pub const fn attacker(&self) -> EntityId {
        self.attacker
    }

    /// The amount proposed before handlers ran.
    pub const fn original_amount(&self) -> f64 {
        self.original_amount
    }

    /// The current proposed amount. A handler may change it.
    pub const fn amount(&self) -> f64 {
        self.amount
    }

    /// Changes the proposed amount.
    pub fn set_amount(&mut self, amount: f64) {
        self.amount = amount;
    }

    /// The current damage type label.
    pub fn damage_type(&self) -> &str {
        &self.damage_type
    }

    /// Changes the damage type label.
    pub fn set_damage_type(&mut self, damage_type: impl Into<String>) {
        self.damage_type = damage_type.into();
    }

    /// True once any successful handler has committed a veto. Sticky.
    pub const fn is_cancelled(&self) -> bool {
        self.cancelled
    }

    /// The first non-empty cancel reason, if any.
    pub fn cancel_reason(&self) -> Option<&str> {
        self.cancel_reason.as_deref()
    }

    /// Canonical veto view: false means cancelled. Setting true never un-cancels.
    pub const fn is_allowed(&self) -> bool {
        !self.cancelled
    }

    /// Canonical veto setter. `false` calls [`BeforeDamageArgs::cancel`] with no
    /// reason; `true` never un-cancels.
    pub fn set_allowed(&mut self, allowed: bool) {
        if !allowed {
            self.cancel(None);
        }
    }

    /// Vetoes the proposed damage. Sticky; the first non-empty reason wins.
    pub fn cancel(&mut self, reason: Option<&str>) {
        self.cancelled = true;
        let Some(reason) = reason else {
            return;
        };
        if reason.is_empty() {
            return;
        }
        let has_reason = matches!(self.cancel_reason.as_deref(), Some(value) if !value.is_empty());
        if !has_reason {
            self.cancel_reason = Some(reason.to_owned());
        }
    }

    /// Merges a successfully completed staged copy into this baseline:
    /// copies amount and damage type and ORs cancellation. A veto already present
    /// on the baseline is never cleared; a staged non-empty reason fills an empty
    /// baseline reason without replacing an existing one.
    pub fn merge_from(&mut self, staged: &BeforeDamageArgs) {
        self.amount = staged.amount;
        self.damage_type = staged.damage_type.clone();
        if staged.cancelled {
            self.cancel(staged.cancel_reason.as_deref());
        }
    }
}

/// Immutable committed payload for the post-damage event. It has no mutators and
/// cannot cancel anything; the dispatcher passes a reference.
#[derive(Debug, Clone)]
pub struct AfterDamageArgs {
    damage_id: String,
    victim: EntityId,
    attacker: EntityId,
    original_amount: f64,
    applied_amount: f64,
    damage_type: String,
    victim_revision: u64,
    killed: bool,
}

impl AfterDamageArgs {
    /// Creates the immutable post snapshot from a successful commit.
    pub fn new(
        damage_id: impl Into<String>,
        victim: EntityId,
        attacker: EntityId,
        original_amount: f64,
        damage_type: impl Into<String>,
        commit: DamageCommit,
    ) -> Self {
        AfterDamageArgs {
            damage_id: damage_id.into(),
            victim,
            attacker,
            original_amount,
            applied_amount: commit.applied_amount,
            damage_type: damage_type.into(),
            victim_revision: commit.revision.value(),
            killed: commit.killed,
        }
    }

    /// Correlation id shared with the pre-event.
    pub fn damage_id(&self) -> &str {
        &self.damage_id
    }

    /// The victim.
    pub const fn victim(&self) -> EntityId {
        self.victim
    }

    /// The attacker.
    pub const fn attacker(&self) -> EntityId {
        self.attacker
    }

    /// The amount proposed before handlers ran.
    pub const fn original_amount(&self) -> f64 {
        self.original_amount
    }

    /// The amount actually committed.
    pub const fn applied_amount(&self) -> f64 {
        self.applied_amount
    }

    /// The damage type after pre-handlers.
    pub fn damage_type(&self) -> &str {
        &self.damage_type
    }

    /// The victim revision after the committed change.
    pub const fn victim_revision(&self) -> u64 {
        self.victim_revision
    }

    /// True when the committed damage killed the victim.
    pub const fn killed(&self) -> bool {
        self.killed
    }
}

/// A game-action request to damage one entity. Never mutated by the pipeline or
/// by plugins; the pipeline builds a detached [`BeforeDamageArgs`] from it.
#[derive(Debug, Clone)]
pub struct DamageRequest {
    /// Stable id for this action; generated when `None`.
    pub damage_id: Option<String>,
    /// Attacker, or [`EntityId::NONE`] for environmental damage.
    pub attacker: EntityId,
    /// Victim.
    pub victim: EntityId,
    /// Generation of the victim slot when the game action was produced.
    pub victim_generation: u64,
    /// Requested damage amount.
    pub amount: f64,
    /// Damage type/cause label.
    pub damage_type: String,
    /// Revision precondition; `None` means "the revision observed at admission".
    pub expected_revision: Option<Revision>,
    /// Round epoch the action belongs to; `None` means "any current round".
    pub expected_round_epoch: Option<u64>,
}

impl DamageRequest {
    /// Creates a request with `damage_type = "generic"` and no explicit
    /// revision/round preconditions.
    pub fn new(attacker: EntityId, victim: EntityId, victim_generation: u64, amount: f64) -> Self {
        DamageRequest {
            damage_id: None,
            attacker,
            victim,
            victim_generation,
            amount,
            damage_type: "generic".to_owned(),
            expected_revision: None,
            expected_round_epoch: None,
        }
    }
}

/// Immutable validation view of a damageable entity.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DamageSnapshot {
    /// Entity id.
    pub id: EntityId,
    /// Current slot generation.
    pub generation: u64,
    /// Current state revision.
    pub revision: Revision,
    /// Current health.
    pub health: f64,
    /// False once dead or despawned.
    pub alive: bool,
    /// Round epoch the entity currently belongs to.
    pub round_epoch: u64,
}

/// Commit request handed to the world. All fields are detached copies.
#[derive(Debug, Clone)]
pub struct DamageCommitRequest {
    /// Correlation id.
    pub damage_id: String,
    /// Attacker.
    pub attacker: EntityId,
    /// Victim.
    pub victim: EntityId,
    /// Generation the commit may apply to.
    pub victim_generation: u64,
    /// Revision the world must still observe when applying.
    pub expected_revision: Revision,
    /// Round epoch the commit may apply to.
    pub expected_round_epoch: Option<u64>,
    /// Final amount after pre-handlers.
    pub amount: f64,
    /// Final damage type after pre-handlers.
    pub damage_type: String,
}

/// Result of a successful world commit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DamageCommit {
    /// Victim revision after the applied change.
    pub revision: Revision,
    /// True when the damage killed the victim.
    pub killed: bool,
    /// Amount actually applied by the world (it may clamp, e.g. to remaining health).
    pub applied_amount: f64,
}

/// Immutable outcome of one damage action, returned for every terminal status.
#[derive(Debug, Clone)]
pub struct DamageOutcome {
    damage_id: String,
    attacker: EntityId,
    victim: EntityId,
    victim_generation: u64,
    original_amount: f64,
    applied_amount: f64,
    damage_type: String,
    expected_revision: Revision,
    revision: Revision,
    round_epoch: u64,
    killed: bool,
    committed: bool,
    was_cancelled: bool,
    cancel_reason: Option<String>,
    before_handlers: Vec<HandlerInvocation>,
    after_handlers: Vec<HandlerInvocation>,
    faults: Vec<EventFault>,
    post_dispatch_truncated: bool,
}

impl DamageOutcome {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        damage_id: String,
        attacker: EntityId,
        victim: EntityId,
        victim_generation: u64,
        original_amount: f64,
        applied_amount: f64,
        damage_type: String,
        expected_revision: Revision,
        revision: Revision,
        round_epoch: u64,
        killed: bool,
        committed: bool,
        was_cancelled: bool,
        cancel_reason: Option<String>,
        before_handlers: Vec<HandlerInvocation>,
        after_handlers: Vec<HandlerInvocation>,
        faults: Vec<EventFault>,
        post_dispatch_truncated: bool,
    ) -> Self {
        DamageOutcome {
            damage_id,
            attacker,
            victim,
            victim_generation,
            original_amount,
            applied_amount,
            damage_type,
            expected_revision,
            revision,
            round_epoch,
            killed,
            committed,
            was_cancelled,
            cancel_reason,
            before_handlers,
            after_handlers,
            faults,
            post_dispatch_truncated,
        }
    }

    /// Correlation id.
    pub fn damage_id(&self) -> &str {
        &self.damage_id
    }

    /// Attacker.
    pub const fn attacker(&self) -> EntityId {
        self.attacker
    }

    /// Victim.
    pub const fn victim(&self) -> EntityId {
        self.victim
    }

    /// Victim generation the action was validated against.
    pub const fn victim_generation(&self) -> u64 {
        self.victim_generation
    }

    /// Amount requested before pre-handlers.
    pub const fn original_amount(&self) -> f64 {
        self.original_amount
    }

    /// Amount applied by the world; zero when nothing was committed.
    pub const fn applied_amount(&self) -> f64 {
        self.applied_amount
    }

    /// Damage type after pre-handlers.
    pub fn damage_type(&self) -> &str {
        &self.damage_type
    }

    /// Revision the action was validated/committed against.
    pub const fn expected_revision(&self) -> Revision {
        self.expected_revision
    }

    /// Victim revision after the action (post-commit revision, or the observed
    /// revision when nothing was committed).
    pub const fn revision(&self) -> Revision {
        self.revision
    }

    /// Round epoch the action was validated against.
    pub const fn round_epoch(&self) -> u64 {
        self.round_epoch
    }

    /// True when the committed damage killed the victim.
    pub const fn killed(&self) -> bool {
        self.killed
    }

    /// True only when the world applied the damage.
    pub const fn committed(&self) -> bool {
        self.committed
    }

    /// True when a pre-handler cancelled the action.
    pub const fn was_cancelled(&self) -> bool {
        self.was_cancelled
    }

    /// First cancellation reason, if any.
    pub fn cancel_reason(&self) -> Option<&str> {
        self.cancel_reason.as_deref()
    }

    /// Pre-handlers invoked, in dispatch order.
    pub fn before_handlers(&self) -> &[HandlerInvocation] {
        &self.before_handlers
    }

    /// Post-handlers invoked, in dispatch order (empty unless committed).
    pub fn after_handlers(&self) -> &[HandlerInvocation] {
        &self.after_handlers
    }

    /// Isolated handler faults from both phases, in dispatch order.
    pub fn faults(&self) -> &[EventFault] {
        &self.faults
    }

    /// True only if the post dispatch was refused by the depth ceiling (C# parity
    /// field; the Rust bus has no reentrant dispatch path, so this is always false).
    pub const fn post_dispatch_truncated(&self) -> bool {
        self.post_dispatch_truncated
    }
}
