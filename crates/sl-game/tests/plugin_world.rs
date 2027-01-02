//! What plugins read and change through one request. Needs the extracted data.

use std::path::Path;
use std::sync::Arc;

use serde_json::{Value, json};
use sl_game::doors::Doors;
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_game::roles::role;
use sl_game::session::plugins::world::Surroundings;
use sl_game::session::{Session, SessionConfig};
use sl_game::spawnpoints::{HumanRoleData, RoleSpawnpoints};
use sl_game::waypoints::Waypoints;
use sl_mapgen::{MapGenData, MapGenerator};
use sl_net::world::World;
use sl_net::{MirrorServer, ServerConfig};
use sl_physics::math::Affine;
use sl_physics::{Layers, PhysicsWorld, Shape};

struct Game {
    session: Session,
    players: Players,
    world: World,
    server: MirrorServer,
}

impl Game {
    fn new() -> Option<Self> {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let paths = [
            "schema/schema.json",
            "world/identities.json",
            "world/mapgen.json",
            "world/roles.json",
        ]
        .map(|file| data.join(file));
        if paths.iter().any(|path| !path.exists()) {
            assert!(
                std::env::var_os("SLRUSTED_STRICT_FIXTURES").is_none(),
                "extracted data missing"
            );
            eprintln!("skipped: extracted data missing");
            return None;
        }
        let schema = Arc::new(sl_proto::Schema::load(&paths[0]).unwrap());
        let templates = sl_proto::Templates::load(&schema, &paths[1]).unwrap();
        let facility = MapGenerator::new(&MapGenData::load(&paths[2]).unwrap())
            .unwrap()
            .generate(1_337);
        let roles: Vec<HumanRoleData> =
            serde_json::from_str(&std::fs::read_to_string(&paths[3]).unwrap()).unwrap();
        let mut server = MirrorServer::new(ServerConfig::default());
        let mut world = World::new();
        let factory =
            PlayerFactory::new(schema.clone(), &templates, PlayerConfig::default(), 0).unwrap();
        let mut players = Players::new(factory, "plugin-world-test".into());
        players.spawn_host(&mut world, &mut server, 0.0).unwrap();
        let spawnpoints = RoleSpawnpoints::new(&roles, &facility, &mut rand::thread_rng());
        let mut session = Session::new(
            SessionConfig::default(),
            schema,
            spawnpoints,
            Waypoints::default(),
            None,
            20,
        );
        session.set_admin_toy_templates(&templates, Some(0));
        server.on_connected(1, 0.0);
        players
            .on_add_player(&mut world, &mut server, 1, 0.0)
            .unwrap()
            .unwrap();
        server.set_ready(1);
        session.on_player_added(1);
        session.set_role(
            1,
            role::CLASS_D,
            &players,
            &mut world,
            &mut server,
            0.0,
            &mut rand::thread_rng(),
        );
        Some(Self {
            session,
            players,
            world,
            server,
        })
    }

    fn try_ask(&mut self, conn: Option<i32>, request: Value) -> Result<Value, String> {
        self.session.plugin_world_request(
            &request.to_string(),
            conn,
            Surroundings {
                players: &self.players,
                world: &mut self.world,
                doors: None::<&mut Doors>,
                server: &mut self.server,
                now: 1.0,
            },
        )
    }

    fn ask(&mut self, request: Value) -> Value {
        self.try_ask(None, request).unwrap()
    }

    fn player(&mut self) -> Value {
        self.try_ask(Some(1), json!({ "op": "player" })).unwrap()
    }

    fn set_player(&mut self, field: &str, value: Value) -> Result<Value, String> {
        let request = json!({ "op": "set_player", "field": field, "value": value });
        self.try_ask(Some(1), request)
    }
}

#[test]
fn a_toy_is_placed_changed_listed_and_destroyed() {
    let Some(mut game) = Game::new() else { return };
    for kind in [
        "PrimitiveObjectToy",
        "LightSourceToy",
        "TextToy",
        "SpeakerToy",
        "CapybaraToy",
    ] {
        let pose = [1.0, 2.0, 3.0, 0.0, 0.0, 0.0, 1.0, 2.0, 2.0, 2.0];
        let id = game.ask(json!({ "op": "spawn_toy", "kind": kind, "pose": pose }));
        let listed = game.ask(json!({ "op": "toys" }));
        let toy = listed
            .as_array()
            .unwrap()
            .iter()
            .find(|toy| toy["id"] == id);
        let toy = toy.unwrap_or_else(|| panic!("{kind} is not listed"));
        assert_eq!(toy["kind"], kind);
        assert_eq!(toy["position"], json!([1.0, 2.0, 3.0]), "{kind}");
        assert_eq!(toy["scale"], json!([2.0, 2.0, 2.0]), "{kind}");

        let moved = json!({ "op": "set_toy", "id": id, "field": "position", "value": [4, 5, 6] });
        assert_eq!(game.ask(moved), true);
        let listed = game.ask(json!({ "op": "toys" }));
        assert_eq!(listed[0]["position"], json!([4.0, 5.0, 6.0]), "{kind}");

        let gone = json!({ "op": "destroy_toy", "id": id });
        assert_eq!(game.ask(gone.clone()), true);
        assert_eq!(game.ask(gone), false);
        assert_eq!(game.ask(json!({ "op": "toys" })), json!([]));
    }
}

#[test]
fn what_a_toy_cannot_be_is_refused() {
    let Some(mut game) = Game::new() else { return };
    let pose = [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
    let id = game.ask(json!({ "op": "spawn_toy", "kind": "PrimitiveObjectToy", "pose": pose }));
    for (field, value) in [
        ("position", json!([1, 2])),
        ("position", json!([1e30, 0, 0])),
        ("rotation", json!([0, 0, 0, 0])),
        ("type", json!(6)),
        ("flags", json!(-1)),
        ("nonsense", json!(1)),
    ] {
        let request = json!({ "op": "set_toy", "id": id, "field": field, "value": value });
        assert!(game.try_ask(None, request).is_err(), "{field} {value}");
    }
    let turned = [0.0, 0.0, 0.0, 9.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
    for (kind, pose) in [("Nothing", pose), ("PrimitiveObjectToy", turned)] {
        let request = json!({ "op": "spawn_toy", "kind": kind, "pose": pose });
        assert!(game.try_ask(None, request).is_err());
    }
    assert!(game.try_ask(None, json!({ "op": "nonsense" })).is_err());
}

#[test]
fn a_player_is_read_and_changed() {
    let Some(mut game) = Game::new() else { return };
    assert_eq!(game.player()["display_name"], Value::Null);
    game.set_player("display_name", json!("Somebody")).unwrap();
    game.set_player("custom_info", json!("A cook")).unwrap();
    game.set_player("ahp", json!(30)).unwrap();
    game.set_player("noclip_permitted", json!(true)).unwrap();
    let player = game.player();
    assert_eq!(player["display_name"], "Somebody");
    assert_eq!(player["custom_info"], "A cook");
    assert_eq!(player["ahp"], 30.0);
    assert_eq!(player["noclip_permitted"], true);

    game.set_player("ahp_process", json!([20, 200, 0, 1, 0, 1]))
        .unwrap();
    assert_eq!(game.player()["ahp"], 50.0);
    assert_eq!(game.player()["max_ahp"], 200.0);
    game.set_player("ahp", json!(0)).unwrap();
    game.set_player("display_name", Value::Null).unwrap();
    assert_eq!(game.player()["ahp"], 0.0);
    assert_eq!(game.player()["display_name"], Value::Null);

    assert!(game.set_player("ahp", json!("much")).is_err());
    assert!(game.set_player("scp106_vigor", json!(1)).is_err());
    // About nobody.
    assert!(game.try_ask(None, json!({ "op": "player" })).is_err());
}

#[test]
fn the_lobby_and_the_waves_are_changed() {
    let Some(mut game) = Game::new() else { return };
    assert_eq!(game.ask(json!({ "op": "round" }))["lobby_locked"], false);
    game.ask(json!({ "op": "set_round", "field": "lobby_locked", "value": true }));
    assert_eq!(game.ask(json!({ "op": "round" }))["lobby_locked"], true);

    assert_eq!(
        game.ask(json!({ "op": "waves" })).as_array().unwrap().len(),
        4
    );
    for (field, value) in [("tokens", 5.0), ("influence", 12.0), ("elapsed", 40.0)] {
        game.ask(json!({ "op": "set_wave", "wave": 1, "field": field, "value": value }));
        assert_eq!(
            game.ask(json!({ "op": "waves" }))[1][field],
            value,
            "{field}"
        );
    }
    game.ask(json!({ "op": "set_wave", "wave": 1, "field": "paused", "value": 1 }));
    assert_eq!(game.ask(json!({ "op": "waves" }))[1]["paused"], true);
    let fifth = json!({ "op": "set_wave", "wave": 4, "field": "tokens", "value": 1 });
    assert!(game.try_ask(None, fifth).is_err());
}

#[test]
fn a_capsule_meets_solids_triggers_and_layers_as_asked() {
    let Some(mut game) = Game::new() else { return };
    let capsule = |start: [f32; 3], end: [f32; 3], layers: u32, triggers: bool| {
        json!({ "op": "check_capsule", "start": start, "end": end, "radius": 0.5,
            "layers": layers, "triggers": triggers })
    };
    let nowhere = capsule([0.0; 3], [0.0; 3], u32::MAX, true);
    assert!(game.try_ask(None, nowhere).is_err(), "no physics yet");

    let at = |x: f32| Affine::translation([x, 0.0, 0.0]);
    let physics = PhysicsWorld::new(
        Layers {
            names: vec!["Default".into(), "Door".into()],
            collision_matrix: vec![3; 2],
        },
        vec![],
        vec![
            (Shape::Box, at(0.0), 1, false, 0, 0),
            (Shape::Box, at(20.0), 0, true, 0, 0),
        ],
    );
    game.session.set_physics(physics, &game.world);

    assert_eq!(game.ask(json!({ "op": "layer", "name": "Door" })), 1);
    assert!(
        game.ask(json!({ "op": "layer", "name": "Nothing" }))
            .is_null()
    );

    // Past the solid cube, with neither end in it.
    let (left, right) = ([-5.0, 0.0, 0.0], [5.0, 0.0, 0.0]);
    assert_eq!(game.ask(capsule(left, right, 2, false)), true);
    assert_eq!(game.ask(capsule(left, right, 1, false)), false, "the layer");
    let (below, above) = ([0.0, -0.1, 0.0], [0.0, 0.1, 0.0]);
    assert_eq!(game.ask(capsule(below, above, 2, false)), true, "inside");
    assert_eq!(game.ask(capsule(right, right, 2, false)), false, "a sphere");
    let (over, far) = ([-5.0, 1.6, 0.0], [5.0, 1.6, 0.0]);
    assert_eq!(game.ask(capsule(over, far, 2, false)), false, "above it");

    let (near, past) = ([15.0, 0.0, 0.0], [25.0, 0.0, 0.0]);
    assert_eq!(game.ask(capsule(near, past, 1, true)), true, "a trigger");
    assert_eq!(game.ask(capsule(near, past, 1, false)), false);

    let mut wrong = capsule(left, right, 2, false);
    wrong["radius"] = json!(-1.0);
    assert!(game.try_ask(None, wrong).is_err());
}

#[test]
fn a_room_that_is_not_there_has_no_bounds() {
    let Some(mut game) = Game::new() else { return };
    let bounds = game.ask(json!({ "op": "room_bounds", "room": 100_000 }));
    assert!(bounds.is_null());
}
