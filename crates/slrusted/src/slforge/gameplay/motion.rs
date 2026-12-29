//! How players move: a throw upwards and the gravity of rooms.

use slforge_host::game::Handle;

use super::super::{resolve_player_v1, with_player_api};
use super::map_reads::room_state;

/// The same limit as for the gravity of one player.
const MOST_GRAVITY: f32 = 100_000.0;

/// Players at a higher speed leave the map before anything can stop them.
const MOST_LAUNCH_SPEED: f32 = 100.0;

pub(super) unsafe extern "C" fn player_launch(ctx: *mut (), handle: Handle, speed: f32) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if !(speed > 0.0 && speed <= MOST_LAUNCH_SPEED) {
            return 3;
        }
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        let session = &mut *api.session;
        if session.launch(conn, speed, &*api.players, &mut *api.server, api.now) {
            0
        } else {
            2
        }
    })
}

/// Three numbers of the room's gravity.
pub(super) unsafe extern "C" fn room_gravity(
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
        let gravity = session.room_gravity(index);
        std::ptr::copy_nonoverlapping(gravity.as_ptr(), out, gravity.len());
        0
    })
}

/// Three numbers of the new gravity, or null for that of everywhere else.
pub(super) unsafe extern "C" fn room_set_gravity(
    ctx: *mut (),
    world_id: u64,
    index: u32,
    gravity: *const f32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let session = &mut *api.session;
        let index = index as usize;
        // SAFETY: the caller guarantees null or three numbers; they need no alignment here.
        let gravity = (!gravity.is_null()).then(|| gravity.cast::<[f32; 3]>().read_unaligned());
        if gravity.is_some_and(|g| !g.iter().all(|v| v.is_finite() && v.abs() <= MOST_GRAVITY)) {
            return 3;
        }
        if room_state(session, index).is_none_or(|room| room.world_id != world_id) {
            return 2;
        }
        session.set_room_gravity(index, gravity, &*api.players, &mut *api.server, api.now);
        0
    })
}
