//! Prospective installed proof over actual Session state; no synthetic event dispatch.
use super::*;
use sl_plugin_api::{BeforeCustomEffectApplied, Cancellable, CustomEffectApplied};

const TYPE: &str = "probe:regen";

fn apply(f: &mut Harness, intensity: f32, duration: f32, heal: f32) -> Option<u64> {
    f.session.apply_custom_effect(
        PLAYER,
        TYPE,
        intensity,
        duration,
        heal,
        "witness-state",
        &f.players,
        &mut f.server,
    )
}

#[test]
#[ignore = "one process per exact managed product, requires pinned PB1 assets"]
fn installed_before_custom_effect_applied_preserves_real_commit() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let case = std::env::var("SLFORGE_BEFORE_CUSTOM_EFFECT_CASE").expect("arm");
    assert!(matches!(
        case.as_str(),
        "green" | "green-item" | "idle" | "off" | "fault"
    ));
    let request = matches!(case.as_str(), "green" | "green-item" | "idle" | "fault");
    assert_eq!(
        std::env::var("SLFORGE_PRIVATE_BEFORE_CUSTOM_EFFECT")
            .ok()
            .as_deref(),
        request.then_some("1")
    );
    assert_eq!(
        std::env::var("SLFORGE_PRIVATE_ITEM_USE_COMPLETED")
            .ok()
            .as_deref(),
        (case == "green-item").then_some("1")
    );
    let log = PathBuf::from(std::env::var_os("SLFORGE_BEFORE_CUSTOM_EFFECT_LOG").unwrap());
    assert!(log.is_absolute() && !log.exists() && log.parent().unwrap().is_dir());
    let read = || std::fs::read_to_string(&log).unwrap();

    let delivered = matches!(case.as_str(), "green" | "green-item" | "fault");
    let (mut f, _) = Harness::with_map_options(false);
    let offer = f
        .runtime
        .greenfield
        .as_ref()
        .and_then(|owner| owner.before_custom_effect_test_offer());
    assert_eq!(
        offer,
        match case.as_str() {
            "green-item" => Some((304, true, true)),
            "green" | "idle" | "fault" => Some((304, true, false)),
            _ => Some((56, false, false)),
        }
    );
    assert_eq!(read().lines().collect::<Vec<_>>(), ["enable"]);
    f.connect();
    f.session.set_role(
        PLAYER,
        role::CLASS_D,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
        &mut rand::thread_rng(),
    );
    f.tick(0.0);
    assert!(
        f.session
            .set_health(PLAYER, 20.0, &f.players, &mut f.server, f.now)
    );
    f.session
        .register_custom_effect_type(TYPE, "fixture-native", 0.5)
        .unwrap();
    let incidence = f.session.plugin_player_incarnation(PLAYER);
    assert!(incidence > 0);
    let handle = f.players.get(PLAYER).unwrap();
    let actor = format!(
        "{PLAYER};{};{};{incidence}",
        handle.net_id, handle.player_id
    );
    let veto = f
        .server
        .plugin_events()
        .subscribe_with_priority(None, 10, |e: &mut BeforeCustomEffectApplied| {
            if e.intensity == 4.0 {
                e.cancel();
            }
        })
        .unwrap();
    let after_decision = Arc::new(Mutex::new(Vec::new()));
    let recorded = after_decision.clone();
    let observe = f
        .server
        .plugin_events()
        .subscribe_with_priority(None, -10, move |e: &mut BeforeCustomEffectApplied| {
            recorded.lock().unwrap().push((
                e.intensity,
                e.duration,
                e.heal_per_sec,
                e.is_cancelled(),
            ));
        })
        .unwrap();
    let applied = Arc::new(Mutex::new(Vec::new()));
    let record = applied.clone();
    let applied_sub = f
        .server
        .plugin_events()
        .subscribe::<CustomEffectApplied>(move |e| {
            record
                .lock()
                .unwrap()
                .push((e.instance_generation, e.intensity, e.duration));
        })
        .unwrap();
    assert!(apply(&mut f, f32::NAN, 1.0, 0.0).is_none());
    assert!(apply(&mut f, 1.0, 0.0, 0.0).is_none());
    assert_eq!(read().lines().collect::<Vec<_>>(), ["enable"]);
    let generation = apply(&mut f, 2.0, 1.0, 2.0).unwrap();
    let (wanted_intensity, wanted_duration, wanted_heal) = if delivered {
        (20.0, 2.0, 8.0)
    } else {
        (2.0, 1.0, 2.0)
    };
    assert_eq!(
        f.session.custom_effect_info(PLAYER, incidence, generation),
        Some((
            TYPE.to_owned(),
            wanted_intensity,
            wanted_duration,
            wanted_heal,
            "witness-state".into()
        ))
    );
    let maybe = apply(&mut f, 3.0, 1.0, 0.0);
    assert_eq!(maybe.is_some(), !delivered || case == "fault");
    if let Some(g) = maybe {
        assert_eq!(
            f.session.custom_effect_info(PLAYER, incidence, g),
            Some((TYPE.to_owned(), 3.0, 1.0, 0.0, "witness-state".into()))
        );
    }
    assert!(
        apply(&mut f, 4.0, 1.0, 0.0).is_none(),
        "prior native veto must remain"
    );
    let accepted_reply = delivered && case != "fault";
    assert_eq!(
        &*after_decision.lock().unwrap(),
        &[
            (wanted_intensity, wanted_duration, wanted_heal, false),
            (
                3.0,
                1.0,
                if accepted_reply { 7.0 } else { 0.0 },
                accepted_reply
            ),
            (4.0, if accepted_reply { 3.0 } else { 1.0 }, 0.0, true),
        ]
    );
    let mut expected = vec![(generation, wanted_intensity, wanted_duration)];
    if let Some(g) = maybe {
        expected.push((g, 3.0, 1.0));
    }
    assert_eq!(&*applied.lock().unwrap(), &expected);
    f.tick(0.5);
    assert_eq!(f.health(), 20.0 + wanted_heal * 0.5);
    assert_eq!(
        crate::slforge::greenfield::take_before_custom_effect_injections(),
        if case == "fault" { 2 } else { 0 }
    );
    let calls = f
        .runtime
        .take_cost_snapshot()
        .into_iter()
        .filter(|c| c.operation == "before_custom_effect_applied")
        .collect::<Vec<_>>();
    if delivered {
        assert_eq!(calls.len(), 1);
        assert_eq!(
            (
                calls[0].plugin_id.as_str(),
                calls[0].calls,
                calls[0].rejections,
                calls[0].dropped_records
            ),
            ("witness.local.before-custom-effect", 3, 0, 0)
        );
    } else {
        assert!(calls.is_empty());
    }

    let mut lines = vec!["enable".to_owned()];
    if delivered {
        lines.extend([
            format!("typed;{actor};{TYPE};2;False"),
            "TryGetPlayer:denied".to_owned(),
            "GetPlayer:denied".to_owned(),
            "typed-throw".to_owned(),
            "after;20;False".to_owned(),
            format!("typed;{actor};{TYPE};3;False"),
            "after;3;True".to_owned(),
            "after-throw".to_owned(),
            format!("typed;{actor};{TYPE};4;True"),
            "after;4;True".to_owned(),
        ]);
    }
    assert_eq!(
        read().lines().collect::<Vec<_>>(),
        lines.iter().map(String::as_str).collect::<Vec<_>>()
    );
    f.tick(3.0);
    assert!(
        f.session
            .custom_effect_generations(PLAYER, incidence, TYPE)
            .is_empty()
    );
    f.runtime.shutdown_with_bus(f.server.plugin_events());
    assert!(f.runtime.shutdown && f.runtime.greenfield.is_none());
    lines.push("disable".to_owned());
    let post = apply(&mut f, 2.0, 1.0, 2.0).unwrap();
    assert_eq!(
        f.session
            .custom_effect_info(PLAYER, incidence, post)
            .unwrap()
            .1,
        2.0
    );
    assert!(f.runtime.take_cost_snapshot().is_empty());
    assert_eq!(
        read().lines().collect::<Vec<_>>(),
        lines.iter().map(String::as_str).collect::<Vec<_>>()
    );
    for id in [veto, observe, applied_sub] {
        assert!(f.server.plugin_events().unsubscribe(id));
    }
    println!(
        "BEFORE_CUSTOM_EFFECT_PASS case={case} delivered={delivered} committed={}",
        expected.len()
    );
}
