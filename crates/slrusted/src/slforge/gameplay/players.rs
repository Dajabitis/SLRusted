//! What plugins do to players and read about them, beyond the first version of the table.

use slforge_host::game::{Handle, PLAYER_API_MAX_ENTRIES};

use super::super::{copy_player_buffer, resolve_player_v1, with_player_api};
use super::{accepted, broadcast_text, text};

/// `StatusEffectBase.Intensity`: without a duration of its own.
pub(super) unsafe extern "C" fn effect_assign(
    ctx: *mut (),
    handle: Handle,
    name: *const u8,
    len: i32,
    intensity: i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(name) = text(name, len) else {
            return 3;
        };
        let Ok(intensity) = u8::try_from(intensity) else {
            return 3;
        };
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        accepted((&mut *api.session).plugin_assign_effect(
            conn,
            &name,
            intensity,
            &*api.players,
            &mut *api.world,
            &mut *api.server,
            api.now,
        ))
    })
}

/// `Hitmarker.SendHitmarkerDirectly`. `kind` is a `HitmarkerType`: 0 none, 1 regular, 2 blocked.
pub(super) unsafe extern "C" fn player_hitmarker(
    ctx: *mut (),
    handle: Handle,
    size: f32,
    audio: i32,
    kind: i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if !size.is_finite() || !(0..=2).contains(&kind) {
            return 3;
        }
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        accepted((&*api.session).show_hitmarker(
            conn,
            size,
            audio != 0,
            kind,
            &*api.players,
            &mut *api.server,
            api.now,
        ))
    })
}

/// `StatusEffectBase.DisableEffect`.
pub(super) unsafe extern "C" fn effect_end(
    ctx: *mut (),
    handle: Handle,
    name: *const u8,
    len: i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(name) = text(name, len) else {
            return 3;
        };
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        accepted((&mut *api.session).plugin_end_effect(
            conn,
            &name,
            &*api.players,
            &mut *api.world,
            &mut *api.server,
        ))
    })
}

pub(super) unsafe extern "C" fn player_explode(ctx: *mut (), handle: Handle) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        accepted((&mut *api.session).plugin_explode(
            conn,
            &*api.players,
            &mut *api.world,
            &mut *api.server,
            api.now,
        ))
    })
}

pub(super) unsafe extern "C" fn player_kill_reason(
    ctx: *mut (),
    handle: Handle,
    reason: *const u8,
    reason_len: i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(reason) = broadcast_text(reason, reason_len) else {
            return 3;
        };
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        accepted((&mut *api.session).plugin_kill(
            conn,
            &reason,
            &*api.players,
            &mut *api.world,
            &mut *api.server,
            api.now,
        ))
    })
}

/// `role` -1 (`RoleTypeId.None`) ends the disguise.
pub(super) unsafe extern "C" fn player_set_fake_role(
    ctx: *mut (),
    handle: Handle,
    role: i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Ok(role) = i8::try_from(role) else {
            return 3;
        };
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        accepted((&mut *api.session).plugin_set_fake_role(
            conn,
            (role != sl_game::roles::role::NONE).then_some(role),
            &*api.players,
            &mut *api.server,
            api.now,
        ))
    })
}

/// `role` -1 tells the viewer what the others are told. `unit` -1 keeps the player's own unit.
pub(super) unsafe extern "C" fn player_set_seen_role(
    ctx: *mut (),
    handle: Handle,
    viewer: Handle,
    role: i32,
    unit: i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Ok(role) = i8::try_from(role) else {
            return 3;
        };
        let unit_name_id = match unit {
            -1 => None,
            unit => match u8::try_from(unit) {
                Ok(unit) => Some(unit),
                Err(_) => return 3,
            },
        };
        let (Some(conn), Some(viewer)) = (
            resolve_player_v1(api, handle),
            resolve_player_v1(api, viewer),
        ) else {
            return 2;
        };
        let seen = (role != sl_game::roles::role::NONE)
            .then_some(sl_game::session::plugins::players::SeenRole { role, unit_name_id });
        accepted((&mut *api.session).plugin_set_seen_role(
            conn,
            viewer,
            seen,
            &*api.players,
            &mut *api.server,
            api.now,
        ))
    })
}

pub(super) unsafe extern "C" fn player_set_ghost(ctx: *mut (), handle: Handle, on: i32) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if !(0..=1).contains(&on) {
            return 3;
        }
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        accepted((&mut *api.session).plugin_set_ghost(
            conn,
            on != 0,
            &*api.players,
            &mut *api.server,
            api.now,
        ))
    })
}

pub(super) unsafe extern "C" fn player_ghost(ctx: *mut (), handle: Handle, out: *mut i32) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        if out.is_null() {
            return 3;
        }
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        out.write(i32::from((&*api.session).is_ghost(conn)));
        0
    })
}

pub(super) unsafe extern "C" fn player_console(
    ctx: *mut (),
    handle: Handle,
    text: *const u8,
    text_len: i32,
    color: *const u8,
    color_len: i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let (Some(text), Some(color)) = (
            broadcast_text(text, text_len),
            broadcast_text(color, color_len),
        ) else {
            return 3;
        };
        // The color ends at the first `#` of the message.
        if color.contains('#') {
            return 3;
        }
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        (&mut *api.session).plugin_console(conn, text, color);
        0
    })
}

/// The round trip and the time since the last message in milliseconds, the two halves of the Remote
/// Admin permissions, and the bits of the body's height.
pub(super) unsafe extern "C" fn player_facts(
    ctx: *mut (),
    handle: Handle,
    out: *mut i32,
    cap: i32,
    count: *mut i32,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        let (session, server) = (&*api.session, &*api.server);
        let permissions = session
            .plugin_account(conn)
            .map_or(0, |known| known.permissions);
        let milliseconds = |seconds: f64| (seconds.max(0.0) * 1000.0) as i32;
        let quiet = server
            .last_message_time(conn)
            .map_or(0.0, |heard| api.now - heard);
        let values = [
            milliseconds(server.rtt(conn).unwrap_or(0.0)),
            milliseconds(quiet),
            permissions as i32,
            (permissions >> 32) as i32,
            session.plugin_body_height(conn).to_bits() as i32,
        ];
        if count.is_null() || out.is_null() || (cap as usize) < values.len() || cap < 0 {
            return 3;
        }
        std::ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        count.write(values.len() as i32);
        0
    })
}

pub(super) unsafe extern "C" fn player_address(
    ctx: *mut (),
    handle: Handle,
    out: *mut u8,
    cap: i32,
    count: *mut i32,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        let Some(account) = (&*api.session).plugin_account(conn) else {
            return 2;
        };
        copy_player_buffer(account.address.as_bytes(), out, cap, count, 256)
    })
}

/// The key of the player's Remote Admin group, empty without one.
pub(super) unsafe extern "C" fn player_group(
    ctx: *mut (),
    handle: Handle,
    out: *mut u8,
    cap: i32,
    count: *mut i32,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        let Some(account) = (&*api.session).plugin_account(conn) else {
            return 2;
        };
        copy_player_buffer(account.group.as_bytes(), out, cap, count, 256)
    })
}

/// The watched player's net id, 0 for nobody.
pub(super) unsafe extern "C" fn player_spectated(
    ctx: *mut (),
    handle: Handle,
    out: *mut u32,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        if out.is_null() {
            return 3;
        }
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        out.write((&*api.session).spectated_net_id(conn).unwrap_or(0));
        0
    })
}

pub(super) unsafe extern "C" fn player_stamina(ctx: *mut (), handle: Handle, out: *mut f32) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        if out.is_null() {
            return 3;
        }
        let Some(stamina) =
            resolve_player_v1(api, handle).and_then(|conn| (&*api.session).plugin_stamina(conn))
        else {
            return 2;
        };
        *out = stamina;
        0
    })
}

pub(super) unsafe extern "C" fn player_set_stamina(
    ctx: *mut (),
    handle: Handle,
    value: f32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if !value.is_finite() {
            return 3;
        }
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        accepted((&mut *api.session).plugin_set_stamina(conn, value))
    })
}

/// Bits of `player_flag`.
pub(super) unsafe extern "C" fn player_flags(ctx: *mut (), handle: Handle, out: *mut i32) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        if out.is_null() {
            return 3;
        }
        let flags =
            resolve_player_v1(api, handle).and_then(|c| (&*api.session).plugin_player_flags(c));
        let Some(flags) = flags else {
            return 2;
        };
        out.write(flags);
        0
    })
}

pub(super) unsafe extern "C" fn dummies(
    ctx: *mut (),
    out: *mut Handle,
    cap: i32,
    count: *mut i32,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        api.observe_world();
        match super::super::collect_player_roster(
            &mut api.handles,
            &*api.players,
            &*api.world,
            |conn| conn < 0,
            |handle, _| handle,
        ) {
            Ok(handles) => copy_player_buffer(&handles, out, cap, count, PLAYER_API_MAX_ENTRIES),
            Err(status) => status,
        }
    })
}

pub(super) unsafe extern "C" fn effect_extend(
    ctx: *mut (),
    handle: Handle,
    name: *const u8,
    len: i32,
    intensity: i32,
    duration: f32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let (Some(name), Ok(intensity)) = (text(name, len), u8::try_from(intensity)) else {
            return 3;
        };
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        accepted((&mut *api.session).plugin_extend_effect(
            conn,
            &name,
            intensity,
            duration,
            &*api.players,
            &mut *api.world,
            &mut *api.server,
            api.now,
        ))
    })
}
