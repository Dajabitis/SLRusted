//! Opt-in paired SDK costs; this allocator is only in the custom_items test binary.
//! Neither event is a fake callback: both handlers register on MirrorServer's real bus.
//! A manually dispatched event isolates dispatch from the rest of the combat simulation.
use super::{Fixture, fixture};
use sl_game::players::PlayerHandle;
use sl_game::slforge_sdk::{Game, Player, Plugin, Plugins, Registration, Result as PluginResult};
use sl_plugin_api::BeforeDamage;
use slforge_modules::{GameApp, GameModule, ModuleContext};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::hint::black_box;
use std::time::Instant;

thread_local! {
    pub(super) static COUNTS: Cell<Option<(u64, u64)>> = const { Cell::new(None) };
}

fn record(ptr: *mut u8, size: usize) {
    if !ptr.is_null() {
        let _ = COUNTS.try_with(|cell| {
            if let Some((requests, bytes)) = cell.get() {
                cell.set(Some((
                    requests.wrapping_add(1),
                    bytes.wrapping_add(size as u64),
                )));
            }
        });
    }
}

struct Counter;

// SAFETY: unmodified pointer/layout pairs go to System. The counters use
// constant-initialized, non-allocating TLS and never unwind on thread exit.
unsafe impl GlobalAlloc for Counter {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc(layout) };
        record(ptr, layout.size());
        ptr
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc_zeroed(layout) };
        record(ptr, layout.size());
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        let ptr = unsafe { System.realloc(ptr, layout, size) };
        record(ptr, size);
        ptr
    }
}

#[global_allocator]
static ALLOCATOR: Counter = Counter;

// dx-begin:rs-old
struct LegacyHalf;

impl GameModule for LegacyHalf {
    fn id(&self) -> &str {
        "dx-half"
    }

    fn version(&self) -> u32 {
        1
    }

    fn register(&self, cx: &mut ModuleContext<'_>) -> Result<(), String> {
        cx.subscribe::<BeforeDamage>(|ev| {
            if ev.damage() > 0.0 {
                ev.set_damage(ev.damage() * 0.5);
            }
        })
    }
}
// dx-end:rs-old

// dx-begin:rs-new
struct PublicHalf;

impl Plugin for PublicHalf {
    const ID: &'static str = "dx-half";

    fn register(&self, cx: &mut Registration<'_>) -> PluginResult<()> {
        cx.on_hurting(|ev| {
            if ev.damage() > 0.0 {
                ev.set_damage(ev.damage() * 0.5)?;
            }
            Ok(())
        })
    }
}
// dx-end:rs-new

// dx-begin:rs-health-old
fn legacy_health(f: &Fixture, conn: i32, player: PlayerHandle, incarnation: u64) -> Option<f32> {
    if incarnation == 0
        || f.session.plugin_player_incarnation(conn) != incarnation
        || f.players.get(conn) != Some(player)
    {
        return None;
    }
    f.session.health(conn).map(|h| h.health)
}
// dx-end:rs-health-old

// dx-begin:rs-health-new
fn public_health(game: &Game<'_>, player: Player) -> Option<f32> {
    player.health(game).ok()
}
// dx-end:rs-health-new

const N: u32 = 100_000;
const REPS: usize = 7;

fn run(n: u32, op: &mut impl FnMut() -> f32) -> f32 {
    let mut sink = 0.0;
    for _ in 0..n {
        sink += black_box(op());
    }
    black_box(sink)
}

fn paired(label: &str, mut old: impl FnMut() -> f32, mut new: impl FnMut() -> f32, expected: f32) {
    assert_eq!(old(), expected);
    assert_eq!(new(), expected);
    assert_eq!(run(10_000, &mut old), run(10_000, &mut new));
    let mut timings = [[0.0; 2]; REPS];
    let mut counts = [(0_u64, 0_u64); 2];
    for (rep, row) in timings.iter_mut().enumerate() {
        for version in [rep % 2, 1 - rep % 2] {
            let start = Instant::now();
            let sink = if version == 0 {
                run(N, &mut old)
            } else {
                run(N, &mut new)
            };
            row[version] = start.elapsed().as_secs_f64() * 1e9 / f64::from(N);
            assert_eq!(sink, expected * N as f32);
        }
    }
    // A separate pass counts successful alloc/alloc_zeroed/realloc requests
    // and requested bytes (full new size for realloc, not the net heap delta).
    for (version, pair) in counts.iter_mut().enumerate() {
        COUNTS.with(|c| c.set(Some((0, 0))));
        let sink = if version == 0 {
            run(N, &mut old)
        } else {
            run(N, &mut new)
        };
        *pair = COUNTS.with(|c| c.take().unwrap());
        assert_eq!(sink, expected * N as f32);
    }
    for (i, version) in ["old", "new"].into_iter().enumerate() {
        let mut nanos = timings.map(|row| row[i]);
        nanos.sort_by(f64::total_cmp);
        let (requests, bytes) = counts[i];
        println!(
            "SLFORGE_DX_RUST workload={label} version={version} debug_assertions={} n={N} reps={REPS} median_ns={:.2} min_ns={:.2} max_ns={:.2} requests_per_op={:.6} bytes_per_op={:.6}",
            cfg!(debug_assertions),
            nanos[REPS / 2],
            nanos[0],
            nanos[REPS - 1],
            requests as f64 / f64::from(N),
            bytes as f64 / f64::from(N)
        );
    }
}

fn dispatch(f: &mut Fixture, damage: f32) -> f32 {
    let mut event = BeforeDamage::new(1, None, black_box(damage));
    f.server.plugin_events().dispatch(&mut event);
    event.damage()
}

#[test]
#[ignore = "opt-in paired Rust public API microbenchmark; requires extracted data"]
fn paired_public_api() {
    let mut old = fixture().expect("strict real game fixture");
    let mut new = fixture().expect("strict real game fixture");
    let mut app = GameApp::default();
    app.register_module_with_bus(&LegacyHalf, Some(old.server.plugin_events()))
        .unwrap();
    let mut plugins = Plugins::default();
    {
        let mut game = Game::new(
            &mut new.session,
            &new.players,
            &mut new.world,
            &mut new.server,
            new.now,
        );
        plugins.load(&mut game, PublicHalf).unwrap();
    }
    for f in [&mut old, &mut new] {
        assert_eq!(dispatch(f, -1.0), -1.0);
        assert_eq!(dispatch(f, 0.0), 0.0);
        assert_eq!(dispatch(f, 12.0), 6.0);
    }
    paired(
        "one_before_damage",
        || dispatch(&mut old, 20.0),
        || dispatch(&mut new, 20.0),
        10.0,
    );
    // Resolve once on both sides. The live read still verifies net ID, player ID
    // and incarnation on every iteration; no cached health or ID-only shortcut.
    let handle = old.players.get(1).unwrap();
    let inc = old.session.plugin_player_incarnation(1);
    let id = new.players.get(1).unwrap().player_id;
    let mut game = Game::new(
        &mut new.session,
        &new.players,
        &mut new.world,
        &mut new.server,
        new.now,
    );
    let player = game.player(id).unwrap();
    paired(
        "checked_health_read",
        || {
            let (conn, snapshot, epoch) = black_box((1, handle, inc));
            legacy_health(black_box(&old), conn, snapshot, epoch).unwrap()
        },
        || public_health(black_box(&game), black_box(player)).unwrap(),
        100.0,
    );
    assert_eq!(plugins.callback_failures(), 0);
    plugins.shutdown(&mut game);
    assert!(app.unregister_module_with_bus("dx-half", old.server.plugin_events()));
    for f in [&mut old, &mut new] {
        assert_eq!(
            dispatch(f, 20.0),
            20.0,
            "handler still live after retirement"
        );
    }
    println!("SLFORGE_DX_RUST_VERIFIED");
}
