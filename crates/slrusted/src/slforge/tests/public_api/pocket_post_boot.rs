//! Installed no-socket parity using actual SCP-106 requests, PB1 trigger and normal decay.
use super::*;
use sl_game::damage::Ragdolls;
use sl_game::fpc::{SyncData, write_player_id};
use sl_game::scp106::Scp106Params;
use sl_game::subroutines::SubroutineMessage;
use sl_game::waypoints::{RelativePosition, Waypoints};
use sl_physics::data::ColliderFile;
use std::collections::BTreeMap;
use std::io::Write;

const WITNESS: &str = "witness.local.pocket-post";
const OPERATIONS: [&str; 3] = [
    "pocket_dimension_captured",
    "pocket_dimension_escaped",
    "pocket_dimension_failed",
];
const ATTACKER: i32 = 1;
const VICTIM: i32 = 2;
const EXIT_PATH: &str = "PocketWorld/Rot/Teleport (7)";
const EXIT_SOURCE: &str = "sharedassets2.assets:391505";
const ROOM: &str = "sharedassets2.assets:380854";
// Exact ordinary PocketWorld room/NetworkIdentity in PB2 build 27538155.
// This is an independently pinned diagnostic fixture, not Full Parity admission.
const PB2_EXIT_SOURCE: &str = "sharedassets2.assets:401852";
const PB2_ROOM: &str = "sharedassets2.assets:391024";
type NativeTrace = Arc<Mutex<Vec<String>>>;

fn path(key: &str) -> PathBuf {
    PathBuf::from(std::env::var_os(key).expect(key))
}

fn assert_trace(log: &Path, rows: &[String]) {
    let log = std::fs::read_to_string(log).expect("actual C# witness trace");
    assert_eq!(
        log.lines().collect::<Vec<_>>(),
        rows.iter().map(String::as_str).collect::<Vec<_>>()
    );
}

fn start_runtime(server: &mut MirrorServer) -> Option<Runtime> {
    let root = path("SLFORGE_PUBLIC_API_FIXTURE").canonicalize().unwrap();
    let scope = ManagedScope {
        plugins: root.join("plugins"),
        dependencies: vec![],
        configs: root.join("configs"),
        data: root.join("data"),
        embedded_root: None,
    };
    let settings = SlForgeSettings {
        dotnet_root: None,
        enabled: true,
        mode: Default::default(),
        host: path("SLFORGE_GAMEPLAY_HOST").canonicalize().unwrap(),
        nethost: path("SLFORGE_NETHOST").canonicalize().unwrap(),
        plugins: scope.plugins.clone(),
    };
    Runtime::start(&settings, vec![scope], server)
}

struct Trace {
    native: NativeTrace,
    log: PathBuf,
    expected_rows: Vec<String>,
    total: BTreeMap<String, u64>,
    delivers: bool,
}

impl Trace {
    fn phase(&mut self, f: &mut PocketFixture, label: &str, expected: &[String]) {
        f.tick(0.0);
        let rows = std::mem::take(&mut *self.native.lock().unwrap());
        assert_eq!(rows.as_slice(), expected, "{label}");
        let mut expected_cost = BTreeMap::new();
        if self.delivers {
            for raw in &rows {
                let operation = match raw.split_once(';').unwrap().0 {
                    "43" => OPERATIONS[0],
                    "44" => OPERATIONS[1],
                    "45" => OPERATIONS[2],
                    unknown => panic!("unexpected native route {unknown}"),
                };
                *expected_cost.entry(operation.to_string()).or_insert(0_u64) += 1;
                self.expected_rows.push(format!("typed;{raw}"));
            }
        }
        assert_trace(&self.log, &self.expected_rows);
        let mut observed = BTreeMap::new();
        for row in f.runtime.take_cost_snapshot() {
            if !OPERATIONS.contains(&row.operation.as_str()) {
                continue;
            }
            assert_eq!(row.plugin_id, WITNESS, "{label}: wrong generation");
            assert_eq!(
                (row.rejections, row.dropped_records),
                (0, 0),
                "{label}: lost callback cost"
            );
            *self.total.entry(row.operation.clone()).or_default() += row.calls;
            assert!(observed.insert(row.operation, row.calls).is_none());
        }
        assert_eq!(observed, expected_cost, "{label}: cost cardinality");
        println!("SCALAR_NATIVE_PHASE {label}");
        for raw in rows {
            println!("SCALAR_NATIVE {raw}");
        }
        f.tick(0.0);
        assert!(
            self.native.lock().unwrap().is_empty(),
            "{label}: duplicate on redrain"
        );
        assert_trace(&self.log, &self.expected_rows);
        assert!(
            !f.runtime
                .take_cost_snapshot()
                .iter()
                .any(|row| OPERATIONS.contains(&row.operation.as_str())),
            "{label}: duplicate charge on redrain"
        );
    }
}

struct PocketFixture {
    runtime: Runtime,
    schema: Arc<sl_proto::Schema>,
    doors: Doors,
    session: Session,
    world: World,
    server: MirrorServer,
    players: Players,
    ready: [(i32, String); 2],
    attack: u8,
    exit: [f32; 3],
    now: f64,
}

impl PocketFixture {
    fn new() -> Self {
        Self::with_authored_exit(ROOM, EXIT_SOURCE, false)
    }

    fn new_pb2() -> Self {
        Self::with_authored_exit(PB2_ROOM, PB2_EXIT_SOURCE, true)
    }

    fn with_authored_exit(room_key: &str, exit_source: &str, pb2: bool) -> Self {
        let data = path("SLRUSTED_TEST_DATA");
        assert!(data.is_dir());
        let schema = Arc::new(sl_proto::Schema::load(&data.join("schema/schema.json")).unwrap());
        assert_eq!(schema.game_version.as_deref(), Some("15.0.0"));
        let templates =
            sl_proto::Templates::load(&schema, &data.join("world/identities.json")).unwrap();
        let facility =
            MapGenerator::new(&MapGenData::load(data.join("world/mapgen.json")).unwrap())
                .unwrap()
                .generate(12345);
        let roles: Vec<HumanRoleData> =
            serde_json::from_slice(&std::fs::read(data.join("world/roles.json")).unwrap()).unwrap();
        let params = Scp106Params::from_roles(&roles).expect("stock SCP-106 parameters");
        let attack = params.attack;
        let mut rng = rand::thread_rng();
        let mut session = Session::new(
            Default::default(),
            schema.clone(),
            RoleSpawnpoints::new(&roles, &facility, &mut rng),
            Waypoints::from_net_ids(vec![
                (100, [0.0, 0.0, 0.0]),
                (101, [40.0, 0.0, 0.0]),
                (102, [0.0, -300.0, 0.0]),
            ]),
            None,
            20,
        );
        session.set_scp106(params);
        session.set_ragdolls(Ragdolls::new(&roles, &templates));
        session.set_rooms(sl_game::zones::Rooms::new(&facility));
        session.set_inventories(Inventories::new(
            ItemData::parse(&std::fs::read_to_string(data.join("world/items.json")).unwrap())
                .unwrap(),
        ));
        // Use the ordinary configuration and registration before any role enters;
        // exactly one registered authored sphere makes the single exit deterministic.
        session.set_pocket_exit_count(1);
        let (objects, _) = if pb2 {
            sl_game::map::pb2_map_objects(&facility, &templates)
        } else {
            sl_game::map::map_objects(&facility, &templates)
        };
        let mut found = objects.into_iter().filter(|o| {
            o.path == EXIT_PATH
                && o.source_key.as_deref() == Some(exit_source)
                && facility
                    .rooms
                    .get(o.instance)
                    .is_some_and(|room| room.room == room_key)
                && o.template
                    .behaviour_index("PocketDimensionTeleport")
                    .is_some()
        });
        let exit = found
            .next()
            .expect("pinned PocketWorld authored teleport identity");
        assert!(
            found.next().is_none(),
            "ambiguous authored PocketWorld trigger"
        );
        let colliders = ColliderFile::load(&data.join("world/colliders.json")).unwrap();
        let radius = crate::pocket_teleport_radius(&colliders, room_key, EXIT_PATH)
            .expect("pinned authored PocketWorld trigger sphere");
        assert_eq!(radius, 3.0);
        let mut world = World::new();
        let mut server = MirrorServer::new(Default::default());
        let net = world.spawn(&mut server, exit.object, None, 0.0);
        session.register_facility_object(
            net,
            &exit.template,
            exit.world_position,
            exit.world_rotation,
            Some(exit.instance),
            &mut world,
        );
        session.add_pocket_teleport(
            net,
            &exit.template,
            exit.world_position,
            exit.world_rotation,
            radius,
        );

        let factory =
            PlayerFactory::new(schema.clone(), &templates, PlayerConfig::default(), 0).unwrap();
        let mut players = Players::new(factory, "offline".into());
        players.spawn_host(&mut world, &mut server, 0.0).unwrap();
        let runtime = start_runtime(&mut server).expect("managed runtime");
        assert!(runtime.greenfield.is_some());
        for conn in [ATTACKER, VICTIM] {
            server.on_connected(conn, 0.0);
            players
                .on_add_player(&mut world, &mut server, conn, 0.0)
                .unwrap()
                .unwrap();
            session.on_player_added(conn);
        }
        let ready = [
            (ATTACKER, "ID_Offline_1".into()),
            (VICTIM, "ID_Offline_2".into()),
        ];
        session.update(&players, &mut world, &mut server, &ready, 0.0);
        session.set_role(
            ATTACKER,
            role::SCP_106,
            &players,
            &mut world,
            &mut server,
            0.5,
            &mut rng,
        );
        session.set_role(
            VICTIM,
            role::CLASS_D,
            &players,
            &mut world,
            &mut server,
            0.5,
            &mut rng,
        );
        let doors = Doors::new(schema.clone());
        Self {
            runtime,
            schema,
            doors,
            session,
            world,
            server,
            players,
            ready,
            attack,
            exit: exit.world_position,
            now: 0.5,
        }
    }

    fn tick(&mut self, dt: f64) {
        self.now += dt;
        self.session.update(
            &self.players,
            &mut self.world,
            &mut self.server,
            &self.ready,
            self.now,
        );
    }

    fn place(&mut self, conn: i32, z: i16, heading: u16) {
        let frame = SyncData {
            movement_state: 1,
            position: Some(RelativePosition {
                waypoint: 32,
                x: 0,
                y: 0,
                z,
                out_of_range: false,
            }),
            rotation: Some((heading, 32768)),
            custom: false,
        };
        let mut w = mirror_proto::NetworkWriter::new();
        frame.write(&mut w);
        assert!(self.session.on_fpc_from_client(conn, w.as_bytes()));
    }

    fn hit(&mut self) {
        let victim = self.players.get(VICTIM).unwrap().player_id;
        let mut payload = mirror_proto::NetworkWriter::new();
        write_player_id(&mut payload, victim);
        RelativePosition {
            waypoint: 32,
            x: 0,
            y: 0,
            z: 256,
            out_of_range: false,
        }
        .write(&mut payload);
        for component in [0.0, 0.0, 0.0, 1.0] {
            payload.write_f32(component);
        }
        RelativePosition {
            waypoint: 32,
            x: 0,
            y: 0,
            z: 0,
            out_of_range: false,
        }
        .write(&mut payload);
        let packet = SubroutineMessage {
            index: self.attack,
            target: self.players.get(ATTACKER).unwrap().player_id,
            role: role::SCP_106,
            payload: payload.into_bytes(),
        };
        let mut w = mirror_proto::NetworkWriter::new();
        packet.write(&mut w);
        self.session
            .on_subroutine(
                ATTACKER,
                w.as_bytes(),
                &self.players,
                &mut self.world,
                &mut self.server,
                self.now,
            )
            .unwrap();
    }

    fn admin_capture(&mut self) {
        // Real owner-thread admin command, not the crate-private effect setter.
        let id = self.players.get(VICTIM).unwrap().player_id;
        let mut ctx = Ctx {
            handlers: &Handlers::new(),
            handler: HandlerKind::RemoteAdmin,
            invoked_as: String::new(),
            info: &ServerInfo::default(),
            session: &mut self.session,
            players: &mut self.players,
            world: &mut self.world,
            server: &mut self.server,
            doors: &mut self.doors,
            auth: &mut Authentication::new(AuthSettings::default(), None),
            roles: &mut ServerRoles::default(),
            data: &mut sl_admin::AdminData::in_memory(),
            join_order: &[ATTACKER, VICTIM],
            schema: &self.schema,
            now: self.now,
            utc: chrono::Utc::now(),
            requests: &mut Requests::default(),
            query: None,
        };
        let response = admin::execute_command(
            &mut ctx,
            &Sender::Console,
            &format!("effect PocketCorroding 1 0 {id}"),
        )
        .expect("ordinary admin response");
        assert_eq!(response, "Done! The request affected 1 player!");
    }

    fn identity(&self, conn: i32) -> String {
        let h = self.players.get(conn).expect("real owner handle");
        let epoch = self.session.plugin_player_incarnation(conn);
        assert!(h.net_id > 0 && epoch > 0);
        format!("{conn};{};{};{epoch}", h.net_id, h.player_id)
    }
}

#[test]
#[ignore = "one process per exact host and pinned stock PocketWorld/roles/colliders"]
fn installed_stock_pocket_post_cohort() {
    installed_pocket_post_cohort(false);
}

#[test]
#[ignore = "requires exact pinned PB2 build 27538155 local diagnostic data and installed witness"]
fn installed_pb2_pocket_post_cohort() {
    // The external collector also pins every file and the exact local PB2 receipt.
    assert_eq!(
        std::env::var("SLRUSTED_STRICT_FIXTURES").ok().as_deref(),
        Some("1")
    );
    installed_pocket_post_cohort(true);
}

fn installed_pocket_post_cohort(pb2: bool) {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let case = std::env::var("SLFORGE_POCKET_CASE").expect("explicit test case");
    assert_eq!(
        std::env::var("SLFORGE_PRIVATE_POCKET_POST").ok().as_deref(),
        matches!(case.as_str(), "green" | "green-item" | "green-idle").then_some("1")
    );
    assert_eq!(
        std::env::var("SLFORGE_PRIVATE_ITEM_LIFECYCLE_POST")
            .ok()
            .as_deref(),
        (case == "green-item").then_some("1")
    );
    let log = path("SLFORGE_POCKET_LOG");
    assert!(log.is_absolute() && log.parent().unwrap().is_dir() && !log.exists());
    assert!(
        matches!(
            case.as_str(),
            "green" | "green-item" | "green-idle" | "green-off"
        ),
        "unknown installed case {case}"
    );
    let costs_path = path("SLFORGE_POCKET_COSTS");
    assert!(
        costs_path.is_absolute() && costs_path.parent().unwrap().is_dir() && !costs_path.exists()
    );
    let manifest = path("SLFORGE_PUBLIC_API_FIXTURE")
        .join("plugins")
        .join(WITNESS)
        .join("plugin.json");
    let manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(manifest).unwrap()).unwrap();
    assert_eq!(
        manifest["entryType"].as_str(),
        Some(if case == "green-idle" {
            "PocketPostIdleWitness"
        } else {
            "PocketPostWitness"
        })
    );
    let mut f = if pb2 {
        PocketFixture::new_pb2()
    } else {
        PocketFixture::new()
    };
    let mut trace = Trace {
        native: NativeTrace::default(),
        log,
        expected_rows: vec!["enable".into()],
        total: BTreeMap::new(),
        delivers: matches!(case.as_str(), "green" | "green-item"),
    };
    assert_trace(&trace.log, &trace.expected_rows);
    let _ = f.runtime.take_cost_snapshot();
    let victim = f.identity(VICTIM);
    let attacker = f.identity(ATTACKER);
    println!("POCKET_POST_ATTACKER {attacker}");
    macro_rules! watch {
        ($event:ident, $id:literal, $($field:ident),*) => {{
            let rows = trace.native.clone();
            f.server.plugin_events().subscribe::<sl_plugin_api::$event>(move |row| {
                let value = format!("{};{};{};{};{}", $id, row.connection_id, row.net_id,
                    row.player_id, row.player_incarnation);
                $(let value = { let mut value = value; value.push_str(&format!(";{}", row.$field)); value };)*
                rows.lock().unwrap().push(value);
            }).unwrap()
        }};
    }
    let watches = [
        watch!(
            PocketDimensionCaptured,
            43,
            attacker_connection_id,
            attacker_net_id,
            attacker_player_id,
            attacker_incarnation
        ),
        watch!(PocketDimensionEscaped, 44,),
        watch!(PocketDimensionFailed, 45,),
    ];
    let serial = f
        .session
        .inventories_mut()
        .unwrap()
        .give(
            VICTIM,
            item::MEDKIT,
            1,
            &f.players,
            &mut f.world,
            &mut f.server,
            f.now,
        )
        .unwrap();

    // A real trigger overlap before one second of role age is refused.
    assert!(f.session.teleport(VICTIM, f.exit, &mut f.server, f.now));
    f.tick(0.05);
    assert!(
        sl_game::geometry::sqr_distance(f.session.role(VICTIM).unwrap().position, f.exit) < 9.0
    );
    trace.phase(&mut f, "young-role-trigger-denied", &[]);
    assert!(
        f.session
            .teleport(VICTIM, [0.0, 0.0, 1.0], &mut f.server, f.now)
    );
    f.place(ATTACKER, 0, 0);
    f.place(VICTIM, 256, 32768);
    f.tick(0.45);
    f.now += 0.1;
    f.hit();
    assert_eq!(f.session.health(VICTIM).unwrap().health, 60.0);
    assert!(f.session.effect_intensity(VICTIM, "Corroding") > 0);
    trace.phase(&mut f, "first-hit-not-capture", &[]);
    f.now += 1.3;
    f.hit();
    let entrance = f.session.role(VICTIM).unwrap().position;
    assert!(entrance[1] < -200.0 && f.session.effect_intensity(VICTIM, "PocketCorroding") > 0);
    trace.phase(
        &mut f,
        "stock-capture",
        &[format!("43;{victim};{attacker}")],
    );

    assert!(!f.session.pocket_dimension_trigger(
        VICTIM,
        u32::MAX,
        false,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
        None
    ));
    trace.phase(&mut f, "unknown-trigger", &[]);
    assert_eq!(f.session.role(VICTIM).unwrap().position, entrance);
    // Move the real captive to the authored sphere and let the normal Session entry
    // detector and age guard decide; do not call the trigger with debug=true.
    assert!(sl_game::geometry::sqr_distance(entrance, f.exit) > 9.0);
    assert!(f.session.teleport(VICTIM, f.exit, &mut f.server, f.now));
    f.tick(0.02);
    assert!(f.session.role(VICTIM).unwrap().position[1] > -200.0);
    assert_eq!(f.session.effect_intensity(VICTIM, "PocketCorroding"), 0);
    assert_eq!(f.session.effect_intensity(VICTIM, "Corroding"), 0);
    assert!(
        f.session
            .inventory_items(VICTIM)
            .contains(&(serial, item::MEDKIT))
    );
    trace.phase(&mut f, "authored-escape", &[format!("44;{victim}")]);

    f.admin_capture();
    assert!(f.session.effect_intensity(VICTIM, "PocketCorroding") > 0);
    assert!(
        sl_game::geometry::sqr_distance(f.session.role(VICTIM).unwrap().position, f.exit) > 9.0
    );
    trace.phase(
        &mut f,
        "actorless-admin-capture",
        &[format!("43;{victim};-1;0;0;0")],
    );
    let before_decay = f.session.health(VICTIM).unwrap().health;
    f.tick(1.05);
    assert!(f.session.health(VICTIM).unwrap().health < before_decay);
    assert_ne!(f.session.role(VICTIM).unwrap().role, role::SPECTATOR);
    trace.phase(&mut f, "decay-not-yet-failed", &[]);
    for _ in 0..30 {
        f.tick(1.0);
        if f.session.role(VICTIM).unwrap().role == role::SPECTATOR {
            break;
        }
    }
    assert_eq!(f.session.role(VICTIM).unwrap().role, role::SPECTATOR);
    assert_eq!(f.session.effect_intensity(VICTIM, "PocketCorroding"), 0);
    trace.phase(&mut f, "committed-decay-death", &[format!("45;{victim}")]);

    f.runtime.shutdown_with_bus(f.server.plugin_events());
    assert!(f.runtime.shutdown && f.runtime.greenfield.is_none());
    trace.expected_rows.push("disable".into());
    assert_trace(&trace.log, &trace.expected_rows);
    f.session.set_role(
        VICTIM,
        role::CLASS_D,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
        &mut rand::thread_rng(),
    );
    f.tick(0.1);
    let replacement = f.identity(VICTIM);
    f.admin_capture();
    f.tick(0.01);
    assert_eq!(
        std::mem::take(&mut *trace.native.lock().unwrap()),
        [format!("43;{replacement};-1;0;0;0")]
    );
    assert_trace(&trace.log, &trace.expected_rows);
    assert!(f.runtime.take_cost_snapshot().is_empty());
    println!("POCKET_POST_STOP_NATIVE_ONLY route=43");
    for id in watches {
        assert!(f.server.plugin_events().unsubscribe(id));
    }

    let rows = trace
        .total
        .into_iter()
        .map(|(operation, calls)| {
            serde_json::json!({
                "operation": operation, "calls": calls, "rejections": 0, "dropped_records": 0
            })
        })
        .collect::<Vec<_>>();
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(costs_path)
        .unwrap();
    write!(file, "{}", serde_json::json!(rows)).unwrap();
    println!("POCKET_POST_INSTALLED case={case}");
}

#[path = "ability_used_named_fixture.rs"]
mod ability_used_named_fixture;
