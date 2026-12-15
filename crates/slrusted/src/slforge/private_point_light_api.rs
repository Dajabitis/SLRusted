//! A typed light leaf over the existing owner-command and private world paths.
use super::{GameApiContext, resolve_player_v1, with_player_api};
use sl_game::admin_toys::PointLightSpec;
use slforge_inprocess::production::{
    Handle, PointLightHandleV1, PointLightStateV1, PrivatePointLightApiV1,
};

fn recipient(api: &GameApiContext, id: PointLightHandleV1) -> Option<i32> {
    // SAFETY: only called under the live owner Game API permit.
    let session = unsafe { &*api.session };
    let world = unsafe { &*api.world };
    if id.scene != session.world_id() {
        return None;
    }
    let conn = world.private_visual_recipient(id.net_id)?;
    (world.player(conn) == Some(id.recipient_net_id)).then_some(conn)
}

fn spec(state: PointLightStateV1) -> Option<PointLightSpec> {
    let v = PointLightSpec {
        position: state.position,
        color: state.color,
        intensity: state.intensity,
        range: state.range,
    };
    v.valid().then_some(v)
}

unsafe extern "C" fn spawn(
    ctx: *mut (),
    player: Handle,
    value: *const PointLightStateV1,
    out: *mut PointLightHandleV1,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(out) = out.as_mut() else { return 3 };
        *out = PointLightHandleV1::default();
        let Some(spec) = value.as_ref().copied().and_then(spec) else {
            return 3;
        };
        let Some(conn) = resolve_player_v1(api, player) else {
            return 2;
        };
        let world = &mut *api.world;
        let session = &*api.session;
        let Some(recipient_net_id) = world.player(conn) else {
            return 2;
        };
        let recipient_incarnation = session.plugin_player_incarnation(conn);
        if recipient_incarnation == 0 {
            return 2;
        }
        // The reused private visual path requires a ready non-host recipient.
        let Some(net_id) =
            session.plugin_spawn_private_point_light(spec, conn, world, &mut *api.server, api.now)
        else {
            return 2;
        };
        *out = PointLightHandleV1 {
            scene: session.world_id(),
            recipient_incarnation,
            net_id,
            recipient_net_id,
        };
        0
    })
}

unsafe extern "C" fn update(
    ctx: *mut (),
    id: PointLightHandleV1,
    value: *const PointLightStateV1,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(spec) = value.as_ref().copied().and_then(spec) else {
            return 3;
        };
        let Some(conn) = recipient(api, id) else {
            return 2;
        };
        let session = &*api.session;
        if id.recipient_incarnation == 0
            || id.recipient_incarnation != session.plugin_player_incarnation(conn)
        {
            return 2;
        }
        if session
            .plugin_update_private_point_light(id.net_id, conn, spec, &mut *api.world)
            .is_some()
        {
            0
        } else {
            2
        }
    })
}

unsafe extern "C" fn retire(ctx: *mut (), id: PointLightHandleV1) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(conn) = recipient(api, id) else {
            return 2;
        };
        // Cleanup may remove this exact old light after a role change. Scene,
        // native observer, recipient net ID and light prefab must still match.
        // The managed tracker restricts this call to the original owner.
        if (&*api.session).plugin_destroy_private_point_light(
            id.net_id,
            conn,
            &mut *api.world,
            &mut *api.server,
            api.now,
        ) {
            0
        } else {
            2
        }
    })
}

pub(super) fn table() -> PrivatePointLightApiV1 {
    PrivatePointLightApiV1 {
        spawn,
        update,
        retire,
    }
}
