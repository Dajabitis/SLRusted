//! Micro-HID cycle controller against the extracted prefab: windup timing, energy drain,
//! primary/charge/broken modes, the overcharge explosion and SCP-914 state changes.

use std::path::Path;

use mirror_proto::NetworkWriter;
use sl_game::firearms::{AddReason, Effect};
use sl_game::inventory::{Inventories, ItemData, item};
use sl_game::microhid::{HidBacktrack, HidEvent, SoundEmissionRanges, input, mode, phase};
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
fn microhid_holster_mid_cycle_reports_wind_down_once() {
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
    while t < 2.0 {
        inv.microhids.update(serial, 0.05, t);
        t += 0.05;
    }
    assert_eq!(inv.microhids.get(serial).unwrap().phase, phase::WINDING_UP);
    let readiness_at_holster = inv.microhids.get(serial).unwrap().windup;
    // Holstering (drop/select paths) forces WINDING_DOWN outside `update`'s
    // transition detection; the next update must still report WindDown once.
    inv.microhids.on_holstered(serial);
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
    assert_eq!(downs.len(), 1, "one wind-down notification after holster");
    assert_eq!(
        downs[0], readiness_at_holster,
        "readiness is the wind-up progress at holster time"
    );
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

/// `CycleController.UpdateStandby` iterates the controllers in prefab order (Primary, Charge,
/// Broken) and breaks on the first valid start. A healthy HID with both inputs held therefore
/// fires Primary, not Charge.
#[test]
fn microhid_primary_wins_when_both_inputs_are_held() {
    let Some(mut inv) = inventories() else {
        return;
    };
    let serial = 21;
    inv.microhids.on_added(serial, AddReason::AdminCommand);
    inv.microhids.on_equipped(serial, 0.0);
    let input_sync = inv.microhids.template.as_ref().unwrap().input_sync;
    inv.microhids
        .on_command(
            serial,
            &[input_sync, input::PRIMARY | input::SECONDARY],
            0.0,
        )
        .unwrap();
    let mut fired = Vec::new();
    let mut t = 0.0;
    // Primary winds up in 3 s; Charge needs 7 s and must never start here.
    while t < 5.0 {
        let (_, events) = inv.microhids.update(serial, 0.05, t);
        fired.extend(events.into_iter().filter_map(|e| match e {
            HidEvent::Fire { mode: m, .. } => Some(m),
            _ => None,
        }));
        t += 0.05;
    }
    assert!(!fired.is_empty(), "a held input starts the primary beam");
    assert!(
        fired.iter().all(|&m| m == mode::PRIMARY_FIRE),
        "the charge controller must never win while both inputs are held: {fired:?}"
    );
}

/// `BacktrackerModule.ServerProcessCmd` parses every remaining target pair; a trailing lone
/// byte is malformed and must be rejected instead of silently accepted.
#[test]
fn microhid_backtrack_rejects_trailing_garbage() {
    let Some(mut inv) = inventories() else {
        return;
    };
    let serial = 21;
    inv.microhids.on_added(serial, AddReason::AdminCommand);
    inv.microhids.on_equipped(serial, 0.0);
    let template = inv.microhids.template.as_ref().unwrap();
    let backtracker = template
        .raw
        .get("subcomponents")
        .and_then(|v| v.as_array())
        .and_then(|components| {
            components.iter().position(|c| {
                c.get("script")
                    .and_then(|s| s.as_str())
                    .is_some_and(|s| s.ends_with(".BacktrackerModule"))
            })
        })
        .expect("the extracted prefab has a BacktrackerModule") as u8;

    let mut payload = NetworkWriter::new();
    payload.write_u8(backtracker);
    RelativePosition::NONE.write(&mut payload);
    for value in [0.0f32, 0.0, 0.0, 1.0] {
        payload.write_f32(value);
    }
    let valid = payload.as_bytes().to_vec();
    assert!(inv.microhids.on_command(serial, &valid, 0.0).is_ok());

    let mut malformed = valid;
    malformed.push(1); // a player id without its RelativePosition
    assert!(
        inv.microhids.on_command(serial, &malformed, 0.0).is_err(),
        "truncated target pairs must disconnect the sender"
    );
}

/// `BacktrackerModule.ServerProcessCmd`: after the owner's pose, every remaining pair
/// (`ReferenceHub`, `RelativePosition`) is kept for `BacktrackAll`; there is no count byte.
#[test]
fn microhid_backtrack_keeps_every_victim_pair() {
    let Some(mut inv) = inventories() else {
        return;
    };
    let serial = 21;
    inv.microhids.on_added(serial, AddReason::AdminCommand);
    inv.microhids.on_equipped(serial, 0.0);
    let backtracker = inv
        .microhids
        .template
        .as_ref()
        .unwrap()
        .raw
        .get("subcomponents")
        .and_then(|v| v.as_array())
        .and_then(|components| {
            components.iter().position(|c| {
                c.get("script")
                    .and_then(|s| s.as_str())
                    .is_some_and(|s| s.ends_with(".BacktrackerModule"))
            })
        })
        .expect("the extracted prefab has a BacktrackerModule") as u8;

    let owner = RelativePosition {
        waypoint: 1,
        x: 256,
        y: 512,
        z: 768,
        out_of_range: false,
    };
    let first = RelativePosition {
        waypoint: 1,
        x: 100,
        y: 0,
        z: 0,
        out_of_range: false,
    };
    let second = RelativePosition {
        waypoint: 1,
        x: 200,
        y: 0,
        z: 0,
        out_of_range: false,
    };
    let mut payload = NetworkWriter::new();
    payload.write_u8(backtracker);
    owner.write(&mut payload);
    for value in [0.0f32, 0.0, 0.0, 1.0] {
        payload.write_f32(value);
    }
    payload.write_u8(7);
    first.write(&mut payload);
    payload.write_u8(9);
    second.write(&mut payload);

    inv.microhids
        .on_command(serial, payload.as_bytes(), 0.0)
        .unwrap();
    let backtrack = inv
        .microhids
        .get(serial)
        .unwrap()
        .backtrack
        .as_ref()
        .unwrap();
    assert_eq!(backtrack.owner_position, owner);
    assert_eq!(backtrack.owner_rotation, [0.0, 0.0, 0.0, 1.0]);
    assert_eq!(backtrack.targets, vec![(7, first), (9, second)]);

    // A client that sees nobody still sends a valid message with zero pairs.
    let mut empty = NetworkWriter::new();
    empty.write_u8(backtracker);
    owner.write(&mut empty);
    for value in [0.0f32, 0.0, 0.0, 1.0] {
        empty.write_f32(value);
    }
    inv.microhids
        .on_command(serial, empty.as_bytes(), 0.1)
        .unwrap();
    let backtrack = inv
        .microhids
        .get(serial)
        .unwrap()
        .backtrack
        .as_ref()
        .unwrap();
    assert!(backtrack.targets.is_empty());
}

/// `BacktrackerModule.BacktrackAll` ignores a message older than 0.5 s.
#[test]
fn microhid_backtrack_expires_after_half_a_second() {
    let Some(mut inv) = inventories() else {
        return;
    };
    let serial = 21;
    inv.microhids.on_added(serial, AddReason::AdminCommand);
    inv.microhids.on_equipped(serial, 0.0);
    let template = inv.microhids.template.as_ref().unwrap();
    let backtracker = template
        .raw
        .get("subcomponents")
        .and_then(|v| v.as_array())
        .and_then(|components| {
            components.iter().position(|c| {
                c.get("script")
                    .and_then(|s| s.as_str())
                    .is_some_and(|s| s.ends_with(".BacktrackerModule"))
            })
        })
        .unwrap() as u8;
    let mut payload = NetworkWriter::new();
    payload.write_u8(backtracker);
    RelativePosition::NONE.write(&mut payload);
    for value in [0.0f32, 0.0, 0.0, 1.0] {
        payload.write_f32(value);
    }
    inv.microhids
        .on_command(serial, payload.as_bytes(), 1.0)
        .unwrap();
    let inst = inv.microhids.get(serial).unwrap();
    assert!(inst.fresh_backtrack(1.49).is_some());
    assert!(inst.fresh_backtrack(1.51).is_none());
}

/// `BacktrackerModule.ServerProcessCmd` reads the quaternion before looking up hubs, so a
/// non-finite rotation is rejected even with no victim pairs.
#[test]
fn microhid_backtrack_rejects_non_finite_rotation() {
    let mut payload = NetworkWriter::new();
    RelativePosition::NONE.write(&mut payload);
    for value in [f32::NAN, 0.0, 0.0, 1.0] {
        payload.write_f32(value);
    }
    assert!(HidBacktrack::read(&mut mirror_proto::NetworkReader::new(payload.as_bytes())).is_err());
}

/// `TryReadReferenceHub` can return null: its `RelativePosition` is still consumed but the
/// pair is never added to `_receivedBacktracks`.
#[test]
fn microhid_backtrack_discards_null_hub_pairs() {
    let first = RelativePosition {
        waypoint: 1,
        x: 100,
        y: 0,
        z: 0,
        out_of_range: false,
    };
    let second = RelativePosition {
        waypoint: 1,
        x: 200,
        y: 0,
        z: 0,
        out_of_range: false,
    };
    let mut payload = NetworkWriter::new();
    RelativePosition::NONE.write(&mut payload);
    for value in [0.0f32, 0.0, 0.0, 1.0] {
        payload.write_f32(value);
    }
    payload.write_u8(0);
    first.write(&mut payload);
    payload.write_u8(9);
    second.write(&mut payload);
    let parsed =
        HidBacktrack::read(&mut mirror_proto::NetworkReader::new(payload.as_bytes())).unwrap();
    assert_eq!(parsed.targets, vec![(9, second)]);
}

/// `BrokenFireModeModule.FiringConeAngleDeg = 30f` and `FiringConeDot = Cos(PI / 6)`.
/// A target 20° off the camera axis is inside the cone; 40° is outside. Targets within 1 m²
/// are always included. Halving the angle to 15° would exclude the 20° case.
#[test]
fn microhid_broken_cone_is_thirty_degrees_not_fifteen() {
    let forward = [0.0f32, 0.0, 1.0];
    let at = |degrees: f32| {
        let a = degrees.to_radians();
        [a.sin() * 2.0, 0.0, a.cos() * 2.0]
    };
    assert!(sl_game::microhid::in_broken_cone(at(0.0), forward));
    assert!(sl_game::microhid::in_broken_cone(at(20.0), forward));
    assert!(!sl_game::microhid::in_broken_cone(at(40.0), forward));
    assert!(sl_game::microhid::in_broken_cone([0.9, 0.0, 0.0], forward));
    assert!(!sl_game::microhid::in_broken_cone([5.0, 0.0, 0.0], forward));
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

/// `AudioController.TryGetSoundEmissionRange` chooses the prefab's `AudioSource.maxDistance`
/// by phase; SCP-939 uses it as the held item's base detection range.
#[test]
fn microhid_sound_emission_ranges_come_from_the_prefab() {
    let Some(inv) = inventories() else {
        return;
    };
    let tmpl = inv.microhids.template.as_ref().unwrap();
    assert_eq!(
        tmpl.sound_ranges,
        Some(SoundEmissionRanges {
            windup: 30.0,
            winddown: 30.0,
            firing: 45.0,
        }),
        "regenerate items.json: the AudioManagerModule ranges are missing"
    );
    assert_eq!(tmpl.sound_emission_range(phase::WINDING_UP), Some(30.0));
    assert_eq!(
        tmpl.sound_emission_range(phase::WOUND_UP_SUSTAIN),
        Some(30.0)
    );
    assert_eq!(tmpl.sound_emission_range(phase::WINDING_DOWN), Some(30.0));
    assert_eq!(tmpl.sound_emission_range(phase::FIRING), Some(45.0));
    assert_eq!(tmpl.sound_emission_range(phase::STANDBY), None);
}
