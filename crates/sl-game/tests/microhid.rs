//! Micro-HID cycle controller against the extracted prefab: windup timing, energy drain,
//! primary/charge/broken modes, the overcharge explosion and SCP-914 state changes.

use std::path::Path;

use sl_game::firearms::{AddReason, Effect};
use sl_game::inventory::{Inventories, ItemData, item};
use sl_game::microhid::{HidEvent, input, mode, phase};

fn inventories() -> Option<Inventories> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/world/items.json");
    if !path.exists() {
        eprintln!("skipped: extracted items.json missing");
        return None;
    }
    let data = ItemData::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
    Some(Inventories::new(data))
}

#[test]
fn microhid_primary_winds_up_in_three_seconds_and_fires() {
    let Some(mut inv) = inventories() else {
        return;
    };
    let serial = 21;
    inv.microhids.on_added(serial, AddReason::AdminCommand);
    inv.microhids.on_equipped(serial, 0.0);
    // Press primary.
    let input_sync = inv.microhids.template.as_ref().unwrap().input_sync;
    inv.microhids
        .on_command(serial, &[input_sync, input::PRIMARY], 0.0)
        .unwrap();
    // The idle cooldown is 1.5 s, then 3 s windup.
    let mut fired = false;
    let mut t = 0.0;
    while t < 6.0 {
        let (_, events) = inv.microhids.update(serial, 0.05, t);
        for e in events {
            if let HidEvent::Fire { mode: m, .. } = e {
                assert_eq!(m, mode::PRIMARY_FIRE);
                fired = true;
            }
        }
        t += 0.05;
    }
    assert!(fired, "the primary beam fires after the windup");
    let inst = inv.microhids.get(serial).unwrap();
    assert_eq!(inst.phase, phase::FIRING);
    // Energy drains at 0.04/s while firing.
    assert!(inst.energy < 1.0);
}

#[test]
fn microhid_release_winds_down() {
    let Some(mut inv) = inventories() else {
        return;
    };
    let serial = 21;
    inv.microhids.on_added(serial, AddReason::AdminCommand);
    inv.microhids.on_equipped(serial, 0.0);
    let input_sync = inv.microhids.template.as_ref().unwrap().input_sync;
    inv.microhids
        .on_command(serial, &[input_sync, input::PRIMARY], 0.0)
        .unwrap();
    let mut t = 0.0;
    while t < 3.0 {
        inv.microhids.update(serial, 0.05, t);
        t += 0.05;
    }
    assert_eq!(inv.microhids.get(serial).unwrap().phase, phase::WINDING_UP);
    // Release: winds down at 1/s.
    inv.microhids
        .on_command(serial, &[input_sync, 0], t)
        .unwrap();
    let mut t2 = t;
    while t2 < t + 4.0 {
        inv.microhids.update(serial, 0.05, t2);
        t2 += 0.05;
    }
    assert_eq!(inv.microhids.get(serial).unwrap().phase, phase::STANDBY);
}

#[test]
fn microhid_wind_down_reports_its_progress_once() {
    let Some(mut inv) = inventories() else {
        return;
    };
    let serial = 21;
    inv.microhids.on_added(serial, AddReason::AdminCommand);
    inv.microhids.on_equipped(serial, 0.0);
    let input_sync = inv.microhids.template.as_ref().unwrap().input_sync;
    inv.microhids
        .on_command(serial, &[input_sync, input::PRIMARY], 0.0)
        .unwrap();
    let mut t = 0.0;
    while t < 4.6 {
        inv.microhids.update(serial, 0.05, t);
        t += 0.05;
    }
    assert_eq!(inv.microhids.get(serial).unwrap().phase, phase::FIRING);
    // `CycleController.OnPhaseChanged(WindingDown)` fires exactly once per transition and
    // reports the wind-up progress at that moment (`HidStoppedReward`).
    inv.microhids
        .on_command(serial, &[input_sync, 0], t)
        .unwrap();
    let mut downs = Vec::new();
    let mut t2 = t;
    while t2 < t + 4.0 {
        let (_, events) = inv.microhids.update(serial, 0.05, t2);
        downs.extend(events.into_iter().filter_map(|e| match e {
            HidEvent::WindDown { readiness, .. } => Some(readiness),
            _ => None,
        }));
        t2 += 0.05;
    }
    assert_eq!(downs.len(), 1, "one notification per phase change");
    assert!(downs[0] >= 0.75, "wound up before the release: {downs:?}");
}

#[test]
fn microhid_charge_sustain_explodes_after_eight_seconds() {
    let Some(mut inv) = inventories() else {
        return;
    };
    let serial = 21;
    inv.microhids.on_added(serial, AddReason::AdminCommand);
    inv.microhids.on_equipped(serial, 0.0);
    let input_sync = inv.microhids.template.as_ref().unwrap().input_sync;
    // Secondary only: charge windup (7 s), then sustain.
    inv.microhids
        .on_command(serial, &[input_sync, input::SECONDARY], 0.0)
        .unwrap();
    let mut exploded = false;
    let mut t = 0.0;
    while t < 20.0 {
        let (_, events) = inv.microhids.update(serial, 0.05, t);
        for e in events {
            if matches!(e, HidEvent::Explode { .. }) {
                exploded = true;
            }
        }
        t += 0.05;
    }
    assert!(exploded, "the sustain explodes after 8 s");
    let inst = inv.microhids.get(serial).unwrap();
    assert!(inst.broken);
    assert!(inst.energy < 1.0);
}

#[test]
fn microhid_holster_blocked_mid_cycle() {
    let Some(mut inv) = inventories() else {
        return;
    };
    let serial = 21;
    inv.microhids.on_added(serial, AddReason::AdminCommand);
    inv.microhids.on_equipped(serial, 0.0);
    assert!(inv.microhids.allow_holster(serial));
    let input_sync = inv.microhids.template.as_ref().unwrap().input_sync;
    inv.microhids
        .on_command(serial, &[input_sync, input::PRIMARY], 0.0)
        .unwrap();
    let mut t = 0.0;
    while t < 2.0 {
        inv.microhids.update(serial, 0.05, t);
        t += 0.05;
    }
    assert!(!inv.microhids.allow_holster(serial), "mid-windup");
}

#[test]
fn microhid_scp914_state_syncs() {
    let Some(mut inv) = inventories() else {
        return;
    };
    let serial = 21;
    inv.microhids.on_added(serial, AddReason::AdminCommand);
    // Coarse on a healthy HID breaks it.
    let out = inv.microhids.set_scp914_state(serial, Some(true), None);
    assert!(inv.microhids.get(serial).unwrap().broken);
    assert!(out.iter().any(|e| matches!(e, Effect::SerialRpc { .. })));
    // Fine recharges to full.
    let out = inv.microhids.set_scp914_state(serial, None, Some(1.0));
    assert_eq!(inv.microhids.get(serial).unwrap().energy, 1.0);
    assert!(!out.is_empty());
    // VeryFine unbreaks.
    inv.microhids
        .set_scp914_state(serial, Some(false), Some(1.0));
    assert!(!inv.microhids.get(serial).unwrap().broken);
    // The late-join snapshot carries energy and broken state.
    let sync = inv.microhids.new_player_sync();
    assert!(!sync.is_empty());
    assert!(sync.iter().all(|(_, t, _)| *t == item::MICRO_HID));
}

#[test]
fn microhid_broken_mode_fires_cone() {
    let Some(mut inv) = inventories() else {
        return;
    };
    let serial = 21;
    inv.microhids.on_added(serial, AddReason::AdminCommand);
    inv.microhids.set_scp914_state(serial, Some(true), None);
    inv.microhids.on_equipped(serial, 0.0);
    let input_sync = inv.microhids.template.as_ref().unwrap().input_sync;
    inv.microhids
        .on_command(serial, &[input_sync, input::PRIMARY], 0.0)
        .unwrap();
    let mut fired_broken = false;
    let mut t = 0.0;
    while t < 6.0 {
        let (_, events) = inv.microhids.update(serial, 0.05, t);
        for e in events {
            if let HidEvent::Fire { mode: m, .. } = e {
                assert_eq!(m, mode::BROKEN_FIRE);
                fired_broken = true;
            }
        }
        t += 0.05;
    }
    assert!(fired_broken);
}
