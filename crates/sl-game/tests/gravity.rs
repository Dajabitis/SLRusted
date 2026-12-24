//! `FpcGravityController.ServerSetGravity`: the stored value and the
//! `SyncedGravityMessages.GravityMessage` every ready client receives. Needs the extracted data
//! (skipped otherwise).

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

use mirror_proto::{NetworkReader, message_id, unbatch, unpack};
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_game::session::{Session, SessionConfig};
use sl_game::spawnpoints::{HumanRoleData, RoleSpawnpoints};
use sl_game::waypoints::Waypoints;
use sl_mapgen::{MapGenData, MapGenerator};
use sl_net::world::World;
use sl_net::{ConnectionId, MirrorServer, ServerConfig};

const GRAVITY_MESSAGE: &str = "PlayerRoles.FirstPersonControl.SyncedGravityMessages+GravityMessage";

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

#[test]
fn setting_gravity_reaches_every_player_and_is_used_by_the_server() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let schema_path = root.join("schema/schema.json");
    let identities = root.join("world/identities.json");
    let mapgen = root.join("world/mapgen.json");
    let roles_path = root.join("world/roles.json");
    for p in [&schema_path, &identities, &mapgen, &roles_path] {
        if !p.exists() {
            strict_fixture_missing!();
            return;
        }
    }
    let schema = Arc::new(sl_proto::Schema::load(&schema_path).unwrap());
    let templates = sl_proto::Templates::load(&schema, &identities).unwrap();
    let facility = MapGenerator::new(&MapGenData::load(&mapgen).unwrap())
        .unwrap()
        .generate(12345);
    let roles: Vec<HumanRoleData> =
        serde_json::from_str(&std::fs::read_to_string(&roles_path).unwrap()).unwrap();
    let mut rng = rand::thread_rng();
    let spawnpoints = RoleSpawnpoints::new(&roles, &facility, &mut rng);
    let waypoints = Waypoints::from_net_ids(vec![(100, [0.0, 0.0, 0.0])]);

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
    for conn in [1, 2] {
        server.on_connected(conn, 0.0);
        players
            .on_add_player(&mut world, &mut server, conn, 0.0)
            .unwrap()
            .unwrap();
        session.on_player_added(conn);
    }
    received(&mut server, 0.5);

    // Nobody changed it: the default of `FpcGravityController`.
    assert_eq!(session.gravity(1), [0.0, -19.6, 0.0]);

    // `setgravity 1 0 -4.9 0`: the message goes to every ready client and the server's own copy
    // of player 1 falls at the new gravity.
    session.set_gravity(1, [0.0, -4.9, 0.0], &players, &mut server, 1.0);
    assert_eq!(session.gravity(1), [0.0, -4.9, 0.0]);
    assert_eq!(session.gravity(2), [0.0, -19.6, 0.0]);

    let expected = message_id(GRAVITY_MESSAGE);
    let player_id = players.get(1).unwrap().player_id;
    let msgs: Vec<_> = received(&mut server, 1.0)
        .into_iter()
        .filter(|(_, m)| unpack(m).unwrap().0 == expected)
        .collect();
    assert_eq!(msgs.len(), 2, "one per ready client");
    let mut conns: Vec<ConnectionId> = msgs.iter().map(|(c, _)| *c).collect();
    conns.sort_unstable();
    assert_eq!(conns, vec![1, 2]);
    for (_, m) in msgs {
        let mut r = NetworkReader::new(unpack(&m).unwrap().1);
        assert_eq!(r.read_u8().unwrap() as i32, player_id);
        let v = [
            r.read_f32().unwrap(),
            r.read_f32().unwrap(),
            r.read_f32().unwrap(),
        ];
        assert_eq!(v, [0.0, -4.9, 0.0]);
    }
}
