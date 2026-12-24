// Strict fixture mode (REV-0601): a missing fixture must fail instead of
// reporting a silent PASS; the default developer run still records the skip.
macro_rules! strict_fixture_missing {
    () => {{
        assert_ne!(
            std::env::var("SLRUSTED_STRICT_FIXTURES").as_deref(),
            Ok("1"),
            "missing fixture under SLRUSTED_STRICT_FIXTURES=1"
        );
        eprintln!("skipped: missing fixture");
    }};
}
use mirror_proto::{Message, NetworkReader, NetworkWriter, message_id, unbatch, unpack};
use sl_game::{
    inventory::{Inventories, ItemData, item},
    pickups::{SEARCH_INVALIDATION, SEARCH_REQUEST, SEARCH_SESSION, Searches, instantiate_pickup},
    player::{PlayerConfig, PlayerFactory},
    players::Players,
    roles::PlayerRole,
};
use sl_mapgen::pickups::{PickupSource, SpawnedPickup};
use sl_net::{MirrorServer, ServerConfig, world::World};
use std::{collections::HashMap, path::Path, sync::Arc};

fn request(id: u8, target: u32) -> Vec<u8> {
    let mut w = NetworkWriter::new();
    w.write_u8(id)
        .write_u32(target)
        .write_f64(-100.0)
        .write_f64(-99.0);
    w.into_bytes()
}

#[test]
fn search_times_reserves_cancels_and_transfers_to_only_one_player() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    if !root.join("world/items.json").exists() {
        strict_fixture_missing!();
        return;
    }
    let schema = Arc::new(sl_proto::Schema::load(&root.join("schema/schema.json")).unwrap());
    let templates =
        sl_proto::Templates::load(&schema, &root.join("world/identities.json")).unwrap();
    let items_json = std::fs::read_to_string(root.join("world/items.json")).unwrap();
    let data = ItemData::parse(&items_json).unwrap();
    assert!(data.ammo.contains(&29), "9mm is ammo");
    assert!(!data.ammo.contains(&36), "body armor is not ammo");
    let mut inv = Inventories::new(data);
    let raw: serde_json::Value = serde_json::from_str(&items_json).unwrap();
    let asset = raw["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["item_type"] == 1)
        .unwrap()["pickup"]["asset_id"]
        .as_u64()
        .unwrap() as u32;
    let template = &templates.prefabs[&asset];
    let scp500_asset = raw["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["item_type"] == item::SCP500)
        .unwrap()["pickup"]["asset_id"]
        .as_u64()
        .unwrap() as u32;
    let scp500_template = &templates.prefabs[&scp500_asset];
    let mut world = World::new();
    let mut server = MirrorServer::new(ServerConfig::default());
    let factory =
        PlayerFactory::new(schema.clone(), &templates, PlayerConfig::default(), 0).unwrap();
    let mut players = Players::new(factory, "salt".into());
    players.spawn_host(&mut world, &mut server, 0.0).unwrap();
    let mut roles = HashMap::new();
    for conn in [1, 2] {
        server.on_connected(conn, 0.0);
        players
            .on_add_player(&mut world, &mut server, conn, 0.0)
            .unwrap()
            .unwrap();
        inv.grant_loadout(conn, 1, &players, &mut world, &mut server, 0.0);
        roles.insert(
            conn,
            PlayerRole {
                role: 1,
                position: [0.0; 3],
                ..PlayerRole::default()
            },
        );
    }
    let mut searches = Searches::with_schema(schema.clone());
    searches.add_template(item::SCP500, scp500_template.clone(), Some(0.3));
    let serial = inv.next_serial();
    let pickup = SpawnedPickup {
        item_type: 1,
        position: [0.0; 3],
        rotation: [0.0, 0.0, 0.0, 1.0],
        weight: Some(1.0),
        locked: false,
        source: PickupSource::Spawnpoint("test".into()),
        deferred: None,
    };
    let object = instantiate_pickup(
        &schema,
        template,
        &pickup,
        serial,
        &sl_game::waypoints::Waypoints::default(),
    )
    .unwrap();
    let id = world.spawn(&mut server, object, None, 0.0);
    searches.register(&world, id, template);
    while server.poll_transmit().is_some() {}
    assert!(searches.on_message(
        1,
        message_id(SEARCH_REQUEST),
        &request(7, id),
        &roles,
        &inv,
        &mut world,
        &mut server,
        1.0
    ));
    assert!(searches.on_message(
        2,
        message_id(SEARCH_REQUEST),
        &request(8, id),
        &roles,
        &inv,
        &mut world,
        &mut server,
        1.0
    ));
    server.broadcast(1.01, |_| vec![]);
    let mut promised = false;
    let mut rejected_competitor = false;
    while let Some(t) = server.poll_transmit() {
        for m in unbatch(&t.data).unwrap().1 {
            let (kind, payload) = unpack(m).unwrap();
            if kind == message_id(SEARCH_SESSION) {
                assert_eq!(t.conn, 1);
                let mut r = NetworkReader::new(payload);
                assert_eq!(r.read_u32().unwrap(), id);
                assert_eq!(r.read_f64().unwrap(), 1.0);
                assert!((r.read_f64().unwrap() - 1.42).abs() < 0.0001);
                promised = true;
            }
            if t.conn == 2 && kind == message_id(SEARCH_INVALIDATION) && payload == [8] {
                rejected_competitor = true;
            }
        }
    }
    assert!(promised && rejected_competitor);
    searches.update(
        &roles,
        &mut inv,
        &players,
        &mut world,
        &mut server,
        1.1,
        &sl_game::waypoints::Waypoints::default(),
    );
    assert!(
        inv.items(1).is_empty(),
        "client timestamps cannot skip the search"
    );
    searches.update(
        &roles,
        &mut inv,
        &players,
        &mut world,
        &mut server,
        1.5,
        &sl_game::waypoints::Waypoints::default(),
    );
    assert_eq!(inv.items(1), vec![(serial, 1)]);
    assert!(inv.items(2).is_empty());
    assert!(world.get(id).is_none());
    server.broadcast(1.51, |_| vec![]);
    let mut destroyed = Vec::new();
    while let Some(t) = server.poll_transmit() {
        for m in unbatch(&t.data).unwrap().1 {
            if let Some(Message::ObjectDestroy { net_id }) = Message::decode(m).unwrap()
                && net_id == id
            {
                destroyed.push(t.conn);
            }
        }
    }
    destroyed.sort();
    assert_eq!(destroyed, vec![1, 2], "both observers lose the pickup");

    let serial = inv.next_serial();
    let id = world.spawn(
        &mut server,
        instantiate_pickup(
            &schema,
            template,
            &pickup,
            serial,
            &sl_game::waypoints::Waypoints::default(),
        )
        .unwrap(),
        None,
        2.0,
    );
    searches.register(&world, id, template);
    assert!(searches.on_message(
        1,
        message_id(SEARCH_REQUEST),
        &request(9, id),
        &roles,
        &inv,
        &mut world,
        &mut server,
        2.0
    ));
    // An old cancellation cannot abort the current search.
    searches.on_message(
        1,
        message_id(SEARCH_INVALIDATION),
        &[7],
        &roles,
        &inv,
        &mut world,
        &mut server,
        2.1,
    );
    searches.on_message(
        2,
        message_id(SEARCH_REQUEST),
        &request(10, id),
        &roles,
        &inv,
        &mut world,
        &mut server,
        2.1,
    );
    searches.on_message(
        1,
        message_id(SEARCH_INVALIDATION),
        &[9],
        &roles,
        &inv,
        &mut world,
        &mut server,
        2.2,
    );
    searches.on_message(
        2,
        message_id(SEARCH_REQUEST),
        &request(11, id),
        &roles,
        &inv,
        &mut world,
        &mut server,
        2.3,
    );
    roles.get_mut(&2).unwrap().position = [100.0; 3];
    searches.update(
        &roles,
        &mut inv,
        &players,
        &mut world,
        &mut server,
        2.4,
        &sl_game::waypoints::Waypoints::default(),
    );
    assert!(
        world.get(id).is_some(),
        "walking away cancels rather than consumes the pickup"
    );
    roles.get_mut(&2).unwrap().position = [f32::NAN; 3];
    searches.on_message(
        2,
        message_id(SEARCH_REQUEST),
        &request(12, id),
        &roles,
        &inv,
        &mut world,
        &mut server,
        3.0,
    );
    searches.update(
        &roles,
        &mut inv,
        &players,
        &mut world,
        &mut server,
        4.0,
        &sl_game::waypoints::Waypoints::default(),
    );
    assert!(inv.items(2).is_empty());
    roles.get_mut(&2).unwrap().position = [0.0; 3];
    roles.get_mut(&2).unwrap().role = 0;
    searches.on_message(
        2,
        message_id(SEARCH_REQUEST),
        &request(13, id),
        &roles,
        &inv,
        &mut world,
        &mut server,
        4.0,
    );
    searches.update(
        &roles,
        &mut inv,
        &players,
        &mut world,
        &mut server,
        5.0,
        &sl_game::waypoints::Waypoints::default(),
    );
    assert!(inv.items(2).is_empty(), "SCP cannot collect human items");
    roles.get_mut(&2).unwrap().role = 1;
    searches.on_message(
        2,
        message_id(SEARCH_REQUEST),
        &request(14, id),
        &roles,
        &inv,
        &mut world,
        &mut server,
        5.0,
    );
    roles.remove(&2);
    searches.forget(2);
    searches.update(
        &roles,
        &mut inv,
        &players,
        &mut world,
        &mut server,
        5.1,
        &sl_game::waypoints::Waypoints::default(),
    );
    searches.on_message(
        1,
        message_id(SEARCH_REQUEST),
        &request(15, id),
        &roles,
        &inv,
        &mut world,
        &mut server,
        5.2,
    );
    searches.update(
        &roles,
        &mut inv,
        &players,
        &mut world,
        &mut server,
        6.0,
        &sl_game::waypoints::Waypoints::default(),
    );
    assert!(
        inv.items(1).contains(&(serial, 1)),
        "disconnect releases the reservation"
    );
    // A weapon can leave one inventory and enter another without recreating its state.
    let gun = inv
        .give(1, 23, 1, &players, &mut world, &mut server, 6.0)
        .unwrap();
    let snapshot = inv.firearms.new_player_sync();
    let codes = inv.firearms.codes();
    assert_eq!(
        inv.release_item(
            2,
            gun,
            &players,
            &mut world,
            &mut server,
            6.0,
            sl_game::inventory::item_event::DROP_OTHER
        ),
        None
    );
    assert_eq!(
        inv.release_item(
            1,
            gun,
            &players,
            &mut world,
            &mut server,
            6.0,
            sl_game::inventory::item_event::DROP_OTHER
        ),
        Some(23)
    );
    let gun_asset = raw["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["item_type"] == 23)
        .unwrap()["pickup"]["asset_id"]
        .as_u64()
        .unwrap() as u32;
    let gun_template = &templates.prefabs[&gun_asset];
    let gun_pickup = SpawnedPickup {
        item_type: 23,
        ..pickup.clone()
    };
    let id = world.spawn(
        &mut server,
        instantiate_pickup(
            &schema,
            gun_template,
            &gun_pickup,
            gun,
            &sl_game::waypoints::Waypoints::default(),
        )
        .unwrap(),
        None,
        6.0,
    );
    searches.register(&world, id, gun_template);
    roles.insert(2, roles[&1]);
    searches.on_message(
        2,
        message_id(SEARCH_REQUEST),
        &request(16, id),
        &roles,
        &inv,
        &mut world,
        &mut server,
        6.1,
    );
    searches.update(
        &roles,
        &mut inv,
        &players,
        &mut world,
        &mut server,
        6.9,
        &sl_game::waypoints::Waypoints::default(),
    );
    assert!(inv.items(2).contains(&(gun, 23)));
    assert!(!inv.items(1).iter().any(|(s, _)| *s == gun));
    assert!(world.get(id).is_none());
    assert_eq!(inv.firearms.new_player_sync(), snapshot);
    assert_eq!(inv.firearms.codes(), codes);
    // Category limits and a full inventory are checked again at completion.
    inv.give(1, 1, 1, &players, &mut world, &mut server, 6.0);
    assert!(
        !inv.can_collect(1, 1),
        "three keycards is the category limit"
    );
    for _ in 0..6 {
        inv.give(1, 14, 1, &players, &mut world, &mut server, 6.0);
    }
    assert!(!inv.can_collect(1, 12), "eight slots is the total limit");
    assert!(!searches.on_message(
        1,
        message_id(SEARCH_REQUEST),
        &[1, 2],
        &roles,
        &inv,
        &mut world,
        &mut server,
        7.0
    ));

    // Native ScpItemPickupObjective blacklists an item serial for the round after one pickup.
    for (serial, _) in inv.items(1) {
        inv.release_item(
            1,
            serial,
            &players,
            &mut world,
            &mut server,
            8.0,
            sl_game::inventory::item_event::DROP_OTHER,
        );
    }
    let scp_serial = inv.next_serial();
    let scp_pickup = SpawnedPickup {
        item_type: item::SCP500,
        position: [0.0; 3],
        rotation: [0.0, 0.0, 0.0, 1.0],
        weight: Some(0.3),
        locked: false,
        source: PickupSource::Spawnpoint("test SCP item".into()),
        deferred: None,
    };
    let scp_net_id = world.spawn(
        &mut server,
        instantiate_pickup(
            &schema,
            scp500_template,
            &scp_pickup,
            scp_serial,
            &sl_game::waypoints::Waypoints::default(),
        )
        .unwrap(),
        None,
        8.0,
    );
    searches.register(&world, scp_net_id, scp500_template);
    assert!(searches.on_message(
        1,
        message_id(SEARCH_REQUEST),
        &request(17, scp_net_id),
        &roles,
        &inv,
        &mut world,
        &mut server,
        8.0,
    ));
    searches.update(
        &roles,
        &mut inv,
        &players,
        &mut world,
        &mut server,
        9.0,
        &sl_game::waypoints::Waypoints::default(),
    );
    assert_eq!(searches.take_objective_pickups(), [(1, item::SCP500)]);
    let dropped = searches
        .drop_item(
            1,
            scp_serial,
            [0.0; 3],
            &mut inv,
            &players,
            &mut world,
            &mut server,
            10.0,
            &sl_game::waypoints::Waypoints::default(),
            sl_game::inventory::item_event::DROP_OTHER,
        )
        .unwrap();
    assert!(searches.on_message(
        2,
        message_id(SEARCH_REQUEST),
        &request(18, dropped),
        &roles,
        &inv,
        &mut world,
        &mut server,
        11.0,
    ));
    searches.update(
        &roles,
        &mut inv,
        &players,
        &mut world,
        &mut server,
        12.0,
        &sl_game::waypoints::Waypoints::default(),
    );
    assert!(inv.items(2).contains(&(scp_serial, item::SCP500)));
    assert!(
        searches.take_objective_pickups().is_empty(),
        "the same serial cannot reward another owner"
    );
}
