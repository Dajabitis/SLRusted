use super::super::{resolve_player_v1, with_player_api};
use super::wire::{EntityHandle, ReadStatus, Vec3f};
use core::ffi::c_void;
use slforge_inprocess::production::Handle;

pub(super) unsafe extern "C" fn try_get_effective_view_position(
    context: *mut c_void,
    player: EntityHandle,
    result: *mut Vec3f,
) -> i32 {
    with_player_api(context.cast(), false, |api| {
        if result.is_null() {
            return ReadStatus::InvalidArgument as i32;
        }
        let handle = Handle { id: player.id, generation: player.generation };
        let Some(viewer) = resolve_player_v1(api, handle) else {
            return ReadStatus::Unavailable as i32;
        };
        // SAFETY: with_player_api holds the owner read permit for the published game context.
        let position = unsafe {
            (&*api.session).ready_effective_player_view_position(
                viewer, &*api.players, &*api.world, &*api.server,
            )
        };
        let Some([x, y, z]) = position else { return ReadStatus::Unavailable as i32 };
        // SAFETY: the trusted caller supplies aligned writable Vec3f storage for this call.
        unsafe { result.write(Vec3f { x, y, z }) };
        ReadStatus::Ok as i32
    })
}
