//! The one function behind the many small things of the game world that plugins read and change.
//! What can be asked is in [`sl_game::session::plugins::world`].

use sl_game::session::plugins::world::Surroundings;
use slforge_host::game::Handle;

use super::super::{copy_player_buffer, resolve_player_v1, with_player_api};
use super::text_up_to;

/// A page of text on a toy still fits.
const MOST_REQUEST: i32 = 64 * 1024;
const MOST_REPLY: i32 = 16 * 1024 * 1024;

/// Answers with `+` and JSON, or `-` and what is wrong. A reply that does not fit tells its size;
/// only questions get long ones, so nothing is changed twice.
pub(super) unsafe extern "C" fn world_request(
    ctx: *mut (),
    handle: Handle,
    bytes: *const u8,
    len: i32,
    out: *mut u8,
    cap: i32,
    count: *mut i32,
) -> i32 {
    // SAFETY: the caller gives readable text.
    let Some(request) = (unsafe { text_up_to(bytes, len, MOST_REQUEST) }) else {
        return 3;
    };
    if count.is_null() || out.is_null() || !(4096..=MOST_REPLY).contains(&cap) {
        return 3;
    }
    with_player_api(ctx, true, |api| {
        // Zero for a request that is about nobody.
        let conn = if handle.id == 0 {
            None
        } else {
            let Some(conn) = resolve_player_v1(api, handle) else {
                return 2;
            };
            Some(conn)
        };
        // SAFETY: with_player_api holds the context and the write permit, and the parts are apart.
        let answer = unsafe {
            (*api.session).plugin_world_request(
                &request,
                conn,
                Surroundings {
                    players: &*api.players,
                    world: &mut *api.world,
                    doors: api.doors.as_mut(),
                    server: &mut *api.server,
                    now: api.now,
                },
            )
        };
        let reply = match answer {
            Ok(reply) => format!("+{reply}"),
            Err(error) => {
                let error: String = error.chars().take(500).collect();
                format!("-{error}")
            }
        };
        // SAFETY: the caller gives room for `cap` bytes and a count.
        unsafe { copy_player_buffer(reply.as_bytes(), out, cap, count, MOST_REPLY) }
    })
}
