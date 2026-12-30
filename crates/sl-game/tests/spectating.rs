mod fixture_guard;

use mirror_proto::NetworkWriter;
use mirror_proto::{NetworkReader, message_id, unbatch, unpack};
use sl_game::damage::{DamageHandler, translation};
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_game::roles::{PlayerRole, ROLE_SYNC_INFO, role};
use sl_game::session::spectating::{
    SPECTATABLE_VISIBILITY_MESSAGE, Spectating, TargetError, handle_target_message,
};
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

/// The `(connection, target player id, hidden)` of every `SpectatableVisibilityMessage`.
fn read_visibility_messages(server: &mut MirrorServer) -> Vec<(i32, i32, bool)> {
    let mut out = Vec::new();
    while let Some(transmit) = server.poll_transmit() {
        for message in unbatch(&transmit.data).unwrap().1 {
            let (id, payload) = unpack(message).unwrap();
            if id != message_id(SPECTATABLE_VISIBILITY_MESSAGE) {
                continue;
            }
            let mut reader = NetworkReader::new(payload);
            let player_id = sl_game::fpc::read_player_id(&mut reader).unwrap();
            let hidden = reader.read_bool().unwrap();
            assert_eq!(reader.remaining(), 0, "exactly a player id and a bool");
            out.push((transmit.conn, player_id, hidden));
        }
    }
    out
}

/// The `(connection, target net id, role, spawn data)` of every `RoleSyncInfo`.
fn read_role_syncs(server: &mut MirrorServer) -> Vec<(i32, u32, i8, Vec<u8>)> {
    let mut out = Vec::new();
    while let Some(transmit) = server.poll_transmit() {
        for message in unbatch(&transmit.data).unwrap().1 {
            let (id, payload) = unpack(message).unwrap();
            if id != message_id(ROLE_SYNC_INFO) {
                continue;
            }
            let mut reader = NetworkReader::new(payload);
            let net_id = reader.read_u32().unwrap();
            let role = reader.read_i8().unwrap();
            out.push((transmit.conn, net_id, role, reader.rest().to_vec()));
        }
    }
    out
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
fn session_sends_private_stats_to_owner_and_every_spectator() {
    let data = std::env::var_os("SLRUSTED_TEST_DATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"));
    let files = [
        "schema/schema.json",
        "world/identities.json",
        "world/mapgen.json",
        "world/roles.json",
    ];
    let paths: Vec<_> = files.iter().map(|file| data.join(file)).collect();
    if let Some(path) = paths.iter().find(|path| !path.exists()) {
        fixture_guard::missing(path.display());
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
        "a spectator gets live current HP: {hp:?}"
    );
    assert!(
        hp.contains(&(4, 100)),
        "a spectator watching another target also gets live current HP: {hp:?}"
    );
    assert!(!hp.iter().any(|(conn, _)| *conn == 2));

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
        "every spectator receives the private HP update: {changed_hp:?}"
    );
    assert!(
        changed_hp.contains(&(4, 70)),
        "including a spectator watching another target: {changed_hp:?}"
    );
    assert!(!changed_hp.iter().any(|(conn, _)| *conn == 2));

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
fn entering_spectator_refreshes_every_living_players_stats() {
    let data = std::env::var_os("SLRUSTED_TEST_DATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"));
    let files = [
        "schema/schema.json",
        "world/identities.json",
        "world/mapgen.json",
        "world/roles.json",
    ];
    let paths: Vec<_> = files.iter().map(|file| data.join(file)).collect();
    if let Some(path) = paths.iter().find(|path| !path.exists()) {
        fixture_guard::missing(path.display());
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
    for conn in [1, 2, 3] {
        server.on_connected(conn, 0.0);
        players
            .on_add_player(&mut world, &mut server, conn, 0.0)
            .unwrap()
            .unwrap();
        session.on_player_added(conn);
        ready.push((conn, format!("ID_Offline_{conn}")));
    }
    for (conn, role_id) in [(1, role::CLASS_D), (2, role::SCIENTIST), (3, role::CLASS_D)] {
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
    let _ = read_stat_messages(&mut server);

    let target_one = players.get(1).unwrap().net_id;
    let target_two = players.get(2).unwrap().net_id;
    let observer_net_id = players.get(3).unwrap().net_id;

    // `SyncedStatMessages.OnRoleChanged`: the full snapshot is immediate and independent of the
    // selected target. Both current and max values are sent for every non-private stat.
    session.set_role(
        3,
        role::SPECTATOR,
        &players,
        &mut world,
        &mut server,
        3.0,
        &mut rand::thread_rng(),
    );
    server.broadcast(3.0, |_| vec![]);
    let refresh = read_stat_messages(&mut server);
    for net_id in [target_one, target_two] {
        for value_type in [0, 1] {
            assert!(
                refresh.iter().any(|(conn, id, stat, kind, _)| {
                    *conn == 3 && *id == net_id && *stat == 0 && *kind == value_type
                }),
                "new spectator misses current/max HP of {net_id}: {refresh:?}"
            );
        }
        assert!(
            refresh
                .iter()
                .any(|(conn, id, stat, _, _)| { *conn == 3 && *id == net_id && *stat == 3 }),
            "new spectator misses the public admin flags stat of {net_id}"
        );
    }
    // The role-change update also sends the observer's own zeroed stats to itself; that is
    // separate from the snapshot of living players above.
    assert!(
        refresh
            .iter()
            .any(|(_, id, stat, _, _)| *id == observer_net_id && *stat == 0),
        "the new role's own stats still reach its owner"
    );

    // The refresh happens on every transition into a spectator role, not just on the first one.
    session.set_role(
        3,
        role::CLASS_D,
        &players,
        &mut world,
        &mut server,
        4.0,
        &mut rand::thread_rng(),
    );
    session.update(&players, &mut world, &mut server, &ready, 4.5);
    let _ = read_stat_messages(&mut server);
    session.set_role(
        3,
        role::OVERWATCH,
        &players,
        &mut world,
        &mut server,
        5.0,
        &mut rand::thread_rng(),
    );
    server.broadcast(5.0, |_| vec![]);
    let overwatch_refresh = read_stat_messages(&mut server);
    assert!(
        overwatch_refresh.iter().any(|(conn, id, stat, kind, _)| {
            *conn == 3 && *id == target_one && *stat == 0 && *kind == 0
        }),
        "OverwatchRole inherits the spectator refresh: {overwatch_refresh:?}"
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
    assert_eq!(state.on_disconnected(5, Some(77)), vec![4]);
    assert_eq!(state.target_of(5), None);
    assert_eq!(state.target_of(4), Some(0));
    state.on_role_changed(4, false);
    assert_eq!(state.target_of(4), None);
}

/// A running session with the host and the given offline players.
struct Fixture {
    server: MirrorServer,
    world: World,
    players: Players,
    session: Session,
    ready: Vec<(i32, String)>,
}

fn fixture() -> Option<Fixture> {
    let data = std::env::var_os("SLRUSTED_TEST_DATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"));
    let files = [
        "schema/schema.json",
        "world/identities.json",
        "world/mapgen.json",
        "world/roles.json",
    ];
    let paths: Vec<_> = files.iter().map(|file| data.join(file)).collect();
    if let Some(path) = paths.iter().find(|path| !path.exists()) {
        fixture_guard::missing(path.display());
        return None;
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
    let session = Session::new(
        SessionConfig::default(),
        schema,
        spawnpoints,
        Waypoints::default(),
        None,
        20,
    );
    Some(Fixture {
        server,
        world,
        players,
        session,
        ready: Vec::new(),
    })
}

impl Fixture {
    fn join(&mut self, conn: i32, now: f64) {
        self.server.on_connected(conn, now);
        self.players
            .on_add_player(&mut self.world, &mut self.server, conn, now)
            .unwrap()
            .unwrap();
        self.session.on_player_added(conn);
        self.ready.push((conn, format!("ID_Offline_{conn}")));
    }

    fn set_role(&mut self, conn: i32, role_id: i8, now: f64) {
        self.session.set_role(
            conn,
            role_id,
            &self.players,
            &mut self.world,
            &mut self.server,
            now,
            &mut rand::thread_rng(),
        );
    }

    fn flush(&mut self, now: f64) {
        self.server.broadcast(now, |_| vec![]);
    }
}

#[test]
fn hidden_spectatables_are_broadcast_and_replayed() {
    let Some(mut f) = fixture() else {
        return;
    };
    for conn in [1, 2, 3] {
        f.join(conn, 0.0);
    }
    f.session
        .update(&f.players, &mut f.world, &mut f.server, &f.ready, 0.0);
    f.set_role(3, role::SPECTATOR, 1.0);
    f.flush(1.0);
    let _ = read_visibility_messages(&mut f.server);

    let target = f.players.get(2).unwrap().player_id;
    f.session
        .set_spectatable_hidden(2, true, &f.players, &mut f.server, 2.0);
    f.flush(2.0);
    assert_eq!(
        read_visibility_messages(&mut f.server),
        vec![(1, target, true), (2, target, true), (3, target, true)],
        "every ready client, the target included, is told the new state"
    );

    // `SpectatableVisibilityManager.OnPlayerAdded`: a late client gets the hidden players.
    f.join(4, 3.0);
    assert!(
        f.session
            .on_ready_client(4, &f.players, &mut f.world, &mut f.server, 3.0)
            .is_none()
    );
    f.flush(3.0);
    // Exact, not `contains`: the replay must reach only the new client and
    // only the hidden player (a broadcast, or marking everyone hidden,
    // would still satisfy a `contains` check but break the late joiner).
    assert_eq!(
        read_visibility_messages(&mut f.server),
        vec![(4, target, true)],
        "the hidden player is replayed to the new client only"
    );

    f.session
        .set_spectatable_hidden(2, false, &f.players, &mut f.server, 4.0);
    f.flush(4.0);
    assert!(
        read_visibility_messages(&mut f.server).contains(&(3, target, false)),
        "showing the player again reaches the clients"
    );

    // `ReferenceHub.OnPlayerRemoved`: the state goes with the player.
    f.session
        .set_spectatable_hidden(2, true, &f.players, &mut f.server, 5.0);
    let net_id = f.players.get(2).unwrap().net_id;
    f.session.on_disconnected(2, Some(net_id));
    f.flush(5.0);
    let _ = read_visibility_messages(&mut f.server);
    f.join(5, 6.0);
    assert!(
        f.session
            .on_ready_client(5, &f.players, &mut f.world, &mut f.server, 6.0)
            .is_none()
    );
    f.flush(6.0);
    assert!(
        !read_visibility_messages(&mut f.server)
            .iter()
            .any(|(conn, player_id, _)| *conn == 5 && *player_id == target),
        "a removed player is not replayed as hidden"
    );
}

#[test]
fn hidden_module_rejects_spectator_selection_and_allows_overwatch() {
    let Some(mut f) = fixture() else {
        return;
    };
    f.join(1, 0.0);
    f.join(2, 0.0);
    f.set_role(1, role::CLASS_D, 1.0);
    f.set_role(2, role::SPECTATOR, 1.0);
    f.session
        .set_spectatable_hidden(1, true, &f.players, &mut f.server, 1.0);
    let target = f.players.get(1).unwrap().net_id;

    for (time, permitted) in [(2.0, false), (4.0, true)] {
        if permitted {
            f.set_role(2, role::OVERWATCH, time - 1.0);
        }
        f.flush(time - 0.1);
        let _ = read_stat_messages(&mut f.server);
        assert!(f.session.on_spectated_net_id(
            2,
            &target_payload(target),
            &f.players,
            &mut f.server,
            time,
        ));
        f.flush(time);
        assert_eq!(
            read_stat_messages(&mut f.server)
                .iter()
                .any(|(_, id, _, _, _)| *id == target),
            permitted,
        );
    }
}

#[test]
fn overwatch_role_is_obfuscated_without_gameplay_data() {
    let Some(mut f) = fixture() else {
        return;
    };
    for conn in [1, 2, 3] {
        f.join(conn, 0.0);
    }
    f.session
        .update(&f.players, &mut f.world, &mut f.server, &f.ready, 0.0);
    f.set_role(2, role::CLASS_D, 1.0);
    f.set_role(3, role::SPECTATOR, 1.0);
    f.flush(1.0);
    let _ = read_role_syncs(&mut f.server);

    let net_id = f.players.get(1).unwrap().net_id;
    f.set_role(1, role::OVERWATCH, 2.0);
    f.flush(2.0);
    let syncs = read_role_syncs(&mut f.server);
    let roles: Vec<(i32, i8)> = syncs
        .iter()
        .filter(|(_, target, _, _)| *target == net_id)
        .map(|(conn, _, role_id, _)| (*conn, *role_id))
        .collect();
    assert_eq!(
        roles,
        vec![
            (1, role::OVERWATCH),
            (2, role::SPECTATOR),
            (3, role::SPECTATOR)
        ],
        "only the owner sees the Overwatch role"
    );
    let own = syncs
        .iter()
        .find(|(conn, target, _, _)| *conn == 1 && *target == net_id)
        .unwrap();
    assert_eq!(
        own.3,
        vec![sl_game::roles::spawn_flags::ALL, 0],
        "owner flags precede the empty death screen"
    );

    f.session.set_gameplay_data(3, true);
    f.set_role(1, role::OVERWATCH, 3.0);
    f.flush(3.0);
    let roles: Vec<(i32, i8)> = read_role_syncs(&mut f.server)
        .iter()
        .filter(|(_, target, _, _)| *target == net_id)
        .map(|(conn, _, role_id, _)| (*conn, *role_id))
        .collect();
    assert_eq!(
        roles,
        vec![
            (1, role::OVERWATCH),
            (2, role::SPECTATOR),
            (3, role::OVERWATCH)
        ],
        "GameplayData holders see the real role"
    );
}

#[test]
fn filmmaker_has_no_body_health_or_spectatable_module() {
    let Some(mut f) = fixture() else {
        return;
    };
    for conn in [1, 2, 3] {
        f.join(conn, 0.0);
    }
    f.session
        .update(&f.players, &mut f.world, &mut f.server, &f.ready, 0.0);
    f.set_role(3, role::SPECTATOR, 1.0);
    f.set_role(2, role::FILMMAKER, 1.0);
    f.flush(1.0);

    assert_eq!(f.session.team_of(2), sl_game::roles::team::DEAD as i32);
    assert!(f.session.health(2).is_none(), "no health bar");
    assert!(!f.session.role(2).unwrap().is_alive());
    // No first person body, no target for the spectators and no voice module either:
    // `FilmmakerRole` implements neither `IFpcRole`, `ISpectatableRole` nor `IVoiceRole`
    // (`is_spectatable` and `VoiceRole::for_role` cover the last two in their own tests).
}

#[test]
#[ignore = "requires the local stock PB2 schema, identity, map and role fixtures"]
fn pb2_late_spectator_initializes_known_targets_before_local_role_once() {
    use mirror_proto::Message;
    use sl_game::roles::{ROLE_SYNC_INFO_PACK, is_fpc};
    use sl_game::waypoints::RelativePosition;

    let data = std::path::PathBuf::from(
        std::env::var_os("SLRUSTED_TEST_DATA").expect("explicit PB2 data root"),
    );
    let schema = Arc::new(sl_proto::Schema::load(&data.join("schema/schema.json")).unwrap());
    let templates =
        sl_proto::Templates::load(&schema, &data.join("world/identities.json")).unwrap();
    let facility = MapGenerator::new(&MapGenData::load(&data.join("world/mapgen.json")).unwrap())
        .unwrap()
        .generate(1337);
    let known_roles: Vec<HumanRoleData> =
        serde_json::from_slice(&std::fs::read(data.join("world/roles.json")).unwrap()).unwrap();

    let mut server = MirrorServer::new(ServerConfig::default());
    let mut world = World::new();
    let factory =
        PlayerFactory::new(schema.clone(), &templates, PlayerConfig::default(), 0).unwrap();
    let mut players = Players::new(factory, "late-spectator".into());
    let host = players.spawn_host(&mut world, &mut server, 0.0).unwrap();
    // The real RoundSummary is required on the stock client for RoundInProgress.
    let summary = templates
        .scene
        .iter()
        .find(|t| t.behaviour_index(sl_game::round_end::COMPONENT).is_some())
        .expect("PB2 RoundSummary scene identity")
        .clone();
    let summary_id = world.spawn(
        &mut server,
        sl_game::objects::instantiate(&summary),
        None,
        0.0,
    );

    let mut rng = rand::thread_rng();
    let mut session = Session::new(
        SessionConfig {
            online_mode: false,
            late_join_time: 0.0,
            ..Default::default()
        },
        schema,
        RoleSpawnpoints::new(&known_roles, &facility, &mut rng),
        Waypoints::from_net_ids(vec![(100, [0.0; 3])]),
        None,
        20,
    );
    session.set_round_summary(summary_id, summary, 0.0);
    let notices = std::cell::RefCell::new(Vec::new());
    let round_notice = |p: &[u8]| {
        matches!(Message::decode(p).unwrap(), Some(Message::Rpc(call))
            if call.function_hash == mirror_proto::function_hash("System.Void CharacterClassManager::RpcRoundStarted()"))
    };
    let packets = |server: &mut MirrorServer, now, observer| {
        server.flush(now);
        let mut out = Vec::new();
        while let Some(t) = server.poll_transmit() {
            for p in unbatch(&t.data).unwrap().1 {
                if round_notice(p) {
                    let Some(Message::Rpc(call)) = Message::decode(p).unwrap() else {
                        unreachable!()
                    };
                    assert_eq!(call.net_id, host.net_id);
                    assert!(call.payload.is_empty());
                    notices.borrow_mut().push(t.conn);
                }
                if observer == t.conn {
                    out.push(p.to_vec());
                }
            }
        }
        out
    };
    let mut ready = vec![];
    for (conn, role) in [(1, role::CLASS_D), (2, role::SCIENTIST)] {
        server.on_connected(conn, 0.0);
        players
            .on_add_player(&mut world, &mut server, conn, 0.0)
            .unwrap()
            .unwrap();
        session.on_player_added(conn);
        ready.push((conn, format!("local_{conn}")));
        session.set_role(conn, role, &players, &mut world, &mut server, 0.0, &mut rng);
    }
    let (dummy_conn, dummy) = players
        .spawn_dummy(&mut world, &mut server, "Dummy", 0.0)
        .unwrap();
    session.on_player_added(dummy_conn);
    session.set_role(
        dummy_conn,
        role::CLASS_D,
        &players,
        &mut world,
        &mut server,
        0.0,
        &mut rng,
    );
    // An ordinary observed hub exists before the round starts, but its game
    // ready/role decision happens later. It receives the genuine start first.
    let already_notified = 4;
    server.on_connected(already_notified, 0.0);
    let preexisting = players
        .on_add_player(&mut world, &mut server, already_notified, 0.0)
        .unwrap()
        .unwrap();
    session.on_player_added(already_notified);
    session.update(&players, &mut world, &mut server, &ready, 0.0);
    assert!(session.force_start(&mut world, 0.0));
    session.update(&players, &mut world, &mut server, &ready, 1.0);
    assert!(session.round_started());
    for (peer, position) in [
        (1, [1.0, 0.9, 2.0]),
        (2, [10.0, 0.9, 3.0]),
        (dummy_conn, [20.0, 0.9, 4.0]),
    ] {
        assert!(session.teleport(peer, position, &mut server, 1.0));
    }
    let first = players.get(1).unwrap().net_id;
    let second = players.get(2).unwrap().net_id;
    let _ = packets(&mut server, 1.0, 3);
    assert_eq!(
        std::mem::take(&mut *notices.borrow_mut()),
        vec![1, 2, already_notified],
        "real round start remains exactly once per existing client"
    );
    assert_eq!(session.role(already_notified).unwrap().role, role::NONE);
    session.on_ready_client(already_notified, &players, &mut world, &mut server, 1.05);
    assert_eq!(
        session.role(already_notified).unwrap().role,
        role::SPECTATOR
    );
    let _ = packets(&mut server, 1.05, already_notified);
    assert!(
        notices.borrow().is_empty(),
        "a hub that saw the actual round start must not receive the compatibility notice"
    );
    session.on_disconnected(already_notified, Some(preexisting.net_id));
    players.on_disconnected(&mut world, &mut server, already_notified, 1.06);
    server.on_disconnected(already_notified);
    let _ = packets(&mut server, 1.06, already_notified);

    session.set_spectatable_hidden(dummy_conn, true, &players, &mut server, 1.1);
    // A client leaving between roster and the staged role must never leave
    // an outstanding transition for a reused connection id.
    let late = 3;
    server.on_connected(late, 1.5);
    let departed = players
        .on_add_player(&mut world, &mut server, late, 1.5)
        .unwrap()
        .unwrap();
    session.on_player_added(late);
    session.on_ready_client(late, &players, &mut world, &mut server, 1.5);
    assert_eq!(session.role(late).unwrap().role, role::NONE);
    let _ = packets(&mut server, 1.5, late);
    session.on_disconnected(late, Some(departed.net_id));
    players.on_disconnected(&mut world, &mut server, late, 1.6);
    server.on_disconnected(late);
    let _ = packets(&mut server, 1.6, late);
    assert!(
        notices.borrow().is_empty(),
        "cancellation before role must not notify"
    );

    let mut previous_incarnation = Some(departed.net_id);
    for now in [2.0, 5.0] {
        let late = 3;
        server.on_connected(late, now);
        assert!(
            session
                .ready_effective_player_view_position(late, &players, &world, &server)
                .is_none()
        );
        let observer = players
            .on_add_player(&mut world, &mut server, late, now)
            .unwrap()
            .unwrap();
        assert_ne!(previous_incarnation, Some(observer.net_id));
        previous_incarnation = Some(observer.net_id);
        session.on_player_added(late);
        ready.push((late, format!("local_{late}")));

        session.on_ready_client(late, &players, &mut world, &mut server, now);
        assert_eq!(session.role(late).unwrap().role, role::NONE);
        // Repeated Ready before the staged transition must not duplicate it.
        session.on_ready_client(late, &players, &mut world, &mut server, now);
        let mut received = packets(&mut server, now, late);
        assert!(
            notices.borrow().is_empty(),
            "must not notify before applying own role"
        );
        assert!(received.iter().all(|p| {
            let (id, body) = unpack(p).unwrap();
            id != message_id(ROLE_SYNC_INFO)
                || NetworkReader::new(body).read_u32().unwrap() != observer.net_id
        }));
        session.update(&players, &mut world, &mut server, &ready, now + 0.01);
        assert_eq!(session.role(late).unwrap().role, role::SPECTATOR);
        received.extend(packets(&mut server, now + 0.01, late));
        assert_eq!(
            std::mem::take(&mut *notices.borrow_mut()),
            vec![late],
            "only the new late spectator is notified"
        );
        let mut spawned = std::collections::HashSet::new();
        let mut packed_roles = std::collections::HashMap::new();
        let mut pack_count = 0;
        let mut self_spectator_count = 0;
        let mut round_notice_count = 0;
        let mut dummy_hidden = false;
        let required = [
            host.net_id,
            summary_id,
            first,
            second,
            dummy.net_id,
            observer.net_id,
        ];
        for packet in received {
            if round_notice(&packet) {
                assert_eq!(
                    self_spectator_count, 1,
                    "local spectator role precedes notification"
                );
                round_notice_count += 1;
            }
            match Message::decode(&packet).unwrap() {
                Some(Message::Spawn(spawn)) => {
                    spawned.insert(spawn.net_id);
                }
                _ => {}
            }
            let (id, body) = unpack(&packet).unwrap();
            let mut reader = NetworkReader::new(body);
            if id == message_id(ROLE_SYNC_INFO_PACK) {
                pack_count += 1;
                assert_eq!(pack_count, 1, "initial roster must be sent once");
                assert!(
                    required.iter().all(|id| spawned.contains(id)),
                    "all identities before packed roles"
                );
                let count = reader.read_u16().unwrap();
                for _ in 0..count {
                    let net_id = reader.read_u32().unwrap();
                    let role = reader.read_i8().unwrap();
                    assert!(packed_roles.insert(net_id, role).is_none());
                    if net_id == observer.net_id {
                        reader.read_u8().unwrap(); // owner-only role spawn flags
                        assert_eq!(
                            role,
                            role::NONE,
                            "roster precedes real spectator initialization"
                        );
                    }
                    if is_fpc(role) {
                        if sl_game::roles::uses_unit_names(role) {
                            reader.read_u8().unwrap();
                        }
                        let position = RelativePosition::read(&mut reader).unwrap();
                        if net_id == first || net_id == second {
                            assert_ne!(position.waypoint, 0, "valid initial camera anchor");
                        }
                        reader.read_u16().unwrap();
                    }
                }
                assert_eq!(reader.remaining(), 0);
                assert_eq!(packed_roles.get(&first), Some(&role::CLASS_D));
                assert_eq!(packed_roles.get(&second), Some(&role::SCIENTIST));
            } else if id == message_id(ROLE_SYNC_INFO) {
                let net_id = reader.read_u32().unwrap();
                let role = reader.read_i8().unwrap();
                if net_id == observer.net_id && role == role::SPECTATOR {
                    self_spectator_count += 1;
                    assert_eq!(
                        pack_count, 1,
                        "late local Spectator must come after known target roles"
                    );
                    assert_eq!(packed_roles.get(&first), Some(&role::CLASS_D));
                    assert_eq!(packed_roles.get(&second), Some(&role::SCIENTIST));
                    reader.read_u8().unwrap(); // owner flags
                    assert_eq!(reader.read_u8().unwrap(), 0); // no death screen on late join
                    assert_eq!(reader.remaining(), 0);
                }
            } else if id == message_id(SPECTATABLE_VISIBILITY_MESSAGE) {
                dummy_hidden |= sl_game::fpc::read_player_id(&mut reader).unwrap()
                    == dummy.player_id
                    && reader.read_bool().unwrap();
            }
        }
        assert_eq!((pack_count, self_spectator_count), (1, 1));
        assert_eq!(round_notice_count, 1);
        assert!(dummy_hidden);

        session.on_ready_client(late, &players, &mut world, &mut server, now + 0.02);
        let repeated = packets(&mut server, now + 0.02, late);
        assert!(
            notices.borrow().is_empty(),
            "repeated ready must not notify again"
        );
        assert!(
            repeated.iter().all(|p| {
                let (id, body) = unpack(p).unwrap();
                if id == message_id(ROLE_SYNC_INFO) {
                    NetworkReader::new(body).read_u32().unwrap() != observer.net_id
                } else {
                    id != message_id(ROLE_SYNC_INFO_PACK)
                }
            }),
            "repeated Ready must not reset the local Spectator tracker"
        );

        // Model the stock client's target selections only after the roster/role
        // packet order has completed. A hidden target remains unavailable.
        for (target_conn, id) in [(1, first), (2, second)] {
            assert!(session.on_spectated_net_id(
                late,
                &target_payload(id),
                &players,
                &mut server,
                now + 0.1
            ));
            assert_eq!(
                session.ready_effective_player_view_position(late, &players, &world, &server),
                Some(session.role(target_conn).unwrap().position)
            );
        }
        assert!(session.on_spectated_net_id(
            late,
            &target_payload(dummy.net_id),
            &players,
            &mut server,
            now + 0.2
        ));
        assert_eq!(
            session.ready_effective_player_view_position(late, &players, &world, &server),
            Some(session.role(2).unwrap().position)
        );
        assert!(session.on_spectated_net_id(
            1,
            &target_payload(second),
            &players,
            &mut server,
            now + 0.2
        ));
        assert_eq!(
            session.ready_effective_player_view_position(1, &players, &world, &server),
            Some(session.role(1).unwrap().position)
        );
        session.on_disconnected(late, Some(observer.net_id));
        players.on_disconnected(&mut world, &mut server, late, now + 0.3);
        server.on_disconnected(late);
        ready.retain(|(c, _)| *c != late);
        let _ = packets(&mut server, now + 0.3, late);
    }

    // An operator's ordinary role assignment during the pending stage wins.
    // Later death in this initialized scene uses the ordinary immediate path.
    server.on_connected(late, 6.0);
    let assigned = players
        .on_add_player(&mut world, &mut server, late, 6.0)
        .unwrap()
        .unwrap();
    session.on_player_added(late);
    ready.push((late, format!("local_{late}")));
    session.on_ready_client(late, &players, &mut world, &mut server, 6.0);
    assert_eq!(session.role(late).unwrap().role, role::NONE);
    let _ = packets(&mut server, 6.0, late);
    assert!(notices.borrow().is_empty());
    session.set_role(
        late,
        role::SCIENTIST,
        &players,
        &mut world,
        &mut server,
        6.01,
        &mut rng,
    );
    session.update(&players, &mut world, &mut server, &ready, 6.02);
    assert_eq!(session.role(late).unwrap().role, role::SCIENTIST);
    let role_messages = read_role_syncs_after_flush(&mut server, 6.02, late, assigned.net_id);
    assert_eq!(role_messages, vec![role::SCIENTIST]);

    // The local client already has its established role and scene now, so the
    // ordinary death path does not enter the special first-join lifecycle.
    session.deal_damage(
        late,
        DamageHandler::universal(10_000.0, translation::DECONTAMINATION),
        None,
        &players,
        &mut world,
        &mut server,
        6.1,
    );
    assert_eq!(session.role(late).unwrap().role, role::SPECTATOR);
    let role_messages = read_role_syncs_after_flush(&mut server, 6.1, late, assigned.net_id);
    assert_eq!(role_messages, vec![role::SPECTATOR]);
    assert!(
        session.on_spectated_net_id(late, &target_payload(first), &players, &mut server, 6.11,)
    );
    assert_eq!(
        session.ready_effective_player_view_position(late, &players, &world, &server),
        Some(session.role(1).unwrap().position)
    );
}

fn read_role_syncs_after_flush(
    server: &mut MirrorServer,
    now: f64,
    conn: i32,
    net_id: u32,
) -> Vec<i8> {
    server.flush(now);
    let mut roles = Vec::new();
    while let Some(t) = server.poll_transmit() {
        for p in unbatch(&t.data).unwrap().1 {
            assert!(
                !matches!(mirror_proto::Message::decode(p).unwrap(), Some(mirror_proto::Message::Rpc(call))
                if call.function_hash == mirror_proto::function_hash("System.Void CharacterClassManager::RpcRoundStarted()")),
                "ordinary operator role or death must not repeat round-start notification"
            );
            let (id, body) = unpack(p).unwrap();
            if t.conn == conn && id == message_id(ROLE_SYNC_INFO) {
                let mut reader = NetworkReader::new(body);
                if reader.read_u32().unwrap() == net_id {
                    roles.push(reader.read_i8().unwrap());
                }
            }
        }
    }
    roles
}
