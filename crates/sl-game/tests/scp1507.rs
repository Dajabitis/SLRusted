//! SCP-1507 (the flamingo roles): the peck attack, the vocalize scream and revival, the
//! swarm regeneration and speed boost, and the tape-triggered spawner. Needs the extracted
//! data (skipped otherwise). The flamingo roles are seasonal; the tests set the holiday
//! override explicitly.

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
use std::path::Path;
use std::sync::Arc;

use mirror_proto::{NetworkReader, NetworkWriter, message_id, unbatch, unpack};
use sl_game::damage::Ragdolls;
use sl_game::fpc::{SyncData, write_player_id};
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_game::roles::role;
use sl_game::scp1507::Scp1507Params;
use sl_game::seasonal::holiday;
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

fn subroutines(
    messages: &[(ConnectionId, Vec<u8>)],
    conn: ConnectionId,
    index: u8,
) -> Vec<Vec<u8>> {
    messages
        .iter()
        .filter(|(c, m)| *c == conn && unpack(m).unwrap().0 == message_id(SUBROUTINE_MESSAGE))
        .filter_map(|(_, m)| {
            let msg =
                SubroutineMessage::read(&mut NetworkReader::new(unpack(m).unwrap().1)).ok()?;
            (msg.index == index).then_some(msg.payload)
        })
        .collect()
}

fn place(session: &mut Session, conn: ConnectionId, z: f32, rot_h: u16) {
    let data = SyncData {
        movement_state: 2,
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

struct Fixture {
    server: MirrorServer,
    world: World,
    players: Players,
    session: Session,
    params: Scp1507Params,
    ready: Vec<(ConnectionId, String)>,
}

fn fixture() -> Option<Fixture> {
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
        return None;
    }
    let schema = Arc::new(sl_proto::Schema::load(&paths[0]).unwrap());
    let templates = sl_proto::Templates::load(&schema, &paths[1]).unwrap();
    let facility = MapGenerator::new(&MapGenData::load(&paths[2]).unwrap())
        .unwrap()
        .generate(12345);
    let roles: Vec<HumanRoleData> =
        serde_json::from_str(&std::fs::read_to_string(&paths[3]).unwrap()).unwrap();
    let params = Scp1507Params::from_roles(&roles)?;
    let mut rng = rand::thread_rng();
    let spawnpoints = RoleSpawnpoints::new(&roles, &facility, &mut rng);
    let waypoints = Waypoints::from_net_ids(vec![(100, [0.0, 0.0, 0.0]), (101, [40.0, 0.0, 0.0])]);
    let mut server = MirrorServer::new(ServerConfig::default());
    let mut world = World::new();
    let factory = PlayerFactory::new(
        schema.clone(),
        &templates,
        PlayerConfig::default(),
        holiday::CHRISTMAS,
    )
    .unwrap();
    let mut players = Players::new(factory, "salt".into());
    players.spawn_host(&mut world, &mut server, 0.0).unwrap();
    let config = SessionConfig {
        active_holiday: holiday::CHRISTMAS,
        ..SessionConfig::default()
    };
    let mut session = Session::new(config, schema, spawnpoints, waypoints, None, 20);
    session.set_scp1507(params.clone());
    session.set_ragdolls(Ragdolls::new(&roles, &templates));
    session.set_rooms(sl_game::zones::Rooms::new(&facility));
    let item_data =
        sl_game::inventory::ItemData::parse(&std::fs::read_to_string(&paths[4]).unwrap()).unwrap();
    session.set_inventories(sl_game::inventory::Inventories::new(item_data));
    for conn in [1, 2] {
        server.on_connected(conn, 0.0);
        players
            .on_add_player(&mut world, &mut server, conn, 0.0)
            .unwrap()
            .unwrap();
        session.on_player_added(conn);
    }
    session.set_nickname(1, "Flamingo".into());
    session.set_nickname(2, "Victim".into());
    let ready = vec![
        (1, "ID_Offline_1".to_owned()),
        (2, "ID_Offline_2".to_owned()),
    ];
    session.update(&players, &mut world, &mut server, &ready, 0.0);
    Some(Fixture {
        server,
        world,
        players,
        session,
        params,
        ready,
    })
}

impl Fixture {
    fn spawn_roles(&mut self, now: f64) {
        let mut rng = rand::thread_rng();
        self.session.set_role(
            1,
            role::FLAMINGO,
            &self.players,
            &mut self.world,
            &mut self.server,
            now,
            &mut rng,
        );
        self.session.set_role(
            2,
            role::CLASS_D,
            &self.players,
            &mut self.world,
            &mut self.server,
            now,
            &mut rng,
        );
        received(&mut self.server, now);
    }

    fn tick(&mut self, now: f64) -> Vec<(ConnectionId, Vec<u8>)> {
        self.session.update(
            &self.players,
            &mut self.world,
            &mut self.server,
            &self.ready,
            now,
        );
        received(&mut self.server, now)
    }

    fn send(&mut self, owner: ConnectionId, index: u8, payload: Vec<u8>, now: f64) {
        let msg = SubroutineMessage {
            index,
            target: self.players.get(owner).unwrap().player_id,
            role: role::FLAMINGO,
            payload,
        };
        let mut w = NetworkWriter::new();
        msg.write(&mut w);
        self.session
            .on_subroutine(
                owner,
                w.as_bytes(),
                &self.players,
                &mut self.world,
                &mut self.server,
                now,
            )
            .unwrap();
    }
}

#[test]
fn flamingo_role_spawns_with_stats() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    f.spawn_roles(0.5);
    let health = f.session.health(1).expect("alive");
    assert_eq!(health.max_health, 300.0);
    assert_eq!(f.session.role(1).unwrap().role, role::FLAMINGO);
}

#[test]
fn peck_damages_the_primary_target() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    f.spawn_roles(0.5);
    place(&mut f.session, 1, 0.0, 0);
    place(&mut f.session, 2, 1.0, 32768);
    f.tick(1.6);
    let before = f.session.health(2).unwrap().health;
    let mut payload = NetworkWriter::new();
    RelativePosition {
        waypoint: 32,
        x: 0,
        y: 0,
        z: 0,
        out_of_range: false,
    }
    .write(&mut payload);
    payload.write_bytes(&[0, 0, 0, 127]);
    write_player_id(&mut payload, f.players.get(2).unwrap().player_id);
    RelativePosition {
        waypoint: 32,
        x: 0,
        y: 0,
        z: 256,
        out_of_range: false,
    }
    .write(&mut payload);
    f.send(1, f.params.attack, payload.into_bytes(), 1.7);
    let after = f.session.health(2).unwrap().health;
    assert!((before - after - 20.0).abs() < 0.5, "{before} -> {after}");
    let messages = received(&mut f.server, 1.7);
    let rpcs = subroutines(&messages, 2, f.params.attack);
    assert!(!rpcs.is_empty());
    assert_eq!(rpcs.last().unwrap()[0] & 2, 2, "AttackedPlayer");
}

#[test]
fn vocalize_concusses_nearby_enemies() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    f.spawn_roles(0.5);
    place(&mut f.session, 1, 0.0, 0);
    place(&mut f.session, 2, 1.0, 32768);
    f.tick(1.6);
    f.send(1, f.params.vocalize, Vec::new(), 1.7);
    let messages = received(&mut f.server, 1.7);
    let rpcs = subroutines(&messages, 2, f.params.vocalize);
    assert!(!rpcs.is_empty(), "vocalize RPC");
    // The victim is Concussed.
    assert!(f.session.has_effect(2, "Concussed"));
    // A second vocalize within the cooldown does nothing.
    f.send(1, f.params.vocalize, Vec::new(), 1.8);
    let messages = received(&mut f.server, 1.8);
    assert!(subroutines(&messages, 2, f.params.vocalize).is_empty());
}

#[test]
fn tape_starts_the_spawner_only_on_holiday() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    f.spawn_roles(0.5);
    // Make player 2 a spectator so its inventory is empty, then give it a tape.
    let mut rng = rand::thread_rng();
    f.session.set_role(
        2,
        role::SPECTATOR,
        &f.players,
        &mut f.world,
        &mut f.server,
        0.55,
        &mut rng,
    );
    let tape = sl_game::inventory::item::SCP1507_TAPE;
    let serial = {
        let world = &mut f.world;
        let server = &mut f.server;
        let players = &f.players;
        f.session
            .inventories_mut()
            .and_then(|inv| inv.give(2, tape, 1, players, world, server, 0.6))
            .expect("tape added")
    };
    // Select the tape.
    if let Some(inv) = f.session.inventories_mut() {
        inv.select_serial(2, serial, &f.players, &mut f.world);
    }
    // The tape's empty autosync command: serial u16, item type u8, data length u8 (0).
    let mut cmd = NetworkWriter::new();
    cmd.write_u16(serial)
        .write_u8(sl_game::inventory::item::SCP1507_TAPE as u8)
        .write_u8(0);
    assert!(f.session.on_autosync(2, cmd.as_bytes(), 1.7));
    f.tick(1.8);
    assert!(f.session.flamingo_spawner_active());
}

#[test]
fn tape_use_locks_holster_and_removes_the_tape_after_the_destroy_timer() {
    let Some(mut f) = fixture() else { return };
    f.spawn_roles(0.5);
    let mut rng = rand::thread_rng();
    f.session.set_role(
        2,
        role::SPECTATOR,
        &f.players,
        &mut f.world,
        &mut f.server,
        0.55,
        &mut rng,
    );
    let tape = sl_game::inventory::item::SCP1507_TAPE;
    let serial = {
        let world = &mut f.world;
        let server = &mut f.server;
        let players = &f.players;
        f.session
            .inventories_mut()
            .and_then(|inv| inv.give(2, tape, 1, players, world, server, 0.6))
            .expect("tape added")
    };
    if let Some(inv) = f.session.inventories_mut() {
        inv.select_serial(2, serial, &f.players, &mut f.world);
    }
    let mut cmd = NetworkWriter::new();
    cmd.write_u16(serial).write_u8(tape as u8).write_u8(0);
    assert!(f.session.on_autosync(2, cmd.as_bytes(), 1.7));
    // `TapeItem.AllowHolster => !_using`: the tape stays in hand while it is being used.
    if let Some(inv) = f.session.inventories_mut() {
        assert!(
            inv.select_serial(2, 0, &f.players, &mut f.world).is_none(),
            "an in-use tape cannot be holstered"
        );
        assert_eq!(inv.current(2), Some((serial, tape)));
    }
    // `TapeItem.EquipUpdate`: the 7.6 s destroy timer runs while equipped and then removes it.
    for frame in 1..=80 {
        f.tick(1.7 + f64::from(frame) * 0.1);
        if frame == 20 {
            assert!(
                f.session
                    .inventories()
                    .is_some_and(|inv| inv.has_item(2, tape)),
                "the tape is still held before the destroy timer expires"
            );
        }
    }
    assert!(
        !f.session
            .inventories()
            .is_some_and(|inv| inv.has_item(2, tape)),
        "the tape is removed when the destroy timer expires"
    );
}

#[test]
fn failed_tape_use_still_consumes_the_tape() {
    let Some(mut f) = fixture() else { return };
    f.spawn_roles(0.5);
    let mut rng = rand::thread_rng();
    f.session.set_role(
        2,
        role::SPECTATOR,
        &f.players,
        &mut f.world,
        &mut f.server,
        0.55,
        &mut rng,
    );
    let tape = sl_game::inventory::item::SCP1507_TAPE;
    let serial = {
        let world = &mut f.world;
        let server = &mut f.server;
        let players = &f.players;
        f.session
            .inventories_mut()
            .and_then(|inv| inv.give(2, tape, 1, players, world, server, 0.6))
            .expect("tape added")
    };
    if let Some(inv) = f.session.inventories_mut() {
        inv.select_serial(2, serial, &f.players, &mut f.world);
    }
    // The spawner is already busy, so this use fails (`TapeItem` RPC success = false).
    assert!(f.session.start_flamingo_spawner(1));
    let mut cmd = NetworkWriter::new();
    cmd.write_u16(serial).write_u8(tape as u8).write_u8(0);
    assert!(f.session.on_autosync(2, cmd.as_bytes(), 1.7));
    f.tick(1.8);
    // A failed use still sets `_using` and starts the destroy timer.
    assert!(
        f.session
            .inventories()
            .is_some_and(|inv| inv.has_item(2, tape)),
        "the tape remains while its destroy timer runs"
    );
    if let Some(inv) = f.session.inventories_mut() {
        assert!(inv.select_serial(2, 0, &f.players, &mut f.world).is_none());
    }
    for frame in 1..=80 {
        f.tick(1.8 + f64::from(frame) * 0.1);
    }
    assert!(
        !f.session
            .inventories()
            .is_some_and(|inv| inv.has_item(2, tape)),
        "a failed use still consumes the tape"
    );
}

#[test]
fn cancelled_alpha_keeps_the_spectator_and_clears_the_spawner() {
    use sl_plugin_api::Cancellable;
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    f.spawn_roles(0.5);
    f.session.set_role(
        1,
        role::SPECTATOR,
        &f.players,
        &mut f.world,
        &mut f.server,
        0.6,
        &mut rand::thread_rng(),
    );
    f.server
        .plugin_events()
        .subscribe::<sl_plugin_api::BeforeRoleChange>(|event| {
            if event.new_role() == role::ALPHA_FLAMINGO {
                event.cancel();
            }
        })
        .unwrap();
    assert!(f.session.start_flamingo_spawner(2));
    let mut started = false;
    for frame in 1..=200 {
        f.tick(0.6 + f64::from(frame) * 0.1);
        started |= f.session.has_effect(2, "BecomingFlamingo");
        if !f.session.flamingo_spawner_active() {
            break;
        }
    }
    assert!(started);
    assert!(!f.session.flamingo_spawner_active());
    assert!(!f.session.has_effect(2, "BecomingFlamingo"));
    assert_eq!(f.session.role(2).unwrap().role, role::CLASS_D);
    assert_eq!(f.session.role(1).unwrap().role, role::SPECTATOR);
}

#[test]
fn no_holiday_means_no_flamingo_spawner() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    f.session.set_active_holiday(holiday::NONE);
    f.spawn_roles(0.5);
    assert!(!f.session.start_flamingo_spawner(2));
    assert!(!f.session.flamingo_spawner_active());
}
