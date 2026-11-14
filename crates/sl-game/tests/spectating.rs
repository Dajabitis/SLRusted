use mirror_proto::NetworkWriter;
use mirror_proto::{NetworkReader, message_id, unbatch, unpack};
use sl_game::damage::{DamageHandler, translation};
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_game::roles::{PlayerRole, role};
use sl_game::session::spectating::{Spectating, TargetError, handle_target_message};
use sl_game::session::{Session, SessionConfig};
use sl_game::spawnpoints::{HumanRoleData, RoleSpawnpoints};
use sl_game::waypoints::Waypoints;
use sl_mapgen::{MapGenData, MapGenerator};
use sl_net::world::World;
use sl_net::{MirrorServer, ServerConfig};
use std::path::Path;
use std::sync::Arc;

fn role_state(role_id: i8) -> PlayerRole {
    PlayerRole {
        role: role_id,
        ..Default::default()
    }
}

fn target_payload(net_id: u32) -> Vec<u8> {
    let mut writer = NetworkWriter::new();
    writer.write_u32(net_id);
    writer.into_bytes()
}

fn read_stat_messages(server: &mut MirrorServer) -> Vec<(i32, u32, u8, u8, Vec<u8>)> {
    let mut out = Vec::new();
    while let Some(transmit) = server.poll_transmit() {
        for message in unbatch(&transmit.data).unwrap().1 {
            let (id, payload) = unpack(message).unwrap();
            if id != message_id(sl_game::stats::STAT_MESSAGE) {
                continue;
            }
            let mut reader = NetworkReader::new(payload);
            let net_id = reader.read_u32().unwrap();
            let stat_id = reader.read_u8().unwrap();
            let value_type = reader.read_u8().unwrap();
            out.push((
                transmit.conn,
                net_id,
                stat_id,
                value_type,
                reader.rest().to_vec(),
            ));
        }
    }
    out
}

#[test]
fn session_sends_private_stats_to_owner_and_only_the_selected_spectator() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let files = [
        "schema/schema.json",
        "world/identities.json",
        "world/mapgen.json",
        "world/roles.json",
    ];
    let paths: Vec<_> = files.iter().map(|file| data.join(file)).collect();
    if paths.iter().any(|path| !path.exists()) {
        eprintln!("skipped: extracted data missing");
        return;
    }
    let schema = Arc::new(sl_proto::Schema::load(&paths[0]).unwrap());
    let templates = sl_proto::Templates::load(&schema, &paths[1]).unwrap();
    let facility = MapGenerator::new(&MapGenData::load(&paths[2]).unwrap())
        .unwrap()
        .generate(1_337);
    let role_data: Vec<HumanRoleData> =
        serde_json::from_str(&std::fs::read_to_string(&paths[3]).unwrap()).unwrap();

    let mut server = MirrorServer::new(ServerConfig::default());
    let mut world = World::new();
    let factory =
        PlayerFactory::new(schema.clone(), &templates, PlayerConfig::default(), 0).unwrap();
    let mut players = Players::new(factory, "spectating-test".into());
    players.spawn_host(&mut world, &mut server, 0.0).unwrap();
    let spawnpoints = RoleSpawnpoints::new(&role_data, &facility, &mut rand::thread_rng());
    let mut session = Session::new(
        SessionConfig::default(),
        schema,
        spawnpoints,
        Waypoints::default(),
        None,
        20,
    );

    let mut ready = Vec::new();
    for conn in [1, 2, 3, 4] {
        server.on_connected(conn, 0.0);
        players
            .on_add_player(&mut world, &mut server, conn, 0.0)
            .unwrap()
            .unwrap();
        session.on_player_added(conn);
        ready.push((conn, format!("ID_Offline_{conn}")));
    }
    session.update(&players, &mut world, &mut server, &ready, 0.0);
    for (conn, role_id) in [
        (1, role::CLASS_D),
        (2, role::SCIENTIST),
        (3, role::SPECTATOR),
        (4, role::SPECTATOR),
    ] {
        session.set_role(
            conn,
            role_id,
            &players,
            &mut world,
            &mut server,
            1.0,
            &mut rand::thread_rng(),
        );
    }
    session.update(&players, &mut world, &mut server, &ready, 2.0);
    server.broadcast(2.0, |_| vec![]);
    let _ = read_stat_messages(&mut server);

    let target_one = players.get(1).unwrap().net_id;
    let target_two = players.get(2).unwrap().net_id;
    assert!(session.on_spectated_net_id(
        3,
        &target_payload(target_one),
        &players,
        &mut server,
        3.0,
    ));
    assert!(session.on_spectated_net_id(
        4,
        &target_payload(target_two),
        &players,
        &mut server,
        3.0,
    ));
    server.broadcast(3.0, |_| vec![]);
    let snapshots = read_stat_messages(&mut server);
    let hp = snapshots
        .iter()
        .filter(|(_, net_id, stat, value_type, _)| {
            *net_id == target_one && *stat == 0 && *value_type == 0
        })
        .map(|(conn, _, _, _, payload)| (*conn, u16::from_le_bytes([payload[0], payload[1]])))
        .collect::<Vec<_>>();
    assert!(
        hp.contains(&(1, 100)),
        "target owner gets live current HP: {hp:?}"
    );
    assert!(
        hp.contains(&(3, 100)),
        "selected spectator gets live current HP: {hp:?}"
    );
    assert!(!hp.iter().any(|(conn, _)| *conn == 2 || *conn == 4));

    session.deal_damage(
        1,
        DamageHandler::universal(30.0, translation::DECONTAMINATION),
        None,
        &players,
        &mut world,
        &mut server,
        4.0,
    );
    server.broadcast(4.0, |_| vec![]);
    let updates = read_stat_messages(&mut server);
    let changed_hp = updates
        .iter()
        .filter(|(_, net_id, stat, value_type, _)| {
            *net_id == target_one && *stat == 0 && *value_type == 0
        })
        .map(|(conn, _, _, _, payload)| (*conn, u16::from_le_bytes([payload[0], payload[1]])))
        .collect::<Vec<_>>();
    assert!(
        changed_hp.contains(&(1, 70)),
        "owner health update: {changed_hp:?}"
    );
    assert!(
        changed_hp.contains(&(3, 70)),
        "only the spectator observing this target receives the private HP update: {changed_hp:?}"
    );
    assert!(!changed_hp.iter().any(|(conn, _)| *conn == 2 || *conn == 4));

    session.set_role(
        3,
        role::CLASS_D,
        &players,
        &mut world,
        &mut server,
        5.0,
        &mut rand::thread_rng(),
    );
    session.deal_damage(
        1,
        DamageHandler::universal(10.0, translation::DECONTAMINATION),
        None,
        &players,
        &mut world,
        &mut server,
        6.0,
    );
    server.broadcast(6.0, |_| vec![]);
    let after_role_change = read_stat_messages(&mut server);
    assert!(
        after_role_change
            .iter()
            .any(|(conn, net_id, stat, kind, payload)| {
                *conn == 1
                    && *net_id == target_one
                    && *stat == 0
                    && *kind == 0
                    && u16::from_le_bytes([payload[0], payload[1]]) == 60
            })
    );
    assert!(
        !after_role_change
            .iter()
            .any(|(conn, net_id, stat, kind, _)| {
                *conn == 3 && *net_id == target_one && *stat == 0 && *kind == 0
            })
    );

    let disconnected = players.get(4).unwrap();
    session.on_disconnected(4, Some(disconnected.net_id));
    players.on_disconnected(&mut world, &mut server, 4, 7.0);
    server.on_disconnected(4);
    server.on_connected(4, 7.0);
    players
        .on_add_player(&mut world, &mut server, 4, 7.0)
        .unwrap()
        .unwrap();
    session.on_player_added(4);
    session.set_role(
        4,
        role::SPECTATOR,
        &players,
        &mut world,
        &mut server,
        7.0,
        &mut rand::thread_rng(),
    );
    assert!(session.on_spectated_net_id(
        4,
        &target_payload(target_two),
        &players,
        &mut server,
        8.0,
    ));
    session.deal_damage(
        2,
        DamageHandler::universal(20.0, translation::DECONTAMINATION),
        None,
        &players,
        &mut world,
        &mut server,
        8.0,
    );
    server.broadcast(8.0, |_| vec![]);
    let after_reconnect = read_stat_messages(&mut server);
    assert!(
        after_reconnect
            .iter()
            .any(|(conn, net_id, stat, kind, payload)| {
                *conn == 4
                    && *net_id == target_two
                    && *stat == 0
                    && *kind == 0
                    && u16::from_le_bytes([payload[0], payload[1]]) == 80
            })
    );
    assert!(
        !after_reconnect.iter().any(|(conn, net_id, stat, kind, _)| {
            *conn == 3 && *net_id == target_two && *stat == 0 && *kind == 0
        })
    );
}

#[test]
fn accepts_only_spectator_target_messages_and_enforces_hidden_targets() {
    let mut state = Spectating::default();
    let payload = target_payload(77);
    assert!(
        !handle_target_message(
            &mut state,
            4,
            role_state(role::CLASS_D),
            &payload,
            Some(true)
        )
        .unwrap()
    );
    assert_eq!(state.target_of(4), None);

    assert!(
        handle_target_message(
            &mut state,
            4,
            role_state(role::SPECTATOR),
            &payload,
            Some(true)
        )
        .unwrap()
    );
    assert_eq!(state.target_of(4), Some(77));

    let hidden = target_payload(78);
    assert!(
        !handle_target_message(
            &mut state,
            4,
            role_state(role::SPECTATOR),
            &hidden,
            Some(false)
        )
        .unwrap()
    );
    assert_eq!(
        state.target_of(4),
        Some(77),
        "rejected selection preserves prior target"
    );

    // The native handler accepts unknown net ids; they may resolve after the message arrives.
    assert!(
        handle_target_message(
            &mut state,
            4,
            role_state(role::SPECTATOR),
            &target_payload(999),
            None
        )
        .unwrap()
    );
    assert_eq!(state.target_of(4), Some(999));

    assert!(
        handle_target_message(
            &mut state,
            4,
            role_state(role::OVERWATCH),
            &hidden,
            Some(false)
        )
        .unwrap()
    );
    assert_eq!(state.target_of(4), Some(78));
}

#[test]
fn target_payload_must_be_exactly_one_net_id() {
    assert_eq!(
        Spectating::read_target(&target_payload(0x1234_5678)),
        Ok(0x1234_5678)
    );
    assert_eq!(Spectating::read_target(&[]), Err(TargetError::Malformed));
    assert_eq!(
        Spectating::read_target(&[1, 0, 0, 0, 0]),
        Err(TargetError::Malformed)
    );
}

#[test]
fn role_changes_and_disconnects_clear_observer_and_target_links() {
    let mut state = Spectating::default();
    state.on_role_changed(4, true);
    assert_eq!(state.target_of(4), Some(0));
    assert!(
        state
            .set_target(4, role_state(role::SPECTATOR), 77, Some(true))
            .unwrap()
    );
    assert!(
        state
            .set_target(5, role_state(role::OVERWATCH), 77, Some(false))
            .unwrap()
    );
    assert!(state.is_spectating(4, 77));

    let cleared = state.on_target_role_changed(77, false);
    assert_eq!(cleared, vec![4, 5]);
    assert_eq!(state.target_of(4), Some(0));
    assert!(!state.is_spectating(4, 77));

    assert!(
        state
            .set_target(4, role_state(role::SPECTATOR), 77, Some(true))
            .unwrap()
    );
    assert_eq!(state.on_disconnected(5, 77), vec![4]);
    assert_eq!(state.target_of(5), None);
    assert_eq!(state.target_of(4), Some(0));
    state.on_role_changed(4, false);
    assert_eq!(state.target_of(4), None);
}
