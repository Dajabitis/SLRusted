//! Installed #77 comparison: the genuine Session heals before it dispatches the same due tick.
use super::*;
use sl_config::slforge::ManagedBackend;
use sl_plugin_api::{CustomEffectRemoved, CustomEffectTicked, PlayerHealed};
use std::sync::Mutex;

const EFFECT: &str = "fixture.tick.薬";
const PLUGIN: &str = "witness.local.custom-effect-tick";
const HEAL_COST: &str = "player_healed";
const TICK_COST: &str = "custom_effect_ticked";
const END_COST: &str = "custom_effect_removed";

fn cost(f: &Harness, expected: &[&str]) {
    let mut matched = Vec::new();
    for row in f.runtime.take_cost_snapshot() {
        if matches!(row.operation.as_str(), HEAL_COST | TICK_COST | END_COST) {
            assert_eq!(row.plugin_id, PLUGIN);
            assert_eq!((row.calls, row.rejections, row.dropped_records), (1, 0, 0));
            matched.push(row.operation);
        }
    }
    matched.sort_unstable();
    let mut expected = expected.to_vec();
    expected.sort_unstable();
    assert_eq!(
        matched.iter().map(String::as_str).collect::<Vec<_>>(),
        expected
    );
}

fn bits(v: f32) -> String {
    format!("{:08X}", v.to_bits())
}

fn add_effect(f: &mut Harness, duration: f32) -> u64 {
    f.session
        .apply_custom_effect(
            PLAYER,
            EFFECT,
            2.0,
            duration,
            8.0,
            "",
            &f.players,
            &mut f.server,
        )
        .expect("valid real native effect application")
}

#[test]
#[ignore = "one process per case; exact installed Host/SDK2 and data pins required"]
fn installed_tick_interest_changes_during_real_heal() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let case = std::env::var("SLFORGE_CUSTOM_EFFECT_TICK_NAMED_CASE").unwrap();
    let (backend, change, watches_tick, flag) = match case.as_str() {
        "add" => (ManagedBackend::Named, "add", true, None),
        "dispose" => (ManagedBackend::Named, "dispose", false, None),
        "idle" => (ManagedBackend::Named, "idle", false, None),
        "green-add" => (ManagedBackend::Greenfield, "add", true, Some("1")),
        "green-dispose" => (ManagedBackend::Greenfield, "dispose", false, Some("1")),
        "green-idle" => (ManagedBackend::Greenfield, "idle", false, Some("1")),
        "green-off" => (ManagedBackend::Greenfield, "add", false, None),
        _ => panic!("unsupported #77 fixture case {case}"),
    };
    let watches_heal = change != "idle";
    assert_eq!(
        std::env::var_os("SLFORGE_PRIVATE_CUSTOM_EFFECT_TICK").as_deref(),
        flag.map(std::ffi::OsStr::new),
        "Only enabled Greenfield cases offer a tick"
    );
    assert_eq!(
        std::env::var_os("SLFORGE_PRIVATE_CUSTOM_EFFECT_POST").as_deref(),
        (backend == ManagedBackend::Greenfield).then(|| std::ffi::OsStr::new("1")),
        "Keep the earlier Removed route offered separately in every live Greenfield arm"
    );
    let entry = if watches_heal {
        "CustomEffectTickNamedWitness"
    } else {
        "IdleCustomEffectTickNamedWitness"
    };
    super::cassie_radio_installed_case::assert_manifest(
        PLUGIN,
        "CustomEffectTickNamedWitness.dll",
        entry,
    );
    let log = PathBuf::from(std::env::var_os("SLFORGE_CUSTOM_EFFECT_TICK_NAMED_LOG").unwrap());
    assert!(log.is_absolute() && !log.exists() && log.parent().unwrap().is_dir());
    let data = PathBuf::from(std::env::var_os("SLRUSTED_TEST_DATA").expect("pinned PB1 assets"));
    assert!(data.is_absolute() && data.is_dir(), "no fallback game data");
    let read = || std::fs::read_to_string(&log).unwrap();
    let (mut f, _) = Harness::with_managed_backend(false, backend);
    match backend {
        ManagedBackend::Named => {
            assert!(
                f.runtime.host.as_ref().is_some_and(|host| host.is_active())
                    && f.runtime.greenfield.is_none()
            );
        }
        ManagedBackend::Greenfield => {
            assert!(
                f.runtime.greenfield.is_some() && f.runtime.host.is_none(),
                "must not fall back"
            );
        }
    }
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
    assert_eq!(f.session.role(PLAYER).unwrap().role, role::CLASS_D);
    f.tick(0.0);
    assert!(f.health() > 20.0);
    assert!(
        f.session
            .set_health(PLAYER, 20.0, &f.players, &mut f.server, f.now)
    );
    let startup = if change == "dispose" {
        "enable\ninterest;initial-installed\n"
    } else {
        "enable\n"
    };
    assert_eq!(read(), startup);
    let epoch = f.session.plugin_player_incarnation(PLAYER);
    assert!(epoch > 0 && player.net_id > 0);
    let actor = format!("{PLAYER};{};{};{epoch}", player.net_id, player.player_id);
    assert!(
        f.session
            .apply_custom_effect(PLAYER, EFFECT, 2.0, 1.0, 8.0, "", &f.players, &mut f.server,)
            .is_none(),
        "the live player cannot receive an unregistered effect"
    );
    f.session
        .register_custom_effect_type(EFFECT, "fixture-native", 0.5)
        .unwrap();

    // These are actual independent native listeners on the stock EventBus.
    // They never touch managed subscriptions or manually emit events.
    let native = Arc::new(Mutex::new(Vec::new()));
    let heal = {
        let log = Arc::clone(&native);
        f.server
            .plugin_events()
            .subscribe::<PlayerHealed>(move |v| {
                log.lock().unwrap().push(format!(
                    "8;{};{};{};{};{};{}",
                    v.connection_id,
                    v.net_id,
                    v.player_id,
                    v.player_incarnation,
                    bits(v.amount),
                    bits(v.health_after)
                ));
            })
            .unwrap()
    };
    let tick = {
        let log = Arc::clone(&native);
        f.server
            .plugin_events()
            .subscribe::<CustomEffectTicked>(move |v| {
                log.lock().unwrap().push(format!(
                    "77;{};{};{};{};{};{};{};{}",
                    v.connection_id,
                    v.net_id,
                    v.player_id,
                    v.player_incarnation,
                    v.type_id,
                    v.instance_generation,
                    bits(v.intensity),
                    bits(v.remaining)
                ));
            })
            .unwrap()
    };
    let end = {
        let log = Arc::clone(&native);
        f.server
            .plugin_events()
            .subscribe::<CustomEffectRemoved>(move |v| {
                log.lock().unwrap().push(format!(
                    "76;{};{};{};{};{};{};{}",
                    v.connection_id,
                    v.net_id,
                    v.player_id,
                    v.player_incarnation,
                    v.type_id,
                    v.instance_generation,
                    v.cause
                ));
            })
            .unwrap()
    };
    let actual_heal = |amount, health| format!("8;{actor};{};{}", bits(amount), bits(health));
    let heal_row = |health| actual_heal(4.0, health);
    let tick_row = |generation, left| {
        format!(
            "77;{actor};{EFFECT};{generation};{};{}",
            bits(2.0),
            bits(left)
        )
    };
    let end_row = |generation| format!("76;{actor};{EFFECT};{generation};1");
    let expect_native = |phase: &str, expected: &[String]| {
        let actual = std::mem::take(&mut *native.lock().unwrap());
        assert_eq!(actual, expected, "{phase}: real native trace");
        for row in actual {
            println!("CUSTOM_EFFECT_TICK_STOCK_NATIVE {phase};{row}");
        }
    };
    let mut managed = startup.lines().map(str::to_owned).collect::<Vec<_>>();
    let expect_managed = |rows: &[String]| {
        assert_eq!(
            read().lines().collect::<Vec<_>>(),
            rows.iter().map(String::as_str).collect::<Vec<_>>()
        );
    };

    let first = add_effect(&mut f, 1.0);
    let expected_effect = |remaining| (EFFECT.to_owned(), 2.0, remaining, 8.0, String::new());
    assert_eq!(
        f.session.custom_effect_info(PLAYER, epoch, first),
        Some(expected_effect(1.0))
    );
    f.tick(0.25);
    expect_native("not-due", &[]);
    expect_managed(&managed);
    assert_eq!(f.health(), 20.0);
    cost(&f, &[]);

    assert_eq!(
        f.session.custom_effect_info(PLAYER, epoch, first),
        Some(expected_effect(0.75))
    );

    f.tick(0.25); // First interval, handoff occurs synchronously within this tick's heal.
    assert_eq!(f.health(), 24.0);
    assert_eq!(
        f.session.custom_effect_info(PLAYER, epoch, first),
        Some(expected_effect(0.5))
    );
    expect_native("first-due", &[heal_row(24.0), tick_row(first, 0.5)]);
    if watches_heal {
        managed.push(heal_row(24.0));
        managed.push(format!("interest;{change}"));
    }
    if watches_tick {
        managed.push(tick_row(first, 0.5));
    }
    expect_managed(&managed);
    cost(
        &f,
        if watches_tick {
            &[HEAL_COST, TICK_COST]
        } else if watches_heal {
            &[HEAL_COST]
        } else {
            &[]
        },
    );

    f.tick(0.5); // Exact second interval and expiry: heal -> zero-remaining tick -> removed.
    assert_eq!(f.health(), 28.0);
    assert!(f.session.custom_effect_info(PLAYER, epoch, first).is_none());
    expect_native(
        "final-due",
        &[heal_row(28.0), tick_row(first, 0.0), end_row(first)],
    );
    if watches_heal {
        managed.push(heal_row(28.0));
    }
    if watches_tick {
        managed.push(tick_row(first, 0.0));
    }
    if watches_heal {
        managed.push(end_row(first));
    }
    expect_managed(&managed);
    cost(
        &f,
        if watches_tick {
            &[HEAL_COST, TICK_COST, END_COST]
        } else if watches_heal {
            &[HEAL_COST, END_COST]
        } else {
            &[]
        },
    );

    f.tick(0.0);
    expect_native("quiet", &[]);
    expect_managed(&managed);
    cost(&f, &[]);

    // Genuine fractional final phase: expires before its first due periodic
    // tick, but the stock engine accrues and applies the remaining 2 HP.
    // The common case still has a live listener; absence is not due to routing.
    let fractional = add_effect(&mut f, 0.25);
    assert_ne!(fractional, first);
    f.tick(0.25);
    assert_eq!(f.health(), 30.0);
    assert!(
        f.session
            .custom_effect_info(PLAYER, epoch, fractional)
            .is_none()
    );
    expect_native(
        "expired-without-due-tick",
        &[actual_heal(2.0, 30.0), end_row(fractional)],
    );
    if watches_heal {
        managed.push(actual_heal(2.0, 30.0));
        managed.push(end_row(fractional));
    }
    expect_managed(&managed);
    cost(
        &f,
        if watches_heal {
            &[HEAL_COST, END_COST]
        } else {
            &[]
        },
    );
    f.tick(0.0);
    expect_native("fractional-redrain-quiet", &[]);
    expect_managed(&managed);
    cost(&f, &[]);

    f.runtime.shutdown_with_bus(f.server.plugin_events());
    assert!(f.runtime.shutdown && f.runtime.host.is_none() && f.runtime.greenfield.is_none());
    managed.push("disable".to_owned());
    let retained = add_effect(&mut f, 0.5);
    assert_ne!(retained, first);
    f.tick(0.5);
    assert_eq!(f.health(), 34.0);
    assert!(
        f.session
            .custom_effect_info(PLAYER, epoch, retained)
            .is_none()
    );
    expect_native(
        "retired-due",
        &[heal_row(34.0), tick_row(retained, 0.0), end_row(retained)],
    );
    expect_managed(&managed);
    cost(&f, &[]);
    for id in [heal, tick, end] {
        assert!(f.server.plugin_events().unsubscribe(id));
    }
    println!(
        "CUSTOM_EFFECT_TICK_INSTALLED_PASS case={case} native_ticks=3 managed_tick_costs={} fractional_expiry_no_tick=1 ffi=unmeasured zero_copy=unmeasured",
        if watches_tick { 2 } else { 0 }
    );
}
