use super::wire;
use core::ffi::c_void;
use sl_plugin_api::FirearmAdsChanged;
use slforge_inprocess::production::Host;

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
    host: &Host,
    events: &wire::Events,
    context: *mut c_void,
    event: &FirearmAdsChanged,
) -> Result<(), String> {
    let Some(notify) = events.firearm_ads_changed else { return Ok(()) };
    let Some(payload) = payload(event) else { return Ok(()) };
    // SAFETY: the owner guard stays live across the call; the receiver borrows the stack payload.
    let status = unsafe { host.with_event_callback(|| notify(context, &payload)) }?;
    if status == wire::NotificationStatus::Ok as i32 {
        Ok(())
    } else {
        Err(format!("managed firearm ADS failed: {status}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
