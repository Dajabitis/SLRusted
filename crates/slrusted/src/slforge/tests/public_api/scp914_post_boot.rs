//! Installed no-socket parity using actual map-authored controls, recipes and Session FIFO.
use super::*;
use super::scp914_outcome_fixture::{StockStation, install_stock_station};
use sl_config::slforge::ManagedBackend;
use sl_game::scp914::{interact, mode};
use std::collections::BTreeMap;
use std::io::Write;

const WITNESS: &str = "witness.local.scp914-post";
const OPERATIONS: [&str; 3] = ["scp914_knob_changed", "scp914_activated", "scp914_cycle_completed"];
type NativeTrace = Arc<Mutex<Vec<String>>>;

fn path(key: &str) -> PathBuf {
    PathBuf::from(std::env::var_os(key).expect(key))
}

fn assert_trace(log: &Path, rows: &[String]) {
    let log = std::fs::read_to_string(log).expect("actual C# witness trace");
    assert_eq!(log.lines().collect::<Vec<_>>(), rows.iter().map(String::as_str).collect::<Vec<_>>());
}

fn refusal(log: &Path) {
    let root = path("SLFORGE_PUBLIC_API_FIXTURE").canonicalize().unwrap();
    let scope = ManagedScope {
        plugins: root.join("plugins"), dependencies: vec![], configs: root.join("configs"),
        data: root.join("data"), embedded_root: None,
    };
    let settings = SlForgeSettings {
        enabled: true, managed_backend: ManagedBackend::Greenfield, mode: Default::default(),
        host: path("SLFORGE_GAMEPLAY_HOST").canonicalize().unwrap(),
        nethost: path("SLFORGE_NETHOST").canonicalize().unwrap(), plugins: scope.plugins.clone(),
    };
    let mut server = MirrorServer::new(Default::default());
    assert!(Runtime::start(&settings, vec![scope], &mut server).is_none());
    // Host loaders activate before native GetGameEvents negotiation. Refusal must
    // retire that generation and admit zero game callbacks, not promise no OnEnabled.
    assert_trace(log, &["enable".into(), "disable".into()]);
    // Score the specific startup error printed by Runtime, not this marker alone.
    println!("SCP914_POST_OLD_REFUSED_AND_RETIRED");
}

struct Trace {
    native: NativeTrace,
    log: PathBuf,
    expected_rows: Vec<String>,
    total: BTreeMap<String, u64>,
    delivers: bool,
}

impl Trace {
    fn phase(&mut self, f: &mut Harness, label: &str, expected: &[String]) {
        assert!(self.native.lock().unwrap().is_empty(), "{label}: forwarded before owner drain");
        f.tick(0.0);
        let rows = std::mem::take(&mut *self.native.lock().unwrap());
        assert_eq!(rows.as_slice(), expected, "{label}");
        let mut expected_cost = BTreeMap::new();
        if self.delivers {
            for raw in &rows {
                let operation = match raw.split_once(';').unwrap().0 {
                    "64" => OPERATIONS[0], "48" => OPERATIONS[1], "68" => OPERATIONS[2],
                    unknown => panic!("unexpected native route {unknown}"),
                };
                *expected_cost.entry(operation.to_string()).or_insert(0_u64) += 1;
                self.expected_rows.extend(["typed", "virtual"].map(|stage| format!("{stage};{raw}")));
            }
        }
        assert_trace(&self.log, &self.expected_rows);
        let mut observed = BTreeMap::new();
        for row in f.runtime.take_cost_snapshot() {
            if !OPERATIONS.contains(&row.operation.as_str()) { continue; }
            assert_eq!(row.plugin_id, WITNESS, "{label}: wrong generation");
            assert_eq!((row.rejections, row.dropped_records), (0, 0), "{label}: lost callback cost");
            *self.total.entry(row.operation.clone()).or_default() += row.calls;
            assert!(observed.insert(row.operation, row.calls).is_none());
        }
        assert_eq!(observed, expected_cost, "{label}: cost cardinality");
        println!("SCALAR_NATIVE_PHASE {label}");
        for raw in rows { println!("SCALAR_NATIVE {raw}"); }
        f.tick(0.0);
        assert!(self.native.lock().unwrap().is_empty(), "{label}: duplicate on redrain");
        assert_trace(&self.log, &self.expected_rows);
        assert!(!f.runtime.take_cost_snapshot().iter().any(|row| OPERATIONS.contains(&row.operation.as_str())),
                "{label}: duplicate charge on redrain");
    }
}

fn press(f: &mut Harness, station: &StockStation, conn: i32, control: u8) {
    let point = if control == interact::CHANGE_MODE { station.knob } else { station.key };
    assert!(f.session.teleport(conn, point, &mut f.server, f.now));
    assert!(f.session.interact_scp914(conn, station.station_id, control, &f.players,
        &mut f.world, &mut f.server, f.now));
}

fn advance(f: &mut Harness, dt: f64) {
    let frames = (dt * 120.0).ceil() as u32;
    assert!((1..10000).contains(&frames));
    let frame = dt / f64::from(frames);
    for _ in 0..frames {
        f.now += frame;
        f.doors.update(&mut f.world, frame as f32);
        f.session.update_scp914(&f.players, &mut f.world, &mut f.server, &mut f.doors, f.now, frame);
    }
}

fn assert_doors(f: &Harness, station: &StockStation, open: bool) {
    for &id in &station.doors {
        let states = f.doors.target_states(&f.world, id);
        assert!(!states.is_empty() && states.iter().all(|&state| state == open));
    }
}

fn give_role(f: &mut Harness, conn: i32) {
    f.session.set_role(conn, role::CLASS_D, &f.players, &mut f.world, &mut f.server,
        f.now, &mut rand::thread_rng());
}

fn actor(f: &Harness, conn: i32) -> String {
    let p = f.players.get(conn).expect("real Session handle");
    let incarnation = f.session.plugin_player_incarnation(conn);
    assert!(p.net_id > 0 && incarnation > 0);
    format!("{conn};{};{};{incarnation}", p.net_id, p.player_id)
}

#[test]
#[ignore = "one process per exact managed cohort mode, requires pinned products and PB1 data"]
fn installed_stock_scp914_post_cohort() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let case = std::env::var("SLFORGE_SCP914_POST_CASE").expect("explicit test case");
    assert_eq!(std::env::var("SLFORGE_PRIVATE_SCP914_POST").ok().as_deref(),
        matches!(case.as_str(), "green" | "green-arrival" | "green-idle" | "old-requested").then_some("1"));
    assert_eq!(std::env::var("SLFORGE_PRIVATE_PLAYER_ARRIVAL").ok().as_deref(),
        (case == "green-arrival").then_some("1"));
    let log = path("SLFORGE_SCP914_POST_LOG");
    assert!(log.is_absolute() && log.parent().unwrap().is_dir() && !log.exists());
    if case == "old-requested" {
        refusal(&log);
        return;
    }
    let backend = match case.as_str() {
        "named" => ManagedBackend::Named,
        "green" | "green-arrival" | "green-idle" | "green-off" | "old-off" => ManagedBackend::Greenfield,
        _ => panic!("unknown test mode: {case}"),
    };
    let costs_path = path("SLFORGE_SCP914_POST_COSTS");
    assert!(costs_path.is_absolute() && !costs_path.exists()
        && costs_path.parent().unwrap().is_dir());
    assert!(path("SLRUSTED_TEST_DATA").is_dir());
    let manifest = path("SLFORGE_PUBLIC_API_FIXTURE").join("plugins")
        .join(WITNESS).join("plugin.json");
    let manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(manifest).unwrap()).unwrap();
    assert_eq!(manifest["entryType"].as_str(), Some(if case == "green-idle" {
        "Scp914PostIdleWitness"
    } else {
        "Scp914PostWitness"
    }));
    let (mut f, unrelated) = Harness::with_managed_backend_and_mode(false, backend,
        sl_game::session::SessionConfig { scp914_mode: mode::DROPPED, ..Default::default() });
    assert_eq!(f.runtime.host.is_some(), backend == ManagedBackend::Named);
    assert_eq!(f.runtime.greenfield.is_some(), backend == ManagedBackend::Greenfield);
    let mut trace = Trace { native: NativeTrace::default(), log,
        expected_rows: vec!["enable".into()], total: BTreeMap::new(),
        delivers: matches!(case.as_str(), "named" | "green" | "green-arrival") };
    assert_trace(&trace.log, &trace.expected_rows);
    let _ = f.runtime.take_cost_snapshot();
    let original_pos = f.world.get(unrelated).unwrap().position;
    let station = install_stock_station(&mut f, original_pos, &[item::MEDKIT, item::PAINKILLERS]);
    assert!(station.config.door_close_time < station.config.item_upgrade_time);
    assert!(station.config.item_upgrade_time + 0.1 < station.config.door_open_time);
    assert!(station.config.door_open_time < station.config.total_sequence_time);
    let input = f.session.plugin_spawn_pickup(item::MEDKIT, station.pose.intake_position,
        [0., 0., 0., 1.], &mut f.world, &mut f.server, f.now).unwrap();
    f.connect();
    give_role(&mut f, PLAYER);
    let owner = actor(&f, PLAYER);
    macro_rules! watch {
        ($event:ident, $id:literal, $($field:ident),+) => {{
            let rows = trace.native.clone();
            f.server.plugin_events().subscribe::<sl_plugin_api::$event>(move |row| {
                let mut value = format!("{};{};{};{};{}", $id, row.connection_id, row.net_id,
                    row.player_id, row.player_incarnation);
                $( value.push_str(&format!(";{}", row.$field)); )+
                rows.lock().unwrap().push(value);
            }).unwrap()
        }};
    }
    let subscriptions = [
        watch!(Scp914KnobChanged, 64, previous, current),
        watch!(Scp914Activated, 48, setting),
        watch!(Scp914CycleCompleted, 68, setting, mode),
    ];
    press(&mut f, &station, PLAYER, interact::CHANGE_MODE);
    press(&mut f, &station, PLAYER, interact::CHANGE_MODE);
    trace.phase(&mut f, "knob", &[format!("64;{owner};0;1")]);
    advance(&mut f, station.config.knob_change_cooldown + 0.05);
    press(&mut f, &station, PLAYER, interact::ACTIVATE);
    press(&mut f, &station, PLAYER, interact::ACTIVATE);
    trace.phase(&mut f, "accepted-key", &[format!("48;{owner};1")]);
    let before = station.config.item_upgrade_time - 0.05;
    let after = station.config.item_upgrade_time + 0.05;
    let done = station.config.total_sequence_time + 0.25;
    advance(&mut f, before);
    assert!(f.world.get(input).is_some());
    trace.phase(&mut f, "before-upgrade", &[]);
    advance(&mut f, after - before);
    assert!(f.world.get(input).is_none());
    assert_eq!(f.world.get(unrelated).unwrap().position, original_pos);
    let output = f.session.pickup_views(&f.world).into_iter()
        .filter(|v| v.net_id != unrelated).collect::<Vec<_>>();
    assert_eq!(output.len(), 1);
    assert_eq!(output[0].item_type, item::PAINKILLERS);
    assert!(sl_game::geometry::sqr_distance(output[0].position, station.pose.output_position) < 0.01);
    assert_doors(&f, &station, false);
    trace.phase(&mut f, "upgrade-before-reopen", &[format!("68;{owner};1;1")]);
    advance(&mut f, done - after);
    assert_doors(&f, &station, true);
    trace.phase(&mut f, "reopen-no-repeat", &[]);
    press(&mut f, &station, PLAYER, interact::ACTIVATE);
    trace.phase(&mut f, "second-key", &[format!("48;{owner};1")]);
    let net = f.players.get(PLAYER).unwrap().net_id;
    f.session.on_disconnected(PLAYER, Some(net));
    f.players.on_disconnected(&mut f.world, &mut f.server, PLAYER, f.now);
    advance(&mut f, after);
    trace.phase(&mut f, "departed-before-upgrade", &["68;-1;0;0;0;1;1".into()]);
    advance(&mut f, done - after);
    trace.phase(&mut f, "final-no-repeat", &[]);

    f.runtime.shutdown_with_bus(f.server.plugin_events());
    assert!(f.runtime.shutdown && f.runtime.host.is_none() && f.runtime.greenfield.is_none());
    trace.expected_rows.push("disable".into());
    assert_trace(&trace.log, &trace.expected_rows);
    let replacement = PLAYER + 1;
    f.connect_at(replacement);
    give_role(&mut f, replacement);
    let new_owner = actor(&f, replacement);
    assert_ne!(new_owner, owner);
    press(&mut f, &station, replacement, interact::CHANGE_MODE);
    f.tick(0.0);
    assert_eq!(std::mem::take(&mut *trace.native.lock().unwrap()), [format!("64;{new_owner};1;2")]);
    assert_trace(&trace.log, &trace.expected_rows);
    assert!(f.runtime.take_cost_snapshot().is_empty());
    println!("SCP914_POST_STOP_NATIVE_ONLY route=64");
    for id in subscriptions { assert!(f.server.plugin_events().unsubscribe(id)); }

    let rows = trace.total.into_iter().map(|(operation, calls)| serde_json::json!({
        "operation": operation, "calls": calls, "rejections": 0, "dropped_records": 0
    })).collect::<Vec<_>>();
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(costs_path).unwrap();
    write!(file, "{}", serde_json::json!(rows)).unwrap();
    println!("SCP914_POST_INSTALLED case={case} native=5");
}
