use super::*;

const OWNER_WORK: &str = "witness.owner-work";

fn drain_phase(game: &mut Harness) {
    game.runtime.drain_owner_work_in_command_phase(
        &mut game.session,
        &mut game.world,
        &mut game.doors,
        &mut game.server,
        &game.players,
        game.now,
    );
}

#[test]
#[ignore = "isolated Greenfield boot with pinned OwnerWorkWitness package; run under a bounded external process"]
fn greenfield_owner_drain_retries_same_work_after_denied_publication() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let (mut game, _) = Harness::with_map_options(false);
    assert!(game.runtime.greenfield.is_some());
    let api = Rc::clone(
        game.runtime
            .game_api
            .as_ref()
            .expect("installed Greenfield Game API"),
    );
    assert!(
        game.runtime.has_pending_work(),
        "fixture did not enqueue during OnEnabled"
    );
    assert!(
        game.runtime.take_cost_snapshot().is_empty(),
        "work already ran"
    );

    // Exercise the real automatic Rust drain and actual publication exclusion,
    // not a fake queue or a hand-coded check of whether to run callbacks.
    for _ in 0..3 {
        let held = api.borrow_mut();
        assert_eq!(
            held.state.load(Ordering::Acquire),
            ApiState::Unavailable as u8
        );
        drain_phase(&mut game);
        assert!(
            game.runtime.has_pending_work(),
            "blocked publication consumed or lost the post"
        );
        assert!(
            game.runtime.take_cost_snapshot().is_empty(),
            "blocked publication started work"
        );
        assert_eq!(
            held.state.load(Ordering::Acquire),
            ApiState::Unavailable as u8
        );
    }

    // Releasing the borrow does not itself execute work. Only the next admitted
    // automatic pump can consume the same post; a preempted pump may defer.
    assert!(game.runtime.has_pending_work());
    assert!(game.runtime.take_cost_snapshot().is_empty());
    let mut drained = false;
    for _ in 0..32 {
        drain_phase(&mut game);
        let view = api.borrow();
        assert_eq!(
            view.state.load(Ordering::Acquire),
            ApiState::Unavailable as u8
        );
        assert!(view.session.is_null() && view.world.is_null() && view.players.is_null());
        drop(view);
        if !game.runtime.has_pending_work() {
            drained = true;
            break;
        }
    }
    assert!(
        drained,
        "owner work was never retried after publication reopened"
    );
    let costs = game.runtime.take_cost_snapshot();
    assert_eq!(costs.len(), 1);
    let cost = &costs[0];
    assert_eq!(
        (
            cost.plugin_id.as_str(),
            cost.operation.as_str(),
            cost.calls,
            cost.rejections,
            cost.dropped_records
        ),
        (OWNER_WORK, "owner_work", 1, 0, 0)
    );
    drain_phase(&mut game);
    assert!(!game.runtime.has_pending_work());
    assert!(
        game.runtime.take_cost_snapshot().is_empty(),
        "unexpected second callback"
    );

    game.runtime.shutdown_with_bus(game.server.plugin_events());
    assert!(game.runtime.shutdown && game.runtime.greenfield.is_none());
    println!("GREENFIELD_OWNER_WORK_PUBLICATION_RETRY denied=3 calls=1 dropped=0");
}

#[test]
#[ignore = "isolated Greenfield boot with pinned OwnerWorkWitness package; run under a bounded external process"]
fn greenfield_owner_drain_retries_same_work_after_owner_scope_rejection() {
    use crate::{OwnerQueueAdmission, owner_queue_admission};
    use sl_dependencies::{AccessViolation, OwnerToken};

    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let (mut game, _) = Harness::with_map_options(false);
    assert!(game.runtime.greenfield.is_some());
    assert!(
        game.runtime.has_pending_work(),
        "fixture did not enqueue during OnEnabled"
    );
    assert!(
        game.runtime.take_cost_snapshot().is_empty(),
        "work already ran"
    );

    let owner = OwnerToken::new();
    let missing = crate::tick_runtime::TickRuntime::owner_command_fixture(true);
    for (restart_at, physics_settled) in [(Some(3.2), true), (None, false)] {
        assert!(matches!(
            owner_queue_admission(restart_at, physics_settled, Some(&missing), &owner, || {
                panic!("an unavailable world must not even poll managed work")
            }),
            OwnerQueueAdmission::Deferred
        ));
    }
    assert!(game.runtime.has_pending_work());
    assert!(game.runtime.take_cost_snapshot().is_empty());

    assert!(matches!(
        owner_queue_admission(None, true, Some(&missing), &owner, || game
            .runtime
            .has_pending_work()),
        OwnerQueueAdmission::ScopeRejected(AccessViolation::UnknownSystem(_))
    ));
    assert!(
        game.runtime.has_pending_work(),
        "scope rejection lost the same post"
    );
    assert!(
        game.runtime.take_cost_snapshot().is_empty(),
        "scope rejection ran a callback"
    );
    drop(missing);

    let installed = crate::tick_runtime::TickRuntime::owner_command_fixture(false);
    let mut drained = false;
    for _ in 0..32 {
        match owner_queue_admission(None, true, Some(&installed), &owner, || {
            game.runtime.has_pending_work()
        }) {
            OwnerQueueAdmission::Eligible(Some(_scope)) => drain_phase(&mut game),
            _ => panic!("a valid OwnerScope did not admit its pending post"),
        }
        if !game.runtime.has_pending_work() {
            drained = true;
            break;
        }
    }
    assert!(
        drained,
        "owner work was never retried after scope admission"
    );
    let costs = game.runtime.take_cost_snapshot();
    assert_eq!(costs.len(), 1);
    let cost = &costs[0];
    assert_eq!(
        (
            cost.plugin_id.as_str(),
            cost.operation.as_str(),
            cost.calls,
            cost.rejections,
            cost.dropped_records
        ),
        (OWNER_WORK, "owner_work", 1, 0, 0)
    );
    assert!(matches!(
        owner_queue_admission(None, true, Some(&installed), &owner, || game
            .runtime
            .has_pending_work()),
        OwnerQueueAdmission::Deferred
    ));
    assert!(
        game.runtime.take_cost_snapshot().is_empty(),
        "unexpected second callback"
    );

    game.runtime.shutdown_with_bus(game.server.plugin_events());
    assert!(game.runtime.shutdown && game.runtime.greenfield.is_none());
    println!(
        "GREENFIELD_OWNER_WORK_SCOPE_RETRY gate_restart=deferred gate_physics=deferred scope=unknown_system calls=1 dropped=0"
    );
}
