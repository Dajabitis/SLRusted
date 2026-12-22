//! Paired installed witness for stock fictional decontamination clock phases. No damage targets.
use super::*;
use sl_game::decontamination::{COMPONENT, Status};

const DECON_WITNESS: &str = "witness.local.decontamination-phase";
const DECON_OP: &str = "decontamination_phase_changed";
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

struct DeconTrace {
    native: NativeTrace,
    log: PathBuf,
    expected: Vec<String>,
    deliver: bool,
}

impl DeconTrace {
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
            .filter(|row| row.operation == DECON_OP)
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
                (DECON_WITNESS, native.len() as u64, 0, 0)
            );
        } else {
            assert!(costs.is_empty());
        }
        println!("DECON_NAMED_PHASE {phase}");
        for event in native {
            println!("DECON_NAMED_NATIVE {event}");
        }
        owner_update(f);
        assert!(
            self.native.lock().unwrap().is_empty(),
            "{phase}: same-tick owner drain repeated a controller phase"
        );
        assert_trace(&self.log, &self.expected);
        assert!(
            !f.runtime
                .take_cost_snapshot()
                .iter()
                .any(|row| row.operation == DECON_OP)
        );
    }
}

fn owner_update(f: &mut Harness) {
    // No connected players, targets, damage messages or effects are set up.
    f.session
        .update(&f.players, &mut f.world, &mut f.server, &[], f.now);
}

fn map_update(f: &mut Harness, simulation_delta: f32) {
    f.now += 0.05;
    let _ =
        f.session
            .update_map_with_simulation(&mut f.world, &mut f.doors, f.now, simulation_delta);
}

fn elapsed(f: &Harness) -> f32 {
    f.session.decontamination().unwrap().elapsed(f.now).unwrap() as f32
}

fn status(f: &mut Harness, desired: Status) {
    assert!(
        f.session
            .set_decontamination_status(desired, &mut f.world, &mut f.doors)
    );
    assert_eq!(f.session.decontamination().unwrap().status(), desired);
}

#[test]
#[ignore = "one process for exact pinned Named witness and stock PB1 game data"]
fn installed_named_decontamination_phase_is_controller_commit() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let case = std::env::var("SLFORGE_DECON_NAMED_CASE").expect("explicit Named arm");
    let deliver = super::session_observations_boot::case_delivers(&case);
    let log = path("SLFORGE_DECON_NAMED_LOG");
    assert!(log.is_absolute() && log.parent().unwrap().is_dir() && !log.exists());
    let (mut f, _) = Harness::with_map_options(false);
    assert!(f.runtime.greenfield.is_some());
    let mut trace = DeconTrace {
        native: Default::default(),
        log,
        expected: vec!["enable".into()],
        deliver,
    };
    assert_trace(&trace.log, &trace.expected);

    let assets = sl_proto::Templates::load(
        &f.schema,
        &path("SLRUSTED_TEST_DATA").join("world/identities.json"),
    )
    .unwrap();
    let template = assets
        .scene
        .iter()
        .find(|t| t.scene_id == 0x32BF_B268_7937_950B && t.behaviour_index(COMPONENT).is_some())
        .expect("stock PB1 decontamination scene manager");
    let behavior = &template.behaviours[template.behaviour_index(COMPONENT).unwrap()];
    assert!(
        behavior.sync_var_index("RoundStartTime").is_none(),
        "must exercise the PB1 delta clock"
    );
    assert_eq!(behavior.decontamination.len(), 7);
    let thresholds = behavior
        .decontamination
        .iter()
        .map(|p| p.time_trigger * 60.0)
        .collect::<Vec<_>>();
    for (got, expected) in thresholds
        .iter()
        .zip([42., 240., 438., 636., 666., 675., 705.])
    {
        assert!(
            (got - expected).abs() < 0.001,
            "pinned authored threshold changed"
        );
    }
    let net = f.world.spawn(
        &mut f.server,
        sl_game::objects::instantiate(template),
        None,
        f.now,
    );
    assert!(f.session.set_decontamination(net, template));
    let native = trace.native.clone();
    let sub = f
        .server
        .plugin_events()
        .subscribe::<sl_plugin_api::DecontaminationPhaseChanged>(move |v| {
            native.lock().unwrap().push(format!(
                "38;{};{:08X}",
                v.phase_index,
                v.elapsed.to_bits()
            ));
        })
        .unwrap();
    let row = |index, elapsed: f32| format!("38;{index};{:08X}", elapsed.to_bits());

    status(&mut f, Status::Disabled);
    assert!(f.session.force_start(&mut f.world, f.now));
    for _ in 0..4 {
        f.now += 1.0;
        owner_update(&mut f);
        if f.session.round_started() {
            break;
        }
    }
    assert!(f.session.round_started());
    map_update(&mut f, 5.0);
    trace.check(&mut f, "round-start-controller-still-disabled", &[]);
    assert_eq!(f.session.decontamination().unwrap().elapsed(f.now), None);
    status(&mut f, Status::None);
    map_update(&mut f, 0.0);
    trace.check(&mut f, "late-enable-clock-only", &[]);
    assert_eq!(elapsed(&f), 0.0);

    map_update(&mut f, thresholds[0]);
    assert_eq!(elapsed(&f), thresholds[0]);
    trace.check(&mut f, "equal-to-threshold-not-a-phase", &[]);
    map_update(&mut f, 0.25);
    let first = elapsed(&f);
    assert_eq!(first, thresholds[0] + 0.25);
    assert!(
        trace.native.lock().unwrap().is_empty(),
        "map authority dispatched outside owner drain"
    );
    owner_update(&mut f);
    trace.check(&mut f, "first-actual-phase", &[row(0, first)]);

    status(&mut f, Status::Disabled);
    map_update(&mut f, 250.0);
    assert_eq!(elapsed(&f), first);
    trace.check(&mut f, "disabled-clock-frozen-no-phase", &[]);
    status(&mut f, Status::None);
    map_update(&mut f, 0.0);
    trace.check(&mut f, "resume-does-not-repeat-first", &[]);

    let delta = thresholds[2] + 0.25 - elapsed(&f);
    map_update(&mut f, delta);
    let sample = elapsed(&f);
    assert!(sample > thresholds[2] && sample < thresholds[3]);
    owner_update(&mut f);
    trace.check(&mut f, "catchup-first-only", &[row(1, sample)]);
    map_update(&mut f, 0.0);
    assert_eq!(elapsed(&f), sample);
    owner_update(&mut f);
    trace.check(&mut f, "catchup-second-same-elapsed", &[row(2, sample)]);
    map_update(&mut f, 0.0);
    trace.check(&mut f, "catchup-exhausted-no-repeat", &[]);

    f.runtime.shutdown_with_bus(f.server.plugin_events());
    assert!(f.runtime.shutdown && f.runtime.greenfield.is_none());
    trace.expected.push("disable".into());
    trace.deliver = false;
    let delta = thresholds[3] + 0.25 - elapsed(&f);
    map_update(&mut f, delta);
    let post = elapsed(&f);
    assert!(post > thresholds[3] && post < thresholds[4]);
    owner_update(&mut f);
    trace.check(
        &mut f,
        "post-stop-actual-phase-native-only",
        &[row(3, post)],
    );
    assert!(
        !f.session.decontamination().unwrap().killing(),
        "fixture must never reach final hazard"
    );
    assert!(f.server.plugin_events().unsubscribe(sub));
    println!("DECON_NAMED_INSTALLED case={case}");
}
