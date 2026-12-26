//! How plugins hear of an action before it happens, and answer.

use std::sync::Arc;

use sl_game::session::plugins::decisions::{Answer, Hit, Question, listen};

use super::super::with_player_api;
use super::accepted;

pub(super) unsafe extern "C" fn decisions_listen(ctx: *mut (), mask: i32) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if mask & !listen::ALL != 0 {
            return 3;
        }
        (&mut *api.session).plugin_listen(mask);
        0
    })
}

/// `id, kind, player, target, collider, required permissions, require all, can open, locked,
/// open, role, scenario, new role`.
const DECISION_VALUES: usize = 13;

pub(super) unsafe extern "C" fn decision_next(
    ctx: *mut (),
    after: i32,
    out: *mut i32,
    len: i32,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        if out.is_null() || len != DECISION_VALUES as i32 {
            return 3;
        }
        let Some(held) = (&*api.session).plugin_next_held(after) else {
            return 2;
        };
        out.cast::<[i32; DECISION_VALUES]>().write_unaligned([
            held.id,
            held.kind,
            held.player_net_id as i32,
            held.target_net_id as i32,
            i32::from(held.collider_id),
            i32::from(held.access.required),
            i32::from(held.access.require_all),
            i32::from(held.access.can_open),
            i32::from(held.access.locked),
            i32::from(held.access.open),
            i32::from(held.role),
            i32::from(held.scenario),
            i32::from(held.new_role),
        ]);
        0
    })
}

pub(super) unsafe extern "C" fn decision_answer(
    ctx: *mut (),
    id: i32,
    allow: i32,
    grant: i32,
    scenario: i32,
    new_role: i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        // `Escape.EscapeScenarioType` ends with Custom.
        let (Ok(scenario @ 0..=5), Ok(new_role)) = (u8::try_from(scenario), i8::try_from(new_role))
        else {
            return 3;
        };
        if scenario != 0 && !sl_game::roles::is_supported(new_role) {
            return 3;
        }
        accepted((&mut *api.session).plugin_answer(
            id,
            Answer {
                allow: allow != 0,
                grant: grant != 0,
                new_role,
                scenario,
            },
        ))
    })
}

/// `victim, attacker, kind, translation, subtype, weapon, hitbox, killed, role, room`.
const HIT_VALUES: usize = 10;

/// `damage, health, artificial health, hume shield, x, y, z`.
const HIT_AMOUNTS: usize = 7;

fn hit_values(hit: &Hit) -> [i32; HIT_VALUES] {
    [
        hit.victim_net_id as i32,
        hit.attacker_net_id as i32,
        i32::from(hit.kind),
        i32::from(hit.translation),
        i32::from(hit.subtype),
        hit.weapon,
        i32::from(hit.hitbox),
        i32::from(hit.killed),
        i32::from(hit.role),
        hit.room,
    ]
}

fn hit_amounts(hit: &Hit) -> [f32; HIT_AMOUNTS] {
    let [x, y, z] = hit.position;
    [hit.damage, hit.health, hit.ahp, hit.hume_shield, x, y, z]
}

/// `kind, player, intensity`, the values of a hit and of the subject; `duration`, the amounts of a hit; the effect.
/// Intensity, duration, damage and position may be changed. 0 stops what was asked about.
type JudgeFn = unsafe extern "C" fn(*mut i32, *mut f32, *const u8, i32) -> i32;

const SUBJECT_VALUES: usize = 7;
const MAX_JUDGED_TEXT: usize = 64 * 1024;
const SUBJECT_ITEM: usize = 3 + HIT_VALUES + 2;
const SUBJECT_DETAIL: usize = 3 + HIT_VALUES + 5;
const QUESTION_VALUES: usize = 3 + HIT_VALUES + SUBJECT_VALUES;
const QUESTION_AMOUNTS: usize = 1 + HIT_AMOUNTS;

thread_local! {
    /// What the judge changes the text of the question to, until it returns.
    static JUDGED_TEXT: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// Only during a question. Does not touch the game, which is busy then.
pub(super) unsafe extern "C" fn judge_text(_: *mut (), text: *const u8, len: i32) -> i32 {
    let Ok(len) = usize::try_from(len) else {
        return 3;
    };
    if text.is_null() || len > MAX_JUDGED_TEXT {
        return 3;
    }
    // SAFETY: the caller passes `len` readable bytes.
    let bytes = unsafe { std::slice::from_raw_parts(text, len) };
    let Ok(text) = std::str::from_utf8(bytes) else {
        return 3;
    };
    JUDGED_TEXT.set(Some(text.to_owned()));
    0
}

/// Null removes the judge.
pub(super) unsafe extern "C" fn set_judge(ctx: *mut (), judge: *mut ()) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let session = &mut *api.session;
        if judge.is_null() {
            session.set_plugin_judge(None);
            return 0;
        }
        // SAFETY: the host passes a JudgeFn that stays valid, as its assembly is never unloaded.
        let judge = std::mem::transmute::<*mut (), JudgeFn>(judge);
        session.set_plugin_judge(Some(Arc::new(move |question: &mut Question| {
            let mut values = [0; QUESTION_VALUES];
            values[0] = question.kind;
            values[1] = question.player_net_id as i32;
            values[2] = i32::from(question.intensity);
            let (hit, subject) = values[3..].split_at_mut(HIT_VALUES);
            hit.copy_from_slice(&hit_values(&question.hit));
            subject.copy_from_slice(&[
                question.subject.net_id as i32,
                i32::from(question.subject.serial),
                question.subject.item,
                i32::from(question.subject.old_serial),
                question.subject.old_item,
                question.subject.detail,
                i32::from(question.subject.action),
            ]);
            let mut amounts = [question.duration; QUESTION_AMOUNTS];
            amounts[1..].copy_from_slice(&hit_amounts(&question.hit));
            JUDGED_TEXT.set(None);
            let effect = question.effect.as_bytes();
            // SAFETY: the arrays have the sizes above and live until the call returns.
            question.allowed = judge(
                values.as_mut_ptr(),
                amounts.as_mut_ptr(),
                effect.as_ptr(),
                effect.len() as i32,
            ) != 0;
            if let Some(text) = JUDGED_TEXT.take() {
                question.effect = text.into();
            }
            question.intensity = u8::try_from(values[2]).unwrap_or(question.intensity);
            question.subject.item = values[SUBJECT_ITEM];
            question.subject.detail = values[SUBJECT_DETAIL];
            question.duration = amounts[0];
            question.hit.damage = amounts[1];
            question
                .hit
                .position
                .copy_from_slice(&amounts[QUESTION_AMOUNTS - 3..]);
        })));
        0
    })
}

pub(super) unsafe extern "C" fn hit_next(
    ctx: *mut (),
    values: *mut i32,
    values_len: i32,
    amounts: *mut f32,
    amounts_len: i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if values.is_null()
            || amounts.is_null()
            || values_len != HIT_VALUES as i32
            || amounts_len != HIT_AMOUNTS as i32
        {
            return 3;
        }
        let Some(hit) = (&mut *api.session).plugin_next_hit() else {
            return 2;
        };
        values
            .cast::<[i32; HIT_VALUES]>()
            .write_unaligned(hit_values(&hit));
        amounts
            .cast::<[f32; HIT_AMOUNTS]>()
            .write_unaligned(hit_amounts(&hit));
        0
    })
}
