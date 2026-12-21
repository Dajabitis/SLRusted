use super::*;
use sl_config::slforge::ManagedBackend;
use sl_game::escape::Scenario;
use sl_game::inventory::item_event::{DROP_ROLE_CHANGE, SOURCE_ESCAPE_RECLAIM};
use sl_plugin_api::{BeforeRoleChange, Cancellable, ItemDropped, ItemPickedUp, PlayerJoined};
use std::sync::Mutex;
use std::sync::atomic::AtomicUsize;

const EXIT: [f32; 3] = [-22.08, 296.0, -71.8];
const OUTSIDE: [f32; 3] = [-35.08, 296.0, -71.8];
const COIN_PICKUP_PREFAB: u32 = 3134959991;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Observed {
    Drop(ItemDropped),
    Pickup(ItemPickedUp),
}

fn install_coin_asset(game: &mut Harness) {
    let root = PathBuf::from(std::env::var_os("SLRUSTED_TEST_DATA").expect("pinned game data"));
    let map = MapGenData::load(root.join("world/mapgen.json")).unwrap();
    let facility = MapGenerator::new(&map).unwrap().generate(12345);
    let room = facility
        .rooms
        .iter()
        .find(|room| room.prefab == "SurfaceZone_ArtPass")
        .expect("pinned PB1 surface exit");
    assert_eq!(room.position, [0.0, 300.0, 0.0]);
    assert_eq!(room.rotation, [0.0, 0.0, 0.0, 1.0]);
    assert_eq!(
        Scenario::for_player(role::CLASS_D, EXIT, 10.0),
        Some(Scenario::ClassD)
    );
    assert_eq!(Scenario::for_player(role::CLASS_D, OUTSIDE, 11.0), None);
    let templates =
        sl_proto::Templates::load(&game.schema, &root.join("world/identities.json")).unwrap();
    let db = sl_world::ItemDatabase::load(
        root.join("world/items.json"),
        root.join("schema/schema.json"),
    )
    .unwrap();
    let available = db.available(0);
    let coin = available.get(&item::COIN).expect("stock Coin");
    let asset = coin
        .pickup
        .as_ref()
        .and_then(|pickup| pickup.asset_id)
        .expect("stock CoinPickup");
    assert_eq!(asset, COIN_PICKUP_PREFAB);
    game.session.add_pickup_template(
        item::COIN,
        templates
            .prefabs
            .get(&asset)
            .expect("authored CoinPickup template")
            .clone(),
        Some(coin.weight.kg()),
    );
}

fn cost(game: &Harness, calls: u64) {
    let snapshot = game.runtime.take_cost_snapshot();
    let mut items: Vec<_> = snapshot
        .iter()
        .filter(|row| matches!(row.operation.as_str(), "item_dropped" | "item_picked_up"))
        .map(|row| {
            (
                row.plugin_id.as_str(),
                row.operation.as_str(),
                row.calls,
                row.rejections,
                row.dropped_records,
            )
        })
        .collect();
    items.sort_unstable();
    if calls == 0 {
        assert!(
            items.is_empty(),
            "unexpected managed item delivery: {items:?}"
        );
    } else {
        assert_eq!(
            items,
            [
                ("witness.drop", "item_dropped", calls, 0, 0),
                ("witness.pickup", "item_picked_up", calls, 0, 0),
            ]
        );
    }
}

fn assert_not_escaped(
    game: &Harness,
    serial: u16,
    trace: &Mutex<Vec<Observed>>,
    prefix: &[Observed],
) {
    assert_eq!(game.session.role(PLAYER).unwrap().role, role::CLASS_D);
    assert_eq!(game.session.inventory_items(PLAYER), [(serial, item::COIN)]);
    assert!(
        !game
            .session
            .pickup_views(&game.world)
            .iter()
            .any(|entry| entry.serial == serial)
    );
    assert_eq!(trace.lock().unwrap().as_slice(), prefix);
}

fn perform_escape(
    game: &mut Harness,
    actor: &PlayerJoined,
    trace: &Mutex<Vec<Observed>>,
    prefix: &[Observed],
    active: bool,
) -> (ItemDropped, ItemPickedUp) {
    game.session.set_role(
        PLAYER,
        role::CLASS_D,
        &game.players,
        &mut game.world,
        &mut game.server,
        game.now,
        &mut rand::thread_rng(),
    );
    let serial = game
        .session
        .plugin_give_item(
            PLAYER,
            item::COIN,
            0,
            &game.players,
            &mut game.world,
            &mut game.server,
            game.now,
        )
        .expect("stock Coin in the escaping player's inventory");
    assert_ne!(serial, 0);
    assert!(
        game.session
            .teleport(PLAYER, EXIT, &mut game.server, game.now)
    );
    game.tick(0.125);
    assert_not_escaped(game, serial, trace, prefix);
    assert!(
        game.session
            .teleport(PLAYER, OUTSIDE, &mut game.server, game.now)
    );
    game.tick(10.0);
    assert_not_escaped(game, serial, trace, prefix);

    let vetoes = Arc::new(AtomicUsize::new(0));
    let seen = Arc::clone(&vetoes);
    let veto = game
        .server
        .plugin_events()
        .subscribe(move |event: &mut BeforeRoleChange| {
            seen.fetch_add(1, Ordering::Relaxed);
            Cancellable::cancel(event);
        })
        .unwrap();
    assert!(
        game.session
            .teleport(PLAYER, EXIT, &mut game.server, game.now)
    );
    game.tick(0.05);
    assert_eq!(
        vetoes.load(Ordering::Relaxed),
        1,
        "eligible exit must reach the native role veto"
    );
    assert_not_escaped(game, serial, trace, prefix);
    assert!(game.server.plugin_events().unsubscribe(veto));
    cost(game, 0);

    if active {
        println!("SLFORGE_ESCAPE_COMMIT:begin");
    }
    // Only the real ordinary owner update commits escape; no helper dispatch.
    game.tick(0.05);
    assert_eq!(
        game.session.role(PLAYER).unwrap().role,
        role::CHAOS_CONSCRIPT
    );
    assert_eq!(
        game.session
            .inventory_items(PLAYER)
            .iter()
            .filter(|&&entry| entry == (serial, item::COIN))
            .count(),
        1
    );
    let rows = trace.lock().unwrap();
    assert_eq!(rows.len(), prefix.len() + 2);
    assert_eq!(&rows[..prefix.len()], prefix);
    let [Observed::Drop(drop), Observed::Pickup(pickup)] = &rows[prefix.len()..] else {
        panic!("escape must emit one Drop before one Pickup: {rows:?}");
    };
    let incarnation = game.session.plugin_player_incarnation(PLAYER);
    assert!(actor.net_id != 0 && incarnation != 0 && drop.pickup_net_id != 0);
    assert_eq!(
        (
            drop.connection_id,
            drop.net_id,
            drop.player_id,
            drop.player_incarnation,
            drop.serial,
            drop.item_type,
            drop.reason
        ),
        (
            PLAYER,
            actor.net_id,
            actor.player_id,
            incarnation,
            u32::from(serial),
            item::COIN,
            DROP_ROLE_CHANGE
        )
    );
    assert_eq!(
        (
            pickup.connection_id,
            pickup.net_id,
            pickup.player_id,
            pickup.player_incarnation,
            pickup.serial,
            pickup.item_type,
            pickup.pickup_net_id,
            pickup.from_locker,
            pickup.source
        ),
        (
            PLAYER,
            actor.net_id,
            actor.player_id,
            incarnation,
            u32::from(serial),
            item::COIN,
            drop.pickup_net_id,
            false,
            SOURCE_ESCAPE_RECLAIM
        )
    );
    assert!(game.world.get(drop.pickup_net_id).is_none());
    assert!(
        !game
            .session
            .pickup_views(&game.world)
            .iter()
            .any(|entry| entry.serial == serial)
    );
    if active {
        println!("SLFORGE_ESCAPE_COMMIT:end");
    }
    (*drop, *pickup)
}

fn fields((drop, pickup): (ItemDropped, ItemPickedUp)) -> serde_json::Value {
    serde_json::json!({
        "connection_id": drop.connection_id,
        "net_id": drop.net_id,
        "player_id": drop.player_id,
        "incarnation": drop.player_incarnation,
        "serial": drop.serial,
        "item_type": drop.item_type,
        "pickup_net_id": drop.pickup_net_id,
        "reason": drop.reason,
        "source": pickup.source,
        "from_locker": pickup.from_locker,
    })
}

#[test]
#[ignore = "run verify_escape_reclaim_boot.py with both witness entrypoints and pinned products"]
fn escape_reclaims_the_same_coin_after_drop_once_at_commit_and_after_stop() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let case = std::env::var("SLFORGE_ESCAPE_CASE").expect("private EscapeReclaim case");
    let (backend, witnessed) = match case.as_str() {
        "named" => (ManagedBackend::Named, true),
        "green" => (ManagedBackend::Greenfield, true),
        "green-empty" => (ManagedBackend::Greenfield, false),
        _ => panic!("unexpected case: {case}"),
    };
    let (mut game, _) = Harness::with_managed_backend(false, backend);
    assert_eq!(
        game.runtime.host.is_some(),
        backend == ManagedBackend::Named
    );
    assert_eq!(
        game.runtime.greenfield.is_some(),
        backend == ManagedBackend::Greenfield
    );
    let routes = [
        game.server.plugin_events().has_handlers::<ItemDropped>(),
        game.server.plugin_events().has_handlers::<ItemPickedUp>(),
    ];
    assert_eq!(
        routes, [witnessed; 2],
        "measure before native observers are registered"
    );
    install_coin_asset(&mut game);
    let actor = game.connect();
    game.server.set_ready(PLAYER);
    let trace = Arc::new(Mutex::new(Vec::new()));
    let mirror = Arc::clone(&trace);
    let drop = game
        .server
        .plugin_events()
        .subscribe(move |event: &mut ItemDropped| {
            mirror.lock().unwrap().push(Observed::Drop(*event));
        })
        .unwrap();
    let mirror = Arc::clone(&trace);
    let pickup = game
        .server
        .plugin_events()
        .subscribe(move |event: &mut ItemPickedUp| {
            mirror.lock().unwrap().push(Observed::Pickup(*event));
        })
        .unwrap();

    let first = perform_escape(&mut game, &actor, &trace, &[], true);
    let managed_calls_each = u64::from(witnessed);
    cost(&game, managed_calls_each);
    let earlier = [Observed::Drop(first.0), Observed::Pickup(first.1)];
    game.tick(0.125);
    assert_eq!(trace.lock().unwrap().as_slice(), &earlier);
    cost(&game, 0);

    game.runtime.shutdown_with_bus(game.server.plugin_events());
    assert!(
        game.runtime.shutdown && game.runtime.host.is_none() && game.runtime.greenfield.is_none()
    );
    assert!(!RUNTIME_ACTIVE.load(Ordering::Acquire));
    TOKENS.with(|tokens| assert!(tokens.borrow().is_empty()));
    let second = perform_escape(&mut game, &actor, &trace, &earlier, false);
    assert_ne!(second.0.serial, first.0.serial);
    assert_ne!(second.0.pickup_net_id, first.0.pickup_net_id);
    assert!(game.server.plugin_events().unsubscribe(drop));
    assert!(game.server.plugin_events().unsubscribe(pickup));
    assert!(!game.server.plugin_events().has_handlers::<ItemDropped>());
    assert!(!game.server.plugin_events().has_handlers::<ItemPickedUp>());

    let receipt = serde_json::json!({
        "case": case,
        "managed_routes_at_start": routes,
        "managed_calls_each": managed_calls_each,
        "native_before_stop": fields(first),
        "native_after_stop": fields(second),
    });
    println!("SLFORGE_ESCAPE_RECLAIM_BOOT={receipt}");
}

mod player_escaped_named_fixture;
