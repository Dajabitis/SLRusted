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
    inventory::{Inventories, ItemData},
    pickups::{SEARCH_REQUEST, Searches, instantiate_pickup},
    player::{PlayerConfig, PlayerFactory},
    players::Players,
    roles::PlayerRole,
};
use sl_mapgen::pickups::{PickupSource, SpawnedPickup};
use sl_net::{MirrorServer, ServerConfig, world::World};
use std::{collections::HashMap, path::Path, sync::Arc};

fn request(target: u32) -> Vec<u8> {
    let mut w = NetworkWriter::new();
    w.write_u8(1)
        .write_u32(target)
        .write_f64(0.0)
        .write_f64(0.0);
    w.into_bytes()
}
fn spawn(
    schema: &sl_proto::Schema,
    t: &sl_proto::ObjectTemplate,
    item: i32,
    serial: u16,
    world: &mut World,
    server: &mut MirrorServer,
) -> u32 {
    let p = SpawnedPickup {
        item_type: item,
        position: [0.0; 3],
        rotation: [0.0, 0.0, 0.0, 1.0],
        weight: Some(0.1),
        locked: false,
        source: PickupSource::Spawnpoint("test".into()),
        deferred: None,
    };
    world.spawn(
        server,
        instantiate_pickup(
            schema,
            t,
            &p,
            serial,
            &sl_game::waypoints::Waypoints::default(),
        )
        .unwrap(),
        None,
        0.0,
    )
}

#[test]
fn ammo_partial_collection_and_armor_changes_conserve_items_and_ammunition() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    if !root.join("world/items.json").exists() {
        strict_fixture_missing!();
        return;
    }
    let schema = Arc::new(sl_proto::Schema::load(&root.join("schema/schema.json")).unwrap());
    let templates =
        sl_proto::Templates::load(&schema, &root.join("world/identities.json")).unwrap();
    let json = std::fs::read_to_string(root.join("world/items.json")).unwrap();
    let raw: serde_json::Value = serde_json::from_str(&json).unwrap();
    let data = ItemData::parse(&json).unwrap();
    assert_eq!(
        data.armor_ammo_limits[&38][&29], 170,
        "regenerate items.json"
    );
    let mut inv = Inventories::new(data);
    let mut world = World::new();
    let mut server = MirrorServer::new(ServerConfig::default());
    let mut players = Players::new(
        PlayerFactory::new(schema.clone(), &templates, PlayerConfig::default(), 0).unwrap(),
        "salt".into(),
    );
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
    let mut by_type = HashMap::new();
    for i in raw["items"].as_array().unwrap() {
        if let Some(asset) = i["pickup"]["asset_id"].as_u64() {
            let t = templates.prefabs[&(asset as u32)].clone();
            let item = i["item_type"].as_i64().unwrap() as i32;
            searches.add_template(item, t.clone(), Some(0.1));
            by_type.insert(item, t);
        }
    }
    for _ in 0..8 {
        inv.give(1, 35, 1, &players, &mut world, &mut server, 0.0);
    }
    let mut now = 1.0;
    for item in [19, 22, 27, 28, 29] {
        let t = &by_type[&item];
        let component = t
            .behaviour_index("InventorySystem.Items.Firearms.Ammo.AmmoPickup")
            .unwrap();
        let index = t.behaviours[component].sync_var_index("SavedAmmo").unwrap();
        let limit = inv.ammo_limit(1, item);
        inv.give(1, item, limit - 1, &players, &mut world, &mut server, now);
        let id = spawn(&schema, t, item, inv.next_serial(), &mut world, &mut server);
        searches.register(&world, id, t);
        let count = NetworkReader::new(
            world.get(id).unwrap().components[component]
                .state()
                .sync_vars
                .get(index),
        )
        .read_u16()
        .unwrap();
        assert!(searches.on_message(
            1,
            message_id(SEARCH_REQUEST),
            &request(id),
            &roles,
            &inv,
            &mut world,
            &mut server,
            now
        ));
        searches.update(
            &roles,
            &mut inv,
            &players,
            &mut world,
            &mut server,
            now + 1.0,
            &sl_game::waypoints::Waypoints::default(),
        );
        assert_eq!(inv.reserve_ammo(1, item), limit);
        assert_eq!(inv.items(1).len(), 8, "ammo does not use slots");
        assert_eq!(
            NetworkReader::new(
                world.get(id).unwrap().components[component]
                    .state()
                    .sync_vars
                    .get(index)
            )
            .read_u16()
            .unwrap(),
            count - 1
        );
        assert!(
            searches
                .drop_ammo(
                    1,
                    item,
                    limit,
                    [0.0; 3],
                    &mut inv,
                    &players,
                    &mut world,
                    &mut server,
                    now + 1.1,
                    &sl_game::waypoints::Waypoints::default()
                )
                .len()
                == 1
        );
        assert_eq!(inv.reserve_ammo(1, item), 0);
        now += 3.0;
    }
    assert!(!inv.can_collect(1, 38), "no armor and no free slot");
    let coin = inv.items(1)[0].0;
    searches
        .drop_item(
            1,
            coin,
            [0.0; 3],
            &mut inv,
            &players,
            &mut world,
            &mut server,
            now,
            &sl_game::waypoints::Waypoints::default(),
            sl_game::inventory::item_event::DROP_OTHER,
        )
        .unwrap();
    let heavy = inv.next_serial();
    let id = spawn(&schema, &by_type[&38], 38, heavy, &mut world, &mut server);
    searches.register(&world, id, &by_type[&38]);
    searches.on_message(
        1,
        message_id(SEARCH_REQUEST),
        &request(id),
        &roles,
        &inv,
        &mut world,
        &mut server,
        now,
    );
    searches.update(
        &roles,
        &mut inv,
        &players,
        &mut world,
        &mut server,
        now + 1.0,
        &sl_game::waypoints::Waypoints::default(),
    );
    assert_eq!(inv.worn_armor(1), Some((heavy, 38)));
    assert_eq!(inv.ammo_limit(1, 29), 210);
    assert_eq!(inv.category_limit(1, 4), 3);
    let mut select = NetworkWriter::new();
    select.write_u16(heavy);
    assert!(
        inv.select(1, select.as_bytes(), &players, &mut world)
            .is_none(),
        "armor is worn, never held"
    );
    let snapshots = inv.armor_snapshots(&players);
    let msg = &snapshots.iter().find(|(c, _)| *c == 1).unwrap().1;
    assert_eq!(unpack(msg).unwrap().1[4..], [4, 1, 38]);
    let coins: Vec<_> = inv
        .items(1)
        .iter()
        .filter(|(_, t)| *t == 35)
        .take(3)
        .map(|(s, _)| *s)
        .collect();
    for s in coins {
        searches
            .drop_item(
                1,
                s,
                [0.0; 3],
                &mut inv,
                &players,
                &mut world,
                &mut server,
                now + 1.1,
                &sl_game::waypoints::Waypoints::default(),
                sl_game::inventory::item_event::DROP_OTHER,
            )
            .unwrap();
    }
    for _ in 0..3 {
        inv.give(1, 23, 1, &players, &mut world, &mut server, now + 1.2);
    }
    inv.give(1, 29, 210, &players, &mut world, &mut server, now + 1.2);
    assert_eq!(inv.items(1).len(), 8);
    assert!(inv.can_collect(1, 36), "armor swap works at eight slots");
    let light = inv.next_serial();
    let id = spawn(&schema, &by_type[&36], 36, light, &mut world, &mut server);
    searches.register(&world, id, &by_type[&36]);
    searches.on_message(
        1,
        message_id(SEARCH_REQUEST),
        &request(id),
        &roles,
        &inv,
        &mut world,
        &mut server,
        now + 2.0,
    );
    searches.update(
        &roles,
        &mut inv,
        &players,
        &mut world,
        &mut server,
        now + 3.0,
        &sl_game::waypoints::Waypoints::default(),
    );
    assert_eq!(inv.worn_armor(1), Some((light, 36)));
    assert_eq!(inv.reserve_ammo(1, 29), 70);
    assert_eq!(inv.items(1).iter().filter(|(_, t)| *t == 23).count(), 2);
    let mut dropped_heavy = false;
    let mut dropped_gun = false;
    let mut dropped_excess = [false; 2];
    for (_, object) in world.objects() {
        let Some(t) = templates.prefabs.get(&object.asset_id) else {
            continue;
        };
        let Some((c, i)) = t
            .behaviours
            .iter()
            .enumerate()
            .find_map(|(c, b)| b.sync_var_index("Info").map(|i| (c, i)))
        else {
            continue;
        };
        let mut r = NetworkReader::new(object.components[c].state().sync_vars.get(i));
        let item = r.read_i8().unwrap();
        let serial = r.read_u16().unwrap();
        dropped_heavy |= item == 38 && serial == heavy;
        dropped_gun |= item == 23;
        if item == 29
            && let Some(i) = t.behaviours[c].sync_var_index("SavedAmmo")
        {
            let saved = NetworkReader::new(object.components[c].state().sync_vars.get(i))
                .read_u16()
                .unwrap();
            // `Ammo9mmPickup.MaxAmmo` is 75, so the 140 excess rounds split into 75 + 65.
            if saved == 75 {
                dropped_excess[0] = true;
            } else if saved == 65 {
                dropped_excess[1] = true;
            }
        }
    }
    assert!(
        dropped_heavy && dropped_gun && dropped_excess.iter().all(|v| *v),
        "overflow becomes world pickups"
    );
    searches
        .drop_item(
            1,
            light,
            [0.0; 3],
            &mut inv,
            &players,
            &mut world,
            &mut server,
            now + 4.0,
            &sl_game::waypoints::Waypoints::default(),
            sl_game::inventory::item_event::DROP_OTHER,
        )
        .unwrap();
    searches.update(
        &roles,
        &mut inv,
        &players,
        &mut world,
        &mut server,
        now + 4.1,
        &sl_game::waypoints::Waypoints::default(),
    );
    assert_eq!(inv.reserve_ammo(1, 29), 40);
    assert!(inv.worn_armor(1).is_none());
    assert_eq!(inv.items(1).iter().filter(|(_, t)| *t == 23).count(), 1);
}
