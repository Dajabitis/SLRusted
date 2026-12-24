//! Named and Greenfield installed witnesses for #55 RadioToggled through the stock radio and
//! ClientRadioCommandMessage / battery-drain producers. Test-only; no production changes.
use super::cassie_radio_installed_case::CassieRadioCase;
use super::*;
use mirror_proto::message_id;
use sl_game::waypoints::Waypoints;

const WITNESS: &str = "witness.local.radio-toggled";
const RADIO_OP: &str = "radio_toggled";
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

/// Native row: route;conn;net;player;incarnation;serial;enabled;range.
/// Managed witness appends item_type=12 and the RadioRange name after the same fields.
fn radio_row(actor: &str, serial: u16, enabled: bool, range: u8) -> String {
    format!("55;{actor};{serial};{};{range}", u8::from(enabled))
}

fn typed_row(native: &str) -> String {
    let fields: Vec<&str> = native.split(';').collect();
    assert_eq!(fields.len(), 8, "native radio row shape");
    let range_name = match fields[7] {
        "0" => "Short",
        "1" => "Long",
        other => panic!("unexpected native radio range {other}"),
    };
    format!(
        "typed;55;{};{};{};{};{};12;{};{};{range_name}",
        fields[1], fields[2], fields[3], fields[4], fields[5], fields[6], fields[7]
    )
}

struct RadioTrace {
    native: NativeTrace,
    log: PathBuf,
    expected: Vec<String>,
    deliver: bool,
    native_total: usize,
}

impl RadioTrace {
    fn check(&mut self, f: &mut RadioFixture, label: &str, dt: f64, native: &[String]) {
        // State changes and battery transitions queue the native fact; only the owner frame
        // drain may dispatch it to the bus and managed Host.
        assert!(
            self.native.lock().unwrap().is_empty(),
            "{label}: native radio event fired before the frame drain"
        );
        assert_trace(&self.log, &self.expected);
        assert!(
            !f.runtime
                .take_cost_snapshot()
                .iter()
                .any(|row| row.operation == RADIO_OP),
            "{label}: managed radio charge appeared before the frame drain"
        );

        f.tick(dt);

        assert_eq!(
            std::mem::take(&mut *self.native.lock().unwrap()),
            native,
            "{label}: native"
        );
        self.native_total += native.len();
        if self.deliver {
            for event in native {
                self.expected.push(typed_row(event));
            }
        }
        assert_trace(&self.log, &self.expected);
        let costs: Vec<_> = f
            .runtime
            .take_cost_snapshot()
            .into_iter()
            .filter(|row| row.operation == RADIO_OP)
            .collect();
        if self.deliver && !native.is_empty() {
            assert_eq!(costs.len(), 1, "{label}: expected one managed cost row");
            let row = &costs[0];
            assert_eq!(
                (
                    row.plugin_id.as_str(),
                    row.calls,
                    row.rejections,
                    row.dropped_records
                ),
                (WITNESS, native.len() as u64, 0, 0),
                "{label}: managed radio cost"
            );
        } else {
            assert!(costs.is_empty(), "{label}: unexpected managed radio cost");
        }
        println!("RADIO_NAMED_PHASE {label}");
        for event in native {
            println!("RADIO_NAMED_NATIVE {event}");
        }

        f.tick(0.0);
        assert!(
            self.native.lock().unwrap().is_empty(),
            "{label}: redrain repeated a native radio fact"
        );
        assert_trace(&self.log, &self.expected);
        assert!(
            !f.runtime
                .take_cost_snapshot()
                .iter()
                .any(|row| row.operation == RADIO_OP),
            "{label}: redrain charged radio_toggled"
        );
    }
}

struct RadioFixture {
    runtime: Runtime,
    schema: Arc<sl_proto::Schema>,
    doors: Doors,
    session: Session,
    world: World,
    server: MirrorServer,
    players: Players,
    ready: [(ConnectionId, String); 3],
    now: f64,
}

impl RadioFixture {
    fn new() -> Self {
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
        let mut items =
            ItemData::parse(&std::fs::read_to_string(data.join("world/items.json")).unwrap())
                .unwrap();
        assert_eq!(
            items.radio_idle_costs.len(),
            2,
            "15.0 ships Short/Long radio ranges"
        );
        // Test-only acceleration of the real held-radio drain in
        // Inventories::update_with_contexts. At the 0.5 held factor one 1.0 s owner
        // tick subtracts 10.0 battery and reaches the exact 0.0 zero-battery edge.
        items.radio_idle_costs = vec![120_000.0; items.radio_idle_costs.len()];
        let mut rng = rand::thread_rng();
        let mut session = Session::new(
            Default::default(),
            schema.clone(),
            RoleSpawnpoints::new(&roles, &facility, &mut rng),
            Waypoints::default(),
            None,
            20,
        );
        session.set_rooms(sl_game::zones::Rooms::new(&facility));
        session.set_inventories(Inventories::new(items));
        let mut world = World::new();
        let mut server = MirrorServer::new(Default::default());
        let factory =
            PlayerFactory::new(schema.clone(), &templates, PlayerConfig::default(), 0).unwrap();
        let mut players = Players::new(factory, "offline".into());
        players.spawn_host(&mut world, &mut server, 0.0).unwrap();
        let mut runtime = start_runtime(&mut server).expect("managed runtime");
        assert!(runtime.greenfield.is_some());
        for conn in [1, 2, 3] {
            server.on_connected(conn, 0.0);
            players
                .on_add_player(&mut world, &mut server, conn, 0.0)
                .unwrap()
                .unwrap();
            session.on_player_added(conn);
            runtime.note_player_added(conn);
        }
        let ready = [
            (1, "ID_Offline_1".into()),
            (2, "ID_Offline_2".into()),
            (3, "ID_Offline_3".into()),
        ];
        session.update(&players, &mut world, &mut server, &ready, 0.0);
        session.set_role(
            1,
            role::CLASS_D,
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
        session.set_role(
            3,
            role::SCP_106,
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
            now: 0.5,
        }
    }

    // Mirror the existing installed Harness offline AddPlayer/Ready order, but do
    // not tick: the old actor's queued radio fact must still be awaiting a drain.
    fn connect_at(&mut self, conn: ConnectionId) -> sl_plugin_api::PlayerJoined {
        self.server.on_connected(conn, self.now);
        let handle = self
            .players
            .on_add_player(&mut self.world, &mut self.server, conn, self.now)
            .unwrap()
            .expect("new player");
        self.session.on_player_added(conn);
        self.runtime.note_player_added(conn);
        let _ = self.session.on_ready_client(
            conn,
            &self.players,
            &mut self.world,
            &mut self.server,
            self.now,
        );
        sl_plugin_api::PlayerJoined {
            connection_id: conn,
            net_id: handle.net_id,
            player_id: handle.player_id,
            player_incarnation: self.session.plugin_player_incarnation(conn),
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

    /// The application-level entry used by the dedicated server for
    /// InventorySystem.Items.Radio.ClientRadioCommandMessage.
    fn command(&mut self, conn: ConnectionId, payload: &[u8]) -> bool {
        let id = message_id(sl_game::item_states::RADIO_COMMAND);
        self.session.on_item_state_message(conn, id, payload)
    }

    fn console(&mut self, query: &str) -> String {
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
            join_order: &[1, 2, 3],
            schema: &self.schema,
            now: self.now,
            utc: chrono::Utc::now(),
            requests: &mut Requests::default(),
            query: None,
        };
        admin::execute_command(&mut ctx, &Sender::Console, query).expect("console response")
    }

    fn give_console(&mut self, conn: ConnectionId) -> u16 {
        let player_id = self.players.get(conn).expect("live owner handle").player_id;
        let before: Vec<u16> = self
            .session
            .inventory_items(conn)
            .into_iter()
            .filter_map(|(serial, item_type)| (item_type == item::RADIO).then_some(serial))
            .collect();
        let reply = self.console(&format!("give {player_id} {}", item::RADIO));
        assert_eq!(
            reply, "Done! The request affected 1 player!",
            "stock give console response"
        );
        self.session
            .inventory_items(conn)
            .into_iter()
            .filter_map(|(serial, item_type)| {
                (item_type == item::RADIO && !before.contains(&serial)).then_some(serial)
            })
            .next()
            .expect("console give must add one radio item")
    }

    fn state(&self, serial: u16) -> (bool, u8, u8) {
        let state = self
            .session
            .inventories()
            .expect("inventories")
            .radio_state(serial)
            .expect("radio state");
        (state.enabled, state.range, state.percent())
    }

    fn actor(&self, conn: ConnectionId) -> String {
        let handle = self.players.get(conn).expect("live owner handle");
        let incarnation = self.session.plugin_player_incarnation(conn);
        assert!(handle.net_id > 0 && handle.player_id > 0 && incarnation > 0);
        format!(
            "{conn};{};{};{incarnation}",
            handle.net_id, handle.player_id
        )
    }
}

#[test]
#[ignore = "one process for exact pinned SDK2 radio witness and stock PB1 game data"]
fn installed_radio_is_stock_state_change() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let case = CassieRadioCase::read(
        "SLFORGE_RADIO_CASE",
        WITNESS,
        "RadioToggledNamedWitness.dll",
        "RadioToggledNamedWitness",
        "RadioToggledNamedIdleWitness",
    );
    let log = path("SLFORGE_RADIO_TOGGLED_LOG");
    assert!(log.is_absolute() && log.parent().unwrap().is_dir() && !log.exists());
    let mut f = RadioFixture::new();
    let mut trace = RadioTrace {
        native: Default::default(),
        log,
        expected: vec!["enable".into()],
        deliver: case.deliver,
        native_total: 0,
    };
    assert_trace(&trace.log, &trace.expected);
    if case.retire_before_stimulus {
        f.runtime.shutdown_with_bus(f.server.plugin_events());
        assert!(f.runtime.shutdown && f.runtime.greenfield.is_none());
        trace.expected.push("disable".into());
        assert_trace(&trace.log, &trace.expected);
    }
    let _ = f.runtime.take_cost_snapshot();
    f.tick(0.0);
    let rows = trace.native.clone();
    let watch = f
        .server
        .plugin_events()
        .subscribe::<sl_plugin_api::RadioToggled>(move |value| {
            rows.lock().unwrap().push(format!(
                "55;{};{};{};{};{};{};{}",
                value.connection_id,
                value.net_id,
                value.player_id,
                value.player_incarnation,
                value.serial,
                u8::from(value.enabled),
                value.range
            ));
        })
        .unwrap();

    let actor1 = f.actor(1);
    let old_incarnation = f.session.plugin_player_incarnation(1);
    let serial1 = f.give_console(1);
    assert_eq!(f.state(serial1), (true, 1, 100));
    trace.check(&mut f, "console-give-starts-enabled", 0.0, &[]);

    assert!(f.command(1, &[2]));
    assert_eq!(f.state(serial1), (true, 0, 100));
    trace.check(
        &mut f,
        "stock-range-short",
        0.0,
        &[radio_row(&actor1, serial1, true, 0)],
    );

    assert!(f.command(1, &[2]));
    assert_eq!(f.state(serial1), (true, 1, 100));
    trace.check(
        &mut f,
        "stock-range-long",
        0.0,
        &[radio_row(&actor1, serial1, true, 1)],
    );

    assert!(f.command(1, &[1]));
    assert_eq!(f.state(serial1), (false, 1, 100));
    trace.check(
        &mut f,
        "disable-keeps-range",
        0.0,
        &[radio_row(&actor1, serial1, false, 1)],
    );

    assert!(f.command(1, &[1]));
    assert_eq!(f.state(serial1), (false, 1, 100));
    trace.check(&mut f, "duplicate-disable-silent", 0.0, &[]);

    assert!(f.command(1, &[0]));
    assert_eq!(f.state(serial1), (true, 1, 100));
    trace.check(
        &mut f,
        "enable-reports-state",
        0.0,
        &[radio_row(&actor1, serial1, true, 1)],
    );

    assert!(f.command(1, &[0]));
    assert_eq!(f.state(serial1), (true, 1, 100));
    trace.check(&mut f, "duplicate-enable-silent", 0.0, &[]);

    let serial2 = f.give_console(1);
    assert_ne!(serial2, serial1);
    assert_eq!(f.state(serial2), (true, 1, 100));
    assert!(f.command(1, &[2]));
    assert_eq!(f.state(serial1), (true, 0, 100));
    assert_eq!(f.state(serial2), (true, 1, 100));
    trace.check(
        &mut f,
        "second-radio-first-addressed",
        0.0,
        &[radio_row(&actor1, serial1, true, 0)],
    );

    assert!(f.command(2, &[1]));
    assert!(
        !f.session
            .inventory_items(2)
            .iter()
            .any(|(_, item_type)| *item_type == item::RADIO)
    );
    let serial3 = f
        .session
        .inventories_mut()
        .unwrap()
        .give(
            3,
            item::RADIO,
            1,
            &f.players,
            &mut f.world,
            &mut f.server,
            f.now,
        )
        .expect("non-human inventory radio setup");
    assert_eq!(f.state(serial3), (true, 1, 100));
    assert!(f.command(3, &[1]));
    assert_eq!(f.state(serial3), (true, 1, 100));
    assert!(!f.command(1, &[]));
    assert!(!f.command(1, &[3]));
    assert!(!f.command(1, &[0, 0]));
    assert_eq!(f.state(serial1), (true, 0, 100));
    trace.check(&mut f, "non-addressed-and-malformed-silent", 0.0, &[]);

    assert!(f.session.inventories_mut().unwrap().remove_item_by_serial(
        1,
        serial2,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now
    ));
    assert!(f.session.inventories_mut().unwrap().remove_item_by_serial(
        3,
        serial3,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now
    ));
    assert!(
        f.session
            .inventories()
            .unwrap()
            .radio_state(serial2)
            .is_none()
    );
    assert!(
        f.session
            .inventories()
            .unwrap()
            .radio_state(serial3)
            .is_none()
    );
    trace.check(&mut f, "auxiliary-radios-removed-silent", 0.0, &[]);

    let before_drain = f
        .session
        .inventories()
        .unwrap()
        .radio_state(serial1)
        .unwrap();
    assert_eq!(
        (
            before_drain.enabled,
            before_drain.range,
            before_drain.battery
        ),
        (true, 0, 1.0)
    );
    trace.check(
        &mut f,
        "battery-depletion-reports-off",
        1.0,
        &[radio_row(&actor1, serial1, false, 0)],
    );
    assert_eq!(f.state(serial1), (false, 0, 0));
    assert_eq!(
        f.session
            .inventories()
            .unwrap()
            .radio_state(serial1)
            .unwrap()
            .battery,
        0.0
    );

    assert!(f.command(1, &[0]));
    assert_eq!(f.state(serial1), (false, 0, 0));
    assert!(f.command(1, &[1]));
    assert_eq!(f.state(serial1), (false, 0, 0));
    trace.check(&mut f, "depleted-enable-disable-silent", 0.0, &[]);

    assert!(f.command(1, &[2]));
    assert_eq!(f.state(serial1), (false, 1, 0));
    trace.check(
        &mut f,
        "range-change-while-disabled-reported",
        0.0,
        &[radio_row(&actor1, serial1, false, 1)],
    );

    let old_net = f.players.get(1).unwrap().net_id;
    assert!(f.command(1, &[2]));
    assert_eq!(f.state(serial1), (false, 0, 0));
    // Queue a #55 fact for the old actor, then replace the SAME connection slot 1 with a
    // fresh NetId and incarnation BEFORE any frame drain. If the pending fact survived,
    // the drain would resolve the live replacement handle and misattribute it.
    f.session.on_disconnected(1, Some(old_net));
    f.players
        .on_disconnected(&mut f.world, &mut f.server, 1, f.now);
    f.server.on_disconnected(1);
    f.runtime.note_player_removed(1);
    assert!(
        f.session
            .inventories()
            .unwrap()
            .radio_state(serial1)
            .is_none()
    );
    let rejoined = f.connect_at(1);
    assert!(
        rejoined.net_id > 0 && rejoined.net_id != old_net,
        "same-slot replacement must get a distinct NetId before drain"
    );
    assert!(
        rejoined.player_incarnation > 0 && rejoined.player_incarnation != old_incarnation,
        "same-slot replacement must get a distinct incarnation before drain"
    );
    f.session.set_role(
        1,
        role::CLASS_D,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
        &mut rand::thread_rng(),
    );
    let new_handle = f.players.get(1).expect("replacement handle");
    let new_incarnation = f.session.plugin_player_incarnation(1);
    assert_ne!(
        new_handle.net_id, old_net,
        "replacement NetId must differ before first drain"
    );
    assert_ne!(
        new_incarnation, old_incarnation,
        "replacement incarnation must differ before first drain"
    );
    assert_eq!(new_handle.net_id, rejoined.net_id);
    let new_actor = f.actor(1);
    assert_ne!(
        new_actor, actor1,
        "replacement player must have a new identity"
    );
    let new_serial = f.give_console(1);
    assert_ne!(new_serial, serial1);
    assert_eq!(f.state(new_serial), (true, 1, 100));
    trace.check(
        &mut f,
        "same-slot-replacement-before-drain-drops-pending",
        0.0,
        &[],
    );
    assert!(f.command(1, &[2]));
    assert_eq!(f.state(new_serial), (true, 0, 100));
    trace.check(
        &mut f,
        "replacement-player-new-identity",
        0.0,
        &[radio_row(&new_actor, new_serial, true, 0)],
    );

    trace.check(&mut f, "owner-tick-idle-no-duplicate", 0.0, &[]);

    if !case.retire_before_stimulus {
        f.runtime.shutdown_with_bus(f.server.plugin_events());
        assert!(f.runtime.shutdown && f.runtime.greenfield.is_none());
        trace.expected.push("disable".into());
    }
    trace.deliver = false;
    assert!(f.command(1, &[1]));
    assert_eq!(f.state(new_serial), (false, 0, 100));
    trace.check(
        &mut f,
        "post-stop-native-only",
        0.0,
        &[radio_row(&new_actor, new_serial, false, 0)],
    );
    assert!(f.server.plugin_events().unsubscribe(watch));
    let typed = trace
        .expected
        .iter()
        .filter(|row| row.starts_with("typed;"))
        .count();
    assert_eq!(trace.native_total, 9);
    assert_eq!(typed, if case.deliver { 8 } else { 0 });
    println!(
        "RADIO_TOGGLED_632_PASS case={} native={} managed={typed}",
        case.name, trace.native_total
    );
}
