use super::*;
use mirror_proto::{NetworkWriter, message_id};
use sl_game::inventory::item_event::SOURCE_SEARCH;
use sl_game::pickups::SEARCH_REQUEST;
use sl_plugin_api::{ItemPickedUp, PlayerJoined};
use std::sync::Mutex;

fn request(game: &mut Harness, target: u32, request_id: u8) {
    let mut message = NetworkWriter::new();
    message.write_u8(request_id);
    message.write_u32(target);
    message.write_f64(game.now);
    message.write_f64(game.now);
    assert!(game.session.on_search(
        PLAYER,
        message_id(SEARCH_REQUEST),
        message.as_bytes(),
        &mut game.world,
        &mut game.server,
        game.now,
    ));
}

fn collect_search(
    game: &mut Harness,
    player: PlayerJoined,
    request_id: u8,
    observed: &Mutex<Vec<ItemPickedUp>>,
    earlier: &[ItemPickedUp],
) -> (ItemPickedUp, usize) {
    assert_eq!(observed.lock().unwrap().as_slice(), earlier);
    let position = game.session.role(PLAYER).expect("living player").position;
    let target = game
        .session
        .plugin_spawn_pickup(
            item::MEDKIT,
            position,
            [0.0, 0.0, 0.0, 1.0],
            &mut game.world,
            &mut game.server,
            game.now,
        )
        .expect("tracked stock Medkit pickup");
    assert_eq!(
        observed.lock().unwrap().as_slice(),
        earlier,
        "spawn notified a pickup"
    );
    let pickup = game
        .session
        .pickup_views(&game.world)
        .into_iter()
        .find(|pickup| pickup.net_id == target)
        .expect("spawned pickup has both a world object and a serial");
    assert_eq!(pickup.item_type, item::MEDKIT);
    assert!(!pickup.locked && target != 0 && pickup.serial != 0);
    let before = game.session.inventory_items(PLAYER);
    assert!(!before.iter().any(|&(serial, _)| serial == pickup.serial));
    let event = ItemPickedUp {
        connection_id: PLAYER,
        net_id: player.net_id,
        player_id: player.player_id,
        player_incarnation: game.session.plugin_player_incarnation(PLAYER),
        serial: u32::from(pickup.serial),
        item_type: pickup.item_type,
        pickup_net_id: target,
        from_locker: false,
        source: SOURCE_SEARCH,
    };

    request(game, target, request_id);
    assert_eq!(
        game.session.inventory_items(PLAYER),
        before,
        "request is not a transfer"
    );
    assert!(
        game.world.get(target).is_some(),
        "request removed the world pickup"
    );
    assert_eq!(
        observed.lock().unwrap().as_slice(),
        earlier,
        "request notified a pickup"
    );

    // Observe the actual search completion/drain tick. A single correct row
    // observed only after the loop would also accept a premature notification.
    let after = (0..60)
        .find_map(|_| {
            game.tick(0.1);
            let inventory = game.session.inventory_items(PLAYER);
            let in_inventory = inventory.iter().any(|&(serial, _)| serial == pickup.serial);
            let removed = game.world.get(target).is_none();
            assert_eq!(
                in_inventory, removed,
                "world and inventory transfer split across ticks"
            );
            let rows = observed.lock().unwrap();
            if !in_inventory {
                assert_eq!(
                    rows.as_slice(),
                    earlier,
                    "pickup notified before its transfer tick"
                );
                return None;
            }
            assert_eq!(
                rows.split_last(),
                Some((&event, earlier)),
                "commit tick must append exactly one matching pickup",
            );
            Some(inventory)
        })
        .expect("search never committed the original pickup");

    assert_eq!(
        after
            .iter()
            .filter(|&&entry| entry == (pickup.serial, item::MEDKIT))
            .count(),
        1
    );
    let quantity = after
        .len()
        .checked_sub(before.len())
        .expect("pickup cannot reduce inventory");
    assert_eq!(quantity, 1);
    assert!(
        before.iter().all(|entry| after.contains(entry)),
        "pickup displaced a prior item"
    );
    assert!(
        !game
            .session
            .pickup_views(&game.world)
            .iter()
            .any(|entry| entry.net_id == target)
    );
    (event, quantity)
}

fn fields(event: &ItemPickedUp) -> serde_json::Value {
    serde_json::json!({
        "connection_id": event.connection_id,
        "net_id": event.net_id,
        "player_id": event.player_id,
        "incarnation": event.player_incarnation,
        "serial": event.serial,
        "item_type": event.item_type,
        "pickup_net_id": event.pickup_net_id,
        "from_locker": event.from_locker,
        "source": event.source,
    })
}

#[test]
#[ignore = "run verify_item_pickup_boot.py with exact Named and Greenfield products"]
fn committed_search_pickup_is_delivered_once_and_survives_managed_stop() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let case = std::env::var("SLFORGE_PICKUP_CASE").expect("private pickup case");
    let witnessed = match case.as_str() {
        "green" => true,
        "green-empty" => false,
        _ => panic!("unexpected case: {case}"),
    };
    let (mut game, _) = Harness::with_map_options(false);
    assert!(game.runtime.greenfield.is_some());
    // This is measured BEFORE adding the test's native listener. In the
    // sealed-empty case there must be no managed pickup registration at all.
    let had_managed_route = game.server.plugin_events().has_handlers::<ItemPickedUp>();
    assert_eq!(had_managed_route, witnessed);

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
    let mut start_costs = game.runtime.take_cost_snapshot().into_iter();
    assert!(
        !start_costs.any(|cost| cost.operation == "item_picked_up"),
        "spawn is not a pickup"
    );

    let observed = Arc::new(Mutex::new(Vec::new()));
    let mirror = Arc::clone(&observed);
    let native = game
        .server
        .plugin_events()
        .subscribe(move |event: &mut ItemPickedUp| {
            mirror.lock().unwrap().push(*event);
        })
        .unwrap();

    let (first, quantity) = collect_search(&mut game, player, 7, &observed, &[]);
    assert_eq!(first.player_incarnation, incarnation);
    assert_eq!(&*observed.lock().unwrap(), &[first]);
    let inventory = game.session.inventory_items(PLAYER);
    game.tick(0.125); // Past normal search cadence; a consumed target still cannot transfer twice.
    assert_eq!(&*observed.lock().unwrap(), &[first]);
    request(&mut game, first.pickup_net_id, 8);
    assert_eq!(game.session.inventory_items(PLAYER), inventory);
    assert_eq!(&*observed.lock().unwrap(), &[first]);
    game.tick(0.6);
    assert_eq!(game.session.inventory_items(PLAYER), inventory);
    assert_eq!(&*observed.lock().unwrap(), &[first]);
    let costs = game.runtime.take_cost_snapshot();
    let pickup_costs: Vec<_> = costs
        .iter()
        .filter(|cost| cost.operation == "item_picked_up")
        .collect();
    let managed_calls = if witnessed {
        let [cost] = pickup_costs.as_slice() else {
            panic!("expected exactly one plugin cost row");
        };
        assert_eq!(
            (
                cost.plugin_id.as_str(),
                cost.calls,
                cost.rejections,
                cost.dropped_records
            ),
            ("witness.pickup", 1, 0, 0)
        );
        cost.calls
    } else {
        assert!(pickup_costs.is_empty());
        0
    };

    game.runtime.shutdown_with_bus(game.server.plugin_events());
    assert!(game.runtime.shutdown && game.runtime.greenfield.is_none());
    assert!(!RUNTIME_ACTIVE.load(Ordering::Acquire));
    TOKENS.with(|tokens| assert!(tokens.borrow().is_empty()));
    // Free this exact item so the second identical stimulus cannot be denied
    // by a role/category limit. Dropping is not a pickup.
    assert!(game.session.plugin_drop_item(
        PLAYER,
        first.serial as u16,
        &game.players,
        &mut game.world,
        &mut game.server,
        game.now,
    ));
    assert_eq!(&*observed.lock().unwrap(), &[first]);
    let (second, after_stop_quantity) = collect_search(&mut game, player, 9, &observed, &[first]);
    assert_eq!(second.player_incarnation, incarnation);
    assert_ne!(first.serial, second.serial);
    assert_ne!(first.pickup_net_id, second.pickup_net_id);
    assert_eq!(&*observed.lock().unwrap(), &[first, second]);
    assert!(game.server.plugin_events().unsubscribe(native));
    assert!(!game.server.plugin_events().has_handlers::<ItemPickedUp>());

    let receipt = serde_json::json!({
        "case": case,
        "managed_route_at_start": had_managed_route,
        "managed_calls": managed_calls,
        "native_before_stop": fields(&first),
        "native_after_stop": fields(&second),
        "quantity_before_stop": quantity,
        "quantity_after_stop": after_stop_quantity,
    });
    println!("SLFORGE_ITEM_PICKUP_BOOT={receipt}");
}
