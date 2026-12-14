//! Custom items end-to-end through the real Session game logic: a Rust probe
//! module (registered on the server bus exactly like builtin modules) observes
//! the lifecycle events while the test drives registration, spawning, use,
//! drop, cross-player pickup, death drops, destruction, owner reload and a
//! round restart (fresh Session) through the native packet/update paths.
//! Needs the extracted data.

use std::path::Path;
use std::sync::{Arc, Mutex};

use mirror_proto::{NetworkWriter, message_id};
use sl_game::inventory::{Inventories, ItemData, item};
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_game::roles::role;
use sl_game::session::{Session, SessionConfig};
use sl_game::spawnpoints::{HumanRoleData, RoleSpawnpoints};
use sl_game::waypoints::Waypoints;
use sl_mapgen::{MapGenData, MapGenerator};
use sl_net::world::World;
use sl_net::{ConnectionId, MirrorServer, ServerConfig};
use sl_plugin_api::{ItemDropped, ItemPickedUp, ItemRemoved, ItemUseCompleted, ItemUseStarted};
use slforge_modules::{GameApp, GameModule, ModuleContext};

type Log = Arc<Mutex<Vec<String>>>;

fn record(log: &Log, line: String) {
    log.lock().unwrap().push(line);
}

/// Rust test plugin: a GameModule subscribed on the server EventBus, mirroring
/// how builtin modules register in `Runtime::start`.
struct Probe {
    log: Log,
}

impl GameModule for Probe {
    fn id(&self) -> &str {
        "custom-items-probe"
    }

    fn version(&self) -> u32 {
        1
    }

    fn register(&self, context: &mut ModuleContext<'_>) -> Result<(), String> {
        let log = self.log.clone();
        context.subscribe::<ItemPickedUp>(move |e: &mut ItemPickedUp| {
            record(
                &log,
                format!("picked:{}:{}:{}", e.connection_id, e.serial, e.source),
            );
        })?;
        let log = self.log.clone();
        context.subscribe::<ItemDropped>(move |e: &mut ItemDropped| {
            record(
                &log,
                format!("dropped:{}:{}:{}", e.connection_id, e.serial, e.reason),
            );
        })?;
        let log = self.log.clone();
        context.subscribe::<ItemUseStarted>(move |e: &mut ItemUseStarted| {
            record(
                &log,
                format!("use-started:{}:{}", e.connection_id, e.serial),
            );
        })?;
        let log = self.log.clone();
        context.subscribe::<ItemUseCompleted>(move |e: &mut ItemUseCompleted| {
            record(
                &log,
                format!("use-completed:{}:{}", e.connection_id, e.serial),
            );
        })?;
        let log = self.log.clone();
        context.subscribe::<ItemRemoved>(move |e: &mut ItemRemoved| {
            record(
                &log,
                format!("removed:{}:{}:{}", e.connection_id, e.serial, e.cause),
            );
        })?;
        Ok(())
    }
}

struct Fixture {
    session: Session,
    players: Players,
    world: World,
    server: MirrorServer,
    ready: Vec<(ConnectionId, String)>,
    schema: Arc<sl_proto::Schema>,
    items_data: ItemData,
    roles_data: Vec<HumanRoleData>,
    facility: sl_mapgen::Facility,
    now: f64,
}

fn fixture() -> Option<Fixture> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let names = [
        "schema/schema.json",
        "world/identities.json",
        "world/mapgen.json",
        "world/roles.json",
        "world/items.json",
    ];
    let paths: Vec<_> = names.iter().map(|n| root.join(n)).collect();
    if paths.iter().any(|p| !p.exists()) {
        assert_ne!(
            std::env::var("SLRUSTED_STRICT_FIXTURES").as_deref(),
            Ok("1"),
            "required extracted data missing under SLRUSTED_STRICT_FIXTURES=1"
        );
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
    let items_data = ItemData::parse(&std::fs::read_to_string(&paths[4]).unwrap()).unwrap();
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
    session.set_inventories(Inventories::new(items_data.clone()));
    // World spawns need the appearance type's pickup template registered.
    let items_json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&paths[4]).unwrap()).unwrap();
    let medkit_asset = items_json["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["item_type"].as_i64() == Some(i64::from(item::MEDKIT)))
        .unwrap()["pickup"]["asset_id"]
        .as_u64()
        .unwrap() as u32;
    session.add_pickup_template(
        item::MEDKIT,
        templates.prefabs[&medkit_asset].clone(),
        Some(1.0),
    );
    let mut ready = Vec::new();
    for conn in [1, 2] {
        server.on_connected(conn, 0.0);
        server.set_ready(conn);
        players
            .on_add_player(&mut world, &mut server, conn, 0.0)
            .unwrap();
        session.on_player_added(conn);
        ready.push((conn, format!("ID_Offline_{conn}")));
    }
    session.update(&players, &mut world, &mut server, &ready, 0.0);
    session.force_start(&mut world, 0.0);
    let mut rng = rand::thread_rng();
    for conn in [1, 2] {
        session.set_role(
            conn,
            role::SCIENTIST,
            &players,
            &mut world,
            &mut server,
            1.0,
            &mut rng,
        );
    }
    session.update(&players, &mut world, &mut server, &ready, 1.0);
    Some(Fixture {
        session,
        players,
        world,
        server,
        ready,
        schema,
        items_data,
        roles_data,
        facility,
        now: 2.0,
    })
}

impl Fixture {
    fn fresh_session(&mut self) -> Session {
        let spawnpoints =
            RoleSpawnpoints::new(&self.roles_data, &self.facility, &mut rand::thread_rng());
        let mut session = Session::new(
            SessionConfig::default(),
            self.schema.clone(),
            spawnpoints,
            Waypoints::default(),
            None,
            20,
        );
        session.set_inventories(Inventories::new(self.items_data.clone()));
        session
    }

    fn step(&mut self, dt: f64) {
        self.now += dt;
        let now = self.now;
        self.session.update(
            &self.players,
            &mut self.world,
            &mut self.server,
            &self.ready,
            now,
        );
    }

    fn steps(&mut self, total: f64) {
        let mut elapsed = 0.0;
        while elapsed < total {
            self.step(0.1);
            elapsed += 0.1;
        }
    }

    fn position(&self, conn: ConnectionId) -> [f32; 3] {
        self.session.role(conn).unwrap().position
    }

    fn pickup_net_id_for_serial(&self, serial: u16) -> u32 {
        self.session
            .pickup_views(&self.world)
            .into_iter()
            .find(|view| view.serial == serial)
            .map(|view| view.net_id)
            .unwrap_or_else(|| panic!("no world pickup for serial {serial}"))
    }

    /// Drives a real search request and ticks until pickup completes.
    fn search_pickup(&mut self, conn: ConnectionId, serial: u16) {
        let net_id = self.pickup_net_id_for_serial(serial);
        let mut request = NetworkWriter::new();
        request.write_u8(7);
        request.write_u32(net_id);
        request.write_f64(self.now);
        request.write_f64(self.now);
        assert!(
            self.session.on_search(
                conn,
                message_id(sl_game::pickups::SEARCH_REQUEST),
                request.as_bytes(),
                &mut self.world,
                &mut self.server,
                self.now,
            ),
            "search request accepted"
        );
        for _ in 0..60 {
            self.step(0.1);
            let owned = self
                .session
                .inventory_items(conn)
                .iter()
                .any(|&(s, _)| s == serial);
            if owned {
                return;
            }
        }
        panic!("search did not complete for serial {serial}");
    }

    fn drop(&mut self, conn: ConnectionId, serial: u16) {
        let mut payload = serial.to_le_bytes().to_vec();
        payload.push(0);
        assert!(
            self.session.on_drop(
                conn,
                &payload,
                &self.players,
                &mut self.world,
                &mut self.server,
                self.now
            ),
            "drop accepted"
        );
        self.step(0.1);
    }

    fn select(&mut self, conn: ConnectionId, serial: u16) {
        assert!(
            self.session
                .on_select_item(
                    conn,
                    &serial.to_le_bytes(),
                    &self.players,
                    &mut self.world,
                    &mut self.server,
                    self.now
                )
                .is_some(),
            "selection changed"
        );
    }

    fn use_held(&mut self, conn: ConnectionId, serial: u16) {
        // `UsableItem` request: status byte 0 = start, then the serial.
        let mut payload = vec![0u8];
        payload.extend_from_slice(&serial.to_le_bytes());
        assert!(
            self.session
                .on_usable(conn, &payload, &mut self.server, self.now),
            "use start accepted"
        );
        self.steps(5.0);
    }
}

#[test]
fn custom_items_full_lifecycle_rust_probe() {
    let Some(mut f) = fixture() else {
        return;
    };
    let log: Log = Arc::new(Mutex::new(Vec::new()));
    let mut app = GameApp::default();
    app.register_module_with_bus(&Probe { log: log.clone() }, Some(f.server.plugin_events()))
        .unwrap();

    // Registration: medkit appearance, owned by the probe module.
    let type_generation = f
        .session
        .register_custom_item_type("probe:tonic", item::MEDKIT, "custom-items-probe")
        .expect("type registers");
    assert_eq!(
        f.session
            .register_custom_item_type("probe:tonic", item::MEDKIT, "someone-else"),
        Err(sl_game::custom_items::RegisterError::Conflict),
        "duplicate type id conflicts across owners"
    );
    assert_eq!(
        f.session
            .register_custom_item_type("probe:ammo", item::AMMO_9, "custom-items-probe"),
        Err(sl_game::custom_items::RegisterError::Invalid),
        "ammo appearance refused"
    );

    // Two instances: A straight into player 1's inventory, B as a world pickup.
    let (serial_a, generation_a) = f
        .session
        .spawn_custom_item_to_player(
            1,
            "probe:tonic",
            &f.players,
            &mut f.world,
            &mut f.server,
            f.now,
        )
        .expect("spawn A");
    let p1_pos = f.position(1);
    let (serial_b, generation_b) = f
        .session
        .spawn_custom_item_world(
            "probe:tonic",
            p1_pos,
            [0.0, 0.0, 0.0, 1.0],
            &mut f.world,
            &mut f.server,
            f.now,
        )
        .expect("spawn B");
    assert_ne!(serial_a, serial_b);
    assert!(
        f.session
            .set_custom_item_state(serial_a, generation_a, "charged:1")
    );
    assert!(
        f.session
            .set_custom_item_state(serial_b, generation_b, "charged:2")
    );
    assert_eq!(
        f.session.custom_item_info(serial_a, generation_a),
        Some(("probe:tonic".into(), "charged:1".into()))
    );

    // B: pickup by player 1, drop, pickup by player 2 (state preserved).
    f.search_pickup(1, serial_b);
    assert_eq!(
        f.session
            .custom_item_info(serial_b, generation_b)
            .map(|(_, s)| s),
        Some("charged:2".into())
    );
    f.drop(1, serial_b);
    assert!(f.teleport_near(2, 1));
    f.search_pickup(2, serial_b);
    assert_eq!(
        f.session.custom_item_info(serial_b, generation_b),
        Some(("probe:tonic".into(), "charged:2".into())),
        "state survives cross-player transfer"
    );

    // Death of player 2 drops B (serial and state survive); player 1 reclaims it.
    let died = f
        .session
        .plugin_damage(
            2,
            10_000.0,
            None,
            0,
            &f.players,
            &mut f.world,
            &mut f.server,
            f.now,
        )
        .unwrap_or(false);
    f.step(0.2);
    assert!(died, "lethal damage reports death");
    assert_eq!(
        f.session.custom_item_info(serial_b, generation_b),
        Some(("probe:tonic".into(), "charged:2".into())),
        "instance survives owner's death as a world pickup"
    );
    f.search_pickup(1, serial_b);

    // A: real medkit use consumes it; the handle goes stale exactly once.
    // (A medkit use only starts when the holder is actually hurt.)
    let _ = f.session.plugin_damage(
        1,
        80.0,
        None,
        0,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
    );
    f.select(1, serial_a);
    f.use_held(1, serial_a);
    assert_eq!(f.session.custom_item_info(serial_a, generation_a), None);
    assert!(
        !f.session
            .set_custom_item_state(serial_a, generation_a, "zombie")
    );

    // B: explicit destroy through the custom funnel.
    assert!(f.session.destroy_custom_item(
        serial_b,
        generation_b,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now
    ));
    f.step(0.1);
    assert_eq!(f.session.custom_item_info(serial_b, generation_b), None);
    assert!(!f.session.destroy_custom_item(
        serial_b,
        generation_b,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now
    ));

    // Event order for B is exactly pickup/drop/pickup/death-drop/pickup/destroy.
    let lines = log.lock().unwrap().clone();
    let b_lines: Vec<&str> = lines
        .iter()
        .map(String::as_str)
        .filter(|line| line.split(':').nth(2) == Some(serial_b.to_string().as_str()))
        .collect();
    let expected: Vec<String> = vec![
        format!("picked:1:{serial_b}:0"),
        format!("dropped:1:{serial_b}:0"),
        format!("picked:2:{serial_b}:0"),
        format!("dropped:2:{serial_b}:2"),
        format!("picked:1:{serial_b}:0"),
        format!("removed:1:{serial_b}:4"),
    ];
    assert_eq!(
        b_lines,
        expected.iter().map(String::as_str).collect::<Vec<_>>()
    );
    // A produced exactly one use lifecycle, no duplicates.
    let a_use: Vec<&str> = lines
        .iter()
        .map(String::as_str)
        .filter(|line| {
            (line.starts_with("use-started:") || line.starts_with("use-completed:"))
                && line.ends_with(&format!(":{serial_a}"))
        })
        .collect();
    assert_eq!(
        a_use,
        vec![
            format!("use-started:1:{serial_a}").as_str(),
            format!("use-completed:1:{serial_a}").as_str()
        ],
        "exactly one started+completed pair: {lines:?}"
    );

    // Reload primitive: production Rust modules pair unregister with the
    // host-side owner cleanup (the managed path does this automatically in
    // PluginManager unload; here the test drives both halves explicitly).
    let (serial_c, generation_c) = f
        .session
        .spawn_custom_item_to_player(
            1,
            "probe:tonic",
            &f.players,
            &mut f.world,
            &mut f.server,
            f.now,
        )
        .expect("spawn C");
    assert!(app.unregister_module_with_bus("custom-items-probe", f.server.plugin_events()));
    assert_eq!(
        f.session.unregister_custom_item_owner(
            "custom-items-probe",
            &f.players,
            &mut f.world,
            &mut f.server,
            f.now
        ),
        1,
        "reload cleanup destroys C"
    );
    assert_eq!(f.session.custom_item_info(serial_c, generation_c), None);
    assert!(
        !f.session
            .set_custom_item_state(serial_c, generation_c, "zombie")
    );
    let second_generation = f
        .session
        .register_custom_item_type("probe:tonic", item::MEDKIT, "custom-items-probe")
        .expect("re-register after reload");
    assert!(second_generation > type_generation);
    app.register_module_with_bus(&Probe { log: log.clone() }, Some(f.server.plugin_events()))
        .unwrap();
    let (serial_d, generation_d) = f
        .session
        .spawn_custom_item_to_player(
            1,
            "probe:tonic",
            &f.players,
            &mut f.world,
            &mut f.server,
            f.now,
        )
        .expect("spawn D after reload");
    assert_eq!(
        f.session.custom_item_info(serial_d, generation_c),
        None,
        "old generation handle rejected"
    );
    assert!(f.session.custom_item_info(serial_d, generation_d).is_some());

    // Restart: a fresh Session has an empty registry; old handles find nothing.
    let mut restarted = f.fresh_session();
    assert_eq!(restarted.custom_item_info(serial_d, generation_d), None);
    assert_eq!(restarted.custom_item_type_of(serial_d), None);
    assert!(
        restarted
            .register_custom_item_type("probe:tonic", item::MEDKIT, "custom-items-probe")
            .is_ok()
    );
}

impl Fixture {
    fn teleport_near(&mut self, conn: ConnectionId, near: ConnectionId) -> bool {
        let target = self.position(near);
        self.session
            .teleport(conn, target, &mut self.server, self.now)
    }
}
