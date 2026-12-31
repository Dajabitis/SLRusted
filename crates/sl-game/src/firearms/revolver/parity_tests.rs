use std::path::PathBuf;

use super::*;
use crate::firearms::attachments::slot;
use crate::firearms::{ArchetypeTemplate, FirearmTemplate, FirearmTemplates};
use crate::inventory::item;

fn fixture() -> FirearmTemplate {
    let path = PathBuf::from(
        std::env::var_os("SLRUSTED_TEST_DATA").expect("point at the exact PB2 data directory"),
    )
    .join("world/items.json");
    let input = std::fs::read_to_string(path).expect("exact authored PB2 items fixture");
    FirearmTemplates::parse(&input)
        .unwrap()
        .get(item::GUN_REVOLVER)
        .expect("authored PB2 revolver")
        .clone()
}

fn revolver(fixture: &FirearmTemplate) -> &Template {
    let ArchetypeTemplate::Revolver(template) = &fixture.archetype else {
        panic!("not the revolver")
    };
    template
}

fn stock_code(table: &AttachmentTable, index: usize) -> u32 {
    let (bit, _) = table
        .attachments
        .iter()
        .enumerate()
        .filter(|(_, attachment)| attachment.slot == slot::STOCK)
        .nth(index)
        .expect("PB2 revolver stock slot");
    1 << bit
}

struct Reserve(u16);
impl AmmoBank for Reserve {
    fn ammo(&self, kind: i32) -> u16 {
        assert_eq!(kind, item::AMMO_44CAL);
        self.0
    }

    fn add_ammo(&mut self, kind: i32, delta: i32) {
        assert_eq!(kind, item::AMMO_44CAL);
        self.0 = u16::try_from(i32::from(self.0) + delta).unwrap();
    }
}

fn cylinder(partial: bool) -> Vec<Chamber> {
    if partial {
        let mut cylinder = vec![Chamber::Live; 6];
        cylinder[0] = Chamber::Discharged;
        cylinder
    } else {
        vec![Chamber::Empty; 6]
    }
}

fn send_reload(
    state: &mut State,
    fixture: &FirearmTemplate,
    code: u32,
    reserve: &mut Reserve,
    ctx: &OwnerContext,
    now: f64,
    header: u8,
) -> Vec<Effect> {
    let mut effects = Vec::new();
    let payload = [header];
    let mut reader = NetworkReader::new(&payload);
    assert!(
        state
            .on_command(
                revolver(fixture),
                &fixture.attachment_table,
                &fixture.inaccuracy_tmpl,
                &mut inaccuracy::State::default(),
                &fixture.audio_penalty_tmpl,
                &mut audio_penalty::State::default(),
                7,
                item::GUN_REVOLVER,
                code,
                revolver(fixture).reloader,
                &mut reader,
                reserve,
                ctx,
                now,
                &mut effects,
            )
            .unwrap()
    );
    effects
}

fn drops(effects: &[Effect]) -> Vec<u8> {
    effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::DropMagazineClutter { sync_id } => Some(*sync_id),
            _ => None,
        })
        .collect()
}

#[test]
#[ignore = "requires the exact authored PB2 revolver fixture"]
fn pb2_repeated_r_during_decock_does_not_send_stop_or_restart() {
    let fixture = fixture();
    let template = revolver(&fixture);
    let table = &fixture.attachment_table;
    let code = stock_code(table, 0);
    let ctx = OwnerContext::default();
    let mut reserve = Reserve(24);
    let mut state = State {
        chambers: cylinder(true),
        cocked: true,
        ..State::default()
    };
    let start = send_reload(
        &mut state,
        &fixture,
        code,
        &mut reserve,
        &ctx,
        0.0,
        reloader::RELOAD,
    );
    assert!(start.iter().any(|e| matches!(
        e,
        Effect::ReloadPhase {
            phase: 0,
            unloading: false
        }
    )));
    assert!(
        start
            .iter()
            .any(|e| matches!(e, Effect::Rpc { to: To::All, payload }
        if payload.len() == 3 && payload[..2] == [template.reloader, reloader::RELOAD]))
    );
    assert_eq!(state.job.as_ref().unwrap().kind, JobKind::Decock);
    for (time, header) in [
        (0.01, reloader::RELOAD),
        (0.03, reloader::RELOAD),
        (0.05, reloader::UNLOAD),
    ] {
        let effects = send_reload(&mut state, &fixture, code, &mut reserve, &ctx, time, header);
        let [
            Effect::Rpc {
                to: To::Owner,
                payload,
            },
        ] = effects.as_slice()
        else {
            panic!("duplicate must only reject the requesting owner: {effects:?}");
        };
        assert_eq!(
            payload.as_slice(),
            &[template.reloader, reloader::REQUEST_REJECTED]
        );
        assert_eq!(state.job.as_ref().unwrap().started, 0.0);
    }
    assert_eq!((state.ammo_stored(), reserve.0), (5, 24));
    let mut effects = Vec::new();
    for frame in 1..=600 {
        state.advance(
            template,
            table,
            code,
            &ctx,
            &mut reserve,
            f64::from(frame) / 60.0,
            &mut effects,
        );
    }
    assert_eq!((state.ammo_stored(), reserve.0, state.withheld), (6, 23, 0));
    assert_eq!(drops(&effects), [7]);
    assert_eq!(
        effects
            .iter()
            .filter(|e| matches!(e, Effect::Rpc { to: To::All, payload }
        if payload.as_slice() == [template.reloader, reloader::STOP]))
            .count(),
        1
    );
    assert_eq!(
        effects
            .iter()
            .filter(|e| matches!(
                e,
                Effect::ReloadPhase {
                    phase: 1,
                    unloading: false
                }
            ))
            .count(),
        1
    );
    assert!(!state.busy());
}

#[test]
#[ignore = "requires the exact authored PB2 revolver fixture"]
fn pb2_decock_chains_on_the_authored_completion_frame() {
    let fixture = fixture();
    let template = revolver(&fixture);
    let table = &fixture.attachment_table;
    let code = stock_code(table, 0);
    let ctx = OwnerContext::default();
    let speed = table
        .value_for_owner(code, param::RELOAD_SPEED_MULTIPLIER, &ctx)
        .max(0.05);
    let mut reserve = Reserve(24);
    let mut state = State {
        chambers: cylinder(true),
        cocked: true,
        ..State::default()
    };
    send_reload(
        &mut state,
        &fixture,
        code,
        &mut reserve,
        &ctx,
        0.0,
        reloader::RELOAD,
    );
    let mut out = Vec::new();
    let seconds = |frame: f64| frame / 60.0 / f64::from(speed);
    state.advance(
        template,
        table,
        code,
        &ctx,
        &mut reserve,
        seconds(39.9),
        &mut out,
    );
    assert_eq!(state.job.as_ref().unwrap().kind, JobKind::Decock);
    state.advance(
        template,
        table,
        code,
        &ctx,
        &mut reserve,
        seconds(40.1),
        &mut out,
    );
    assert_eq!(state.job.as_ref().unwrap().kind, JobKind::Reload);
    assert_eq!(state.job.as_ref().unwrap().started, seconds(40.1));
    assert_eq!((state.ammo_stored(), reserve.0), (5, 24));
}

#[test]
#[ignore = "requires the exact authored PB2 revolver fixture"]
fn pb2_speedloader_drop_uses_each_authored_reload_frame() {
    let fixture = fixture();
    let template = revolver(&fixture);
    let table = &fixture.attachment_table;
    // (stock index, already has rounds/shells in the cylinder, RoleId, Random byte, frame).
    // Independent projection from the six Unity invocations, not from the runtime selector.
    for (stock, partial, role, random, frame) in [
        (1, false, 0, 0, 107.0),
        (0, false, 0, 0, 108.0),
        (0, true, 0, 255, 135.0),
        (1, true, 0, 0, 142.0),
        (0, true, 19, 0, 146.0),
        (0, true, 0, 0, 147.0),
    ] {
        let code = stock_code(table, stock);
        let ctx = OwnerContext {
            role,
            ..OwnerContext::default()
        };
        let mut reserve = Reserve(24);
        let mut state = State {
            chambers: cylinder(partial),
            reload_random: random,
            ..State::default()
        };
        let mut out = Vec::new();
        state.start_reload_job(
            template,
            table,
            code,
            &ctx,
            JobKind::Reload,
            &mut reserve,
            0.0,
            &mut out,
        );
        let speed = state.job.as_ref().unwrap().speed;
        let seconds = |frame: f64| frame / 60.0 / f64::from(speed);
        state.advance(
            template,
            table,
            code,
            &ctx,
            &mut reserve,
            seconds(frame - 0.1),
            &mut out,
        );
        assert!(drops(&out).is_empty(), "drop before authored frame {frame}");
        let balances = (state.ammo_stored(), reserve.0, state.withheld);
        state.advance(
            template,
            table,
            code,
            &ctx,
            &mut reserve,
            seconds(frame + 0.1),
            &mut out,
        );
        assert_eq!(drops(&out), [7], "authored frame {frame}");
        assert_eq!((state.ammo_stored(), reserve.0, state.withheld), balances);
        state.advance(template, table, code, &ctx, &mut reserve, 10.0, &mut out);
        assert_eq!(drops(&out), [7], "no duplicate after frame {frame}");
        assert_eq!(
            state.ammo_stored() + i32::from(reserve.0),
            if partial { 29 } else { 24 }
        );
    }
}
