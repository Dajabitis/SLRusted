//! Server-specific settings of plugins. They cross the border in the game's own wire format.

use sl_game::session::plugins::settings::SettingAnswer;
use sl_game::sss::read_entries_pack;
use slforge_host::game::Handle;

use super::super::{resolve_player_v1, with_player_api};
use super::accepted;

/// `who, what, type or version, id or tab`; `what` is 0 for nothing, 1 for a value, 2 for a status.
const ANSWER_VALUES: usize = 4;

/// The longest string of Mirror and its length.
const MOST_PAYLOAD: i32 = u16::MAX as i32 + 1;

/// 255 settings with long texts stay below this.
const MOST_PACK: i32 = 1 << 20;

/// The pointer must be a readable ABI buffer for this synchronous call.
unsafe fn bytes<'a>(data: *const u8, len: i32, most: i32) -> Option<&'a [u8]> {
    if data.is_null() || !(0..=most).contains(&len) {
        return None;
    }
    // SAFETY: the caller guarantees `len` readable bytes.
    Some(unsafe { std::slice::from_raw_parts(data, len as usize) })
}

/// No data at all means that the plugins are gone.
pub(super) unsafe extern "C" fn settings_define(ctx: *mut (), data: *const u8, len: i32) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let defined = if data.is_null() {
            None
        } else {
            let pack = bytes(data, len, MOST_PACK).and_then(read_entries_pack);
            let Some((_, settings)) = pack else {
                return 3;
            };
            Some(settings)
        };
        (&mut *api.session).plugin_define_settings(defined, &mut *api.server, api.now);
        0
    })
}

pub(super) unsafe extern "C" fn settings_send(
    ctx: *mut (),
    handle: Handle,
    data: *const u8,
    len: i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some((version, settings)) = bytes(data, len, MOST_PACK).and_then(read_entries_pack)
        else {
            return 3;
        };
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        let session = &mut *api.session;
        accepted(session.plugin_send_settings(conn, version, settings, &mut *api.server, api.now))
    })
}

pub(super) unsafe extern "C" fn settings_update(
    ctx: *mut (),
    handle: Handle,
    id: i32,
    type_code: i32,
    data: *const u8,
    len: i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let (Some(payload), Ok(type_code)) = (bytes(data, len, MOST_PACK), u8::try_from(type_code))
        else {
            return 3;
        };
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        let (session, server) = (&mut *api.session, &mut *api.server);
        accepted(session.plugin_update_setting(conn, id, type_code, payload, server, api.now))
    })
}

/// Takes the oldest answer of a player. The buffer has to hold the longest one.
pub(super) unsafe extern "C" fn settings_next(
    ctx: *mut (),
    out: *mut i32,
    payload: *mut u8,
    cap: i32,
    written: *mut i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if out.is_null() || payload.is_null() || written.is_null() || cap < MOST_PAYLOAD {
            return 3;
        }
        let mut values = [0; ANSWER_VALUES];
        *written = 0;
        match (&mut *api.session).plugin_next_setting_answer() {
            None => {}
            Some((conn, SettingAnswer::Status { version, tab_open })) => {
                values = [conn, 2, version, i32::from(tab_open)];
            }
            Some((
                conn,
                SettingAnswer::Value {
                    type_code,
                    id,
                    payload: value,
                },
            )) => {
                // Checked by the game's rules already, so it is one string at most.
                let len = value.len().min(cap as usize);
                std::ptr::copy_nonoverlapping(value.as_ptr(), payload, len);
                *written = len as i32;
                values = [conn, 1, i32::from(type_code), id];
            }
        }
        std::ptr::copy_nonoverlapping(values.as_ptr(), out, ANSWER_VALUES);
        0
    })
}
