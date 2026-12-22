//! Shared typed service and game capability ABI.

pub type ServiceCallFn = unsafe extern "C" fn(
    *mut (),
    u64,
    *const u8,
    i32,
    u32,
    *const u8,
    i32,
    *const u8,
    i32,
    *mut u8,
    i32,
    *mut i32,
) -> i32;

pub type ServiceDrainFn = unsafe extern "C" fn(*mut (), u64, *mut u8, i32, *mut i32) -> i32;

#[repr(C)]
pub struct ManagedServiceCallArgs {
    pub service_ptr: *const u8,
    pub service_len: i32,
    pub version: u32,
    pub method_ptr: *const u8,
    pub method_len: i32,
    pub args_ptr: *const u8,
    pub args_len: i32,
    pub out_ptr: *mut u8,
    pub out_len: i32,
    pub out_written: *mut i32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Handle {
    pub id: u32,
    pub generation: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct PlayerInfo {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub exists: i32,
}

pub type GamePlayerInfoFn = unsafe extern "C" fn(*mut (), Handle, *mut PlayerInfo) -> i32;
pub type GamePlayerHealthFn = unsafe extern "C" fn(*mut (), Handle, *mut f32) -> i32;
pub type GamePlayerSetHealthFn = unsafe extern "C" fn(*mut (), Handle, f32) -> i32;
pub type GameObjectExistsFn = unsafe extern "C" fn(*mut (), Handle, *mut i32) -> i32;
pub type GamePlayerHandleFn = unsafe extern "C" fn(*mut (), i32, *mut Handle) -> i32;
pub type GameObjectHandleFn = unsafe extern "C" fn(*mut (), u32, *mut Handle) -> i32;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GameApi {
    pub ctx: *mut (),
    pub player_info: GamePlayerInfoFn,
    pub player_get_health: GamePlayerHealthFn,
    pub player_set_health: GamePlayerSetHealthFn,
    pub object_exists: GameObjectExistsFn,
    pub player_handle: GamePlayerHandleFn,
    pub object_handle: GameObjectHandleFn,
}

// The base table has no append-only tail. Pin its slots independently of size.
const _: () = {
    assert!(std::mem::offset_of!(GameApi, ctx) == 0);
    assert!(std::mem::offset_of!(GameApi, player_info) == std::mem::size_of::<usize>());
    assert!(std::mem::offset_of!(GameApi, player_get_health) == 2 * std::mem::size_of::<usize>());
    assert!(std::mem::offset_of!(GameApi, player_set_health) == 3 * std::mem::size_of::<usize>());
    assert!(std::mem::offset_of!(GameApi, object_exists) == 4 * std::mem::size_of::<usize>());
    assert!(std::mem::offset_of!(GameApi, player_handle) == 5 * std::mem::size_of::<usize>());
    assert!(std::mem::offset_of!(GameApi, object_handle) == 6 * std::mem::size_of::<usize>());
};

/// Additive player API, independently versioned from the base managed ABI (2).
pub const PLAYER_API_VERSION: u32 = 1;
pub const PLAYER_API_MAX_ENTRIES: i32 = 4096;
pub const PLAYER_API_MAX_TEXT: i32 = 16384;

macro_rules! game_records {
    ($($name:ident { $(pub $field:ident: $ty:ty,)* })*) => {
        $(
            #[repr(C)]
            #[derive(Clone, Copy, Debug, Default)]
            pub struct $name { $(pub $field: $ty,)* }
        )*
    };
}

include!("abi_records.rs");

/// Buffer calls: null output + capacity 0 queries required count; status 4 means
/// insufficient capacity (no partial copy); status 0 writes the actual count.
/// The base GameApi context token is passed to every function.
macro_rules! game_tables {
    ($($name:ident { $(pub $field:ident: $ty:ty,)* })*) => {
        $(
            #[repr(C)]
            #[derive(Clone, Copy)]
            pub struct $name { $(pub $field: $ty,)* }
        )*
    };
}

include!("abi_tables.rs");

pub use crate::player_view::{PlayerViewApiV1, PlayerViewPositionV1};
pub use crate::private_point_light::{
    PointLightHandleV1, PointLightStateV1, PrivatePointLightApiV1,
};
