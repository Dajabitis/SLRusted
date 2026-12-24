//! SCP-173's tantrum: the hazard spawns, stains a Class-D inside it, the stain slows them, and
//! an explosion destroys it. Needs the extracted data (skipped otherwise).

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
use sl_game::fpc::SyncData;
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_game::roles::role;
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
    params: Scp173Params,
    ready: Vec<(ConnectionId, String)>,
    #[allow(dead_code)]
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
    let Some(params) = Scp173Params::from_roles(&roles) else {
        eprintln!("skipped: roles.json predates the subroutine data");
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
    session.set_scp173(params.clone());
    session.set_ragdolls(Ragdolls::new(&roles, &templates));
    if let Some(t) = templates
        .prefabs
        .values()
        .find(|t| t.object == "TantrumObj")
    {
        session.set_tantrum_template(t.clone());
    }
    for conn in [1, 2] {
        server.on_connected(conn, 0.0);
        players
            .on_add_player(&mut world, &mut server, conn, 0.0)
            .unwrap()
            .unwrap();
        session.on_player_added(conn);
    }
    session.set_nickname(1, "Statue".into());
    session.set_nickname(2, "Victim".into());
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
}

#[test]
fn tantrum_spawns_and_stains_a_player_inside() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    // Both stand at the same spot; nobody observes SCP-173 (the Class-D looks away).
    place(&mut f.session, 1, 0.0, 0);
    place(&mut f.session, 2, 0.0, 0);
    f.update(1.0);
    let objects_before = f.world.objects().count();
    f.command(1, f.params.tantrum, &[], 1.5);
    // The tantrum object spawned.
    assert_eq!(f.world.objects().count(), objects_before + 1, "a tantrum");
    // The cooldown rpc went out.
    let rpcs = f.rpcs(1, f.params.tantrum, 1.5);
    assert_eq!(rpcs.len(), 1);
    let mut r = NetworkReader::new(&rpcs[0]);
    let next_use = r.read_f64().unwrap();
    let initial = r.read_f64().unwrap();
    assert!((next_use - initial - 30.0).abs() < 1e-9, "30 s cooldown");
    // The Class-D inside the tantrum gets Stained.
    f.update(2.0);
    assert!(
        f.session.effect_intensity(2, "Stained") > 0,
        "the Class-D is stained"
    );
    // SCP-173 itself is not stained.
    assert_eq!(f.session.effect_intensity(1, "Stained"), 0);
    // A second tantrum is refused by the cooldown.
    f.command(1, f.params.tantrum, &[], 2.5);
    assert!(f.rpcs(1, f.params.tantrum, 2.5).is_empty());
}

#[test]
fn tantrum_refused_while_observed() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    place(&mut f.session, 1, 0.0, 0);
    // The Class-D looks at SCP-173.
    place(&mut f.session, 2, 5.0, 32768);
    f.update(1.0);
    let objects_before = f.world.objects().count();
    f.command(1, f.params.tantrum, &[], 1.5);
    assert_eq!(
        f.world.objects().count(),
        objects_before,
        "no tantrum while observed"
    );
    assert!(f.rpcs(1, f.params.tantrum, 1.5).is_empty());
}

#[test]
fn stained_player_leaving_gets_intensity_two() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    place(&mut f.session, 1, 0.0, 0);
    place(&mut f.session, 2, 0.0, 0);
    f.update(1.0);
    f.command(1, f.params.tantrum, &[], 1.5);
    f.update(2.0);
    assert_eq!(f.session.effect_intensity(2, "Stained"), 1);
    // The Class-D walks out of the 2 m radius.
    place(&mut f.session, 2, 10.0, 0);
    f.update(3.0);
    assert_eq!(
        f.session.effect_intensity(2, "Stained"),
        2,
        "OnExit intensity 2"
    );
}

#[test]
fn an_explosion_destroys_the_tantrum() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    place(&mut f.session, 1, 0.0, 0);
    place(&mut f.session, 2, 0.0, 0);
    f.update(1.0);
    f.command(1, f.params.tantrum, &[], 1.5);
    f.update(2.0);
    let tantrum_id = f.session.tantrum_ids()[0];
    // An explosion at the tantrum's position.
    f.session.test_explode_tantrum([0.0, 0.9, 0.0]);
    f.update(2.5);
    // The tantrum is inactive (destroyed) but the object lingers for 6 s.
    assert!(f.session.tantrum_active(tantrum_id) == Some(false));
    // After 6 s the object is gone.
    f.update(9.0);
    assert!(f.world.get(tantrum_id).is_none());
}
