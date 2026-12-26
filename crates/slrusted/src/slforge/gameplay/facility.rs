//! Details of the map, and the server's own commands.

use super::super::{copy_player_buffer, with_player_api};
use super::broadcast_text;
use super::map_reads::room_state;

/// Four numbers of the room's rotation in the world.
pub(super) unsafe extern "C" fn room_rotation(
    ctx: *mut (),
    world_id: u64,
    index: u32,
    out: *mut f32,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        let session = &*api.session;
        let index = index as usize;
        if out.is_null() {
            return 3;
        }
        if room_state(session, index).is_none_or(|room| room.world_id != world_id) {
            return 2;
        }
        let Some(rotation) = session.rooms_ref().room_rotation(index) else {
            return 2;
        };
        std::ptr::copy_nonoverlapping(rotation.as_ptr(), out, rotation.len());
        0
    })
}

/// Three numbers of the direction that the door faces.
pub(super) unsafe extern "C" fn door_forward(ctx: *mut (), net_id: u32, out: *mut f32) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        if api.doors.is_null() {
            return 1;
        }
        if out.is_null() {
            return 3;
        }
        let Some(forward) = (&*api.doors).door_forward(net_id) else {
            return 2;
        };
        std::ptr::copy_nonoverlapping(forward.as_ptr(), out, forward.len());
        0
    })
}

/// Runs with the console's own lines, after this frame.
pub(super) unsafe extern "C" fn server_command(ctx: *mut (), text: *const u8, len: i32) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(line) = broadcast_text(text, len).filter(|line| !line.contains('\n')) else {
            return 3;
        };
        (&mut *api.session).plugin_command(line);
        0
    })
}

pub(super) unsafe extern "C" fn map_info(ctx: *mut (), seed: *mut i32, holiday: *mut i32) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        if seed.is_null() || holiday.is_null() {
            return 3;
        }
        let (map_seed, active) = (&*api.session).plugin_map();
        seed.write(map_seed);
        holiday.write(active);
        0
    })
}

/// The name of a room's prefab, which its GameObject has too.
pub(super) unsafe extern "C" fn room_prefab(
    ctx: *mut (),
    world_id: u64,
    index: u32,
    out: *mut u8,
    capacity: i32,
    count: *mut i32,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        let session = &*api.session;
        let index = index as usize;
        if room_state(session, index).is_none_or(|room| room.world_id != world_id) {
            return 2;
        }
        let Some(prefab) = session.rooms_ref().room_prefab(index) else {
            return 2;
        };
        copy_player_buffer(prefab.as_bytes(), out, capacity, count, 256)
    })
}

/// `DoorNametagExtension.GetName`.
pub(super) unsafe extern "C" fn door_tag(
    ctx: *mut (),
    net_id: u32,
    component: u32,
    out: *mut u8,
    capacity: i32,
    count: *mut i32,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        if api.doors.is_null() {
            return 1;
        }
        let doors = (&*api.doors).ra_doors(&*api.world);
        let name = doors
            .into_iter()
            .find(|door| (door.net_id, door.component) == (net_id, component as usize))
            .and_then(|door| door.name);
        let Some(name) = name else {
            return 2;
        };
        copy_player_buffer(name.as_bytes(), out, capacity, count, 256)
    })
}
