//! One real gameplay target, not a detour or an extra event.
//! See docs/SLFORGE-DAMAGE-PATCHES.md for the isolated opt-in managed run.
use super::{Fixture, bench::COUNTS, fixture, fixture_from};
use sl_game::damage::{DamageHandler, Outcome, translation};
use sl_game::slforge_sdk::{
    DamageArguments, DamagePatch, DamagePatchError, DamagePrefix, Error, Game, Plugin, Plugins,
    Registration, Result as PluginResult,
};
use sl_plugin_api::{BeforeDamage, Cancellable, EventBus};
use slforge_inprocess::production::{self, Host};
use std::hint::black_box;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

fn local_fixture() -> Option<Fixture> {
    match std::env::var_os("SLRUSTED_TEST_DATA") {
        Some(root) => fixture_from(Path::new(&root)),
        None => fixture(),
    }
}

fn game(f: &mut Fixture) -> Game<'_> {
    Game::new(
        &mut f.session,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
    )
}

fn hit(f: &mut Fixture, amount: f32, expected: f32) {
    let hp = f.session.health(1).unwrap().health;
    let (outcome, applied) = f.session.deal_damage(
        1,
        DamageHandler::universal(amount, translation::UNKNOWN),
        None,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
    );
    let wanted = if expected == 0. {
        Outcome::Nothing
    } else {
        Outcome::Damaged {
            health: expected,
            hume_shield: 0.,
        }
    };
    assert_eq!(outcome, wanted, "incoming amount {amount}");
    assert_eq!(applied, expected);
    assert_eq!(
        hp - f.session.health(1).unwrap().health,
        expected,
        "exactly one HP commit"
    );
}

fn cancelled(f: &mut Fixture) {
    let cancel = f
        .server
        .plugin_events()
        .subscribe::<BeforeDamage>(|e| e.cancel())
        .unwrap();
    hit(f, 1., 0.);
    assert!(f.server.plugin_events().unsubscribe(cancel));
}

struct Probe(Arc<AtomicUsize>);
impl Plugin for Probe {
    const ID: &'static str = "rust-probe";
    fn register(&self, cx: &mut Registration<'_>) -> PluginResult {
        let calls = self.0.clone();
        cx.patch_damage(
            "rust:prefix",
            0,
            DamagePatch::prefix(move |args| {
                calls.fetch_add(1, Ordering::Relaxed);
                match args.amount {
                    2. => Ok(DamagePrefix::Skip(8.)),
                    3. => Ok(DamagePrefix::Continue(f32::NAN)),
                    4. => Err(DamagePatchError::Handler),
                    _ => Ok(DamagePrefix::Continue(args.amount + 1.)),
                }
            }),
        )?;
        cx.patch_damage(
            "rust:post",
            0,
            DamagePatch::postfix(|_, current| Ok(current + 1.)),
        )?;
        cx.patch_damage(
            "rust:replace",
            0,
            DamagePatch::replace(|args| Ok(args.amount * 2.)),
        )
    }
}

struct Conflict;
impl Plugin for Conflict {
    const ID: &'static str = "conflict";
    fn register(&self, cx: &mut Registration<'_>) -> PluginResult {
        cx.patch_damage(
            "conflict:first",
            -100,
            DamagePatch::prefix(|_| Ok(DamagePrefix::Skip(90.))),
        )?;
        cx.patch_damage("conflict:second", 0, DamagePatch::replace(|_| Ok(91.)))
    }
}

#[test]
fn rust_damage_patch_changes_once_and_retires_before_reload() {
    let Some(mut f) = local_fixture() else {
        return;
    };
    let mut plugins = Plugins::default();
    hit(&mut f, 1., 1.);
    let calls = Arc::new(AtomicUsize::new(0));
    plugins
        .load(&mut game(&mut f), Probe(calls.clone()))
        .unwrap();
    assert_eq!(
        plugins.load(&mut game(&mut f), Conflict),
        Err(Error::Conflict)
    );
    cancelled(&mut f);
    assert_eq!(calls.load(Ordering::Relaxed), 0);
    for (incoming, expected) in [(1., 5.), (2., 9.), (3., 7.), (4., 9.)] {
        hit(&mut f, incoming, expected);
    }
    assert_eq!(calls.load(Ordering::Relaxed), 4);
    assert_eq!(
        f.server
            .plugin_events()
            .active_damage_patches()
            .unwrap()
            .rejected(),
        2
    );
    plugins.unload::<Probe>(&mut game(&mut f)).unwrap();
    assert!(f.server.plugin_events().active_damage_patches().is_none());
    hit(&mut f, 1., 1.);
    let second = Arc::new(AtomicUsize::new(0));
    plugins
        .load(&mut game(&mut f), Probe(second.clone()))
        .unwrap();
    hit(&mut f, 1., 5.);
    assert_eq!(
        calls.load(Ordering::Relaxed),
        4,
        "retired generation callback"
    );
    assert_eq!(second.load(Ordering::Relaxed), 1);
    plugins.shutdown(&mut game(&mut f));
    hit(&mut f, 1., 1.);
}

struct First;
impl Plugin for First {
    const ID: &'static str = "rust-first";
    fn register(&self, cx: &mut Registration<'_>) -> PluginResult {
        cx.patch_damage(
            "mixed:a",
            10,
            DamagePatch::prefix(|a| Ok(DamagePrefix::Continue(a.amount * 2.))),
        )
    }
}

fn managed_calls(host: &Host) -> u64 {
    host.cost_snapshot()
        .iter()
        .filter(|e| e.operation == "damage_patch")
        .map(|e| e.calls)
        .sum()
}

fn get(key: &str) -> PathBuf {
    PathBuf::from(std::env::var_os(key).expect(key))
}

fn load_case(host: &Host, id: &str) -> Result<(), String> {
    let case = get("SLFORGE_DAMAGE_PATCH_CASES").join(id);
    host.command(1, case.to_str().unwrap())
}

#[test]
#[ignore = "trusted local net8.0 host and DamagePatchFixture only"]
fn managed_damage_patch_round_trip() {
    assert_eq!(
        std::fs::canonicalize(env!("CARGO_MANIFEST_DIR")).unwrap(),
        std::fs::canonicalize(".").unwrap(),
        "stale shared-target checkout"
    );
    let mut f = local_fixture().expect("strict fixture");
    let directory = get("SLFORGE_INPROCESS_DIR");
    // SAFETY: this explicitly opt-in test loads the matching local build of
    // SLForge.InProcess and SDK test fixture, and the .NET runtime's nethost.
    let host = unsafe {
        Host::start(
            &get("SLFORGE_NETHOST"),
            &directory.join("SLForge.InProcess.dll"),
            &directory.join("SLForge.InProcess.runtimeconfig.json"),
            None,
            None,
        )
    }
    .unwrap();
    assert!(
        load_case(&host, "patch-calc").is_err(),
        "no fallback without registrar"
    );
    production::attach(f.server.plugin_events(), &host).unwrap();
    assert!(f.server.plugin_events().active_damage_patches().is_none());
    hit(&mut f, 1., 1.);
    assert_eq!(managed_calls(&host), 0);
    load_case(&host, "patch-calc").unwrap();
    assert!(load_case(&host, "patch-conflict").is_err());
    let mut plugins = Plugins::default();
    assert_eq!(
        plugins.load(&mut game(&mut f), Conflict),
        Err(Error::Conflict)
    );
    cancelled(&mut f);
    assert_eq!(
        managed_calls(&host),
        0,
        "BeforeDamage cancellation reached a patch"
    );
    for (incoming, expected) in [
        (1., 5.),
        (2., 9.),
        (3., 7.),
        (4., 9.),
        (5., 11.),
        (6., 12.),
        (7., 16.),
    ] {
        hit(&mut f, incoming, expected);
    }
    assert_eq!(
        managed_calls(&host),
        20,
        "exactly one skip avoids the replacement"
    );
    assert_eq!(
        f.server
            .plugin_events()
            .active_damage_patches()
            .unwrap()
            .rejected(),
        5
    );
    // A lower ordinal ID runs first even if a different language registered last.
    plugins.load(&mut game(&mut f), First).unwrap();
    hit(&mut f, 3., 12.);
    plugins.unload::<First>(&mut game(&mut f)).unwrap();
    host.command(3, "patch-calc").unwrap();
    let before = managed_calls(&host);
    hit(&mut f, 1., 5.);
    assert_eq!(
        managed_calls(&host) - before,
        3,
        "old callbacks remained after reload"
    );
    host.command(2, "patch-calc").unwrap();
    assert!(f.server.plugin_events().active_damage_patches().is_none());
    let before = managed_calls(&host);
    hit(&mut f, 1., 1.);
    assert_eq!(managed_calls(&host), before);
    println!(
        "PATCH_SESSION verified: baseline managed_calls=0; cancelled=0; reload=3; after_unload=0"
    );
    if std::env::var("SLFORGE_PATCH_COSTS").as_deref() == Ok("1") {
        costs(f.server.plugin_events(), &host);
    }
    load_case(&host, "patch-calc").unwrap();
    host.shutdown().unwrap();
    assert!(f.server.plugin_events().active_damage_patches().is_none());
    hit(&mut f, 1., 1.);
}

// This isolated scalar-dispatch measurement is NOT whole-server throughput.
fn costs(bus: &mut EventBus, host: &Host) {
    assert!(
        !std::hint::black_box(cfg!(debug_assertions)),
        "Use --release for measurements"
    );
    for n in [0_u32, 1, 10, 100] {
        let owner = Arc::new(());
        for i in 0..n {
            bus.damage_patches()
                .register(
                    &format!("cost:{i}"),
                    sl_plugin_api::damage_patch::SCHEMA,
                    0,
                    Arc::downgrade(&owner),
                    DamagePatch::prefix(|a| Ok(DamagePrefix::Continue(a.amount + 1.))),
                )
                .unwrap();
        }
        let before = managed_calls(host);
        measure(bus, "rust", n);
        assert_eq!(managed_calls(host), before);
        assert_eq!(bus.damage_patches().retire(&owner).unwrap(), n as usize);
        let id = format!("patch-cost-{n}");
        load_case(host, &id).unwrap();
        let iters = measure(bus, "managed", n);
        assert_eq!(
            managed_calls(host) - before,
            u64::from(iters) * u64::from(n)
        );
        host.command(2, &id).unwrap();
        assert!(bus.active_damage_patches().is_none());
    }
}

fn measure(bus: &EventBus, label: &str, n: u32) -> u32 {
    const RUNS: usize = 7;
    const ITERS: u32 = 2048;
    let run = || {
        for _ in 0..ITERS {
            let a = black_box(DamageArguments {
                amount: 10.,
                multiplier: 1.,
            });
            let value = match black_box(bus).active_damage_patches() {
                Some(p) => p.evaluate(a),
                None => a.original(),
            };
            assert_eq!(black_box(value), 10. + n as f32);
        }
    };
    run();
    COUNTS.with(|c| c.set(Some((0, 0))));
    run();
    let allocations = COUNTS.with(|c| c.take().unwrap());
    if n == 0 || label == "rust" {
        assert_eq!(allocations, (0, 0));
    }
    let mut ns = [0.; RUNS];
    for time in &mut ns {
        let start = Instant::now();
        run();
        *time = start.elapsed().as_secs_f64() * 1e9 / f64::from(ITERS);
    }
    ns.sort_by(f64::total_cmp);
    println!(
        "PATCH_COST kind={label} n={n} median_ns={:.2} native_allocs={} native_bytes={} iter={ITERS} rounds={RUNS}",
        ns[RUNS / 2],
        allocations.0,
        allocations.1
    );
    ITERS * (RUNS as u32 + 2)
}
