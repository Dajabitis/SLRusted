//! Stock fictional game custody facts through actual in-memory Session ownership.
use super::*;
use mirror_proto::NetworkWriter;
use sl_config::slforge::ManagedBackend;
use sl_plugin_api::handcuffs_removed_cause as cause;
use std::collections::BTreeMap;
use std::sync::Mutex;

const WITNESS: &str = "witness.local.handcuff-post";
const FLAG: &str = "SLFORGE_PRIVATE_HANDCUFF_POST";
const OPS: [&str; 2] = ["player_handcuffed", "player_handcuffs_removed"];
const ATTACKER: ConnectionId = 2;

fn path(k: &str) -> PathBuf { std::env::var_os(k).expect(k).into() }

fn check_log(path: &Path, rows: &[String]) {
    let log = std::fs::read_to_string(path).expect("actual witness output");
    assert_eq!(log.lines().collect::<Vec<_>>(), rows.iter().map(String::as_str).collect::<Vec<_>>());
}

fn refused(log: &Path) {
    let p = path("SLFORGE_PUBLIC_API_FIXTURE").canonicalize().unwrap();
    let scope = ManagedScope {
        plugins: p.join("plugins"), dependencies: vec![], configs: p.join("configs"),
        data: p.join("data"), embedded_root: None,
    };
    let settings = SlForgeSettings {
        enabled: true, managed_backend: ManagedBackend::Greenfield, mode: Default::default(),
        host: path("SLFORGE_GAMEPLAY_HOST").canonicalize().unwrap(),
        nethost: path("SLFORGE_NETHOST").canonicalize().unwrap(), plugins: scope.plugins.clone(),
    };
    let mut server = MirrorServer::new(Default::default());
    assert!(Runtime::start(&settings, vec![scope], &mut server).is_none());
    check_log(log, &["enable".into(), "disable".into()]);
    assert!(!RUNTIME_ACTIVE.load(Ordering::Acquire));
    TOKENS.with(|tokens| assert!(tokens.borrow().is_empty()));
    println!("HANDCUFF_POST_OLD_REFUSED_AND_RETIRED");
}

struct Trace {
    native: Arc<Mutex<Vec<String>>>,
    rows: Vec<String>,
    log: PathBuf,
    costs: BTreeMap<String, u64>,
    delivers: bool,
}
impl Trace {
    fn check(&mut self, f: &mut Harness, phase: &str, expected: &[String]) {
        f.tick(0.0);
        let got = std::mem::take(&mut *self.native.lock().unwrap());
        assert_eq!(got.as_slice(), expected, "{phase}: real native changes");
        let mut wanted = BTreeMap::<String, u64>::new();
        if self.delivers {
            for row in &got {
                let op = match row.split(';').next().unwrap() {
                    "51" => OPS[0], "52" => OPS[1], n => panic!("unexpected route {n}"),
                };
                *wanted.entry(op.into()).or_default() += 1;
                self.rows.extend(["typed", "virtual"].map(|stage| format!("{stage};{row}")));
            }
        }
        check_log(&self.log, &self.rows);
        let mut actual = BTreeMap::new();
        for row in f.runtime.take_cost_snapshot() {
            if !OPS.contains(&row.operation.as_str()) { continue; }
            assert_eq!(row.plugin_id, WITNESS);
            assert_eq!((row.rejections, row.dropped_records), (0, 0));
            *self.costs.entry(row.operation.clone()).or_default() += row.calls;
            assert!(actual.insert(row.operation, row.calls).is_none());
        }
        assert_eq!(actual, wanted, "{phase}: real owner costs");
        println!("HANDCUFF_POST_PHASE {phase}");
        for row in got { println!("HANDCUFF_POST_NATIVE {row}"); }
        f.tick(0.0);
        assert!(self.native.lock().unwrap().is_empty(), "{phase}: duplicate on redrain");
        check_log(&self.log, &self.rows);
        assert!(!f.runtime.take_cost_snapshot().iter().any(|c| OPS.contains(&c.operation.as_str())));
    }
}



fn role(f: &mut Harness, owner: ConnectionId, value: i8) {
    f.session.set_role(owner, value, &f.players, &mut f.world, &mut f.server, f.now, &mut rand::thread_rng());
}

fn identity(f: &Harness, conn: ConnectionId) -> String {
    let h = f.players.get(conn).unwrap();
    let inc = f.session.plugin_player_incarnation(conn);
    assert!(inc > 0 && h.net_id > 0);
    format!("{conn};{};{};{inc}", h.net_id, h.player_id)
}

fn request(f: &mut Harness, target: u32, cuff: bool, delay: f64) {
    f.now += delay;
    let mut w = NetworkWriter::new();
    w.write_u32(target).write_u8(u8::from(cuff));
    assert!(f.session.on_disarm(ATTACKER, w.as_bytes(), &f.players, &mut f.server, f.now));
}

fn admin_cuff(f: &mut Harness) {
    assert!(f.session.admin_disarm(PLAYER, &f.players, &mut f.world, &mut f.server, f.now));
    assert!(f.session.is_disarmed(PLAYER));
}

fn admin_release(f: &mut Harness) {
    f.session.admin_release(PLAYER, &f.players, &mut f.server, f.now);
    assert!(!f.session.is_disarmed(PLAYER));
}

#[test]
#[ignore = "one process per explicitly pinned no-socket installed game custody arm"]
fn installed_stock_handcuff_post_cohort() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let case = std::env::var("SLFORGE_HANDCUFF_POST_CASE").expect("explicit case");
    assert_eq!(std::env::var(FLAG).ok().as_deref(),
        matches!(case.as_str(), "green" | "green-idle" | "old-requested").then_some("1"));
    let log = path("SLFORGE_HANDCUFF_POST_LOG");
    assert!(log.is_absolute() && log.parent().unwrap().is_dir() && !log.exists());
    if case == "old-requested" { refused(&log); return; }
    let backend = match case.as_str() {
        "named" => ManagedBackend::Named,
        "green" | "green-off" | "green-idle" | "old-off" => ManagedBackend::Greenfield,
        _ => panic!("unexpected case: {case}"),
    };
    let (mut f, _) = Harness::with_managed_backend(false, backend);
    assert_eq!(f.runtime.host.is_some(), backend == ManagedBackend::Named);
    assert_eq!(f.runtime.greenfield.is_some(), backend == ManagedBackend::Greenfield);
    let mut tr = Trace { native: Default::default(), rows: vec!["enable".into()], log,
        costs: BTreeMap::new(), delivers: matches!(case.as_str(), "named" | "green") };
    check_log(&tr.log, &tr.rows);
    let victim = f.connect();
    let attacker = f.connect_at(ATTACKER);
    assert!(f.server.is_ready(PLAYER) && f.server.is_ready(ATTACKER));
    role(&mut f, PLAYER, role::SCIENTIST);
    role(&mut f, ATTACKER, role::CHAOS_RIFLEMAN);
    f.tick(0.01);
    let point = f.session.role(PLAYER).unwrap().position;
    let far = [point[0] + 100.0, point[1], point[2]];
    assert!(f.session.teleport(ATTACKER, point, &mut f.server, f.now));
    let target = victim.net_id;
    let guard = identity(&f, ATTACKER);
    let subject = identity(&f, PLAYER);
    let null = "-1;0;0;0";
    let cuffed = |v: &str, a: &str| format!("51;{v};{a}");
    let removed = |v: &str, reason: i32| format!("52;{v};{reason}");
    let seen_cuffed = tr.native.clone();
    let seen_removed = tr.native.clone();
    let sub_cuffed = f.server.plugin_events().subscribe::<sl_plugin_api::PlayerHandcuffed>(move |v| {
        seen_cuffed.lock().unwrap().push(format!("51;{};{};{};{};{};{};{};{}", v.connection_id,
            v.net_id, v.player_id, v.player_incarnation, v.attacker_connection_id,
            v.attacker_net_id, v.attacker_player_id, v.attacker_incarnation));
    }).unwrap();
    let sub_removed = f.server.plugin_events().subscribe::<sl_plugin_api::PlayerHandcuffsRemoved>(move |v| {
        seen_removed.lock().unwrap().push(format!("52;{};{};{};{};{}", v.connection_id,
            v.net_id, v.player_id, v.player_incarnation, v.cause));
    }).unwrap();
    assert!(!f.session.on_disarm(ATTACKER, &[1, 2], &f.players, &mut f.server, f.now));
    request(&mut f, target, true, 1.0);
    assert!(!f.session.is_disarmed(PLAYER));
    tr.check(&mut f, "malformed-or-not-held", &[]);

    let gun = f.session.inventories().unwrap().items(ATTACKER).into_iter()
        .find(|(_, id)| *id == item::GUN_AK).expect("stock Chaos item").0;
    f.session.inventories_mut().unwrap().select_serial(ATTACKER, gun, &f.players, &mut f.world).unwrap();
    assert_eq!(f.session.inventories().unwrap().current(ATTACKER), Some((gun, item::GUN_AK)));
    assert!(f.session.teleport(ATTACKER, far, &mut f.server, f.now));
    request(&mut f, target, true, 1.0);
    assert!(!f.session.is_disarmed(PLAYER));
    tr.check(&mut f, "out-of-range", &[]);
    assert!(f.session.teleport(ATTACKER, point, &mut f.server, f.now));
    request(&mut f, target, true, 1.0);
    assert!(f.session.is_disarmed(PLAYER));
    assert!(tr.native.lock().unwrap().is_empty(), "custody callback escaped FIFO");
    tr.check(&mut f, "player-cuffed", &[cuffed(&subject, &guard)]);
    request(&mut f, target, false, 0.1);
    request(&mut f, target, true, 0.9);
    assert!(f.session.is_disarmed(PLAYER));
    tr.check(&mut f, "rate-limited-and-duplicate", &[]);
    request(&mut f, target, false, 1.0);
    assert!(!f.session.is_disarmed(PLAYER));
    tr.check(&mut f, "voluntary-release", &[removed(&subject, cause::VOLUNTARY_RELEASE)]);

    request(&mut f, target, true, 1.0);
    tr.check(&mut f, "cuffed-for-distance-lapse", &[cuffed(&subject, &guard)]);
    assert!(f.session.teleport(ATTACKER, far, &mut f.server, f.now));
    assert!(f.session.is_disarmed(PLAYER), "custody changed before owner update");
    tr.check(&mut f, "custody-lapsed", &[removed(&subject, cause::CUSTODY_LAPSED)]);
    assert!(!f.session.is_disarmed(PLAYER));
    assert!(f.session.teleport(ATTACKER, point, &mut f.server, f.now));
    request(&mut f, target, true, 1.0);
    tr.check(&mut f, "cuffed-before-new-role", &[cuffed(&subject, &guard)]);
    role(&mut f, PLAYER, role::FACILITY_GUARD);
    let changed = identity(&f, PLAYER);
    assert_ne!(changed, subject);
    assert!(!f.session.is_disarmed(PLAYER));
    tr.check(&mut f, "role-changed-current-incarnation", &[removed(&changed, cause::ROLE_CHANGED)]);

    role(&mut f, PLAYER, role::SCIENTIST);
    assert!(f.session.teleport(PLAYER, point, &mut f.server, f.now));
    let subject = identity(&f, PLAYER);
    request(&mut f, target, true, 1.0);
    assert!(f.session.is_disarmed(PLAYER));
    // Same Session/Players/Mirror ownership sequence as ordinary disconnect.
    // The queued start's attacker becomes absent before the common FIFO drain.
    f.session.on_disconnected(ATTACKER, Some(attacker.net_id));
    f.players.on_disconnected(&mut f.world, &mut f.server, ATTACKER, f.now);
    f.server.on_disconnected(ATTACKER);
    f.runtime.note_player_removed(ATTACKER);
    assert!(!f.session.is_disarmed(PLAYER));
    tr.check(&mut f, "owner-left-before-drain", &[cuffed(&subject, null), removed(&subject, cause::OWNER_DISCONNECTED)]);

    admin_cuff(&mut f);
    tr.check(&mut f, "admin-cuffed-actorless", &[cuffed(&subject, null)]);
    admin_cuff(&mut f);
    tr.check(&mut f, "admin-recuff-release-first", &[removed(&subject, cause::ADMIN_RELEASE), cuffed(&subject, null)]);
    admin_release(&mut f);
    tr.check(&mut f, "admin-released", &[removed(&subject, cause::ADMIN_RELEASE)]);
    admin_release(&mut f);
    tr.check(&mut f, "already-released", &[]);

    f.runtime.shutdown_with_bus(f.server.plugin_events());
    assert!(f.runtime.shutdown && f.runtime.host.is_none() && f.runtime.greenfield.is_none());
    tr.rows.push("disable".into());
    tr.delivers = false;
    admin_cuff(&mut f);
    tr.check(&mut f, "post-stop-cuffed", &[cuffed(&subject, null)]);
    admin_release(&mut f);
    tr.check(&mut f, "post-stop-released", &[removed(&subject, cause::ADMIN_RELEASE)]);
    for id in [sub_cuffed, sub_removed] { assert!(f.server.plugin_events().unsubscribe(id)); }
    println!("HANDCUFF_POST_COSTS {}", serde_json::json!(tr.costs));
    println!("HANDCUFF_POST_INSTALLED case={case}");
}
