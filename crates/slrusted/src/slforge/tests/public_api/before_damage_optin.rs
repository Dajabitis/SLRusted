//! Isolated mixed-provider test of the existing reserved staged-decision slot.
use super::*;
use crate::slforge::greenfield::take_before_damage_crossings;
use sl_config::slforge::ManagedBackend;
use sl_plugin_api::{BeforeDamage, Cancellable};
use std::sync::Mutex;

#[test]
#[ignore = "isolated offline case; use the pinned BeforeDamage opt-in scorer"]
fn before_damage_optin_rejects_bad_managed_proposal_atomically() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let case = std::env::var("SLFORGE_BEFORE_DAMAGE_CASE").expect("private decision case");
    if case == "reject-old-provider" {
        assert_eq!(std::env::var("SLFORGE_PRIVATE_BEFORE_DAMAGE").as_deref(), Ok("1"));
        let error = std::panic::catch_unwind(|| Harness::with_managed_backend(false, ManagedBackend::Greenfield))
            .err().expect("explicit unsupported provider unexpectedly started");
        let text = error.downcast_ref::<String>().map(String::as_str)
            .or_else(|| error.downcast_ref::<&str>().copied()).unwrap_or_default();
        assert_eq!(text, "managed runtime"); // The raw scorer verifies the precise refusal diagnostic.
        assert!(!RUNTIME_ACTIVE.load(Ordering::Acquire));
        TOKENS.with(|tokens| assert!(tokens.borrow().is_empty()));
        assert_eq!(take_before_damage_crossings(), (0, 0));
        println!("SLFORGE_BEFORE_DAMAGE_UNSUPPORTED");
        return;
    }
    let (backend, has_policy, fault, offer) = match case.as_str() {
        "named" => (ManagedBackend::Named, true, false, None),
        "green48-optin" => (ManagedBackend::Greenfield, true, false, Some((48, true, false))),
        "green48-fault" => (ManagedBackend::Greenfield, true, true, Some((48, true, false))),
        "green48-optout" => (ManagedBackend::Greenfield, false, false, Some((48, true, false))),
        "green40-short" => (ManagedBackend::Greenfield, false, false, Some((40, false, false))),
        "green56-reserved" => (ManagedBackend::Greenfield, false, false, Some((56, false, true))),
        "current56-reserved" => (ManagedBackend::Greenfield, false, false, Some((56, false, true))),
        "current96-reserved" => (ManagedBackend::Greenfield, false, false, Some((96, false, true))),
        "current120-reserved" => (ManagedBackend::Greenfield, false, false, Some((120, false, true))),
        "current56-active" => (ManagedBackend::Greenfield, true, false, Some((56, true, true))),
        "current96-active" => (ManagedBackend::Greenfield, true, false, Some((96, true, true))),
        "current120-active" => (ManagedBackend::Greenfield, true, false, Some((120, true, true))),
        "current144-active" => (ManagedBackend::Greenfield, true, false, Some((144, true, true))),
        "current56-fault" => (ManagedBackend::Greenfield, true, true, Some((56, true, true))),
        "current56-idle" => (ManagedBackend::Greenfield, true, false, Some((56, true, true))),
        _ => panic!("unexpected case: {case}"),
    };
    let eligible = has_policy && case != "current56-idle";
    let (mut game, _) = Harness::with_managed_backend(false, backend);
    assert_eq!(game.runtime.host.is_some(), backend == ManagedBackend::Named);
    assert_eq!(game.runtime.greenfield.as_ref().and_then(|owner| owner.before_damage_probe_offer()), offer);
    assert_eq!(game.server.plugin_events().has_handlers::<BeforeDamage>(), has_policy);
    if case == "current144-active" {
        assert_eq!(std::env::var("SLFORGE_PRIVATE_ROUND_COHORT").as_deref(), Ok("1"));
        assert_eq!(std::env::var("SLFORGE_PRIVATE_BEFORE_DAMAGE").as_deref(), Ok("1"));
        let bus = game.server.plugin_events();
        assert!(bus.has_handlers::<sl_plugin_api::RoundStarted>());
        assert!(bus.has_handlers::<sl_plugin_api::RoundEnded>());
        assert!(bus.has_handlers::<sl_plugin_api::RoundRestarted>());
    }

    let joined = game.connect();
    game.session.config.spawn_protect.enabled = false;
    game.session.set_role(
        PLAYER, role::SCIENTIST, &game.players, &mut game.world, &mut game.server,
        game.now, &mut rand::thread_rng(),
    );
    let incarnation = game.session.plugin_player_incarnation(PLAYER);
    assert_ne!(incarnation, 0);
    let health = game.health();
    assert!(health > 25.0);
    assert_eq!(take_before_damage_crossings(), (0, 0));

    let record = Arc::new(Mutex::new(Vec::new()));
    let observations = Arc::clone(&record);
    let veto = game.server.plugin_events().subscribe_with_priority(None, 10, |e: &mut BeforeDamage| {
        if e.damage() == -1.0 || e.damage() == 37.0 {
            e.cancel();
        }
    }).unwrap();
    let observer = game.server.plugin_events().subscribe_with_priority(None, -10, move |e: &mut BeforeDamage| {
        assert_eq!((e.victim(), e.victim_net_id(), e.victim_player_id(), e.victim_incarnation()),
            (PLAYER, joined.net_id, joined.player_id, incarnation));
        assert_eq!(e.victim_role(), role::SCIENTIST);
        observations.lock().unwrap().push((e.damage(), e.is_cancelled()));
    }).unwrap();

    game.damage(10.0);
    let committed_amount = if eligible && !fault { 5.0 } else { 10.0 };
    assert_eq!(game.health(), health - committed_amount, "ordinary decision or atomic native fallback");
    let mut before = vec![(committed_amount, false)];
    if eligible {
        game.damage(99.0);
        before.push((99.0, true));
        assert_eq!(game.health(), health - committed_amount, "valid independent managed veto was lost");
    }
    game.damage(37.0);
    before.push((if eligible && !fault { 18.5 } else { 37.0 }, true));
    assert_eq!(game.health(), health - committed_amount, "sticky earlier native veto was lost");
    game.damage(-1.0);
    before.push((-1.0, true));
    assert_eq!(&*record.lock().unwrap(), &before);
    assert_eq!(game.health(), health - committed_amount, "vetoed sentinel changed health");
    let (crossings, faults) = take_before_damage_crossings();
    assert_eq!(crossings, if backend == ManagedBackend::Greenfield && has_policy { before.len() } else { 0 });
    assert_eq!(faults, if fault { 2 } else { 0 });
    let mut costs = game.runtime.take_cost_snapshot()
        .into_iter().filter(|cost| cost.operation == "before_damage");
    if eligible {
        let cost = costs.next().expect("real managed DamageModifier cost row");
        assert_eq!((cost.plugin_id.as_str(), cost.calls, cost.rejections, cost.dropped_records),
            ("conformance.damage", before.len() as u64, 0, 0));
    }
    assert!(costs.next().is_none());

    game.runtime.shutdown_with_bus(game.server.plugin_events());
    assert!(game.runtime.shutdown && game.runtime.host.is_none() && game.runtime.greenfield.is_none());
    assert!(!RUNTIME_ACTIVE.load(Ordering::Acquire));
    TOKENS.with(|tokens| assert!(tokens.borrow().is_empty()));
    game.damage(10.0);
    assert_eq!(game.health(), health - committed_amount - 10.0);
    assert_eq!(take_before_damage_crossings(), (0, 0));
    let mut expected = before.clone();
    expected.push((10.0, false));
    assert_eq!(&*record.lock().unwrap(), &expected);
    assert!(game.server.plugin_events().unsubscribe(observer));
    assert!(game.server.plugin_events().unsubscribe(veto));

    // The test counter tracks real Greenfield crossings; the managed cost row
    // above independently proves execution even if the Rust fault discards it.
    println!("SLFORGE_BEFORE_DAMAGE_OPTIN={}", serde_json::json!({
        "case": case, "offer": offer, "decisions": before,
        "greenfield_crossings": crossings, "injected_after_success": faults,
        "managed_calls": if eligible { expected.len() - 1 } else { 0 },
        "health_removed_before_stop": committed_amount,
        "health_removed_after_stop": 10.0, "native_after_stop": expected.last(),
    }));
}
