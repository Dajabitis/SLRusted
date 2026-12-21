//! Installed Named/Greenfield witness for #66 JailbirdAttacked and #67 JailbirdExploded.
//! Actual stock Session Jailbird commands, hitreg, charge timeout, broken-charge
//! explosion, reload/retire, reconnect and post-stop controls; no event injection.
use super::*;
use mirror_proto::{NetworkReader, NetworkWriter, message_id, unpack};
use sl_config::slforge::ManagedBackend;
use sl_game::firearms::write_autosync;
use sl_game::fpc::SyncData;
use sl_game::jailbird::{JailbirdTemplate, msg, wear};
use sl_game::waypoints::{RelativePosition, Waypoints};
use sl_plugin_api::{JailbirdAttacked, JailbirdExploded};
use std::collections::BTreeMap;

const WITNESS: &str = "witness.local.jailbird-named";
const ATTACKER: ConnectionId = 1;
const VICTIM: ConnectionId = 2;
const OPS: [&str; 2] = ["jailbird_attacked", "jailbird_exploded"];
/// Keeps repeated non-lethal charge swings and the real HE blast alive in this fixture.
const HARNESS_HP: f32 = 10_000.0;
// Default PB1 HE Burned duration is 15 s. Let the actual effect expire before the next
// bare-template damage check; a 4.1 s broken-item removal is not that cooldown.
const BLAST_RECOVERY_SECONDS: f64 = 16.0;

fn lifecycle_row(kind: &str, case: &str) -> String {
    let entry = match case {
        "active" | "green" | "green-off" => "JailbirdActiveProbe",
        "idle" | "green-idle" => "JailbirdIdleProbe",
        _ => panic!("no managed generation in scope {case}"),
    };
    format!("{kind};{WITNESS};{entry}")
}

fn path(key: &str) -> PathBuf {
    std::env::var_os(key)
        .map(PathBuf::from)
        .unwrap_or_else(|| panic!("missing {key}"))
}

fn attacked_row(actor: &str, serial: u16, charged: bool, hit_player: bool, damage: f32) -> String {
    format!(
        "66;{actor};{serial};{};{};{:08x}",
        u8::from(charged),
        u8::from(hit_player),
        damage.to_bits()
    )
}

fn exploded_row(actor: &str, serial: u16) -> String {
    format!("67;{actor};{serial}")
}

/// `AttackPerformed` claim: identity quaternion looks along +Z, no target hints.
fn attack_packet() -> Vec<u8> {
    let mut w = NetworkWriter::new();
    w.write_u8(msg::ATTACK_PERFORMED);
    RelativePosition::NONE.write(&mut w);
    for component in [0.0_f32, 0.0, 0.0, 1.0] {
        w.write_f32(component);
    }
    w.write_u8(0);
    w.into_bytes()
}

struct Fixture {
    runtime: Option<Runtime>,
    session: Session,
    world: World,
    server: MirrorServer,
    players: Players,
    doors: Doors,
    ready: [(ConnectionId, String); 2],
    now: f64,
    case: String,
    delivers: bool,
    log: PathBuf,
    expected_managed: Vec<String>,
    native: Arc<Mutex<Vec<String>>>,
    total_costs: BTreeMap<String, u64>,
    native_count: u64,
    typed_count: u64,
    template: JailbirdTemplate,
    camera_height: f32,
    hold: f64,
}

impl Fixture {
    fn new() -> Self {
        let case = std::env::var("SLFORGE_JAILBIRD_CASE").expect("explicit stock item case");
        let (backend, delivers, install_active, requested) = match case.as_str() {
            "active" => (ManagedBackend::Named, true, true, false),
            "idle" => (ManagedBackend::Named, false, false, false),
            "off" => (ManagedBackend::Named, false, false, false),
            "green" => (ManagedBackend::Greenfield, true, true, true),
            "green-idle" => (ManagedBackend::Greenfield, false, false, true),
            "green-off" => (ManagedBackend::Greenfield, false, true, false),
            _ => panic!("unknown Jailbird case {case}"),
        };
        assert_eq!(
            std::env::var_os("SLFORGE_PRIVATE_STOCK_ITEM_POST").as_deref(),
            requested.then_some(std::ffi::OsStr::new("1")),
            "only live enabled Greenfield may request full 616",
        );
        let off = case == "off"; // retained independent native-only Named reference
        let log = path("SLFORGE_JAILBIRD_LOG");
        assert!(
            log.is_absolute() && log.parent().unwrap().is_dir() && !log.exists(),
            "SLFORGE_JAILBIRD_LOG must be a fresh absolute trace path"
        );
        let data = path("SLRUSTED_TEST_DATA");
        assert!(data.is_absolute() && data.is_dir());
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
        let spawnpoints = RoleSpawnpoints::new(&roles, &facility, &mut rand::thread_rng());
        let attacker_stats = spawnpoints
            .stats(i32::from(role::CLASS_D))
            .expect("stock CLASS-D stats");
        let victim_stats = spawnpoints
            .stats(i32::from(role::SCIENTIST))
            .expect("stock scientist stats");
        let camera_height = attacker_stats.camera_height();
        assert!(camera_height > 0.0 && victim_stats.camera_height() > 0.0);

        let items =
            ItemData::parse(&std::fs::read_to_string(data.join("world/items.json")).unwrap())
                .unwrap();
        let mut world = World::new();
        let mut server = MirrorServer::new(Default::default());
        let factory =
            PlayerFactory::new(schema.clone(), &templates, PlayerConfig::default(), 0).unwrap();
        let mut players = Players::new(factory, "offline".into());
        players.spawn_host(&mut world, &mut server, 0.0).unwrap();
        let mut session = Session::new(
            sl_game::session::SessionConfig {
                // Both peers are ready. Keep normal round assignment out of the
                // deliberately long two-player scenario, without changing either role.
                lobby_waiting_time: 300,
                ..Default::default()
            },
            schema.clone(),
            spawnpoints,
            Waypoints::from_net_ids(vec![(100, [0.0, 0.0, 0.0])]),
            None,
            20,
        );
        session.set_rooms(sl_game::zones::Rooms::new(&facility));
        session.set_inventories(Inventories::new(items));
        // `jailbird_explode` gates #67 on the loaded PB1 HE blast configuration.
        assert!(
            session.set_grenade_templates(&templates) >= 2,
            "stock HE grenade config required for JailbirdExploded"
        );
        let template = session
            .inventories()
            .unwrap()
            .jailbirds
            .template
            .clone()
            .expect("PB1 Jailbird template");
        assert!(template.hitreg_offset > 0.0 && template.hitreg_radius > 0.0);
        assert!(template.melee_damage > 0.0 && template.charge_damage > 0.0);
        assert!(template.melee_cooldown > 0.2 && template.charge_duration > 0.0);
        assert!(template.broken_remove_time > 0.0);
        let hold = f64::from(template.charge_ready_time);
        assert!(hold > 0.0);
        assert!(
            hold - 0.4 <= f64::from(template.charge_autoengage_time)
                && hold + 0.4 >= f64::from(template.charge_duration),
            "PB1 chargeReadyTime must satisfy ServerChargeTolerance"
        );

        let runtime = if off {
            None
        } else {
            let root = path("SLFORGE_PUBLIC_API_FIXTURE")
                .canonicalize()
                .expect("fixture root");
            let scope = ManagedScope {
                plugins: root.join("plugins"),
                dependencies: vec![],
                configs: root.join("configs"),
                data: root.join("data"),
                embedded_root: None,
            };
            let settings = SlForgeSettings {
                managed_backend: backend,
                enabled: true,
                mode: Default::default(),
                host: path("SLFORGE_GAMEPLAY_HOST")
                    .canonicalize()
                    .expect("managed host"),
                nethost: path("SLFORGE_NETHOST").canonicalize().expect("nethost"),
                plugins: scope.plugins.clone(),
            };
            let manifest_path = scope.plugins.join(WITNESS).join("plugin.json");
            let manifest: serde_json::Value = serde_json::from_slice(
                &std::fs::read(&manifest_path).expect("installed witness manifest"),
            )
            .unwrap();
            assert_eq!(manifest["id"].as_str(), Some(WITNESS));
            assert_eq!(manifest["apiVersion"].as_u64(), Some(2));
            assert_eq!(
                manifest["entryAssembly"].as_str(),
                Some("JailbirdNamedWitness.dll")
            );
            assert_eq!(
                manifest["entryType"].as_str(),
                Some(if install_active {
                    "JailbirdActiveProbe"
                } else {
                    "JailbirdIdleProbe"
                })
            );
            let assembly = manifest_path.parent().unwrap().join("JailbirdNamedWitness.dll");
            assert!(assembly.is_file(), "missing exact staged SDK2 witness");
            let runtime = Runtime::start(&settings, vec![scope], &mut server)
                .expect("exact requested SDK2 runtime");
            assert_eq!(runtime.host.is_some(), backend == ManagedBackend::Named);
            assert_eq!(runtime.greenfield.is_some(), backend == ManagedBackend::Greenfield);
            Some(runtime)
        };

        let mut expected_managed = Vec::new();
        if off {
            assert!(!log.exists(), "off case must not create a witness trace");
        } else {
            let initial = std::fs::read_to_string(&log).expect("witness enable line");
            let enable = lifecycle_row("enable", &case);
            assert_eq!(initial.lines().collect::<Vec<_>>(), [enable.as_str()]);
            expected_managed.push(enable);
        }
        Self {
            runtime,
            session,
            world,
            server,
            players,
            doors: Doors::new(schema),
            ready: [
                (ATTACKER, "ID_Offline_1".to_owned()),
                (VICTIM, "ID_Offline_2".to_owned()),
            ],
            now: 0.5,
            case,
            delivers,
            log,
            expected_managed,
            native: Arc::new(Mutex::new(Vec::new())),
            total_costs: BTreeMap::new(),
            native_count: 0,
            typed_count: 0,
            template,
            camera_height,
            hold,
        }
    }

    fn health(&self, conn: ConnectionId) -> f32 {
        self.session.health(conn).expect("live health stat").health
    }

    fn actor(&self, conn: ConnectionId) -> String {
        let handle = self.players.get(conn).expect("live player handle");
        let incarnation = self.session.plugin_player_incarnation(conn);
        assert!(handle.net_id > 0 && incarnation > 0);
        format!(
            "{conn};{};{};{incarnation}",
            handle.net_id, handle.player_id
        )
    }

    fn assert_managed(&self) {
        if self.case == "off" {
            assert!(!self.log.exists(), "off case wrote a managed trace");
            return;
        }
        let actual = std::fs::read_to_string(&self.log).expect("actual C# witness trace");
        assert_eq!(
            actual.lines().collect::<Vec<_>>(),
            self.expected_managed
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>()
        );
    }

    fn assert_phase(&mut self, phase: &str, expected: &[String]) {
        let got = std::mem::take(&mut *self.native.lock().unwrap());
        assert_eq!(
            got.as_slice(),
            expected,
            "{phase}: exact native Jailbird facts and order"
        );
        self.native_count += got.len() as u64;
        let mut wanted = BTreeMap::new();
        if self.delivers {
            self.typed_count += got.len() as u64;
            for row in &got {
                let op = match row.split(';').next().unwrap() {
                    "66" => OPS[0],
                    "67" => OPS[1],
                    other => panic!("{phase}: unexpected native route {other}"),
                };
                *wanted.entry(op.to_owned()).or_insert(0_u64) += 1;
                self.expected_managed.push(format!("typed;{row}"));
            }
        }
        self.assert_managed();
        let mut observed = BTreeMap::new();
        if let Some(runtime) = self.runtime.as_mut() {
            for row in runtime.take_cost_snapshot() {
                if !OPS.contains(&row.operation.as_str()) {
                    continue;
                }
                assert_eq!(row.plugin_id, WITNESS, "{phase}: owner id");
                assert_eq!(
                    (row.rejections, row.dropped_records),
                    (0, 0),
                    "{phase}: lost callback cost"
                );
                assert!(
                    observed.insert(row.operation.clone(), row.calls).is_none(),
                    "{phase}: duplicate cost row"
                );
                *self.total_costs.entry(row.operation).or_default() += row.calls;
            }
        }
        assert_eq!(observed, wanted, "{phase}: exact per-operation owner cost");
        println!("JAILBIRD_NAMED_PHASE {phase}");
        for row in got {
            println!("JAILBIRD_NAMED_NATIVE {row}");
        }
    }

    fn step(&mut self, dt: f64, phase: &str, expected: &[String]) {
        self.now += dt;
        self.session.update(
            &self.players,
            &mut self.world,
            &mut self.server,
            &self.ready,
            self.now,
        );
        assert!(
            !self.session.round_started(),
            "{phase}: auto-round changed roles"
        );
        self.assert_phase(phase, expected);
        self.session.update(
            &self.players,
            &mut self.world,
            &mut self.server,
            &self.ready,
            self.now,
        );
        assert!(
            !self.session.round_started(),
            "{phase}: redrain changed roles"
        );
        self.assert_phase(&format!("{phase}:redrain"), &[]);
    }

    fn assert_blast(&mut self, phase: &str, before: f32) {
        assert!(
            self.session.role(VICTIM).is_some_and(|r| r.is_alive()),
            "{phase}: victim"
        );
        assert!(
            self.session.role(ATTACKER).is_some_and(|r| r.is_alive()),
            "{phase}: attacker"
        );
        let delta = before - self.health(VICTIM);
        assert!(
            delta > self.template.charge_damage,
            "{phase}: charge without committed blast ({delta})"
        );
        assert!(
            self.session.effect_intensity(VICTIM, "Burned") > 0,
            "{phase}: no stock HE Burned"
        );
        let origin = self.session.role(ATTACKER).unwrap().position;
        let waypoints = Waypoints::from_net_ids(vec![(100, [0.0, 0.0, 0.0])]);
        self.server.flush(self.now);
        let mut recipients = Vec::new();
        while let Some(tx) = self.server.poll_transmit() {
            for packet in unbatch(&tx.data).expect("Mirror batch").1 {
                let (id, body) = unpack(packet).expect("Mirror message");
                if id != message_id(sl_game::grenades::EXPLOSION) {
                    continue;
                }
                let mut reader = NetworkReader::new(body);
                assert_eq!(reader.read_u8().expect("HE item"), item::GRENADE_HE as u8);
                let relative = RelativePosition::read(&mut reader).expect("blast position");
                let observed = waypoints.world(&relative);
                assert!(
                    origin
                        .into_iter()
                        .zip(observed)
                        .all(|(a, b)| (a - b).abs() < 0.01),
                    "{phase}: blast position"
                );
                assert_eq!(reader.remaining(), 0, "{phase}: trailing blast bytes");
                assert_eq!(tx.channel, sl_net::server::RELIABLE);
                recipients.push(tx.conn);
            }
        }
        recipients.sort_unstable();
        assert_eq!(
            recipients,
            [ATTACKER, VICTIM],
            "{phase}: blast egress recipients"
        );
        println!(
            "JAILBIRD_STOCK_BLAST phase={phase} recipients={recipients:?} damage_bits={:08x}",
            delta.to_bits()
        );
    }

    fn assert_damage(&self, phase: &str, before: f32, expected: f32) {
        let after = self.health(VICTIM);
        assert!(after > 0.0, "{phase}: victim died under harness HP");
        assert_eq!(
            (before - after).to_bits(),
            expected.to_bits(),
            "{phase}: exact committed health delta"
        );
    }

    fn connect_at(&mut self, conn: ConnectionId) -> sl_plugin_api::PlayerJoined {
        self.server.on_connected(conn, self.now);
        let handle = self
            .players
            .on_add_player(&mut self.world, &mut self.server, conn, self.now)
            .unwrap()
            .expect("new player");
        self.session.on_player_added(conn);
        if let Some(runtime) = self.runtime.as_mut() {
            runtime.note_player_added(conn);
        }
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

    fn disconnect(&mut self, conn: ConnectionId) {
        let Some(handle) = self.players.get(conn) else {
            return;
        };
        let net_id = handle.net_id;
        self.session.on_disconnected(conn, Some(net_id));
        self.players
            .on_disconnected(&mut self.world, &mut self.server, conn, self.now);
        self.server.on_disconnected(conn);
        if let Some(runtime) = self.runtime.as_mut() {
            runtime.note_player_removed(conn);
        }
    }

    fn assign_role(&mut self, conn: ConnectionId, id: i8) {
        self.session.set_role(
            conn,
            id,
            &self.players,
            &mut self.world,
            &mut self.server,
            self.now,
            &mut rand::thread_rng(),
        );
        assert_eq!(self.session.role(conn).map(|r| r.role), Some(id));
    }

    fn set_hp(&mut self, conn: ConnectionId, hp: f32) {
        assert!(
            self.session
                .set_max_health(conn, hp, &self.players, &mut self.server, self.now,)
        );
        assert!(
            self.session
                .set_health(conn, hp, &self.players, &mut self.server, self.now,)
        );
        let stat = self.session.health(conn).expect("live health stat");
        assert_eq!((stat.health, stat.max_health), (hp, hp));
    }

    fn place(&mut self, conn: ConnectionId, position: [f32; 3], heading: u16) {
        assert!(
            self.session
                .teleport(conn, position, &mut self.server, self.now),
            "stock ServerOverridePosition accepted"
        );
        assert_eq!(self.session.role(conn).unwrap().position, position);
        // Rotation-only client sync: no position claim is stored in the motor.
        let frame = SyncData {
            movement_state: 1,
            position: None,
            rotation: Some((heading, 32768)),
            custom: false,
        };
        let mut w = NetworkWriter::new();
        frame.write(&mut w);
        assert!(
            self.session.on_fpc_from_client(conn, w.as_bytes()),
            "FPC rotation frame accepted"
        );
        let state = self.session.fpc_state(conn).expect("live FPC state");
        assert_eq!((state.rot_h, state.rot_v), (heading, 32768));
    }

    fn give_jailbird(&mut self) -> u16 {
        let inv = self.session.inventories_mut().unwrap();
        let serial = inv
            .give(
                ATTACKER,
                item::JAILBIRD,
                1,
                &self.players,
                &mut self.world,
                &mut self.server,
                self.now,
            )
            .expect("give Jailbird");
        let selected = inv.select_serial(ATTACKER, serial, &self.players, &mut self.world);
        assert_eq!(selected, Some((serial, item::JAILBIRD)));
        assert_eq!(
            self.session.inventories().unwrap().current(ATTACKER),
            Some((serial, item::JAILBIRD))
        );
        serial
    }

    fn autosync(&mut self, conn: ConnectionId, serial: u16, data: &[u8]) {
        let mut w = NetworkWriter::new();
        write_autosync(&mut w, serial, item::JAILBIRD, data);
        assert!(
            self.session.on_autosync(conn, w.as_bytes(), self.now),
            "stock autosync command accepted"
        );
        assert!(
            self.native.lock().unwrap().is_empty(),
            "native callback crossed before owner update"
        );
    }

    fn start_charge(&mut self, serial: u16, label: &str, expected_charges: i32) {
        self.autosync(ATTACKER, serial, &[msg::CHARGE_LOAD_TRIGGERED]);
        // A duplicate load while a load is already pending is ignored (no extra state).
        self.autosync(ATTACKER, serial, &[msg::CHARGE_LOAD_TRIGGERED]);
        self.step(0.0, &format!("{label}-load"), &[]);
        assert!(
            !self
                .session
                .inventories()
                .unwrap()
                .jailbirds
                .allow_holster(serial),
            "{label}: holding a charge load"
        );
        let hold = self.hold;
        self.step(hold, &format!("{label}-hold"), &[]);
        self.autosync(ATTACKER, serial, &[msg::CHARGE_STARTED]);
        self.step(0.0, &format!("{label}-start"), &[]);
        let inv = self.session.inventories().unwrap();
        let inst = inv.jailbirds.get(serial).expect("live Jailbird instance");
        assert!(inst.charging && inst.equipped, "{label}: charging");
        assert_eq!(
            inst.total_charges, expected_charges,
            "{label}: charge count incremented on start"
        );
        assert!(
            inv.jailbirds.movement_override(serial),
            "{label}: charge movement override"
        );
    }

    fn host(&mut self, command: &str) {
        let Some(runtime) = self.runtime.as_mut() else {
            return;
        };
        assert!(runtime.command_with_game_api(
            command,
            &mut self.session,
            &mut self.world,
            &mut self.doors,
            &mut self.server,
            &self.players,
            self.now,
        ));
        for _ in 0..32 {
            if !runtime.has_pending_work() {
                return;
            }
            assert!(runtime.command_with_game_api(
                "slforge drain",
                &mut self.session,
                &mut self.world,
                &mut self.doors,
                &mut self.server,
                &self.players,
                self.now,
            ));
        }
        panic!("managed queue did not converge");
    }

    fn shutdown(&mut self) {
        if let Some(runtime) = self.runtime.as_mut() {
            runtime.shutdown_with_bus(self.server.plugin_events());
            assert!(
                runtime.shutdown && runtime.host.is_none() && runtime.greenfield.is_none(),
                "exact managed retirement"
            );
        }
        if self.case != "off" {
            self.expected_managed
                .push(lifecycle_row("disable", &self.case));
            self.assert_managed();
        }
        self.delivers = false;
    }
}

#[test]
#[ignore = "requires pinned PB1 and exact Named/Greenfield SDK2 Jailbird witness; no sockets"]
fn installed_named_jailbird_delivers_attacks_and_broken_charge_explosion() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let mut f = Fixture::new();
    let case = f.case.clone();
    let _joined_attacker = f.connect_at(ATTACKER);
    let _joined_victim = f.connect_at(VICTIM);
    f.assign_role(ATTACKER, role::CLASS_D);
    f.assign_role(VICTIM, role::SCIENTIST);
    assert!(f.server.is_ready(ATTACKER) && f.server.is_ready(VICTIM));
    f.set_hp(ATTACKER, HARNESS_HP);
    f.set_hp(VICTIM, HARNESS_HP);
    f.place(ATTACKER, [0.0, 0.0, 0.0], 0);
    let template = f.template.clone();
    let hit_point = [0.0, f.camera_height, template.hitreg_offset];
    let miss_point = [0.0, f.camera_height, template.hitreg_offset + 10.0];
    f.place(VICTIM, hit_point, 0);
    let serial = f.give_jailbird();
    let actor = f.actor(ATTACKER);

    let native = f.native.clone();
    let sub_attacked = f
        .server
        .plugin_events()
        .subscribe::<JailbirdAttacked>(move |value| {
            let row = format!(
                "66;{};{};{};{};{};{};{};{:08x}",
                value.connection_id,
                value.net_id,
                value.player_id,
                value.player_incarnation,
                value.serial,
                u8::from(value.charged),
                u8::from(value.hit_player),
                value.damage.to_bits()
            );
            native.lock().unwrap().push(row);
        })
        .unwrap();
    let native = f.native.clone();
    let sub_exploded = f
        .server
        .plugin_events()
        .subscribe::<JailbirdExploded>(move |value| {
            native.lock().unwrap().push(format!(
                "67;{};{};{};{};{}",
                value.connection_id,
                value.net_id,
                value.player_id,
                value.player_incarnation,
                value.serial
            ));
        })
        .unwrap();

    f.step(0.0, "baseline-equipped", &[]);

    // Ordinary melee swing: trigger echo only, then one committed hit.
    f.autosync(ATTACKER, serial, &[msg::ATTACK_TRIGGERED]);
    f.step(0.0, "melee-trigger-no-swing", &[]);
    let packet = attack_packet();
    f.autosync(ATTACKER, serial, &packet);
    let before = f.health(VICTIM);
    f.step(
        0.0,
        "melee-hit",
        &[attacked_row(
            &actor,
            serial,
            false,
            true,
            template.melee_damage,
        )],
    );
    f.assert_damage("melee-hit", before, template.melee_damage);
    let after_hit = f.health(VICTIM);
    {
        let inv = f.session.inventories().unwrap();
        let inst = inv.jailbirds.get(serial).expect("Jailbird instance");
        assert_eq!(inst.total_charges, 0);
        assert_eq!(
            inst.total_damage_dealt.to_bits(),
            template.melee_damage.to_bits()
        );
        assert_eq!(
            inst.wear_state,
            template.wear_for(inst.total_damage_dealt, 0)
        );
        assert!(!inv.jailbirds.movement_override(serial));
    }
    // Duplicate/cooldown controls: no second event and no extra damage.
    f.autosync(ATTACKER, serial, &packet);
    f.step(0.0, "melee-duplicate-performed-ignored", &[]);
    f.autosync(ATTACKER, serial, &[msg::ATTACK_TRIGGERED]);
    f.step(0.0, "melee-duplicate-trigger-in-cooldown-ignored", &[]);
    f.autosync(ATTACKER, serial, &packet);
    f.step(0.0, "melee-performed-after-rejected-trigger-ignored", &[]);
    assert_eq!(f.health(VICTIM), after_hit);

    // Ordinary melee miss still resolves as one event with hit=false, damage=0.
    f.step(
        f64::from(template.melee_cooldown) + 0.1,
        "melee-cooldown-wait",
        &[],
    );
    f.place(VICTIM, miss_point, 0);
    f.autosync(ATTACKER, serial, &[msg::ATTACK_TRIGGERED]);
    f.step(0.0, "melee-miss-trigger-no-swing", &[]);
    f.autosync(ATTACKER, serial, &packet);
    let before_miss = f.health(VICTIM);
    f.step(
        0.0,
        "melee-miss",
        &[attacked_row(&actor, serial, false, false, 0.0)],
    );
    assert_eq!(f.health(VICTIM), before_miss);
    f.autosync(ATTACKER, serial, &packet);
    f.step(0.0, "melee-miss-duplicate-performed-ignored", &[]);
    assert_eq!(f.health(VICTIM), before_miss);
    f.place(VICTIM, hit_point, 0);
    f.step(0.0, "victim-returned", &[]);

    // Charge 1: claimed hit, delivered twice before the owner update -> one event.
    f.start_charge(serial, "charge1", 1);
    f.autosync(ATTACKER, serial, &packet);
    f.autosync(ATTACKER, serial, &packet);
    let before = f.health(VICTIM);
    f.step(
        0.0,
        "charge1-claimed-hit",
        &[attacked_row(
            &actor,
            serial,
            true,
            true,
            template.charge_damage,
        )],
    );
    f.assert_damage("charge1-claimed-hit", before, template.charge_damage);
    assert!(f.session.effect_intensity(VICTIM, "Flashed") > 0);
    assert!(f.session.effect_intensity(VICTIM, "Concussed") > 0);
    {
        let inv = f.session.inventories().unwrap();
        let inst = inv.jailbirds.get(serial).unwrap();
        assert_eq!(inst.total_charges, 1);
        assert!(!inst.charging);
        assert_eq!(
            inst.total_damage_dealt.to_bits(),
            template.melee_damage.to_bits()
        );
        assert_eq!(
            inst.wear_state,
            template.wear_for(inst.total_damage_dealt, 1)
        );
        assert!(!inv.jailbirds.movement_override(serial));
    }
    f.autosync(ATTACKER, serial, &packet);
    f.step(0.0, "charge1-duplicate-performed-ignored", &[]);

    // Charge 2: no client AttackPerformed; stock UpdateCharging timeout swings.
    f.start_charge(serial, "charge2", 2);
    let before = f.health(VICTIM);
    f.step(
        f64::from(template.charge_duration) + 0.4 + 0.05,
        "charge2-timeout-auto-swing",
        &[attacked_row(
            &actor,
            serial,
            true,
            true,
            template.charge_damage,
        )],
    );
    f.assert_damage("charge2-timeout-auto-swing", before, template.charge_damage);
    assert!(f.session.effect_intensity(VICTIM, "Flashed") > 0);
    assert!(f.session.effect_intensity(VICTIM, "Concussed") > 0);
    {
        let inv = f.session.inventories().unwrap();
        let inst = inv.jailbirds.get(serial).unwrap();
        assert_eq!(inst.total_charges, 2);
        assert!(!inst.charging);
        assert_eq!(
            inst.wear_state,
            template.wear_for(inst.total_damage_dealt, 2)
        );
    }

    // Charges 3 and 4: each resolves one JailbirdAttacked and no explosion.
    for (label, charges) in [("charge3", 3), ("charge4", 4)] {
        f.start_charge(serial, label, charges);
        f.autosync(ATTACKER, serial, &packet);
        let before = f.health(VICTIM);
        f.step(
            0.0,
            &format!("{label}-claimed-hit"),
            &[attacked_row(
                &actor,
                serial,
                true,
                true,
                template.charge_damage,
            )],
        );
        f.assert_damage(
            &format!("{label}-claimed-hit"),
            before,
            template.charge_damage,
        );
        let inv = f.session.inventories().unwrap();
        let inst = inv.jailbirds.get(serial).unwrap();
        assert_eq!(inst.total_charges, charges);
        assert!(!inst.charging);
        assert_eq!(
            inst.wear_state,
            template.wear_for(inst.total_damage_dealt, charges)
        );
    }
    assert!(
        f.session
            .inventories()
            .unwrap()
            .jailbirds
            .get(serial)
            .unwrap()
            .wear_state
            < wear::BROKEN,
        "four charges must not yet be broken"
    );

    // Charge 5: the breaking charge hit pushes #66 then #67 in the same owner drain.
    f.start_charge(serial, "charge5", 5);
    {
        let inv = f.session.inventories().unwrap();
        let inst = inv.jailbirds.get(serial).unwrap();
        assert_eq!(
            inst.wear_state,
            template.wear_for(inst.total_damage_dealt, 4),
            "wear changes only after the breaking hit resolves"
        );
    }
    f.autosync(ATTACKER, serial, &packet);
    f.autosync(ATTACKER, serial, &packet);
    let before = f.health(VICTIM);
    let broken_order = [
        attacked_row(&actor, serial, true, true, template.charge_damage),
        exploded_row(&actor, serial),
    ];
    f.step(0.0, "charge5-broken-hit-explodes", &broken_order);
    let after = f.health(VICTIM);
    f.assert_blast("charge5-broken-hit-explodes", before);
    {
        let inv = f.session.inventories().unwrap();
        let inst = inv.jailbirds.get(serial).unwrap();
        assert_eq!(inst.wear_state, wear::BROKEN);
        assert_eq!(inst.total_charges, 5);
        assert!(!inst.charging);
        assert!(!inv.jailbirds.movement_override(serial));
        assert_eq!(inv.current(ATTACKER), Some((serial, item::JAILBIRD)));
    }

    // A broken Jailbird rejects every command, including duplicate claims.
    for data in [
        &[msg::ATTACK_TRIGGERED][..],
        &[msg::CHARGE_LOAD_TRIGGERED][..],
        &[msg::CHARGE_STARTED][..],
    ] {
        f.autosync(ATTACKER, serial, data);
    }
    f.autosync(ATTACKER, serial, &packet);
    f.step(0.0, "broken-commands-ignored", &[]);
    assert_eq!(f.health(VICTIM), after);

    // The broken item stays equipped for _brokenRemoveTime and then removes itself.
    let half_remove = f64::from(template.broken_remove_time) * 0.5;
    f.step(half_remove, "broken-still-equipped", &[]);
    assert!(
        f.session
            .inventories()
            .unwrap()
            .jailbirds
            .get(serial)
            .is_some()
    );
    f.step(
        f64::from(template.broken_remove_time) * 0.5 + 0.1,
        "broken-removed",
        &[],
    );
    {
        let inv = f.session.inventories().unwrap();
        assert!(inv.jailbirds.get(serial).is_none());
        assert!(inv.items(ATTACKER).iter().all(|(s, _)| *s != serial));
        assert_ne!(inv.current(ATTACKER), Some((serial, item::JAILBIRD)));
    }

    // Do not mistake the real blast's 25% Burned damage modifier for a route payload
    // change in the subsequent bare-template checks. Let stock owner updates expire it.
    f.step(BLAST_RECOVERY_SECONDS, "stock-he-burn-expired", &[]);
    assert_eq!(f.session.effect_intensity(VICTIM, "Burned"), 0);

    // Preserve the Named reference reload. Greenfield's separate package reload is
    // not inferred here; the same stock trajectory and post-Stop checks still run.
    if matches!(case.as_str(), "active" | "idle") {
        f.host(&format!("slforge reload {WITNESS}"));
        f.expected_managed.push(lifecycle_row("disable", &case));
        f.expected_managed.push(lifecycle_row("enable", &case));
        f.assert_phase("reload-generation", &[]);
    }
    let serial2 = f.give_jailbird();
    f.autosync(ATTACKER, serial2, &[msg::ATTACK_TRIGGERED]);
    f.step(0.0, "second-item-trigger-no-swing", &[]);
    f.autosync(ATTACKER, serial2, &packet);
    let before = f.health(VICTIM);
    f.step(
        0.0,
        "second-item-hit",
        &[attacked_row(
            &actor,
            serial2,
            false,
            true,
            template.melee_damage,
        )],
    );
    f.assert_damage("second-item-hit", before, template.melee_damage);

    // Reconnect allocates a fresh incarnation; the next event must carry it.
    let old_incarnation = f.session.plugin_player_incarnation(ATTACKER);
    f.disconnect(ATTACKER);
    let _rejoined = f.connect_at(ATTACKER);
    f.assign_role(ATTACKER, role::CLASS_D);
    f.set_hp(ATTACKER, HARNESS_HP);
    f.place(ATTACKER, [0.0, 0.0, 0.0], 0);
    f.step(0.0, "reconnect-baseline", &[]);
    let new_incarnation = f.session.plugin_player_incarnation(ATTACKER);
    assert_ne!(
        new_incarnation, old_incarnation,
        "reconnect must allocate a fresh incarnation"
    );
    let new_actor = f.actor(ATTACKER);
    assert_ne!(new_actor, actor);
    let serial3 = f.give_jailbird();
    assert_ne!(serial3, serial2, "fresh authoritative equipped serial");
    let before_stale = f.health(VICTIM);
    f.autosync(ATTACKER, serial2, &[msg::ATTACK_TRIGGERED]);
    f.autosync(ATTACKER, serial2, &packet);
    f.step(
        0.0,
        "pre-reconnect-serial-with-live-replacement-ignored",
        &[],
    );
    assert_eq!(f.health(VICTIM), before_stale);
    assert_eq!(
        f.session.inventories().unwrap().current(ATTACKER),
        Some((serial3, item::JAILBIRD))
    );

    f.autosync(ATTACKER, serial3, &[msg::ATTACK_TRIGGERED]);
    f.step(0.0, "reconnected-trigger-no-swing", &[]);
    f.autosync(ATTACKER, serial3, &packet);
    let before = f.health(VICTIM);
    f.step(
        0.0,
        "reconnected-fresh-incarnation-hit",
        &[attacked_row(
            &new_actor,
            serial3,
            false,
            true,
            template.melee_damage,
        )],
    );
    f.assert_damage(
        "reconnected-fresh-incarnation-hit",
        before,
        template.melee_damage,
    );

    // Retirement: old generation must receive nothing; native producers still run.
    f.shutdown();
    f.step(
        f64::from(template.melee_cooldown) + 0.1,
        "post-stop-cooldown-wait",
        &[],
    );
    f.autosync(ATTACKER, serial3, &[msg::ATTACK_TRIGGERED]);
    f.step(0.0, "post-stop-trigger-no-swing", &[]);
    f.autosync(ATTACKER, serial3, &packet);
    let before = f.health(VICTIM);
    f.step(
        0.0,
        "post-stop-melee-hit-native-only",
        &[attacked_row(
            &new_actor,
            serial3,
            false,
            true,
            template.melee_damage,
        )],
    );
    f.assert_damage(
        "post-stop-melee-hit-native-only",
        before,
        template.melee_damage,
    );

    for (label, charges) in [
        ("post-stop-charge1", 1),
        ("post-stop-charge2", 2),
        ("post-stop-charge3", 3),
        ("post-stop-charge4", 4),
    ] {
        f.start_charge(serial3, label, charges);
        f.autosync(ATTACKER, serial3, &packet);
        let before = f.health(VICTIM);
        f.step(
            0.0,
            &format!("{label}-native-only"),
            &[attacked_row(
                &new_actor,
                serial3,
                true,
                true,
                template.charge_damage,
            )],
        );
        f.assert_damage(
            &format!("{label}-native-only"),
            before,
            template.charge_damage,
        );
    }
    f.start_charge(serial3, "post-stop-charge5", 5);
    f.autosync(ATTACKER, serial3, &packet);
    let before = f.health(VICTIM);
    let post_stop_order = [
        attacked_row(&new_actor, serial3, true, true, template.charge_damage),
        exploded_row(&new_actor, serial3),
    ];
    f.step(
        0.0,
        "post-stop-broken-hit-explodes-native-only",
        &post_stop_order,
    );
    f.assert_blast("post-stop-broken-hit-explodes-native-only", before);
    f.assert_managed();
    assert!(f.server.plugin_events().unsubscribe(sub_attacked));
    assert!(f.server.plugin_events().unsubscribe(sub_exploded));

    let attacked = f.total_costs.get("jailbird_attacked").copied().unwrap_or(0);
    let exploded = f.total_costs.get("jailbird_exploded").copied().unwrap_or(0);
    assert_eq!(
        f.native_count, 17,
        "exact native fact count across trajectory"
    );
    match f.case.as_str() {
        "active" | "green" => {
            assert_eq!(f.typed_count, 10, "exact active typed delivery count");
            assert_eq!(
                attacked, 9,
                "expected one cost per delivered JailbirdAttacked"
            );
            assert_eq!(
                exploded, 1,
                "expected one cost per delivered JailbirdExploded"
            );
        }
        "idle" | "off" | "green-idle" | "green-off" => {
            assert_eq!(
                f.typed_count, 0,
                "inactive or off pending must deliver nothing"
            );
            assert_eq!((attacked, exploded), (0, 0));
        }
        _ => unreachable!(),
    }
    println!("JAILBIRD_NAMED_COSTS {}", serde_json::json!(f.total_costs));
    println!(
        "JAILBIRD_NAMED_POST_PASS case={} native={} typed={} attacked={} exploded={}",
        f.case, f.native_count, f.typed_count, attacked, exploded
    );
}
