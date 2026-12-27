//! Plugins that decide who gets in, while the client already has its connection.

use sl_game::auth::kicked_payload;

use super::super::with_player_api;
use super::accepted;

/// `connection, bytes of the user id, bytes of the address`.
const NEWCOMER_VALUES: usize = 3;

/// LiteNetLib leaves out what does not fit into its one disconnect packet.
const MOST_REASON: usize = 900;

/// The pointer must be a readable ABI buffer for this synchronous call.
unsafe fn text<'a>(data: *const u8, len: i32) -> Option<&'a str> {
    let len = usize::try_from(len)
        .ok()
        .filter(|&len| len <= sl_net::MOST_POPUP)?;
    // SAFETY: the caller guarantees `len` readable bytes.
    std::str::from_utf8(unsafe { std::slice::from_raw_parts(data, len) }).ok()
}

pub(super) unsafe extern "C" fn newcomers_listen(ctx: *mut (), listen: i32) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        (&mut *api.server).hold_newcomers(listen != 0, api.now);
        0
    })
}

/// Takes the next one who waits. The connection is 0 when there is nobody.
pub(super) unsafe extern "C" fn newcomer_next(
    ctx: *mut (),
    out: *mut i32,
    names: *mut u8,
    cap: i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if out.is_null() || names.is_null() {
            return 3;
        }
        let mut values = [0; NEWCOMER_VALUES];
        if let Some(newcomer) = (&mut *api.server).next_newcomer() {
            let (user_id, address) = (newcomer.user_id.as_bytes(), newcomer.address.as_bytes());
            let all = [user_id, address].concat();
            values[0] = newcomer.conn;
            // Both are short; one that is not stays unknown.
            if all.len() <= usize::try_from(cap).unwrap_or(0) {
                std::ptr::copy_nonoverlapping(all.as_ptr(), names, all.len());
                values[1] = user_id.len() as i32;
                values[2] = address.len() as i32;
            }
        }
        std::ptr::copy_nonoverlapping(values.as_ptr(), out, NEWCOMER_VALUES);
        0
    })
}

/// Lets them in, or disconnects them when there is a reason, even an empty one. That works for
/// those inside too.
pub(super) unsafe extern "C" fn newcomer_answer(
    ctx: *mut (),
    conn: i32,
    reason: *const u8,
    len: i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let server = &mut *api.server;
        if reason.is_null() {
            return accepted(server.accept_newcomer(conn));
        }
        let Some(reason) = text(reason, len) else {
            return 3;
        };
        if !server.has_connection(conn) {
            return 2;
        }
        let end = reason.floor_char_boundary(MOST_REASON);
        server.disconnect_with_data(conn, kicked_payload(&reason[..end]));
        0
    })
}

/// Shows them a text, or takes it away when there is none.
pub(super) unsafe extern "C" fn newcomer_popup(
    ctx: *mut (),
    conn: i32,
    data: *const u8,
    len: i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let server = &mut *api.server;
        if data.is_null() {
            return accepted(server.clear_popup(conn, api.now));
        }
        let Some(text) = text(data, len) else {
            return 3;
        };
        accepted(server.show_popup(conn, text, api.now))
    })
}

/// 0 for one that is gone, 1 while it waits, 2 inside, 3 when its scene is ready.
pub(super) unsafe extern "C" fn connection_state(ctx: *mut (), conn: i32, out: *mut i32) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        if out.is_null() {
            return 3;
        }
        let server = &*api.server;
        out.write(if server.is_waiting(conn) {
            1
        } else if server.is_ready(conn) {
            3
        } else if server.has_connection(conn) {
            2
        } else {
            0
        });
        0
    })
}

pub(super) unsafe extern "C" fn server_slots(ctx: *mut (), out: *mut i32) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        if out.is_null() {
            return 3;
        }
        out.write(i32::try_from((&*api.server).slots()).unwrap_or(i32::MAX));
        0
    })
}

/// Those who take a slot: neither the host, nor dummies, nor who still waits.
pub(super) unsafe extern "C" fn server_players(ctx: *mut (), out: *mut i32) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        if out.is_null() {
            return 3;
        }
        out.write(i32::try_from((&*api.server).inside()).unwrap_or(i32::MAX));
        0
    })
}
