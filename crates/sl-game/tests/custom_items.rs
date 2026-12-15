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

#[path = "custom_items/bench.rs"]
mod bench;
#[path = "custom_items/damage_matrix.rs"]
mod damage_matrix;
#[path = "custom_items/damage_patch.rs"]
mod damage_patch;
#[path = "slforge_sdk/plugins.rs"]
mod examples;
#[path = "custom_items/medkit_activation.rs"]
mod medkit_activation;
#[path = "custom_items/medkit_start_admission.rs"]
mod medkit_start_admission;
#[path = "slforge_sdk/acceptance.rs"]
mod public_api;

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

fn fixture_data_root() -> std::path::PathBuf {
    std::env::var_os("SLRUSTED_TEST_DATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"))
}

fn fixture() -> Option<Fixture> {
    fixture_from(&fixture_data_root())
}

fn fixture_from(root: &Path) -> Option<Fixture> {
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

// A real Rust module subscribes during registration; event handlers queue
// an identity, not a mutable Session or a bare connection ID.
#[derive(Default)]
struct RegenProbe {
    tonic: u16,
    completions: Arc<Mutex<Vec<ItemUseCompleted>>>,
    events: Log,
}

impl GameModule for RegenProbe {
    fn id(&self) -> &str {
        "regen-probe"
    }
    fn version(&self) -> u32 {
        1
    }
    fn register(&self, context: &mut ModuleContext<'_>) -> Result<(), String> {
        use sl_plugin_api::{
            BeforeCustomEffectApplied, Cancellable, CustomEffectApplied, CustomEffectRemoved,
            CustomEffectTicked,
        };
        let tonic = u32::from(self.tonic);
        let completions = self.completions.clone();
        context.subscribe::<ItemUseCompleted>(move |e: &mut ItemUseCompleted| {
            if e.serial == tonic {
                completions.lock().unwrap().push(e.clone());
            }
        })?;
        context.subscribe::<BeforeCustomEffectApplied>(|e: &mut BeforeCustomEffectApplied| {
            if e.intensity == 99.0 {
                e.cancel();
            } else if e.intensity == 2.0 {
                e.intensity = 3.0;
            } else if e.intensity == 98.0 {
                e.duration = f32::NAN;
            }
        })?;
        let log = self.events.clone();
        context.subscribe::<CustomEffectApplied>(move |e: &mut CustomEffectApplied| {
            record(
                &log,
                format!(
                    "applied:{}:{}:{}",
                    e.connection_id, e.instance_generation, e.intensity
                ),
            );
        })?;
        let log = self.events.clone();
        context.subscribe::<CustomEffectRemoved>(move |e: &mut CustomEffectRemoved| {
            record(
                &log,
                format!(
                    "removed:{}:{}:{}:{}",
                    e.connection_id, e.player_incarnation, e.instance_generation, e.cause
                ),
            );
        })?;
        let log = self.events.clone();
        context.subscribe::<CustomEffectTicked>(move |e: &mut CustomEffectTicked| {
            record(
                &log,
                format!("tick:{}:{}", e.instance_generation, e.remaining),
            );
        })?;
        Ok(())
    }
}

impl Fixture {
    fn regen(
        &mut self,
        conn: ConnectionId,
        intensity: f32,
        duration: f32,
        rate: f32,
    ) -> Option<u64> {
        self.session.apply_custom_effect(
            conn,
            "probe:regen",
            intensity,
            duration,
            rate,
            "initial",
            &self.players,
            &mut self.server,
        )
    }

    fn set_scientist(&mut self, conn: ConnectionId) {
        self.session.set_role(
            conn,
            role::SCIENTIST,
            &self.players,
            &mut self.world,
            &mut self.server,
            self.now,
            &mut rand::thread_rng(),
        );
    }

    fn assert_stale_effect(&mut self, conn: ConnectionId, incarnation: u64, generation: u64) {
        assert!(
            self.session
                .custom_effect_info(conn, incarnation, generation)
                .is_none()
        );
        assert!(
            !self
                .session
                .set_custom_effect_state(conn, incarnation, generation, "stale")
        );
        assert!(!self.session.update_custom_effect_params(
            conn,
            incarnation,
            generation,
            2.0,
            3.0,
            4.0
        ));
        assert!(!self.session.remove_custom_effect(
            conn,
            incarnation,
            generation,
            &mut self.server
        ));
    }
}

#[test]
fn custom_effects_real_tonic_stacks_rate_change_and_expiry() {
    let Some(mut f) = fixture() else { return };
    f.step(0.0);
    let type_generation = f
        .session
        .register_custom_item_type("probe:tonic", item::MEDKIT, "regen-probe")
        .unwrap();
    let (serial, item_generation) = f
        .session
        .spawn_custom_item_to_player(
            1,
            "probe:tonic",
            &f.players,
            &mut f.world,
            &mut f.server,
            f.now,
        )
        .unwrap();
    assert!(
        f.session
            .set_custom_item_state(serial, item_generation, "dose:2")
    );
    let module = RegenProbe {
        tonic: serial,
        ..Default::default()
    };
    let mut app = GameApp::default();
    app.register_module_with_bus(&module, Some(f.server.plugin_events()))
        .unwrap();
    f.session
        .register_custom_effect_type("probe:regen", module.id(), 0.5)
        .unwrap();
    f.session
        .set_health(1, 10.0, &f.players, &mut f.server, f.now);
    f.select(1, serial);
    f.use_held(1, serial);
    assert_eq!(f.session.custom_item_info(serial, item_generation), None);
    let commands = std::mem::take(&mut *module.completions.lock().unwrap());
    assert_eq!(commands.len(), 1);
    let e = &commands[0];
    let custom = e
        .custom
        .as_ref()
        .expect("completion retains the consumed instance");
    assert_eq!(custom.type_id, "probe:tonic");
    assert_eq!(custom.generation, item_generation);
    assert_eq!(custom.type_generation, type_generation);
    assert_eq!(custom.state, "dose:2");
    assert_eq!(e.connection_id, 1);
    let inc = f.session.plugin_player_incarnation(1);
    assert_eq!(inc, e.player_incarnation);
    assert_eq!(f.players.get(1).unwrap().net_id, e.net_id);
    let baseline = f.session.health(1).unwrap().health;
    assert!(
        baseline > 10.0 && baseline <= 94.0,
        "vanilla medkit already healed: {baseline}"
    );
    let a = f.regen(e.connection_id, 2.0, 1.0, 8.0).unwrap();
    assert_eq!(
        f.session.custom_effect_info(1, inc, a),
        Some(("probe:regen".into(), 3.0, 1.0, 8.0, "initial".into()))
    );
    assert!(f.regen(1, 99.0, 1.0, 1.0).is_none(), "cancelled by before");
    assert!(
        f.regen(1, 98.0, 1.0, 1.0).is_none(),
        "invalid before mutation"
    );
    assert_eq!(
        module.events.lock().unwrap().as_slice(),
        [format!("applied:1:{a}:3")]
    );
    let other_inc = f.session.plugin_player_incarnation(2);
    let other = f.regen(2, 1.0, 20.0, 0.0).unwrap();
    assert!(f.session.set_custom_effect_state(1, inc, a, "charged"));
    assert_eq!(
        f.session.custom_effect_info(2, other_inc, other).unwrap().4,
        "initial"
    );
    f.assert_stale_effect(2, other_inc, a);
    f.assert_stale_effect(1, inc + 1, a);
    f.step(0.25);
    assert_eq!(f.session.health(1).unwrap().health, baseline);
    assert!(
        f.session
            .update_custom_effect_params(1, inc, a, 4.0, 0.75, 4.0)
    );
    let b = f.regen(1, 1.0, 0.25, 4.0).unwrap();
    assert_eq!(
        f.session.custom_effect_generations(1, inc, "probe:regen"),
        [a, b]
    );
    assert_eq!(
        f.session.custom_effect_info(1, inc, b).unwrap().4,
        "initial"
    );
    assert_eq!(
        f.session.custom_effect_info(1, inc, a).unwrap().4,
        "charged"
    );
    f.step(0.25);
    // 0.25*8 + 0.25*4 from A, plus the 0.25*4 partial tail from B.
    assert_eq!(f.session.health(1).unwrap().health, baseline + 4.0);
    f.assert_stale_effect(1, inc, b);
    f.step(0.75); // crosses A's deadline; do not heal for the overshoot
    assert_eq!(f.session.health(1).unwrap().health, baseline + 6.0);
    f.assert_stale_effect(1, inc, a);
    assert_eq!(
        f.session
            .custom_effect_generations(2, other_inc, "probe:regen"),
        [other]
    );
    assert!(
        f.session
            .remove_custom_effect(2, other_inc, other, &mut f.server)
    );
    f.assert_stale_effect(2, other_inc, other);
    let events = module.events.lock().unwrap();
    for line in [
        format!("tick:{a}:0.5"),
        format!("tick:{a}:0"),
        format!("removed:1:{inc}:{a}:1"),
        format!("removed:1:{inc}:{b}:1"),
        format!("removed:2:{other_inc}:{other}:0"),
    ] {
        assert_eq!(
            events.iter().filter(|e| **e == line).count(),
            1,
            "{line} in {events:?}"
        );
    }
}

#[test]
fn custom_effects_identity_role_death_disconnect_reload_and_round_restart() {
    let Some(mut f) = fixture() else { return };
    f.step(0.0);
    let module = RegenProbe::default();
    let mut app = GameApp::default();
    app.register_module_with_bus(&module, Some(f.server.plugin_events()))
        .unwrap();
    let ty = f
        .session
        .register_custom_effect_type("probe:regen", "regen-plugin", 0.5)
        .unwrap();
    let role_inc = f.session.plugin_player_incarnation(1);
    let role_fx = f.regen(1, 1.0, 60.0, 1.0).unwrap();
    f.session.set_role(
        1,
        role::CLASS_D,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
        &mut rand::thread_rng(),
    );
    f.assert_stale_effect(1, role_inc, role_fx);
    let dead_inc = f.session.plugin_player_incarnation(1);
    let dead_fx = f.regen(1, 1.0, 60.0, 1.0).unwrap();
    assert_eq!(
        f.session.plugin_damage(
            1,
            10_000.0,
            None,
            0,
            &f.players,
            &mut f.world,
            &mut f.server,
            f.now
        ),
        Some(true)
    );
    f.assert_stale_effect(1, dead_inc, dead_fx);
    assert!(f.regen(1, 1.0, 1.0, 1.0).is_none());
    let inc = f.session.plugin_player_incarnation(2);
    let disconnect = f.regen(2, 1.0, 60.0, 1.0).unwrap();
    let old_net_id = f.players.get(2).unwrap().net_id;
    f.session.on_disconnected(2, Some(old_net_id));
    f.players
        .on_disconnected(&mut f.world, &mut f.server, 2, f.now);
    f.server.on_disconnected(2);
    f.server.on_connected(2, f.now);
    f.server.set_ready(2);
    f.players
        .on_add_player(&mut f.world, &mut f.server, 2, f.now)
        .unwrap();
    f.session.on_player_added(2);
    f.set_scientist(2);
    f.session.drain_pending_events(&mut f.server, &f.players);
    f.assert_stale_effect(2, inc, disconnect);
    let inc2 = f.session.plugin_player_incarnation(2);
    assert_ne!(inc, inc2);
    let identity = f.regen(2, 1.0, 60.0, 1.0).unwrap();
    f.session.set_player_identity(2, None, String::new());
    f.session.drain_pending_events(&mut f.server, &f.players);
    f.assert_stale_effect(2, inc2, identity);
    let inc3 = f.session.plugin_player_incarnation(2);
    let unload = f.regen(2, 1.0, 60.0, 1.0).unwrap();
    assert_eq!(
        f.session
            .unregister_custom_effect_owner("regen-plugin", &mut f.server),
        1
    );
    let ty2 = f
        .session
        .register_custom_effect_type("probe:regen", "regen-plugin", 0.5)
        .unwrap();
    assert_ne!(ty, ty2);
    assert_eq!(
        f.session
            .unregister_custom_effect_type("probe:regen", ty, &mut f.server),
        None
    );
    f.assert_stale_effect(2, inc3, unload);
    let restart = f.regen(2, 1.0, 60.0, 1.0).unwrap();
    let mut next = f.fresh_session();
    next.carry_custom_item_types(&mut f.session);
    next.carry_custom_effect_types(&mut f.session);
    f.session.drain_pending_events(&mut f.server, &f.players);
    f.session = next;
    f.session.on_player_added(2);
    f.set_scientist(2);
    let fresh = f.regen(2, 1.0, 60.0, 1.0).unwrap();
    assert_ne!(fresh, restart);
    f.assert_stale_effect(2, inc3, restart);
    assert_eq!(
        f.session
            .unregister_custom_effect_type("probe:regen", ty2, &mut f.server),
        Some(1)
    );
    let events = module.events.lock().unwrap();
    for line in [
        format!("removed:1:{role_inc}:{role_fx}:2"),
        format!("removed:1:{dead_inc}:{dead_fx}:2"),
        format!("removed:2:{inc}:{disconnect}:3"),
        format!("removed:2:{inc2}:{identity}:3"),
        format!("removed:2:{inc3}:{unload}:4"),
        format!("removed:2:{inc3}:{restart}:5"),
    ] {
        assert_eq!(
            events.iter().filter(|e| **e == line).count(),
            1,
            "{line} in {events:?}"
        );
    }
}

#[test]
fn custom_effects_no_subscribers_validates_and_obeys_simulation_time() {
    let Some(mut f) = fixture() else { return };
    f.step(0.0);
    f.session
        .register_custom_effect_type("probe:regen", "regen-plugin", 0.5)
        .unwrap();
    for (intensity, duration, heal) in [
        (f32::NAN, 1.0, 1.0),
        (1.0, 0.0, 1.0),
        (1.0, 3601.0, 1.0),
        (10001.0, 1.0, 1.0),
        (1.0, 1.0, f32::INFINITY),
        (1.0, 1.0, 1001.0),
    ] {
        assert!(f.regen(1, intensity, duration, heal).is_none());
    }
    assert!(
        f.session
            .apply_custom_effect(
                1,
                "probe:regen",
                1.0,
                1.0,
                1.0,
                "bad\0state",
                &f.players,
                &mut f.server
            )
            .is_none()
    );
    let inc = f.session.plugin_player_incarnation(1);
    let a = f.regen(1, 1.0, 0.5, 6.0).unwrap();
    assert!(
        !f.session
            .set_custom_effect_state(1, inc, a, &"x".repeat(16_385))
    );
    assert!(!f.session.set_custom_effect_state(1, inc, a, "x\0y"));
    assert!(
        !f.session
            .update_custom_effect_params(1, inc, a, 1.0, 1.0, -1.0)
    );
    f.session
        .set_health(1, 10.0, &f.players, &mut f.server, f.now);
    f.session.update_with_simulation(
        &f.players,
        &mut f.world,
        &mut f.server,
        &f.ready,
        f.now + 2.0,
        f.now,
        0.0,
    );
    assert_eq!(f.session.health(1).unwrap().health, 10.0);
    f.session.update_with_simulation(
        &f.players,
        &mut f.world,
        &mut f.server,
        &f.ready,
        f.now + 2.5,
        f.now + 0.5,
        0.5,
    );
    assert_eq!(f.session.health(1).unwrap().health, 13.0);
    f.assert_stale_effect(1, inc, a);
}
