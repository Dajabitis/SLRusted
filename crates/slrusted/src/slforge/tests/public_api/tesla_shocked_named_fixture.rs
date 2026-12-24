//! Paired installed witness for stock fictional Tesla windup facts, not damage or hit messages.
use super::*;

const TESLA_WITNESS: &str = "witness.local.tesla-shocked";
const TESLA_OP: &str = "tesla_shocked";
const SECOND: ConnectionId = 2;
type NativeTrace = Arc<Mutex<Vec<String>>>;

fn path(key: &str) -> PathBuf {
    std::env::var_os(key).expect(key).into()
}

fn assert_trace(log: &Path, rows: &[String]) {
    let log = std::fs::read_to_string(log).expect("actual C# witness trace");
    assert_eq!(
        log.lines().collect::<Vec<_>>(),
        rows.iter().map(String::as_str).collect::<Vec<_>>()
    );
}

struct TeslaTrace {
    native: NativeTrace,
    log: PathBuf,
    expected: Vec<String>,
    deliver: bool,
}

impl TeslaTrace {
    fn check(&mut self, f: &mut Harness, phase: &str, native: &[String]) {
        // Observe what the real Session update just committed, then re-drain at the same tick.
        assert_eq!(
            std::mem::take(&mut *self.native.lock().unwrap()),
            native,
            "{phase}: native"
        );
        if self.deliver {
            for event in native {
                self.expected.push(format!("typed;{event}"));
            }
        }
        assert_trace(&self.log, &self.expected);
        let costs: Vec<_> = f
            .runtime
            .take_cost_snapshot()
            .into_iter()
            .filter(|row| row.operation == TESLA_OP)
            .collect();
        if self.deliver && !native.is_empty() {
            assert_eq!(costs.len(), 1);
            let row = &costs[0];
            assert_eq!(
                (
                    row.plugin_id.as_str(),
                    row.calls,
                    row.rejections,
                    row.dropped_records
                ),
                (TESLA_WITNESS, native.len() as u64, 0, 0)
            );
        } else {
            assert!(costs.is_empty());
        }
        println!("TESLA_NAMED_PHASE {phase}");
        for event in native {
            println!("TESLA_NAMED_NATIVE {event}");
        }
        f.tick(0.0);
        assert!(
            self.native.lock().unwrap().is_empty(),
            "{phase}: same-tick drain repeated a windup fact"
        );
        assert_trace(&self.log, &self.expected);
        assert!(
            !f.runtime
                .take_cost_snapshot()
                .iter()
                .any(|row| row.operation == TESLA_OP)
        );
    }
}

fn ticks(f: &mut Harness, count: usize) {
    for _ in 0..count {
        f.tick(0.05);
    }
}

fn identity(f: &Harness, conn: ConnectionId) -> String {
    let owner = f.players.get(conn).unwrap();
    let inc = f.session.plugin_player_incarnation(conn);
    assert!(inc > 0 && owner.net_id > 0);
    format!("{conn};{};{};{inc}", owner.net_id, owner.player_id)
}

#[test]
#[ignore = "one process for exact pinned Named witness and stock PB1 game data"]
fn installed_named_tesla_is_windup_not_damage() {
    installed_tesla_is_windup_not_damage("sharedassets2.assets:405182");
}

#[test]
#[ignore = "one process for exact pinned Greenfield witness and PB2 diagnostic fixture"]
fn installed_pb2_tesla_is_windup_not_damage() {
    // PB2 build 27538155, non-seasonal HCZ_Tesla_Rework, verified from the original asset.
    installed_tesla_is_windup_not_damage("sharedassets2.assets:415739");
}

fn installed_tesla_is_windup_not_damage(source_key: &str) {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let case = std::env::var("SLFORGE_TESLA_NAMED_CASE").expect("explicit Named arm");
    let deliver = super::session_observations_boot::case_delivers(&case);
    let log = path("SLFORGE_TESLA_NAMED_LOG");
    assert!(log.is_absolute() && log.parent().unwrap().is_dir() && !log.exists());
    let (mut f, _) = Harness::with_map_options(false);
    assert!(f.runtime.greenfield.is_some());
    let mut trace = TeslaTrace {
        native: Default::default(),
        log,
        expected: vec!["enable".into()],
        deliver,
    };
    assert_trace(&trace.log, &trace.expected);
    let primary = f.connect();
    f.connect_at(SECOND);
    for conn in [PLAYER, SECOND] {
        assert!(f.server.is_ready(conn));
        f.session.set_role(
            conn,
            role::CLASS_D,
            &f.players,
            &mut f.world,
            &mut f.server,
            f.now,
            &mut rand::thread_rng(),
        );
    }
    f.tick(0.01);
    let a = identity(&f, PLAYER);
    let b = identity(&f, SECOND);
    let origin = f.session.role(PLAYER).unwrap().position;
    let far = [origin[0] + 8.0, origin[1], origin[2]];
    let idle_radius_only = [origin[0] + 6.0, origin[1], origin[2]];
    let put = |f: &mut Harness, conn, p| assert!(f.session.teleport(conn, p, &mut f.server, f.now));
    put(&mut f, PLAYER, far);
    put(&mut f, SECOND, far);
    let assets = sl_proto::Templates::load(
        &f.schema,
        &path("SLRUSTED_TEST_DATA").join("world/identities.json"),
    )
    .unwrap();
    let template = assets
        .nested_by_source
        .get(source_key)
        .expect("authored non-seasonal HCZ Tesla gate");
    assert_eq!(
        (template.asset_id, template.object.as_str()),
        (1290245430, "Tesla Gate Rework")
    );
    let settings = &template.behaviours[template.behaviour_index("TeslaGate").unwrap()].settings;
    assert_eq!(settings["windupTime"].as_f64(), Some(0.75));
    assert_eq!(settings["cooldownTime"].as_f64(), Some(1.0));
    assert_eq!(settings["InactiveTime"].as_f64(), Some(0.0));
    let gate = f.world.spawn(
        &mut f.server,
        sl_game::objects::instantiate(template),
        None,
        f.now,
    );
    f.session
        .add_tesla(gate, template, origin, [0.0, 0.0, 0.0, 1.0])
        .unwrap();
    assert!(f.session.tesla_gate_positions().contains(&(gate, origin)));
    let rows = trace.native.clone();
    let watch = f
        .server
        .plugin_events()
        .subscribe::<sl_plugin_api::TeslaShocked>(move |v| {
            rows.lock().unwrap().push(format!(
                "37;{};{};{};{};{}",
                v.connection_id, v.net_id, v.player_id, v.player_incarnation, v.tesla_gate_net_id
            ));
        })
        .unwrap();
    let for_actor = |actor: &str| format!("37;{actor};{gate}");
    let assert_healthy =
        |f: &Harness, conn| assert_eq!(f.session.health(conn).unwrap().health, 100.0);

    put(&mut f, PLAYER, idle_radius_only);
    ticks(&mut f, 20);
    trace.check(&mut f, "idle-radius-is-not-a-trigger", &[]);
    put(&mut f, PLAYER, origin);
    ticks(&mut f, 1);
    trace.check(&mut f, "start-windup-no-fact", &[]);
    put(&mut f, PLAYER, far);
    put(&mut f, SECOND, origin);
    ticks(&mut f, 12); // elapsed 0.65 s; must not emit early or retarget to B
    trace.check(&mut f, "captured-actor-left-before-expiry", &[]);
    ticks(&mut f, 3); // elapsed 0.80 s; one fact, still for A
    trace.check(
        &mut f,
        "completed-stock-windup-original-actor",
        &[for_actor(&a)],
    );
    assert_healthy(&f, PLAYER);
    assert_healthy(&f, SECOND);
    put(&mut f, SECOND, far);
    ticks(&mut f, 23);
    trace.check(&mut f, "cold-gate-no-repeat", &[]);

    put(&mut f, PLAYER, origin);
    ticks(&mut f, 1);
    trace.check(&mut f, "second-windup-no-fact", &[]);
    // The captured source is now gone before windup completes; both ordinary
    // Session and Players owner removal run, rather than faking an event.
    f.session.on_disconnected(PLAYER, Some(primary.net_id));
    f.players
        .on_disconnected(&mut f.world, &mut f.server, PLAYER, f.now);
    f.server.on_disconnected(PLAYER);
    f.runtime.note_player_removed(PLAYER);
    ticks(&mut f, 16);
    trace.check(&mut f, "captured-actor-disconnected", &[]);
    ticks(&mut f, 23);
    trace.check(&mut f, "after-departed-cooldown", &[]);
    assert_healthy(&f, SECOND);

    f.runtime.shutdown_with_bus(f.server.plugin_events());
    assert!(f.runtime.shutdown && f.runtime.greenfield.is_none());
    trace.expected.push("disable".into());
    trace.deliver = false;
    put(&mut f, SECOND, origin);
    ticks(&mut f, 1);
    trace.check(&mut f, "post-stop-windup-no-fact", &[]);
    ticks(&mut f, 15);
    trace.check(&mut f, "post-stop-actual-native-windup", &[for_actor(&b)]);
    assert_healthy(&f, SECOND);
    assert!(f.server.plugin_events().unsubscribe(watch));
    println!("TESLA_NAMED_INSTALLED case={case}");
}
