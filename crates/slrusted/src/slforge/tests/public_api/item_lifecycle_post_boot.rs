//! Stock Session boundary: medicine and in-game inventory reloader, no manually emitted facts.
use super::*;
use sl_config::slforge::ManagedBackend;
use sl_game::damage::{Attacker, DamageHandler, Kind};
use sl_game::firearms::{FirearmTemplates, write_autosync};
use std::collections::BTreeMap;
use std::io::Write;

const WITNESS: &str = "witness.local.item-lifecycle-post";
const OPERATIONS: [&str; 6] = ["item_use_started", "item_use_activated", "item_use_cancelled",
    "reload_started", "reload_completed", "reload_cancelled"];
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
    println!("ITEM_POST_OLD_REFUSED_AND_RETIRED");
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
        f.tick(0.0);
        let rows = std::mem::take(&mut *self.native.lock().unwrap());
        assert_eq!(rows.as_slice(), expected, "{label}");
        let mut expected_cost = BTreeMap::new();
        if self.delivers {
            for raw in &rows {
                let operation = match raw.split_once(';').unwrap().0 {
                    "17" => OPERATIONS[0], "18" => OPERATIONS[1], "20" => OPERATIONS[2],
                    "23" => OPERATIONS[3], "24" => OPERATIONS[4], "25" => OPERATIONS[5],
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


fn role_and_hurt(f: &mut Harness, owner: i32) {
    f.session.set_role(owner, role::CLASS_D, &f.players, &mut f.world, &mut f.server,
        f.now, &mut rand::thread_rng());
    f.tick(0.01);
    f.session.deal_damage(owner, DamageHandler {
        attacker: Some(Attacker { net_id: 0, player_id: 0, nickname: "fixture".into(), role: 0, unit_name_id: 0 }),
        damage: 80.0, kind: Kind::Scp { translation: 16 },
    }, None, &f.players, &mut f.world, &mut f.server, f.now);
    assert_eq!(f.session.health(owner).unwrap().health, 20.0);
}

fn equip(f: &mut Harness, owner: i32, kind: i32) -> u16 {
    let inv = f.session.inventories_mut().unwrap();
    let serial = inv.give(owner, kind, 1, &f.players, &mut f.world, &mut f.server, f.now).unwrap();
    inv.select_serial(owner, serial, &f.players, &mut f.world).unwrap();
    assert_eq!(f.session.inventories().unwrap().current(owner), Some((serial, kind)));
    serial
}

fn medicine(f: &mut Harness, owner: i32, serial: u16, start: bool) {
    let mut w = mirror_proto::NetworkWriter::new();
    w.write_u8(u8::from(!start)).write_u16(serial);
    assert!(f.session.on_usable(owner, w.as_bytes(), &mut f.server, f.now));
}

fn reloader(f: &mut Harness, serial: u16, module: u8, action: u8) {
    let mut w = mirror_proto::NetworkWriter::new();
    write_autosync(&mut w, serial, item::GUN_SHOTGUN, &[module, action]);
    assert!(f.session.on_autosync(PLAYER, w.as_bytes(), f.now));
}

fn ammo(f: &Harness, serial: u16) -> (i32, u16, bool) {
    let inv = f.session.inventories().unwrap();
    let firearm = inv.firearms.get(serial).unwrap();
    (firearm.magazine_ammo() + firearm.chambered(), inv.reserve_ammo(PLAYER, item::AMMO_12GAUGE),
     firearm.busy())
}

fn settle(f: &mut Harness, serial: u16, step: &str) {
    for _ in 0..1200 {
        if !ammo(f, serial).2 { return; }
        f.tick(0.02);
    }
    panic!("{step}: stock inventory reload never settled");
}

// STOP reports cancellation immediately; the stock end animation and its
// separate 0.7s input gate still own readiness for the next command.
fn settle_cancelled(f: &mut Harness, serial: u16, expected: (i32, u16), step: &str) {
    let cooldown_end = f.now + 0.75;
    for _ in 0..1200 {
        let (loaded, reserve, busy) = ammo(f, serial);
        assert_eq!((loaded, reserve), expected, "{step}: transfer after STOP");
        if !busy && f.now >= cooldown_end { return; }
        f.tick(0.02);
    }
    panic!("{step}: cancelled end animation never settled");
}

fn actor(f: &Harness, conn: i32) -> String {
    let p = f.players.get(conn).expect("real Session handle");
    let incarnation = f.session.plugin_player_incarnation(conn);
    assert!(p.net_id > 0 && incarnation > 0);
    format!("{conn};{};{};{incarnation}", p.net_id, p.player_id)
}

#[test]
#[ignore = "one process per exact host and pinned stock assets"]
fn installed_stock_item_lifecycle_post_cohort() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let case = std::env::var("SLFORGE_ITEM_LIFECYCLE_CASE").expect("explicit case");
    assert_eq!(std::env::var("SLFORGE_PRIVATE_ITEM_LIFECYCLE_POST").ok().as_deref(),
        matches!(case.as_str(), "green" | "green-idle" | "green-scp914" | "old-requested").then_some("1"));
    assert_eq!(std::env::var("SLFORGE_PRIVATE_SCP914_POST").ok().as_deref(), (case == "green-scp914").then_some("1"));
    let log = path("SLFORGE_ITEM_LIFECYCLE_LOG");
    assert!(log.is_absolute() && log.parent().unwrap().is_dir() && !log.exists());
    if case == "old-requested" { refusal(&log); return; }
    let backend = match case.as_str() {
        "named" => ManagedBackend::Named,
        "green" | "green-idle" | "green-scp914" | "green-off" | "old-off" => ManagedBackend::Greenfield,
        _ => panic!("unknown case: {case}"),
    };
    let costs_path = path("SLFORGE_ITEM_LIFECYCLE_COSTS");
    assert!(costs_path.is_absolute() && costs_path.parent().unwrap().is_dir() && !costs_path.exists());
    let data = path("SLRUSTED_TEST_DATA");
    assert!(data.is_dir());
    let manifest = path("SLFORGE_PUBLIC_API_FIXTURE").join("plugins").join(WITNESS).join("plugin.json");
    let manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(manifest).unwrap()).unwrap();
    assert_eq!(manifest["entryType"].as_str(), Some(if case == "green-idle" {
        "ItemLifecycleIdleWitness"
    } else { "ItemLifecycleWitness" }));
    let (mut f, _) = Harness::with_managed_backend(false, backend);
    assert_eq!(f.runtime.host.is_some(), backend == ManagedBackend::Named);
    assert_eq!(f.runtime.greenfield.is_some(), backend == ManagedBackend::Greenfield);
    let mut trace = Trace { native: NativeTrace::default(), log,
        expected_rows: vec!["enable".into()], total: BTreeMap::new(),
        delivers: matches!(case.as_str(), "named" | "green" | "green-scp914") };
    assert_trace(&trace.log, &trace.expected_rows);
    f.connect();
    role_and_hurt(&mut f, PLAYER);
    let owner = actor(&f, PLAYER);
    let medkit = equip(&mut f, PLAYER, item::MEDKIT);
    let med = |n| format!("{n};{owner};{medkit};{}", item::MEDKIT);
    let _ = f.runtime.take_cost_snapshot();
    macro_rules! watch {
        ($event:ident, $id:literal $(, $extra:ident)?) => {{
            let rows = trace.native.clone();
            f.server.plugin_events().subscribe::<sl_plugin_api::$event>(move |row| {
                let value = format!("{};{};{};{};{};{};{}", $id, row.connection_id, row.net_id,
                    row.player_id, row.player_incarnation, row.serial, row.item_type);
                $(let value = format!("{value};{}", u8::from(row.$extra));)?
                rows.lock().unwrap().push(value);
            }).unwrap()
        }};
    }
    let subscriptions = [
        watch!(ItemUseStarted, 17), watch!(ItemUseActivated, 18), watch!(ItemUseCancelled, 20),
        watch!(ReloadStarted, 23, unloading), watch!(ReloadCompleted, 24, unloading),
        watch!(ReloadCancelled, 25, unloading),
    ];
    println!("ITEM_POST_SERIAL medkit={medkit}");
    medicine(&mut f, PLAYER, medkit.wrapping_add(100), true);
    trace.phase(&mut f, "med-forged", &[]);
    medicine(&mut f, PLAYER, medkit, true);
    assert!(trace.native.lock().unwrap().is_empty(), "use bypassed pending FIFO");
    trace.phase(&mut f, "med-start", &[med(17)]);
    f.tick(1.0);
    medicine(&mut f, PLAYER, medkit, false);
    trace.phase(&mut f, "med-cancel", &[med(20)]);
    f.tick(4.1);
    assert_eq!(f.session.health(PLAYER).unwrap().health, 20.0);
    assert!(f.session.inventory_items(PLAYER).contains(&(medkit, item::MEDKIT)));
    trace.phase(&mut f, "med-cancel-no-effect", &[]);
    medicine(&mut f, PLAYER, medkit, true);
    trace.phase(&mut f, "med-restart", &[med(17)]);
    f.tick(3.0);
    medicine(&mut f, PLAYER, medkit, false);
    trace.phase(&mut f, "med-late-cancel-ignored", &[]);
    f.tick(1.1);
    assert_eq!(f.session.health(PLAYER).unwrap().health, 85.0);
    assert!(!f.session.inventory_items(PLAYER).contains(&(medkit, item::MEDKIT)));
    trace.phase(&mut f, "med-activated-after-effect", &[med(18)]);

    let templates = FirearmTemplates::parse(&std::fs::read_to_string(data.join("world/items.json")).unwrap()).unwrap();
    let module = templates.get(item::GUN_SHOTGUN).expect("stock in-game shotgun").reloader_sync_id();
    let gun = equip(&mut f, PLAYER, item::GUN_SHOTGUN);
    println!("ITEM_POST_SERIAL reload={gun}");
    let reload = |n, unloading: u8| format!("{n};{owner};{gun};{};{unloading}", item::GUN_SHOTGUN);
    // Normal give() is AddReason::AdminCommand; this PB1 prefab is filled by
    // shotgun::State::new_added, not by the test. The donor's stock first draw
    // chambers two and leaves twelve in the tube; an extra reload is not priming.
    for _ in 0..125 { f.tick(0.02); }
    let inv = f.session.inventories().unwrap();
    let drawn = inv.firearms.get(gun).unwrap();
    assert_eq!((drawn.magazine_ammo(), drawn.chambered()), (12, 2),
        "stock AdminCommand grant plus first draw differs from the pinned donor");
    let (loaded, reserve, busy) = ammo(&f, gun);
    assert_eq!((loaded, reserve, busy), (14, 0, false),
        "stock Class-D arm must start with fourteen loaded and no reserve");
    trace.phase(&mut f, "draw-no-reload", &[]);
    reloader(&mut f, gun, module, 1);
    assert!(trace.native.lock().unwrap().is_empty(), "autosync request is not a committed phase");
    trace.phase(&mut f, "unload-start", &[reload(23, 1)]);
    settle(&mut f, gun, "unload");
    let (empty, refunded, busy) = ammo(&f, gun);
    assert_eq!((empty, busy), (0, false));
    assert_eq!(i32::from(refunded) - i32::from(reserve), loaded);
    trace.phase(&mut f, "unload-complete", &[reload(24, 1)]);
    reloader(&mut f, gun, module, 1);
    trace.phase(&mut f, "empty-unload-denied", &[]);
    assert_eq!(ammo(&f, gun), (empty, refunded, false));
    reloader(&mut f, gun, module, 0);
    trace.phase(&mut f, "reload-start", &[reload(23, 0)]);
    f.tick(0.08);
    reloader(&mut f, gun, module, 2);
    trace.phase(&mut f, "reload-cancel", &[reload(25, 0)]);
    let (loaded_at_stop, reserve_at_stop, _) = ammo(&f, gun);
    assert_eq!((loaded_at_stop, reserve_at_stop), (empty, refunded));
    settle_cancelled(&mut f, gun, (empty, refunded), "reload");
    trace.phase(&mut f, "reload-cancel-settled", &[]);
    assert_eq!(ammo(&f, gun), (empty, refunded, false));
    reloader(&mut f, gun, module, 0);
    trace.phase(&mut f, "reload-restart", &[reload(23, 0)]);
    settle(&mut f, gun, "reload");
    let (reloaded, after, busy) = ammo(&f, gun);
    assert!(reloaded > 0 && after < refunded && !busy);
    assert_eq!(reloaded + i32::from(after), i32::from(refunded));
    trace.phase(&mut f, "reload-complete", &[reload(24, 0)]);
    reloader(&mut f, gun, module, 1);
    trace.phase(&mut f, "second-unload-start", &[reload(23, 1)]);
    f.tick(0.08);
    reloader(&mut f, gun, module, 2);
    trace.phase(&mut f, "unload-cancel", &[reload(25, 1)]);
    let (loaded_at_stop, reserve_at_stop, _) = ammo(&f, gun);
    assert_eq!((loaded_at_stop, reserve_at_stop), (reloaded, after));
    settle_cancelled(&mut f, gun, (reloaded, after), "unload");
    trace.phase(&mut f, "unload-cancel-settled", &[]);
    assert_eq!(ammo(&f, gun), (reloaded, after, false));

    let stale = equip(&mut f, PLAYER, item::MEDKIT);
    medicine(&mut f, PLAYER, stale, true);
    assert!(trace.native.lock().unwrap().is_empty(), "accepted use must wait for FIFO");
    let net = f.players.get(PLAYER).unwrap().net_id;
    f.session.on_disconnected(PLAYER, Some(net));
    f.players.on_disconnected(&mut f.world, &mut f.server, PLAYER, f.now);
    trace.phase(&mut f, "departed-before-use-drain", &[]);

    f.runtime.shutdown_with_bus(f.server.plugin_events());
    assert!(f.runtime.shutdown && f.runtime.host.is_none() && f.runtime.greenfield.is_none());
    trace.expected_rows.push("disable".into());
    assert_trace(&trace.log, &trace.expected_rows);
    let replacement = PLAYER + 1;
    f.connect_at(replacement);
    role_and_hurt(&mut f, replacement);
    let new_owner = actor(&f, replacement);
    let medkit = equip(&mut f, replacement, item::MEDKIT);
    medicine(&mut f, replacement, medkit, true);
    f.tick(0.0);
    assert_eq!(std::mem::take(&mut *trace.native.lock().unwrap()), [format!("17;{new_owner};{medkit};{}", item::MEDKIT)]);
    assert_trace(&trace.log, &trace.expected_rows);
    assert!(f.runtime.take_cost_snapshot().is_empty());
    println!("ITEM_POST_STOP_NATIVE_ONLY route=17");
    for id in subscriptions { assert!(f.server.plugin_events().unsubscribe(id)); }

    let rows = trace.total.into_iter().map(|(operation, calls)| serde_json::json!({
        "operation": operation, "calls": calls, "rejections": 0, "dropped_records": 0
    })).collect::<Vec<_>>();
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(costs_path).unwrap();
    write!(file, "{}", serde_json::json!(rows)).unwrap();
    println!("ITEM_POST_INSTALLED case={case}");
}
