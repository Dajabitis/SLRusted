//! Stock fictional Intercom state transitions, using only small synthetic fixture bytes.
use super::*;
use mirror_proto::NetworkWriter;
use sl_config::slforge::ManagedBackend;
use sl_game::intercom::State;
use sl_game::session::admin::mute_flag;
use sl_game::voice::Channel;
use std::collections::BTreeMap;
use std::sync::Mutex;

const WITNESS: &str = "witness.local.intercom-post";
const FLAG: &str = "SLFORGE_PRIVATE_INTERCOM_POST";
const OPS: [&str; 2] = ["intercom_usage_started", "intercom_usage_ended"];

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
    println!("INTERCOM_POST_OLD_REFUSED_AND_RETIRED");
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
                    "46" => OPS[0], "47" => OPS[1], n => panic!("unexpected route {n}"),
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
        println!("INTERCOM_POST_PHASE {phase}");
        for row in got { println!("INTERCOM_POST_NATIVE {row}"); }
        f.tick(0.0);
        assert!(self.native.lock().unwrap().is_empty(), "{phase}: duplicate on redrain");
        check_log(&self.log, &self.rows);
        assert!(!f.runtime.take_cost_snapshot().iter().any(|c| OPS.contains(&c.operation.as_str())));
    }
}


fn frame(f: &mut Harness, claimed_id: i32) {
    // Voice is opaque bytes to this stock ingress. Nothing is recorded, played,
    // decoded, or sent outside the in-memory local fixture.
    let mut w = NetworkWriter::new();
    sl_game::fpc::write_player_id(&mut w, claimed_id);
    w.write_u8(Channel::Proximity as u8).write_u16(3).write_bytes(&[1, 2, 3]);
    assert!(f.session.on_voice(PLAYER, w.as_bytes(), &f.players, &mut f.server, f.now, |conn| conn == PLAYER));
}

#[test]
#[ignore = "one process per exact pinned local Intercom witness arm"]
fn installed_stock_intercom_post_cohort() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let case = std::env::var("SLFORGE_INTERCOM_POST_CASE").expect("explicit case");
    assert_eq!(std::env::var(FLAG).ok().as_deref(),
        matches!(case.as_str(), "green" | "green-idle" | "old-requested").then_some("1"));
    let log = path("SLFORGE_INTERCOM_POST_LOG");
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
    let player = f.connect();
    f.session.set_role(PLAYER, role::CLASS_D, &f.players, &mut f.world, &mut f.server, f.now, &mut rand::thread_rng());
    f.tick(0.01);
    let inc = f.session.plugin_player_incarnation(PLAYER);
    assert!(player.net_id > 0 && inc != 0);
    let actor = format!("{PLAYER};{};{};{inc}", player.net_id, player.player_id);
    let assets = sl_proto::Templates::load(&f.schema, &path("SLRUSTED_TEST_DATA").join("world/identities.json")).unwrap();
    let script = "PlayerRoles.Voice.Intercom";
    let template = assets.nested.values().find(|t| t.asset_id == 3124200942 &&
        t.behaviour_index(script).is_some()).expect("pinned PB1 Intercom handler");
    let component = template.behaviour_index(script).unwrap();
    let slot = template.behaviours[component].sync_var_index("_state").unwrap();
    let settings = &template.behaviours[component].settings;
    let wakeup = settings["wakeup_time"].as_f64().unwrap();
    let sustain = settings["sustain_time"].as_f64().unwrap();
    let range = settings["range"].as_f64().unwrap();
    assert_eq!(wakeup, 1.5);
    assert!((sustain - 0.8).abs() < 0.0001 && (range - 5.3).abs() < 0.0001);
    let origin = f.session.role(PLAYER).unwrap().position;
    let net = f.world.spawn(&mut f.server, sl_game::objects::instantiate(template), None, f.now);
    f.session.add_intercom(net, template, origin);
    let state = |f: &Harness, expected: State| {
        assert_eq!(f.session.intercom_state(), expected);
        assert_eq!(f.world.get(net).unwrap().components[component].state().sync_vars.get(slot)[0], expected as u8);
    };
    let speaker = |f: &Harness, using: bool| {
        assert_eq!(f.session.intercom_speaker(), using.then_some(PLAYER));
    };
    let started_rows = tr.native.clone();
    let ended_rows = tr.native.clone();
    let start = f.server.plugin_events().subscribe::<sl_plugin_api::IntercomUsageStarted>(move |v| {
        started_rows.lock().unwrap().push(format!("46;{};{};{};{}",
            v.connection_id, v.net_id, v.player_id, v.player_incarnation));
    }).unwrap();
    let end = f.server.plugin_events().subscribe::<sl_plugin_api::IntercomUsageEnded>(move |_| {
        ended_rows.lock().unwrap().push("47".into());
    }).unwrap();
    f.tick(0.01);
    state(&f, State::Ready);
    speaker(&f, false);
    // AddPlayer marks this peer ready. Exercise the normal inverse transition first.
    assert!(f.server.is_ready(PLAYER));
    f.server.set_not_ready(PLAYER, f.now);
    assert!(!f.server.is_ready(PLAYER));
    frame(&mut f, player.player_id);
    tr.check(&mut f, "unready-ignored", &[]);
    state(&f, State::Ready);
    // Mirror marks Ready before the ordinary world observer and Session callback.
    f.server.set_ready(PLAYER);
    f.world.on_ready(&mut f.server, PLAYER, f.now);
    let _ = f.session.on_ready_client(PLAYER, &f.players, &mut f.world, &mut f.server, f.now);
    assert!(f.server.is_ready(PLAYER));
    frame(&mut f, player.player_id + 1);
    tr.check(&mut f, "wrong-sender-ignored", &[]);
    state(&f, State::Ready);
    let far = [origin[0] + (range as f32) + 10.0, origin[1], origin[2]];
    assert!(f.session.teleport(PLAYER, far, &mut f.server, f.now));
    frame(&mut f, player.player_id);
    tr.check(&mut f, "out-of-range-voice", &[]);
    state(&f, State::Ready);
    // Expire the accepted distant frame before returning in range.
    f.tick(0.11);
    assert!(f.session.teleport(PLAYER, origin, &mut f.server, f.now));
    f.session.set_mute_flags(PLAYER, mute_flag::LOCAL_REGULAR, &mut f.server, f.now);
    frame(&mut f, player.player_id);
    tr.check(&mut f, "muted-ignored", &[]);
    state(&f, State::Ready);
    f.session.set_mute_flags(PLAYER, 0, &mut f.server, f.now);
    f.tick(0.11);

    frame(&mut f, player.player_id);
    assert!(tr.native.lock().unwrap().is_empty(), "packet dispatched Intercom callback");
    tr.check(&mut f, "wakeup-no-post-fact", &[]);
    state(&f, State::Starting);
    speaker(&f, true);
    f.tick(wakeup - 0.05);
    state(&f, State::Starting);
    frame(&mut f, player.player_id);
    f.now += 0.06;
    tr.check(&mut f, "in-use-first-owner-tick", &[format!("46;{actor}")]);
    state(&f, State::InUse);
    assert!(f.session.intercom_permits(PLAYER, origin));
    f.tick(0.3);
    frame(&mut f, player.player_id);
    tr.check(&mut f, "in-use-voice-sustained", &[]);
    state(&f, State::InUse);
    f.tick(sustain - 0.05);
    state(&f, State::InUse);
    f.now += 0.06;
    tr.check(&mut f, "silence-ended-on-owner-tick", &["47".into()]);
    state(&f, State::Cooldown);
    speaker(&f, false);
    assert!(!f.session.intercom_permits(PLAYER, origin));
    frame(&mut f, player.player_id);
    tr.check(&mut f, "cooldown-ignores-voice", &[]);
    state(&f, State::Cooldown);

    f.runtime.shutdown_with_bus(f.server.plugin_events());
    assert!(f.runtime.shutdown && f.runtime.host.is_none() && f.runtime.greenfield.is_none());
    tr.rows.push("disable".into());
    tr.delivers = false;
    f.now += f64::from(sl_game::session::SessionConfig::default().intercom_cooldown) + 0.1;
    tr.check(&mut f, "post-stop-cooldown-reopens", &[]);
    state(&f, State::Ready);
    frame(&mut f, player.player_id);
    tr.check(&mut f, "post-stop-wakeup", &[]);
    state(&f, State::Starting);
    f.tick(wakeup - 0.05);
    frame(&mut f, player.player_id);
    f.now += 0.06;
    tr.check(&mut f, "post-stop-actual-start", &[format!("46;{actor}")]);
    state(&f, State::InUse);
    f.now += sustain + 0.01;
    tr.check(&mut f, "post-stop-actual-end", &["47".into()]);
    state(&f, State::Cooldown);
    for id in [start, end] { assert!(f.server.plugin_events().unsubscribe(id)); }
    println!("INTERCOM_POST_COSTS {}", serde_json::json!(tr.costs));
    println!("INTERCOM_POST_INSTALLED case={case}");
}
