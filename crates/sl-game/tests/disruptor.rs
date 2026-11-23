//! Particle Disruptor server actions against the extracted prefab: charge spending,
//! single/rapid firing modes, the shot-ticket/confirm pairing, reload-required state,
//! the break clip destroying the weapon and SCP-914 recharge keeping the serial.

use std::collections::HashMap;
use std::path::Path;

use mirror_proto::NetworkWriter;
use sl_game::firearms::{AddReason, AmmoBank, Effect, FirearmTemplates, Firearms, Shot, ShotKind};
use sl_game::fpc::write_player_id;
use sl_game::inventory::item;
use sl_game::waypoints::RelativePosition;

struct Bank(HashMap<i32, u16>);

impl AmmoBank for Bank {
    fn ammo(&self, t: i32) -> u16 {
        self.0.get(&t).copied().unwrap_or(0)
    }
    fn add_ammo(&mut self, t: i32, delta: i32) {
        let v = self.0.entry(t).or_default();
        *v = (*v as i32 + delta).clamp(0, u16::MAX as i32) as u16;
    }
}

fn templates() -> Option<FirearmTemplates> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/world/items.json");
    if !path.exists() {
        eprintln!("skipped: extracted items.json missing");
        return None;
    }
    Some(FirearmTemplates::parse(&std::fs::read_to_string(path).unwrap()).unwrap())
}

fn confirm_cmd(sync_id: u8) -> Vec<u8> {
    let mut w = NetworkWriter::new();
    w.write_u8(sync_id).write_u8(7); // CmdConfirmDischarge
    RelativePosition::NONE.write(&mut w);
    for c in [0.0f32, 0.0, 0.0, 1.0] {
        w.write_f32(c);
    }
    write_player_id(&mut w, 0);
    RelativePosition::NONE.write(&mut w);
    w.into_bytes()
}

fn shots(out: &[Effect]) -> Vec<&Shot> {
    out.iter()
        .filter_map(|e| match e {
            Effect::Shot(s) => Some(s),
            _ => None,
        })
        .collect()
}

fn run(fa: &mut Firearms, serial: u16, bank: &mut Bank, from: f64, end: f64) -> Vec<Effect> {
    let mut out = Vec::new();
    let mut t = from;
    while t < end {
        out.extend(fa.update(serial, bank, t));
        t += 0.05;
    }
    out
}

#[test]
fn disruptor_single_shot_spends_charge_and_requires_reload() {
    let Some(templates) = templates() else {
        return;
    };
    let tmpl = templates
        .get(item::PARTICLE_DISRUPTOR)
        .expect("disruptor")
        .clone();
    let mut fa = Firearms::new(templates);
    let mut bank = Bank(HashMap::new());
    let serial = 11;
    fa.on_added(
        serial,
        item::PARTICLE_DISRUPTOR,
        AddReason::AdminCommand,
        0,
        &mut bank,
    );
    assert_eq!(fa.get(serial).unwrap().magazine_ammo(), 5);
    fa.on_equipped(serial, 0.0);
    let action = tmpl.action_sync_id();
    // CmdRequestStartFiring(single = true).
    fa.on_command(serial, &[action, 6, 1], &mut bank, 0.5)
        .unwrap();
    assert_eq!(fa.get(serial).unwrap().magazine_ammo(), 4);
    assert!(fa.get(serial).unwrap().busy());
    // The single shot fires at 2.5 s; the client confirms just before.
    let mut out = run(&mut fa, serial, &mut bank, 0.5, 2.9);
    out.extend(
        fa.on_command(serial, &confirm_cmd(action), &mut bank, 2.95)
            .unwrap(),
    );
    out.extend(run(&mut fa, serial, &mut bank, 2.95, 3.2));
    let fired = shots(&out);
    assert_eq!(fired.len(), 1);
    assert!(matches!(
        fired[0].kind,
        ShotKind::Disruptor {
            firing_state: 2,
            ..
        }
    ));
    assert_eq!(fired[0].damage, 800.0);
    // EndShootingAnimation at 264/60 = 4.4 s: reload required.
    run(&mut fa, serial, &mut bank, 3.2, 5.1);
    assert!(fa.get(serial).unwrap().busy(), "reload required");
    // FinishReloading at 325/60 ≈ 5.42 s into the reload clip.
    run(&mut fa, serial, &mut bank, 5.1, 11.0);
    assert!(!fa.get(serial).unwrap().busy());
    assert_eq!(fa.get(serial).unwrap().magazine_ammo(), 4);
}

#[test]
fn disruptor_rapid_fire_three_tickets() {
    let Some(templates) = templates() else {
        return;
    };
    let tmpl = templates
        .get(item::PARTICLE_DISRUPTOR)
        .expect("disruptor")
        .clone();
    let mut fa = Firearms::new(templates);
    let mut bank = Bank(HashMap::new());
    let serial = 11;
    fa.on_added(
        serial,
        item::PARTICLE_DISRUPTOR,
        AddReason::AdminCommand,
        0,
        &mut bank,
    );
    fa.on_equipped(serial, 0.0);
    let action = tmpl.action_sync_id();
    // Rapid mode (single = false).
    fa.on_command(serial, &[action, 6, 0], &mut bank, 0.5)
        .unwrap();
    // Confirm each of the three shots (1.0, 1.25, 1.5 s into the clip).
    let mut out = Vec::new();
    for t in [1.5, 1.75, 2.0] {
        out.extend(run(&mut fa, serial, &mut bank, t - 0.05, t));
        out.extend(
            fa.on_command(serial, &confirm_cmd(action), &mut bank, t)
                .unwrap(),
        );
    }
    out.extend(run(&mut fa, serial, &mut bank, 2.0, 2.2));
    let fired = shots(&out);
    assert_eq!(fired.len(), 3, "three rapid discharges");
    for shot in fired {
        assert!(matches!(
            shot.kind,
            ShotKind::Disruptor {
                firing_state: 1,
                ..
            }
        ));
        assert_eq!(shot.damage, 250.0);
    }
    assert_eq!(fa.get(serial).unwrap().magazine_ammo(), 4);
}

#[test]
fn disruptor_ticket_fires_without_confirmation_after_timeout() {
    let Some(templates) = templates() else {
        return;
    };
    let tmpl = templates
        .get(item::PARTICLE_DISRUPTOR)
        .expect("disruptor")
        .clone();
    let mut fa = Firearms::new(templates);
    let mut bank = Bank(HashMap::new());
    let serial = 11;
    fa.on_added(
        serial,
        item::PARTICLE_DISRUPTOR,
        AddReason::AdminCommand,
        0,
        &mut bank,
    );
    fa.on_equipped(serial, 0.0);
    let action = tmpl.action_sync_id();
    fa.on_command(serial, &[action, 6, 1], &mut bank, 0.5)
        .unwrap();
    // No confirmation: the ticket times out after 0.07 s and fires without a backtrack
    // (the RPC goes out; no ray without a client camera).
    let out = run(&mut fa, serial, &mut bank, 0.5, 3.2);
    assert!(
        out.iter().any(|e| matches!(e, Effect::Rpc { payload, .. } if payload.first() == Some(&action) && payload.get(1) == Some(&5))),
        "RpcOnShot even without a confirmation"
    );
    assert_eq!(fa.get(serial).unwrap().magazine_ammo(), 4);
}

#[test]
fn disruptor_last_charge_breaks_and_destroys() {
    let Some(templates) = templates() else {
        return;
    };
    let tmpl = templates
        .get(item::PARTICLE_DISRUPTOR)
        .expect("disruptor")
        .clone();
    let mut fa = Firearms::new(templates);
    let mut bank = Bank(HashMap::new());
    let serial = 11;
    fa.on_added(
        serial,
        item::PARTICLE_DISRUPTOR,
        AddReason::AdminCommand,
        0,
        &mut bank,
    );
    fa.on_equipped(serial, 0.0);
    let action = tmpl.action_sync_id();
    // Spend four charges (each single shot + reload cycle).
    let mut t = 0.5;
    for _ in 0..4 {
        fa.on_command(serial, &[action, 6, 1], &mut bank, t)
            .unwrap();
        fa.on_command(serial, &confirm_cmd(action), &mut bank, t + 2.5)
            .unwrap();
        run(&mut fa, serial, &mut bank, t, t + 10.5);
        t += 10.5;
    }
    assert_eq!(fa.get(serial).unwrap().magazine_ammo(), 1);
    // The last charge plays the break clip: ServerDestroyItem at 360/60 = 6 s.
    fa.on_command(serial, &[action, 6, 1], &mut bank, t)
        .unwrap();
    fa.on_command(serial, &confirm_cmd(action), &mut bank, t + 2.5)
        .unwrap();
    let out = run(&mut fa, serial, &mut bank, t, t + 6.5);
    assert!(
        out.iter().any(|e| matches!(e, Effect::DestroyItem)),
        "the break clip destroys the weapon"
    );
    assert!(
        out.iter()
            .any(|e| matches!(e, Effect::Rpc { payload, .. } if payload.first() == Some(&255))),
        "the broken marker RPC"
    );
}

#[test]
fn disruptor_mode_switch_echoes_and_recharge_keeps_serial() {
    let Some(templates) = templates() else {
        return;
    };
    let tmpl = templates
        .get(item::PARTICLE_DISRUPTOR)
        .expect("disruptor")
        .clone();
    let mut fa = Firearms::new(templates);
    let mut bank = Bank(HashMap::new());
    let serial = 11;
    fa.on_added(
        serial,
        item::PARTICLE_DISRUPTOR,
        AddReason::AdminCommand,
        0,
        &mut bank,
    );
    fa.on_equipped(serial, 0.0);
    let mode = match &tmpl.archetype {
        sl_game::firearms::ArchetypeTemplate::Disruptor(t) => t.mode_selector,
        _ => unreachable!(),
    };
    let out = fa.on_command(serial, &[mode, 1], &mut bank, 0.5).unwrap();
    assert!(
        out.iter().any(|e| matches!(e, Effect::Rpc { payload, .. } if payload.first() == Some(&mode) && payload.len() == 2 && payload[1] == 1)),
        "the mode echo: {out:?}"
    );
    // Spend a charge and let the shot finish, then SCP-914 Fine: full recharge, serial kept.
    let action = tmpl.action_sync_id();
    fa.on_command(serial, &[action, 6, 1], &mut bank, 1.0)
        .unwrap();
    fa.on_command(serial, &confirm_cmd(action), &mut bank, 3.5)
        .unwrap();
    run(&mut fa, serial, &mut bank, 1.0, 12.0);
    assert_eq!(fa.get(serial).unwrap().magazine_ammo(), 4);
    let out = fa.on_scp914_recharge(serial);
    assert_eq!(fa.get(serial).unwrap().magazine_ammo(), 5);
    assert!(fa.get(serial).is_some(), "serial survives");
    assert!(!out.is_empty());
    // The snapshot a late joiner sees matches (the recharge cleared reload-required).
    let before = fa.new_player_sync();
    fa.on_holstered(serial);
    fa.resync(serial);
    assert_eq!(fa.new_player_sync(), before);
}
