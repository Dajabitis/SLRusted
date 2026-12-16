use super::Host;
use sl_plugin_api::FirearmAdsChanged;

#[repr(C)]
pub(super) struct Payload {
    incarnation: u64,
    connection: i32,
    net: u32,
    player: i32,
    item_type: i32,
    serial: u16,
    aimed: u8,
    reserved: u8,
}

pub(super) type Callback = unsafe extern "system" fn(*const Payload) -> i32;

impl Host {
    pub(super) fn firearm_ads_changed(&self, event: &FirearmAdsChanged) -> Result<(), String> {
        let Some(callback) = &self.firearm_ads_v1 else {
            return Ok(());
        };
        if event.connection_id < 0 || event.net_id == 0 || event.player_incarnation == 0 {
            return Ok(());
        }
        let value = Payload {
            incarnation: event.player_incarnation,
            connection: event.connection_id,
            net: event.net_id,
            player: event.player_id,
            item_type: event.item_type,
            serial: event.serial,
            aimed: u8::from(event.aimed),
            reserved: 0,
        };
        let _guard = self.enter_callback()?;
        // SAFETY: the matching optional V1 managed entry copies the scalars synchronously.
        let status = unsafe { (callback)(&value) };
        if status != 0 {
            return Err(format!("managed firearm ADS event failed: {status}"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{align_of, offset_of, size_of};

    #[test]
    fn firearm_ads_v1_layout_matches_managed() {
        assert_eq!(size_of::<Payload>(), 32);
        assert_eq!(align_of::<Payload>(), 8);
        assert_eq!(offset_of!(Payload, incarnation), 0);
        assert_eq!(offset_of!(Payload, connection), 8);
        assert_eq!(offset_of!(Payload, net), 12);
        assert_eq!(offset_of!(Payload, player), 16);
        assert_eq!(offset_of!(Payload, item_type), 20);
        assert_eq!(offset_of!(Payload, serial), 24);
        assert_eq!(offset_of!(Payload, aimed), 26);
        assert_eq!(offset_of!(Payload, reserved), 27);
    }
}
