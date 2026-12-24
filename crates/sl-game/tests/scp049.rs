//! SCP-049 against a Class-D: the cardiac-arrest attack and its ticks, the sense, Doctor's
//! Call, and the full resurrection chain (death → ragdoll → resurrect → SCP-049-2 with its
//! synced max health, shield and role spawn data). Needs the extracted data (skipped otherwise).

mod fixture_guard;

use std::path::Path;
use std::sync::Arc;

use mirror_proto::{
    Message, NetworkReader, NetworkWriter, function_hash, message_id, unbatch, unpack,
};
use sl_game::damage::{HITMARKER, Ragdolls};
use sl_game::fpc::{SyncData, write_player_id};
use sl_game::inventory::{Inventories, ItemData, item};
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_game::roles::{ROLE_SYNC_INFO, role};
use sl_game::round_end::{self, Winner};
use sl_game::scp049::Scp049Params;
use sl_game::session::{Session, SessionConfig};
use sl_game::spawnpoints::{HumanRoleData, RoleSpawnpoints};
use sl_game::stats::STAT_MESSAGE;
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

struct Fixture {
    session: Session,
    players: Players,
    world: World,
    server: MirrorServer,
    params: Scp049Params,
    ready: Vec<(ConnectionId, String)>,
    rng: rand::rngs::ThreadRng,
}

fn fixture() -> Option<Fixture> {
    fixture_impl(false)
}

fn fixture_impl(with_round_summary: bool) -> Option<Fixture> {
    let root = std::env::var_os("SLRUSTED_TEST_DATA").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"),
        std::path::PathBuf::from,
    );
    let paths = [
        root.join("schema/schema.json"),
        root.join("world/identities.json"),
        root.join("world/mapgen.json"),
        root.join("world/roles.json"),
    ];
    if let Some(path) = paths.iter().find(|p| !p.exists()) {
        fixture_guard::missing(path.display());
        return None;
    }
    let schema = Arc::new(sl_proto::Schema::load(&paths[0]).unwrap());
    let templates = sl_proto::Templates::load(&schema, &paths[1]).unwrap();
    let facility = MapGenerator::new(&MapGenData::load(&paths[2]).unwrap())
        .unwrap()
        .generate(12345);
    let roles: Vec<HumanRoleData> =
        serde_json::from_str(&std::fs::read_to_string(&paths[3]).unwrap()).unwrap();
    let Some(params) = Scp049Params::from_roles(&roles) else {
        fixture_guard::missing("roles.json predates the SCP-049 subroutine data");
        return None;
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
    session.set_scp049(params.clone());
    session.set_ragdolls(Ragdolls::new(&roles, &templates));
    if with_round_summary {
        let template = templates
            .scene
            .iter()
            .find(|template| template.behaviour_index(round_end::COMPONENT).is_some())
            .expect("PB1 RoundSummary scene identity")
            .clone();
        let net_id = world.spawn(
            &mut server,
            sl_game::objects::instantiate(&template),
            None,
            0.0,
        );
        session.set_round_summary(net_id, template, 0.0);
    }
    for conn in [1, 2] {
        server.on_connected(conn, 0.0);
        players
            .on_add_player(&mut world, &mut server, conn, 0.0)
            .unwrap()
            .unwrap();
        session.on_player_added(conn);
    }
    session.set_nickname(1, "Doctor".into());
    session.set_nickname(2, "Victim".into());
    let ready = vec![
        (1, "ID_Offline_1".to_owned()),
        (2, "ID_Offline_2".to_owned()),
    ];
    session.update(&players, &mut world, &mut server, &ready, 0.0);
    session.set_role(
        1,
        role::SCP_049,
        &players,
        &mut world,
        &mut server,
        0.5,
        &mut rng,
    );
    session.set_role(
        2,
        role::CLASS_D,
        &players,
        &mut world,
        &mut server,
        0.5,
        &mut rng,
    );
    Some(Fixture {
        session,
        players,
        world,
        server,
        params,
        ready,
        rng,
    })
}

impl Fixture {
    fn command(&mut self, conn: ConnectionId, index: u8, payload: &[u8], now: f64) {
        let msg = SubroutineMessage {
            index,
            target: self.players.get(conn).unwrap().player_id,
            role: self.session.role(conn).unwrap().role,
            payload: payload.to_vec(),
        };
        let mut w = NetworkWriter::new();
        msg.write(&mut w);
        self.session
            .on_subroutine(
                conn,
                w.as_bytes(),
                &self.players,
                &mut self.world,
                &mut self.server,
                now,
            )
            .unwrap();
    }

    fn update(&mut self, now: f64) {
        self.session.update(
            &self.players,
            &mut self.world,
            &mut self.server,
            &self.ready,
            now,
        );
    }

    /// The subroutine RPC payloads of `index` sent to `conn`.
    fn rpcs(&mut self, conn: ConnectionId, index: u8, now: f64) -> Vec<Vec<u8>> {
        received(&mut self.server, now)
            .iter()
            .filter(|(c, m)| *c == conn && unpack(m).unwrap().0 == message_id(SUBROUTINE_MESSAGE))
            .filter_map(|(_, m)| {
                let msg =
                    SubroutineMessage::read(&mut NetworkReader::new(unpack(m).unwrap().1)).ok()?;
                (msg.index == index).then(|| msg.payload.clone())
            })
            .collect()
    }

    fn messages(&mut self, now: f64) -> Vec<(ConnectionId, Vec<u8>)> {
        received(&mut self.server, now)
    }

    /// Kills the Class-D with SCP-173's snap handler (an attacker kill with a ragdoll).
    fn kill_victim(&mut self, now: f64) {
        let attacker = sl_game::damage::Attacker {
            net_id: self.players.get(1).unwrap().net_id,
            player_id: self.players.get(1).unwrap().player_id,
            nickname: "Doctor".into(),
            role: role::SCP_049,
            unit_name_id: 0,
        };
        let kill = sl_game::damage::DamageHandler::scp049(
            attacker,
            sl_game::damage::KILL,
            sl_game::damage::scp049_attack::INSTAKILL,
        );
        assert!(self.session.kill(
            2,
            &kill,
            &self.players,
            &mut self.world,
            &mut self.server,
            now
        ));
    }
}

#[test]
fn attack_applies_cardiac_arrest_and_ticks_to_death() {
    let Some(mut f) = fixture() else { return };
    // Both stand a metre apart, the Class-D facing the doctor.
    place(&mut f.session, 1, 1.0, 0);
    place(&mut f.session, 2, 0.0, 0);
    f.update(1.0);
    let victim_id = f.players.get(2).unwrap().player_id;
    let mut payload = NetworkWriter::new();
    write_player_id(&mut payload, victim_id);
    f.command(1, f.params.attack, payload.as_bytes(), 1.1);
    let messages = f.messages(1.1);
    // The attack RPC goes to everyone; the hitmarker to the doctor only, without audio.
    let attack_rpcs: Vec<_> = messages
        .iter()
        .filter(|(_, m)| unpack(m).unwrap().0 == message_id(SUBROUTINE_MESSAGE))
        .filter_map(|(_, m)| {
            let msg =
                SubroutineMessage::read(&mut NetworkReader::new(unpack(m).unwrap().1)).ok()?;
            (msg.index == f.params.attack).then_some(msg)
        })
        .collect();
    assert_eq!(
        attack_rpcs.len(),
        2,
        "both clients get the attack confirmation"
    );
    let mut r = NetworkReader::new(&attack_rpcs[0].payload);
    let next_use = r.read_f64().unwrap();
    let initial = r.read_f64().unwrap();
    assert!((next_use - initial - 1.5).abs() < 1e-9);
    assert!(!r.read_bool().unwrap(), "not an instakill");
    assert!(!r.read_bool().unwrap(), "not a sense target");
    let hitmarker = messages
        .iter()
        .find(|(c, m)| *c == 1 && unpack(m).unwrap().0 == message_id(HITMARKER))
        .map(|(_, m)| unpack(m).unwrap().1.to_vec())
        .expect("hitmarker");
    assert_eq!(hitmarker, &[100, 0, 1, 0, 0, 0]);
    // The victim's cardiac arrest ticks 8 damage per second; after 13 ticks the Class-D dies.
    let mut now = 1.1;
    for _ in 0..14 {
        now += 1.0;
        f.update(now);
        if f.session.role(2).unwrap().role == role::SPECTATOR {
            break;
        }
    }
    assert_eq!(f.session.role(2).unwrap().role, role::SPECTATOR);
    let hp = f.session.health(2);
    assert!(hp.is_none(), "the dead have no health");
}

#[test]
fn cardiac_arrest_adds_scp1853_danger() {
    let Some(mut f) = fixture() else { return };
    let items = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/world/items.json");
    if !items.exists() {
        eprintln!("skipped: extracted items.json missing");
        return;
    }
    f.session.set_inventories(Inventories::new(
        ItemData::parse(&std::fs::read_to_string(items).unwrap()).unwrap(),
    ));
    // The Class-D drinks SCP-1853 (2.88 s use, 2.35 s activation).
    let serial = {
        let inv = f.session.inventories_mut().unwrap();
        let serial = inv
            .give(
                2,
                item::SCP1853,
                1,
                &f.players,
                &mut f.world,
                &mut f.server,
                0.6,
            )
            .expect("SCP-1853 is given");
        assert!(
            inv.select(2, &serial.to_le_bytes(), &f.players, &mut f.world)
                .is_some()
        );
        serial
    };
    let mut w = NetworkWriter::new();
    w.write_u8(0).write_u16(serial);
    assert!(f.session.on_usable(2, w.as_bytes(), &mut f.server, 0.7));
    f.update(3.6);
    assert_eq!(f.session.effect_intensity(2, "Scp1853"), 4);
    assert!(
        !f.session
            .danger_info(2, "Victim", 3.7)
            .unwrap()
            .contains("CardiacArrestDanger")
    );
    // SCP-049's attack applies `CardiacArrest`, which `CardiacArrestDanger` follows.
    place(&mut f.session, 1, 1.0, 0);
    place(&mut f.session, 2, 0.0, 0);
    f.update(3.8);
    let victim_id = f.players.get(2).unwrap().player_id;
    let mut payload = NetworkWriter::new();
    write_player_id(&mut payload, victim_id);
    f.command(1, f.params.attack, payload.as_bytes(), 3.9);
    f.update(4.0);
    let info = f.session.danger_info(2, "Victim", 4.1).unwrap();
    assert!(
        info.contains("CardiacArrestDanger:</color> 2 danger stacks"),
        "{info}"
    );
    assert!(
        f.session.effect_intensity(2, "Scp1853") >= 12,
        "the two cardiac stacks raise the intensity"
    );
}

#[test]
fn sense_marks_the_target_and_speeds_the_doctor_up() {
    let Some(mut f) = fixture() else { return };
    place(&mut f.session, 1, 0.0, 0);
    place(&mut f.session, 2, 5.0, 32768);
    f.update(1.0);
    let victim_id = f.players.get(2).unwrap().player_id;
    let mut payload = NetworkWriter::new();
    write_player_id(&mut payload, victim_id);
    f.command(1, f.params.sense, payload.as_bytes(), 1.1);
    let rpcs = f.rpcs(1, f.params.sense, 1.1);
    assert_eq!(rpcs.len(), 1);
    let mut r = NetworkReader::new(&rpcs[0]);
    assert_eq!(
        sl_game::fpc::read_player_id(&mut r).unwrap(),
        victim_id,
        "the sense target"
    );
    let cooldown_next = r.read_f64().unwrap();
    let _cooldown_initial = r.read_f64().unwrap();
    let duration_next = r.read_f64().unwrap();
    let duration_initial = r.read_f64().unwrap();
    assert!((duration_next - duration_initial - 20.0).abs() < 1e-9);
    assert!(cooldown_next <= 1.0, "no cooldown while the sense holds");
    // The sense expires after 20 s and the 25 s cooldown starts.
    f.update(21.2);
    let rpcs = f.rpcs(1, f.params.sense, 21.2);
    assert_eq!(rpcs.len(), 1);
    let mut r = NetworkReader::new(&rpcs[0]);
    assert_eq!(
        sl_game::fpc::read_player_id(&mut r).unwrap(),
        0,
        "target lost"
    );
}

#[test]
fn doctors_call_runs_and_regenerates_a_nearby_zombie() {
    let Some(mut f) = fixture() else { return };
    place(&mut f.session, 1, 0.0, 0);
    place(&mut f.session, 2, 1.0, 0);
    f.update(1.0);
    f.command(1, f.params.call, &[], 1.1);
    let rpcs = f.rpcs(1, f.params.call, 1.1);
    assert_eq!(rpcs.len(), 1);
    let mut r = NetworkReader::new(&rpcs[0]);
    let _cd_next = r.read_f64().unwrap();
    let _cd_initial = r.read_f64().unwrap();
    let dur_next = r.read_f64().unwrap();
    let dur_initial = r.read_f64().unwrap();
    assert!((dur_next - dur_initial - 20.0).abs() < 1e-9);
    // Turn the Class-D into a zombie next to the doctor; its shield starts empty.
    f.session.set_role(
        2,
        role::SCP_049_2,
        &f.players,
        &mut f.world,
        &mut f.server,
        1.2,
        &mut f.rng,
    );
    place(&mut f.session, 2, 1.0, 0);
    f.update(1.3);
    let hs = f.session.health(2).unwrap().hume_shield;
    assert!(hs < 100.0, "the zombie shield regenerates, not starts full");
    // After a second of regeneration near the call it has grown.
    f.update(2.3);
    let hs2 = f.session.health(2).unwrap().hume_shield;
    assert!(hs2 > hs, "Doctor's Call regenerates the zombie's shield");
}

#[test]
fn cancelled_resurrection_keeps_the_corpse_and_spectator() {
    use sl_plugin_api::Cancellable;
    let Some(mut f) = fixture() else { return };
    place(&mut f.session, 1, 1.0, 0);
    place(&mut f.session, 2, 0.0, 0);
    f.update(1.0);
    f.kill_victim(1.5);
    let corpse = f.session.ragdoll_ids()[0];
    let position = f.session.role(2).unwrap().position;
    f.server
        .plugin_events()
        .subscribe::<sl_plugin_api::BeforeRoleChange>(|event| {
            assert_eq!(event.new_role(), role::SCP_049_2);
            event.cancel();
        })
        .unwrap();
    let mut payload = NetworkWriter::new();
    payload.write_u32(corpse).write_u8(0);
    f.command(1, f.params.resurrect, payload.as_bytes(), 2.0);
    f.update(9.5);
    assert_eq!(f.session.role(2).unwrap().role, role::SPECTATOR);
    assert_eq!(f.session.role(2).unwrap().position, position);
    assert!(f.world.get(corpse).is_some());
}

#[test]
fn round_summary_counts_only_committed_scp049_conversions() {
    use sl_plugin_api::Cancellable;

    for veto in [false, true] {
        let mut f = fixture_impl(true).expect("required PB1 SCP-049 and RoundSummary fixtures");
        assert!(f.session.force_start(&mut f.world, 0.5));
        place(&mut f.session, 1, 1.0, 0);
        place(&mut f.session, 2, 0.0, 0);
        f.update(1.0);
        f.kill_victim(1.5);
        let corpse = f.session.ragdoll_ids()[0];
        if veto {
            f.server
                .plugin_events()
                .subscribe::<sl_plugin_api::BeforeRoleChange>(|event| {
                    if event.new_role() == role::SCP_049_2 {
                        event.cancel();
                    }
                })
                .unwrap();
        }
        let mut payload = NetworkWriter::new();
        payload.write_u32(corpse).write_u8(0);
        f.command(1, f.params.resurrect, payload.as_bytes(), 2.0);
        f.update(9.5);
        let expected_role = if veto {
            role::SPECTATOR
        } else {
            role::SCP_049_2
        };
        assert_eq!(f.session.role(2).unwrap().role, expected_role);

        f.update(20.0);
        f.update(21.5);
        let summary = f
            .messages(21.5)
            .into_iter()
            .find_map(|(conn, packet)| {
                if conn == 1
                    && let Ok(Some(Message::Rpc(call))) = Message::decode(&packet)
                    && call.function_hash == function_hash(round_end::SHOW)
                {
                    Some(call.payload)
                } else {
                    None
                }
            })
            .expect("doctor receives the PB1 round summary");
        let mut r = NetworkReader::new(&summary);
        let start = std::array::from_fn::<_, 8, _>(|_| r.read_i32().unwrap());
        let finish = std::array::from_fn::<_, 8, _>(|_| r.read_i32().unwrap());
        assert_eq!(
            start[5],
            i32::from(!veto),
            "one native Revived role assignment at most"
        );
        assert_eq!(finish[4], 1, "the doctor is still alive");
        assert_eq!(finish[5], i32::from(!veto));
        assert_eq!(r.read_u8().unwrap(), Winner::Anomalies as u8);
    }
}

#[test]
fn scp049_completed_event_reports_only_committed_resurrection() {
    use sl_game::slforge_sdk::{Game, Plugin, Plugins, Registration, Result};
    use sl_plugin_api::{Cancellable, Scp049ResurrectionCompleted};
    use std::sync::{Arc, Mutex};

    struct Probe(Arc<Mutex<Vec<Scp049ResurrectionCompleted>>>);
    impl Plugin for Probe {
        const ID: &'static str = "scp049-outcome-probe";

        fn register(&self, cx: &mut Registration<'_>) -> Result {
            let events = self.0.clone();
            cx.on_scp049_resurrection_completed(move |_game, value| {
                events.lock().unwrap().push(value);
                Ok(())
            })
        }
    }

    for veto in [false, true] {
        let mut f = fixture_impl(true).expect("required PB1 SCP-049 fixtures");
        place(&mut f.session, 1, 1.0, 0);
        place(&mut f.session, 2, 0.0, 0);
        f.update(1.0);
        f.kill_victim(1.5);
        let corpse = f.session.ragdoll_ids()[0];
        let dead_life = f.session.plugin_player_incarnation(2);
        let mut plugins = Plugins::default();
        let events = Arc::new(Mutex::new(Vec::new()));
        plugins
            .load(
                &mut Game::new(&mut f.session, &f.players, &mut f.world, &mut f.server, 1.5),
                Probe(events.clone()),
            )
            .unwrap();
        if veto {
            f.server
                .plugin_events()
                .subscribe::<sl_plugin_api::BeforeRoleChange>(|event| {
                    if event.new_role() == role::SCP_049_2 {
                        event.cancel();
                    }
                })
                .unwrap();
        }
        let mut payload = NetworkWriter::new();
        payload.write_u32(corpse).write_u8(0);
        f.command(1, f.params.resurrect, payload.as_bytes(), 2.0);
        assert!(
            !plugins.has_pending(),
            "mere ability invocation is not a completion"
        );
        f.update(9.5);
        assert_eq!(f.world.get(corpse).is_some(), veto);
        assert!(events.lock().unwrap().is_empty(), "callbacks are queued");
        assert_eq!(
            plugins.drain(&mut Game::new(
                &mut f.session,
                &f.players,
                &mut f.world,
                &mut f.server,
                9.5
            )),
            Ok(if veto { 0 } else { 1 })
        );
        let events = events.lock().unwrap();
        assert_eq!(events.len(), usize::from(!veto));
        if let Some(e) = events.first() {
            assert_eq!(e.doctor.net_id, f.players.get(1).unwrap().net_id);
            assert_eq!(e.revived.net_id, f.players.get(2).unwrap().net_id);
            assert_eq!(
                e.revived.incarnation,
                f.session.plugin_player_incarnation(2)
            );
            assert_ne!(e.revived.incarnation, dead_life);
            assert_eq!(f.session.role(2).unwrap().role, role::SCP_049_2);
        }
        drop(events);
        f.command(1, f.params.resurrect, payload.as_bytes(), 10.0);
        f.update(20.0);
        assert!(
            !plugins.has_pending(),
            "no duplicate after stale-corpse retry"
        );
        if !veto {
            for new_role in [role::CLASS_D, role::SCP_049_2] {
                assert!(f.session.plugin_set_role(
                    2,
                    new_role,
                    0,
                    &f.players,
                    &mut f.world,
                    &mut f.server,
                    20.0,
                ));
            }
            assert!(
                !plugins.has_pending(),
                "an administrative assignment is not a revival"
            );
        }
        plugins.shutdown(&mut Game::new(
            &mut f.session,
            &f.players,
            &mut f.world,
            &mut f.server,
            20.0,
        ));
    }
}

#[test]
fn resurrection_revives_the_victim_as_scp0492() {
    let Some(mut f) = fixture() else { return };
    place(&mut f.session, 1, 1.0, 0);
    place(&mut f.session, 2, 0.0, 0);
    f.update(1.0);
    let objects_before = f.world.objects().count();
    f.kill_victim(1.5);
    assert_eq!(f.session.role(2).unwrap().role, role::SPECTATOR);
    assert_eq!(f.world.objects().count(), objects_before + 1, "a ragdoll");
    let ragdoll = f.session.ragdoll_ids()[0];
    // The doctor starts the resurrection on the corpse.
    let mut payload = NetworkWriter::new();
    payload.write_u32(ragdoll).write_u8(0);
    f.command(1, f.params.resurrect, payload.as_bytes(), 2.0);
    let rpcs = f.rpcs(1, f.params.resurrect, 2.0);
    assert_eq!(rpcs.len(), 1);
    let mut r = NetworkReader::new(&rpcs[0]);
    assert_eq!(r.read_u32().unwrap(), ragdoll);
    assert_eq!(r.read_u8().unwrap(), 0, "the ragdoll's component index");
    let completion = r.read_f64().unwrap();
    assert!((completion - 9.0).abs() < 1e-9, "7 s procedure");
    assert_eq!(r.read_u8().unwrap(), 0, "no error");
    // The procedure completes: the victim becomes SCP-049-2 at the doctor's position.
    f.update(9.5);
    assert_eq!(f.session.role(2).unwrap().role, role::SCP_049_2);
    let position = f.session.role(2).unwrap().position;
    let doctor = f.session.role(1).unwrap().position;
    assert!(
        (0..3).all(|i| (position[i] - doctor[i]).abs() < 0.01),
        "revived at the doctor's position"
    );
    assert!(f.world.get(ragdoll).is_none(), "the corpse is destroyed");
    // The zombie's health: 400 (not a sense target), shield 0.
    let h = f.session.health(2).unwrap();
    assert_eq!(h.max_health, 400.0);
    assert_eq!(h.health, 400.0);
    assert_eq!(h.hume_shield, 0.0);
    // The role sync carries the zombie's public spawn data: max health and confirmation box.
    let messages = f.messages(9.5);
    let victim_net = f.players.get(2).unwrap().net_id;
    let sync = messages
        .iter()
        .find(|(c, m)| {
            *c == 1
                && unpack(m).unwrap().0 == message_id(ROLE_SYNC_INFO)
                && unpack(m).unwrap().1[..4] == victim_net.to_le_bytes()
        })
        .map(|(_, m)| unpack(m).unwrap().1.to_vec())
        .expect("RoleSyncInfo to the doctor");
    let mut r = NetworkReader::new(&sync);
    assert_eq!(r.read_u32().unwrap(), victim_net);
    assert_eq!(r.read_i8().unwrap(), role::SCP_049_2);
    assert_eq!(r.read_u16().unwrap(), 400);
    assert!(
        r.read_bool().unwrap(),
        "first revival shows the confirmation box"
    );
    // The stats message carries the same max health. The role change queues the stats for the
    // next update (PlayerStats.ClassChanged), so run one more frame.
    f.update(9.6);
    let messages = f.messages(9.6);
    let stat = messages
        .iter()
        .filter(|(c, m)| *c == 2 && unpack(m).unwrap().0 == message_id(STAT_MESSAGE))
        .map(|(_, m)| unpack(m).unwrap().1.to_vec())
        .rfind(|m| m[4] == 0 && m[5] == 1)
        .expect("health max stat");
    assert_eq!(u16::from_le_bytes([stat[6], stat[7]]), 400);
}

#[test]
#[ignore = "requires extracted PB1 roles, schema, identities and mapgen via SLRUSTED_TEST_DATA"]
fn scp049_revives_actual_flamingo_bodies_as_revived_zombie_flamingo() {
    use sl_game::roles::change_reason;
    use sl_game::scp049::resurrect_error;
    use sl_game::scp1507::Scp1507Params;

    const FLAMINGO_BODY_ASSET: u32 = 3_654_754_970;
    let data = std::env::var_os("SLRUSTED_TEST_DATA").expect("point at the extracted PB1 datapack");
    let roles: Vec<HumanRoleData> = serde_json::from_slice(
        &std::fs::read(std::path::PathBuf::from(data).join("world/roles.json")).unwrap(),
    )
    .unwrap();
    let flamingo_params = Scp1507Params::from_roles(&roles).expect("PB1 flamingo params");
    for (victim_role, expected) in [
        (role::FLAMINGO, Some(role::ZOMBIE_FLAMINGO)),
        (role::ALPHA_FLAMINGO, Some(role::ZOMBIE_FLAMINGO)),
        (role::ZOMBIE_FLAMINGO, Some(role::ZOMBIE_FLAMINGO)),
        (role::NTF_FLAMINGO, Some(role::ZOMBIE_FLAMINGO)),
        (role::CHAOS_FLAMINGO, Some(role::ZOMBIE_FLAMINGO)),
        (role::CLASS_D, Some(role::SCP_049_2)),
        (role::SCP_173, None),
    ] {
        let mut f = fixture().expect("PB1 role and ragdoll fixtures");
        f.session.set_scp1507(flamingo_params.clone());
        f.session.set_role(
            2,
            victim_role,
            &f.players,
            &mut f.world,
            &mut f.server,
            0.6,
            &mut f.rng,
        );
        for conn in [1, 2] {
            f.session
                .set_gravity(conn, [0.0; 3], &f.players, &mut f.server, 0.6);
            let position = if conn == 1 { [0.0, 0.0, 0.5] } else { [0.0; 3] };
            assert!(f.session.teleport(conn, position, &mut f.server, 0.6));
        }
        f.update(1.0);
        // Use the ordinary server death/ragdoll path. Environmental damage also
        // avoids giving the doctor an inapposite attack/mark reward in this scenario.
        assert!(f.session.kill(
            2,
            &sl_game::damage::DamageHandler::universal(
                sl_game::damage::KILL,
                sl_game::damage::translation::FALLDOWN,
            ),
            &f.players,
            &mut f.world,
            &mut f.server,
            1.5,
        ));
        assert_eq!(f.session.role(2).unwrap().role, role::SPECTATOR);
        let ragdolls = f.session.ragdoll_ids();
        assert_eq!(ragdolls.len(), 1);
        let body = ragdolls[0];
        let info = f.session.ragdoll_info(body).unwrap();
        assert_eq!(info.role, victim_role);
        assert_eq!(info.owner_player_id, f.players.get(2).unwrap().player_id);
        assert_eq!(
            f.world.get(body).unwrap().asset_id == FLAMINGO_BODY_ASSET,
            expected == Some(role::ZOMBIE_FLAMINGO)
        );

        let mut cmd = NetworkWriter::new();
        cmd.write_u32(body).write_u8(0);
        f.command(1, f.params.resurrect, cmd.as_bytes(), 2.0);
        let rpcs = f.rpcs(1, f.params.resurrect, 2.0);
        assert_eq!(rpcs.len(), 1);
        let mut response = NetworkReader::new(&rpcs[0]);
        let Some(expected) = expected else {
            assert_eq!(
                response.read_u32().unwrap(),
                0,
                "SCP-173 corpse not selected"
            );
            assert_eq!(response.read_f64().unwrap(), 0.0);
            assert_eq!(response.read_u8().unwrap(), resurrect_error::TARGET_INVALID);
            f.update(9.5);
            assert_eq!(f.session.role(2).unwrap().role, role::SPECTATOR);
            assert!(f.world.get(body).is_some());
            continue;
        };
        assert_eq!(response.read_u32().unwrap(), body);
        assert_eq!(response.read_u8().unwrap(), 0);
        assert_eq!(response.read_f64().unwrap(), 9.0);
        assert_eq!(response.read_u8().unwrap(), resurrect_error::NONE);
        f.update(9.5);
        let revived = f.session.role(2).unwrap();
        assert_eq!(revived.role, expected, "source role {victim_role}");
        assert_eq!(revived.position, f.session.role(1).unwrap().position);
        assert!(f.world.get(body).is_none());
        assert!(!f.session.ragdoll_ids().contains(&body));
        let health = f.session.health(2).unwrap();
        let victim_net = f.players.get(2).unwrap().net_id;
        let messages = f.messages(9.5);
        let packet = messages
            .iter()
            .rfind(|(receiver, m)| {
                let (id, body) = unpack(m).unwrap();
                *receiver == 1
                    && id == message_id(ROLE_SYNC_INFO)
                    && body.starts_with(&victim_net.to_le_bytes())
            })
            .map(|(_, m)| unpack(m).unwrap().1)
            .expect("public role sync to the doctor");
        let mut wire = NetworkReader::new(packet);
        assert_eq!(wire.read_u32().unwrap(), victim_net);
        assert_eq!(wire.read_i8().unwrap(), expected);
        if expected == role::ZOMBIE_FLAMINGO {
            assert_eq!(revived.spawn_reason, change_reason::REVIVED);
            assert_eq!(wire.read_u8().unwrap(), change_reason::REVIVED);
            assert_eq!((health.health, health.max_health), (200.0, 200.0));
            assert_eq!(f.session.role_max_health(2), Some(200.0));
            assert!(
                f.session.ragdoll_info(body).is_none(),
                "vocal revival cannot see consumed body"
            );

            f.session.set_role(
                2,
                role::FLAMINGO,
                &f.players,
                &mut f.world,
                &mut f.server,
                10.0,
                &mut f.rng,
            );
            let next_life = f.session.role(2).unwrap();
            assert_ne!(next_life.spawn_reason, change_reason::REVIVED);
            assert_eq!(f.session.health(2).unwrap().max_health, 300.0);
        } else {
            assert_eq!(wire.read_u16().unwrap(), 400);
            assert!(wire.read_bool().unwrap(), "ordinary zombie confirmation");
            assert_eq!((health.health, health.max_health), (400.0, 400.0));
        }
    }
    println!("PB1_SCP049_FLAMINGO_RESURRECTION_VERIFIED=1");
}

#[test]
fn resurrection_refuses_a_second_use_of_the_same_corpse_and_a_walking_doctor() {
    let Some(mut f) = fixture() else { return };
    place(&mut f.session, 1, 1.0, 0);
    place(&mut f.session, 2, 0.0, 0);
    f.update(1.0);
    f.kill_victim(1.5);
    let ragdoll = f.session.ragdoll_ids()[0];
    let mut payload = NetworkWriter::new();
    payload.write_u32(ragdoll).write_u8(0);
    f.command(1, f.params.resurrect, payload.as_bytes(), 2.0);
    // A second command while in progress is ignored.
    f.command(1, f.params.resurrect, payload.as_bytes(), 2.5);
    // The doctor walks away: the procedure interrupts.
    place(&mut f.session, 1, 10.0, 0);
    f.update(3.0);
    assert_eq!(f.session.role(2).unwrap().role, role::SPECTATOR);
    let rpcs = f.rpcs(1, f.params.resurrect, 3.0);
    assert!(!rpcs.is_empty());
    let mut r = NetworkReader::new(rpcs.last().unwrap());
    assert_eq!(r.read_u32().unwrap(), ragdoll);
    assert_eq!(r.read_f64().unwrap(), 0.0, "cancelled");
}

#[test]
fn sense_target_revives_as_a_600_hp_zombie_and_rewards_the_doctor() {
    let Some(mut f) = fixture() else { return };
    place(&mut f.session, 1, 0.0, 0);
    place(&mut f.session, 2, 5.0, 32768);
    f.update(1.0);
    let victim_id = f.players.get(2).unwrap().player_id;
    let mut sense = NetworkWriter::new();
    write_player_id(&mut sense, victim_id);
    f.command(1, f.params.sense, sense.as_bytes(), 1.1);
    // The marked victim dies to the doctor's attack.
    place(&mut f.session, 2, 1.0, 0);
    f.update(1.3);
    let mut attack = NetworkWriter::new();
    write_player_id(&mut attack, victim_id);
    f.command(1, f.params.attack, attack.as_bytes(), 1.4);
    // Cardiac arrest ticks until death (the sense target dies to the arrest, not the instakill).
    let mut now = 1.4;
    for _ in 0..30 {
        now += 1.0;
        f.update(now);
        if f.session.role(2).unwrap().role == role::SPECTATOR {
            break;
        }
    }
    assert_eq!(f.session.role(2).unwrap().role, role::SPECTATOR);
    // The marked corpse keeps its 18 s window; start the resurrection right away.
    let ragdoll = f.session.ragdoll_ids()[0];
    let mut payload = NetworkWriter::new();
    payload.write_u32(ragdoll).write_u8(0);
    f.command(1, f.params.resurrect, payload.as_bytes(), now + 0.5);
    // Lower the doctor's shield cap by damaging its health (the curve is health-based). The
    // shield regenerates toward the lowered cap during the procedure; the +200 reward at
    // completion must lift it above that cap.
    let drain =
        sl_game::damage::DamageHandler::universal(1500.0, sl_game::damage::translation::UNKNOWN);
    f.session.deal_damage(
        1,
        drain,
        None,
        &f.players,
        &mut f.world,
        &mut f.server,
        now + 1.0,
    );
    // Step to just before completion so the shield has regenerated toward the lowered cap.
    let mut t = now + 1.0;
    while t < now + 7.0 {
        t += 0.5;
        f.update(t);
    }
    let hs_before = f.session.health(1).unwrap().hume_shield;
    let cap_before = 300.0; // ShieldOverHealth(1000/2500) = 300
    assert!(
        hs_before <= cap_before,
        "the shield sits at the lowered cap"
    );
    // Complete the procedure in one frame: the reward lands before any regeneration.
    f.update(now + 8.0);
    assert_eq!(f.session.role(2).unwrap().role, role::SCP_049_2);
    let h = f.session.health(2).unwrap();
    assert_eq!(
        h.max_health, 600.0,
        "a sense target becomes a special zombie"
    );
    let hs_after = f.session.health(1).unwrap().hume_shield;
    // The reward is +200 clamped to the cap; the shield must have gained at least the reward
    // minus whatever the percentage regeneration already restored toward the cap.
    assert!(
        hs_after > hs_before,
        "the doctor gains hume shield for the marked corpse (before={hs_before}, after={hs_after})"
    );
}

#[test]
fn a_second_revival_has_less_health_and_no_confirmation_box() {
    let Some(mut f) = fixture() else { return };
    place(&mut f.session, 1, 1.0, 0);
    place(&mut f.session, 2, 0.0, 0);
    f.update(1.0);
    f.kill_victim(1.5);
    let ragdoll = f.session.ragdoll_ids()[0];
    let mut payload = NetworkWriter::new();
    payload.write_u32(ragdoll).write_u8(0);
    f.command(1, f.params.resurrect, payload.as_bytes(), 2.0);
    f.update(9.5);
    assert_eq!(f.session.health(2).unwrap().max_health, 400.0);
    // The zombie dies again; its corpse is a dead zombie the doctor may revive once more.
    place(&mut f.session, 2, 1.0, 0);
    f.update(10.0);
    f.kill_victim(10.5);
    let ragdoll2 = *f.session.ragdoll_ids().last().unwrap();
    let mut payload = NetworkWriter::new();
    payload.write_u32(ragdoll2).write_u8(0);
    f.command(1, f.params.resurrect, payload.as_bytes(), 11.0);
    f.update(18.5);
    assert_eq!(f.session.role(2).unwrap().role, role::SCP_049_2);
    assert_eq!(f.session.health(2).unwrap().max_health, 360.0, "400 * 0.9");
    // A third revival is refused (MaxResurrections = 2).
    place(&mut f.session, 2, 1.0, 0);
    f.update(19.0);
    f.kill_victim(19.5);
    let ragdoll3 = *f.session.ragdoll_ids().last().unwrap();
    let mut payload = NetworkWriter::new();
    payload.write_u32(ragdoll3).write_u8(0);
    f.command(1, f.params.resurrect, payload.as_bytes(), 20.0);
    let rpcs = f.rpcs(1, f.params.resurrect, 20.0);
    assert!(!rpcs.is_empty());
    let mut r = NetworkReader::new(rpcs.last().unwrap());
    assert_eq!(r.read_u32().unwrap(), 0);
    assert_eq!(r.read_f64().unwrap(), 0.0);
    // `ServerValidateBegin` overwrites the begin error with TargetNull when
    // `ServerValidateAny` fails on the resurrection limit.
    assert_eq!(r.read_u8().unwrap(), 1, "TargetNull");
    f.update(28.0);
    assert_eq!(f.session.role(2).unwrap().role, role::SPECTATOR);
}

/// `ZombieConfirmationBox.ScpReviveBlockMessage`: after a first revival the player
/// blocks further resurrections, so the next revive attempt is refused even though
/// the two-resurrection limit was never spent.
#[test]
fn revive_block_prevents_a_second_revival() {
    let Some(mut f) = fixture() else { return };
    place(&mut f.session, 1, 1.0, 0);
    place(&mut f.session, 2, 0.0, 0);
    f.update(1.0);
    f.kill_victim(1.5);
    let ragdoll = f.session.ragdoll_ids()[0];
    let mut payload = NetworkWriter::new();
    payload.write_u32(ragdoll).write_u8(0);
    f.command(1, f.params.resurrect, payload.as_bytes(), 2.0);
    f.update(9.5);
    assert_eq!(f.session.role(2).unwrap().role, role::SCP_049_2);
    f.session.on_scp_revive_block(2);
    place(&mut f.session, 2, 1.0, 0);
    f.update(10.0);
    f.kill_victim(10.5);
    let ragdoll2 = *f.session.ragdoll_ids().last().unwrap();
    let mut payload = NetworkWriter::new();
    payload.write_u32(ragdoll2).write_u8(0);
    f.command(1, f.params.resurrect, payload.as_bytes(), 11.0);
    f.update(18.5);
    assert_eq!(
        f.session.role(2).unwrap().role,
        role::SPECTATOR,
        "a blocked player is not revived again"
    );
}

#[test]
fn disconnect_drop_publishes_item_once_before_cleanup() {
    let Some(mut f) = fixture() else {
        assert_ne!(
            std::env::var("SLRUSTED_STRICT_FIXTURES").as_deref(),
            Ok("1")
        );
        return;
    };
    place(&mut f.session, 2, 0.0, 0);
    f.update(1.0);
    let items = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/world/items.json");
    f.session.set_inventories(Inventories::new(
        ItemData::parse(&std::fs::read_to_string(items).unwrap()).unwrap(),
    ));
    // Register the medkit pickup template (the fixture does not install any).
    {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let schema = Arc::new(sl_proto::Schema::load(&root.join("schema/schema.json")).unwrap());
        let templates =
            sl_proto::Templates::load(&schema, &root.join("world/identities.json")).unwrap();
        let items_raw: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(root.join("world/items.json")).unwrap())
                .unwrap();
        for entry in items_raw["items"].as_array().unwrap() {
            if entry["item_type"].as_i64() == Some(i64::from(item::MEDKIT)) {
                let asset = entry["pickup"]["asset_id"].as_u64().unwrap() as u32;
                let template = templates.prefabs.get(&asset).unwrap().clone();
                f.session
                    .add_pickup_template(item::MEDKIT, template, Some(0.1));
            }
        }
    }

    let serial = f
        .session
        .plugin_give_item(
            2,
            item::MEDKIT,
            0,
            &f.players,
            &mut f.world,
            &mut f.server,
            1.1,
        )
        .expect("give medkit");
    let drops = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen = drops.clone();
    f.server
        .plugin_events()
        .subscribe::<sl_plugin_api::ItemDropped>(move |e| seen.lock().unwrap().push(e.serial))
        .unwrap();
    assert!(
        f.session
            .on_disconnect_kill(2, &f.players, &mut f.world, &mut f.server, 2.0)
    );
    f.session
        .on_disconnected(2, Some(f.players.get(2).unwrap().net_id));
    f.players
        .on_disconnected(&mut f.world, &mut f.server, 2, 2.0);
    f.update(2.1);
    assert_eq!(
        drops
            .lock()
            .unwrap()
            .iter()
            .filter(|&&id| id == u32::from(serial))
            .count(),
        1
    );
}

/// `disconnect_drop` (default true): an alive player who disconnects dies first
/// (ragdoll included); with the setting off they simply vanish.
#[test]
fn disconnect_kill_drops_the_leaving_player_unless_disabled() {
    let Some(mut f) = fixture() else { return };
    place(&mut f.session, 2, 0.0, 0);
    f.update(1.0);
    assert!(
        f.session
            .on_disconnect_kill(2, &f.players, &mut f.world, &mut f.server, 2.0)
    );
    assert_eq!(f.session.role(2).unwrap().role, role::SPECTATOR);
    assert!(
        !f.session.ragdoll_ids().is_empty(),
        "a ragdoll remains behind"
    );

    let Some(mut f) = fixture() else { return };
    f.session
        .reload_gameplay_config(sl_game::session::SessionConfig {
            disconnect_drop: false,
            ..Default::default()
        });
    place(&mut f.session, 2, 0.0, 0);
    f.update(1.0);
    assert!(
        !f.session
            .on_disconnect_kill(2, &f.players, &mut f.world, &mut f.server, 2.0)
    );
    assert_eq!(f.session.role(2).unwrap().role, role::CLASS_D);

    // vanilla `DealDamage` refuses the handler while SpawnProtected is enabled:
    // a freshly spawned guard disconnecting inside the window does not die.
    let Some(mut f) = fixture() else { return };
    f.session.set_role(
        2,
        role::FACILITY_GUARD,
        &f.players,
        &mut f.world,
        &mut f.server,
        1.0,
        &mut rand::thread_rng(),
    );
    f.update(1.0);
    assert!(
        !f.session
            .on_disconnect_kill(2, &f.players, &mut f.world, &mut f.server, 2.0),
        "spawn-protected players are not killed by the disconnect damage"
    );
    assert_eq!(f.session.role(2).unwrap().role, role::FACILITY_GUARD);
}

#[test]
fn a_disconnected_owner_cannot_be_revived() {
    let Some(mut f) = fixture() else { return };
    place(&mut f.session, 1, 1.0, 0);
    place(&mut f.session, 2, 0.0, 0);
    f.update(1.0);
    f.kill_victim(1.5);
    let ragdoll = f.session.ragdoll_ids()[0];
    let net_id = f.players.get(2).unwrap().net_id;
    f.session.on_disconnected(2, Some(net_id));
    f.players
        .on_disconnected(&mut f.world, &mut f.server, 2, 2.0);
    let mut payload = NetworkWriter::new();
    payload.write_u32(ragdoll).write_u8(0);
    f.command(1, f.params.resurrect, payload.as_bytes(), 2.5);
    let rpcs = f.rpcs(1, f.params.resurrect, 2.5);
    assert!(!rpcs.is_empty());
    let mut r = NetworkReader::new(rpcs.last().unwrap());
    assert_eq!(r.read_u32().unwrap(), 0);
    assert_eq!(r.read_f64().unwrap(), 0.0);
    assert_eq!(r.read_u8().unwrap(), 1, "TargetNull");
}

#[test]
fn changing_the_doctors_role_cancels_the_resurrection() {
    let Some(mut f) = fixture() else { return };
    place(&mut f.session, 1, 1.0, 0);
    place(&mut f.session, 2, 0.0, 0);
    f.update(1.0);
    f.kill_victim(1.5);
    let ragdoll = f.session.ragdoll_ids()[0];
    let mut payload = NetworkWriter::new();
    payload.write_u32(ragdoll).write_u8(0);
    f.command(1, f.params.resurrect, payload.as_bytes(), 2.0);
    f.session.set_role(
        1,
        role::CLASS_D,
        &f.players,
        &mut f.world,
        &mut f.server,
        2.5,
        &mut f.rng,
    );
    f.update(10.0);
    assert_eq!(f.session.role(2).unwrap().role, role::SPECTATOR);
    assert!(f.world.get(ragdoll).is_some(), "the corpse stays");
}
