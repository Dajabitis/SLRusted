//! Opt-in per-listener steady-state probes for native damage hooks.
use super::bench::COUNTS;
use super::{Fixture, fixture};
use sl_game::damage::{DamageHandler, Outcome, translation};
use sl_plugin_api::{BeforeDamage, Cancellable, EventBus, PlayerAdded};
use slforge_modules::{GameApp, GameModule, ModuleContext};
use std::hint::black_box;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Instant;

const ROUNDS: usize = 7;
const SAMPLE: u32 = 4096;

fn event() -> BeforeDamage {
    let hit = BeforeDamage::new(1, Some(2), black_box(10.))
        .with_kind(2, 3)
        .with_victim_identity(101, 11, 1001)
        .with_attacker_identity(102, 12, 1002);
    // sdk22-begin
    let hit = hit.with_victim_state(6, false, false);
    // sdk22-end
    hit
}

fn print(label: &str, mode: &str, n: usize, iter: u32, mut ns: [f64; ROUNDS], count: (u64, u64)) {
    let samples = ns
        .iter()
        .map(|n| format!("{n:.2}"))
        .collect::<Vec<_>>()
        .join(",");
    ns.sort_by(f64::total_cmp);
    println!(
        "SLFORGE_COST path={label} mode={mode} n={n} iter={iter} median={:.2} requests={:.4} native_B={:.4} ns={samples}",
        ns[ROUNDS / 2],
        count.0 as f64 / f64::from(SAMPLE),
        count.1 as f64 / f64::from(SAMPLE)
    );
}

fn counted(op: impl FnOnce()) -> (u64, u64) {
    COUNTS.with(|c| c.set(Some((0, 0))));
    op();
    COUNTS.with(|c| c.take().unwrap())
}

fn send(bus: &mut EventBus, n: usize, iter: u32) {
    for _ in 0..iter {
        let mut hit = event();
        bus.dispatch(&mut hit);
        assert_eq!(black_box(hit.damage()), 10.0 + n as f32);
        assert!(!hit.is_cancelled());
    }
}

struct Legacy(usize, &'static str);
impl GameModule for Legacy {
    fn id(&self) -> &str {
        "damage-cost"
    }
    fn version(&self) -> u32 {
        1
    }
    fn register(&self, cx: &mut ModuleContext<'_>) -> Result<(), String> {
        for _ in 0..self.0 {
            match self.1 {
                "legacy" => cx.subscribe::<BeforeDamage>(|e| {
                    if e.damage() > 0. {
                        e.set_damage(e.damage() + 1.);
                    }
                })?,
                // Test-only incremental controls on the identical scoped path.
                "guard" => cx.subscribe::<BeforeDamage>(|e| {
                    let mut amount = e.damage();
                    let ok = catch_unwind(AssertUnwindSafe(|| {
                        if amount > 0. {
                            amount += 1.;
                        }
                        Ok::<_, ()>(())
                    }));
                    if let Ok(Ok(())) = ok
                        && amount != e.damage()
                    {
                        e.set_damage(amount);
                    }
                })?,
                "validate" => cx.subscribe::<BeforeDamage>(|e| {
                    let mut amount = e.damage();
                    let ok = catch_unwind(AssertUnwindSafe(|| {
                        if amount > 0. {
                            let next = amount + 1.;
                            if !(0.0..=sl_plugin_api::MAX_PLUGIN_DAMAGE).contains(&next) {
                                return Err(());
                            }
                            amount = next;
                        }
                        Ok(())
                    }));
                    if let Ok(Ok(())) = ok
                        && amount != e.damage()
                    {
                        e.set_damage(amount);
                    }
                })?,
                _ => unreachable!(),
            }
        }
        Ok(())
    }
}

// sdk22-begin
use sl_game::slforge_sdk::{Game, Plugin, Plugins, Registration, Result as PluginResult};
struct Public(usize);
impl Plugin for Public {
    const ID: &'static str = "damage-cost";
    fn register(&self, cx: &mut Registration<'_>) -> PluginResult<()> {
        for _ in 0..self.0 {
            cx.on_hurting(|e| {
                if e.damage() > 0. {
                    e.set_damage(e.damage() + 1.)?;
                }
                Ok(())
            })?;
        }
        Ok(())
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
// sdk22-end

// Real deal_damage production hook: a Universal zero hit keeps HP and all
// network queues stable. A separate positive hit proves this hook is live.
fn session(f: &mut Fixture, iters: u32) {
    for _ in 0..iters {
        let result = f.session.deal_damage(
            1,
            DamageHandler::universal(black_box(0.), translation::UNKNOWN),
            None,
            &f.players,
            &mut f.world,
            &mut f.server,
            f.now,
        );
        assert_eq!(black_box(result), (Outcome::Nothing, 0.));
    }
}

struct Case {
    mode: &'static str,
    f: Fixture,
    app: GameApp,
    // sdk22-begin
    plugins: Plugins,
    // sdk22-end
}

impl Case {
    fn new(mode: &'static str, n: usize) -> Self {
        let mut f = fixture().expect("strict real game fixture");
        let mut app = GameApp::default();
        // sdk22-begin
        let mut plugins = Plugins::default();
        if mode == "facade" {
            plugins.load(&mut game(&mut f), Public(n)).unwrap();
        }
        // sdk22-end
        if mode != "facade" {
            app.register_module_with_bus(&Legacy(n, mode), Some(f.server.plugin_events()))
                .unwrap();
        }
        Self {
            mode,
            f,
            app,
            // sdk22-begin
            plugins,
            // sdk22-end
        }
    }

    fn stop(&mut self) {
        // sdk22-begin
        assert_eq!(self.plugins.callback_failures(), 0);
        self.plugins.shutdown(&mut game(&mut self.f));
        // sdk22-end
        if self.mode != "facade" {
            assert!(
                self.app
                    .unregister_module_with_bus("damage-cost", self.f.server.plugin_events())
            );
        }
        send(self.f.server.plugin_events(), 0, 1);
    }
}

fn rust_paths(n: usize) {
    let mut cases = vec![Case::new("legacy", n)];
    // sdk22-begin
    cases.push(Case::new("facade", n));
    // sdk22-end
    if n == 1 || n == 100 {
        cases.push(Case::new("guard", n));
        cases.push(Case::new("validate", n));
    }
    let iters = if n == 100 { 10_000 } else { 100_000 };
    let size = cases.len();
    let mut timings = [(); ROUNDS].map(|_| vec![0.; size]);
    for case in &mut cases {
        send(case.f.server.plugin_events(), n, 10_000);
    }
    for (round, row) in timings.iter_mut().enumerate() {
        for j in 0..size {
            let at = (round + j) % size;
            let bus = cases[at].f.server.plugin_events();
            let start = Instant::now();
            send(bus, n, iters);
            row[at] = start.elapsed().as_secs_f64() * 1e9 / f64::from(iters);
        }
    }
    for (index, case) in cases.iter_mut().enumerate() {
        let times = std::array::from_fn(|r| timings[r][index]);
        let bus = case.f.server.plugin_events();
        let count = counted(|| send(bus, n, SAMPLE));
        print("rust", case.mode, n, iters, times, count);
        assert_eq!(count, (0, 0), "steady-state Rust dispatch allocated");
        if n <= 1 && matches!(case.mode, "legacy" | "facade") {
            let f = &mut case.f;
            session(f, 2000);
            let mut rows = [0.; ROUNDS];
            for sample in &mut rows {
                let start = Instant::now();
                session(f, 20_000);
                *sample = start.elapsed().as_secs_f64() * 1e9 / 20_000.;
            }
            print(
                "session-zero",
                case.mode,
                n,
                20_000,
                rows,
                counted(|| session(f, SAMPLE)),
            );
            assert_eq!(f.session.health(1).unwrap().health, 100.);
            let _ = f.session.deal_damage(
                1,
                DamageHandler::universal(10., translation::UNKNOWN),
                None,
                &f.players,
                &mut f.world,
                &mut f.server,
                f.now,
            );
            assert_eq!(f.session.health(1).unwrap().health, 90. - n as f32);
        }
        case.stop();
    }
}

#[test]
#[ignore = "opt-in native damage matrix with strict PB1 fixtures"]
fn costs() {
    // Shared-target fingerprints may be relative to a different source tree.
    assert_eq!(
        std::fs::canonicalize(env!("CARGO_MANIFEST_DIR")).unwrap(),
        std::fs::canonicalize(".").unwrap(),
        "stale driver from another checkout"
    );
    println!(
        "SLFORGE_EVENT_BYTES={}",
        std::mem::size_of::<BeforeDamage>()
    );
    for n in [0, 1, 10, 100] {
        rust_paths(n);
    }
    println!("SLFORGE_NATIVE_DAMAGE_MATRIX_VERIFIED");
}
