//! Jailbird server actions against the extracted prefab: the charge hold validation, melee
//! and charge swings, wear from the deterioration curves, the broken-charge explosion and
//! SCP-914 Coarse/Fine usage.

use std::path::Path;

use mirror_proto::NetworkWriter;
use sl_game::firearms::{AddReason, Effect};
use sl_game::inventory::{Inventories, ItemData, item};
use sl_game::jailbird::{JailbirdEvent, msg, wear};
use sl_game::waypoints::RelativePosition;

fn inventories() -> Option<Inventories> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/world/items.json");
    if !path.exists() {
        eprintln!("skipped: extracted items.json missing");
        return None;
    }
    let data = ItemData::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
    Some(Inventories::new(data))
}

/// An AttackPerformed payload: owner position, identity camera, no claimed targets.
fn attack_cmd() -> Vec<u8> {
    let mut w = NetworkWriter::new();
    w.write_u8(msg::ATTACK_PERFORMED);
    RelativePosition::NONE.write(&mut w);
    for c in [0.0f32, 0.0, 0.0, 1.0] {
        w.write_f32(c);
    }
    w.write_u8(0);
    w.into_bytes()
}

fn header(serial: u16, inv: &mut Inventories, h: u8, now: f64) -> Vec<Effect> {
    inv.jailbirds.on_command(serial, &[h], now).unwrap()
}

#[test]
fn jailbird_charge_requires_the_ready_hold() {
    let Some(mut inv) = inventories() else {
        return;
    };
    let serial = 31;
    inv.jailbirds.on_added(serial, AddReason::AdminCommand);
    inv.jailbirds.on_equipped(serial, 0.0);
    // ChargeStarted without a load: failed.
    let out = header(serial, &mut inv, msg::CHARGE_STARTED, 0.5);
    assert!(out.iter().any(|e| matches!(e, Effect::SerialRpc { payload, .. } if payload.first() == Some(&msg::CHARGE_FAILED))));
    // Hold for 2.3 s (the ready time), then start: accepted, resetTime = now + 1.2.
    header(serial, &mut inv, msg::CHARGE_LOAD_TRIGGERED, 1.0);
    let out = header(serial, &mut inv, msg::CHARGE_STARTED, 3.3);
    assert!(
        out.iter().any(|e| matches!(e, Effect::SerialRpc { payload, .. } if payload.first() == Some(&msg::CHARGE_STARTED) && payload.len() == 9)),
        "ChargeStarted carries the f64 reset time: {out:?}"
    );
    assert!(inv.jailbirds.get(serial).unwrap().total_charges == 1);
    // A second load while charging is refused.
    let out = header(serial, &mut inv, msg::CHARGE_LOAD_TRIGGERED, 3.4);
    assert!(out.is_empty());
}

#[test]
fn jailbird_charge_rejects_too_short_and_too_long_holds() {
    let Some(mut inv) = inventories() else {
        return;
    };
    let serial = 31;
    inv.jailbirds.on_added(serial, AddReason::AdminCommand);
    inv.jailbirds.on_equipped(serial, 0.0);
    // 0.5 s hold: held + 0.4 < 1.2 duration -> failed.
    header(serial, &mut inv, msg::CHARGE_LOAD_TRIGGERED, 1.0);
    let out = header(serial, &mut inv, msg::CHARGE_STARTED, 1.5);
    assert!(out.iter().any(|e| matches!(e, Effect::SerialRpc { payload, .. } if payload.first() == Some(&msg::CHARGE_FAILED))));
    // 6 s hold: held - 0.4 > 5 autoengage -> failed.
    header(serial, &mut inv, msg::CHARGE_LOAD_TRIGGERED, 2.0);
    let out = header(serial, &mut inv, msg::CHARGE_STARTED, 8.0);
    assert!(out.iter().any(|e| matches!(e, Effect::SerialRpc { payload, .. } if payload.first() == Some(&msg::CHARGE_FAILED))));
    assert_eq!(inv.jailbirds.get(serial).unwrap().total_charges, 0);
}

#[test]
fn jailbird_melee_swing_needs_a_trigger_and_counts_wear() {
    let Some(mut inv) = inventories() else {
        return;
    };
    let serial = 31;
    inv.jailbirds.on_added(serial, AddReason::AdminCommand);
    inv.jailbirds.on_equipped(serial, 0.0);
    // AttackPerformed without a trigger: no pending attack.
    inv.jailbirds
        .on_command(serial, &attack_cmd(), 0.5)
        .unwrap();
    assert!(inv.jailbirds.get(serial).unwrap().pending_attack.is_none());
    // Trigger then perform: the swing is queued.
    let out = header(serial, &mut inv, msg::ATTACK_TRIGGERED, 1.0);
    assert!(out.iter().any(|e| matches!(e, Effect::SerialRpc { payload, .. } if payload.first() == Some(&msg::ATTACK_TRIGGERED))));
    inv.jailbirds
        .on_command(serial, &attack_cmd(), 1.4)
        .unwrap();
    assert!(inv.jailbirds.get(serial).unwrap().pending_attack.is_some());
    let (_, events) = inv.jailbirds.update(serial, 0.05, 1.45);
    assert!(
        events
            .iter()
            .any(|e| matches!(e, JailbirdEvent::Attack { charge: false, .. }))
    );
    // Finish with 50 melee damage: wear stays Healthy (the curve steps at 300).
    let mut out = Vec::new();
    inv.jailbirds
        .finish_attack(serial, false, 50.0, true, &mut out);
    assert_eq!(inv.jailbirds.get(serial).unwrap().wear_state, wear::HEALTHY);
    assert!(out.iter().any(|e| matches!(e, Effect::SerialRpc { payload, .. } if payload.first() == Some(&msg::ATTACK_PERFORMED))));
    // 300 total damage reaches LowWear.
    let mut out = Vec::new();
    inv.jailbirds
        .finish_attack(serial, false, 250.0, true, &mut out);
    assert_eq!(
        inv.jailbirds.get(serial).unwrap().wear_state,
        wear::LOW_WEAR
    );
}

#[test]
fn jailbird_attack_cooldown_is_tolerant() {
    let Some(mut inv) = inventories() else {
        return;
    };
    let serial = 31;
    inv.jailbirds.on_added(serial, AddReason::AdminCommand);
    inv.jailbirds.on_equipped(serial, 0.0);
    // First trigger at 1.0 sets next_use 1.7. A second at 1.6 is within the 0.2 tolerance
    // but not ready (1.6 < 1.7 - 0.2 = 1.5 is false, so it IS ready); at 1.4 it is not.
    header(serial, &mut inv, msg::ATTACK_TRIGGERED, 1.0);
    let out = header(serial, &mut inv, msg::ATTACK_TRIGGERED, 1.4);
    assert!(out.is_empty(), "too soon even with tolerance");
    let out = header(serial, &mut inv, msg::ATTACK_TRIGGERED, 1.55);
    assert!(!out.is_empty(), "within the 0.2 s tolerance");
}

#[test]
fn jailbird_five_charges_break_and_the_broken_charge_explodes() {
    let Some(mut inv) = inventories() else {
        return;
    };
    let serial = 31;
    inv.jailbirds.on_added(serial, AddReason::AdminCommand);
    inv.jailbirds.on_equipped(serial, 0.0);
    // Five charges reach the Broken wear state (the charges curve steps at 5).
    let mut t = 1.0;
    for _ in 0..5 {
        header(serial, &mut inv, msg::CHARGE_LOAD_TRIGGERED, t);
        header(serial, &mut inv, msg::CHARGE_STARTED, t + 2.3);
        // The charge swing lands (charge damage does not count towards wear).
        inv.jailbirds
            .on_command(serial, &attack_cmd(), t + 2.4)
            .unwrap();
        let mut out = Vec::new();
        let events = inv
            .jailbirds
            .finish_attack(serial, true, 0.0, true, &mut out);
        if inv.jailbirds.get(serial).unwrap().wear_state == wear::BROKEN {
            assert!(
                events
                    .iter()
                    .any(|e| matches!(e, JailbirdEvent::Explode { .. })),
                "the broken charge hit explodes"
            );
        }
        t += 4.0;
    }
    assert_eq!(inv.jailbirds.get(serial).unwrap().wear_state, wear::BROKEN);
    assert_eq!(inv.jailbirds.get(serial).unwrap().total_charges, 5);
    // A broken item removes itself after the 4 s countdown while equipped.
    let mut removed = false;
    let mut now = t;
    for _ in 0..100 {
        let (_, events) = inv.jailbirds.update(serial, 0.05, now);
        if events
            .iter()
            .any(|e| matches!(e, JailbirdEvent::Remove { .. }))
        {
            removed = true;
            break;
        }
        now += 0.05;
    }
    assert!(removed, "the broken Jailbird removes itself");
}

#[test]
fn jailbird_scp914_coarse_sets_almost_broken_and_fine_resets() {
    let Some(mut inv) = inventories() else {
        return;
    };
    let serial = 31;
    inv.jailbirds.on_added(serial, AddReason::AdminCommand);
    // Coarse: 900 damage / 4 charges -> AlmostBroken.
    let out = inv.jailbirds.on_scp914_upgraded(serial, true);
    let inst = inv.jailbirds.get(serial).unwrap();
    assert_eq!(inst.wear_state, wear::ALMOST_BROKEN);
    assert_eq!(inst.total_damage_dealt, 900.0);
    assert_eq!(inst.total_charges, 4);
    assert!(!out.is_empty());
    // Fine: reset to Healthy.
    inv.jailbirds.on_scp914_upgraded(serial, false);
    let inst = inv.jailbirds.get(serial).unwrap();
    assert_eq!(inst.wear_state, wear::HEALTHY);
    assert_eq!(inst.total_damage_dealt, 0.0);
    assert_eq!(inst.total_charges, 0);
    // The late-join snapshot carries the wear state.
    let sync = inv.jailbirds.new_player_sync();
    assert!(sync.iter().all(|(_, t, _)| *t == item::JAILBIRD));
    assert!(
        sync.iter()
            .any(|(s, _, p)| *s == serial && p.first() == Some(&msg::UPDATE_STATE))
    );
}

#[test]
fn jailbird_holster_blocked_while_charging_and_holster_resets() {
    let Some(mut inv) = inventories() else {
        return;
    };
    let serial = 31;
    inv.jailbirds.on_added(serial, AddReason::AdminCommand);
    inv.jailbirds.on_equipped(serial, 0.0);
    assert!(inv.jailbirds.allow_holster(serial));
    header(serial, &mut inv, msg::CHARGE_LOAD_TRIGGERED, 1.0);
    assert!(
        !inv.jailbirds.allow_holster(serial),
        "holding a charge load"
    );
    header(serial, &mut inv, msg::CHARGE_STARTED, 3.3);
    assert!(!inv.jailbirds.allow_holster(serial), "charging");
    let out = inv.jailbirds.on_holstered(serial);
    assert!(out.iter().any(|e| matches!(e, Effect::SerialRpc { payload, .. } if payload.first() == Some(&msg::HOLSTERED))));
    assert!(inv.jailbirds.allow_holster(serial));
    assert!(!inv.jailbirds.get(serial).unwrap().charging);
}
