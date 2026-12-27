//! Ragdolls, the items that leave the Pocket Dimension, and what a plugin shows where they land.

use mirror_proto::NetworkWriter;
use sl_game::pocket_dimension::ItemAction;
use sl_game::session::plugins::corpses::RagdollPlace;
use slforge_host::game::{Handle, PLAYER_API_MAX_ENTRIES};

use super::super::{copy_player_buffer, resolve_player_v1, with_player_api};
use super::{accepted, text};

/// The fixed part of [`ragdoll_details`] and the longest nickname of the game.
const MOST_DETAILS: i32 = 1200;

/// `AutosyncMessage`s of the game are far shorter.
const MOST_MESSAGE: i32 = 1024;

/// Position, rotation and scale.
type Pose = ([f32; 3], [f32; 4], [f32; 3]);

/// The pointer must be null or ten readable numbers for this synchronous call.
unsafe fn read_pose(pose: *const f32) -> Option<Pose> {
    if pose.is_null() {
        return None;
    }
    // SAFETY: the caller guarantees ten numbers; they need no alignment here.
    let [px, py, pz, rx, ry, rz, rw, sx, sy, sz] =
        unsafe { pose.cast::<[f32; 10]>().read_unaligned() };
    let (position, rotation, scale) = ([px, py, pz], [rx, ry, rz, rw], [sx, sy, sz]);
    let turn: f32 = rotation.iter().map(|v| v * v).sum();
    let is_usable = position
        .iter()
        .all(|v| v.is_finite() && v.abs() <= 100_000.0)
        && (turn - 1.0).abs() <= 0.001
        && scale.iter().all(|v| (0.0..=100.0).contains(v));
    is_usable.then_some((position, rotation, scale))
}

pub(super) unsafe extern "C" fn ragdolls(
    ctx: *mut (),
    out: *mut u32,
    cap: i32,
    count: *mut i32,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        let ids = (&*api.session).plugin_ragdolls(&*api.world);
        copy_player_buffer(&ids, out, cap, count, PLAYER_API_MAX_ENTRIES)
    })
}

/// Little endian: role, owner's player id, serial, creation time, position, rotation, scale, room,
/// kind, translation, subtype and weapon of the damage, whether it is consumed, and the nickname.
pub(super) unsafe extern "C" fn ragdoll_details(
    ctx: *mut (),
    net_id: u32,
    out: *mut u8,
    cap: i32,
    count: *mut i32,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        let Some(ragdoll) = (&mut *api.session).plugin_ragdoll(net_id, &*api.world) else {
            return 2;
        };
        let (info, hit) = (ragdoll.info, &ragdoll.hit);
        let mut w = NetworkWriter::new();
        w.write_i32(i32::from(info.role))
            .write_i32(info.owner_player_id)
            .write_u16(info.serial)
            .write_f64(info.creation_time);
        for part in info
            .position
            .iter()
            .chain(&info.rotation)
            .chain(&info.scale)
        {
            w.write_f32(*part);
        }
        w.write_i32(ragdoll.room.map_or(-1, |room| room as i32))
            .write_i32(i32::from(hit.kind))
            .write_i32(i32::from(hit.translation))
            .write_i32(i32::from(hit.subtype))
            .write_i32(hit.weapon)
            .write_bool(ragdoll.consumed);
        for byte in info.nickname.as_bytes() {
            w.write_u8(*byte);
        }
        copy_player_buffer(w.as_bytes(), out, cap, count, MOST_DETAILS)
    })
}

/// `cause` is the ragdoll that says how they died, 0 for none. Without a name the length is 0.
#[allow(clippy::too_many_arguments)]
pub(super) unsafe extern "C" fn ragdoll_spawn(
    ctx: *mut (),
    role: i32,
    owner: Handle,
    cause: u32,
    pose: *const f32,
    name: *const u8,
    name_len: i32,
    out: *mut u32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let (Some((position, rotation, scale)), Ok(role)) = (read_pose(pose), i8::try_from(role))
        else {
            return 3;
        };
        let nickname = if name_len == 0 {
            Some(String::new())
        } else {
            text(name, name_len)
        };
        let Some(nickname) = nickname.filter(|_| !out.is_null()) else {
            return 3;
        };
        let place = RagdollPlace {
            role,
            nickname: &nickname,
            position,
            rotation,
            scale,
            owner: resolve_player_v1(api, owner),
        };
        let spawned = (&mut *api.session).plugin_spawn_ragdoll(
            &place,
            cause,
            &*api.players,
            &mut *api.world,
            &mut *api.server,
            api.now,
        );
        if let Some(net_id) = spawned {
            out.write(net_id);
        }
        accepted(spawned.is_some())
    })
}

pub(super) unsafe extern "C" fn corpse_destroy(ctx: *mut (), net_id: u32) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        accepted((&mut *api.session).plugin_destroy_corpse(
            net_id,
            &mut *api.world,
            &mut *api.server,
            api.now,
        ))
    })
}

/// 1 for a warning or 2 for a return, and the pickup; both 0 when nothing is due. Whoever asks has
/// to go on asking: the server leaves the items to them for a second.
pub(super) unsafe extern "C" fn pocket_next(
    ctx: *mut (),
    what: *mut i32,
    net_id: *mut u32,
    position: *mut f32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if what.is_null() || net_id.is_null() || position.is_null() {
            return 3;
        }
        let (kind, id, at) = match (&mut *api.session).plugin_next_pocket_action(api.now) {
            Some(ItemAction::Warn { net_id, position }) => (1, net_id, position),
            Some(ItemAction::Return { net_id, position }) => (2, net_id, position),
            Some(ItemAction::Destroy { .. }) | None => (0, 0, [0.0; 3]),
        };
        what.write(kind);
        net_id.write(id);
        position.cast::<[f32; 3]>().write_unaligned(at);
        0
    })
}

/// Carries out what [`pocket_next`] has given: 1 warns, 2 lets the pickup fall.
pub(super) unsafe extern "C" fn pocket_do(
    ctx: *mut (),
    what: i32,
    net_id: u32,
    x: f32,
    y: f32,
    z: f32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let position = [x, y, z];
        if !position.iter().all(|v| v.is_finite()) {
            return 3;
        }
        let action = match what {
            1 => ItemAction::Warn { net_id, position },
            2 if (&*api.world).get(net_id).is_none() => return 2,
            2 => ItemAction::Return { net_id, position },
            _ => return 3,
        };
        (&mut *api.session).carry_out_pocket_actions(
            &[action],
            &mut *api.world,
            &mut *api.server,
            api.now,
        );
        0
    })
}

pub(super) unsafe extern "C" fn sinkhole_spawn(
    ctx: *mut (),
    pose: *const f32,
    out: *mut u32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some((position, rotation, scale)) = read_pose(pose).filter(|_| !out.is_null()) else {
            return 3;
        };
        let spawned = (&mut *api.session).plugin_spawn_sinkhole(
            position,
            rotation,
            scale,
            &mut *api.world,
            &mut *api.server,
            api.now,
        );
        if let Some(net_id) = spawned {
            out.write(net_id);
        }
        accepted(spawned.is_some())
    })
}

/// A weapon that shows impacts, and the index of its module for them.
pub(super) unsafe extern "C" fn impact_module(
    ctx: *mut (),
    item_type: *mut i32,
    index: *mut i32,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        if item_type.is_null() || index.is_null() {
            return 3;
        }
        let Some((item, module)) = (&*api.session).plugin_impact_module() else {
            return 2;
        };
        item_type.write(item);
        index.write(i32::from(module));
        0
    })
}

pub(super) unsafe extern "C" fn autosync_send(
    ctx: *mut (),
    item_type: i32,
    serial: i32,
    data: *const u8,
    len: i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let (Ok(serial), true) = (u16::try_from(serial), i8::try_from(item_type).is_ok()) else {
            return 3;
        };
        if data.is_null() || !(1..=MOST_MESSAGE).contains(&len) {
            return 3;
        }
        // SAFETY: the caller guarantees `len` readable bytes.
        let payload = std::slice::from_raw_parts(data, len as usize);
        let session = &*api.session;
        session.plugin_send_autosync(serial, item_type, payload, &mut *api.server, api.now);
        0
    })
}

/// A place as `RelativePositionSerialization` writes it.
pub(super) unsafe extern "C" fn relative_position(
    ctx: *mut (),
    x: f32,
    y: f32,
    z: f32,
    out: *mut u8,
    cap: i32,
    count: *mut i32,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        if ![x, y, z].iter().all(|v| v.is_finite()) {
            return 3;
        }
        let mut w = NetworkWriter::new();
        (&*api.session).waypoints_relative([x, y, z]).write(&mut w);
        copy_player_buffer(w.as_bytes(), out, cap, count, 16)
    })
}
