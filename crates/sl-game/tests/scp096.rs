//! SCP-096 against a Class-D: looking at the face adds a target, the rage cycle runs
//! (distressed → enraged → calming → docile), the slap kills a target, the charge damages and
//! the state sync reaches both clients. Needs the extracted data (skipped otherwise).

mod fixture_guard;
mod scp_fixtures;
use std::sync::Arc;

use mirror_proto::{NetworkReader, NetworkWriter, message_id, unbatch, unpack};
use sl_game::damage::Ragdolls;
use sl_game::fpc::SyncData;
use sl_game::inventory::{Inventories, ItemData, item};
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_game::roles::role;
use sl_game::scp096::Scp096Params;
use sl_game::session::{Session, SessionConfig};
use sl_game::slforge_sdk::{Error, Game, Scp096AbilityPhase, Scp096RagePhase};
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
    params: Scp096Params,
    ready: Vec<(ConnectionId, String)>,
    rng: rand::rngs::ThreadRng,
}

fn fixture() -> Option<Fixture> {
    let root = scp_fixtures::root();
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
    assert_eq!(
        schema.game_version.as_deref(),
        Some("15.0.0"),
        "regenerate schema for Public Beta"
    );
    let templates = sl_proto::Templates::load(&schema, &paths[1]).unwrap();
    let facility = MapGenerator::new(&MapGenData::load(&paths[2]).unwrap())
        .unwrap()
        .generate(12345);
    let roles: Vec<HumanRoleData> =
        serde_json::from_str(&std::fs::read_to_string(&paths[3]).unwrap()).unwrap();
    let Some(params) = Scp096Params::from_roles(&roles) else {
        fixture_guard::missing(
            "regenerate roles.json with the SCP-096 head point and rage jump speed",
        );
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
    session.set_scp096(params.clone());
    session.set_ragdolls(Ragdolls::new(&roles, &templates));
    for conn in [1, 2] {
        server.on_connected(conn, 0.0);
        players
            .on_add_player(&mut world, &mut server, conn, 0.0)
            .unwrap()
            .unwrap();
        session.on_player_added(conn);
    }
    session.set_nickname(1, "Shy".into());
    session.set_nickname(2, "Viewer".into());
    let ready = vec![
        (1, "ID_Offline_1".to_owned()),
        (2, "ID_Offline_2".to_owned()),
    ];
    session.update(&players, &mut world, &mut server, &ready, 0.0);
    session.set_role(
        1,
        role::SCP_096,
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
    fn sdk_game(&mut self, now: f64) -> Game<'_> {
        Game::new(
            &mut self.session,
            &self.players,
            &mut self.world,
            &mut self.server,
            now,
        )
    }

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
}

#[test]
fn looking_at_the_face_adds_a_target() {
    let Some(mut f) = fixture() else { return };
    // SCP-096 faces +z; the Class-D stands 5 m ahead looking back at it.
    place(&mut f.session, 1, 0.0, 0);
    place(&mut f.session, 2, 5.0, 32768);
    f.update(1.0);
    let messages = received(&mut f.server, 1.0);
    let rpcs: Vec<Vec<u8>> = messages
        .iter()
        .filter(|(c, m)| *c == 2 && unpack(m).unwrap().0 == message_id(SUBROUTINE_MESSAGE))
        .filter_map(|(_, m)| {
            let msg =
                SubroutineMessage::read(&mut NetworkReader::new(unpack(m).unwrap().1)).ok()?;
            (msg.index == f.params.targets).then(|| msg.payload.clone())
        })
        .collect();
    assert!(!rpcs.is_empty(), "the targets rpc reaches the viewer");
    let viewer_id = f.players.get(2).unwrap().player_id;
    let mut r = NetworkReader::new(&rpcs[0]);
    assert_eq!(
        sl_game::fpc::read_player_id(&mut r).unwrap(),
        viewer_id,
        "the viewer is a target"
    );
    // The rage cycle activation went out too.
    assert!(
        messages.iter().any(|(c, m)| {
            *c == 1
                && unpack(m).unwrap().0 == message_id(SUBROUTINE_MESSAGE)
                && SubroutineMessage::read(&mut NetworkReader::new(unpack(m).unwrap().1))
                    .is_ok_and(|msg| msg.index == f.params.rage_cycle)
        }),
        "the rage cycle activation"
    );
}

#[test]
fn a_rage_target_adds_scp1853_danger() {
    let Some(mut f) = fixture() else { return };
    let items = scp_fixtures::root().join("world/items.json");
    if !items.exists() {
        fixture_guard::missing(items.display());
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
    // Just the effect's own baseline: 1 danger at intensity 4.
    assert_eq!(f.session.effect_intensity(2, "Scp1853"), 4);
    assert!(
        !f.session
            .danger_info(2, "Viewer", 4.8)
            .unwrap()
            .contains("RageTargetDanger")
    );
    // The Class-D looks at the SCP-096's face: `RageTargetDanger` adds its two stacks.
    place(&mut f.session, 1, 0.0, 0);
    place(&mut f.session, 2, 5.0, 32768);
    f.update(5.0);
    // The 1853 update runs before the 096 target tracker in the tick, so one more frame.
    f.update(5.1);
    // The baseline plus `RageTargetDanger`'s two stacks and the SCP the Class-D now sees
    // in front (`ScpEncounterDanger`): 4 danger -> intensity 16.
    assert_eq!(
        f.session.effect_intensity(2, "Scp1853"),
        16,
        "1 + 2 + 1 danger -> intensity 16"
    );
    let info = f.session.danger_info(2, "Viewer", 5.2).unwrap();
    assert!(
        info.contains("RageTargetDanger:</color> 2 danger stacks"),
        "{info}"
    );
}

#[test]
fn looking_away_does_not_add_a_target() {
    let Some(mut f) = fixture() else { return };
    place(&mut f.session, 1, 0.0, 0);
    // The Class-D looks away (+z, same direction as SCP-096).
    place(&mut f.session, 2, 5.0, 0);
    f.update(1.0);
    let rpcs = f.rpcs(2, f.params.targets, 1.0);
    // No target list with the viewer in it.
    let viewer_id = f.players.get(2).unwrap().player_id;
    for payload in &rpcs {
        let mut r = NetworkReader::new(payload);
        while r.remaining() > 0 {
            assert_ne!(sl_game::fpc::read_player_id(&mut r).unwrap(), viewer_id);
        }
    }
}

#[test]
fn the_rage_cycle_and_the_slap_kill() {
    let Some(mut f) = fixture() else { return };
    place(&mut f.session, 1, 0.0, 0);
    place(&mut f.session, 2, 5.0, 32768);
    f.update(1.0);
    assert_eq!(
        f.params.jump_speed_rage, 7.7,
        "15.0 Scp096MovementModule._jumpSpeedRage"
    );
    // The owner presses R: the rage cycle starts (distressed).
    f.command(1, f.params.rage_cycle, &[], 1.5);
    let rpcs = f.rpcs(1, f.params.state, 1.5);
    assert!(rpcs.iter().any(|p| p[0] == 1), "distressed");
    // 6.1 s later: enraged. The state rpc may have been sent on an earlier frame, so drain
    // every frame and collect the state bytes.
    let mut now = 1.5;
    let mut saw_enraged = false;
    for _ in 0..70 {
        now += 0.1;
        f.update(now);
        if f.rpcs(1, f.params.state, now).iter().any(|p| p[0] == 2) {
            saw_enraged = true;
        }
    }
    assert!(saw_enraged, "enraged");
    // The Class-D walks up to SCP-096; the slap kills it (60 damage x2 for 100 HP).
    place(&mut f.session, 2, 1.0, 32768);
    f.update(now + 0.1);
    let victim_id = f.players.get(2).unwrap().player_id;
    let mut payload = NetworkWriter::new();
    RelativePosition {
        waypoint: 32,
        x: 0,
        y: 0,
        z: 0,
        out_of_range: false,
    }
    .write(&mut payload);
    for c in [0.0f32, 0.0, 0.0, 1.0] {
        payload.write_f32(c);
    }
    sl_game::fpc::write_player_id(&mut payload, victim_id);
    RelativePosition {
        waypoint: 32,
        x: 0,
        y: 0,
        z: 256,
        out_of_range: false,
    }
    .write(&mut payload);
    f.command(1, f.params.attack, payload.as_bytes(), now + 0.2);
    let hp = f.session.health(2).unwrap();
    assert!(hp.health < 100.0, "the slap landed: {}", hp.health);
    f.update(now + 0.7);
    assert_eq!(f.session.scp096_state(1).unwrap().1, "Attacking");
    f.update(now + 0.81);
    f.command(1, f.params.attack, payload.as_bytes(), now + 0.82);
    let audio = f.rpcs(1, f.params.audio, now + 0.83);
    use sl_game::scp096::hit_result;
    assert_eq!(audio, [vec![hit_result::HUMAN], vec![hit_result::LETHAL]]);
    assert_eq!(f.session.role(2).unwrap().role, role::SPECTATOR);
}

#[test]
fn public_sdk_reads_live_scp096_phases_and_rejects_an_old_life() {
    let mut f = fixture().expect("required PB1 SCP-096 fixtures");
    let [scp_id, human_id] = [1, 2].map(|conn| f.players.get(conn).unwrap().player_id);
    let [scp, human] = {
        let game = f.sdk_game(0.5);
        [scp_id, human_id].map(|id| game.player(id).unwrap())
    };
    let snapshot = |f: &mut Fixture, now| scp.scp096_state(&f.sdk_game(now)).unwrap();
    let fresh = snapshot(&mut f, 0.5);
    assert_eq!(fresh.rage, Scp096RagePhase::Docile);
    assert_eq!(fresh.ability, Scp096AbilityPhase::Idle);
    assert_eq!(
        human.scp096_state(&f.sdk_game(0.5)),
        Err(Error::Unavailable)
    );

    place(&mut f.session, 1, 0.0, 0);
    place(&mut f.session, 2, 5.0, 32768);
    f.update(1.0);
    f.command(1, f.params.rage_cycle, &[], 1.5);
    assert_eq!(snapshot(&mut f, 1.5).rage, Scp096RagePhase::Distressed);

    let mut now = 1.5;
    for _ in 0..70 {
        now += 0.1;
        f.update(now);
    }
    let enraged = snapshot(&mut f, now);
    assert_eq!(enraged.rage, Scp096RagePhase::Enraged);
    assert_eq!(enraged.ability, Scp096AbilityPhase::Idle);
    f.command(1, f.params.charge, &[], now + 0.1);
    let charging = snapshot(&mut f, now + 0.1);
    assert_eq!(charging.rage, Scp096RagePhase::Enraged);
    assert_eq!(charging.ability, Scp096AbilityPhase::Charging);
    // A snapshot is an owned value, not a mutable view or a borrowed handle.
    assert_eq!(fresh.rage, Scp096RagePhase::Docile);

    f.session.set_role(
        1,
        role::CLASS_D,
        &f.players,
        &mut f.world,
        &mut f.server,
        now + 0.2,
        &mut f.rng,
    );
    let game = f.sdk_game(now + 0.2);
    assert_eq!(scp.scp096_state(&game), Err(Error::Stale));
    let current = game.player(scp_id).expect("same player, new life");
    assert_eq!(current.scp096_state(&game), Err(Error::Unavailable));
}

#[test]
fn public_sdk_observes_only_committed_scp096_rage_phase_changes() {
    use sl_game::slforge_sdk::Scp096RagePhase::{Calming, Distressed, Docile, Enraged};
    use sl_game::slforge_sdk::{Plugin, Plugins, Registration, Scp096RagePhaseChanged};
    use std::sync::Mutex;

    struct Recorder(Arc<Mutex<Vec<Scp096RagePhaseChanged>>>);
    impl Plugin for Recorder {
        const ID: &'static str = "fixture.scp096.rage";
        fn register(&self, cx: &mut Registration<'_>) -> sl_game::slforge_sdk::Result {
            let seen = self.0.clone();
            cx.on_scp096_rage_phase_changed(move |game, event| {
                // When feedback is drained promptly, the copied phase matches
                // the live state. One late delivery deliberately follows re-role.
                match event.player().scp096_state(game) {
                    Ok(state) => assert_eq!(state.rage, event.current()),
                    Err(Error::Stale) => {}
                    Err(error) => return Err(error),
                }
                seen.lock().unwrap().push(event);
                Ok(())
            })
        }
    }

    for slow_tick in [false, true] {
        let mut f = fixture().expect("required PB1 SCP-096 fixtures");
        let player_id = f.players.get(1).unwrap().player_id;
        let seen = Arc::new(Mutex::new(Vec::new()));
        let mut plugins = Plugins::default();
        plugins
            .load(&mut f.sdk_game(0.5), Recorder(seen.clone()))
            .unwrap();
        let mut drain = |f: &mut Fixture, now| plugins.drain(&mut f.sdk_game(now)).unwrap();

        // A regular stare only enables input. The first accepted press commits Distressed.
        place(&mut f.session, 1, 0.0, 0);
        place(&mut f.session, 2, 5.0, 32768);
        f.update(1.0);
        assert_eq!(drain(&mut f, 1.0), 0);
        f.command(1, f.params.rage_cycle, &[], 1.5);
        assert!(seen.lock().unwrap().is_empty(), "callbacks are queued");
        assert_eq!(drain(&mut f, 1.5), 1);
        let owner = seen.lock().unwrap()[0].player();
        assert_eq!(owner.id(), player_id);

        // A second press while Distressed is a normal no-op.
        f.command(1, f.params.rage_cycle, &[], 1.6);
        assert_eq!(drain(&mut f, 1.6), 0);

        let expected = if slow_tick {
            // One overdue tick traverses Enraged before committing Calming.
            f.update(40.0);
            assert_eq!(owner.scp096_state(&f.sdk_game(40.0)).unwrap().rage, Calming);
            assert_eq!(seen.lock().unwrap().len(), 1);
            f.session.set_role(
                1,
                role::CLASS_D,
                &f.players,
                &mut f.world,
                &mut f.server,
                40.1,
                &mut f.rng,
            );
            f.session.set_role(
                1,
                role::SCP_096,
                &f.players,
                &mut f.world,
                &mut f.server,
                40.2,
                &mut f.rng,
            );
            // Exactly the previous observation remains; neither role replacement
            // queued a new rage transition.
            assert_eq!(drain(&mut f, 40.2), 1);
            let game = f.sdk_game(40.2);
            assert_eq!(owner.scp096_state(&game), Err(Error::Stale));
            assert_eq!(
                game.player(player_id)
                    .unwrap()
                    .scp096_state(&game)
                    .unwrap()
                    .rage,
                Docile
            );
            vec![(Docile, Distressed), (Distressed, Calming)]
        } else {
            let mut now = 1.6;
            for _ in 0..70 {
                now += 0.1;
                f.update(now);
                drain(&mut f, now);
            }
            // The owner ends the rage. The game sends two timer RPCs but
            // commits only one phase change.
            now += 0.1;
            f.command(1, f.params.rage_cycle, &[], now);
            assert_eq!(drain(&mut f, now), 1);
            for _ in 0..60 {
                now += 0.1;
                f.update(now);
                drain(&mut f, now);
            }
            vec![
                (Docile, Distressed),
                (Distressed, Enraged),
                (Enraged, Calming),
                (Calming, Docile),
            ]
        };

        let changes = seen.lock().unwrap();
        assert_eq!(
            changes
                .iter()
                .map(|evt| (evt.previous(), evt.current()))
                .collect::<Vec<_>>(),
            expected,
        );
        assert!(changes.iter().all(|evt| evt.player() == owner));
    }
}

#[test]
fn the_charge_damages_a_target_in_its_path() {
    let Some(mut f) = fixture() else { return };
    place(&mut f.session, 1, 0.0, 0);
    place(&mut f.session, 2, 5.0, 32768);
    f.update(1.0);
    f.command(1, f.params.rage_cycle, &[], 1.5);
    let mut now = 1.5;
    for _ in 0..70 {
        now += 0.1;
        f.update(now);
    }
    // The Class-D stands right in front; the charge box reaches it.
    place(&mut f.session, 2, 1.0, 32768);
    f.update(now + 0.1);
    f.command(1, f.params.charge, &[], now + 0.2);
    let rpcs = f.rpcs(1, f.params.charge, now + 0.2);
    assert!(!rpcs.is_empty());
    // The charge runs for 1 s; the box damage lands on the next frames.
    for _ in 0..12 {
        now += 0.1;
        f.update(now);
    }
    let hp = f.session.health(2);
    // The target took the charge damage (90) or died.
    assert!(
        hp.is_none() || hp.unwrap().health < 100.0,
        "the charge landed"
    );
}

#[test]
fn cancelled_instant_kill_preserves_scp096_and_does_not_add_a_target() {
    use sl_plugin_api::Cancellable;
    let Some(mut f) = fixture() else { return };
    place(&mut f.session, 1, 0.0, 0);
    place(&mut f.session, 2, 5.0, 0);
    f.update(1.0);
    let hp = f.session.health(1).unwrap().health;
    let expected = [1, 2].map(|conn| {
        (
            f.players.get(conn).unwrap().net_id,
            f.session.plugin_player_incarnation(conn),
        )
    });
    assert!(expected.iter().all(|(_, generation)| *generation != 0));
    let observed = Arc::new(std::sync::Mutex::new(None));
    let seen = observed.clone();
    f.server
        .plugin_events()
        .subscribe::<sl_plugin_api::BeforeDamage>(move |event| {
            *seen.lock().unwrap() = Some((
                event.damage(),
                [
                    (event.victim_net_id(), event.victim_incarnation()),
                    (event.attacker_net_id(), event.attacker_incarnation()),
                ],
            ));
            event.set_damage(1.);
            event.cancel();
        })
        .unwrap();
    assert_eq!(
        f.session.plugin_damage(
            1,
            sl_game::damage::KILL,
            Some(2),
            sl_game::damage::translation::UNKNOWN,
            &f.players,
            &mut f.world,
            &mut f.server,
            1.5
        ),
        Some(false)
    );
    assert_eq!(
        *observed.lock().unwrap(),
        Some((sl_game::damage::KILL, expected))
    );
    assert_eq!(f.session.health(1).unwrap().health, hp);
    f.update(1.6);
    assert!(f.rpcs(1, f.params.targets, 1.6).is_empty());
}

#[test]
fn damaging_scp096_makes_the_attacker_a_target() {
    let Some(mut f) = fixture() else { return };
    place(&mut f.session, 1, 0.0, 0);
    place(&mut f.session, 2, 5.0, 0);
    f.update(1.0);
    // The Class-D shoots SCP-096 (a universal handler with an attacker).
    let attacker = sl_game::damage::Attacker {
        net_id: f.players.get(2).unwrap().net_id,
        player_id: f.players.get(2).unwrap().player_id,
        nickname: "Viewer".into(),
        role: role::CLASS_D,
        unit_name_id: 0,
    };
    let handler = sl_game::damage::DamageHandler {
        attacker: Some(attacker),
        damage: 10.0,
        kind: sl_game::damage::Kind::Universal {
            translation: 3,
            cassie: None,
        },
    };
    f.session.deal_damage(
        1,
        handler,
        Some(2),
        &f.players,
        &mut f.world,
        &mut f.server,
        1.5,
    );
    assert!(f.rpcs(1, f.params.targets, 1.5).is_empty());
    f.update(1.6);
    let rpcs = f.rpcs(1, f.params.targets, 1.6);
    assert_eq!(rpcs.len(), 1);
    let viewer_id = f.players.get(2).unwrap().player_id;
    assert!(
        rpcs.iter().any(|p| {
            let mut r = NetworkReader::new(p);
            (0..).any(|_| {
                r.remaining() > 0 && sl_game::fpc::read_player_id(&mut r).unwrap() == viewer_id
            })
        }),
        "the attacker became a target"
    );
}

#[test]
fn the_rage_ends_and_the_targets_clear() {
    let Some(mut f) = fixture() else { return };
    place(&mut f.session, 1, 0.0, 0);
    place(&mut f.session, 2, 5.0, 32768);
    f.update(1.0);
    f.command(1, f.params.rage_cycle, &[], 1.5);
    // Run through the whole rage: 6.1 distressed + 20 enraged + 5 calming.
    let mut now = 1.5;
    for _ in 0..330 {
        now += 0.1;
        f.update(now);
    }
    let rpcs = f.rpcs(1, f.params.state, now);
    assert!(rpcs.iter().any(|p| p[0] == 0), "back to docile");
    // The target list is empty.
    let rpcs = f.rpcs(1, f.params.targets, now);
    assert!(
        rpcs.iter().all(|p| p.is_empty()),
        "no targets after calming"
    );
}

#[test]
fn changing_the_role_resets_the_rage() {
    let Some(mut f) = fixture() else { return };
    place(&mut f.session, 1, 0.0, 0);
    place(&mut f.session, 2, 5.0, 32768);
    f.update(1.0);
    f.command(1, f.params.rage_cycle, &[], 1.5);
    // Drain the rage-cycle rpcs before the role change.
    let _ = f.rpcs(1, f.params.state, 1.6);
    f.session.set_role(
        1,
        role::CLASS_D,
        &f.players,
        &mut f.world,
        &mut f.server,
        2.0,
        &mut f.rng,
    );
    f.update(3.0);
    assert_eq!(f.session.role(1).unwrap().role, role::CLASS_D);
    // No rage state rpcs after the role change.
    let rpcs = f.rpcs(1, f.params.state, 3.0);
    assert!(rpcs.is_empty());
}

#[test]
fn protected_viewer_cannot_trigger_rage() {
    let Some(mut f) = fixture() else { return };
    place(&mut f.session, 1, 0.0, 0);
    place(&mut f.session, 2, 5.0, 32768);
    assert!(
        f.session
            .enable_effect(2, "SpawnProtected", 5.0, &f.players, &mut f.world)
    );
    f.update(1.0);
    assert!(f.rpcs(1, f.params.targets, 1.0).is_empty());
}

#[test]
fn joining_during_distress_only_sends_state_to_newcomer() {
    use sl_game::scp096::{ability_state, rage_state};
    let Some(mut f) = fixture() else { return };
    place(&mut f.session, 1, 0.0, 0);
    place(&mut f.session, 2, 5.0, 32768);
    f.update(1.0);
    f.command(1, f.params.rage_cycle, &[], 1.5);
    received(&mut f.server, 1.5);
    f.server.on_connected(3, 1.6);
    f.players
        .on_add_player(&mut f.world, &mut f.server, 3, 1.6)
        .unwrap()
        .unwrap();
    f.session.on_player_added(3);
    f.session
        .on_ready_client(3, &f.players, &mut f.world, &mut f.server, 1.6);
    let states: Vec<_> = received(&mut f.server, 1.6)
        .into_iter()
        .filter_map(|(c, m)| {
            let (id, body) = unpack(&m).ok()?;
            if id != message_id(SUBROUTINE_MESSAGE) {
                return None;
            }
            let msg = SubroutineMessage::read(&mut NetworkReader::new(body)).ok()?;
            (msg.role == role::SCP_096 && msg.index == f.params.state).then_some((
                c,
                msg.target,
                msg.payload,
            ))
        })
        .collect();
    assert_eq!(
        states,
        [(
            3,
            f.players.get(1).unwrap().player_id,
            vec![rage_state::DISTRESSED, ability_state::NONE]
        )]
    );
}

#[test]
fn active_ability_does_not_survive_death_reconnect_role_change_or_fast_restart() {
    use sl_game::damage::{DamageHandler, KILL, translation};
    for event in ["death", "reconnect", "role", "restart"] {
        let Some(mut f) = fixture() else {
            return;
        };
        place(&mut f.session, 1, 0.0, 0);
        place(&mut f.session, 2, 5.0, 32768);
        f.update(1.0);
        f.command(1, f.params.rage_cycle, &[], 1.5);
        assert_eq!(f.session.scp096_state(1).unwrap().0, "Distressed");
        let now = 2.0;
        match event {
            "death" => assert!(f.session.kill(
                1,
                &DamageHandler::universal(KILL, translation::UNKNOWN),
                &f.players,
                &mut f.world,
                &mut f.server,
                now
            )),
            "role" => f.session.set_role(
                1,
                role::CLASS_D,
                &f.players,
                &mut f.world,
                &mut f.server,
                now,
                &mut f.rng,
            ),
            "reconnect" => scp_fixtures::reconnect(
                &mut f.session,
                &mut f.players,
                &mut f.world,
                &mut f.server,
                now,
            ),
            _ => {
                let mut next = fixture().unwrap();
                scp_fixtures::restart(&mut f.session, &mut next.session);
                f = next;
            }
        }
        f.session.set_role(
            1,
            role::SCP_096,
            &f.players,
            &mut f.world,
            &mut f.server,
            now + 0.1,
            &mut f.rng,
        );
        received(&mut f.server, now + 0.1);
        f.command(1, f.params.rage_cycle, &[], now + 0.2);
        assert_eq!(
            f.session.scp096_state(1),
            Some(("Docile", "None")),
            "{event}"
        );
        assert!(f.rpcs(1, f.params.state, now + 0.2).is_empty());
    }
}

/// `Scp096ChargeAbility.UpdateServer` runs `Scp096HitHandler.DamageBox` with the prefab's
/// `_detectionOffset` (0, 0, 0.5) and `_detectionExtents` (0.5, 0.9, 1.0) at the hub transform:
/// a victim beside 096 is inside the box's circumscribed sphere (reach ~1.41 m from the box
/// centre) but outside the box itself, and a victim behind it is outside both. The old
/// bounding-sphere test hit both.
#[test]
fn the_charge_box_misses_a_victim_beside_or_behind_scp096() {
    for (x, z, damaged, label) in [
        (1.6f32, 0.5f32, false, "beside, inside the bounding sphere"),
        (0.0, -1.4, false, "behind"),
        (0.0, 1.4, true, "in front at the box face"),
    ] {
        let Some(mut f) = fixture() else { return };
        place(&mut f.session, 1, 0.0, 0);
        place(&mut f.session, 2, 5.0, 32768);
        f.update(1.0);
        f.command(1, f.params.rage_cycle, &[], 1.5);
        let mut now = 1.5;
        for _ in 0..70 {
            now += 0.1;
            f.update(now);
        }
        assert_eq!(
            f.session.scp096_state(1).unwrap().0,
            "Enraged",
            "{label}: setup must reach enraged"
        );
        // An FPC sync only walks the server toward the claimed point, which would cross
        // the box on the way to a side position; override it there instead.
        assert!(
            f.session
                .teleport(2, [x, 0.0, z], &mut f.server, now + 0.05)
        );
        f.update(now + 0.1);
        f.command(1, f.params.charge, &[], now + 0.2);
        let rpcs = f.rpcs(1, f.params.charge, now + 0.2);
        assert!(!rpcs.is_empty(), "{label}: the charge started");
        for _ in 0..12 {
            now += 0.1;
            f.update(now);
        }
        let health = f.session.health(2).map(|h| h.health);
        if damaged {
            assert!(
                health.is_none_or(|h| h < 100.0),
                "{label}: the charge box reached the victim (health {health:?})"
            );
        } else {
            assert_eq!(
                health,
                Some(100.0),
                "{label}: outside the oriented box, no charge damage"
            );
        }
    }
}

/// Pins every extracted SCP-096 parameter against independently documented 15.0
/// prefab values, so a field swap in `from_roles` cannot hide behind tests that
/// only ever refer to params by name.
#[test]
fn extracted_scp096_params_match_the_15_prefab() {
    let Some(f) = fixture() else { return };
    let p = &f.params;
    assert_eq!(
        (
            p.state,
            p.audio,
            p.targets,
            p.attack,
            p.charge,
            p.rage,
            p.prygate,
            p.rage_cycle,
            p.try_not_to_cry
        ),
        (1, 2, 3, 4, 5, 6, 7, 8, 9)
    );
    assert!((p.sphere_radius - 1.2).abs() < 1e-6);
    assert!((p.sphere_offset - 1.0).abs() < 1e-6);
    assert_eq!(p.charge_offset, [0.0, 0.0, 0.5]);
    assert!((p.charge_extents[0] - 0.5).abs() < 1e-6);
    assert!((p.charge_extents[1] - 0.9).abs() < 1e-6);
    assert!((p.charge_extents[2] - 1.0).abs() < 1e-6);
    assert!((p.server_dot_tolerance + 0.2).abs() < 1e-6);
    assert!((p.server_dis_tolerance - 0.1).abs() < 1e-6);
    assert!((p.max_distance - 1.55).abs() < 1e-6);
    assert!((p.min_width - 0.4).abs() < 1e-6);
    assert!((p.side_offset - 0.36).abs() < 1e-6);
    assert!((p.ground_level_max_diff - 0.07).abs() < 1e-6);
    assert!((p.radius - 0.36).abs() < 1e-6);
    assert!((p.height - 1.95).abs() < 1e-6);
    assert!((p.jump_speed_rage - 7.7).abs() < 1e-6);
}

fn zoom_test_096() -> Fixture {
    let mut f = fixture().expect("requires the local 15.0 PB2 schema, identities and roles");
    assert_eq!((f.params.charge, f.params.try_not_to_cry), (5, 9));
    f.session.set_tickrate(20);
    f
}

fn start_zoom_rage(f: &mut Fixture, now: f64) {
    assert!(f.session.scp096_try_enable_input(
        1,
        10.0,
        &f.players,
        &mut f.world,
        &mut f.server,
        now,
    ));
    f.command(1, f.params.rage_cycle, &[], now);
    assert_eq!(f.session.scp096_state(1), Some(("Distressed", "None")));
}

/// PB2 NewInput binds Zoom to Mouse1. Charge and TryNotToCry share Zoom;
/// the rage cycle is a separate Reload input. Test the actual charge command and
/// its cooldown wire payload at a faster owner cadence than FPC publication.
#[test]
fn zoom_charge_uses_owner_frame_rage_and_rejects_early_presses() {
    let mut f = zoom_test_096();
    let mut now = 0.5;
    f.update(now);
    f.command(1, f.params.charge, &[], now);
    assert_eq!(f.session.scp096_state(1), Some(("Docile", "None")));
    assert!(f.rpcs(1, f.params.charge, now).is_empty());

    start_zoom_rage(&mut f, now);
    let frame = 1.0 / 120.0;
    for _ in 0..720 {
        now += frame;
        f.update(now);
    }
    assert_eq!(f.session.scp096_state(1), Some(("Distressed", "None")));
    f.command(1, f.params.charge, &[], now);
    assert!(f.rpcs(1, f.params.charge, now).is_empty());
    for _ in 0..15 {
        now += frame;
        f.update(now);
    }
    assert_eq!(
        f.session.scp096_state(1),
        Some(("Enraged", "None")),
        "the stock 6.1 s wind-up must not depend on position publication",
    );

    let start = now;
    f.command(1, f.params.charge, &[], start);
    assert_eq!(f.session.scp096_state(1), Some(("Enraged", "Charging")));
    let active = f.rpcs(1, f.params.charge, start);
    assert_eq!(active.len(), 1);
    let mut reader = NetworkReader::new(&active[0]);
    assert_eq!(reader.read_f64().unwrap(), 0.0);
    assert_eq!(reader.read_f64().unwrap(), 0.0);
    assert_eq!(reader.read_f64().unwrap(), start + 1.0);
    assert_eq!(reader.read_f64().unwrap(), start);
    assert_eq!(reader.remaining(), 0);

    f.command(1, f.params.charge, &[], start + frame);
    assert!(f.rpcs(1, f.params.charge, start + frame).is_empty());
    while now < start + 1.0 {
        now += frame;
        f.update(now);
    }
    assert_eq!(f.session.scp096_state(1), Some(("Enraged", "None")));
    let cooled = f.rpcs(1, f.params.charge, now);
    assert_eq!(cooled.len(), 1);
    let mut reader = NetworkReader::new(&cooled[0]);
    let ready_at = reader.read_f64().unwrap();
    let ended = reader.read_f64().unwrap();
    assert_eq!(ready_at, ended + 5.0);
    f.command(1, f.params.charge, &[], ready_at - 0.01);
    assert!(f.rpcs(1, f.params.charge, ready_at - 0.01).is_empty());
    f.command(1, f.params.charge, &[], ready_at);
    assert_eq!(f.session.scp096_state(1), Some(("Enraged", "Charging")));
    assert_eq!(f.rpcs(1, f.params.charge, ready_at).len(), 1);
}

#[test]
fn zoom_charge_hits_a_contact_between_fpc_publications_once() {
    let mut f = zoom_test_096();
    let mut now = 0.5;
    place(&mut f.session, 1, 0.0, 0);
    place(&mut f.session, 2, 5.0, 0);
    f.update(now);
    start_zoom_rage(&mut f, now);
    let frame = 1.0 / 120.0;
    let position_id = message_id(sl_game::fpc::FPC_POSITION);
    // Wait for Enraged and a confirmed FPC send, even on the pre-fix server.
    // The following owner frame has no position publication by design.
    loop {
        now += frame;
        f.update(now);
        let sent_position = received(&mut f.server, now)
            .iter()
            .any(|(_, msg)| unpack(msg).unwrap().0 == position_id);
        if sent_position && f.session.scp096_state(1) == Some(("Enraged", "None")) {
            break;
        }
        assert!(now < 45.0, "SCP-096 must eventually enrage");
    }
    let before = f.session.health(2).unwrap().health;
    f.command(1, f.params.charge, &[], now);
    assert_eq!(f.session.scp096_state(1), Some(("Enraged", "Charging")));

    place(&mut f.session, 2, 1.0, 0);
    now += frame;
    f.update(now);
    assert!(
        received(&mut f.server, now)
            .iter()
            .all(|(_, msg)| unpack(msg).unwrap().0 != position_id),
        "the only contact frame must precede the next publication",
    );
    let after_first = f.session.health(2).unwrap().health;
    assert_eq!(after_first, before - 35.0, "non-target charge damage");
    now += frame;
    f.update(now);
    assert_eq!(
        f.session.health(2).unwrap().health,
        after_first,
        "no repeat hit"
    );
    place(&mut f.session, 2, 5.0, 0);
    for _ in 0..10 {
        now += frame;
        f.update(now);
    }
    assert_eq!(f.session.health(2).unwrap().health, after_first);
}

#[test]
fn docile_zoom_checks_the_wall_and_cancels_without_charging() {
    use sl_physics::{Layers, PhysicsWorld, Shape, math::Affine};

    let mut f = zoom_test_096();
    let layers = Layers {
        names: vec!["Default".into(), "Player".into()],
        collision_matrix: vec![3, 3],
    };
    let floor = Affine([
        [12.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, -0.5],
        [0.0, 0.0, 12.0, 0.0],
    ]);
    let wall = Affine([
        [12.0, 0.0, 0.0, 0.0],
        [0.0, 5.0, 0.0, 2.5],
        [0.0, 0.0, 1.0, 1.0],
    ]);
    f.session.set_physics(
        PhysicsWorld::new(
            layers,
            vec![],
            vec![
                (Shape::Box, floor, 0, false, 0, 0),
                (Shape::Box, wall, 0, false, 0, 0),
            ],
        ),
        &f.world,
    );
    assert!(f.session.teleport(1, [0.0, 1.1, 0.0], &mut f.server, 0.5));
    assert!(f.session.teleport(2, [0.0, 1.1, -3.0], &mut f.server, 0.5));
    for i in 1..=90 {
        f.update(0.5 + f64::from(i) / 120.0);
    }
    let now = 1.25;
    let state = f.session.fpc_state(1).unwrap();
    assert!(state.grounded, "096 has settled on the level fixture floor");
    let payload = |rotation: [f32; 4]| {
        let mut writer = NetworkWriter::new();
        state.position.write(&mut writer);
        for coord in rotation {
            writer.write_f32(coord);
        }
        writer.into_bytes()
    };
    // That same key also issues the no-argument Charge request. It cannot
    // enter Charging while docile, even when the wall pose is valid.
    f.command(1, f.params.charge, &[], now);
    f.command(
        1,
        f.params.try_not_to_cry,
        &payload([0.0, 1.0, 0.0, 0.0]),
        now,
    );
    assert_eq!(f.session.scp096_state(1), Some(("Docile", "None")));
    f.command(
        1,
        f.params.try_not_to_cry,
        &payload([0.0, 0.0, 0.0, 1.0]),
        now,
    );
    assert_eq!(
        f.session.scp096_state(1),
        Some(("Docile", "TryingNotToCry"))
    );
    assert!(f.rpcs(1, f.params.charge, now).is_empty());

    f.command(1, f.params.try_not_to_cry, &[], now + 0.1);
    assert_eq!(f.session.scp096_state(1), Some(("Docile", "None")));
}
