//! Standalone two-language wire fixture; the read is synthetic, not a game session.
#![allow(dead_code)]
#[path = "../../../crates/slrusted/src/slforge/greenfield/wire.rs"] mod wire;
#[path = "../../../crates/slrusted/src/slforge/greenfield/provider.rs"] mod provider;
#[path = "../../../crates/slrusted/src/slforge/greenfield/prefix.rs"] mod prefix;

use core::{ffi::c_void, mem::{size_of, size_of_val}};
use wire::{DoorRow, EntityHandle, Events, FirearmAdsChanged, MAJOR, PickupRow, ReadStatus, RoomRow, RosterRow, Services, Vec3f};

/// A managed test owns the immutable input allocation, the callback code and token.
#[unsafe(no_mangle)]
unsafe extern "C" fn inspect_events(address: *const c_void, extent: usize, token: *mut c_void, deliver: u32) -> i32 {
    // SAFETY: the managed caller supplies the real extent and retains all slots synchronously.
    let events = match unsafe { prefix::bind_events(address, extent) } {
        Ok(events) => events,
        Err(prefix::BindError::BadExtent) => return -1,
        Err(prefix::BindError::UnsupportedMajor) => return -2,
        Err(prefix::BindError::MissingRequired) => return -3,
    };
    if events.bytes as usize > size_of::<Events>() { return -4; }
    if deliver == 1 {
        let Some(notify) = events.firearm_ads_changed else { return -5 };
        let row = FirearmAdsChanged {
            incarnation: 0x0102_0304_0506_0708, connection: 17, net: 22, player: -3,
            item_type: 25, serial: 3501, aimed: 1, reserved: 0,
        };
        // SAFETY: the managed owner remains live; this stack payload is borrowed for this call only.
        if unsafe { notify(token, &row) } != 0 { return -6; }
    }
    if deliver == 2 {
        let Some(notify) = events.player_healed else { return 0 };
        let row = wire::PlayerHealed {
            connection_id: 17, net_id: 22, player_id: -3, incarnation: 4, amount: 1.5, health_after: 7.25,
        };
        // SAFETY: this is the same strictly synchronous owner and borrowed row as the ADS case.
        if unsafe { notify(token, &row) } != 0 { return -10; }
    }
    if deliver == 4 { return i32::from(events.before_damage.is_some()); }
    if deliver == 3 {
        let Some(notify) = events.item_dropped else { return 0 };
        let row = wire::ItemDropped {
            connection_id: 17, net_id: 22, player_id: -3, incarnation: 4, serial: 65535,
            item_type: 25, pickup_net_id: 0, reason: 8,
        };
        // SAFETY: the managed recipient owns its callback/context and borrows the stack row.
        if unsafe { notify(token, &row) } != 0 { return -11; }
    }
    i32::from(events.item_picked_up.is_some()) | (i32::from(events.firearm_ads_changed.is_some()) << 1)
        | (i32::from(events.player_healed.is_some()) << 2)
        | (i32::from(events.item_dropped.is_some()) << 3)
}

mod reads {
    use super::*;
    // The historical paired fixture tests old position/interest negotiation only.
    // These are explicit unsupported responses, not production list providers.
    macro_rules! unavailable_list {
        ($name:ident, $row:ty) => {
            pub(super) unsafe extern "C" fn $name(
                _: *mut c_void, _: *mut $row, _: i32, _: *mut i32,
            ) -> i32 { ReadStatus::Unavailable as i32 }
        };
    }
    unavailable_list!(list_player_roster, RosterRow);
    unavailable_list!(list_rooms, RoomRow);
    unavailable_list!(list_doors, DoorRow);
    unavailable_list!(list_pickups, PickupRow);
    pub(super) unsafe extern "C" fn resolve_command_sender(
        _: *mut c_void, _: i32, _: u64, _: *mut wire::CommandSenderRow,
    ) -> i32 { ReadStatus::Unavailable as i32 }

    pub(super) unsafe extern "C" fn try_get_effective_view_position(context: *mut c_void, entity: EntityHandle, out: *mut Vec3f) -> i32 {
        if context.is_null() || out.is_null() { return 3; }
        // SAFETY: context is borrowed from the probe_services stack frame, not provided by a plugin.
        let calls = unsafe { &mut *context.cast::<u32>() };
        *calls += 1;
        if entity.id != 42 || entity.generation != 9 { return 2; }
        // SAFETY: the managed receiver lends writable, aligned Vec3f storage for this call.
        unsafe { out.write(Vec3f { x: 1.5, y: -2.25, z: 7.75 }) };
        0
    }
}

mod interest {
    use super::*;
    use core::sync::atomic::{AtomicU64, AtomicU32, Ordering};

    pub(super) static ATTEMPTS: AtomicU32 = AtomicU32::new(0);
    pub(super) static WORD: AtomicU64 = AtomicU64::new(0);
    pub(super) const OWNER: usize = 0x1841;

    pub(super) unsafe extern "C" fn set_event_interest_word(token: *mut c_void, word: u32, mask: u64) -> i32 {
        ATTEMPTS.fetch_add(1, Ordering::Relaxed);
        if token.addr() != OWNER { return wire::InterestStatus::UnknownOwner as i32; }
        if word != 0 || mask & !(1u64 << wire::EventSlot::PlayerHealed as u32) != 0 {
            return wire::InterestStatus::InvalidArgument as i32;
        }
        WORD.store(mask, Ordering::Relaxed);
        wire::InterestStatus::Ok as i32
    }
}

type Observer = unsafe extern "C" fn(*const c_void, usize, *mut c_void, u32) -> i32;

/// Provider buffers, callbacks and read context remain live throughout this synchronous observation.
#[unsafe(no_mangle)]
unsafe extern "C" fn probe_services(case_id: u32, observe: Observer) -> i32 {
    // SAFETY: this is the unchanged entry used by the frozen managed ADS-only client.
    unsafe { inspect_services(case_id, observe, false) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn probe_healed_services(case_id: u32, observe: Observer) -> i32 {
    // SAFETY: the managed fixture retains its typed observer throughout this call.
    unsafe { inspect_services(case_id, observe, true) }
}

unsafe fn inspect_services(case_id: u32, observe: Observer, full_client: bool) -> i32 {
    #[repr(C)]
    struct Future { known: Services, tail: u64 }
    #[repr(C)]
    struct Previous {
        header: [u32; 2],
        read: unsafe extern "C" fn(*mut c_void, EntityHandle, *mut Vec3f) -> i32,
    }

    use core::sync::atomic::Ordering;
    interest::ATTEMPTS.store(0, Ordering::Relaxed);
    interest::WORD.store(0, Ordering::Relaxed);
    let mut calls = 0u32;
    let context = (&raw mut calls).cast();
    let mut known = provider::services();
    let old = [8u32, MAJOR];
    let previous = Previous { header: [size_of::<Previous>() as u32, MAJOR], read: reads::try_get_effective_view_position };
    let mut future = Future { known, tail: 0x0123_4567_89ab_cdef };
    future.known.bytes = size_of::<Future>() as u32;
    let (ptr, extent) = match case_id {
        0 => ((&raw const known).cast(), size_of::<Services>()),
        1 => (old.as_ptr().cast(), size_of_val(&old)),
        2 => ((&raw const future).cast(), size_of::<Future>()),
        3 => { known.bytes += 8; ((&raw const known).cast(), size_of::<Services>()) }
        4 => { known.major += 1; ((&raw const known).cast(), size_of::<Services>()) }
        5 => ((&raw const previous).cast(), size_of::<Previous>()),
        6 => { known.set_event_interest_word = None; ((&raw const known).cast(), size_of::<Services>()) }
        _ => return -7,
    };
    // SAFETY: these are real extents of live allocations; observer does not retain any pointer.
    let status = unsafe { observe(ptr, extent, context, case_id) };
    if status != 0 { return status; }
    let current = case_id == 0 || case_id == 2;
    if calls != if current || case_id == 5 || case_id == 6 { 2 } else { 0 } { return -8; }
    let publish = current && full_client;
    if interest::WORD.load(Ordering::Relaxed) != if publish { 4 } else { 0 } { return -11; }
    if interest::ATTEMPTS.load(Ordering::Relaxed) != if publish { 4 } else { 0 } { return -12; }
    0
}
