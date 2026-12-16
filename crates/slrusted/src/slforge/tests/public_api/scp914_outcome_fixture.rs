//! Ordinary typed-event bridge fixture; synthetic outcome values, not a recipe test.
use super::*;
use sl_game::slforge_sdk::{Game, Plugin, Plugins, Registration, Result as PluginResult};
use sl_plugin_api::{Scp914ItemOutcome, Scp914ItemOutput, Scp914ItemSetting, Scp914ItemSource};

type Trace = Arc<Mutex<Vec<Scp914ItemOutcome>>>;
struct NativeProbe(Trace);

impl Plugin for NativeProbe {
    const ID: &'static str = "scp914-native-outcome-probe";

    fn register(&self, reg: &mut Registration<'_>) -> PluginResult {
        let trace = self.0.clone();
        reg.on_scp914_item_outcome(move |_game, value| {
            trace.lock().unwrap().push(value);
            Ok(())
        })
    }
}

fn game(f: &mut Harness) -> Game<'_> {
    Game::new(
        &mut f.session,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
    )
}

fn fixtures(scene: u64, seed: u16) -> [(Scp914ItemOutcome, String); 3] {
    use Scp914ItemOutput as Output;
    use Scp914ItemSetting as Setting;
    use Scp914ItemSource as Source;

    let (a, b, c, d, e) = (seed, seed + 1, seed + 2, seed + 3, seed + 4);
    let world = |serial| u32::from(serial) + 100_000;
    let (na, nb, nd) = (world(a), world(b), world(d));
    [
        (
            Scp914ItemOutcome::new(
                scene,
                Setting::Rough,
                Source::WorldPickup {
                    item_type: 8,
                    serial: a,
                    net_id: na,
                },
                vec![],
            ),
            format!("{scene}\t0\tWorldPickup,8,{a},{na},-\t0\n"),
        ),
        (
            Scp914ItemOutcome::new(
                scene,
                Setting::OneToOne,
                Source::WorldPickup {
                    item_type: 7,
                    serial: b,
                    net_id: nb,
                },
                vec![Output::WorldPickup {
                    item_type: 7,
                    serial: b,
                    net_id: nb,
                    position: Some([1.5, 2.25, -3.5]),
                    ammo_rounds: None,
                }],
            ),
            format!(
                "{scene}\t2\tWorldPickup,7,{b},{nb},-\t1\tWorldPickup,7,{b},{nb},1.5:2.25:-3.5,-,-\n"
            ),
        ),
        (
            Scp914ItemOutcome::new(
                scene,
                Setting::VeryFine,
                Source::InventoryItem {
                    item_type: 16,
                    serial: c,
                    was_held: true,
                },
                vec![
                    Output::WorldPickup {
                        item_type: 20,
                        serial: d,
                        net_id: nd,
                        position: None,
                        ammo_rounds: Some(2),
                    },
                    Output::InventoryItem {
                        item_type: 20,
                        serial: e,
                    },
                    Output::ReserveAmmo {
                        item_type: 20,
                        rounds: 3,
                    },
                ],
            ),
            format!(
                "{scene}\t4\tInventoryItem,16,{c},-,1\t3\tWorldPickup,20,{d},{nd},-,2,-\tInventoryItem,20,{e},-,-,-,-\tReserveAmmo,20,-,-,-,-,3\n"
            ),
        ),
    ]
}

fn emit(f: &mut Harness, batch: &[(Scp914ItemOutcome, String)]) {
    for (outcome, _) in batch {
        f.server.plugin_events().dispatch(&mut outcome.clone());
    }
}

fn rows(batch: &[(Scp914ItemOutcome, String)]) -> String {
    batch.iter().map(|(_, row)| row.as_str()).collect()
}

#[test]
#[ignore = "stage the local Scp914OutcomeProbe with the exact Host/SDK and PB1 fixtures"]
fn scp914_item_outcomes_match_across_coreclr_and_rust_generations() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let (mut f, unrelated) = Harness::with_map();
    assert!(f.runtime.host.as_ref().is_some_and(|host| host.is_active()));
    let unrelated_pos = f
        .world
        .get(unrelated)
        .expect("ordinary map pickup")
        .position;
    let scene = f.session.world_id();
    let first = fixtures(scene, 101);
    let retiring = fixtures(scene, 201);
    let reloaded = fixtures(scene, 301);
    let unloaded = fixtures(scene, 401);

    let mut native = Plugins::default();
    let trace = Trace::default();
    native
        .load(&mut game(&mut f), NativeProbe(trace.clone()))
        .unwrap();
    const REPORT: &str = "scp914-outcome-probe/outcome.tsv";
    let log = f.root.join("data").join(REPORT);
    assert!(!log.exists(), "use a fresh probe data directory");

    emit(&mut f, &first);
    assert!(native.has_pending() && f.runtime.has_pending_work());
    assert!(trace.lock().unwrap().is_empty() && !log.exists());
    assert_eq!(native.drain(&mut game(&mut f)), Ok(3));
    f.drain();
    assert_eq!(f.read(REPORT), rows(&first));

    emit(&mut f, &retiring);
    assert!(native.has_pending() && f.runtime.has_pending_work());
    f.host("slforge reload scp914-outcome-probe");
    assert_eq!(native.drain(&mut game(&mut f)), Ok(3));
    f.drain();
    assert_eq!(f.read(REPORT), rows(&first), "retired managed work leaked");

    emit(&mut f, &reloaded);
    assert!(native.has_pending() && f.runtime.has_pending_work());
    assert_eq!(native.drain(&mut game(&mut f)), Ok(3));
    f.drain();
    let expected = rows(&first) + &rows(&reloaded);
    assert_eq!(f.read(REPORT), expected);

    f.host("slforge unload scp914-outcome-probe");
    emit(&mut f, &unloaded);
    assert!(
        native.has_pending(),
        "managed unload removed the Rust subscriber"
    );
    assert!(
        !f.runtime.has_pending_work(),
        "unloaded managed subscriber received an outcome"
    );
    assert_eq!(native.drain(&mut game(&mut f)), Ok(3));
    f.drain();
    assert_eq!(f.read(REPORT), expected);

    let all: Vec<_> = [&first, &retiring, &reloaded, &unloaded]
        .into_iter()
        .flat_map(|batch| batch.iter().map(|(outcome, _)| outcome.clone()))
        .collect();
    assert_eq!(
        *trace.lock().unwrap(),
        all,
        "duplicated, lost or reordered Rust delivery"
    );
    assert_eq!(
        f.world
            .get(unrelated)
            .expect("unrelated pickup kept")
            .position,
        unrelated_pos
    );
    assert_eq!(
        f.session.pickup_views(&f.world).len(),
        1,
        "bridge must not create game items"
    );

    native.shutdown(&mut game(&mut f));
    f.runtime.shutdown_with_bus(f.server.plugin_events());
    assert!(f.runtime.shutdown);
    println!("SLFORGE_SCP914_MIXED_OUTCOME_BRIDGE_VERIFIED=1");
}
