//! Q-05: native ON witness with a managed NextGen pre handler and a legacy subscriber.
//! Registration is witness-only; see NextGenNativeWitness and verify_nextgen_native_on.py.
use super::*;
use sl_plugin_api::{AfterDamage, BeforeDamage, Cancellable};
use std::sync::{Arc, Mutex};

#[test]
#[ignore = "isolated native ON witness; use the pinned verify_nextgen_native_on.py scorer"]
fn nextgen_native_on_applies_pre_and_posts_once() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    assert_eq!(
        std::env::var("SLFORGE_NEXTGEN_Q05").as_deref(),
        Ok("on"),
        "use the dedicated Q-05 scorer"
    );
    for flag in [
        "SLFORGE_NEXTGEN_BEFORE_DAMAGE",
        "SLFORGE_PRIVATE_BEFORE_DAMAGE",
        "SLFORGE_PRIVATE_AFTER_DAMAGE",
    ] {
        assert_eq!(std::env::var(flag).as_deref(), Ok("1"), "{flag}");
    }

    let (mut game, _) = Harness::with_map_options(false);
    let offer = game
        .runtime
        .greenfield
        .as_ref()
        .and_then(|owner| owner.before_damage_probe_offer())
        .expect("native v2 BeforeDamage plus AfterDamage offer");
    let (offer_bytes, offer_pre, _) = offer;
    assert!(
        offer_bytes >= 688,
        "Q-05 requires the tail-bearing 688-byte event table, got {offer_bytes}"
    );
    assert!(offer_pre, "the native BeforeDamage callback row is absent");
    assert!(
        game.server.plugin_events().has_handlers::<BeforeDamage>(),
        "no BeforeDamage subscriber was installed"
    );

    let joined = game.connect();
    game.session.config.spawn_protect.enabled = false;
    game.session.set_role(
        PLAYER,
        role::SCIENTIST,
        &game.players,
        &mut game.world,
        &mut game.server,
        game.now,
        &mut rand::thread_rng(),
    );
    let incarnation = game.session.plugin_player_incarnation(PLAYER);
    let net_id = joined.net_id;
    let player_id = joined.player_id;
    assert_ne!(incarnation, 0);
    let health_before = game.health();
    assert!(health_before > 25.0);

    let record = Arc::new(Mutex::new(Vec::new()));
    let observations = Arc::clone(&record);
    let before_observer = game
        .server
        .plugin_events()
        .subscribe_with_priority(None, -10, move |e: &mut BeforeDamage| {
            assert_eq!(
                (
                    e.victim(),
                    e.victim_net_id(),
                    e.victim_player_id(),
                    e.victim_incarnation()
                ),
                (PLAYER, net_id, player_id, incarnation)
            );
            observations
                .lock()
                .unwrap()
                .push((e.damage(), e.is_cancelled(), e.damage_id()));
        })
        .unwrap();

    let after_record = Arc::new(Mutex::new(Vec::new()));
    let after_observations = Arc::clone(&after_record);
    let after_observer = game
        .server
        .plugin_events()
        .subscribe_with_priority(None, 0, move |e: &mut AfterDamage| {
            assert_eq!(
                (
                    e.victim,
                    e.victim_net_id,
                    e.victim_player_id,
                    e.victim_incarnation
                ),
                (PLAYER, net_id, player_id, incarnation)
            );
            after_observations.lock().unwrap().push((
                e.damage_id,
                e.original_amount,
                e.applied_amount,
                e.killed,
                e.victim,
            ));
        })
        .unwrap();

    game.damage(10.0);
    let health_after = game.health();

    assert_eq!(
        health_after,
        health_before - 5.0,
        "managed NextGen (10->8) and legacy (8->5) must commit exactly once"
    );
    let before = record.lock().unwrap().clone();
    let after = after_record.lock().unwrap().clone();
    assert_eq!(before.len(), 1, "exactly one native BeforeDamage crossing");
    assert_eq!(after.len(), 1, "exactly one native AfterDamage emission");
    let (damage, cancelled, before_id) = before[0];
    let (after_id, original, applied, killed, after_victim) = after[0];
    assert_eq!(
        damage, 5.0,
        "the native pre event must see the legacy-adjusted amount"
    );
    assert!(!cancelled, "the witness handlers must not veto the hit");
    assert_ne!(before_id, 0, "the v2 admission id must be issued");
    assert_eq!(
        after_id, before_id,
        "pre and post must correlate by damage id"
    );
    assert_eq!(
        original, 10.0,
        "the native admission amount must be preserved"
    );
    assert_eq!(
        applied, 5.0,
        "the committed amount must match the final pre amount"
    );
    assert!(!killed);
    assert_eq!(after_victim, PLAYER);

    assert!(game.server.plugin_events().unsubscribe(before_observer));
    assert!(game.server.plugin_events().unsubscribe(after_observer));
    game.runtime.shutdown_with_bus(game.server.plugin_events());
    assert!(game.runtime.shutdown && game.runtime.greenfield.is_none());

    println!(
        "SLFORGE_NEXTGEN_Q05={}",
        serde_json::json!({
            "mode": "native-on",
            "nextgen_flag": "on",
            "offer_bytes": offer_bytes,
            "offer_pre_registered": offer_pre,
            "health_before": health_before,
            "health_after": health_after,
            "before": [damage, cancelled, before_id],
            "after": [after_id, original, applied, killed, after_victim],
        })
    );
}
