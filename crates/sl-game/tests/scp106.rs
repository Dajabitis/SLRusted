//! SCP-106 against a Class-D: the attack corrodes then captures into the pocket dimension, the
//! stalk submerges and drains vigor, the vigor stat syncs, and the pocket decay kills a captive.
//! Needs the extracted data (skipped otherwise).

use std::path::Path;
use std::sync::Arc;

use mirror_proto::{NetworkReader, NetworkWriter, message_id, unbatch, unpack};
use sl_game::damage::Ragdolls;
use sl_game::fpc::{SyncData, write_player_id};
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_game::roles::role;
use sl_game::scp106::Scp106Params;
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
    params: Scp106Params,
    ready: Vec<(ConnectionId, String)>,
    rng: rand::rngs::ThreadRng,
}

fn fixture() -> Option<Fixture> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let paths = [
        root.join("schema/schema.json"),
        root.join("world/identities.json"),
        root.join("world/mapgen.json"),
        root.join("world/roles.json"),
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
    let Some(params) = Scp106Params::from_roles(&roles) else {
        eprintln!("skipped: roles.json predates the SCP-106 stalk speed");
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
    session.set_scp106(params.clone());
    session.set_ragdolls(Ragdolls::new(&roles, &templates));
    session.set_rooms(sl_game::zones::Rooms::new(&facility));
    for conn in [1, 2] {
        server.on_connected(conn, 0.0);
        players
            .on_add_player(&mut world, &mut server, conn, 0.0)
            .unwrap()
            .unwrap();
        session.on_player_added(conn);
    }
    session.set_nickname(1, "OldMan".into());
    session.set_nickname(2, "Victim".into());
    let ready = vec![
        (1, "ID_Offline_1".to_owned()),
        (2, "ID_Offline_2".to_owned()),
    ];
    session.update(&players, &mut world, &mut server, &ready, 0.0);
    session.set_role(
        1,
        role::SCP_106,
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
}

/// The attack command: target id, claimed target position, owner camera rotation, claimed owner
/// position.
fn attack_payload(target_id: i32, target_z: f32) -> Vec<u8> {
    let mut w = NetworkWriter::new();
    write_player_id(&mut w, target_id);
    RelativePosition {
        waypoint: 32,
        x: 0,
        y: 0,
        z: (target_z * 256.0) as i16,
        out_of_range: false,
    }
    .write(&mut w);
    for c in [0.0f32, 0.0, 0.0, 1.0] {
        w.write_f32(c);
    }
    RelativePosition {
        waypoint: 32,
        x: 0,
        y: 0,
        z: 0,
        out_of_range: false,
    }
    .write(&mut w);
    w.into_bytes()
}

#[test]
fn attack_corrodes_then_captures_into_the_pocket() {
    let Some(mut f) = fixture() else { return };
    place(&mut f.session, 1, 0.0, 0);
    place(&mut f.session, 2, 1.0, 32768);
    f.update(1.0);
    let victim_id = f.players.get(2).unwrap().player_id;
    // The first hit corrodes (40 damage + Corroding).
    f.command(1, f.params.attack, &attack_payload(victim_id, 1.0), 1.1);
    let hp = f.session.health(2).unwrap();
    assert!((hp.health - 60.0).abs() < 1e-3, "40 damage: {}", hp.health);
    assert!(f.session.effect_intensity(2, "Corroding") > 0, "corroding");
    // The attack cooldown RPC reached the owner.
    let rpcs = f.rpcs(1, f.params.attack, 1.1);
    assert!(!rpcs.is_empty());
    let mut r = NetworkReader::new(&rpcs[0]);
    let next_attack = r.read_f64().unwrap();
    assert!((next_attack - 2.35).abs() < 1e-6, "1.25 s cooldown");
    // The second hit (after the cooldown) captures into the pocket dimension.
    f.command(1, f.params.attack, &attack_payload(victim_id, 1.0), 2.4);
    let position = f.session.role(2).unwrap().position;
    // The pocket room is at y -300; the captive is teleported there (+1.5).
    assert!(
        position[1] < -200.0,
        "captured into the pocket: {position:?}"
    );
    assert!(
        f.session.effect_intensity(2, "PocketCorroding") > 0,
        "pocket corroding"
    );
    // The vigor reward synced (+0.3 → byte 77).
    let messages = f.messages(2.4);
    let vigor = messages
        .iter()
        .filter(|(c, m)| *c == 1 && unpack(m).unwrap().0 == message_id(STAT_MESSAGE))
        .map(|(_, m)| unpack(m).unwrap().1.to_vec())
        .find(|m| m[4] == 5 && m[5] == 0)
        .expect("vigor stat");
    assert_eq!(vigor[6], 77, "0.3 * 255 = 76.5 → 77");
}

#[test]
fn pocket_decay_kills_a_captive() {
    let Some(mut f) = fixture() else { return };
    place(&mut f.session, 1, 0.0, 0);
    place(&mut f.session, 2, 1.0, 32768);
    f.update(1.0);
    let victim_id = f.players.get(2).unwrap().player_id;
    f.command(1, f.params.attack, &attack_payload(victim_id, 1.0), 1.1);
    f.command(1, f.params.attack, &attack_payload(victim_id, 1.0), 2.4);
    assert!(f.session.effect_intensity(2, "PocketCorroding") > 0);
    // The pocket decay escalates (1.0, 1.15, ...); the Class-D (100 HP) dies within ~14 ticks.
    let mut now = 2.4;
    for _ in 0..30 {
        now += 1.0;
        f.update(now);
        if f.session.role(2).unwrap().role == role::SPECTATOR {
            break;
        }
    }
    assert_eq!(f.session.role(2).unwrap().role, role::SPECTATOR);
}

#[test]
fn stalk_submerges_and_drains_vigor() {
    let Some(mut f) = fixture() else { return };
    place(&mut f.session, 1, 0.0, 0);
    f.update(1.0);
    // Without vigor the stalk is refused (NotEnoughVigor to the owner).
    f.command(1, f.params.stalk, &[], 1.1);
    let rpcs = f.rpcs(1, f.params.stalk, 1.1);
    assert!(rpcs.iter().any(|p| p == &vec![2]), "NotEnoughVigor");
    // Grant vigor by moving (the movement detector regenerates it). Move 6 m repeatedly.
    let mut now = 1.1;
    for i in 0..40 {
        now += 0.1;
        let z = if i % 2 == 0 { 6.0 } else { 0.0 };
        place(&mut f.session, 1, z, 0);
        f.update(now);
    }
    // Now the stalk starts and submerges.
    f.command(1, f.params.stalk, &[], now + 0.1);
    let rpcs = f.rpcs(1, f.params.stalk, now + 0.1);
    assert!(rpcs.iter().any(|p| p[0] == 0), "StalkActive");
    // After 3.1 s the sinkhole is fully submerged.
    let mut t = now + 0.1;
    for _ in 0..40 {
        t += 0.1;
        f.update(t);
    }
    let rpcs = f.rpcs(1, f.params.sinkhole, t);
    assert!(rpcs.iter().any(|p| p[0] == 1), "submerged");
}

#[test]
fn corroding_ticks_damage_from_the_attacker() {
    let Some(mut f) = fixture() else { return };
    place(&mut f.session, 1, 0.0, 0);
    place(&mut f.session, 2, 1.0, 32768);
    f.update(1.0);
    let victim_id = f.players.get(2).unwrap().player_id;
    f.command(1, f.params.attack, &attack_payload(victim_id, 1.0), 1.1);
    let hp_after_hit = f.session.health(2).unwrap().health;
    // Corroding ticks 2.1 damage per second.
    f.update(2.2);
    let hp_after_tick = f.session.health(2).unwrap().health;
    assert!(
        (hp_after_hit - hp_after_tick - 2.1).abs() < 1e-3,
        "2.1 corroding damage: {hp_after_hit} -> {hp_after_tick}"
    );
}

#[test]
fn atlas_teleports_to_a_room() {
    let Some(mut f) = fixture() else { return };
    place(&mut f.session, 1, 0.0, 0);
    f.update(1.0);
    // Grant vigor by moving.
    let mut now = 1.1;
    for i in 0..40 {
        now += 0.1;
        let z = if i % 2 == 0 { 6.0 } else { 0.0 };
        place(&mut f.session, 1, z, 0);
        f.update(now);
    }
    // The atlas destination: waypoint 32 (the origin room) + 10 m in x.
    let mut payload = NetworkWriter::new();
    RelativePosition {
        waypoint: 32,
        x: 0,
        y: 0,
        z: 0,
        out_of_range: false,
    }
    .write(&mut payload);
    payload.write_i16(500).write_i16(0);
    f.command(1, f.params.atlas, payload.as_bytes(), now + 0.1);
    let rpcs = f.rpcs(1, f.params.atlas, now + 0.1);
    assert!(!rpcs.is_empty(), "the atlas RPC");
    // After 2 s of submerging the atlas emerges (a teleport override goes out).
    let mut t = now + 0.1;
    let mut emerged = false;
    for _ in 0..30 {
        t += 0.1;
        f.update(t);
        let messages = received(&mut f.server, t);
        if messages.iter().any(|(c, m)| {
            *c == 1
                && unpack(m).unwrap().0
                    == message_id(
                        "PlayerRoles.FirstPersonControl.NetworkMessages.FpcPositionOverrideMessage",
                    )
        }) {
            emerged = true;
        }
    }
    assert!(emerged, "the atlas emergence teleported SCP-106");
}

#[test]
fn changing_the_role_resets_scp106() {
    let Some(mut f) = fixture() else { return };
    place(&mut f.session, 1, 0.0, 0);
    f.update(1.0);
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
    // No SCP-106 RPCs after the role change.
    let rpcs = f.rpcs(1, f.params.sinkhole, 3.0);
    assert!(rpcs.is_empty());
}
