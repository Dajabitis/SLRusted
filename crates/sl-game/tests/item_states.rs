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
use mirror_proto::{NetworkReader, NetworkWriter, message_id, unpack};
use sl_game::{
    inventory::{Inventories, ItemData, level_permissions},
    item_states::RADIO_STATUS,
    keycards::CardOptions,
    player::{PlayerConfig, PlayerFactory},
    players::Players,
};
use sl_net::{MirrorServer, ServerConfig, world::World};
use std::{path::Path, sync::Arc};

fn select(inv: &mut Inventories, conn: i32, serial: u16, players: &Players, world: &mut World) {
    let mut w = NetworkWriter::new();
    w.write_u16(serial);
    assert!(inv.select(conn, w.as_bytes(), players, world).is_some());
}

#[test]
fn cards_radio_lights_and_coin_keep_serial_state_and_validate_ownership() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    if !root.join("world/items.json").exists() {
        strict_fixture_missing!();
        return;
    }
    let schema = Arc::new(sl_proto::Schema::load(&root.join("schema/schema.json")).unwrap());
    let templates =
        sl_proto::Templates::load(&schema, &root.join("world/identities.json")).unwrap();
    let json = std::fs::read_to_string(root.join("world/items.json")).unwrap();
    let data = ItemData::parse(&json).unwrap();
    assert_eq!(data.radio_idle_costs.len(), 2, "regenerate items.json");
    assert!(data.card_variant_counts[&63].1 > 1);
    assert!(data.card_variant_counts[&64].0 > 1);
    let mut inv = Inventories::new(data);
    let mut server = MirrorServer::new(ServerConfig::default());
    let mut world = World::new();
    let mut players = Players::new(
        PlayerFactory::new(schema.clone(), &templates, PlayerConfig::default(), 0).unwrap(),
        "salt".into(),
    );
    players.spawn_host(&mut world, &mut server, 0.0).unwrap();
    for conn in [1, 2] {
        server.on_connected(conn, 0.0);
        players
            .on_add_player(&mut world, &mut server, conn, 0.0)
            .unwrap()
            .unwrap();
        inv.grant_loadout(conn, 1, &players, &mut world, &mut server, 0.0);
    }
    for item_type in 63..=66 {
        let options = CardOptions {
            name: Some("Engineer".into()),
            holder: Some("Tester".into()),
            label: Some("Security".into()),
            serial_number: Some("123456".into()),
            containment: 3,
            armory: 2,
            admin: 1,
            permission_color: Some([1, 2, 3, 255]),
            tint: Some([10, 20, 30, 255]),
            label_color: Some([200, 201, 202, 255]),
            rank: if item_type == 63 { 2 } else { 0 },
            wear: if item_type == 64 { 3 } else { 0 },
        };
        let serial = inv
            .give_card(
                1,
                item_type,
                &options,
                &players,
                &mut world,
                &mut server,
                0.0,
            )
            .unwrap();
        select(&mut inv, 1, serial, &players, &mut world);
        assert_eq!(inv.held_permissions(1), level_permissions(3, 2, 1));
        let before = inv
            .item_snapshots()
            .into_iter()
            .find(|m| unpack(m).unwrap().1[..2] == serial.to_le_bytes())
            .unwrap();
        let mut r = NetworkReader::new(unpack(&before).unwrap().1);
        assert_eq!(r.read_u16().unwrap(), serial);
        let length = r.read_i32().unwrap() as usize;
        assert_eq!(length, r.remaining());
        assert_eq!(r.read_string().unwrap().as_deref(), Some("Engineer"));
        assert_eq!(r.read_u16().unwrap(), level_permissions(3, 2, 1));
        assert!(r.read_bool().unwrap());
        assert_eq!(r.read_bytes(4).unwrap(), [1, 2, 3, 255]);
        assert_eq!(
            inv.release_item(
                1,
                serial,
                &players,
                &mut world,
                &mut server,
                1.0,
                sl_game::inventory::item_event::DROP_OTHER
            ),
            Some(item_type)
        );
        assert!(inv.collect(2, serial, item_type, &players, &world, &mut server, 1.0));
        select(&mut inv, 2, serial, &players, &mut world);
        assert_eq!(inv.held_permissions(2), level_permissions(3, 2, 1));
        assert!(
            inv.item_snapshots().contains(&before),
            "late join and transfer preserve details"
        );
        inv.release_item(
            2,
            serial,
            &players,
            &mut world,
            &mut server,
            1.0,
            sl_game::inventory::item_event::DROP_OTHER,
        );
    }
    let bad = CardOptions {
        rank: 255,
        ..Default::default()
    };
    let len = inv.items(1).len();
    assert!(
        inv.give_card(1, 63, &bad, &players, &mut world, &mut server, 1.0)
            .is_err()
    );
    assert_eq!(
        inv.items(1).len(),
        len,
        "invalid card is rejected before allocation"
    );

    let radio = inv
        .give(1, 12, 1, &players, &mut world, &mut server, 1.0)
        .unwrap();
    assert!(inv.on_radio_command(1, 0, &[2])); // long range wraps to short (15.0: two ranges)
    inv.update(600.0); // SR idle 1.2 percent/minute * ten minutes * 0.5 held factor = 6 percent
    let messages = inv.radio_snapshots(&players);
    let (id, bytes) = unpack(&messages[0]).unwrap();
    assert_eq!(id, message_id(RADIO_STATUS));
    let mut r = NetworkReader::new(bytes);
    assert_eq!(r.read_i8().unwrap(), 0);
    let battery = r.read_u8().unwrap();
    assert!((93..=95).contains(&battery));
    assert_eq!(r.read_u32().unwrap(), players.get(1).unwrap().net_id);
    inv.release_item(
        1,
        radio,
        &players,
        &mut world,
        &mut server,
        600.0,
        sl_game::inventory::item_event::DROP_OTHER,
    );
    assert!(inv.collect(2, radio, 12, &players, &world, &mut server, 600.0));
    let after = inv.radio_snapshots(&players);
    let mut r = NetworkReader::new(unpack(&after[0]).unwrap().1);
    assert_eq!(r.read_i8().unwrap(), 0);
    assert_eq!(r.read_u8().unwrap(), battery);
    assert_eq!(r.read_u32().unwrap(), players.get(2).unwrap().net_id);
    assert!(inv.on_radio_command(2, 0, &[1]));
    let raw: serde_json::Value = serde_json::from_str(&json).unwrap();
    let radio_asset = raw["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["item_type"] == 12)
        .unwrap()["pickup"]["asset_id"]
        .as_u64()
        .unwrap() as u32;
    let t = &templates.prefabs[&radio_asset];
    let mut object = sl_game::objects::instantiate(t);
    inv.apply_pickup_state(&schema, t, &mut object, radio)
        .unwrap();
    let component = t
        .behaviour_index("InventorySystem.Items.Radio.RadioPickup")
        .unwrap();
    let b = &t.behaviours[component];
    assert_eq!(
        object.components[component]
            .state()
            .sync_vars
            .get(b.sync_var_index("SavedEnabled").unwrap()),
        [0]
    );
    assert_eq!(
        object.components[component]
            .state()
            .sync_vars
            .get(b.sync_var_index("SavedRange").unwrap()),
        [0]
    );
    let disabled = inv.radio_snapshots(&players);
    assert_eq!(unpack(&disabled[0]).unwrap().1[0], 255);
    assert!(!inv.on_radio_command(2, 0, &[3]));
    assert!(!inv.on_radio_command(2, 0, &[0, 0]));

    let light = inv
        .give(1, 15, 1, &players, &mut world, &mut server, 601.0)
        .unwrap();
    select(&mut inv, 1, light, &players, &mut world);
    let mut w = NetworkWriter::new();
    w.write_u16(light).write_bool(false);
    inv.take_item_messages();
    assert!(inv.on_light(2, 0, w.as_bytes()));
    assert!(
        inv.take_item_messages().is_empty(),
        "cannot toggle somebody else's light"
    );
    assert!(inv.on_light(1, 0, w.as_bytes()));
    let snapshot = sl_game::item_states::light_message(light, false);
    assert!(inv.item_snapshots().contains(&snapshot));
    assert!(inv.take_item_messages().contains(&snapshot));

    let coin = inv
        .give(1, 35, 1, &players, &mut world, &mut server, 602.0)
        .unwrap();
    select(&mut inv, 1, coin, &players, &mut world);
    inv.take_outbox();
    let mut w = NetworkWriter::new();
    sl_game::firearms::write_autosync(&mut w, coin, 35, &[]);
    inv.on_autosync(2, w.as_bytes(), 602.0).unwrap();
    assert!(inv.take_outbox().is_empty());
    inv.on_autosync(1, w.as_bytes(), 602.0).unwrap();
    assert_eq!(inv.take_outbox().len(), 1);
    inv.on_autosync(1, w.as_bytes(), 602.1).unwrap();
    assert!(inv.take_outbox().is_empty(), "coin flip cooldown");
}

#[test]
fn pb1_map_radio_preserves_state_and_disables_dropped_pickup_at_zero_battery() {
    use sl_game::{
        inventory::item,
        pickups::SEARCH_REQUEST,
        roles::role,
        session::{Session, SessionConfig},
        spawnpoints::RoleSpawnpoints,
        waypoints::Waypoints,
    };
    use sl_mapgen::pickups::{PickupSource, SpawnedPickup};

    let root = std::env::var_os("SLRUSTED_TEST_DATA").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"),
        std::path::PathBuf::from,
    );
    let schema = Arc::new(sl_proto::Schema::load(&root.join("schema/schema.json")).unwrap());
    let templates =
        sl_proto::Templates::load(&schema, &root.join("world/identities.json")).unwrap();
    let mut data =
        ItemData::parse(&std::fs::read_to_string(root.join("world/items.json")).unwrap())
            .expect("required PB1 item data");
    data.radio_idle_costs[1] = 6000.0; // One second to deplete a dropped radio in this test.
    let template = &templates.prefabs[&248_357_067]; // PB1 RadioPickup asset.
    let mut rng = rand::thread_rng();
    let mut session = Session::new(
        SessionConfig::default(),
        schema.clone(),
        RoleSpawnpoints::new(&[], &sl_mapgen::Facility::default(), &mut rng),
        Waypoints::default(),
        None,
        20,
    );
    session.set_inventories(Inventories::new(data));
    session.add_pickup_template(item::RADIO, template.clone(), Some(0.6));
    let mut players = Players::new(
        PlayerFactory::new(schema, &templates, PlayerConfig::default(), 0).unwrap(),
        "pb1-radio-test".into(),
    );
    let mut world = World::new();
    let mut server = MirrorServer::new(ServerConfig::default());
    players.spawn_host(&mut world, &mut server, 0.0).unwrap();
    for conn in [1, 2] {
        server.on_connected(conn, 0.0);
        players
            .on_add_player(&mut world, &mut server, conn, 0.0)
            .unwrap()
            .unwrap();
        session.on_player_added(conn);
        session.set_role(
            conn,
            role::CLASS_D,
            &players,
            &mut world,
            &mut server,
            0.0,
            &mut rng,
        );
    }

    let position = session.role(1).unwrap().position;
    let net_id = session
        .place_pickup(
            &SpawnedPickup {
                item_type: item::RADIO,
                position,
                rotation: [0.0, 0.0, 0.0, 1.0],
                weight: Some(0.6),
                locked: false,
                source: PickupSource::Spawnpoint("PB1 map radio".into()),
                deferred: None,
            },
            &mut world,
            &mut server,
            0.0,
        )
        .unwrap();
    let serial = session
        .pickup_views(&world)
        .into_iter()
        .find(|pickup| pickup.net_id == net_id)
        .unwrap()
        .serial;
    let i = template
        .behaviour_index("InventorySystem.Items.Radio.RadioPickup")
        .unwrap();
    let component = &template.behaviours[i];
    let vars = &world.get(net_id).unwrap().components[i].state().sync_vars;
    assert_eq!(
        vars.get(component.sync_var_index("SavedEnabled").unwrap()),
        [0]
    );
    assert_eq!(
        vars.get(component.sync_var_index("SavedRange").unwrap()),
        [1]
    );

    session.inventories_mut().unwrap().update(60.0);
    let mut search = NetworkWriter::new();
    search
        .write_u8(1)
        .write_u32(net_id)
        .write_f64(60.0)
        .write_f64(60.0);
    assert!(session.on_search(
        1,
        message_id(SEARCH_REQUEST),
        search.as_bytes(),
        &mut world,
        &mut server,
        60.0
    ));
    session.update(&players, &mut world, &mut server, &[], 61.0);
    assert!(world.get(net_id).is_none());
    let inv = session.inventories_mut().unwrap();
    assert!(inv.items(1).contains(&(serial, item::RADIO)));
    let state = inv.radio_state(serial).unwrap();
    assert_eq!(
        (state.enabled, state.range, state.percent()),
        (false, 1, 100)
    );

    assert!(inv.on_radio_command(1, 0, &[0])); // Normal owner's Enable action.
    let state = inv.radio_state(serial).unwrap();
    assert_eq!(
        (state.enabled, state.range, state.percent()),
        (true, 1, 100)
    );

    let grant = inv
        .give(2, item::RADIO, 1, &players, &mut world, &mut server, 61.0)
        .unwrap();
    let granted = inv.radio_state(grant).unwrap();
    assert_eq!(
        (granted.enabled, granted.range, granted.percent()),
        (true, 1, 100)
    );

    let mut drop = NetworkWriter::new();
    drop.write_u16(serial).write_bool(false);
    assert!(session.on_drop(1, drop.as_bytes(), &players, &mut world, &mut server, 61.0));
    let dropped = session
        .pickup_views(&world)
        .into_iter()
        .find(|pickup| pickup.serial == serial)
        .expect("dropped radio must be a live world pickup")
        .net_id;
    let enabled = component.sync_var_index("SavedEnabled").unwrap();
    let mut enabled_spawn = NetworkWriter::new();
    world.get(dropped).unwrap().components[i].on_serialize(&mut enabled_spawn, true);

    session.update(&players, &mut world, &mut server, &[], 61.5);
    assert_eq!(
        session
            .inventories()
            .unwrap()
            .radio_state(serial)
            .unwrap()
            .percent(),
        50
    );
    assert_eq!(
        world.get(dropped).unwrap().components[i]
            .state()
            .sync_vars
            .get(enabled),
        [1]
    );

    world.get_mut(dropped).unwrap().components[i]
        .state_mut()
        .sync_vars
        .clear_dirty();
    session.update(&players, &mut world, &mut server, &[], 62.0);
    let vars = &world.get(dropped).unwrap().components[i].state().sync_vars;
    assert_eq!(vars.get(enabled), [0]);
    assert_ne!(vars.dirty_bits() & (1_u64 << enabled), 0);
    let mut depleted_spawn = NetworkWriter::new();
    world.get(dropped).unwrap().components[i].on_serialize(&mut depleted_spawn, true);
    assert_eq!(enabled_spawn.len(), depleted_spawn.len());
    let changes: Vec<_> = enabled_spawn
        .as_bytes()
        .iter()
        .zip(depleted_spawn.as_bytes())
        .filter_map(|(&on, &off)| (on != off).then_some((on, off)))
        .collect();
    assert_eq!(
        changes,
        [(1, 0)],
        "initial observer state differs only by SavedEnabled"
    );

    world.get_mut(dropped).unwrap().components[i]
        .state_mut()
        .sync_vars
        .clear_dirty();
    assert_eq!(
        world.get(dropped).unwrap().components[i]
            .state()
            .sync_vars
            .dirty_bits(),
        0,
        "the repeat-tick control must start after the previous delta was cleared"
    );
    session.update(&players, &mut world, &mut server, &[], 62.1);
    let vars = &world.get(dropped).unwrap().components[i].state().sync_vars;
    assert_eq!(vars.get(enabled), [0]);
    assert_eq!(
        vars.dirty_bits(),
        0,
        "zero battery must not reissue the transition"
    );
    assert!(
        session
            .inventories()
            .unwrap()
            .radio_state(grant)
            .unwrap()
            .enabled
    );
}
