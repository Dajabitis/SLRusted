//! A guard shoots a Class-D with the FSP-9 of its loadout: the first draw chambers a round,
//! shots take health through the stat sync until the Class-D dies (spectator, ragdoll), and a
//! reload refills the magazine from the reserve. Needs the extracted data (skipped otherwise).

use std::path::Path;
use std::sync::Arc;

use mirror_proto::{NetworkWriter, message_id, unbatch, unpack};
use sl_game::damage::{DAMAGE_INDICATOR, HITMARKER, Ragdolls};
use sl_game::firearms::{AUTOSYNC_MESSAGE, write_autosync};
use sl_game::fpc::{SyncData, write_player_id};
use sl_game::inventory::{Inventories, ItemData, item};
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_game::roles::role;
use sl_game::session::{Session, SessionConfig};
use sl_game::spawnpoints::{HumanRoleData, RoleSpawnpoints};
use sl_game::waypoints::{RelativePosition, Waypoints};
use sl_mapgen::{MapGenData, MapGenerator};
use sl_net::world::World;
use sl_net::{ConnectionId, MirrorServer, ServerConfig};

fn received(server: &mut MirrorServer, now: f64) -> Vec<(ConnectionId, Vec<u8>)> {
    server.broadcast(now, |_| vec![]);
    let mut out = Vec::new();
    while let Some(t) = server.poll_transmit() {
        out.extend(
            unbatch(&t.data)
                .unwrap()
                .1
                .into_iter()
                .map(|m| (t.conn, m.to_vec())),
        );
    }
    out
}

fn at(z: f32) -> RelativePosition {
    RelativePosition {
        waypoint: 32,
        x: 0,
        y: 0,
        z: (z * 256.0) as i16,
        out_of_range: false,
    }
}

fn place(session: &mut Session, conn: ConnectionId, z: f32, rot_h: u16) {
    let data = SyncData {
        movement_state: 1,
        position: Some(at(z)),
        rotation: Some((rot_h, 32768)),
        custom: false,
    };
    let mut w = NetworkWriter::new();
    data.write(&mut w);
    assert!(session.on_fpc_from_client(conn, w.as_bytes()));
}

#[test]
fn guard_shoots_class_d() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let paths = [
        root.join("schema/schema.json"),
        root.join("world/identities.json"),
        root.join("world/mapgen.json"),
        root.join("world/roles.json"),
        root.join("world/items.json"),
    ];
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
    let Some(fsp9) = items.firearms.get(item::GUN_FSP9).cloned() else {
        eprintln!("skipped: items.json predates the firearm data");
        return;
    };
    let mut rng = rand::thread_rng();
    let spawnpoints = RoleSpawnpoints::new(&roles, &facility, &mut rng);
    let waypoints = Waypoints::from_net_ids(vec![(100, [0.0, 0.0, 0.0]), (101, [40.0, 0.0, 0.0])]);

    let mut server = MirrorServer::new(ServerConfig::default());
    let mut world = World::new();
    let factory =
        PlayerFactory::new(schema.clone(), &templates, PlayerConfig::default(), 0).unwrap();
    let mut players = Players::new(factory, "salt".into());
    players.spawn_host(&mut world, &mut server, 0.0).unwrap();
    let mut session = Session::new(
        SessionConfig::default(),
        schema,
        spawnpoints,
        waypoints,
        None,
        20,
    );
    session.set_inventories(Inventories::new(items));
    session.set_ragdolls(Ragdolls::new(&roles, &templates));
    for conn in [1, 2] {
        server.on_connected(conn, 0.0);
        players
            .on_add_player(&mut world, &mut server, conn, 0.0)
            .unwrap()
            .unwrap();
        session.on_player_added(conn);
    }
    let ready = vec![
        (1, "ID_Offline_1".to_owned()),
        (2, "ID_Offline_2".to_owned()),
    ];
    session.update(&players, &mut world, &mut server, &ready, 0.0);
    session.set_role(
        1,
        role::FACILITY_GUARD,
        &players,
        &mut world,
        &mut server,
        0.1,
        &mut rng,
    );
    session.set_role(
        2,
        role::CLASS_D,
        &players,
        &mut world,
        &mut server,
        0.1,
        &mut rng,
    );
    session.update(&players, &mut world, &mut server, &ready, 0.2);
    received(&mut server, 0.2);
    assert_eq!(session.health(2).unwrap().health, 100.0);

    // The guard faces the Class-D five metres ahead and draws the FSP-9.
    place(&mut session, 1, 0.0, 0);
    place(&mut session, 2, 5.0, 0);
    let serial = session
        .inventories()
        .unwrap()
        .items(1)
        .iter()
        .find(|(_, t)| *t == item::GUN_FSP9)
        .unwrap()
        .0;
    let select = serial.to_le_bytes();
    session
        .inventories_mut()
        .unwrap()
        .select(1, &select, &players, &mut world)
        .unwrap();
    let fa = session.inventories().unwrap().firearms.get(serial).unwrap();
    assert_eq!(
        fa.magazine_ammo(),
        30,
        "loaded from the 60 rounds of the loadout"
    );
    assert!(!fa.cocked());
    let mut t = 0.3;
    while t < 2.0 {
        session.update(&players, &mut world, &mut server, &ready, t);
        t += 0.05;
    }
    let fa = session.inventories().unwrap().firearms.get(serial).unwrap();
    assert!(
        fa.cocked() && fa.chambered() == 1,
        "the first draw chambers a round"
    );
    received(&mut server, t);

    let victim_id = players.get(2).unwrap().player_id;
    let shoot = |now: f64| {
        let mut cmd = NetworkWriter::new();
        cmd.write_u8(fsp9.action_sync_id())
            .write_u8(0)
            .write_u8(29)
            .write_u8(0);
        at(0.0).write(&mut cmd);
        for c in [0.0f32, 0.0, 0.0, 1.0] {
            cmd.write_f32(c);
        }
        write_player_id(&mut cmd, victim_id);
        at(5.0).write(&mut cmd);
        let mut w = NetworkWriter::new();
        write_autosync(&mut w, serial, item::GUN_FSP9, cmd.as_bytes());
        let _ = now;
        w.into_bytes()
    };
    let mut hits = 0;
    let mut shots = 0;
    while session.role(2).unwrap().role == role::CLASS_D && shots < 30 {
        assert!(session.on_autosync(1, &shoot(t), t));
        let logs = session.update(&players, &mut world, &mut server, &ready, t);
        hits += logs
            .iter()
            .filter(|l| l.contains("shot connection 2"))
            .count();
        shots += 1;
        t += 0.2;
        session.update(&players, &mut world, &mut server, &ready, t);
    }
    assert_eq!(
        session.role(2).unwrap().role,
        role::SPECTATOR,
        "{hits} hits"
    );
    // The aim sits on the head/body border: headshots (x2) kill in three.
    assert!(hits >= 3, "a Class-D takes several 9 mm rounds ({hits})");
    let messages = received(&mut server, t);
    let ids = |conn: ConnectionId, name: &str| {
        messages
            .iter()
            .filter(|(c, m)| *c == conn && unpack(m).unwrap().0 == message_id(name))
            .count()
    };
    assert!(ids(1, HITMARKER) > 0);
    assert!(ids(2, DAMAGE_INDICATOR) > 0);
    assert!(ids(2, AUTOSYNC_MESSAGE) > 0, "others see the gunshots");
    let fa = session.inventories().unwrap().firearms.get(serial).unwrap();
    // One round chambered at the draw, one more for each shot.
    assert_eq!(fa.magazine_ammo(), 30 - shots - 1);
    eprintln!("{shots} shots, {hits} hits");

    // Reload: 30 rounds left in reserve refill the magazine.
    let mut cmd = NetworkWriter::new();
    cmd.write_u8(fsp9.reloader_sync_id()).write_u8(0);
    let mut w = NetworkWriter::new();
    write_autosync(&mut w, serial, item::GUN_FSP9, cmd.as_bytes());
    assert!(session.on_autosync(1, w.as_bytes(), t));
    let end = t + 6.0;
    while t < end {
        session.update(&players, &mut world, &mut server, &ready, t);
        t += 0.1;
    }
    let fa = session.inventories().unwrap().firearms.get(serial).unwrap();
    assert_eq!(fa.magazine_ammo(), 30);
    assert!(!fa.busy());
}
