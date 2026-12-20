//! Standard Rust test source. No game, managed runtime, network or external crate.
#[path = "../../crates/slrusted/src/slforge/greenfield/wire.rs"]
mod wire;
#[path = "../../crates/slrusted/src/slforge/greenfield/prefix.rs"] mod prefix;

use core::{ffi::c_void, mem::size_of, sync::atomic::{AtomicUsize, Ordering}};
use prefix::{bind_events, BindError};
use wire::{Events, FirearmAdsChanged, ItemDropped, ItemPickedUp, MAJOR};

static DISPATCHED: AtomicUsize = AtomicUsize::new(0);
unsafe extern "C" fn pickup(_: *mut c_void, _: *const ItemPickedUp) -> i32 {
    DISPATCHED.fetch_add(1, Ordering::Relaxed);
    0
}
unsafe extern "C" fn ads(_: *mut c_void, _: *const FirearmAdsChanged) -> i32 {
    DISPATCHED.fetch_add(1, Ordering::Relaxed);
    0
}

fn published() -> Events {
    Events {
        bytes: size_of::<Events>() as u32,
        major: MAJOR,
        item_picked_up: Some(pickup),
        firearm_ads_changed: Some(ads),
        player_healed: None,
        try_seal_empty_roster: None,
        before_damage: None,
        item_dropped: None,
    }
}

#[test]
fn old_provider_knows_only_the_required_pickup() {
    // The old allocation ends here: the new ADS slot genuinely does not exist in it.
    #[repr(C)]
    struct Old {
        header: [u32; 2],
        pickup: unsafe extern "C" fn(*mut c_void, *const ItemPickedUp) -> i32,
    }
    let old = Old { header: [size_of::<Old>() as u32, MAJOR], pickup };
    // SAFETY: immutable typed old provider; this test retains its concrete callbacks.
    let bound = unsafe { bind_events((&raw const old).cast(), size_of::<Old>()) }.unwrap();
    assert!(bound.item_picked_up.is_some());
    assert!(bound.firearm_ads_changed.is_none());
    assert_eq!(bound.bytes, size_of::<Old>() as u32);
    assert_eq!(DISPATCHED.load(Ordering::Relaxed), 0);
}

#[test]
fn appended_drop_is_absent_in_old_prefix_and_callable_in_full_prefix() {
    unsafe extern "C" fn drop(_: *mut c_void, _: *const ItemDropped) -> i32 { 42 }
    unsafe extern "C" fn damage(_: *mut c_void, _: *const wire::BeforeDamageInput,
        _: *mut wire::BeforeDamageProposal) -> i32 { 99 }
    let full = Events { item_dropped: Some(drop), ..published() };
    let old_len = core::mem::offset_of!(Events, before_damage);
    let damage_len = core::mem::offset_of!(Events, item_dropped);
    let old = Events { bytes: old_len as u32, ..full };
    let staged = Events { bytes: damage_len as u32, before_damage: Some(damage), ..published() };
    assert_eq!((old_len, damage_len, size_of::<Events>()), (40, 48, 56));
    // SAFETY: All typed tables are initialized; older advertised extents exclude later slots.
    let old_bound = unsafe { bind_events((&raw const old).cast(), old_len) }.unwrap();
    let staged_bound = unsafe { bind_events((&raw const staged).cast(), damage_len) }.unwrap();
    let full_bound = unsafe { bind_events((&raw const full).cast(), size_of::<Events>()) }.unwrap();
    assert!(old_bound.before_damage.is_none() && old_bound.item_dropped.is_none());
    assert!(staged_bound.before_damage.is_some() && staged_bound.item_dropped.is_none());
    assert!(full_bound.before_damage.is_none());
    assert!(old_bound.item_picked_up.is_some());
    let row = ItemDropped { connection_id: 0, net_id: 0, player_id: 0, incarnation: 0,
        serial: 1, item_type: 0, pickup_net_id: 0, reason: 8 };
    // SAFETY: The local fixture callback does not use context and receives a live row pointer.
    assert_eq!(unsafe { full_bound.item_dropped.unwrap()(core::ptr::null_mut(), &row) }, 42);
}

#[test]
fn reader_ignores_unknown_future_tail_and_reports_only_its_local_extent() {
    #[repr(C)]
    struct Future {
        known: Events,
        trailing: u64,
    }
    let mut future = Future { known: published(), trailing: 0 };
    future.known.bytes = size_of::<Future>() as u32;
    // SAFETY: only known typed callbacks; owner and whole immutable allocation are live.
    let bound = unsafe { bind_events((&raw const future).cast(), size_of::<Future>()) }.unwrap();
    assert!(bound.item_picked_up.is_some() && bound.firearm_ads_changed.is_some());
    assert_eq!(bound.bytes, size_of::<Events>() as u32);
    assert_eq!(DISPATCHED.load(Ordering::Relaxed), 0);
}

#[test]
fn malformed_extent_is_not_a_compatibility_fallback_and_required_pickup_is_checked() {
    for (bytes, major, error) in [
        (7, MAJOR, BindError::BadExtent),
        (15, MAJOR, BindError::BadExtent),
        (size_of::<Events>() as u32 + 8, MAJOR, BindError::BadExtent),
        (8, MAJOR + 1, BindError::UnsupportedMajor),
        (8, MAJOR, BindError::MissingRequired),
        (size_of::<Events>() as u32, MAJOR, BindError::MissingRequired),
    ] {
        let input = Events { bytes, major, ..Events::default() };
        // SAFETY: actual extent, immutable allocation and null slots; only the claimed header is faulty.
        let result = unsafe { bind_events((&raw const input).cast(), size_of::<Events>()) };
        assert_eq!(result.err(), Some(error));
    }
    assert_eq!(DISPATCHED.load(Ordering::Relaxed), 0);
}
