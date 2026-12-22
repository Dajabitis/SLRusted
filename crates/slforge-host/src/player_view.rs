//! Optional single-read leaf. Not part of the ABI22/PlayerApiV1/WorldApiV1 tables.
use crate::game::Handle;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PlayerViewPositionV1 {
    pub position: [f32; 3],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PlayerViewApiV1 {
    pub effective_position: unsafe extern "C" fn(*mut (), Handle, *mut PlayerViewPositionV1) -> i32,
}

const _: [(); 12] = [(); std::mem::size_of::<PlayerViewPositionV1>()];
const _: [(); std::mem::size_of::<usize>()] = [(); std::mem::size_of::<PlayerViewApiV1>()];
