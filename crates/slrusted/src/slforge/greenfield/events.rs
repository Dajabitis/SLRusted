use super::{interest, wire};
use core::ffi::c_void;
use sl_plugin_api::{EventBus, FirearmAdsChanged, PlayerHealed, SubscriptionId};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use slforge_inprocess::production::OwnerCallbacks;

#[cfg(test)]
thread_local! {
    static ADS_CROSSINGS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(in crate::slforge) fn take_ads_crossings() -> usize {
    ADS_CROSSINGS.with(|count| count.replace(0))
}

fn payload(event: &FirearmAdsChanged) -> Option<wire::FirearmAdsChanged> {
    if event.connection_id < 0 || event.net_id == 0 || event.player_incarnation == 0 {
        return None;
    }
    Some(wire::FirearmAdsChanged {
        incarnation: event.player_incarnation,
        connection: event.connection_id,
        net: event.net_id,
        player: event.player_id,
        item_type: event.item_type,
        serial: event.serial,
        aimed: u8::from(event.aimed),
        reserved: 0,
    })
}

/// # Safety
/// The caller must borrow the bound table and context of this exact Host generation
/// until the call returns. Neither the context nor the payload is a game object.
pub(super) unsafe fn publish_firearm_ads(
    callbacks: &OwnerCallbacks,
    events: &wire::Events,
    context: *mut c_void,
    event: &FirearmAdsChanged,
) -> Result<(), String> {
    let Some(notify) = events.firearm_ads_changed else { return Ok(()) };
    let Some(payload) = payload(event) else { return Ok(()) };
    let status = callbacks.with_call(|| {
        #[cfg(test)]
        ADS_CROSSINGS.with(|count| count.set(count.get() + 1));
        // SAFETY: the owner guard stays live across the call; the receiver borrows the stack payload.
        unsafe { notify(context, &payload) }
    })?;
    if status == wire::NotificationStatus::Ok as i32 {
        Ok(())
    } else {
        Err(format!("managed firearm ADS failed: {status}"))
    }
}

fn validate_healed_interest(has_slot: bool, published: Option<u64>) -> Result<(), &'static str> {
    match (has_slot, published) {
        (true, None) => Err("managed PlayerHealed provider has not published its interest"),
        (false, Some(mask)) if mask & interest::HEALED != 0 => Err("PlayerHealed interest without a callback"),
        _ => Ok(()),
    }
}

/// Register against this instance only; callers retain the table and owner until teardown.
/// The word is published on subscription changes, not queried across the ABI on each event.
///
/// # Safety
/// The callbacks in the table must belong to this exact managed instance and remain callable
/// until this registration is removed. The managed owner is never a Rust allocation.
pub(super) unsafe fn subscribe_healed(
    bus: &mut EventBus,
    callbacks: &Arc<OwnerCallbacks>,
    table: &Arc<wire::Events>,
    owner: &interest::EventInterestOwner,
    lifetime: std::sync::Weak<()>,
) -> Result<Option<SubscriptionId>, String> {
    validate_healed_interest(table.player_healed.is_some(), owner.snapshot())?;
    let Some(notify) = table.player_healed else { return Ok(None) };
    let table = Arc::downgrade(table);
    let callbacks = Arc::downgrade(callbacks);
    let word = owner.reader();
    let token = owner.token().addr();
    let subscription = bus.subscribe_scoped(None, 0, lifetime, move |event: &mut PlayerHealed| {
        let Some(word) = word.upgrade() else { return };
        if !interest::should_deliver_healed(word.load(Ordering::Acquire)) {
            return;
        }
        let (Some(_provider), Some(callbacks)) = (table.upgrade(), callbacks.upgrade()) else { return };
        let value = wire::PlayerHealed {
            connection_id: event.connection_id,
            net_id: event.net_id,
            player_id: event.player_id,
            incarnation: event.player_incarnation,
            amount: event.amount,
            health_after: event.health_after,
        };
        // SAFETY: the two strong borrows outlive the synchronous call and its owner guard.
        let result = callbacks.with_call(|| {
            let status = unsafe { notify(std::ptr::without_provenance_mut(token), &value) };
            #[cfg(test)]
            super::healed_probe::observe_crossing(&callbacks, &value, status);
            status
        });
        match result {
            Ok(0) => {}
            Ok(status) => crate::log(format!("SLForge PlayerHealed callback failed: {status}")),
            Err(error) => crate::log(format!("SLForge PlayerHealed admission failed: {error}")),
        }
    }).map_err(|error| error.to_string())?;
    Ok(Some(subscription))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_events_prefix_does_not_require_a_new_interest_publisher() {
        for (has_slot, published, valid) in [
            (false, None, true),
            (false, Some(0), true),
            (false, Some(interest::HEALED), false),
            (true, None, false),
            (true, Some(0), true),
            (true, Some(interest::HEALED), true),
        ] {
            assert_eq!(validate_healed_interest(has_slot, published).is_ok(), valid);
        }
    }

    #[test]
    fn ads_wire_owns_only_scalars_and_preserves_a_signed_player_id() {
        let mut event = FirearmAdsChanged {
            connection_id: 17, net_id: 22, player_id: -3, player_incarnation: 4,
            serial: 65535, item_type: 18, aimed: true,
        };
        let value = payload(&event).unwrap();
        assert_eq!((value.connection, value.net, value.player, value.incarnation), (17, 22, -3, 4));
        assert_eq!((value.serial, value.item_type, value.aimed, value.reserved), (65535, 18, 1, 0));
        event.aimed = false;
        assert_eq!(payload(&event).unwrap().aimed, 0);
        event.player_incarnation = 0;
        assert!(payload(&event).is_none());
    }
}
