//! `ReserveAmmoSync` (skipped without extracted data): a new spectator receives the reserve ammo
//! of every firearm the alive players carry, once, and only on change.

use std::path::Path;
use std::sync::Arc;

use mirror_proto::{NetworkReader, unbatch, unpack};
use sl_game::inventory::{Inventories, ItemData};
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_game::roles::role;
use sl_game::session::{Session, SessionConfig};
use sl_game::spawnpoints::{HumanRoleData, RoleSpawnpoints};
use sl_game::waypoints::Waypoints;
use sl_mapgen::{MapGenData, MapGenerator};
use sl_net::world::World;
use sl_net::{MirrorServer, ServerConfig};

fn read_reserve_ammo(server: &mut MirrorServer, id: u16) -> Vec<(i32, i32, u8, i32)> {
    let mut out = Vec::new();
    while let Some(transmit) = server.poll_transmit() {
        for message in unbatch(&transmit.data).unwrap().1 {
            let (msg_id, payload) = unpack(message).unwrap();
            if msg_id != id {
                continue;
            }
            let mut reader = NetworkReader::new(payload);
            let ammo_type = reader.read_i8().unwrap();
            let amount = reader.read_u8().unwrap();
            let player = sl_game::fpc::read_player_id(&mut reader).unwrap();
            assert_eq!(reader.remaining(), 0, "exactly type, amount and player id");
            out.push((transmit.conn, i32::from(ammo_type), amount, player));
        }
    }
    out
}

#[test]
fn a_new_spectator_gets_the_reserve_ammo_once() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let paths = [
        data.join("schema/schema.json"),
        data.join("world/identities.json"),
        data.join("world/mapgen.json"),
        data.join("world/roles.json"),
        data.join("world/items.json"),
    ];
    if paths.iter().any(|path| !path.exists()) {
        eprintln!("skipped: extracted data missing");
        return;
    }
    let schema = Arc::new(sl_proto::Schema::load(&paths[0]).unwrap());
    let templates = sl_proto::Templates::load(&schema, &paths[1]).unwrap();
    let facility = MapGenerator::new(&MapGenData::load(&paths[2]).unwrap())
        .unwrap()
        .generate(4_242);
    let role_data: Vec<HumanRoleData> =
        serde_json::from_str(&std::fs::read_to_string(&paths[3]).unwrap()).unwrap();
    let items = ItemData::parse(&std::fs::read_to_string(&paths[4]).unwrap()).unwrap();

    let mut server = MirrorServer::new(ServerConfig::default());
    let mut world = World::new();
    let factory =
        PlayerFactory::new(schema.clone(), &templates, PlayerConfig::default(), 0).unwrap();
    let mut players = Players::new(factory, "reserve-ammo-test".into());
    players.spawn_host(&mut world, &mut server, 0.0).unwrap();
    let spawnpoints = RoleSpawnpoints::new(&role_data, &facility, &mut rand::thread_rng());
    let mut session = Session::new(
        SessionConfig::default(),
        schema.clone(),
        spawnpoints,
        Waypoints::default(),
        None,
        20,
    );
    session.set_inventories(Inventories::new(items));

    let mut ready = Vec::new();
    for conn in [1, 2] {
        server.on_connected(conn, 0.0);
        players
            .on_add_player(&mut world, &mut server, conn, 0.0)
            .unwrap()
            .unwrap();
        session.on_player_added(conn);
        ready.push((conn, format!("ID_Offline_{conn}")));
    }
    session.update(&players, &mut world, &mut server, &ready, 0.0);
    session.set_role(
        1,
        role::FACILITY_GUARD,
        &players,
        &mut world,
        &mut server,
        1.0,
        &mut rand::thread_rng(),
    );
    session.update(&players, &mut world, &mut server, &ready, 1.5);
    // The first role change drains the loadout's own messages.
    let _ = read_reserve_ammo(&mut server, session.reserve_ammo_message_id());

    let reserve = session.reserve_ammo_of(1);
    assert!(!reserve.is_empty(), "the guard loadout has a firearm");
    let player_id = players.get(1).unwrap().player_id;

    session.set_role(
        2,
        role::SPECTATOR,
        &players,
        &mut world,
        &mut server,
        2.0,
        &mut rand::thread_rng(),
    );
    server.broadcast(2.5, |_| vec![]);
    let id = session.reserve_ammo_message_id();
    let sent = read_reserve_ammo(&mut server, id);
    let expected: Vec<_> = reserve
        .iter()
        .map(|(ammo_type, amount)| (2, *ammo_type, u8::try_from(*amount).unwrap(), player_id))
        .collect();
    assert_eq!(sent, expected, "the new spectator learns the reserve ammo");

    // `UpdateDelta` sends only on change: two ticks without a change send nothing.
    session.update(&players, &mut world, &mut server, &ready, 3.0);
    session.update(&players, &mut world, &mut server, &ready, 3.5);
    assert!(read_reserve_ammo(&mut server, id).is_empty());
}
