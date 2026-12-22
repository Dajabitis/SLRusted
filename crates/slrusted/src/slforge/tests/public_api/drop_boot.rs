use super::*;
use mirror_proto::NetworkWriter;
use sl_game::inventory::item_event::DROP_VOLUNTARY;
use sl_plugin_api::{ItemDropped, PlayerJoined};
use std::sync::Mutex;

fn request(game: &mut Harness, serial: u16) -> bool {
    let mut payload = NetworkWriter::new();
    payload.write_u16(serial);
    payload.write_bool(false);
    // The production command handler, not the SDK wrapper that drains immediately.
    game.session.on_drop(
        PLAYER,
        payload.as_bytes(),
        &game.players,
        &mut game.world,
        &mut game.server,
        game.now,
    )
}

fn check_cost(game: &Harness, calls: u64) {
    let rows = game.runtime.take_cost_snapshot();
    let costs: Vec<_> = rows
        .iter()
        .filter(|row| row.operation == "item_dropped")
        .collect();
    if calls == 0 {
        assert!(
            costs.is_empty(),
            "drop delivery occurred in the wrong phase"
        );
    } else {
        let [row] = costs.as_slice() else {
            panic!("expected exactly one drop cost row");
        };
        assert_eq!(
            (
                row.plugin_id.as_str(),
                row.calls,
                row.rejections,
                row.dropped_records
            ),
            ("witness.drop", calls, 0, 0)
        );
    }
}

fn pickups(game: &Harness, serial: u16) -> Vec<u32> {
    game.session
        .pickup_views(&game.world)
        .into_iter()
        .filter(|entry| entry.serial == serial)
        .map(|entry| {
            assert_eq!(entry.item_type, item::MEDKIT);
            entry.net_id
        })
        .collect()
}

fn commit_request(
    game: &mut Harness,
    player: &PlayerJoined,
    observed: &Mutex<Vec<ItemDropped>>,
    earlier: &[ItemDropped],
) -> ItemDropped {
    assert_eq!(observed.lock().unwrap().as_slice(), earlier);
    check_cost(game, 0);
    let serial = game
        .session
        .plugin_give_item(
            PLAYER,
            item::MEDKIT,
            0,
            &game.players,
            &mut game.world,
            &mut game.server,
            game.now,
        )
        .expect("stock Medkit");
    let before = game.session.inventory_items(PLAYER);
    assert!(serial != 0 && before.contains(&(serial, item::MEDKIT)));
    assert!(pickups(game, serial).is_empty());
    assert!(request(game, serial));
    let after = game.session.inventory_items(PLAYER);
    let expected: Vec<_> = before
        .into_iter()
        .filter(|entry| entry.0 != serial)
        .collect();
    assert_eq!(
        after, expected,
        "normal drop removes exactly the input serial"
    );
    let ids = pickups(game, serial);
    let [id] = ids.as_slice() else {
        panic!("normal drop must spawn exactly one pickup");
    };
    assert!(*id != 0 && game.world.get(*id).is_some());
    assert_eq!(
        observed.lock().unwrap().as_slice(),
        earlier,
        "dispatch before normal frame drain"
    );
    check_cost(game, 0);
    ItemDropped {
        connection_id: PLAYER,
        net_id: player.net_id,
        player_id: player.player_id,
        player_incarnation: game.session.plugin_player_incarnation(PLAYER),
        serial: u32::from(serial),
        item_type: item::MEDKIT,
        pickup_net_id: *id,
        reason: DROP_VOLUNTARY,
    }
}

fn fields(event: &ItemDropped) -> serde_json::Value {
    serde_json::json!({
        "connection_id": event.connection_id,
        "net_id": event.net_id,
        "player_id": event.player_id,
        "incarnation": event.player_incarnation,
        "serial": event.serial,
        "item_type": event.item_type,
        "pickup_net_id": event.pickup_net_id,
        "reason": event.reason,
    })
}

#[test]
#[ignore = "run verify_item_drop_boot.py with exact Named and Greenfield products"]
fn committed_normal_drop_is_delivered_on_first_owner_tick_and_survives_managed_stop() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let case = std::env::var("SLFORGE_DROP_CASE").expect("private drop case");
    let witnessed = match case.as_str() {
        "green" => true,
        "green-empty" => false,
        _ => panic!("unexpected case: {case}"),
    };
    let (mut game, _) = Harness::with_map_options(false);
    assert!(game.runtime.greenfield.is_some());
    let had_managed_route = game.server.plugin_events().has_handlers::<ItemDropped>();
    assert_eq!(
        had_managed_route, witnessed,
        "measure before the native witness registers"
    );
    let player = game.connect();
    game.session.set_role(
        PLAYER,
        role::CLASS_D,
        &game.players,
        &mut game.world,
        &mut game.server,
        game.now,
        &mut rand::thread_rng(),
    );
    game.tick(0.125);
    let incarnation = game.session.plugin_player_incarnation(PLAYER);
    assert!(player.net_id != 0 && incarnation != 0);
    check_cost(&game, 0);

    let observed = Arc::new(Mutex::new(Vec::new()));
    let mirror = Arc::clone(&observed);
    let native = game
        .server
        .plugin_events()
        .subscribe(move |event: &mut ItemDropped| {
            mirror.lock().unwrap().push(*event);
        })
        .unwrap();

    let first = commit_request(&mut game, &player, &observed, &[]);
    assert_eq!(first.player_incarnation, incarnation);
    println!("SLFORGE_DROP_BOUNDARY:first-owner-tick-begin");
    game.tick(0.125);
    assert_eq!(
        &*observed.lock().unwrap(),
        &[first],
        "the first owner tick must publish the committed row"
    );
    let managed_calls = u64::from(witnessed);
    check_cost(&game, managed_calls);
    println!("SLFORGE_DROP_BOUNDARY:first-owner-tick-end");

    let inventory = game.session.inventory_items(PLAYER);
    assert!(
        request(&mut game, first.serial as u16),
        "unknown serial is handled and ignored"
    );
    assert_eq!(game.session.inventory_items(PLAYER), inventory);
    assert_eq!(&*observed.lock().unwrap(), &[first]);
    check_cost(&game, 0);
    game.tick(0.125);
    assert_eq!(game.session.inventory_items(PLAYER), inventory);
    assert_eq!(
        &*observed.lock().unwrap(),
        &[first],
        "stale command must not emit a second drop"
    );
    assert_eq!(pickups(&game, first.serial as u16), [first.pickup_net_id]);
    check_cost(&game, 0);

    game.runtime.shutdown_with_bus(game.server.plugin_events());
    assert!(game.runtime.shutdown && game.runtime.greenfield.is_none());
    assert!(!RUNTIME_ACTIVE.load(Ordering::Acquire));
    TOKENS.with(|tokens| assert!(tokens.borrow().is_empty()));
    let second = commit_request(&mut game, &player, &observed, &[first]);
    assert_eq!(second.player_incarnation, incarnation);
    assert_ne!(first.serial, second.serial);
    assert_ne!(first.pickup_net_id, second.pickup_net_id);
    game.tick(0.125);
    assert_eq!(&*observed.lock().unwrap(), &[first, second]);
    assert!(game.server.plugin_events().unsubscribe(native));
    assert!(!game.server.plugin_events().has_handlers::<ItemDropped>());

    let receipt = serde_json::json!({
        "case": case,
        "managed_route_at_start": had_managed_route,
        "managed_calls": managed_calls,
        "native_before_stop": fields(&first),
        "native_after_stop": fields(&second),
        "quantity_before_stop": 1,
        "quantity_after_stop": 1,
    });
    println!("SLFORGE_ITEM_DROP_BOOT={receipt}");
}
