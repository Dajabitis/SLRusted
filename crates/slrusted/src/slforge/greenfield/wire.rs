// Derived from wire.json; edit the contract, not this file.
use core::ffi::c_void;

pub(crate) const MAJOR: u32 = 1;

pub(crate) const SEALED_EMPTY_ROSTER_PROOF: i32 = 0x53454D50;

#[repr(i32)]
pub(crate) enum InterestStatus {
    Ok = 0,
    UnknownOwner = 1,
    InvalidArgument = 3,
}

#[repr(i32)]
pub(crate) enum NotificationStatus {
    Ok = 0,
    InvalidInput = 1,
    HostError = 2,
}

#[repr(i32)]
pub(crate) enum ReadStatus {
    Ok = 0,
    ContextRejected = 1,
    Unavailable = 2,
    InvalidArgument = 3,
    BufferTooSmall = 4,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct EntityHandle {
    pub(crate) id: u32,
    pub(crate) generation: u32,
}
const _: () = {
    assert!(core::mem::size_of::<EntityHandle>() == 8);
    assert!(core::mem::align_of::<EntityHandle>() == 4);
    assert!(core::mem::offset_of!(EntityHandle, id) == 0);
    assert!(core::mem::offset_of!(EntityHandle, generation) == 4);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct FirearmAdsChanged {
    pub(crate) incarnation: u64,
    pub(crate) connection: i32,
    pub(crate) net: u32,
    pub(crate) player: i32,
    pub(crate) item_type: i32,
    pub(crate) serial: u16,
    pub(crate) aimed: u8,
    pub(crate) reserved: u8,
}
const _: () = {
    assert!(core::mem::size_of::<FirearmAdsChanged>() == 32);
    assert!(core::mem::align_of::<FirearmAdsChanged>() == 8);
    assert!(core::mem::offset_of!(FirearmAdsChanged, incarnation) == 0);
    assert!(core::mem::offset_of!(FirearmAdsChanged, connection) == 8);
    assert!(core::mem::offset_of!(FirearmAdsChanged, net) == 12);
    assert!(core::mem::offset_of!(FirearmAdsChanged, player) == 16);
    assert!(core::mem::offset_of!(FirearmAdsChanged, item_type) == 20);
    assert!(core::mem::offset_of!(FirearmAdsChanged, serial) == 24);
    assert!(core::mem::offset_of!(FirearmAdsChanged, aimed) == 26);
    assert!(core::mem::offset_of!(FirearmAdsChanged, reserved) == 27);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct ItemDropped {
    pub(crate) connection_id: i32,
    pub(crate) net_id: u32,
    pub(crate) player_id: i32,
    pub(crate) incarnation: u64,
    pub(crate) serial: u32,
    pub(crate) item_type: i32,
    pub(crate) pickup_net_id: u32,
    pub(crate) reason: i32,
}
const _: () = {
    assert!(core::mem::size_of::<ItemDropped>() == 40);
    assert!(core::mem::align_of::<ItemDropped>() == 8);
    assert!(core::mem::offset_of!(ItemDropped, connection_id) == 0);
    assert!(core::mem::offset_of!(ItemDropped, net_id) == 4);
    assert!(core::mem::offset_of!(ItemDropped, player_id) == 8);
    assert!(core::mem::offset_of!(ItemDropped, incarnation) == 16);
    assert!(core::mem::offset_of!(ItemDropped, serial) == 24);
    assert!(core::mem::offset_of!(ItemDropped, item_type) == 28);
    assert!(core::mem::offset_of!(ItemDropped, pickup_net_id) == 32);
    assert!(core::mem::offset_of!(ItemDropped, reason) == 36);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct ItemPickedUp {
    pub(crate) connection_id: i32,
    pub(crate) net_id: u32,
    pub(crate) player_id: i32,
    pub(crate) incarnation: u64,
    pub(crate) serial: u32,
    pub(crate) item_type: i32,
    pub(crate) pickup_net_id: u32,
    pub(crate) previous_serial: u32,
    pub(crate) previous_type: i32,
    pub(crate) source: i32,
    pub(crate) from_locker: i32,
    pub(crate) reason: i32,
    pub(crate) cause: i32,
}
const _: () = {
    assert!(core::mem::size_of::<ItemPickedUp>() == 64);
    assert!(core::mem::align_of::<ItemPickedUp>() == 8);
    assert!(core::mem::offset_of!(ItemPickedUp, connection_id) == 0);
    assert!(core::mem::offset_of!(ItemPickedUp, net_id) == 4);
    assert!(core::mem::offset_of!(ItemPickedUp, player_id) == 8);
    assert!(core::mem::offset_of!(ItemPickedUp, incarnation) == 16);
    assert!(core::mem::offset_of!(ItemPickedUp, serial) == 24);
    assert!(core::mem::offset_of!(ItemPickedUp, item_type) == 28);
    assert!(core::mem::offset_of!(ItemPickedUp, pickup_net_id) == 32);
    assert!(core::mem::offset_of!(ItemPickedUp, previous_serial) == 36);
    assert!(core::mem::offset_of!(ItemPickedUp, previous_type) == 40);
    assert!(core::mem::offset_of!(ItemPickedUp, source) == 44);
    assert!(core::mem::offset_of!(ItemPickedUp, from_locker) == 48);
    assert!(core::mem::offset_of!(ItemPickedUp, reason) == 52);
    assert!(core::mem::offset_of!(ItemPickedUp, cause) == 56);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct PlayerHealed {
    pub(crate) connection_id: i32,
    pub(crate) net_id: u32,
    pub(crate) player_id: i32,
    pub(crate) incarnation: u64,
    pub(crate) amount: f32,
    pub(crate) health_after: f32,
}
const _: () = {
    assert!(core::mem::size_of::<PlayerHealed>() == 32);
    assert!(core::mem::align_of::<PlayerHealed>() == 8);
    assert!(core::mem::offset_of!(PlayerHealed, connection_id) == 0);
    assert!(core::mem::offset_of!(PlayerHealed, net_id) == 4);
    assert!(core::mem::offset_of!(PlayerHealed, player_id) == 8);
    assert!(core::mem::offset_of!(PlayerHealed, incarnation) == 16);
    assert!(core::mem::offset_of!(PlayerHealed, amount) == 24);
    assert!(core::mem::offset_of!(PlayerHealed, health_after) == 28);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Vec3f {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) z: f32,
}
const _: () = {
    assert!(core::mem::size_of::<Vec3f>() == 12);
    assert!(core::mem::align_of::<Vec3f>() == 4);
    assert!(core::mem::offset_of!(Vec3f, x) == 0);
    assert!(core::mem::offset_of!(Vec3f, y) == 4);
    assert!(core::mem::offset_of!(Vec3f, z) == 8);
};

#[repr(u32)]
pub(crate) enum EventSlot {
    ItemPickedUp = 0,
    FirearmAdsChanged = 1,
    PlayerHealed = 2,
    ItemDropped = 4,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct Events {
    pub(crate) bytes: u32,
    pub(crate) major: u32,
    pub(crate) item_picked_up: Option<unsafe extern "C" fn(*mut c_void, *const ItemPickedUp) -> i32>,
    pub(crate) firearm_ads_changed: Option<unsafe extern "C" fn(*mut c_void, *const FirearmAdsChanged) -> i32>,
    pub(crate) player_healed: Option<unsafe extern "C" fn(*mut c_void, *const PlayerHealed) -> i32>,
    pub(crate) try_seal_empty_roster: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    pub(crate) item_dropped: Option<unsafe extern "C" fn(*mut c_void, *const ItemDropped) -> i32>,
}
const _: () = {
    assert!(core::mem::size_of::<Events>() == 48);
    assert!(core::mem::offset_of!(Events, item_picked_up) == 8);
    assert!(core::mem::offset_of!(Events, firearm_ads_changed) == 16);
    assert!(core::mem::offset_of!(Events, player_healed) == 24);
    assert!(core::mem::offset_of!(Events, try_seal_empty_roster) == 32);
    assert!(core::mem::offset_of!(Events, item_dropped) == 40);
};
impl Events {
    pub(crate) fn has_required(&self) -> bool {
        self.item_picked_up.is_some()
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct Services {
    pub(crate) bytes: u32,
    pub(crate) major: u32,
    pub(crate) try_get_effective_view_position: Option<unsafe extern "C" fn(*mut c_void, EntityHandle, *mut Vec3f) -> i32>,
    pub(crate) set_event_interest_word: Option<unsafe extern "C" fn(*mut c_void, u32, u64) -> i32>,
}
const _: () = {
    assert!(core::mem::size_of::<Services>() == 24);
    assert!(core::mem::offset_of!(Services, try_get_effective_view_position) == 8);
    assert!(core::mem::offset_of!(Services, set_event_interest_word) == 16);
};
impl Services {
    pub(crate) fn has_required(&self) -> bool {
        true
    }
}
