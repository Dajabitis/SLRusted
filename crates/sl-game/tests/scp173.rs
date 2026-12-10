//! SCP-173 against a Class-D: looking at it counts as observing, looking away stops it, and a
//! neck snap from behind kills (spectator with a death screen, a ragdoll, a hitmarker). Needs the
//! extracted data (skipped otherwise).

use std::path::Path;
use std::sync::Arc;

use mirror_proto::{NetworkReader, NetworkWriter, message_id, unbatch, unpack};
use sl_game::damage::{HITMARKER, Ragdolls};
use sl_game::fpc::{SyncData, write_player_id};
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_game::roles::{ROLE_SYNC_INFO, role};
use sl_game::scp173::Scp173Params;
use sl_game::session::{Session, SessionConfig};
use sl_game::spawnpoints::{HumanRoleData, RoleSpawnpoints};
use sl_game::subroutines::{SUBROUTINE_MESSAGE, SubroutineMessage};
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

/// Moves a player to `z` metres from waypoint 32, looking along `rot_h` (0 is +z).
fn place(session: &mut Session, conn: ConnectionId, z: f32, rot_h: u16) {
    let data = SyncData {
        movement_state: 1,
        position: Some(RelativePosition {
            waypoint: 32,
            x: 0,
            y: 0,
            z: (z * 256.0) as i16,
            out_of_range: false,
        }),
        rotation: Some((rot_h, 32768)),
        custom: false,
    };
    let mut w = NetworkWriter::new();
    data.write(&mut w);
    assert!(session.on_fpc_from_client(conn, w.as_bytes()));
}

/// The observer counts SCP-173's tracker sent to `conn`.
fn observer_counts(messages: &[(ConnectionId, Vec<u8>)], conn: ConnectionId, index: u8) -> Vec<u8> {
    messages
        .iter()
        .filter(|(c, m)| *c == conn && unpack(m).unwrap().0 == message_id(SUBROUTINE_MESSAGE))
        .filter_map(|(_, m)| {
            let msg =
                SubroutineMessage::read(&mut NetworkReader::new(unpack(m).unwrap().1)).ok()?;
            (msg.index == index).then(|| msg.payload[0])
        })
        .collect()
}

#[test]
fn observed_then_snapped() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let paths = [
        root.join("schema/schema.json"),
        root.join("world/identities.json"),
        root.join("world/mapgen.json"),
        root.join("world/roles.json"),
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
    let Some(params) = Scp173Params::from_roles(&roles) else {
        eprintln!("skipped: roles.json predates the subroutine data");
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
    let observers_index = params.observers;
    let snap_index = params.snap;
    session.set_scp173(params);
    session.set_ragdolls(Ragdolls::new(&roles, &templates));
    for conn in [1, 2] {
        server.on_connected(conn, 0.0);
        players
            .on_add_player(&mut world, &mut server, conn, 0.0)
            .unwrap()
            .unwrap();
        session.on_player_added(conn);
    }
    session.set_nickname(1, "Statue".into());
    let ready = vec![
        (1, "ID_Offline_1".to_owned()),
        (2, "ID_Offline_2".to_owned()),
    ];
    session.update(&players, &mut world, &mut server, &ready, 0.0);
    session.set_role(1, 0, &players, &mut world, &mut server, 0.5, &mut rng);
    session.set_role(
        2,
        role::CLASS_D,
        &players,
        &mut world,
        &mut server,
        0.5,
        &mut rng,
    );
    received(&mut server, 0.5);

    // The Class-D looks at SCP-173 five metres ahead.
    place(&mut session, 1, 5.0, 0);
    place(&mut session, 2, 0.0, 0);
    session.update(&players, &mut world, &mut server, &ready, 1.0);
    let messages = received(&mut server, 1.0);
    assert_eq!(observer_counts(&messages, 2, observers_index), vec![1]);
    assert_eq!(observer_counts(&messages, 1, observers_index), vec![1]);

    // It turns around; SCP-173 walks up behind it.
    place(&mut session, 2, 0.0, 32768);
    place(&mut session, 1, 1.0, 32768);
    session.update(&players, &mut world, &mut server, &ready, 1.1);
    assert_eq!(
        observer_counts(&received(&mut server, 1.1), 1, observers_index),
        vec![0]
    );

    // The snap: target, both claimed positions and SCP-173's camera facing -z.
    let victim_id = players.get(2).unwrap().player_id;
    let mut payload = NetworkWriter::new();
    write_player_id(&mut payload, victim_id);
    RelativePosition {
        waypoint: 32,
        x: 0,
        y: 0,
        z: 0,
        out_of_range: false,
    }
    .write(&mut payload);
    RelativePosition {
        waypoint: 32,
        x: 0,
        y: 0,
        z: 256,
        out_of_range: false,
    }
    .write(&mut payload);
    payload.write_bytes(&[0, 127, 0, 0]);
    let msg = SubroutineMessage {
        index: snap_index,
        target: players.get(1).unwrap().player_id,
        role: 0,
        payload: payload.into_bytes(),
    };
    let mut w = NetworkWriter::new();
    msg.write(&mut w);
    let objects_before = world.objects().count();
    let logs = session
        .on_subroutine(1, w.as_bytes(), &players, &mut world, &mut server, 1.15)
        .unwrap();
    assert!(logs.iter().any(|l| l.contains("killed")), "{logs:?}");
    assert_eq!(session.role(2).unwrap().role, role::SPECTATOR);
    assert_eq!(world.objects().count(), objects_before + 1, "a ragdoll");

    let messages = received(&mut server, 1.15);
    // The victim's own spectator spawn data is the death screen: killed by SCP-173.
    let attacker_net_id = players.get(1).unwrap().net_id;
    let victim_net_id = players.get(2).unwrap().net_id;
    let sync = messages
        .iter()
        .find(|(c, m)| {
            *c == 2
                && unpack(m).unwrap().0 == message_id(ROLE_SYNC_INFO)
                && unpack(m).unwrap().1[..4] == victim_net_id.to_le_bytes()
        })
        .map(|(_, m)| unpack(m).unwrap().1.to_vec())
        .expect("RoleSyncInfo to the victim");
    let mut expected = victim_net_id.to_le_bytes().to_vec();
    expected.push(role::SPECTATOR as u8);
    let public = expected.clone();
    expected.push(sl_game::roles::spawn_flags::ALL);
    expected.push(1);
    expected.extend(attacker_net_id.to_le_bytes());
    expected.extend([7, 0]);
    expected.extend(b"Statue");
    expected.push(0);
    assert_eq!(sync, expected);
    assert!(
        messages.iter().any(|(conn, packet)| {
            let (id, payload) = unpack(packet).unwrap();
            *conn == 1 && id == message_id(ROLE_SYNC_INFO) && payload == public.as_slice()
        }),
        "observers get neither private flags nor the victim's death screen"
    );
    assert!(
        messages
            .iter()
            .any(|(c, m)| *c == 1 && unpack(m).unwrap().0 == message_id(HITMARKER)),
        "hitmarker for SCP-173"
    );
}
