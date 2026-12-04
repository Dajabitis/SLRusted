//! `ServerDropAmmo` and `AmmoSearchCompletor` edge cases (skipped without extracted data).

use std::{collections::HashMap, path::Path, sync::Arc};

use mirror_proto::{NetworkReader, NetworkWriter, message_id};
use sl_game::{
    inventory::{Inventories, ItemData, item},
    objects::set_sync_var,
    pickups::{SEARCH_REQUEST, Searches, instantiate_pickup},
    player::{PlayerConfig, PlayerFactory},
    players::Players,
    roles::PlayerRole,
};
use sl_mapgen::pickups::{PickupSource, SpawnedPickup};
use sl_net::{MirrorServer, ServerConfig, world::World};

struct Fixture {
    schema: Arc<sl_proto::Schema>,
    templates: sl_proto::Templates,
    inv: Inventories,
    players: Players,
    searches: Searches,
    world: World,
    server: MirrorServer,
    roles: HashMap<i32, PlayerRole>,
}

fn fixture() -> Option<Fixture> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let items_path = root.join("world/items.json");
    if !items_path.exists() {
        eprintln!("skipped: extracted data missing");
        return None;
    }
    let schema = Arc::new(sl_proto::Schema::load(&root.join("schema/schema.json")).ok()?);
    let templates = sl_proto::Templates::load(&schema, &root.join("world/identities.json")).ok()?;
    let json = std::fs::read_to_string(&items_path).ok()?;
    let data = ItemData::parse(&json).ok()?;
    let raw: serde_json::Value = serde_json::from_str(&json).ok()?;

    let inv = Inventories::new(data);
    let mut world = World::new();
    let mut server = MirrorServer::new(ServerConfig::default());
    let mut players = Players::new(
        PlayerFactory::new(schema.clone(), &templates, PlayerConfig::default(), 0).ok()?,
        "ammo-drops-test".into(),
    );
    players.spawn_host(&mut world, &mut server, 0.0).ok()?;
    server.on_connected(1, 0.0);
    players
        .on_add_player(&mut world, &mut server, 1, 0.0)
        .ok()??;

    let mut searches = Searches::with_schema(schema.clone());
    for entry in raw["items"].as_array()? {
        let Some(asset) = entry["pickup"]["asset_id"].as_u64() else {
            continue;
        };
        let template = templates.prefabs.get(&(asset as u32))?.clone();
        searches.add_template(entry["item_type"].as_i64()? as i32, template, Some(0.1));
    }
    let roles = HashMap::from([(
        1,
        PlayerRole {
            role: 1,
            position: [0.0; 3],
            ..PlayerRole::default()
        },
    )]);
    Some(Fixture {
        schema,
        templates,
        inv,
        players,
        searches,
        world,
        server,
        roles,
    })
}

fn waypoints() -> sl_game::waypoints::Waypoints {
    sl_game::waypoints::Waypoints::default()
}

fn pickups(f: &Fixture, item_type: i32) -> Vec<u16> {
    let mut out: Vec<_> = f
        .searches
        .pickup_views(&f.world)
        .into_iter()
        .filter(|p| p.item_type == item_type)
        .filter_map(|p| p.saved_ammo)
        .collect();
    out.sort_unstable_by(|a, b| b.cmp(a));
    out
}

fn serials(f: &Fixture, item_type: i32) -> Vec<u16> {
    f.searches
        .pickup_views(&f.world)
        .into_iter()
        .filter(|p| p.item_type == item_type)
        .map(|p| p.serial)
        .collect()
}

fn weights(f: &Fixture, item_type: i32) -> Vec<f32> {
    let mut out = Vec::new();
    let ids: Vec<_> = f
        .searches
        .pickup_views(&f.world)
        .into_iter()
        .filter(|p| p.item_type == item_type)
        .map(|p| p.net_id)
        .collect();
    for net_id in ids {
        let Some(object) = f.world.get(net_id) else {
            continue;
        };
        let Some(template) = f.templates.prefabs.get(&object.asset_id) else {
            continue;
        };
        let Some((component, index)) = template
            .behaviours
            .iter()
            .enumerate()
            .find_map(|(c, b)| b.sync_var_index("Info").map(|i| (c, i)))
        else {
            continue;
        };
        let mut reader =
            NetworkReader::new(object.components[component].state().sync_vars.get(index));
        let _ = reader.read_i8();
        let _ = reader.read_u16();
        if let Ok(weight) = reader.read_f32() {
            out.push(weight);
        }
    }
    out
}

#[test]
fn command_drop_applies_check_minimals_and_clamps_to_the_reserve() {
    let Some(mut f) = fixture() else {
        return;
    };
    f.inv.give(
        1,
        item::AMMO_9,
        10,
        &f.players,
        &mut f.world,
        &mut f.server,
        0.0,
    );
    // `Ammo9mmPickup.SavedAmmo` is 15, so the command's minimum is 7.
    assert!(
        f.searches
            .drop_ammo(
                1,
                item::AMMO_9,
                2,
                [0.0; 3],
                &mut f.inv,
                &f.players,
                &mut f.world,
                &mut f.server,
                0.0,
                &waypoints(),
            )
            .len()
            == 1
    );
    assert_eq!(f.inv.reserve_ammo(1, item::AMMO_9), 3);
    assert_eq!(pickups(&f, item::AMMO_9), [7]);

    // A stale client value larger than the reserve is clamped, not rejected.
    f.searches.drop_ammo(
        1,
        item::AMMO_9,
        u16::MAX,
        [0.0; 3],
        &mut f.inv,
        &f.players,
        &mut f.world,
        &mut f.server,
        0.1,
        &waypoints(),
    );
    assert_eq!(f.inv.reserve_ammo(1, item::AMMO_9), 0);
    assert_eq!(pickups(&f, item::AMMO_9), [7, 3]);
}

#[test]
fn dropped_ammo_is_split_at_the_pickup_max_and_weighs_the_prefab_default() {
    let Some(mut f) = fixture() else {
        return;
    };
    f.inv.give(
        1,
        item::AMMO_9,
        160,
        &f.players,
        &mut f.world,
        &mut f.server,
        0.0,
    );
    let ids = f.searches.drop_ammo(
        1,
        item::AMMO_9,
        u16::MAX,
        [0.0; 3],
        &mut f.inv,
        &f.players,
        &mut f.world,
        &mut f.server,
        0.0,
        &waypoints(),
    );
    assert_eq!(ids.len(), 3, "75 + 75 + 10 rounds");
    assert_eq!(pickups(&f, item::AMMO_9), [75, 75, 10]);
    // `ServerDropAmmo` passes serial 0 to `PickupSyncInfo`, whose constructor replaces it
    // with `ItemSerialGenerator.GenerateNext()` for every stack.
    let dropped_serials = serials(&f, item::AMMO_9);
    assert_eq!(dropped_serials.len(), 3);
    assert!(
        dropped_serials.iter().all(|&serial| serial != 0),
        "each ammo pickup needs a generated serial, got {dropped_serials:?}"
    );
    let unique: std::collections::HashSet<_> = dropped_serials.iter().copied().collect();
    assert_eq!(unique.len(), dropped_serials.len());
    // `AmmoItem.Weight` uses the drop model's SavedAmmo (15), not the dropped amount.
    for weight in weights(&f, item::AMMO_9) {
        assert!(
            (weight - 0.4).abs() < 1e-6,
            "unexpected pickup weight {weight}"
        );
    }
}

#[test]
fn an_unusable_pickup_template_keeps_the_ammo_in_reserve() {
    let Some(mut f) = fixture() else {
        return;
    };
    let mut broken = f
        .templates
        .prefabs
        .values()
        .find(|template| {
            template
                .behaviours
                .iter()
                .any(|b| b.sync_var_index("SavedAmmo").is_some())
        })
        .unwrap()
        .clone();
    broken
        .behaviours
        .retain(|b| b.sync_var_index("SavedAmmo").is_none());
    f.searches.add_template(item::AMMO_9, broken, None);
    f.inv.give(
        1,
        item::AMMO_9,
        15,
        &f.players,
        &mut f.world,
        &mut f.server,
        0.0,
    );

    let ids = f.searches.drop_ammo(
        1,
        item::AMMO_9,
        15,
        [0.0; 3],
        &mut f.inv,
        &f.players,
        &mut f.world,
        &mut f.server,
        0.0,
        &waypoints(),
    );
    assert!(ids.is_empty());
    assert_eq!(f.inv.reserve_ammo(1, item::AMMO_9), 15);
}

#[test]
fn whole_inventory_drop_does_not_raise_small_stacks() {
    let Some(mut f) = fixture() else {
        return;
    };
    f.inv.give(
        1,
        item::AMMO_9,
        5,
        &f.players,
        &mut f.world,
        &mut f.server,
        0.0,
    );
    let ids = f.searches.drop_ammo_all(
        1,
        item::AMMO_9,
        2,
        [0.0; 3],
        &mut f.inv,
        &f.players,
        &mut f.world,
        &mut f.server,
        0.0,
        &waypoints(),
    );
    assert_eq!(ids.len(), 1);
    assert_eq!(f.inv.reserve_ammo(1, item::AMMO_9), 3);
    assert_eq!(pickups(&f, item::AMMO_9), [2]);
}

fn request(target: u32) -> Vec<u8> {
    let mut w = NetworkWriter::new();
    w.write_u8(1)
        .write_u32(target)
        .write_f64(0.0)
        .write_f64(0.0);
    w.into_bytes()
}

#[test]
fn an_empty_ammo_pickup_is_destroyed_on_collection() {
    let Some(mut f) = fixture() else {
        return;
    };
    let template = f.searches.template(item::AMMO_9).unwrap().0.clone();
    let pickup = SpawnedPickup {
        item_type: item::AMMO_9,
        position: [0.0; 3],
        rotation: [0.0, 0.0, 0.0, 1.0],
        weight: Some(0.1),
        locked: false,
        source: PickupSource::Spawnpoint("test".into()),
        deferred: None,
    };
    let mut object = instantiate_pickup(
        &f.schema,
        &template,
        &pickup,
        f.inv.next_serial(),
        &waypoints(),
    )
    .unwrap();
    set_sync_var(
        &f.schema,
        &template,
        &mut object,
        "InventorySystem.Items.Firearms.Ammo.AmmoPickup",
        "SavedAmmo",
        serde_json::json!(0),
    )
    .unwrap();
    f.inv.give(
        1,
        item::COIN,
        1,
        &f.players,
        &mut f.world,
        &mut f.server,
        0.0,
    );
    let id = f.world.spawn(&mut f.server, object, None, 0.0);
    f.searches.register(&f.world, id, &template);
    assert_eq!(pickups(&f, item::AMMO_9), [0]);

    assert!(f.searches.on_message(
        1,
        message_id(SEARCH_REQUEST),
        &request(id),
        &f.roles,
        &f.inv,
        &mut f.world,
        &mut f.server,
        0.0,
    ));
    f.searches.update(
        &f.roles,
        &mut f.inv,
        &f.players,
        &mut f.world,
        &mut f.server,
        1.0,
        &waypoints(),
    );
    assert!(
        f.searches.pickup_views(&f.world).is_empty(),
        "a zero-ammo pickup completes and is destroyed"
    );
}
