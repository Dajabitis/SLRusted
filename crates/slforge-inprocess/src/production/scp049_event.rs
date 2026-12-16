use super::Host;
use sl_plugin_api::{ResurrectionPlayer, Scp049ResurrectionCompleted};

#[repr(C)]
struct Identity {
    incarnation: u64,
    connection: i32,
    net: u32,
    player: i32,
    reserved: u32,
}

impl From<ResurrectionPlayer> for Identity {
    fn from(p: ResurrectionPlayer) -> Self {
        Self {
            incarnation: p.incarnation,
            connection: p.connection_id,
            net: p.net_id,
            player: p.player_id,
            reserved: 0,
        }
    }
}

#[repr(C)]
pub(super) struct Payload {
    doctor: Identity,
    revived: Identity,
}

// netcorehost returns a ManagedFunction with the system ABI.
pub(super) type Callback = unsafe extern "system" fn(*const Payload) -> i32;

impl Host {
    pub(super) fn scp049_resurrection(
        &self,
        event: &Scp049ResurrectionCompleted,
    ) -> Result<(), String> {
        let Some(callback) = &self.scp049_resurrection_v1 else {
            return Ok(());
        };
        if event.doctor.connection_id < 0 || event.revived.connection_id < 0 {
            return Ok(());
        }
        let value = Payload {
            doctor: event.doctor.into(),
            revived: event.revived.into(),
        };
        let _guard = self.enter_callback()?;
        // SAFETY: the matching optional V1 managed entry reads copied scalars
        // synchronously and never retains the pointer.
        let status = unsafe { (callback)(&value) };
        if status != 0 {
            return Err(format!(
                "managed SCP-049 resurrection event failed: {status}"
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resurrection_v1_layout_matches_managed() {
        assert_eq!(std::mem::size_of::<Payload>(), 48);
        assert_eq!(std::mem::offset_of!(Payload, revived), 24);
        assert_eq!(std::mem::offset_of!(Identity, incarnation), 0);
        assert_eq!(std::mem::offset_of!(Identity, connection), 8);
        assert_eq!(std::mem::offset_of!(Identity, net), 12);
        assert_eq!(std::mem::offset_of!(Identity, player), 16);
        assert_eq!(std::mem::offset_of!(Identity, reserved), 20);
    }
}
