//! Loadouts on round start and the held keycard's permissions (skipped without extracted data).

use std::path::Path;
use std::sync::Arc;

use mirror_proto::{Message, NetworkReader, NetworkWriter, function_hash, unbatch};
use sl_game::inventory::{Inventories, ItemData, item, level_permissions};
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_game::roles::role;
use sl_game::session::{Session, SessionConfig};
use sl_game::spawnpoints::{HumanRoleData, RoleSpawnpoints};
use sl_game::waypoints::Waypoints;
use sl_mapgen::{MapGenData, MapGenerator};
use sl_net::world::World;
use sl_net::{MirrorServer, ServerConfig};

#[test]
fn guard_gets_a_loadout_and_its_keycard_opens_doors() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let names = [
        "schema/schema.json",
        "world/identities.json",
        "world/mapgen.json",
        "world/roles.json",
        "world/items.json",
    ];
    let paths: Vec<_> = names.iter().map(|n| root.join(n)).collect();
    if paths.iter().any(|p| !p.exists()) {
        eprintln!("skipped: extracted data missing");
        return;
    }
    let schema = Arc::new(sl_proto::Schema::load(&paths[0]).unwrap());
    let templates = sl_proto::Templates::load(&schema, &paths[1]).unwrap();
    let facility = MapGenerator::new(&MapGenData::load(&paths[2]).unwrap())
        .unwrap()
        .generate(12345);
    let roles: Vec<HumanRoleData> =
        serde_json::from_str(&std::fs::read_to_string(&paths[3]).unwrap()).unwrap();
    let items = ItemData::parse(&std::fs::read_to_string(&paths[4]).unwrap()).unwrap();
    assert_eq!(
        items.keycard_permissions[&item::KEYCARD_GUARD],
        level_permissions(1, 1, 1)
    );
    assert_eq!(items.keycard_permissions[&item::KEYCARD_SCIENTIST], 16 | 32);

    let mut server = MirrorServer::new(ServerConfig::default());
    let mut world = World::new();
    let factory =
        PlayerFactory::new(schema.clone(), &templates, PlayerConfig::default(), 0).unwrap();
    let mut players = Players::new(factory, "salt".into());
    players.spawn_host(&mut world, &mut server, 0.0).unwrap();
    let spawnpoints = RoleSpawnpoints::new(&roles, &facility, &mut rand::thread_rng());
    let mut session = Session::new(
        SessionConfig::default(),
        schema,
        spawnpoints,
        Waypoints::default(),
        None,
        20,
    );
    session.set_inventories(Inventories::new(items));
    let mut ready = Vec::new();
    for conn in [1, 2, 3] {
        server.on_connected(conn, 0.0);
        players
            .on_add_player(&mut world, &mut server, conn, 0.0)
            .unwrap()
            .unwrap();
        session.on_player_added(conn);
        ready.push((conn, format!("ID_Offline_{conn}")));
    }
    session.update(&players, &mut world, &mut server, &ready, 0.0);
    session.force_start(&mut world);
    session.update(&players, &mut world, &mut server, &ready, 1.0);

    // The queue 4,0,1 gives two Class-D (one in place of the SCP) and a guard.
    let guard = [1, 2, 3]
        .into_iter()
        .find(|c| session.role(*c).unwrap().role == role::FACILITY_GUARD)
        .expect("a guard");
    let inventory = session.inventories().unwrap().items(guard);
    let types: Vec<i32> = inventory.iter().map(|(_, t)| *t).collect();
    assert_eq!(
        types,
        vec![
            item::KEYCARD_GUARD,
            item::GUN_FSP9,
            item::MEDKIT,
            item::GRENADE_FLASH,
            item::RADIO,
            item::ARMOR_LIGHT
        ]
    );

    // TargetRefreshItems reached the guard with the six items.
    server.broadcast(1.0, |_| vec![]);
    let refresh = function_hash(
        "System.Void InventorySystem.Inventory::TargetRefreshItems(InventorySystem.Items.ItemIdentifier[])",
    );
    let mut listed = None;
    while let Some(t) = server.poll_transmit() {
        for m in unbatch(&t.data).unwrap().1 {
            if let Ok(Some(Message::Rpc(call))) = Message::decode(m)
                && call.function_hash == refresh
                && t.conn == guard
            {
                listed = Some(NetworkReader::new(&call.payload).read_array_len().unwrap());
            }
        }
    }
    assert_eq!(listed, Some(Some(6)));

    // Nothing in hand: no permissions. The keycard in hand: the guard's.
    assert_eq!(session.inventories().unwrap().held_permissions(guard), 0);
    let mut w = NetworkWriter::new();
    w.write_u16(inventory[0].0);
    let selected =
        session
            .inventories_mut()
            .unwrap()
            .select(guard, w.as_bytes(), &players, &mut world);
    assert_eq!(selected, Some((inventory[0].0, item::KEYCARD_GUARD)));
    assert_eq!(
        session.inventories().unwrap().held_permissions(guard),
        level_permissions(1, 1, 1)
    );
}
