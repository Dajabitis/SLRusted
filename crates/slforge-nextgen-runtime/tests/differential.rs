//! Language-neutral differential fixture runner for the Rust damage-pipeline mirror.
//!
//! The fixtures live in `tools/slforge-nextgen/differential/fixtures` and are
//! shared with the C# counterpart test. See
//! `tools/slforge-nextgen/differential/README.md` for the format, the standard
//! fake-world contract and the documented C#/Rust parity boundary (owner thread,
//! reentrancy and other structural differences are intentionally not here).
//!
//! This test is std-only, matching the crate constraint. No builds or tests were
//! run while these files were authored; the expectations are derived from the
//! two implementations by inspection.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use slforge_nextgen_contracts::EventKind;
use slforge_nextgen_runtime::{
    AfterDamageArgs, BeforeDamageArgs, DamageCommit, DamageCommitRequest, DamageOutcome,
    DamagePipeline, DamageRequest, DamageSnapshot, DamageWorld, EntityId, ErrorCode, EventBus,
    EventFault, EventOwner, HandlerInvocation, HandlerOutcome, OperationError, OperationOutcome,
    OperationResult, OperationStatus, Revision, RevisionPrecondition, SubscriptionId,
};

/// Every fixture that must exist. Adding a fixture means adding it here too so a
/// silently missing file cannot make the suite pass with less coverage.
const EXPECTED_FIXTURES: [&str; 26] = [
    "after-panic-commit-stands",
    "applied-basic",
    "commit-rejects-revision",
    "dead-victim-admission",
    "generation-commit-mismatch",
    "invalid-amount",
    "kill-clamp",
    "lifecycle-revocation",
    "missing-victim",
    "no-post-after-cancel",
    "no-post-after-failed-commit",
    "no-post-on-validation-failure",
    "post-fields-after-pre-adjust",
    "post-fields-explicit-pins",
    "post-fields-kill-clamp",
    "pre-adjust-post-observe",
    "pre-cancel-no-reason",
    "pre-cancel-sticky",
    "pre-cancel-then-panic-rollback",
    "pre-panic-rollback",
    "revision-mismatch-explicit",
    "round-pinning",
    "stale-generation-admission",
    "unicode-type-boundary-ok",
    "unicode-type-too-long",
    "zero-amount",
];

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("tools")
        .join("slforge-nextgen")
        .join("differential")
        .join("fixtures")
}

#[test]
fn all_differential_fixtures_match() {
    // The catalog's numeric identity conversion is separate from the dedicated
    // native AfterDamagePostV1 callback; the payload does not encode EventKind.
    assert_eq!(std::mem::size_of::<EventKind>(), 4);
    let mut allocations = BTreeMap::new();
    for descriptor in slforge_nextgen_contracts::events() {
        if let Some(kind) = descriptor.event_kind {
            assert!(allocations.insert(kind.as_u32(), descriptor).is_none());
        }
    }
    assert_eq!(allocations.len(), 78);
    assert_eq!(EventKind::ALL.len(), 78);
    for (index, kind) in EventKind::ALL.into_iter().enumerate() {
        let id = kind.as_u32();
        assert_eq!(id, index as u32 + 1);
        assert_eq!(EventKind::from_u32(id), Some(kind));
        let descriptor = allocations.get(&id).expect("kind allocated exactly once");
        assert_eq!(descriptor.event_kind, Some(kind));
        assert_eq!(
            slforge_nextgen_contracts::get(kind).map(|event| event.id),
            Some(descriptor.id)
        );
    }
    assert_eq!(EventKind::AfterDamage.as_u32(), 78);
    let post_kind = EventKind::from_u32(78).expect("additive post kind");
    assert_eq!(post_kind, EventKind::AfterDamage);
    let post = slforge_nextgen_contracts::get(post_kind).expect("post descriptor");
    assert_eq!(post.id, "SLF3.PLAYER.DAMAGE.POST");
    assert_eq!(post.route, Some("AfterDamage"));
    assert_eq!(post.payload_type, "AfterDamageArgs");
    assert!(!post.cancellable);
    assert!(post.implemented);
    assert_eq!(EventKind::from_u32(0), None);
    assert_eq!(EventKind::from_u32(79), None);

    let dir = fixtures_dir();
    let mut names: Vec<String> = fs::read_dir(&dir)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", dir.display()))
        .map(|entry| entry.expect("fixture directory entry").path())
        .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("fixture"))
        .map(|path| {
            path.file_stem()
                .and_then(|stem| stem.to_str())
                .expect("fixture file stem")
                .to_owned()
        })
        .collect();
    names.sort();

    for expected in EXPECTED_FIXTURES {
        assert!(
            names.iter().any(|name| name == expected),
            "missing differential fixture '{expected}'"
        );
    }

    for name in names {
        run_fixture(&dir.join(format!("{name}.fixture")));
    }
}

/// R5 guard: the revision precondition's mismatch error must carry the same
/// detail keys as C# `OperationError.RevisionMismatch`. This is also exercised
/// indirectly by the fixtures, but the standalone check survives fixture edits.
#[test]
fn revision_precondition_reports_expected_and_actual_details() {
    let error = RevisionPrecondition::Exact(Revision::new(1))
        .check(Revision::new(3))
        .expect("revision 1 must not match revision 3");
    assert_eq!(error.code(), ErrorCode::RevisionMismatch);
    assert_eq!(error.detail("expectedRevision"), Some("1"));
    assert_eq!(error.detail("actualRevision"), Some("3"));
    assert!(
        RevisionPrecondition::Exact(Revision::new(3))
            .check(Revision::new(3))
            .is_none()
    );
}

/// D5 guard: C# defines `IsSuccess` as "the error is null". The Rust mirror now
/// uses the same definition for both result shapes instead of testing the status
/// token, so a future change cannot silently diverge.
#[test]
fn success_predicate_matches_csharp_error_is_null_rule() {
    let applied: OperationOutcome<u32> = OperationOutcome::success(1);
    assert!(applied.is_success());
    assert!(applied.error().is_none());

    let cancelled: OperationOutcome<u32> = OperationOutcome::failure(
        OperationStatus::Cancelled,
        OperationError::new(ErrorCode::Cancelled, "cancelled"),
        None,
    );
    assert!(!cancelled.is_success());
    assert!(cancelled.error().is_some());

    let commit = OperationResult::applied(1u32);
    assert!(commit.is_success());
    assert!(commit.error().is_none());

    let rejected: OperationResult<u32> = OperationResult::failed(
        OperationStatus::Rejected,
        OperationError::new(ErrorCode::Rejected, "rejected"),
    );
    assert!(!rejected.is_success());
    assert!(!rejected.is_applied());
    assert!(rejected.error().is_some());
}

// ---------------------------------------------------------------------------
// Fixture parsing
// ---------------------------------------------------------------------------

#[derive(Debug)]
struct Fixture {
    sections: BTreeMap<String, BTreeMap<String, String>>,
    handlers: BTreeMap<u32, HandlerSpec>,
}

#[derive(Debug)]
struct HandlerSpec {
    kind: String,
    plugin_id: String,
    generation: u64,
    priority: i32,
    name: Option<String>,
    actions: String,
}

impl Fixture {
    fn parse(path: &Path) -> Self {
        let text = fs::read_to_string(path)
            .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
        let mut sections: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        let mut handlers: BTreeMap<u32, HandlerSpec> = BTreeMap::new();
        let mut current = String::new();

        for (line_number, raw) in text.lines().enumerate() {
            // Tolerate a UTF-8 BOM so a BOM-prefixed comment cannot be mistaken
            // for a malformed `key = value` line (the grammar still says UTF-8
            // without BOM; this only makes the runner forgiving).
            let line = raw.trim_start_matches('\u{feff}').trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(name) = line
                .strip_prefix('[')
                .and_then(|rest| rest.strip_suffix(']'))
            {
                current = name.trim().to_owned();
                sections.entry(current.clone()).or_default();
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                panic!(
                    "{}:{}: expected key = value, got {line:?}",
                    path.display(),
                    line_number + 1
                );
            };
            let key = key.trim();
            let value = value.trim();
            assert!(
                !current.is_empty(),
                "{}:{}: entry before any [section]",
                path.display(),
                line_number + 1
            );
            if current == "handlers" {
                let index: u32 = key.parse().unwrap_or_else(|_| {
                    panic!(
                        "{}:{}: handler key must be a 1-based index, got {key:?}",
                        path.display(),
                        line_number + 1
                    )
                });
                handlers.insert(index, parse_handler_spec(value));
            } else {
                sections
                    .entry(current.clone())
                    .or_default()
                    .insert(key.to_owned(), value.to_owned());
            }
        }

        Fixture { sections, handlers }
    }

    fn section(&self, name: &str) -> BTreeMap<String, String> {
        self.sections.get(name).cloned().unwrap_or_default()
    }
}

fn parse_handler_spec(value: &str) -> HandlerSpec {
    let parts: Vec<&str> = value.split('|').map(str::trim).collect();
    assert_eq!(
        parts.len(),
        6,
        "handler spec must be: kind | plugin | generation | priority | name | actions; got {value:?}"
    );
    HandlerSpec {
        kind: parts[0].to_owned(),
        plugin_id: parts[1].to_owned(),
        generation: parts[2].parse().expect("handler generation"),
        priority: parts[3].parse().expect("handler priority"),
        name: if parts[4].is_empty() {
            None
        } else {
            Some(parts[4].to_owned())
        },
        actions: parts[5].to_owned(),
    }
}

#[derive(Debug, Clone)]
enum Action {
    Noop,
    SetAmount(f64),
    SetType(String),
    Cancel(Option<String>),
    Allow,
    Deny,
    Panic,
    AdvanceRound,
    AdvanceGeneration,
    BumpRevision,
    KillVictim,
    Capture,
}

fn parse_actions(spec: &str) -> Vec<Action> {
    let spec = spec.trim();
    if spec.is_empty() || spec == "none" {
        return Vec::new();
    }
    spec.split(';')
        .map(|raw| {
            let token = raw.trim();
            if let Some(rest) = token.strip_prefix("setAmount:") {
                Action::SetAmount(
                    rest.trim()
                        .parse()
                        .unwrap_or_else(|_| panic!("bad setAmount action {token:?}")),
                )
            } else if let Some(rest) = token.strip_prefix("setType:") {
                Action::SetType(rest.to_owned())
            } else if token == "cancel" {
                Action::Cancel(None)
            } else if let Some(rest) = token.strip_prefix("cancel:") {
                Action::Cancel(Some(rest.to_owned()))
            } else {
                match token {
                    "none" => Action::Noop,
                    "allow" => Action::Allow,
                    "deny" => Action::Deny,
                    "panic" => Action::Panic,
                    "advanceRound" => Action::AdvanceRound,
                    "advanceGeneration" => Action::AdvanceGeneration,
                    "bumpRevision" => Action::BumpRevision,
                    "killVictim" => Action::KillVictim,
                    "capture" => Action::Capture,
                    other => panic!("unknown handler action {other:?}"),
                }
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Standard fake world (mirrors the C# FakeDamageWorld contract in the README)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hook {
    None,
    BumpRevision,
    AdvanceRound,
    AdvanceGeneration,
    KillVictim,
}

/// Snapshot of the immutable AfterDamage payload taken by a `capture` handler
/// action. Both harnesses record the same fields; these become the canonical
/// `post.*` observables.
#[derive(Debug, Clone)]
struct PostSnapshot {
    damage_id: String,
    victim: u64,
    attacker: u64,
    original_amount: f64,
    applied_amount: f64,
    damage_type: String,
    victim_revision: u64,
    killed: bool,
}

impl PostSnapshot {
    fn from_args(args: &AfterDamageArgs) -> Self {
        PostSnapshot {
            damage_id: args.damage_id().to_owned(),
            victim: args.victim().value(),
            attacker: args.attacker().value(),
            original_amount: args.original_amount(),
            applied_amount: args.applied_amount(),
            damage_type: args.damage_type().to_owned(),
            victim_revision: args.victim_revision(),
            killed: args.killed(),
        }
    }
}

/// Shared post-event capture state for one fixture run.
#[derive(Default)]
struct PostCapture {
    count: u64,
    last: Option<PostSnapshot>,
}

#[derive(Debug)]
struct WorldState {
    exists: bool,
    victim: EntityId,
    generation: u64,
    revision: Revision,
    health: f64,
    alive: bool,
    round_epoch: u64,
    read_calls: u64,
    apply_calls: u64,
    committed_count: u64,
    hook: Hook,
}

#[derive(Clone)]
struct SharedWorld(Arc<Mutex<WorldState>>);

impl DamageWorld for SharedWorld {
    fn read(&self, id: EntityId) -> Option<DamageSnapshot> {
        let mut state = self.0.lock().expect("world lock");
        state.read_calls += 1;
        if state.exists && state.victim == id {
            Some(DamageSnapshot {
                id,
                generation: state.generation,
                revision: state.revision,
                health: state.health,
                alive: state.alive,
                round_epoch: state.round_epoch,
            })
        } else {
            None
        }
    }

    fn try_apply_damage(&mut self, request: &DamageCommitRequest) -> OperationResult<DamageCommit> {
        let mut state = self.0.lock().expect("world lock");
        state.apply_calls += 1;

        // Simulate another actor that acts between validation and commit.
        match state.hook {
            Hook::BumpRevision => state.revision = state.revision.next(),
            Hook::AdvanceRound => state.round_epoch += 1,
            Hook::AdvanceGeneration => state.generation += 1,
            Hook::KillVictim => state.alive = false,
            Hook::None => {}
        }

        if !state.exists || state.victim != request.victim {
            return OperationResult::failed(
                OperationStatus::NotFound,
                OperationError::new(ErrorCode::EntityNotFound, "the victim does not exist"),
            );
        }
        if state.generation != request.victim_generation {
            return OperationResult::failed(
                OperationStatus::Stale,
                OperationError::new(ErrorCode::StaleEntity, "the victim generation is stale"),
            );
        }
        if let Some(expected_round) = request.expected_round_epoch
            && state.round_epoch != expected_round
        {
            return OperationResult::failed(
                OperationStatus::Stale,
                OperationError::new(ErrorCode::Expired, "the victim round epoch is stale"),
            );
        }
        if !state.alive {
            return OperationResult::failed(
                OperationStatus::Rejected,
                OperationError::new(ErrorCode::Rejected, "the victim is dead"),
            );
        }
        if state.revision != request.expected_revision {
            return OperationResult::failed(
                OperationStatus::RevisionMismatch,
                OperationError::new(ErrorCode::RevisionMismatch, "the victim revision changed")
                    .with_detail(
                        "expectedRevision",
                        request.expected_revision.value().to_string(),
                    )
                    .with_detail("actualRevision", state.revision.value().to_string()),
            );
        }
        if !request.amount.is_finite() || request.amount < 0.0 {
            return OperationResult::failed(
                OperationStatus::ValidationFailed,
                OperationError::new(ErrorCode::ValidationFailed, "the amount is invalid"),
            );
        }

        let applied = request.amount.min(state.health);
        let remaining = state.health - applied;
        let killed = remaining <= 0.0;
        state.health = remaining;
        state.alive = !killed;
        state.revision = state.revision.next();
        state.committed_count += 1;
        OperationResult::applied(DamageCommit {
            revision: state.revision,
            killed,
            applied_amount: applied,
        })
    }
}

// ---------------------------------------------------------------------------
// Handler actions
// ---------------------------------------------------------------------------

fn run_before_actions(actions: &[Action], args: &mut BeforeDamageArgs, world: &SharedWorld) {
    for action in actions {
        match action {
            Action::Noop => {}
            Action::SetAmount(value) => args.set_amount(*value),
            Action::SetType(value) => args.set_damage_type(value.clone()),
            Action::Cancel(reason) => args.cancel(reason.as_deref()),
            Action::Allow => args.set_allowed(true),
            Action::Deny => args.set_allowed(false),
            Action::Panic => panic!("differential fixture handler panic"),
            Action::AdvanceRound => {
                let mut state = world.0.lock().expect("world lock");
                state.round_epoch += 1;
            }
            Action::AdvanceGeneration => {
                let mut state = world.0.lock().expect("world lock");
                state.generation += 1;
            }
            Action::BumpRevision => {
                let mut state = world.0.lock().expect("world lock");
                state.revision = state.revision.next();
            }
            Action::KillVictim => {
                let mut state = world.0.lock().expect("world lock");
                state.alive = false;
            }
            Action::Capture => {
                panic!("capture is a post-handler-only action and cannot run in a before handler")
            }
        }
    }
}

fn run_after_actions(
    actions: &[Action],
    args: &AfterDamageArgs,
    capture: &Arc<Mutex<PostCapture>>,
) {
    for action in actions {
        match action {
            Action::Noop => {}
            Action::Panic => panic!("differential fixture post-handler panic"),
            Action::Capture => {
                let mut state = capture.lock().expect("post capture lock");
                state.count += 1;
                state.last = Some(PostSnapshot::from_args(args));
            }
            _ => panic!("only none/capture/panic actions are valid in after handlers"),
        }
    }
}

// ---------------------------------------------------------------------------
// Canonical formatting
// ---------------------------------------------------------------------------

fn kind_token(kind: EventKind) -> &'static str {
    match kind {
        EventKind::BeforeDamage => "before",
        EventKind::AfterDamage => "after",
        _ => "other",
    }
}

fn outcome_token(outcome: HandlerOutcome) -> &'static str {
    match outcome {
        HandlerOutcome::Completed => "Completed",
        HandlerOutcome::Cancelled => "Cancelled",
        HandlerOutcome::Faulted => "Faulted",
    }
}

fn format_invocation(invocation: &HandlerInvocation) -> String {
    format!(
        "{}|{}|{}|{}|{}|{}|{}",
        kind_token(invocation.kind),
        invocation.plugin_id,
        invocation.generation,
        invocation.priority,
        invocation.sequence,
        invocation.handler_name.as_deref().unwrap_or("-"),
        outcome_token(invocation.outcome),
    )
}

/// Fault messages/exception text are deliberately not canonical; only identity.
fn format_fault(fault: &EventFault) -> String {
    format!(
        "{}|{}|{}|{}|{}|{}",
        kind_token(fault.kind),
        fault.plugin_id,
        fault.generation,
        fault.priority,
        fault.sequence,
        fault.handler_name.as_deref().unwrap_or("-"),
    )
}

fn number_string(value: f64) -> String {
    format!("{value}")
}

// ---------------------------------------------------------------------------
// Fixture execution
// ---------------------------------------------------------------------------

fn run_fixture(path: &Path) {
    let fixture = Fixture::parse(path);
    let scenario = fixture.section("scenario");
    let id = get(&scenario, "id")
        .unwrap_or_else(|| panic!("{}: missing [scenario] id", path.display()))
        .to_owned();
    let stem = path
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("");
    assert_eq!(id, stem, "scenario id must match the fixture file stem");

    let world_section = fixture.section("world");
    let hook_section = fixture.section("hook");
    let hook = match get(&hook_section, "beforeApply").unwrap_or("none") {
        "none" => Hook::None,
        "bumpRevision" => Hook::BumpRevision,
        "advanceRound" => Hook::AdvanceRound,
        "advanceGeneration" => Hook::AdvanceGeneration,
        "killVictim" => Hook::KillVictim,
        other => panic!("{id}: unknown beforeApply hook {other:?}"),
    };
    let world = SharedWorld(Arc::new(Mutex::new(WorldState {
        exists: get_bool(&world_section, "exists").unwrap_or(true),
        victim: EntityId::new(get_u64(&world_section, "victim").unwrap_or(0)),
        generation: get_u64(&world_section, "generation").unwrap_or(0),
        revision: Revision::new(get_u64(&world_section, "revision").unwrap_or(0)),
        health: get_f64(&world_section, "health").unwrap_or(0.0),
        alive: get_bool(&world_section, "alive").unwrap_or(false),
        round_epoch: get_u64(&world_section, "roundEpoch").unwrap_or(0),
        read_calls: 0,
        apply_calls: 0,
        committed_count: 0,
        hook,
    })));

    let request_section = fixture.section("request");
    let mut request = DamageRequest::new(
        EntityId::new(get_u64(&request_section, "attacker").unwrap_or(0)),
        EntityId::new(get_u64(&request_section, "victim").unwrap_or(0)),
        get_u64(&request_section, "generation").unwrap_or(0),
        get_f64(&request_section, "amount").unwrap_or(0.0),
    );
    request.damage_id = get(&request_section, "damageId")
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    if let Some(damage_type) = get(&request_section, "damageType") {
        request.damage_type = damage_type.to_owned();
    }
    request.expected_revision = get_u64(&request_section, "expectedRevision").map(Revision::new);
    request.expected_round_epoch = get_u64(&request_section, "expectedRoundEpoch");

    // Subscribe in fixture listing order; the bus, not the listing order,
    // determines the eventual dispatch order and subscription sequence.
    let mut bus = EventBus::new();
    let mut owners: Vec<EventOwner> = Vec::new();
    let mut subscriptions: BTreeMap<u32, SubscriptionId> = BTreeMap::new();
    let post_capture: Arc<Mutex<PostCapture>> = Arc::new(Mutex::new(PostCapture::default()));
    for (index, spec) in &fixture.handlers {
        let actions = parse_actions(&spec.actions);
        let owner = EventOwner::new(spec.plugin_id.clone(), spec.generation);
        owners.push(owner.clone());
        let subscribed = match spec.kind.as_str() {
            "before" => {
                let action_list = actions.clone();
                let shared = world.clone();
                bus.subscribe_before(&owner, spec.priority, spec.name.as_deref(), move |args| {
                    run_before_actions(&action_list, args, &shared)
                })
            }
            "after" => {
                for action in &actions {
                    assert!(
                        matches!(action, Action::Noop | Action::Panic | Action::Capture),
                        "{id}: after handlers only support none/capture/panic actions"
                    );
                }
                let action_list = actions.clone();
                let capture = post_capture.clone();
                bus.subscribe_after(
                    &owner,
                    spec.priority,
                    spec.name.as_deref(),
                    move |args: &AfterDamageArgs| run_after_actions(&action_list, args, &capture),
                )
            }
            other => panic!("{id}: unknown handler kind {other:?}"),
        };
        let subscription =
            subscribed.unwrap_or_else(|error| panic!("{id}: subscribe failed: {error}"));
        subscriptions.insert(*index, subscription);
    }

    let revocation_section = fixture.section("revocations");
    for (key, value) in &revocation_section {
        match key.as_str() {
            "revokeSubscription" => {
                let index: u32 = value
                    .parse()
                    .unwrap_or_else(|_| panic!("{id}: bad revokeSubscription index {value:?}"));
                let subscription = subscriptions.remove(&index).unwrap_or_else(|| {
                    panic!("{id}: revokeSubscription refers to unknown handler {index}")
                });
                assert!(
                    bus.revoke(subscription),
                    "{id}: revoking subscription {index} failed"
                );
            }
            "deactivateOwner" => {
                let (plugin, generation) = value
                    .rsplit_once(':')
                    .unwrap_or_else(|| panic!("{id}: bad deactivateOwner {value:?}"));
                let generation: u64 = generation
                    .parse()
                    .unwrap_or_else(|_| panic!("{id}: bad deactivateOwner generation {value:?}"));
                let mut matched = false;
                for owner in &owners {
                    if owner.plugin_id() == plugin && owner.generation() == generation {
                        owner.deactivate();
                        matched = true;
                    }
                }
                assert!(
                    matched,
                    "{id}: deactivateOwner refers to unknown owner {value:?}"
                );
            }
            other => panic!("{id}: unknown revocation key {other:?}"),
        }
    }

    let mut pipeline = DamagePipeline::new(bus, world.clone());
    let outcome = pipeline.apply_damage(&request);
    let expected = fixture.section("expected");

    // Canonical scalar observables.
    let mut actual: BTreeMap<String, String> = BTreeMap::new();
    actual.insert("status".to_owned(), format!("{:?}", outcome.status()));
    actual.insert("isSuccess".to_owned(), outcome.is_success().to_string());
    if let Some(error) = outcome.error() {
        actual.insert("errorCode".to_owned(), format!("{:?}", error.code()));
        for (key, value) in error.details() {
            actual.insert(format!("errorDetail.{key}"), value.clone());
        }
    }

    let record: Option<&DamageOutcome> = outcome.value();
    let mut before_trace: Vec<String> = Vec::new();
    let mut after_trace: Vec<String> = Vec::new();
    let mut fault_trace: Vec<String> = Vec::new();
    if let Some(record) = record {
        actual.insert("damageId".to_owned(), record.damage_id().to_owned());
        actual.insert("damageType".to_owned(), record.damage_type().to_owned());
        actual.insert(
            "originalAmount".to_owned(),
            number_string(record.original_amount()),
        );
        actual.insert(
            "appliedAmount".to_owned(),
            number_string(record.applied_amount()),
        );
        actual.insert("killed".to_owned(), record.killed().to_string());
        actual.insert("committed".to_owned(), record.committed().to_string());
        actual.insert(
            "wasCancelled".to_owned(),
            record.was_cancelled().to_string(),
        );
        actual.insert(
            "cancelReason".to_owned(),
            record
                .cancel_reason()
                .map(str::to_owned)
                .unwrap_or_else(|| "-".to_owned()),
        );
        actual.insert(
            "expectedRevision".to_owned(),
            record.expected_revision().value().to_string(),
        );
        actual.insert("revision".to_owned(), record.revision().value().to_string());
        actual.insert("roundEpoch".to_owned(), record.round_epoch().to_string());
        actual.insert(
            "postDispatchTruncated".to_owned(),
            record.post_dispatch_truncated().to_string(),
        );
        for invocation in record.before_handlers() {
            before_trace.push(format_invocation(invocation));
        }
        for invocation in record.after_handlers() {
            after_trace.push(format_invocation(invocation));
        }
        for fault in record.faults() {
            fault_trace.push(format_fault(fault));
        }
    } else {
        actual.insert("damageId".to_owned(), "<no outcome payload>".to_owned());
    }

    {
        let state = world.0.lock().expect("world lock");
        actual.insert("world.exists".to_owned(), state.exists.to_string());
        actual.insert("world.readCalls".to_owned(), state.read_calls.to_string());
        actual.insert("world.applyCalls".to_owned(), state.apply_calls.to_string());
        actual.insert(
            "world.committedCount".to_owned(),
            state.committed_count.to_string(),
        );
        if state.exists {
            actual.insert("world.health".to_owned(), number_string(state.health));
            actual.insert(
                "world.revision".to_owned(),
                state.revision.value().to_string(),
            );
            actual.insert("world.alive".to_owned(), state.alive.to_string());
            actual.insert("world.roundEpoch".to_owned(), state.round_epoch.to_string());
            actual.insert("world.generation".to_owned(), state.generation.to_string());
        }
    }

    // Post-event snapshot taken by any `capture` after handler. `post.count` is
    // always observable so a fixture can prove that no AfterDamage was emitted.
    {
        let capture = post_capture.lock().expect("post capture lock");
        actual.insert("post.count".to_owned(), capture.count.to_string());
        if let Some(snapshot) = &capture.last {
            actual.insert("post.damageId".to_owned(), snapshot.damage_id.clone());
            actual.insert("post.victim".to_owned(), snapshot.victim.to_string());
            actual.insert("post.attacker".to_owned(), snapshot.attacker.to_string());
            actual.insert(
                "post.originalAmount".to_owned(),
                number_string(snapshot.original_amount),
            );
            actual.insert(
                "post.appliedAmount".to_owned(),
                number_string(snapshot.applied_amount),
            );
            actual.insert("post.damageType".to_owned(), snapshot.damage_type.clone());
            actual.insert(
                "post.victimRevision".to_owned(),
                snapshot.victim_revision.to_string(),
            );
            actual.insert("post.killed".to_owned(), snapshot.killed.to_string());
        }
    }

    let mut mismatches: Vec<String> = Vec::new();
    for (key, want) in &expected {
        if key.starts_with("before.") || key.starts_with("after.") || key.starts_with("fault.") {
            continue;
        }
        match actual.get(key) {
            Some(got) if got == want => {}
            Some(got) => mismatches.push(format!("{key}: expected {want:?}, got {got:?}")),
            None => mismatches.push(format!(
                "{key}: expected {want:?}, but the actual outcome has no such field"
            )),
        }
    }

    // The error detail map is exact: an extra detail produced by one language
    // is as much a divergence as a missing one.
    let expected_details: Vec<&String> = expected
        .keys()
        .filter(|key| key.starts_with("errorDetail."))
        .collect();
    let actual_details: Vec<&String> = actual
        .keys()
        .filter(|key| key.starts_with("errorDetail."))
        .collect();
    if expected_details.len() != actual_details.len() {
        mismatches.push(format!(
            "errorDetail map size: expected {}, got {}; actual keys: {actual_details:?}",
            expected_details.len(),
            actual_details.len()
        ));
    }

    compare_trace(&expected, "before.", &before_trace, &mut mismatches);
    compare_trace(&expected, "after.", &after_trace, &mut mismatches);
    compare_trace(&expected, "fault.", &fault_trace, &mut mismatches);

    assert!(
        mismatches.is_empty(),
        "{id}: differential fixture mismatch:\n  {}",
        mismatches.join("\n  ")
    );
}

fn expected_trace(expected: &BTreeMap<String, String>, prefix: &str) -> Vec<String> {
    let mut entries: Vec<(u32, String)> = expected
        .iter()
        .filter_map(|(key, value)| {
            key.strip_prefix(prefix)
                .and_then(|suffix| suffix.parse::<u32>().ok())
                .map(|index| (index, value.clone()))
        })
        .collect();
    entries.sort_by_key(|(index, _)| *index);
    entries.into_iter().map(|(_, value)| value).collect()
}

fn compare_trace(
    expected: &BTreeMap<String, String>,
    prefix: &str,
    actual: &[String],
    mismatches: &mut Vec<String>,
) {
    let wanted = expected_trace(expected, prefix);
    if wanted != actual {
        mismatches.push(format!(
            "{prefix} trace: expected {wanted:?}, got {actual:?}"
        ));
    }
}

// ---------------------------------------------------------------------------
// Small parsers
// ---------------------------------------------------------------------------

fn get<'a>(map: &'a BTreeMap<String, String>, key: &str) -> Option<&'a str> {
    map.get(key).map(String::as_str)
}

fn get_u64(map: &BTreeMap<String, String>, key: &str) -> Option<u64> {
    get(map, key).map(|value| {
        value
            .parse()
            .unwrap_or_else(|_| panic!("bad integer for {key}: {value:?}"))
    })
}

fn get_bool(map: &BTreeMap<String, String>, key: &str) -> Option<bool> {
    get(map, key).map(|value| match value {
        "true" => true,
        "false" => false,
        other => panic!("bad boolean for {key}: {other:?}"),
    })
}

fn get_f64(map: &BTreeMap<String, String>, key: &str) -> Option<f64> {
    get(map, key).map(|value| {
        value
            .parse()
            .unwrap_or_else(|_| panic!("bad number for {key}: {value:?}"))
    })
}
