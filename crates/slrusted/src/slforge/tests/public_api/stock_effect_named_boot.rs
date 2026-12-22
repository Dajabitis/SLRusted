//! Committed stock effect changes across the installed Greenfield boundary.
use super::*;
use sl_plugin_api::EffectStateChanged;
use std::sync::Mutex;
const NAME: &str = "MovementBoost";
const WITNESS: &str = "witness.local.stock-effect";
fn effect(f: &mut Harness, name: &str, intensity: u8, secs: f32) -> bool {
    f.session.plugin_set_effect(
        PLAYER,
        name,
        intensity,
        secs,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
    )
}

#[test]
#[ignore = "requires exact managed products and pinned stock Session data; no sockets"]
fn installed_stock_effect_changed_named_control() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let p = PathBuf::from(std::env::var_os("SLFORGE_STOCK_EFFECT_LOG").unwrap());
    assert!(p.is_absolute() && !p.exists() && p.parent().unwrap().is_dir());
    let read = || std::fs::read_to_string(&p).unwrap();
    let case = std::env::var("SLFORGE_STOCK_EFFECT_CASE").expect("explicit installed arm");
    assert!(matches!(case.as_str(), "green" | "idle" | "off"));
    let requested = matches!(case.as_str(), "green" | "idle");
    assert_eq!(
        std::env::var("SLFORGE_PRIVATE_STOCK_EFFECT_STATE")
            .ok()
            .as_deref(),
        requested.then_some("1")
    );
    let delivers = case == "green";

    let (mut f, _) = Harness::with_map_options(false);
    assert!(f.runtime.greenfield.is_some());
    let player = f.connect();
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
    let epoch = f.session.plugin_player_incarnation(PLAYER);
    assert!(epoch > 0 && player.net_id > 0);
    let trace = Arc::new(Mutex::new(Vec::new()));
    let native = trace.clone();
    let sub = f
        .server
        .plugin_events()
        .subscribe::<EffectStateChanged>(move |v| {
            if v.effect_name == NAME {
                native.lock().unwrap().push(format!(
                    "{};{};{};{};{};{};{}",
                    v.connection_id,
                    v.net_id,
                    v.player_id,
                    v.player_incarnation,
                    v.effect_name,
                    v.intensity,
                    u8::from(v.enabled)
                ));
            }
        })
        .unwrap();
    let _ = f.runtime.take_cost_snapshot();
    let mut lines = vec!["enable".to_owned()];
    let mut calls = 0;
    let mut check = |f: &Harness, phase: &str, intensity: u8, edge: bool, live: bool| {
        assert_eq!(
            f.session.plugin_effect_intensity(PLAYER, NAME),
            Some(intensity),
            "{phase}"
        );
        let got = std::mem::take(&mut *trace.lock().unwrap());
        if edge {
            let row = format!(
                "{PLAYER};{};{};{epoch};{NAME};{intensity};{}",
                player.net_id,
                player.player_id,
                u8::from(intensity > 0)
            );
            assert_eq!(got.as_slice(), std::slice::from_ref(&row), "{phase}");
            println!("STOCK_EFFECT_NATIVE {phase};{row}");
            if live && delivers {
                lines.push(format!("typed;{row}"));
                calls += 1;
            }
        } else {
            assert!(got.is_empty(), "{phase} generated a spurious edge");
            println!("STOCK_EFFECT_SILENT {phase}");
        }
        let costs: Vec<_> = f
            .runtime
            .take_cost_snapshot()
            .into_iter()
            .filter(|c| c.operation == "effect_changed")
            .collect();
        if live && edge && delivers {
            let [cost] = costs.as_slice() else {
                panic!("{phase}: expected exactly one managed cost");
            };
            assert_eq!(
                (
                    cost.plugin_id.as_str(),
                    cost.calls,
                    cost.rejections,
                    cost.dropped_records
                ),
                (WITNESS, 1, 0, 0)
            );
        } else {
            assert!(costs.is_empty());
        }
        let logged = read();
        let wanted: Vec<_> = lines
            .iter()
            .map(String::as_str)
            .chain((!live).then_some("disable"))
            .collect();
        assert_eq!(logged.lines().collect::<Vec<_>>(), wanted);
    };
    assert!(!effect(&mut f, "not-a-stock-effect", 15, 1.0));
    check(&f, "unknown", 0, false, true);
    assert!(effect(&mut f, NAME, 25, 1.0));
    check(&f, "apply", 25, true, true);
    f.tick(0.5);
    assert!(effect(&mut f, NAME, 25, 3.0));
    check(&f, "same-intensity-refresh", 25, false, true);
    f.tick(0.75); // Past original deadline, still before refreshed deadline.
    check(&f, "old-deadline", 25, false, true);
    assert!(effect(&mut f, NAME, 35, 3.0));
    check(&f, "intensity-change", 35, true, true);
    assert!(effect(&mut f, NAME, 0, 0.0));
    check(&f, "active-clear", 0, true, true);
    assert!(effect(&mut f, NAME, 0, 0.0));
    check(&f, "already-clear", 0, false, true);
    assert!(effect(&mut f, NAME, 12, 1.0));
    check(&f, "timed-apply", 12, true, true);
    f.tick(0.5);
    check(&f, "before-expiry", 12, false, true);
    f.tick(0.75);
    check(&f, "expiry", 0, true, true);
    f.tick(0.125);
    check(&f, "after-expiry-redrain", 0, false, true);
    f.runtime.shutdown_with_bus(f.server.plugin_events());
    assert!(f.runtime.shutdown && f.runtime.greenfield.is_none());
    assert!(effect(&mut f, NAME, 10, 1.0));
    check(&f, "retired-native-only", 10, true, false);
    assert!(f.server.plugin_events().unsubscribe(sub));
    println!("STOCK_EFFECT_COSTS {calls}");
    println!("STOCK_EFFECT_PASS case={case}");
}
