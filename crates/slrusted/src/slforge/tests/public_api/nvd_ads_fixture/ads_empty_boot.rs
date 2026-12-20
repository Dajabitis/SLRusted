use super::*;
use crate::slforge::greenfield::take_ads_crossings;
use sl_plugin_api::FirearmAdsChanged;
use std::fmt::Write;
use std::sync::Mutex;

fn canonical(event: FirearmAdsChanged) -> String {
    let bytes = [
        &event.player_incarnation.to_le_bytes()[..],
        &event.connection_id.to_le_bytes(),
        &event.net_id.to_le_bytes(),
        &event.player_id.to_le_bytes(),
        &event.item_type.to_le_bytes(),
        &event.serial.to_le_bytes(),
        &[u8::from(event.aimed), 0],
    ];
    let mut output = String::new();
    for byte in bytes.into_iter().flatten() {
        write!(output, "{byte:02x}").unwrap();
    }
    output
}

#[test]
#[ignore = "run verify_ads_empty_boot.py with the exact installed and compatibility Host products"]
fn committed_ads_respects_only_a_proven_sealed_empty_roster() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let case = std::env::var("SLFORGE_ADS_EMPTY_CASE").unwrap();
    let (forward, subscribed) = match case.as_str() {
        "sealed-empty" | "sealed-refused" => (false, false),
        "old-short-empty" | "old-wide-empty" | "live-idle" => (true, false),
        "live-subscribed" => (true, true),
        _ => panic!("unexpected case: {case}"),
    };
    let (mut game, _) =
        Harness::with_managed_backend(false, sl_config::slforge::ManagedBackend::Greenfield);
    assert!(game.runtime.greenfield.is_some() && game.runtime.host.is_none());
    assert_eq!(
        game.server
            .plugin_events()
            .has_handlers::<FirearmAdsChanged>(),
        forward
    );
    let joined = game.connect();
    assign(&mut game, role::SCIENTIST);
    let gun = Com18::equip(&mut game, pb1_com18_ads_module());
    game.runtime.flush_event_interest();
    assert_eq!(take_ads_crossings(), 0);
    assert!(game.runtime.take_cost_snapshot().is_empty());

    let native = Arc::new(Mutex::new(Vec::new()));
    let observations = Arc::clone(&native);
    let watch = game
        .server
        .plugin_events()
        .subscribe(move |event: &mut FirearmAdsChanged| {
            observations.lock().unwrap().push(*event);
        })
        .unwrap();
    gun.request(&mut game, true);
    assert!(native.lock().unwrap().is_empty());
    assert_eq!(take_ads_crossings(), 0);
    game.tick(0.1);
    assert!(gun.aimed(&game));
    gun.commit(&mut game, true); // duplicate input is not a transition
    gun.commit(&mut game, false);
    let first = FirearmAdsChanged {
        connection_id: PLAYER,
        net_id: joined.net_id,
        player_id: joined.player_id,
        player_incarnation: game.session.plugin_player_incarnation(PLAYER),
        serial: gun.serial,
        item_type: item::GUN_COM18,
        aimed: true,
    };
    let second = FirearmAdsChanged {
        aimed: false,
        ..first
    };
    assert_eq!(&*native.lock().unwrap(), &[first, second]);
    let crossed = take_ads_crossings();
    assert_eq!(crossed, if forward { 2 } else { 0 });
    let costs = game.runtime.take_cost_snapshot();
    if subscribed {
        let [cost] = costs.as_slice() else {
            panic!("expected exactly one subscribing generation")
        };
        assert_eq!(
            (cost.plugin_id.as_str(), cost.operation.as_str(), cost.calls),
            ("conformance.ads.000", "firearm_ads_changed", 2)
        );
        assert_eq!((cost.rejections, cost.dropped_records), (0, 0));
    } else {
        assert!(costs.is_empty());
    }
    println!(
        "GREENFIELD_ADS_EMPTY case={case} crossed={crossed} first={} second={}",
        canonical(first),
        canonical(second)
    );

    game.runtime.shutdown_with_bus(game.server.plugin_events());
    assert!(game.runtime.shutdown && game.runtime.greenfield.is_none());
    assert!(!RUNTIME_ACTIVE.load(Ordering::Acquire));
    TOKENS.with(|tokens| assert!(tokens.borrow().is_empty()));
    gun.commit(&mut game, true);
    assert_eq!(&*native.lock().unwrap(), &[first, second, first]);
    assert_eq!(take_ads_crossings(), 0);
    assert!(game.server.plugin_events().unsubscribe(watch));
    assert!(
        !game
            .server
            .plugin_events()
            .has_handlers::<FirearmAdsChanged>()
    );
    println!("GREENFIELD_ADS_EMPTY_STOP native=3 managed_after=0");
}
