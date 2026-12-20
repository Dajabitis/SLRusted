//! Standalone two-language wire fixture; the read is synthetic, not a game session.
#![allow(dead_code)]
#[path = "../../../crates/slrusted/src/slforge/greenfield/wire.rs"] mod wire;
#[path = "../../../crates/slrusted/src/slforge/greenfield/provider.rs"] mod provider;
#[path = "../../../crates/slrusted/src/slforge/greenfield/prefix.rs"] mod prefix;

use core::{ffi::c_void, mem::{size_of, size_of_val}};
use wire::{EntityHandle, Events, FirearmAdsChanged, Services, Vec3f, MAJOR};
use core::sync::atomic::{AtomicUsize, Ordering};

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
    if deliver == 2 { return i32::from(events.player_healed.is_some()); }
    if deliver == 1 {
        let Some(notify) = events.firearm_ads_changed else { return -5 };
        let row = FirearmAdsChanged {
            incarnation: 0x0102_0304_0506_0708, connection: 17, net: 22, player: -3,
            item_type: 25, serial: 3501, aimed: 1, reserved: 0,
        };
        // SAFETY: the managed owner remains live; this stack payload is borrowed for this call only.
        if unsafe { notify(token, &row) } != 0 { return -6; }
    }
    i32::from(events.item_picked_up.is_some()) | (i32::from(events.firearm_ads_changed.is_some()) << 1)
}

mod interest {
    use super::*;
    pub(super) static CALLS: AtomicUsize = AtomicUsize::new(0);
    pub(super) unsafe extern "C" fn set_event_interest_word(_: *mut c_void, _: u32, _: u64) -> i32 {
        CALLS.fetch_add(1, Ordering::Relaxed);
        wire::InterestStatus::InvalidArgument as i32
    }
}

mod reads {
    use super::*;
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

type Observer = unsafe extern "C" fn(*const c_void, usize, *mut c_void, u32) -> i32;

/// Provider buffers, callbacks and read context remain live throughout this synchronous observation.
#[unsafe(no_mangle)]
unsafe extern "C" fn probe_services(case_id: u32, observe: Observer) -> i32 {
    #[repr(C)]
    struct Future { known: Services, tail: u64 }

    let mut calls = 0u32;
    let context = (&raw mut calls).cast();
    let mut known = provider::services();
    let old = [8u32, MAJOR];
    let mut future = Future { known, tail: 0x0123_4567_89ab_cdef };
    future.known.bytes = size_of::<Future>() as u32;
    let (ptr, extent) = match case_id {
        0 => ((&raw const known).cast(), size_of::<Services>()),
        1 => (old.as_ptr().cast(), size_of_val(&old)),
        2 => ((&raw const future).cast(), size_of::<Future>()),
        3 => { known.bytes += 8; ((&raw const known).cast(), size_of::<Services>()) }
        4 => { known.major += 1; ((&raw const known).cast(), size_of::<Services>()) }
        _ => return -7,
    };
    // SAFETY: these are real extents of live allocations; observer does not retain any pointer.
    let status = unsafe { observe(ptr, extent, context, case_id) };
    if status != 0 { return status; }
    if interest::CALLS.load(Ordering::Relaxed) != 0 { return -9; }
    if calls != if case_id == 0 || case_id == 2 { 2 } else { 0 } { return -8; }
    0
}
