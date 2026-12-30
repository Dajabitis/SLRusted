//! World operations through the same owner-command permit as GameplayApiV1.
use super::gameplay::{object_handle, resolve_object};
use super::{GameApiContext, resolve_player_v1, with_player_api};
use sl_game::admin_toys::PluginPrimitive;
use slforge_host::game::{Handle, PoseV1, PrimitiveV1, PrivateVisualV1, WorldApiV1};

fn accepted(value: bool) -> i32 {
    if value { 0 } else { 2 }
}
fn valid_pose(p: PoseV1) -> bool {
    p.position
        .iter()
        .all(|v| v.is_finite() && v.abs() <= 100_000.0)
        && p.rotation.iter().all(|v| v.is_finite())
        && (p.rotation.iter().map(|v| v * v).sum::<f32>() - 1.0).abs() <= 0.001
        && p.scale.iter().all(|v| (0.001..=100.0).contains(v))
}
fn valid_color(c: [f32; 4]) -> bool {
    c.iter().all(|v| (0.0..=1.0).contains(v))
}
fn primitive(v: PrimitiveV1) -> Option<PluginPrimitive> {
    let spec = PluginPrimitive {
        shape: v.shape,
        position: v.pose.position,
        rotation: v.pose.rotation,
        scale: v.pose.scale,
        color: v.color,
        flags: u8::try_from(v.flags).ok()?,
    };
    spec.valid().then_some(spec)
}
unsafe fn read_color(ptr: *const f32) -> Option<[f32; 4]> {
    // SAFETY: trusted ABI caller supplies four readable floats.
    let value = unsafe { ptr.cast::<[f32; 4]>().as_ref() }.copied()?;
    valid_color(value).then_some(value)
}
fn private_recipient(api: &GameApiContext, id: PrivateVisualV1) -> Option<i32> {
    // SAFETY: called only with the live context and permit.
    let session = unsafe { &*api.session };
    let world = unsafe { &*api.world };
    if id.world_id != session.world_id() {
        return None;
    }
    let conn = world.private_visual_recipient(id.net_id)?;
    (world.player(conn) == Some(id.recipient_net_id)).then_some(conn)
}
unsafe extern "C" fn attachments(
    ctx: *mut (),
    handle: Handle,
    serial: u32,
    generation: u64,
    code: u32,
    out: *mut u32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if out.is_null() || serial == 0 {
            return 3;
        }
        let Ok(serial) = u16::try_from(serial) else {
            return 3;
        };
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        let session = &mut *api.session;
        if !session
            .inventories()
            .is_some_and(|inv| inv.carries_generation(conn, serial, generation))
        {
            return 2;
        }
        let Some(actual) = session.plugin_set_attachments(conn, serial, code) else {
            return 2;
        };
        *out = actual;
        0
    })
}
unsafe extern "C" fn door_lock(
    ctx: *mut (),
    handle: Handle,
    component: u32,
    reason: u32,
    enabled: i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        // `Isolation` is what plugins of LabAPI lock with; the server only sets it itself where
        // the config isolates the checkpoints. Never clear decontamination, warhead or SCP locks.
        use sl_game::doors::lock;
        if ![lock::ADMIN_COMMAND, lock::ISOLATION]
            .map(u32::from)
            .contains(&reason)
            || !(0..=1).contains(&enabled)
        {
            return 3;
        }
        if api.doors.is_null() {
            return 1;
        }
        if !resolve_object(api, handle) {
            return 2;
        }
        let doors = &mut *api.doors;
        let world = &mut *api.world;
        let key = (handle.id, component as usize);
        if !doors
            .ra_doors(world)
            .iter()
            .any(|d| (d.net_id, d.component) == key)
        {
            return 2;
        }
        doors.change_component_lock(world, key, reason as u16, enabled != 0);
        0
    })
}
unsafe extern "C" fn door_repair(ctx: *mut (), handle: Handle, component: u32) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if api.doors.is_null() {
            return 1;
        }
        if !resolve_object(api, handle) {
            return 2;
        }
        accepted((&mut *api.doors).repair(&mut *api.world, handle.id, component as usize))
    })
}
unsafe extern "C" fn door_animation(
    ctx: *mut (),
    handle: Handle,
    component: u32,
    a: *mut f32,
    b: *mut f32,
    c: *mut i32,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        if a.is_null() || b.is_null() || c.is_null() {
            return 3;
        }
        if api.doors.is_null() {
            return 1;
        }
        if !resolve_object(api, handle) {
            return 2;
        }
        let Some((x, y, z)) =
            (&*api.doors).animation_state(&*api.world, (handle.id, component as usize))
        else {
            return 2;
        };
        *a = x;
        *b = y;
        *c = i32::from(z);
        0
    })
}
unsafe extern "C" fn room_color(ctx: *mut (), world_id: u64, index: u32, color: *const f32) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(color) = read_color(color) else {
            return 3;
        };
        let s = &mut *api.session;
        let room = index as usize;
        if s.world_id() != world_id || room >= s.room_count() || !s.room_has_light(room) {
            return 2;
        }
        s.set_room_color(Some(room), color, &mut *api.world);
        0
    })
}
unsafe extern "C" fn pickup_spawn(
    ctx: *mut (),
    item: i32,
    pose: *const PoseV1,
    out: *mut Handle,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(pose) = pose.as_ref().copied() else {
            return 3;
        };
        if out.is_null() || item < 0 || !valid_pose(pose) {
            return 3;
        }
        let Some(id) = (&mut *api.session).plugin_spawn_scaled_pickup(
            item,
            pose.position,
            pose.rotation,
            pose.scale,
            &mut *api.world,
            &mut *api.server,
            api.now,
        ) else {
            return 2;
        };
        let Some(handle) = object_handle(api, id) else {
            // Roll back the spawn: never leak a live object the plugin cannot address.
            let _ = (&mut *api.session).plugin_destroy_pickup(
                id,
                &mut *api.world,
                &mut *api.server,
                api.now,
            );
            return 2;
        };
        *out = handle;
        0
    })
}
unsafe extern "C" fn pickup_destroy(ctx: *mut (), handle: Handle) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if !resolve_object(api, handle) {
            return 2;
        }
        accepted((&mut *api.session).plugin_destroy_pickup(
            handle.id,
            &mut *api.world,
            &mut *api.server,
            api.now,
        ))
    })
}
unsafe extern "C" fn primitive_spawn(
    ctx: *mut (),
    value: *const PrimitiveV1,
    out: *mut Handle,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(spec) = value.as_ref().copied().and_then(primitive) else {
            return 3;
        };
        if out.is_null() {
            return 3;
        }
        let Some(id) = (&mut *api.session).plugin_spawn_primitive(
            spec,
            None,
            &mut *api.world,
            &mut *api.server,
            api.now,
        ) else {
            return 2;
        };
        let Some(handle) = object_handle(api, id) else {
            let _ = (&mut *api.session).destroy_admin_toy(
                id,
                &mut *api.world,
                &mut *api.server,
                api.now,
            );
            return 2;
        };
        *out = handle;
        0
    })
}
unsafe extern "C" fn toy_transform(ctx: *mut (), handle: Handle, pose: *const PoseV1) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(p) = pose.as_ref().copied().filter(|p| valid_pose(*p)) else {
            return 3;
        };
        if !resolve_object(api, handle) {
            return 2;
        }
        accepted((&mut *api.session).set_admin_toy_transform(
            handle.id,
            Some(p.position),
            Some(p.rotation),
            Some(p.scale),
            &mut *api.world,
            &mut *api.server,
            api.now,
        ))
    })
}
unsafe extern "C" fn toy_destroy(ctx: *mut (), handle: Handle) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if !resolve_object(api, handle) || !(&*api.session).admin_toy_handles(handle.id) {
            return 2;
        }
        accepted(
            (&mut *api.session)
                .destroy_admin_toy(handle.id, &mut *api.world, &mut *api.server, api.now)
                .is_some(),
        )
    })
}
unsafe extern "C" fn toy_color(ctx: *mut (), handle: Handle, color: *const f32) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(color) = read_color(color) else {
            return 3;
        };
        if !resolve_object(api, handle) {
            return 2;
        }
        accepted((&mut *api.session).set_admin_toy_primitive_color(
            handle.id,
            color,
            &mut *api.world,
        ))
    })
}
unsafe extern "C" fn toy_text(ctx: *mut (), handle: Handle, text: *const u8, len: i32) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if !(0..=4096).contains(&len) || text.is_null() {
            return 3;
        }
        let Ok(text) = std::str::from_utf8(std::slice::from_raw_parts(text, len as usize)) else {
            return 3;
        };
        if text.contains('\0') {
            return 3;
        }
        if !resolve_object(api, handle) {
            return 2;
        }
        accepted((&mut *api.session).set_admin_toy_text(handle.id, Some(text), &mut *api.world))
    })
}
unsafe extern "C" fn private_spawn(
    ctx: *mut (),
    player: Handle,
    value: *const PrimitiveV1,
    out: *mut PrivateVisualV1,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(spec) = value.as_ref().copied().and_then(primitive) else {
            return 3;
        };
        if out.is_null() || spec.flags != 2 {
            return 3;
        }
        let Some(conn) = resolve_player_v1(api, player) else {
            return 2;
        };
        if conn <= 0 || !(&*api.server).is_ready(conn) {
            return 2;
        }
        let Some(recipient_net_id) = (&*api.world).player(conn) else {
            return 2;
        };
        let s = &mut *api.session;
        let Some(id) =
            s.plugin_spawn_primitive(spec, Some(conn), &mut *api.world, &mut *api.server, api.now)
        else {
            return 2;
        };
        *out = PrivateVisualV1 {
            world_id: s.world_id(),
            net_id: id,
            recipient_net_id,
        };
        0
    })
}
unsafe extern "C" fn private_update(
    ctx: *mut (),
    id: PrivateVisualV1,
    pose: *const PoseV1,
    color: *const f32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(p) = pose.as_ref().copied().filter(|p| valid_pose(*p)) else {
            return 3;
        };
        let Some(color) = read_color(color) else {
            return 3;
        };
        if private_recipient(api, id).is_none() {
            return 2;
        }
        // Shape is unchanged by update; its value is only used for validation.
        let spec = PluginPrimitive {
            shape: 0,
            position: p.position,
            rotation: p.rotation,
            scale: p.scale,
            color,
            flags: 2,
        };
        accepted((&mut *api.session).plugin_update_private_primitive(
            id.net_id,
            spec,
            &mut *api.world,
        ))
    })
}
unsafe extern "C" fn private_destroy(ctx: *mut (), id: PrivateVisualV1) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(conn) = private_recipient(api, id) else {
            return 2;
        };
        accepted((&*api.session).plugin_destroy_private_primitive(
            id.net_id,
            conn,
            &mut *api.world,
            &mut *api.server,
            api.now,
        ))
    })
}

pub(super) fn table() -> WorldApiV1 {
    WorldApiV1 {
        attachments,
        door_lock,
        door_repair,
        door_animation,
        room_color,
        pickup_spawn,
        pickup_destroy,
        primitive_spawn,
        toy_transform,
        toy_destroy,
        toy_color,
        toy_text,
        private_spawn,
        private_update,
        private_destroy,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn layout_and_no_context() {
        assert_eq!(std::mem::size_of::<PoseV1>(), 40);
        assert_eq!(std::mem::size_of::<PrimitiveV1>(), 64);
        assert_eq!(std::mem::size_of::<PrivateVisualV1>(), 16);
        assert_eq!(
            std::mem::size_of::<WorldApiV1>(),
            15 * std::mem::size_of::<usize>()
        );
        let rc =
            unsafe { (table().private_destroy)(std::ptr::null_mut(), PrivateVisualV1::default()) };
        assert!(matches!(rc, 1 | 2));
    }
    #[test]
    fn validation() {
        let mut p = PoseV1 {
            position: [0.0; 3],
            rotation: [0., 0., 0., 1.],
            scale: [1.; 3],
        };
        assert!(valid_pose(p));
        p.scale[0] = f32::NAN;
        assert!(!valid_pose(p));
        assert!(!valid_color([0., 0., 0., 2.]));
    }
}
