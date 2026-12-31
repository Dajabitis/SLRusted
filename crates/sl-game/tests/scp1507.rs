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
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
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

fn fixture_root() -> PathBuf {
    std::env::var_os("SLRUSTED_TEST_DATA").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"),
        PathBuf::from,
    )
}

fn fixture() -> Option<Fixture> {
    fixture_with_players(2)
}

fn fixture_with_players(count: ConnectionId) -> Option<Fixture> {
    let root = fixture_root();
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
    for conn in 1..=count {
        server.on_connected(conn, 0.0);
        players
            .on_add_player(&mut world, &mut server, conn, 0.0)
            .unwrap()
            .unwrap();
        session.on_player_added(conn);
    }
    session.set_nickname(1, "Flamingo".into());
    session.set_nickname(2, "Victim".into());
    let ready: Vec<_> = (1..=count)
        .map(|conn| (conn, format!("ID_Offline_{conn}")))
        .collect();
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
            role: self.session.role(owner).unwrap().role,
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

/// One continuous owner/observer trace at the ordinary client attack cadence.
/// The test checks *actual in-memory Session emissions*; its animation/audio
/// projection is the exact stock 15.0 ScpAttackAbilityBase/Scp1507Model event
/// contract, not execution of the Unity renderer.
#[test]
#[ignore = "requires exact privately admitted PB2 roles/schema/world fixture"]
fn pb2_flamingo_peck_continuous_owner_observer_trace() {
    let data = fixture_root();
    let roles = std::fs::read(data.join("world/roles.json")).expect("exact PB2 roles fixture");
    assert_eq!(
        format!("{:x}", Sha256::digest(&roles)),
        "ff51fea79307a98fa52b14cda5fa0e47644fac060d48e77304cde0f3db1754d4"
    );
    let mut f = fixture_with_players(4).expect("strict PB2 fixture, 4 in-memory players");
    assert_eq!((f.params.attack, f.params.peck_audio), (4, 5));
    assert_eq!(
        (f.params.peck_damage, f.params.alpha_peck_damage),
        (20.0, 25.0)
    );
    assert!((f.params.detection_radius - 0.7).abs() < 1e-6);
    assert!((f.params.detection_offset - 0.5).abs() < 1e-6);
    f.spawn_roles(0.5);
    trace_role(&mut f, 3, role::CLASS_D, 0.6);
    trace_role(&mut f, 4, role::SPECTATOR, 0.6);
    f.session.set_nickname(4, "Independent observer".into());
    f.tick(1.6);

    const HUMAN: ConnectionId = 2;
    const OTHER: ConnectionId = 3;
    const OWNER: ConnectionId = 1;
    const OBSERVER: ConnectionId = 4;
    const FAR: [f32; 3] = [3.0, 0.0, 3.0];
    const FRONT: [f32; 3] = [0.0, 0.0, 0.6];
    let mut failures = Vec::new();
    let mut cases = 0;

    // Stock key-down: owner starts .6s client cooldown, sends trigger, then
    // normal AttackDelay=0 execution on next Update. Remote receives empty
    // trigger then exactly one final result. Benign varying one-way delay
    // preserves .6s local clicks and tests tolerant server timing without
    // sending malformed or artificially rapid input.
    let cases_spec = [
        (
            "empty swing",
            2.0,
            0.033,
            None,
            FAR,
            FAR,
            0,
            Some(false),
            0.0,
            0.0,
        ),
        (
            "human hit",
            2.6,
            0.017,
            None,
            FRONT,
            FAR,
            2,
            None,
            20.0,
            0.0,
        ),
        // Friendly flock member in front of an enemy: same-team selection
        // must not steal the single-target attack.
        (
            "flock member before enemy",
            3.2,
            0.058,
            Some(role::FLAMINGO),
            [0.0, 0.0, 0.8],
            [0.0, 0.0, 0.2],
            2,
            None,
            20.0,
            0.0,
        ),
        (
            "enemy SCP",
            3.8,
            0.025,
            Some(role::SCP_173),
            FAR,
            FRONT,
            2,
            None,
            0.0,
            40.0,
        ),
        // Both normal humans within sphere: camera-aligned farther target
        // must win over the nearer off-axis target (stock GetPrimaryTarget).
        (
            "camera alignment beats distance",
            4.4,
            0.067,
            Some(role::CLASS_D),
            [0.5, 0.0, 0.25],
            [0.0, 0.0, 0.85],
            2,
            None,
            0.0,
            20.0,
        ),
        (
            "ordinary rejected damage",
            5.0,
            0.033,
            None,
            FRONT,
            FAR,
            8,
            None,
            0.0,
            0.0,
        ),
    ];
    for (
        name,
        local,
        lag,
        other_role,
        human_pos,
        other_pos,
        result,
        audio,
        human_damage,
        other_damage,
    ) in cases_spec
    {
        f.tick(local);
        if let Some(role) = other_role {
            trace_role(&mut f, OTHER, role, local);
        }
        if name == "ordinary rejected damage" {
            // Deliberately invulnerable synthetic target in this in-memory
            // test: stock PlayerStats.DealDamage returns false normally.
            f.session.set_admin_flag(
                HUMAN,
                sl_game::session::admin::admin_flag::GOD_MODE,
                true,
                &f.players,
                &mut f.server,
                local,
            );
        }
        trace_place(&mut f, OWNER, [0.0, 0.0, 0.0], local);
        trace_place(&mut f, HUMAN, human_pos, local);
        trace_place(&mut f, OTHER, other_pos, local);
        received(&mut f.server, local); // discard setup/role-state updates, not attack effects
        let before_h = trace_vitality(&f, HUMAN);
        let before_o = trace_vitality(&f, OTHER);
        let before_owner = trace_vitality(&f, OWNER);
        let rpcs = trace_click(&mut f, OWNER, &[HUMAN, OTHER], local, lag);
        let after_h = trace_vitality(&f, HUMAN);
        let after_o = trace_vitality(&f, OTHER);
        let after_owner = trace_vitality(&f, OWNER);
        let expected = trace_expected(f.params.attack, f.params.peck_audio, result, audio);
        eprintln!(
            "PECK {name:>30} local={local:.3} trigger_arrival={:.3} result_arrival={:.3} human {:.1}->{:.1}, other {:.1}->{:.1}, owner {:?}, observer {:?}",
            local + lag,
            local + lag + 1.0 / 120.0,
            before_h,
            after_h,
            before_o,
            after_o,
            rpcs[0],
            rpcs[1]
        );
        for (recipient, actual) in [OWNER, OBSERVER].into_iter().zip(rpcs) {
            if actual != expected {
                failures.push(format!(
                    "{name} conn={recipient} RPC expected {expected:?}, found {actual:?}"
                ));
            }
            // Exact client OnAttacked model: one byte result invokes exactly
            // one Attack animator trigger. Empty trigger has no Attack anim.
            let animations = actual
                .iter()
                .filter(|(index, payload)| *index == f.params.attack && payload.len() == 1)
                .count();
            if animations != 1 {
                failures.push(format!(
                    "{name} conn={recipient} projected attack animations={animations}, expected one"
                ));
            }
        }
        for (label, before, after, damage) in [
            ("human", before_h, after_h, human_damage),
            ("other", before_o, after_o, other_damage),
            ("owner", before_owner, after_owner, 0.0),
        ] {
            if (before - after - damage).abs() > 0.05 {
                failures.push(format!(
                    "{name} {label} vitality {before}->{after}, expected damage {damage}"
                ));
            }
        }
        if name == "ordinary rejected damage" {
            f.session.set_admin_flag(
                HUMAN,
                sl_game::session::admin::admin_flag::GOD_MODE,
                false,
                &f.players,
                &mut f.server,
                local + lag + 0.02,
            );
        }
        cases += 1;
    }

    // Near-death ordinary hit. Stock KilledPlayer=6 includes AttackedPlayer;
    // result drives kill sound (where authored) and one attack animator event.
    let local = 5.6;
    f.tick(local);
    trace_role(&mut f, HUMAN, role::CLASS_D, local);
    trace_place(&mut f, OWNER, [0.0; 3], local);
    trace_place(&mut f, HUMAN, FRONT, local);
    trace_place(&mut f, OTHER, FAR, local);
    assert!(
        f.session
            .set_health(HUMAN, 10.0, &f.players, &mut f.server, local)
    );
    received(&mut f.server, local);
    let actual = trace_click(&mut f, OWNER, &[HUMAN, OTHER], local, 0.025);
    let expected = trace_expected(f.params.attack, f.params.peck_audio, 6, None);
    eprintln!(
        "PECK kill local={local:.3}, owner={:?}, observer={:?}, victim_alive={}",
        actual[0],
        actual[1],
        f.session.role(HUMAN).unwrap().is_alive()
    );
    if f.session.role(HUMAN).unwrap().is_alive() {
        failures.push("near-death victim survived".into());
    }
    for (conn, events) in [OWNER, OBSERVER].into_iter().zip(actual) {
        if events != expected {
            failures.push(format!(
                "kill conn={conn} expected={expected:?}, actual={events:?}"
            ));
        }
    }
    cases += 1;

    // Fresh Alpha role: same authored sync indexes/camera events, 25 damage.
    let local = 6.2;
    f.tick(local);
    trace_role(&mut f, OWNER, role::ALPHA_FLAMINGO, local);
    trace_role(&mut f, HUMAN, role::CLASS_D, local);
    trace_place(&mut f, OWNER, [0.0; 3], local);
    trace_place(&mut f, HUMAN, FRONT, local);
    trace_place(&mut f, OTHER, FAR, local);
    received(&mut f.server, local);
    let before = trace_vitality(&f, HUMAN);
    let actual = trace_click(&mut f, OWNER, &[HUMAN, OTHER], local, 0.033);
    let after = trace_vitality(&f, HUMAN);
    let expected = trace_expected(f.params.attack, f.params.peck_audio, 2, None);
    eprintln!(
        "PECK alpha local={local:.3}, human vitality {before}->{after}, owner={:?}, observer={:?}",
        actual[0], actual[1]
    );
    if (before - after - 25.0).abs() > 0.05 {
        failures.push(format!("alpha damage {before}->{after}, expected 25"));
    }
    for (conn, events) in [OWNER, OBSERVER].into_iter().zip(actual) {
        if events != expected {
            failures.push(format!(
                "alpha conn={conn} expected={expected:?}, actual={events:?}"
            ));
        }
    }
    cases += 1;
    eprintln!(
        "PB2 peck trace {cases} normal clicks, owner/observer actual RPCs, modeled animation/audio; no live renderer/network. Mismatches: {failures:#?}"
    );
    assert!(
        failures.is_empty(),
        "PB2 ordinary peck trace divergences: {}",
        failures.join("; ")
    );
}

fn trace_role(f: &mut Fixture, conn: ConnectionId, kind: i8, now: f64) {
    let mut rng = rand::thread_rng();
    f.session.set_role(
        conn,
        kind,
        &f.players,
        &mut f.world,
        &mut f.server,
        now,
        &mut rng,
    );
}
fn trace_place(f: &mut Fixture, conn: ConnectionId, pos: [f32; 3], now: f64) {
    assert!(f.session.teleport(conn, pos, &mut f.server, now));
    // Normal look movement packet, no position claim; placement above is an
    // explicit local test fixture teleport. Zero yaw / level pitch.
    let data = SyncData {
        movement_state: 0,
        position: None,
        rotation: Some((0, 32768)),
        custom: false,
    };
    let mut w = NetworkWriter::new();
    data.write(&mut w);
    assert!(f.session.on_fpc_from_client(conn, w.as_bytes()));
    assert_eq!(f.session.role(conn).unwrap().position, pos);
}
fn trace_vitality(f: &Fixture, conn: ConnectionId) -> f32 {
    let h = f
        .session
        .health(conn)
        .expect("ordinary living test character");
    h.health + h.hume_shield
}
type PeckRpcs = Vec<(u8, Vec<u8>)>;
fn trace_expected(attack: u8, audio_id: u8, result: u8, audio: Option<bool>) -> PeckRpcs {
    // Stock PB2: trigger RPC, optional miss/door audio callback, ONE final
    // result RPC (older 14.2.8 had a second final; do not copy it).
    let mut out = vec![(attack, vec![])];
    if let Some(door) = audio {
        out.push((audio_id, vec![u8::from(door)]));
    }
    out.push((attack, vec![result]));
    out
}
fn trace_click(
    f: &mut Fixture,
    owner: ConnectionId,
    candidates: &[ConnectionId],
    local: f64,
    lag: f64,
) -> [PeckRpcs; 2] {
    let trigger = local + lag;
    let execute = trigger + 1.0 / 120.0;
    let mut w = NetworkWriter::new();
    RelativePosition::NONE.write(&mut w);
    f.send(owner, f.params.attack, w.into_bytes(), trigger);
    let mut packets = received(&mut f.server, trigger);
    let me = f.session.role(owner).unwrap();
    let mut w = NetworkWriter::new();
    let pos = f.session.waypoints_relative(me.position);
    assert_ne!(pos.waypoint, 0);
    pos.write(&mut w);
    w.write_bytes(&[0, 0, 0, 127]);
    // Exact ordinary client serialization includes nearby enemy FPC roles;
    // use only their actual fixture positions. No synthetic stale/invalid input.
    let range2 = (f.params.detection_offset + f.params.detection_radius).powi(2);
    for &candidate in candidates {
        let Some(other) = f.session.role(candidate) else {
            continue;
        };
        if !sl_game::roles::is_enemy(f.session.team_of(owner), f.session.team_of(candidate))
            || sl_game::geometry::sqr_distance(me.position, other.position) > range2
        {
            continue;
        }
        write_player_id(&mut w, f.players.get(candidate).unwrap().player_id);
        f.session.waypoints_relative(other.position).write(&mut w);
    }
    f.send(owner, f.params.attack, w.into_bytes(), execute);
    packets.extend(received(&mut f.server, execute));
    // MirrorServer queues subroutine RPCs until its normal 60 Hz send tick.
    // The trigger and zero-delay execution are one 120 Hz owner frame apart;
    // flush one actual send interval after execution, not an extra attack RPC.
    let send_interval = 1.0 / f64::from(ServerConfig::default().send_rate);
    packets.extend(received(&mut f.server, execute + send_interval + 0.001));
    let owner_id = f.players.get(owner).unwrap().player_id;
    let owner_role = f.session.role(owner).unwrap().role;
    [owner, 4].map(|conn| {
        packets
            .iter()
            .filter_map(|(recipient, message)| {
                if *recipient != conn || unpack(message).ok()?.0 != message_id(SUBROUTINE_MESSAGE) {
                    return None;
                }
                let msg = SubroutineMessage::read(&mut NetworkReader::new(unpack(message).ok()?.1))
                    .ok()?;
                (msg.target == owner_id
                    && msg.role == owner_role
                    && [f.params.attack, f.params.peck_audio].contains(&msg.index))
                .then_some((msg.index, msg.payload))
            })
            .collect()
    })
}
