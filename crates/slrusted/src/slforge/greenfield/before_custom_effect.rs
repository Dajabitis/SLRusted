//! Candidate #74 bridge; attach only when the explicit cold offer is negotiated.
use super::wire::{CustomEffectProposal, DecisionStatus, Events, PlayerIdentityV1};
use core::ffi::c_void;
use sl_game::players::NO_CONNECTION;
use sl_plugin_api::{BeforeCustomEffectApplied, Cancellable, EventBus, SubscriptionId};
use slforge_host::callbacks::OwnerCallbacks;
use std::sync::{Arc, Weak};

pub(super) fn admit(requested: bool, table: &Events) -> Result<bool, String> {
    if !requested {
        return Ok(false);
    }
    if table.bytes < 304 || table.before_custom_effect_applied.is_none() {
        return Err("explicit Greenfield BeforeCustomEffectApplied unsupported: expected negotiated >=304 and non-null +296".into());
    }
    Ok(true)
}

#[cfg(test)]
thread_local! {
    static INJECTED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(in crate::slforge) fn take_injected() -> usize {
    INJECTED.with(|n| n.replace(0))
}

/// # Safety
/// Caller has matched the delegate with its started owner and lifetime.
pub(super) unsafe fn subscribe(
    bus: &mut EventBus,
    callbacks: &Arc<OwnerCallbacks>,
    table: &Arc<Events>,
    owner: *mut c_void,
    lifetime: Weak<()>,
) -> Result<SubscriptionId, String> {
    let decide = table
        .before_custom_effect_applied
        .ok_or("BeforeCustomEffectApplied slot missing")?;
    let table = Arc::downgrade(table);
    let callbacks = Arc::downgrade(callbacks);
    let token = owner.addr();
    #[cfg(test)]
    let inject = std::env::var("SLFORGE_BEFORE_CUSTOM_EFFECT_CASE").as_deref() == Ok("fault");
    bus.subscribe_scoped(
        None,
        0,
        lifetime,
        move |event: &mut BeforeCustomEffectApplied| {
            let (Some(_table), Some(callbacks)) = (table.upgrade(), callbacks.upgrade()) else {
                return;
            };
            let type_id = event.type_id.as_bytes();
            if event.connection_id == NO_CONNECTION || !(1..=128).contains(&type_id.len()) {
                return;
            }
            let actor = PlayerIdentityV1 {
                connection_id: event.connection_id,
                net_id: event.net_id,
                player_id: event.player_id,
                reserved: 0,
                incarnation: event.player_incarnation,
            };
            let mut proposal = CustomEffectProposal {
                intensity: event.intensity,
                duration: event.duration,
                heal_per_sec: event.heal_per_sec,
                cancelled: i32::from(event.is_cancelled()),
            };
            let status = callbacks.with_call(|| {
                // SAFETY: the owner guard keeps the synchronous delegate and all borrowed data alive.
                unsafe {
                    decide(
                        std::ptr::without_provenance_mut(token),
                        &actor,
                        type_id.as_ptr(),
                        type_id.len() as i32,
                        &mut proposal,
                    )
                }
            });
            #[cfg(test)]
            if inject
                && matches!(&status, Ok(code) if *code == DecisionStatus::Ok as i32)
                && matches!(event.intensity, 3.0 | 4.0)
            {
                assert_eq!(
                    proposal.cancelled, 1,
                    "fault must follow a valid vetoed proposal"
                );
                proposal.intensity = f32::NAN;
                INJECTED.with(|v| v.set(v.get() + 1));
            }
            let valid = matches!(&status, Ok(code) if *code == DecisionStatus::Ok as i32)
                && (0..=1).contains(&proposal.cancelled)
                && proposal.intensity.is_finite()
                && proposal.duration.is_finite()
                && proposal.heal_per_sec.is_finite();
            if !valid {
                crate::log("greenfield BeforeCustomEffectApplied: invalid managed response");
                return;
            }
            // Copy atomically after transport validation. Session retains domain authority.
            event.intensity = proposal.intensity;
            event.duration = proposal.duration;
            event.heal_per_sec = proposal.heal_per_sec;
            if proposal.cancelled == 1 {
                event.cancel();
            }
        },
    )
    .map_err(|why| why.to_string())
}
