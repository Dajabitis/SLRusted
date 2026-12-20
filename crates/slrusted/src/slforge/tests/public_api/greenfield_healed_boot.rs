use super::*;
use crate::slforge::greenfield::healed_probe::take_crossings;
use sl_plugin_api::PlayerHealed;
use std::sync::Mutex;

fn canonical(event: PlayerHealed) -> String {
    let bytes = [
        &event.connection_id.to_le_bytes()[..],
        &event.net_id.to_le_bytes(),
        &event.player_id.to_le_bytes(),
        &event.player_incarnation.to_le_bytes(),
        &event.amount.to_le_bytes(),
        &event.health_after.to_le_bytes(),
    ]
    .concat();
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn set_health(f: &mut Harness, value: f32) {
    assert!(
        f.session
            .set_health(PLAYER, value, &f.players, &mut f.server, f.now)
    );
    assert_eq!(f.health(), value);
}

#[test]
#[ignore = "one private roster per process; run verify_healed_boot.py to score the actual ordered plugin witnesses"]
fn committed_heal_reaches_only_interested_generations_until_stop() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let count = |key| std::env::var(key).unwrap().parse::<usize>().unwrap();
    let plugins = count("SLFORGE_ARCH_PLUGINS");
    let subscriptions = count("SLFORGE_ARCH_SUBSCRIPTIONS");
    assert!(matches!(
        (plugins, subscriptions),
        (0, 0) | (1, 0) | (1, 1) | (5, 5)
    ));

    let (mut f, _) =
        Harness::with_managed_backend(false, sl_config::slforge::ManagedBackend::Greenfield);
    assert!(f.runtime.greenfield.is_some() && f.runtime.host.is_none());
    assert!(
        f.server.plugin_events().has_handlers::<PlayerHealed>(),
        "no installed Healed route"
    );
    let joined = f.connect();
    f.session.set_role(
        PLAYER,
        role::SCIENTIST,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
        &mut rand::thread_rng(),
    );
    assert!(f.health() > 65.0);
    f.runtime.flush_event_interest();
    let natives = Arc::new(Mutex::new(Vec::new()));
    let observations = Arc::clone(&natives);
    let watch = f
        .server
        .plugin_events()
        .subscribe(move |e: &mut PlayerHealed| {
            observations.lock().unwrap().push(*e);
        })
        .unwrap();
    assert!(take_crossings().is_empty());
    assert!(f.runtime.take_cost_snapshot().is_empty());
    set_health(&mut f, 40.0);
    set_health(&mut f, 40.0);
    assert!(natives.lock().unwrap().is_empty() && take_crossings().is_empty());

    set_health(&mut f, 65.0);
    set_health(&mut f, 65.0);
    let expected = PlayerHealed {
        connection_id: PLAYER,
        net_id: joined.net_id,
        player_id: joined.player_id,
        player_incarnation: f.session.plugin_player_incarnation(PLAYER),
        amount: 25.0,
        health_after: 65.0,
    };
    assert_eq!(&*natives.lock().unwrap(), &[expected]);
    let payload = canonical(expected);
    let crossings = take_crossings();
    if subscriptions == 0 {
        assert!(crossings.is_empty());
    } else {
        assert_eq!(crossings, vec![(true, 0, payload.clone())]);
    }

    let mut ids = Vec::new();
    for cost in f.runtime.take_cost_snapshot() {
        assert_eq!(
            (
                cost.operation.as_str(),
                cost.calls,
                cost.rejections,
                cost.dropped_records
            ),
            ("player_healed", 1, 0, 0)
        );
        ids.push(cost.plugin_id);
    }
    ids.sort();
    let expected_ids = (0..subscriptions)
        .map(|i| {
            if plugins == 1 {
                "conformance.healed".into()
            } else {
                format!("conformance.healed.{i:03}")
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(ids, expected_ids);
    println!(
        "GREENFIELD_BOOT_HEAL plugins={plugins} subscriptions={subscriptions} crossings={} payload={payload}",
        crossings.len()
    );

    f.runtime.shutdown_with_bus(f.server.plugin_events());
    assert!(f.runtime.shutdown && f.runtime.greenfield.is_none());
    assert!(!RUNTIME_ACTIVE.load(Ordering::Acquire));
    TOKENS.with(|tokens| assert!(tokens.borrow().is_empty()));
    set_health(&mut f, 70.0);
    assert_eq!(
        &*natives.lock().unwrap(),
        &[
            expected,
            PlayerHealed {
                amount: 5.0,
                health_after: 70.0,
                ..expected
            }
        ]
    );
    assert!(take_crossings().is_empty());
    assert!(f.server.plugin_events().unsubscribe(watch));
    assert!(!f.server.plugin_events().has_handlers::<PlayerHealed>());
    println!("GREENFIELD_BOOT_HEAL_STOP native=2 post_stop_crossings=0");
}
