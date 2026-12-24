//! Behavioural tests for the Rust damage slice. They mirror the C# acceptance
//! scenarios (PRE-01..06, POST-01..05) and contract parity for the damage results.
//! They are not run in this harness (no build/test allowed); they are written to
//! compile and run under `cargo test` for the crate.
//!
//! Fault isolation is covered explicitly: a panicking pre-handler rolls back its
//! staged changes while later handlers continue, and a panicking post-handler
//! leaves the commit final while later handlers still run.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use slforge_nextgen_runtime::{
    BeforeDamageArgs, DamageCommit, DamageCommitRequest, DamageOutcome, DamagePipeline,
    DamageRequest, DamageSnapshot, DamageWorld, EntityId, ErrorCode, EventBus, EventOwner,
    OperationError, OperationResult, OperationStatus, Revision, SubscribeError,
};

const VICTIM: EntityId = EntityId::new(7);
const ATTACKER: EntityId = EntityId::new(1);
const GENERATION: u64 = 2;
const INITIAL_REVISION: Revision = Revision::new(3);
const ROUND: u64 = 5;

/// A small authoritative world that clamps to remaining health and enforces the
/// same generation/round/revision preconditions as the C# test world.
#[derive(Debug, Default)]
struct TestWorld {
    snapshots: HashMap<EntityId, DamageSnapshot>,
    apply_calls: usize,
    audit: Vec<DamageCommitRequest>,
}

impl TestWorld {
    fn with_victim(health: f64) -> Self {
        let mut world = TestWorld::default();
        world.snapshots.insert(
            VICTIM,
            DamageSnapshot {
                id: VICTIM,
                generation: GENERATION,
                revision: INITIAL_REVISION,
                health,
                alive: true,
                round_epoch: ROUND,
            },
        );
        world
    }

    fn snapshot(&self) -> DamageSnapshot {
        *self.snapshots.get(&VICTIM).expect("victim exists")
    }
}

impl DamageWorld for TestWorld {
    fn read(&self, id: EntityId) -> Option<DamageSnapshot> {
        self.snapshots.get(&id).copied()
    }

    fn try_apply_damage(&mut self, request: &DamageCommitRequest) -> OperationResult<DamageCommit> {
        self.apply_calls += 1;
        self.audit.push(request.clone());

        let Some(snapshot) = self.snapshots.get_mut(&request.victim) else {
            return OperationResult::failed(
                OperationStatus::NotFound,
                OperationError::new(ErrorCode::EntityNotFound, "no such victim"),
            );
        };
        if snapshot.generation != request.victim_generation {
            return OperationResult::failed(
                OperationStatus::Stale,
                OperationError::new(ErrorCode::StaleEntity, "generation mismatch"),
            );
        }
        if !snapshot.alive {
            return OperationResult::failed(
                OperationStatus::Rejected,
                OperationError::new(ErrorCode::Rejected, "victim is not alive"),
            );
        }
        if let Some(epoch) = request.expected_round_epoch
            && snapshot.round_epoch != epoch
        {
            return OperationResult::failed(
                OperationStatus::Stale,
                OperationError::new(ErrorCode::Expired, "round epoch expired"),
            );
        }
        if snapshot.revision != request.expected_revision {
            return OperationResult::failed(
                OperationStatus::RevisionMismatch,
                OperationError::new(ErrorCode::RevisionMismatch, "revision mismatch"),
            );
        }

        let applied = request.amount.clamp(0.0, snapshot.health);
        snapshot.health -= applied;
        snapshot.revision = snapshot.revision.next();
        let killed = snapshot.health <= 0.0;
        if killed {
            snapshot.alive = false;
        }
        OperationResult::applied(DamageCommit {
            revision: snapshot.revision,
            killed,
            applied_amount: applied,
        })
    }
}

/// Shared world wrapper so a handler can simulate another actor advancing the
/// round while the action is between admission and commit.
struct SharedWorld(Arc<Mutex<TestWorld>>);

impl DamageWorld for SharedWorld {
    fn read(&self, id: EntityId) -> Option<DamageSnapshot> {
        self.0.lock().unwrap().read(id)
    }

    fn try_apply_damage(&mut self, request: &DamageCommitRequest) -> OperationResult<DamageCommit> {
        self.0.lock().unwrap().try_apply_damage(request)
    }
}

fn request() -> DamageRequest {
    let mut request = DamageRequest::new(ATTACKER, VICTIM, GENERATION, 25.0);
    request.expected_revision = Some(INITIAL_REVISION);
    request
}

fn owner(plugin_id: &str, generation: u64) -> EventOwner {
    EventOwner::new(plugin_id, generation)
}

fn bus() -> EventBus {
    EventBus::new()
}

fn subscribe_pre<F>(bus: &mut EventBus, owner: &EventOwner, priority: i32, name: &str, handler: F)
where
    F: FnMut(&mut slforge_nextgen_runtime::BeforeDamageArgs) + Send + 'static,
{
    bus.subscribe_before(owner, priority, Some(name), handler)
        .expect("owner is active");
}

fn subscribe_post<F>(bus: &mut EventBus, owner: &EventOwner, priority: i32, name: &str, handler: F)
where
    F: FnMut(&slforge_nextgen_runtime::AfterDamageArgs) + Send + 'static,
{
    bus.subscribe_after(owner, priority, Some(name), handler)
        .expect("owner is active");
}

fn outcome_for<W: DamageWorld>(
    pipeline: &mut DamagePipeline<W>,
    request: &DamageRequest,
) -> (OperationStatus, Option<ErrorCode>, Option<DamageOutcome>) {
    let result = pipeline.apply_damage(request);
    let status = result.status();
    let code = result.error().map(OperationError::code);
    let outcome = result.into_value();
    (status, code, outcome)
}

// PRE-06: exactly once, deterministic total order; subscription (registration) sequence breaks ties.
#[test]
fn pre_handlers_run_once_in_deterministic_total_order() {
    let mut bus = bus();
    let order = Arc::new(Mutex::new(Vec::<String>::new()));

    let a = owner("alpha", 1);
    let b = owner("alpha", 2);
    let c = owner("beta", 1);

    // Subscribe deliberately out of the expected execution order.
    subscribe_pre(&mut bus, &c, 100, "c100", {
        let order = Arc::clone(&order);
        move |_| order.lock().unwrap().push("c100".to_owned())
    });
    subscribe_pre(&mut bus, &a, 100, "a100-second", {
        let order = Arc::clone(&order);
        move |_| order.lock().unwrap().push("a100-second".to_owned())
    });
    subscribe_pre(&mut bus, &b, 100, "b100", {
        let order = Arc::clone(&order);
        move |_| order.lock().unwrap().push("b100".to_owned())
    });
    let original = owner("zeta", 1);
    subscribe_pre(&mut bus, &original, 50, "z50", {
        let order = Arc::clone(&order);
        move |_| order.lock().unwrap().push("z50".to_owned())
    });
    subscribe_pre(&mut bus, &a, 100, "a100-first", {
        let order = Arc::clone(&order);
        move |_| order.lock().unwrap().push("a100-first".to_owned())
    });
    subscribe_pre(&mut bus, &a, 200, "a200", {
        let order = Arc::clone(&order);
        move |_| order.lock().unwrap().push("a200".to_owned())
    });

    let mut pipeline = DamagePipeline::new(bus, TestWorld::with_victim(100.0));
    let result = pipeline.apply_damage(&request());

    assert_eq!(result.status(), OperationStatus::Applied);
    // priority 200 first; then 100 by pluginId, then generation, then sequence
    // (registration order: a100-second was subscribed before a100-first); then 50.
    assert_eq!(
        *order.lock().unwrap(),
        vec![
            "a200".to_owned(),
            "a100-second".to_owned(),
            "a100-first".to_owned(),
            "b100".to_owned(),
            "c100".to_owned(),
            "z50".to_owned()
        ]
    );

    let outcome = result.value().expect("applied outcome");
    let observed: Vec<&str> = outcome
        .before_handlers()
        .iter()
        .map(|invocation| invocation.handler_name.as_deref().unwrap_or(""))
        .collect();
    assert_eq!(
        observed,
        vec!["a200", "a100-second", "a100-first", "b100", "c100", "z50"]
    );
    assert!(outcome.before_handlers().iter().all(|invocation| {
        invocation.outcome == slforge_nextgen_runtime::HandlerOutcome::Completed
    }));
}

// PRE-02 / POST-01: a veto prevents world change and the post event; sticky.
#[test]
fn pre_cancel_is_sticky_and_prevents_commit_and_post() {
    let mut bus = bus();
    let owner = owner("alpha", 1);
    let post_calls = Arc::new(AtomicUsize::new(0));
    subscribe_pre(&mut bus, &owner, 100, "double", |args| {
        args.set_amount(99.0)
    });
    subscribe_pre(&mut bus, &owner, 50, "veto", |args| {
        args.cancel(Some("immune"));
        args.set_amount(1.0);
    });
    subscribe_pre(&mut bus, &owner, 10, "try-un-cancel", |args| {
        args.set_allowed(true); // canonical veto view: must not un-cancel
    });
    subscribe_post(&mut bus, &owner, 100, "after", {
        let post_calls = Arc::clone(&post_calls);
        move |_| {
            post_calls.fetch_add(1, Ordering::SeqCst);
        }
    });

    let mut pipeline = DamagePipeline::new(bus, TestWorld::with_victim(100.0));
    let (status, code, outcome) = outcome_for(&mut pipeline, &request());

    assert_eq!(status, OperationStatus::Cancelled);
    assert_eq!(code, Some(ErrorCode::Cancelled));
    let outcome = outcome.expect("decision record present on cancellation");
    assert!(outcome.was_cancelled());
    assert!(!outcome.committed());
    assert_eq!(outcome.cancel_reason(), Some("immune"));
    assert_eq!(outcome.applied_amount(), 0.0);
    assert_eq!(outcome.revision(), INITIAL_REVISION);
    assert!(outcome.after_handlers().is_empty());

    assert_eq!(pipeline.world().apply_calls, 0, "no world write on veto");
    assert_eq!(
        post_calls.load(Ordering::SeqCst),
        0,
        "no post event on veto"
    );
    assert_eq!(pipeline.world().snapshot().health, 100.0);
    assert_eq!(pipeline.world().snapshot().revision, INITIAL_REVISION);
}

// ADR-WP0-05: cancellation is sticky and the first non-empty reason survives staging.
#[test]
fn cancel_keeps_first_non_empty_reason_through_staged_merge() {
    let mut args = BeforeDamageArgs::new("dmg-cancel-1", VICTIM, ATTACKER, 25.0, "bullet");
    args.cancel(None);
    assert!(args.is_cancelled());
    assert_eq!(args.cancel_reason(), None);

    args.cancel(Some(""));
    assert_eq!(args.cancel_reason(), None);

    args.cancel(Some("late reason"));
    assert!(args.is_cancelled());
    assert_eq!(args.cancel_reason(), Some("late reason"));

    args.cancel(None);
    args.cancel(Some("other reason"));
    assert_eq!(
        args.cancel_reason(),
        Some("late reason"),
        "later reasons never overwrite the first non-empty reason"
    );

    args.set_allowed(true);
    assert!(args.is_cancelled());
    assert!(!args.is_allowed());
    assert_eq!(args.cancel_reason(), Some("late reason"));

    let staged = args.clone();
    assert_eq!(staged.cancel_reason(), Some("late reason"));

    let mut baseline = BeforeDamageArgs::new("dmg-cancel-2", VICTIM, ATTACKER, 25.0, "bullet");
    baseline.cancel(None);
    baseline.merge_from(&staged);
    assert!(baseline.is_cancelled());
    assert_eq!(
        baseline.cancel_reason(),
        Some("late reason"),
        "a staged reason fills an empty baseline reason"
    );

    let mut existing = BeforeDamageArgs::new("dmg-cancel-3", VICTIM, ATTACKER, 25.0, "bullet");
    existing.cancel(Some("base reason"));
    existing.merge_from(&staged);
    assert_eq!(
        existing.cancel_reason(),
        Some("base reason"),
        "the baseline's first non-empty reason is never overwritten"
    );
}

// AC-PRE-05: a panicking handler is isolated and its staged changes roll back.
#[test]
fn panicking_pre_handler_rolls_back_and_later_handlers_see_baseline() {
    let mut bus = bus();
    let owner = owner("alpha", 1);
    let seen_after_fault = Arc::new(Mutex::new(None::<f64>));

    subscribe_pre(&mut bus, &owner, 100, "faults", |args| {
        args.set_amount(999.0);
        args.set_damage_type("corrupted");
        panic!("boom");
    });
    let observed = Arc::clone(&seen_after_fault);
    subscribe_pre(&mut bus, &owner, 50, "recovers", move |args| {
        *observed.lock().unwrap() = Some(args.amount());
        args.set_amount(30.0);
    });

    let mut pipeline = DamagePipeline::new(bus, TestWorld::with_victim(100.0));
    let (status, code, outcome) = outcome_for(&mut pipeline, &request());

    assert_eq!(status, OperationStatus::Applied);
    assert_eq!(code, None);
    let outcome = outcome.expect("outcome");
    assert!(outcome.committed());
    assert_eq!(
        *seen_after_fault.lock().unwrap(),
        Some(25.0),
        "staged amount rolled back"
    );
    assert_eq!(outcome.applied_amount(), 30.0);
    assert_eq!(outcome.damage_type(), "generic");
    assert_eq!(pipeline.world().apply_calls, 1);
    assert_eq!(pipeline.world().snapshot().health, 70.0);

    assert_eq!(outcome.faults().len(), 1);
    let fault = &outcome.faults()[0];
    assert_eq!(fault.message, "boom");
    assert_eq!(fault.plugin_id, "alpha");
    assert_eq!(fault.generation, 1);
    assert_eq!(fault.handler_name.as_deref(), Some("faults"));

    let before = outcome.before_handlers();
    assert_eq!(before.len(), 2);
    assert_eq!(
        before[0].outcome,
        slforge_nextgen_runtime::HandlerOutcome::Faulted
    );
    assert_eq!(
        before[1].outcome,
        slforge_nextgen_runtime::HandlerOutcome::Completed
    );
}

// A pre-handler may adjust the proposal; commit happens once against the adjustment,
// and the post event reflects committed state and original request metadata.
#[test]
fn adjusted_amount_commits_once_and_post_reflects_committed_state() {
    let mut bus = bus();
    let owner = owner("alpha", 1);
    let post_seen = Arc::new(Mutex::new(None));

    subscribe_pre(&mut bus, &owner, 100, "adjust", |args| {
        args.set_amount(40.0);
        args.set_damage_type("fire");
    });
    let seen = Arc::clone(&post_seen);
    subscribe_post(&mut bus, &owner, 100, "observe", move |args| {
        *seen.lock().unwrap() = Some(args.clone());
    });

    let mut pipeline = DamagePipeline::new(bus, TestWorld::with_victim(100.0));
    let mut req = request();
    req.damage_id = Some("adjusted-damage".to_owned());
    let (status, code, outcome) = outcome_for(&mut pipeline, &req);

    assert_eq!(status, OperationStatus::Applied);
    assert_eq!(code, None);
    let outcome = outcome.expect("outcome");
    assert_eq!(outcome.original_amount(), 25.0);
    assert_eq!(outcome.applied_amount(), 40.0);
    assert_eq!(outcome.damage_type(), "fire");
    assert_eq!(outcome.revision(), Revision::new(4));
    assert_eq!(outcome.expected_revision(), INITIAL_REVISION);
    assert_eq!(outcome.after_handlers().len(), 1);
    let post = post_seen
        .lock()
        .unwrap()
        .take()
        .expect("post event captured");
    assert_eq!(post.damage_id(), "adjusted-damage");
    assert_eq!(post.damage_id(), outcome.damage_id());
    assert_eq!(post.victim(), VICTIM);
    assert_eq!(post.attacker(), ATTACKER);
    assert_eq!(post.original_amount(), 25.0);
    assert_eq!(post.applied_amount(), 40.0);
    assert_eq!(post.victim_revision(), 4);
    assert!(!post.killed());
    assert_eq!(post.damage_type(), "fire");

    assert_eq!(pipeline.world().apply_calls, 1);
    assert_eq!(pipeline.world().snapshot().health, 60.0);
    assert_eq!(pipeline.world().snapshot().revision, Revision::new(4));

    // Reusing the request's revision precondition must not apply a second time.
    let (status, code, outcome) = outcome_for(&mut pipeline, &req);
    assert_eq!(status, OperationStatus::RevisionMismatch);
    assert_eq!(code, Some(ErrorCode::RevisionMismatch));
    assert!(!outcome.expect("decision record").committed());
    assert_eq!(
        pipeline.world().apply_calls,
        1,
        "a stale retry never reaches the world"
    );
    assert!(
        post_seen.lock().unwrap().is_none(),
        "no post event on stale retry"
    );
    assert_eq!(pipeline.world().snapshot().health, 60.0);
}

// Kill shot: clamped applied amount, killed flag, and a dead victim cannot be hit again.
#[test]
fn killing_blow_sets_killed_and_dead_victim_is_rejected() {
    let mut bus = bus();
    let owner = owner("alpha", 1);
    let post_seen = Arc::new(Mutex::new(None::<(f64, bool)>));
    let seen = Arc::clone(&post_seen);
    subscribe_post(&mut bus, &owner, 100, "observe", move |args| {
        *seen.lock().unwrap() = Some((args.applied_amount(), args.killed()));
    });

    let mut pipeline = DamagePipeline::new(bus, TestWorld::with_victim(10.0));
    let mut req = request();
    req.amount = 50.0;

    let (status, _, outcome) = outcome_for(&mut pipeline, &req);
    assert_eq!(status, OperationStatus::Applied);
    let outcome = outcome.expect("outcome");
    assert!(outcome.killed());
    assert_eq!(outcome.applied_amount(), 10.0);
    assert_eq!(outcome.revision(), Revision::new(4));
    assert_eq!(*post_seen.lock().unwrap(), Some((10.0, true)));
    assert!(!pipeline.world().snapshot().alive);
    assert_eq!(pipeline.world().snapshot().health, 0.0);

    let (status, code, outcome) = outcome_for(&mut pipeline, &req);
    assert_eq!(status, OperationStatus::Rejected);
    assert_eq!(code, Some(ErrorCode::Rejected));
    assert!(!outcome.expect("outcome").committed());
    assert_eq!(pipeline.world().apply_calls, 1);
}

// POST-02 / POST-04: after-commit handler panic is isolated; commit stands.
#[test]
fn post_handler_panic_is_isolated_and_commit_stands() {
    let mut bus = bus();
    let owner = owner("alpha", 1);
    let later_post = Arc::new(AtomicUsize::new(0));

    subscribe_post(&mut bus, &owner, 100, "faulty", |_| panic!("after boom"));
    subscribe_post(&mut bus, &owner, 50, "later", {
        let later_post = Arc::clone(&later_post);
        move |_| {
            later_post.fetch_add(1, Ordering::SeqCst);
        }
    });

    let mut pipeline = DamagePipeline::new(bus, TestWorld::with_victim(100.0));
    let (status, code, outcome) = outcome_for(&mut pipeline, &request());

    assert_eq!(status, OperationStatus::Applied);
    assert_eq!(code, None);
    let outcome = outcome.expect("outcome");
    assert!(outcome.committed());
    assert_eq!(outcome.after_handlers().len(), 2);
    assert_eq!(
        outcome.after_handlers()[0].outcome,
        slforge_nextgen_runtime::HandlerOutcome::Faulted
    );
    assert_eq!(
        later_post.load(Ordering::SeqCst),
        1,
        "later post handler still runs"
    );
    assert_eq!(outcome.faults().len(), 1);
    assert_eq!(outcome.faults()[0].message, "after boom");
    assert_eq!(outcome.post_dispatch_truncated(), false);

    assert_eq!(pipeline.world().apply_calls, 1);
    assert_eq!(pipeline.world().snapshot().health, 75.0);
    assert_eq!(pipeline.world().snapshot().revision, Revision::new(4));
}

// Generation ownership: unload stops dispatch even without a revoke; revoke works directly.
#[test]
fn owner_deactivate_and_revoke_stop_future_dispatch() {
    let mut bus = bus();
    let first = owner("alpha", 1);
    let second = owner("beta", 1);
    let third = owner("gamma", 1);
    let calls = Arc::new(AtomicUsize::new(0));

    subscribe_pre(&mut bus, &first, 100, "first", {
        let calls = Arc::clone(&calls);
        move |_| {
            calls.fetch_add(1, Ordering::SeqCst);
        }
    });
    let second_id = bus
        .subscribe_before(&second, 50, Some("second"), {
            let calls = Arc::clone(&calls);
            move |_| {
                calls.fetch_add(1, Ordering::SeqCst);
            }
        })
        .expect("owner is active");
    subscribe_pre(&mut bus, &third, 10, "third", {
        let calls = Arc::clone(&calls);
        move |_| {
            calls.fetch_add(1, Ordering::SeqCst);
        }
    });

    assert_eq!(bus.subscription_count(), 3);
    assert_eq!(bus.revoke(second_id), true);
    assert_eq!(bus.revoke(second_id), false, "revoke is idempotent");
    first.deactivate();

    let mut pipeline = DamagePipeline::new(bus, TestWorld::with_victim(100.0));
    let (status, _, _) = outcome_for(&mut pipeline, &request());
    assert_eq!(status, OperationStatus::Applied);
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "only the live third handler ran"
    );

    // Dispatch reads the shared owner state, so `first` (moved into the bus) being
    // cloned by the handle in this test is the same AtomicBool.
    assert!(!first.is_active());
    assert_eq!(
        pipeline.bus().subscription_count(),
        2,
        "inactive first is skipped but not auto-revoked"
    );
    assert_eq!(pipeline.bus_mut().revoke_inactive(), 1);
    assert_eq!(pipeline.bus().subscription_count(), 1);

    // A deactivated generation cannot register new handlers.
    assert_eq!(
        pipeline
            .bus_mut()
            .subscribe_before(&first, 0, Some("rejected"), |_| {}),
        Err(SubscribeError::OwnerInactive)
    );
}

// POST-05 / revision and precondition failures are typed and never touch the world.
#[test]
fn stale_generation_round_revision_and_missing_victim_are_typed_failures() {
    // Stale generation.
    let mut pipeline = DamagePipeline::new(bus(), TestWorld::with_victim(100.0));
    let mut req = request();
    req.victim_generation = GENERATION - 1;
    let (status, code, outcome) = outcome_for(&mut pipeline, &req);
    assert_eq!(status, OperationStatus::Stale);
    assert_eq!(code, Some(ErrorCode::StaleEntity));
    assert!(!outcome.expect("outcome").committed());
    assert_eq!(pipeline.world().apply_calls, 0);

    // Expired round epoch.
    let mut pipeline = DamagePipeline::new(bus(), TestWorld::with_victim(100.0));
    let mut req = request();
    req.expected_round_epoch = Some(ROUND - 1);
    let (status, code, outcome) = outcome_for(&mut pipeline, &req);
    assert_eq!(status, OperationStatus::Stale);
    assert_eq!(code, Some(ErrorCode::Expired));
    assert!(!outcome.expect("outcome").committed());
    assert_eq!(pipeline.world().apply_calls, 0);

    // Explicit revision mismatch.
    let mut pipeline = DamagePipeline::new(bus(), TestWorld::with_victim(100.0));
    let mut req = request();
    req.expected_revision = Some(Revision::new(2));
    let (status, code, outcome) = outcome_for(&mut pipeline, &req);
    assert_eq!(status, OperationStatus::RevisionMismatch);
    assert_eq!(code, Some(ErrorCode::RevisionMismatch));
    assert!(!outcome.expect("outcome").committed());
    assert_eq!(pipeline.world().apply_calls, 0);

    // Missing victim.
    let mut pipeline = DamagePipeline::new(bus(), TestWorld::with_victim(100.0));
    let mut req = request();
    req.victim = EntityId::new(999);
    let (status, code, outcome) = outcome_for(&mut pipeline, &req);
    assert_eq!(status, OperationStatus::NotFound);
    assert_eq!(code, Some(ErrorCode::EntityNotFound));
    assert!(!outcome.expect("outcome").committed());
    assert_eq!(pipeline.world().apply_calls, 0);
}

// Regression (reviewer MEDIUM): the admission round is pinned even when the caller
// supplies no ExpectedRoundEpoch. A pre-handler that ends the round makes the action
// stale: no commit, no post event.
#[test]
fn round_advanced_by_pre_handler_rejects_without_commit_or_post() {
    let shared = Arc::new(Mutex::new(TestWorld::with_victim(100.0)));
    let mut bus = bus();
    let owner = owner("alpha", 1);
    let post_calls = Arc::new(AtomicUsize::new(0));

    let world_handle = Arc::clone(&shared);
    subscribe_pre(&mut bus, &owner, 100, "advance-round", move |_| {
        world_handle
            .lock()
            .unwrap()
            .snapshots
            .get_mut(&VICTIM)
            .expect("victim exists")
            .round_epoch += 1;
    });
    subscribe_post(&mut bus, &owner, 100, "post", {
        let post_calls = Arc::clone(&post_calls);
        move |_| {
            post_calls.fetch_add(1, Ordering::SeqCst);
        }
    });

    let mut pipeline = DamagePipeline::new(bus, SharedWorld(Arc::clone(&shared)));
    let req = request(); // expected_round_epoch is None: the admission epoch is pinned
    let (status, code, outcome) = outcome_for(&mut pipeline, &req);

    assert_eq!(status, OperationStatus::Stale);
    assert_eq!(code, Some(ErrorCode::Expired));
    let outcome = outcome.expect("decision record");
    assert!(!outcome.committed());
    assert_eq!(outcome.round_epoch(), ROUND + 1);
    assert_eq!(outcome.expected_revision(), INITIAL_REVISION);
    assert_eq!(
        post_calls.load(Ordering::SeqCst),
        0,
        "no post event for a stale action"
    );

    let world = shared.lock().unwrap();
    assert_eq!(world.apply_calls, 0, "the world never saw the commit");
    assert_eq!(world.snapshot().round_epoch, ROUND + 1);
    assert_eq!(world.snapshot().health, 100.0);
    assert_eq!(world.snapshot().revision, INITIAL_REVISION);
}

// Validation: zero is a valid revisioned no-op; invalid final proposals never commit.
#[test]
fn zero_amount_is_valid_and_invalid_amount_or_type_never_commit() {
    // Zero amount: valid commit, revision advances, health unchanged.
    let mut pipeline = DamagePipeline::new(bus(), TestWorld::with_victim(100.0));
    let mut req = request();
    req.amount = 0.0;
    let (status, _, outcome) = outcome_for(&mut pipeline, &req);
    assert_eq!(status, OperationStatus::Applied);
    let outcome = outcome.expect("outcome");
    assert_eq!(outcome.applied_amount(), 0.0);
    assert_eq!(outcome.revision(), Revision::new(4));
    assert_eq!(pipeline.world().apply_calls, 1);
    assert_eq!(pipeline.world().snapshot().health, 100.0);

    // A pre-handler making the amount negative fails validation before commit.
    let mut event_bus = bus();
    let negative_owner = owner("alpha", 1);
    subscribe_pre(&mut event_bus, &negative_owner, 100, "negative", |args| {
        args.set_amount(-1.0)
    });
    let mut pipeline = DamagePipeline::new(event_bus, TestWorld::with_victim(100.0));
    let (status, code, outcome) = outcome_for(&mut pipeline, &request());
    assert_eq!(status, OperationStatus::ValidationFailed);
    assert_eq!(code, Some(ErrorCode::ValidationFailed));
    assert!(!outcome.expect("outcome").committed());
    assert_eq!(pipeline.world().apply_calls, 0);
    assert_eq!(pipeline.world().snapshot().revision, INITIAL_REVISION);

    // NaN initial amount fails validation.
    let mut pipeline = DamagePipeline::new(bus(), TestWorld::with_victim(100.0));
    let mut req = request();
    req.amount = f64::NAN;
    let (status, code, _) = outcome_for(&mut pipeline, &req);
    assert_eq!(status, OperationStatus::ValidationFailed);
    assert_eq!(code, Some(ErrorCode::ValidationFailed));
    assert_eq!(pipeline.world().apply_calls, 0);

    // A pre-handler clearing the damage type fails validation.
    let mut event_bus = bus();
    let clear_type_owner = owner("alpha", 1);
    subscribe_pre(
        &mut event_bus,
        &clear_type_owner,
        100,
        "clear-type",
        |args| args.set_damage_type(""),
    );
    let mut pipeline = DamagePipeline::new(event_bus, TestWorld::with_victim(100.0));
    let (status, code, outcome) = outcome_for(&mut pipeline, &request());
    assert_eq!(status, OperationStatus::ValidationFailed);
    assert_eq!(code, Some(ErrorCode::ValidationFailed));
    assert!(!outcome.expect("outcome").committed());
    assert_eq!(pipeline.world().apply_calls, 0);
}

// Contract parity: the same status/error-code mapping the C# pipeline produces for
// the canonical damage decisions.
#[test]
fn contract_parity_canonical_damage_decisions() {
    // applied
    let mut pipeline = DamagePipeline::new(bus(), TestWorld::with_victim(100.0));
    let applied = pipeline.apply_damage(&request());
    assert_eq!(applied.status(), OperationStatus::Applied);
    assert!(applied.error().is_none());
    let applied = applied.into_value().expect("applied outcome");
    assert!(applied.committed());
    assert_eq!(applied.expected_revision(), INITIAL_REVISION);
    assert_eq!(applied.revision(), Revision::new(4));

    // cancelled (veto before commit)
    let mut event_bus = bus();
    let owner = owner("alpha", 1);
    subscribe_pre(&mut event_bus, &owner, 100, "veto", |args| {
        args.cancel(Some("no"))
    });
    let mut pipeline = DamagePipeline::new(event_bus, TestWorld::with_victim(100.0));
    let cancelled = pipeline.apply_damage(&request());
    assert_eq!(cancelled.status(), OperationStatus::Cancelled);
    assert_eq!(
        cancelled.error().map(OperationError::code),
        Some(ErrorCode::Cancelled)
    );
    let cancelled = cancelled.into_value().expect("cancelled record");
    assert!(cancelled.was_cancelled());
    assert_eq!(cancelled.cancel_reason(), Some("no"));
    assert!(!cancelled.committed());

    // revision mismatch
    let mut pipeline = DamagePipeline::new(bus(), TestWorld::with_victim(100.0));
    let mut stale = request();
    stale.expected_revision = Some(Revision::new(1));
    let mismatch = pipeline.apply_damage(&stale);
    assert_eq!(mismatch.status(), OperationStatus::RevisionMismatch);
    assert_eq!(
        mismatch.error().map(OperationError::code),
        Some(ErrorCode::RevisionMismatch)
    );

    // stale generation, expired round, missing victim, validation failure
    let mut pipeline = DamagePipeline::new(bus(), TestWorld::with_victim(100.0));
    let mut req = request();
    req.victim_generation = 1;
    let stale_entity = pipeline.apply_damage(&req);
    assert_eq!(stale_entity.status(), OperationStatus::Stale);
    assert_eq!(
        stale_entity.error().map(OperationError::code),
        Some(ErrorCode::StaleEntity)
    );

    let mut pipeline = DamagePipeline::new(bus(), TestWorld::with_victim(100.0));
    let mut req = request();
    req.expected_round_epoch = Some(ROUND + 1);
    let expired = pipeline.apply_damage(&req);
    assert_eq!(expired.status(), OperationStatus::Stale);
    assert_eq!(
        expired.error().map(OperationError::code),
        Some(ErrorCode::Expired)
    );

    let mut pipeline = DamagePipeline::new(bus(), TestWorld::with_victim(100.0));
    let mut req = request();
    req.victim = EntityId::new(12345);
    let missing = pipeline.apply_damage(&req);
    assert_eq!(missing.status(), OperationStatus::NotFound);
    assert_eq!(
        missing.error().map(OperationError::code),
        Some(ErrorCode::EntityNotFound)
    );

    let mut pipeline = DamagePipeline::new(bus(), TestWorld::with_victim(100.0));
    let mut req = request();
    req.amount = -5.0;
    let invalid = pipeline.apply_damage(&req);
    assert_eq!(invalid.status(), OperationStatus::ValidationFailed);
    assert_eq!(
        invalid.error().map(OperationError::code),
        Some(ErrorCode::ValidationFailed)
    );
    assert_eq!(pipeline.world().apply_calls, 0);

    // The generated id is stable input to both phases and reported on the decision record.
    assert!(applied.damage_id().starts_with("dmg-"));
}

// The only public post payload is a shared immutable reference: a post handler can
// observe the committed state but cannot mutate or cancel it.
#[test]
fn post_payload_is_shared_read_only_view() {
    let mut bus = bus();
    let owner = owner("alpha", 1);
    let seen = Arc::new(Mutex::new(Vec::<String>::new()));
    let seen_a = Arc::clone(&seen);
    subscribe_post(&mut bus, &owner, 100, "a", move |args| {
        let snapshot = format!(
            "{}|{}|{}|{:.1}",
            args.damage_id(),
            args.victim().value(),
            args.victim_revision(),
            args.applied_amount()
        );
        seen_a.lock().unwrap().push(snapshot);
    });
    let seen_b = Arc::clone(&seen);
    subscribe_post(&mut bus, &owner, 50, "b", move |args| {
        // A second post handler observes the same committed values.
        seen_b
            .lock()
            .unwrap()
            .push(format!("{:.1}", args.applied_amount()));
    });

    let mut pipeline = DamagePipeline::new(bus, TestWorld::with_victim(100.0));
    let result = pipeline.apply_damage(&request());
    assert_eq!(result.status(), OperationStatus::Applied);
    let outcome = result.into_value().expect("outcome");
    assert_eq!(seen.lock().unwrap().len(), 2);
    assert_eq!(
        seen.lock().unwrap()[0],
        format!("{}|7|4|25.0", outcome.damage_id())
    );
    assert_eq!(seen.lock().unwrap()[1], "25.0");
}
