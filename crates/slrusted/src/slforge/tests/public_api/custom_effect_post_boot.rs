//! Existing post effects from real Session insertion/removal; no socket or fabricated event.
use super::*;
use sl_plugin_api::{
    BeforeCustomEffectApplied, Cancellable, CustomEffectApplied, CustomEffectRemoved,
};
use std::sync::Mutex;
const TYPE: &str = "fixture.effect.薬";
const OWNER: &str = "witness.local.custom-effect-post";
const FLAG: &str = "SLFORGE_PRIVATE_CUSTOM_EFFECT_POST";
fn path(k: &str) -> PathBuf {
    std::env::var_os(k).expect(k).into()
}

fn apply(f: &mut Harness, intensity: f32, duration: f32) -> Option<u64> {
    f.session.apply_custom_effect(
        PLAYER,
        TYPE,
        intensity,
        duration,
        0.0,
        "",
        &f.players,
        &mut f.server,
    )
}
fn cost(f: &Harness, wants: Option<&str>) {
    let costs: Vec<_> = f
        .runtime
        .take_cost_snapshot()
        .into_iter()
        .filter(|v| {
            matches!(
                v.operation.as_str(),
                "custom_effect_applied" | "custom_effect_removed"
            )
        })
        .collect();
    if let Some(op) = wants {
        let [v] = costs.as_slice() else {
            panic!("expected exactly one post cost");
        };
        assert_eq!(
            (
                v.plugin_id.as_str(),
                v.operation.as_str(),
                v.calls,
                v.rejections,
                v.dropped_records
            ),
            (OWNER, op, 1, 0, 0)
        );
    } else {
        assert!(costs.is_empty());
    }
}

#[test]
#[ignore = "pins required; installed real custom effect post facts without sockets"]
fn installed_custom_effect_post_uses_committed_native_instances() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let case = std::env::var("SLFORGE_CUSTOM_EFFECT_POST_CASE").expect("profile");
    assert_eq!(
        std::env::var(FLAG).ok().as_deref(),
        matches!(case.as_str(), "green" | "green-idle").then_some("1")
    );
    let log = path("SLFORGE_CUSTOM_EFFECT_POST_LOG");
    assert!(log.is_absolute() && !log.exists() && log.parent().unwrap().is_dir());
    let read = || std::fs::read_to_string(&log).unwrap();
    assert!(matches!(
        case.as_str(),
        "green" | "green-idle" | "green-off"
    ));
    let active = matches!(case.as_str(), "green");
    let (mut f, _) = Harness::with_map_options(false);
    let ply = f.connect();
    f.session.set_role(
        PLAYER,
        role::CLASS_D,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
        &mut rand::thread_rng(),
    );
    f.tick(0.01);
    f.session
        .register_custom_effect_type(TYPE, "fixture-native", 0.5)
        .unwrap();
    let epoch = f.session.plugin_player_incarnation(PLAYER);
    assert!(epoch > 0 && ply.net_id > 0);
    let actor = format!("{PLAYER};{};{};{epoch}", ply.net_id, ply.player_id);
    let trace = Arc::new(Mutex::new(Vec::new()));
    let sub1 = {
        let trace = trace.clone();
        f.server
            .plugin_events()
            .subscribe::<CustomEffectApplied>(move |v| {
                trace.lock().unwrap().push(format!(
                    "75;{};{};{};{};{};{};{};{}",
                    v.connection_id,
                    v.net_id,
                    v.player_id,
                    v.player_incarnation,
                    v.type_id,
                    v.instance_generation,
                    v.intensity,
                    v.duration
                ))
            })
            .unwrap()
    };
    let sub2 = {
        let trace = trace.clone();
        f.server
            .plugin_events()
            .subscribe::<CustomEffectRemoved>(move |v| {
                trace.lock().unwrap().push(format!(
                    "76;{};{};{};{};{};{};{}",
                    v.connection_id,
                    v.net_id,
                    v.player_id,
                    v.player_incarnation,
                    v.type_id,
                    v.instance_generation,
                    v.cause
                ))
            })
            .unwrap()
    };
    let veto = f
        .server
        .plugin_events()
        .subscribe_with_priority(None, 10, |v: &mut BeforeCustomEffectApplied| {
            if v.intensity == 4.0 {
                v.cancel();
            }
        })
        .unwrap();
    let mut managed = vec!["enable".to_owned()];
    let mut observed = 0;
    let mut check = |f: &Harness, phase: &str, expected: Option<(String, &str)>, live: bool| {
        let got = std::mem::take(&mut *trace.lock().unwrap());
        if let Some((row, op)) = expected {
            assert_eq!(got.as_slice(), std::slice::from_ref(&row));
            if live && active {
                managed.push(format!("typed;{row}"));
                observed += 1;
            }
            cost(f, (live && active).then_some(op));
            println!("CUSTOM_EFFECT_POST_NATIVE {phase};{row}");
        } else {
            assert!(got.is_empty(), "{phase}: rejected stimulus delivered");
            cost(f, None);
        }
        let text = read();
        let lines: Vec<_> = text.lines().collect();
        if live {
            assert_eq!(
                lines,
                managed.iter().map(String::as_str).collect::<Vec<_>>()
            );
        } else {
            let expected: Vec<_> = managed
                .iter()
                .map(String::as_str)
                .chain(std::iter::once("disable"))
                .collect();
            assert_eq!(lines, expected);
        }
    };
    assert!(apply(&mut f, 4.0, 5.0).is_none());
    assert!(
        f.session
            .custom_effect_generations(PLAYER, epoch, TYPE)
            .is_empty()
    );
    check(&f, "veto", None, true);
    let first = apply(&mut f, 2.0, 5.0).unwrap();
    assert_eq!(
        f.session
            .custom_effect_info(PLAYER, epoch, first)
            .unwrap()
            .1,
        2.0
    );
    check(
        &f,
        "manual-apply",
        Some((
            format!("75;{actor};{TYPE};{first};2;5"),
            "custom_effect_applied",
        )),
        true,
    );
    assert!(
        !f.session
            .remove_custom_effect(PLAYER, epoch.wrapping_add(1), first, &mut f.server)
    );
    check(&f, "stale", None, true);
    assert!(
        f.session
            .remove_custom_effect(PLAYER, epoch, first, &mut f.server)
    );
    assert!(f.session.custom_effect_info(PLAYER, epoch, first).is_none());
    check(
        &f,
        "manual-remove",
        Some((
            format!("76;{actor};{TYPE};{first};0"),
            "custom_effect_removed",
        )),
        true,
    );
    assert!(
        !f.session
            .remove_custom_effect(PLAYER, epoch, first, &mut f.server)
    );
    check(&f, "already-removed", None, true);
    let second = apply(&mut f, 3.0, 1.0).unwrap();
    assert_ne!(second, first);
    check(
        &f,
        "timed-apply",
        Some((
            format!("75;{actor};{TYPE};{second};3;1"),
            "custom_effect_applied",
        )),
        true,
    );
    f.tick(0.25);
    assert!(
        f.session
            .custom_effect_info(PLAYER, epoch, second)
            .is_some()
    );
    check(&f, "before-expiry", None, true);
    f.tick(1.0);
    assert!(
        f.session
            .custom_effect_info(PLAYER, epoch, second)
            .is_none()
    );
    check(
        &f,
        "expire",
        Some((
            format!("76;{actor};{TYPE};{second};1"),
            "custom_effect_removed",
        )),
        true,
    );
    f.tick(0.1);
    check(&f, "drain-repeat", None, true);
    f.runtime.shutdown_with_bus(f.server.plugin_events());
    assert!(f.runtime.shutdown && f.runtime.greenfield.is_none());
    let third = apply(&mut f, 2.0, 5.0).unwrap();
    check(
        &f,
        "after-stop-apply",
        Some((
            format!("75;{actor};{TYPE};{third};2;5"),
            "custom_effect_applied",
        )),
        false,
    );
    assert!(
        f.session
            .remove_custom_effect(PLAYER, epoch, third, &mut f.server)
    );
    check(
        &f,
        "after-stop-remove",
        Some((
            format!("76;{actor};{TYPE};{third};0"),
            "custom_effect_removed",
        )),
        false,
    );
    for id in [sub1, sub2, veto] {
        assert!(f.server.plugin_events().unsubscribe(id));
    }
    println!("CUSTOM_EFFECT_POST_COSTS {observed}");
    println!("CUSTOM_EFFECT_POST_INSTALLED case={case}");
}
