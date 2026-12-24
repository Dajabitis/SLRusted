//! `VisualizeCollidersCommand` through the Remote Admin dispatcher: real primitive toys are
//! spawned over the current room's extracted box colliders and removed by the same-room toggle.
//! Needs the extracted data (skipped otherwise).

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

use mirror_proto::NetworkReader;
use sl_admin::permissions::perm;
use sl_game::admin::{self, Ctx, HandlerKind, Handlers, Requests, Sender, ServerInfo, ServerRoles};
use sl_game::auth::{AuthSettings, Authentication};
use sl_game::doors::Doors;
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_game::roles::role;
use sl_game::session::{Session, SessionConfig};
use sl_game::spawnpoints::{HumanRoleData, RoleSpawnpoints};
use sl_game::waypoints::Waypoints;
use sl_game::zones::Rooms;
use sl_mapgen::{MapGenData, MapGenerator};
use sl_net::world::World;
use sl_net::{ConnectionId, MirrorServer, ServerConfig};
use sl_physics::data::{ColliderFile, ShapeData};

struct Fixture {
    handlers: Handlers,
    session: Session,
    players: Players,
    world: World,
    server: MirrorServer,
    doors: Doors,
    auth: Authentication,
    roles: ServerRoles,
    data: sl_admin::AdminData,
    join_order: Vec<ConnectionId>,
    schema: Arc<sl_proto::Schema>,
    templates: sl_proto::Templates,
    requests: Requests,
    room: usize,
    expected_boxes: usize,
}

fn box_count(colliders: &ColliderFile, key: &str) -> usize {
    colliders
        .prefabs
        .get(&format!("room:{key}"))
        .map(|entries| {
            entries
                .iter()
                .filter(|c| matches!(c.shape, ShapeData::Box { .. }))
                .count()
        })
        .unwrap_or(0)
}

fn fixture() -> Option<Fixture> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let names = [
        "schema/schema.json",
        "world/identities.json",
        "world/mapgen.json",
        "world/roles.json",
        "world/colliders.json",
    ];
    let paths: Vec<_> = names.iter().map(|n| root.join(n)).collect();
    if paths.iter().any(|p| !p.exists()) {
        eprintln!("skipped: extracted data missing");
        return None;
    }
    let schema = Arc::new(sl_proto::Schema::load(&paths[0]).unwrap());
    let templates = sl_proto::Templates::load(&schema, &paths[1]).unwrap();
    let facility = MapGenerator::new(&MapGenData::load(&paths[2]).unwrap())
        .unwrap()
        .generate(12345);
    let roles_data: Vec<HumanRoleData> =
        serde_json::from_str(&std::fs::read_to_string(&paths[3]).unwrap()).unwrap();
    let colliders = Arc::new(ColliderFile::load(&paths[4]).unwrap());
    let factory =
        PlayerFactory::new(schema.clone(), &templates, PlayerConfig::default(), 0).unwrap();
    let mut players = Players::new(factory, "salt".into());
    let mut world = World::new();
    let mut server = MirrorServer::new(ServerConfig::default());
    players.spawn_host(&mut world, &mut server, 0.0).unwrap();
    let spawnpoints = RoleSpawnpoints::new(&roles_data, &facility, &mut rand::thread_rng());
    let mut session = Session::new(
        SessionConfig::default(),
        schema.clone(),
        spawnpoints,
        Waypoints::default(),
        None,
        20,
    );
    session.set_rooms(Rooms::new(&facility));
    assert_eq!(
        session.set_admin_toy_templates(&templates, None).1,
        Vec::<String>::new()
    );
    session.set_admin_toy_colliders(Some(colliders.clone()));
    let mut roles = ServerRoles::default();
    let mut join_order = Vec::new();
    for conn in [1, 2] {
        server.on_connected(conn, 0.0);
        server.set_ready(conn);
        players
            .on_add_player(&mut world, &mut server, conn, 0.0)
            .unwrap();
        session.on_player_added(conn);
        session.set_nickname(conn, format!("Player{conn}"));
        roles.on_player_added(conn);
        join_order.push(conn);
    }
    roles.get_mut(1).unwrap().permissions = perm::FACILITY_MANAGEMENT;
    roles.get_mut(1).unwrap().remote_admin = true;
    session.set_role(
        1,
        role::FACILITY_GUARD,
        &players,
        &mut world,
        &mut server,
        0.5,
        &mut rand::thread_rng(),
    );
    let room = (0..session.room_count())
        .find(|&i| {
            session
                .room_collider_key(i)
                .is_some_and(|p| box_count(&colliders, p) > 0)
        })
        .expect("no generated room has extracted box colliders");
    let position = session.room_position(room).unwrap();
    assert!(session.teleport(1, position, &mut server, 0.6));
    assert_eq!(session.current_room(1), Some(room));
    let expected_boxes = box_count(&colliders, session.room_collider_key(room).unwrap());
    Some(Fixture {
        handlers: Handlers::new(),
        session,
        players,
        world,
        server,
        doors: Doors::new(schema.clone()),
        auth: Authentication::new(AuthSettings::default(), None),
        roles,
        data: sl_admin::AdminData::in_memory(),
        join_order,
        schema,
        templates,
        requests: Requests::default(),
        room,
        expected_boxes,
    })
}

impl Fixture {
    fn run(&mut self, sender: &Sender, query: &str, now: f64) -> Option<String> {
        let mut ctx = Ctx {
            handlers: &self.handlers,
            handler: HandlerKind::RemoteAdmin,
            invoked_as: String::new(),
            info: &ServerInfo::default(),
            session: &mut self.session,
            players: &mut self.players,
            world: &mut self.world,
            server: &mut self.server,
            doors: &mut self.doors,
            auth: &mut self.auth,
            roles: &mut self.roles,
            data: &mut self.data,
            join_order: &self.join_order,
            schema: &self.schema,
            now,
            utc: chrono::Utc::now(),
            requests: &mut self.requests,
            query: None,
        };
        admin::execute_command(&mut ctx, sender, query)
    }

    /// A replicated `PrimitiveObjectToy` SyncVar, decoded as Mirror writes it.
    fn var(&self, net_id: u32, name: &str) -> Vec<u8> {
        let template = self
            .templates
            .prefabs
            .values()
            .find(|t| t.object == "PrimitiveObjectToy")
            .unwrap();
        let component = template
            .behaviour_index("AdminToys.PrimitiveObjectToy")
            .unwrap();
        let index = template.behaviours[component].sync_var_index(name).unwrap();
        self.world.get(net_id).unwrap().components[component]
            .state()
            .sync_vars
            .get(index)
            .to_vec()
    }
}

#[test]
fn visualizecolliders_spawns_real_toys_and_toggles_the_current_room() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    let sender = Sender::Player(1);
    assert!(f.expected_boxes > 0);

    let response = f.run(&sender, "viscols", 1.0).unwrap();
    assert_eq!(
        response,
        format!(
            "Successfully visualized {} box colliders.",
            f.expected_boxes
        )
    );
    let ids = f.session.visualized_collider_ids(f.room).to_vec();
    assert_eq!(ids.len(), f.expected_boxes);
    for &net_id in &ids {
        assert_eq!(
            f.session.admin_toy_name(net_id).as_deref(),
            Some("PrimitiveObject")
        );
        assert!(
            f.world.get(net_id).is_some(),
            "toy {net_id} was not networked"
        );
        let flags_bytes = f.var(net_id, "PrimitiveFlags");
        let mut flags = NetworkReader::new(&flags_bytes);
        assert_eq!(
            flags.read_u8().unwrap(),
            2,
            "the drawing must be visible only"
        );
        let color_bytes = f.var(net_id, "MaterialColor");
        let mut color = NetworkReader::new(&color_bytes);
        let rgb = [
            color.read_f32().unwrap(),
            color.read_f32().unwrap(),
            color.read_f32().unwrap(),
        ];
        assert!(rgb.iter().all(|v| (0.0..=1.0).contains(v)), "layer colour");
        assert!(
            (color.read_f32().unwrap() - 0.7).abs() < 0.001,
            "fixed alpha"
        );
    }
    let cube = f.schema.enum_value("PrimitiveType", "Cube").unwrap() as i32;
    let kind_bytes = f.var(ids[0], "PrimitiveType");
    let mut kind = NetworkReader::new(&kind_bytes);
    assert_eq!(kind.read_i32().unwrap(), cube);
    let scale_bytes = f.var(ids[0], "Scale");
    let mut scale = NetworkReader::new(&scale_bytes);
    for _ in 0..3 {
        assert!(
            scale.read_f32().unwrap() > 0.0,
            "a drawing has no negative scale"
        );
    }

    let off = f.run(&sender, "visualisecolliders", 2.0).unwrap();
    assert_eq!(off, "Colliders visualization turned off.");
    assert!(f.session.visualized_collider_ids(f.room).is_empty());
    for net_id in ids {
        assert!(
            f.world.get(net_id).is_none(),
            "toy {net_id} was not destroyed"
        );
    }
    let again = f.run(&sender, "visualizecolliders", 3.0).unwrap();
    assert_eq!(
        again,
        format!(
            "Successfully visualized {} box colliders.",
            f.expected_boxes
        )
    );
}

#[test]
fn visualizecolliders_prunes_toys_destroyed_outside_the_command() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    let sender = Sender::Player(1);
    assert_eq!(
        f.run(&sender, "viscols", 1.0).unwrap(),
        format!(
            "Successfully visualized {} box colliders.",
            f.expected_boxes
        )
    );
    let ids = f.session.visualized_collider_ids(f.room).to_vec();
    assert!(
        f.session
            .destroy_admin_toy(ids[0], &mut f.world, &mut f.server, 2.0)
            .is_some()
    );
    assert!(f.world.get(ids[0]).is_none());

    // `ClearNullInstances` drops the dead entry but the other live toys still toggle the room.
    let off = f.run(&sender, "viscols", 2.0).unwrap();
    assert_eq!(off, "Colliders visualization turned off.");
    assert!(f.session.visualized_collider_ids(f.room).is_empty());
    for net_id in ids {
        assert!(
            f.world.get(net_id).is_none(),
            "toy {net_id} survived the toggle"
        );
    }
}
