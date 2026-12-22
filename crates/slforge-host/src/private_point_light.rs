//! Optional leaf contract. Not part of the ABI22/WorldApiV1 manifest.
use crate::game::Handle;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PointLightHandleV1 {
    pub scene: u64,
    pub recipient_incarnation: u64,
    pub net_id: u32,
    pub recipient_net_id: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PointLightStateV1 {
    pub position: [f32; 3],
    pub color: [f32; 4],
    pub intensity: f32,
    pub range: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PrivatePointLightApiV1 {
    pub spawn: unsafe extern "C" fn(
        *mut (),
        Handle,
        *const PointLightStateV1,
        *mut PointLightHandleV1,
    ) -> i32,
    pub update: unsafe extern "C" fn(*mut (), PointLightHandleV1, *const PointLightStateV1) -> i32,
    pub retire: unsafe extern "C" fn(*mut (), PointLightHandleV1) -> i32,
}

const _: [(); 24] = [(); std::mem::size_of::<PointLightHandleV1>()];
const _: [(); 36] = [(); std::mem::size_of::<PointLightStateV1>()];
const _: [(); 3 * std::mem::size_of::<usize>()] =
    [(); std::mem::size_of::<PrivatePointLightApiV1>()];
