//! Synchronous BeforeDamage bridge; installed only by explicit owner opt-in.
use super::wire::{
    AfterDamagePostV1, BeforeDamageInput, BeforeDamageInputV2, BeforeDamageProposal,
    DecisionStatus, Events,
};
use core::ffi::c_void;
use sl_plugin_api::{
    AfterDamage, BeforeDamage, Cancellable, EventBus, MAX_PLUGIN_DAMAGE, SubscriptionId,
};
use slforge_host::callbacks::OwnerCallbacks;
use std::sync::{Arc, Weak};

#[cfg(test)]
thread_local! {
    static CROSSINGS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static FAULTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(in crate::slforge) fn take_before_damage_crossings() -> (usize, usize) {
    (
        CROSSINGS.with(|n| n.replace(0)),
        FAULTS.with(|n| n.replace(0)),
    )
}

#[cfg(test)]
pub(super) fn requested_fault() -> Option<bool> {
    match std::env::var("SLFORGE_BEFORE_DAMAGE_CASE").as_deref() {
        Ok(
            "green48-optin"
            | "green40-short"
            | "green56-reserved"
            | "current56-reserved"
            | "current96-reserved"
            | "current120-reserved",
        ) => Some(false),
        Ok("green48-fault" | "current56-fault") => Some(true),
        _ => None,
    }
}

fn snapshot(event: &BeforeDamage) -> BeforeDamageInput {
    BeforeDamageInput {
        victim_incarnation: event.victim_incarnation(),
        attacker_incarnation: event.attacker_incarnation(),
        victim: event.victim(),
        victim_net_id: event.victim_net_id(),
        victim_player_id: event.victim_player_id(),
        attacker: event.attacker().unwrap_or_default(),
        attacker_net_id: event.attacker_net_id(),
        attacker_player_id: event.attacker_player_id(),
        has_attacker: i32::from(event.attacker().is_some()),
        kind_tag: i32::from(event.kind_tag()),
        translation: i32::from(event.translation()),
        victim_role: i32::from(event.victim_role()),
        victim_is_scp: i32::from(event.victim_is_scp()),
        victim_god_mode: i32::from(event.victim_is_god_mode()),
    }
}

fn snapshot_v2(event: &BeforeDamage) -> BeforeDamageInputV2 {
    BeforeDamageInputV2 {
        victim_incarnation: event.victim_incarnation(),
        attacker_incarnation: event.attacker_incarnation(),
        victim: event.victim(),
        victim_net_id: event.victim_net_id(),
        victim_player_id: event.victim_player_id(),
        attacker: event.attacker().unwrap_or_default(),
        attacker_net_id: event.attacker_net_id(),
        attacker_player_id: event.attacker_player_id(),
        has_attacker: i32::from(event.attacker().is_some()),
        kind_tag: i32::from(event.kind_tag()),
        translation: i32::from(event.translation()),
        victim_role: i32::from(event.victim_role()),
        victim_is_scp: i32::from(event.victim_is_scp()),
        victim_god_mode: i32::from(event.victim_is_god_mode()),
        damage_id: event.damage_id(),
    }
}

fn accept(
    event: &mut BeforeDamage,
    status: i32,
    proposal: BeforeDamageProposal,
) -> Result<(), &'static str> {
    if status != DecisionStatus::Ok as i32
        || !(0..=1).contains(&proposal.cancelled)
        || !proposal.damage.is_finite()
    {
        return Err("invalid managed before-damage response");
    }
    let final_damage = proposal.damage as f32;
    // Match Named's unchanged comparison at native precision. It preserves the
    // original sentinel/finite out-of-range amount but forbids replacing with one.
    if final_damage != event.damage() {
        if !(0.0..=f64::from(MAX_PLUGIN_DAMAGE)).contains(&proposal.damage) {
            return Err("invalid managed before-damage value");
        }
        if !event.set_damage(final_damage) {
            return Err("invalid managed before-damage value");
        }
    }
    if proposal.cancelled == 1 {
        event.cancel();
    }
    Ok(())
}

/// Subscribe once, only when this started provider offers the optional decision.
/// # Safety
/// Keep the bound provider, owner ID and admission guard from the same
/// managed generation alive while any call is in progress.
pub(super) unsafe fn subscribe(
    bus: &mut EventBus,
    callbacks: &Arc<OwnerCallbacks>,
    table: &Arc<Events>,
    owner: *mut c_void,
    lifetime: Weak<()>,
    #[cfg(test)] inject_fault: bool,
) -> Result<Option<SubscriptionId>, String> {
    // Prefer the v2 decision (adds the admission damage id); an older host that
    // only advertises the v1 callback keeps working with its original path.
    let decide_v2 = table.before_damage_with_id;
    let decide_v1 = table.before_damage;
    if decide_v2.is_none() && decide_v1.is_none() {
        return Ok(None);
    }
    let table = Arc::downgrade(table);
    let callbacks = Arc::downgrade(callbacks);
    let token = owner.addr();
    let route = bus
        .subscribe_scoped(None, 0, lifetime, move |event: &mut BeforeDamage| {
            let (Some(_table), Some(callbacks)) = (table.upgrade(), callbacks.upgrade()) else {
                return;
            };
            // Snapshot outside the callback so the mutable event stays free for the
            // accept step after the managed response returns.
            let input_v2 = decide_v2.map(|_| snapshot_v2(event));
            let input_v1 = if decide_v2.is_none() {
                decide_v1.map(|_| snapshot(event))
            } else {
                None
            };
            #[cfg(test)]
            let original_damage = event.damage();
            let mut proposal = BeforeDamageProposal {
                damage: f64::from(event.damage()),
                cancelled: i32::from(event.is_cancelled()),
            };
            let status = callbacks.with_call(|| {
                #[cfg(test)]
                CROSSINGS.with(|count| count.set(count.get() + 1));
                // SAFETY: this exact owner guard and table outlive the synchronous
                // call; request and response are borrowed stack values. v2 wins when
                // both are offered; the v1 fallback remains for older hosts.
                unsafe {
                    if let (Some(decide), Some(input)) = (decide_v2, input_v2.as_ref()) {
                        decide(
                            std::ptr::without_provenance_mut(token),
                            input,
                            &mut proposal,
                        )
                    } else if let (Some(decide), Some(input)) = (decide_v1, input_v1.as_ref()) {
                        decide(
                            std::ptr::without_provenance_mut(token),
                            input,
                            &mut proposal,
                        )
                    } else {
                        DecisionStatus::HostError as i32
                    }
                }
            });
            // Corrupt only after the real managed callback returns OK. Exercise both
            // a native non-vetoed hit and one whose earlier native stage vetoed it.
            // This is a response-validation fault, not defective managed behavior.
            #[cfg(test)]
            if inject_fault
                && matches!(&status, Ok(code) if *code == DecisionStatus::Ok as i32)
                && (original_damage == 10.0 || original_damage == 37.0)
            {
                proposal.damage = f64::NAN;
                proposal.cancelled = 1;
                FAULTS.with(|count| count.set(count.get() + 1));
            }
            let result =
                status.and_then(|status| accept(event, status, proposal).map_err(str::to_owned));
            if let Err(error) = result {
                crate::log(format!("SLForge greenfield BeforeDamage: {error}"));
            }
        })
        .map_err(|why| why.to_string())?;
    Ok(Some(route))
}

/// Subscribe once to the native post-commit damage report. Only the managed host
/// that advertises the optional callback (after explicit route opt-in) receives it.
/// The report is observational: no managed result can alter the native commit.
/// # Safety
/// Keep the bound provider, owner ID and admission guard from the same
/// managed generation alive while any call is in progress.
pub(super) unsafe fn subscribe_after_damage(
    bus: &mut EventBus,
    callbacks: &Arc<OwnerCallbacks>,
    table: &Arc<Events>,
    owner: *mut c_void,
    lifetime: Weak<()>,
) -> Result<Option<SubscriptionId>, String> {
    let Some(publish) = table.after_damage else {
        return Ok(None);
    };
    let table = Arc::downgrade(table);
    let callbacks = Arc::downgrade(callbacks);
    let token = owner.addr();
    let route = bus
        .subscribe_scoped(None, 0, lifetime, move |event: &mut AfterDamage| {
            let (Some(_table), Some(callbacks)) = (table.upgrade(), callbacks.upgrade()) else {
                return;
            };
            let post = AfterDamagePostV1 {
                damage_id: event.damage_id,
                victim_incarnation: event.victim_incarnation,
                attacker_incarnation: event.attacker_incarnation,
                victim: event.victim,
                victim_net_id: event.victim_net_id,
                victim_player_id: event.victim_player_id,
                attacker: event.attacker.unwrap_or_default(),
                attacker_net_id: event.attacker_net_id,
                attacker_player_id: event.attacker_player_id,
                has_attacker: i32::from(event.attacker.is_some()),
                kind_tag: i32::from(event.kind_tag),
                translation: i32::from(event.translation),
                killed: i32::from(event.killed),
                reserved: 0,
                original_amount: f64::from(event.original_amount),
                applied_amount: f64::from(event.applied_amount),
                victim_revision: event.victim_revision,
            };
            let status = callbacks.with_call(|| {
                // SAFETY: this exact owner guard and table outlive the synchronous
                // call; the post payload is a borrowed stack value.
                unsafe {
                    publish(
                        std::ptr::without_provenance_mut(token),
                        &post,
                    )
                }
            });
            // A managed post failure is isolated: the native commit is already
            // authoritative. Report it for diagnosis and continue.
            if let Ok(code) = status
                && code != 0
            {
                crate::log(format!(
                    "SLForge greenfield AfterDamage: managed callback refused ({code})"
                ));
            }
        })
        .map_err(|why| why.to_string())?;
    Ok(Some(route))
}
