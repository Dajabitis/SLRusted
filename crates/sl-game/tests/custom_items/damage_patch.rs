//! One real gameplay target, not a detour or an extra event.
//! See docs/SLFORGE-DAMAGE-PATCHES.md for the isolated opt-in managed run.
// Strict fixture mode (REV-0601): a missing fixture must fail instead of
// reporting a silent PASS; the default developer run still records the skip.
macro_rules! strict_fixture_missing {
    () => {{
        assert_ne!(
            std::env::var("SLRUSTED_STRICT_FIXTURES").as_deref(),
            Ok("1"),
            "missing fixture under SLRUSTED_STRICT_FIXTURES=1"
        );
        eprintln!("skipped: missing fixture");
    }};
}
use super::{Fixture, fixture, fixture_from};
use sl_game::damage::{DamageHandler, Outcome, translation};
use sl_game::slforge_sdk::{
    DamagePatch, DamagePatchError, DamagePrefix, Error, Game, Plugin, Plugins, Registration,
    Result as PluginResult,
};
use sl_plugin_api::{BeforeDamage, Cancellable};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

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
        strict_fixture_missing!();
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
