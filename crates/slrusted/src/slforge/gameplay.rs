//! Additional typed game operations. All pointers are borrowed exclusively during an
//! owner-command call; never retain them across dispatch, ticks or round replacement.
use super::{GameApiContext, copy_player_buffer, resolve_player_v1, with_player_api};
use sl_game::displaykit::Length;
use sl_game::respawn::Wave;
use std::sync::Arc;

use sl_game::session::plugin_decisions::{Answer, Hit, Question, listen};
use sl_game::session::plugin_players::TextPlace;
use sl_net::server::RELIABLE;
use slforge_host::game::{
    CenterOfMassV1, CombatStatsV1, FirearmStateV1, GameplayApiV1, Handle, HitboxStateV1,
    PLAYER_API_MAX_ENTRIES, PlayerHitV1, RaycastHitV1, RoomStateV1, RoundStateV1, ToyStateV1,
    WarheadStateV1, WaveStateV1,
};

pub(super) mod map_reads;
use map_reads::{doors, pickups, room_state, rooms};

fn accepted(value: bool) -> i32 {
    if value { 0 } else { 2 }
}

/// The pointer must be a readable ABI buffer for this synchronous call.
unsafe fn text(ptr: *const u8, len: i32) -> Option<String> {
    if ptr.is_null() || !(1..=256).contains(&len) {
        return None;
    }
    let value =
        std::str::from_utf8(unsafe { std::slice::from_raw_parts(ptr, len as usize) }).ok()?;
    if value.contains('\0') || value.trim() != value {
        return None;
    }
    Some(value.to_owned())
}

pub(super) fn resolve_object(api: &mut GameApiContext, handle: Handle) -> bool {
    api.observe_world();
    // SAFETY: called only with the live owner-command permit.
    (unsafe {
        let world = &*api.world;
        world.get(handle.id).is_some() && world.private_visual_recipient(handle.id).is_none()
    }) && api.handles.objects.get(&handle.id) == Some(&handle.generation)
}

pub(super) fn object_handle(api: &mut GameApiContext, net_id: u32) -> Option<Handle> {
    // Observe first: a destroy earlier in this drain bumped the epoch, and minting
    // from the pre-bump table would hand out a handle the next resolve rejects.
    api.observe_world();
    // SAFETY: the owner-command context and permit are held.
    unsafe {
        let world = &*api.world;
        world.get(net_id)?;
        // Private visuals are never generic objects (same guard as the base ABI path).
        if world.private_visual_recipient(net_id).is_some() {
            return None;
        }
    }
    let generation = api.handles.object(net_id)?;
    Some(Handle {
        id: net_id,
        generation,
    })
}

unsafe extern "C" fn set_role(ctx: *mut (), handle: Handle, role: i32, flags: u32) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let (Ok(role), Ok(flags)) = (i8::try_from(role), u8::try_from(flags)) else {
            return 3;
        };
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        accepted((&mut *api.session).plugin_set_role(
            conn,
            role,
            flags,
            &*api.players,
            &mut *api.world,
            &mut *api.server,
            api.now,
        ))
    })
}

unsafe extern "C" fn add_health(ctx: *mut (), handle: Handle, amount: f32, cap: f32) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if !amount.is_finite() || amount < 0.0 || !(0.0..=1.0).contains(&cap) {
            return 3;
        }
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        // A healing API must not lower health when the cap is below the current value.
        let Some(h) = (&*api.session).health(conn) else {
            return 2;
        };
        if h.health >= h.max_health * cap {
            return 0;
        }
        accepted((&mut *api.session).add_health(
            conn,
            amount,
            cap,
            &*api.players,
            &mut *api.server,
            api.now,
        ))
    })
}

unsafe extern "C" fn kill(ctx: *mut (), handle: Handle) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        accepted((&mut *api.session).admin_kill(
            conn,
            &*api.players,
            &mut *api.world,
            &mut *api.server,
            api.now,
        ))
    })
}

unsafe extern "C" fn give_item(
    ctx: *mut (),
    handle: Handle,
    item: i32,
    amount: u32,
    out: *mut u32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if out.is_null() || item < 0 {
            return 3;
        }
        let Ok(amount) = u16::try_from(amount) else {
            return 3;
        };
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        let Some(serial) = (&mut *api.session).plugin_give_item(
            conn,
            item,
            amount,
            &*api.players,
            &mut *api.world,
            &mut *api.server,
            api.now,
        ) else {
            return 2;
        };
        *out = u32::from(serial);
        0
    })
}

unsafe extern "C" fn select_item(
    ctx: *mut (),
    handle: Handle,
    serial: u32,
    generation: u64,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Ok(serial) = u16::try_from(serial) else {
            return 3;
        };
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        let session = &mut *api.session;
        if generation != 0
            && !session
                .inventories()
                .is_some_and(|inv| inv.carries_generation(conn, serial, generation))
        {
            return 2;
        }
        if session.inventories().is_none() || !session.role(conn).is_some_and(|r| r.is_alive()) {
            return 2;
        }
        if serial != 0
            && !session
                .inventory_items(conn)
                .iter()
                .any(|&(s, _)| s == serial)
        {
            return 2;
        }
        session.select_inventory_item(
            conn,
            serial,
            &*api.players,
            &mut *api.world,
            &mut *api.server,
            api.now,
        );
        accepted(session.inventory_current(conn) == serial)
    })
}

unsafe extern "C" fn remove_first_item(ctx: *mut (), handle: Handle, item: i32) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if item < 0 {
            return 3;
        }
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        let session = &mut *api.session;
        // Deliberately excludes reserve ammo. This is the existing first-of-type removal path.
        if !session
            .inventory_items(conn)
            .iter()
            .any(|&(_, t)| t == item)
        {
            return 2;
        }
        accepted(session.remove_inventory_item(
            conn,
            item,
            &*api.players,
            &mut *api.world,
            &mut *api.server,
            api.now,
        ))
    })
}

unsafe extern "C" fn strip(ctx: *mut (), handle: Handle) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        accepted((&mut *api.session).strip(
            conn,
            &*api.players,
            &mut *api.world,
            &mut *api.server,
            api.now,
        ))
    })
}

unsafe extern "C" fn effect_intensity(
    ctx: *mut (),
    handle: Handle,
    name: *const u8,
    len: i32,
    out: *mut i32,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        if out.is_null() {
            return 3;
        }
        let Some(name) = text(name, len) else {
            return 3;
        };
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        let Some(value) = (&*api.session).plugin_effect_intensity(conn, &name) else {
            return 2;
        };
        *out = i32::from(value);
        0
    })
}

unsafe extern "C" fn set_effect(
    ctx: *mut (),
    handle: Handle,
    name: *const u8,
    len: i32,
    intensity: u32,
    duration: f32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(name) = text(name, len) else {
            return 3;
        };
        let Ok(intensity) = u8::try_from(intensity) else {
            return 3;
        };
        if !duration.is_finite() || duration < 0.0 {
            return 3;
        }
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        accepted((&mut *api.session).plugin_set_effect(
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

/// `StatusEffectBase.Intensity`: without a duration of its own.
unsafe extern "C" fn effect_assign(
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

/// `StatusEffectBase.DisableEffect`.
unsafe extern "C" fn effect_end(ctx: *mut (), handle: Handle, name: *const u8, len: i32) -> i32 {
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

unsafe extern "C" fn clear_effects(ctx: *mut (), handle: Handle) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        (&mut *api.session).clear_effects(conn, &*api.players, &mut *api.world, &mut *api.server);
        0
    })
}

unsafe extern "C" fn firearm(
    ctx: *mut (),
    handle: Handle,
    serial: u32,
    generation: u64,
    out: *mut FirearmStateV1,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        let Ok(serial) = u16::try_from(serial) else {
            return 3;
        };
        if out.is_null() || serial == 0 {
            return 3;
        }
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        let Some(inv) = (&*api.session).inventories() else {
            return 2;
        };
        if !inv.carries_generation(conn, serial, generation) {
            return 2;
        }
        let Some(gun) = inv.firearms.get(serial) else {
            return 2;
        };
        *out = FirearmStateV1 {
            item_type: gun.item_type,
            magazine: gun.magazine_ammo(),
            chambered: gun.chambered(),
            cocked: i32::from(gun.cocked()),
            busy: i32::from(gun.busy()),
            equipped: i32::from(gun.equipped),
            personal: i32::from(gun.personal),
            attachment_code: gun.code,
        };
        0
    })
}

unsafe extern "C" fn current_room(ctx: *mut (), handle: Handle, out: *mut RoomStateV1) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        if out.is_null() {
            return 3;
        }
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        let session = &*api.session;
        let Some(state) = session
            .current_room(conn)
            .and_then(|i| room_state(session, i))
        else {
            return 2;
        };
        *out = state;
        0
    })
}

unsafe extern "C" fn room_blackout(
    ctx: *mut (),
    world_id: u64,
    index: u32,
    seconds: f32,
    out: *mut u32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if out.is_null() || !seconds.is_finite() || seconds < 0.0 {
            return 3;
        }
        let session = &mut *api.session;
        if session.world_id() != world_id || index as usize >= session.room_count() {
            return 2;
        }
        let count = session.blackout(Some(index as usize), seconds, &mut *api.world);
        let Ok(count) = u32::try_from(count) else {
            return 3;
        };
        *out = count;
        0
    })
}

unsafe extern "C" fn set_door_open(ctx: *mut (), handle: Handle, component: u32, open: i32) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if !(0..=1).contains(&open) {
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
        // Multiple door components may share one net object (checkpoint doors).
        if !doors
            .ra_doors(world)
            .iter()
            .any(|d| (d.net_id, d.component) == key)
        {
            return 2;
        }
        doors.set_component_open(world, key, open != 0);
        // As with RA, normal owner tick updates animation, collision and replication.
        0
    })
}

unsafe extern "C" fn round(ctx: *mut (), out: *mut RoundStateV1) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        if out.is_null() {
            return 3;
        }
        let s = &*api.session;
        let length = s.round_length(api.now);
        *out = RoundStateV1 {
            started: i32::from(s.round_started()),
            summary_active: i32::from(s.round_summary_active()),
            locked: i32::from(s.round_locked()),
            has_length: i32::from(length.is_some()),
            length: length.unwrap_or_default(),
        };
        0
    })
}

unsafe extern "C" fn round_lock(ctx: *mut (), locked: i32) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if !(0..=1).contains(&locked) {
            return 3;
        }
        accepted((&mut *api.session).set_round_locked(locked != 0))
    })
}

unsafe extern "C" fn force_start(ctx: *mut ()) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        accepted((&mut *api.session).force_start(&mut *api.world, api.now))
    })
}

unsafe extern "C" fn waves(ctx: *mut (), out: *mut WaveStateV1, cap: i32, count: *mut i32) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        let values = (&*api.session).wave_status();
        if values.len() != Wave::ALL.len() {
            return 3;
        }
        let result: Vec<_> = values
            .into_iter()
            .zip(Wave::ALL)
            .map(|(v, wave)| WaveStateV1 {
                wave: wave as i32,
                tokens: v.tokens,
                influence: v.influence,
                threshold: v.threshold,
                time_left: v.time_left,
                paused: i32::from(v.paused),
            })
            .collect();
        copy_player_buffer(&result, out, cap, count, PLAYER_API_MAX_ENTRIES)
    })
}

unsafe extern "C" fn force_wave(ctx: *mut (), wave: i32) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(wave) = Wave::ALL.into_iter().find(|&v| v as i32 == wave) else {
            return 3;
        };
        accepted((&mut *api.session).force_wave(wave))
    })
}

unsafe extern "C" fn toys(ctx: *mut (), out: *mut ToyStateV1, cap: i32, count: *mut i32) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        api.observe_world();
        let mut ids = (&*api.session).admin_toy_ids();
        if ids.len() > PLAYER_API_MAX_ENTRIES as usize {
            return 3;
        }
        ids.sort_unstable();
        let mut result = Vec::with_capacity(ids.len());
        for id in ids {
            let Some(handle) = object_handle(api, id) else {
                return 2;
            };
            let Some((position, rotation, scale)) =
                (&*api.session).admin_toy_world_pose(id, &*api.world)
            else {
                return 2;
            };
            result.push(ToyStateV1 {
                handle,
                position,
                rotation,
                scale,
            });
        }
        copy_player_buffer(&result, out, cap, count, PLAYER_API_MAX_ENTRIES)
    })
}

unsafe extern "C" fn warhead(ctx: *mut (), out: *mut WarheadStateV1) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        if out.is_null() {
            return 3;
        }
        let s = &*api.session;
        let Some(w) = s.warhead() else {
            return 2;
        };
        *out = WarheadStateV1 {
            enabled: i32::from(s.warhead_enabled()),
            in_progress: i32::from(w.in_progress()),
            detonated: i32::from(w.detonated()),
            deadman_started: i32::from(w.deadman_started()),
            remaining: if w.in_progress() {
                w.remaining(api.now)
            } else {
                0.0
            },
            locked: i32::from(s.warhead_locked()),
        };
        0
    })
}

unsafe extern "C" fn combat_stats(ctx: *mut (), handle: Handle, out: *mut CombatStatsV1) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        if out.is_null() {
            return 3;
        }
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        let Some(health) = (&*api.session).health(conn) else {
            return 2;
        };
        *out = CombatStatsV1 {
            health: health.health,
            max_health: health.max_health,
            hume_shield: health.hume_shield,
            artificial_health: health.ahp.value(),
        };
        0
    })
}

/// Broadcast text crosses as strict UTF-8 without NULs; length gates live here and in Session.
unsafe fn broadcast_text(ptr: *const u8, len: i32) -> Option<String> {
    if ptr.is_null() || !(1..=16384).contains(&len) {
        return None;
    }
    let value =
        std::str::from_utf8(unsafe { std::slice::from_raw_parts(ptr, len as usize) }).ok()?;
    if value.contains('\0') {
        return None;
    }
    Some(value.to_owned())
}

unsafe extern "C" fn broadcast(
    ctx: *mut (),
    text_ptr: *const u8,
    text_len: i32,
    duration_secs: i32,
    flags: u32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let (Some(text), Ok(duration), Ok(flags)) = (
            broadcast_text(text_ptr, text_len),
            u16::try_from(duration_secs),
            u8::try_from(flags),
        ) else {
            return 3;
        };
        if flags > 2 {
            return 3;
        }
        accepted((&mut *api.session).plugin_broadcast(
            &text,
            duration,
            flags,
            &*api.players,
            &mut *api.world,
            &mut *api.server,
            api.now,
        ))
    })
}

unsafe extern "C" fn target_broadcast(
    ctx: *mut (),
    handle: Handle,
    text_ptr: *const u8,
    text_len: i32,
    duration_secs: i32,
    flags: u32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let (Some(text), Ok(duration), Ok(flags)) = (
            broadcast_text(text_ptr, text_len),
            u16::try_from(duration_secs),
            u8::try_from(flags),
        ) else {
            return 3;
        };
        if flags > 2 {
            return 3;
        }
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        accepted((&mut *api.session).plugin_target_broadcast(
            conn,
            &text,
            duration,
            flags,
            &*api.players,
            &mut *api.world,
            &mut *api.server,
            api.now,
        ))
    })
}

unsafe extern "C" fn damage(
    ctx: *mut (),
    victim: Handle,
    attacker: Handle,
    amount: f32,
    translation: i32,
    died_out: *mut i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if died_out.is_null()
            || !amount.is_finite()
            || !(0.0..=1_000_000.0).contains(&amount)
            || !(0..=255).contains(&translation)
        {
            return 3;
        }
        let Some(victim_conn) = resolve_player_v1(api, victim) else {
            return 2;
        };
        let attacker_conn = if attacker.generation == 0 {
            None
        } else {
            match resolve_player_v1(api, attacker) {
                Some(conn) => Some(conn),
                None => return 2,
            }
        };
        let Some(died) = (&mut *api.session).plugin_damage(
            victim_conn,
            amount,
            attacker_conn,
            translation as u8,
            &*api.players,
            &mut *api.world,
            &mut *api.server,
            api.now,
        ) else {
            return 2;
        };
        *died_out = i32::from(died);
        0
    })
}

#[allow(clippy::too_many_arguments)]
unsafe extern "C" fn raycast(
    ctx: *mut (),
    ox: f32,
    oy: f32,
    oz: f32,
    dx: f32,
    dy: f32,
    dz: f32,
    max_distance: f32,
    mask: u32,
    out: *mut RaycastHitV1,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        if out.is_null()
            || ![ox, oy, oz, dx, dy, dz, max_distance]
                .iter()
                .all(|v| v.is_finite())
            || max_distance < 0.0
            || max_distance > 4096.0
            || (dx * dx + dy * dy + dz * dz) == 0.0
        {
            return 3;
        }
        match (&*api.session).plugin_raycast([ox, oy, oz], [dx, dy, dz], max_distance, mask) {
            Some(hit) => {
                *out = RaycastHitV1 {
                    position: hit.point,
                    normal: hit.normal,
                    distance: hit.distance,
                    hit: 1,
                    layer: i32::from(hit.layer),
                    group: hit.group,
                };
                0
            }
            None => {
                *out = RaycastHitV1 {
                    hit: 0,
                    ..Default::default()
                };
                0
            }
        }
    })
}

unsafe extern "C" fn hitboxes(
    ctx: *mut (),
    handle: Handle,
    out: *mut HitboxStateV1,
    cap: i32,
    count: *mut i32,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        let Some((_, _, poses)) = (&*api.session).plugin_hitboxes(conn) else {
            return 2;
        };
        if poses.len() > PLAYER_API_MAX_ENTRIES as usize {
            return 3;
        }
        let result: Vec<HitboxStateV1> = poses
            .into_iter()
            .map(|pose| HitboxStateV1 {
                kind: i32::from(pose.kind),
                index: i32::from(pose.index),
                center: pose.center,
                size: pose.size,
            })
            .collect();
        copy_player_buffer(&result, out, cap, count, PLAYER_API_MAX_ENTRIES)
    })
}

unsafe extern "C" fn center_of_mass(ctx: *mut (), handle: Handle, out: *mut CenterOfMassV1) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        if out.is_null() {
            return 3;
        }
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        let Some((position, yaw, _)) = (&*api.session).plugin_hitboxes(conn) else {
            return 2;
        };
        *out = CenterOfMassV1 { position, yaw };
        0
    })
}

#[allow(clippy::too_many_arguments)]
unsafe extern "C" fn raycast_players(
    ctx: *mut (),
    ox: f32,
    oy: f32,
    oz: f32,
    dx: f32,
    dy: f32,
    dz: f32,
    max_distance: f32,
    exclude: Handle,
    out: *mut PlayerHitV1,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        if out.is_null()
            || ![ox, oy, oz, dx, dy, dz, max_distance]
                .iter()
                .all(|v| v.is_finite())
            || max_distance < 0.0
            || max_distance > 4096.0
            || (dx * dx + dy * dy + dz * dz) == 0.0
        {
            return 3;
        }
        let exclude_conn = if exclude.generation == 0 {
            None
        } else {
            match resolve_player_v1(api, exclude) {
                Some(conn) => Some(conn),
                None => return 2,
            }
        };
        match (&*api.session).plugin_raycast_players(
            [ox, oy, oz],
            [dx, dy, dz],
            max_distance,
            exclude_conn,
        ) {
            Some((conn, kind, index, distance)) => {
                let Some(handle) = object_handle_for_conn(api, conn) else {
                    return 2;
                };
                let len = (dx * dx + dy * dy + dz * dz).sqrt();
                let unit = [dx / len, dy / len, dz / len];
                *out = PlayerHitV1 {
                    handle,
                    kind: i32::from(kind),
                    index: i32::from(index),
                    distance,
                    position: [
                        ox + unit[0] * distance,
                        oy + unit[1] * distance,
                        oz + unit[2] * distance,
                    ],
                    hit: 1,
                };
                0
            }
            None => {
                *out = PlayerHitV1 {
                    hit: 0,
                    ..Default::default()
                };
                0
            }
        }
    })
}

fn object_handle_for_conn(api: &mut GameApiContext, conn: i32) -> Option<Handle> {
    // SAFETY: called only with the live owner-command permit.
    unsafe {
        let net_id = (&*api.world).player(conn)?;
        let generation = api.handles.player(conn as u32, net_id)?;
        Some(Handle {
            id: conn as u32,
            generation,
        })
    }
}

unsafe extern "C" fn warhead_start(ctx: *mut ()) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        accepted((&mut *api.session).start_warhead(&mut *api.world, api.now))
    })
}

unsafe extern "C" fn warhead_cancel(ctx: *mut ()) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        accepted((&mut *api.session).cancel_warhead(&mut *api.world, api.now))
    })
}

unsafe extern "C" fn warhead_force_time(ctx: *mut (), seconds: f32) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if !seconds.is_finite() || seconds < 0.0 || seconds > 3600.0 {
            return 3;
        }
        // The plugin surface must not revive a detonated warhead or bypass the lock.
        let session = &*api.session;
        if session.warhead_locked() || session.warhead().is_some_and(|w| w.detonated()) {
            return 2;
        }
        accepted((&mut *api.session).force_warhead_time(
            &mut *api.world,
            api.now,
            f64::from(seconds),
        ))
    })
}

unsafe extern "C" fn warhead_set_locked(ctx: *mut (), locked: i32) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if !(0..=1).contains(&locked) {
            return 3;
        }
        accepted((&mut *api.session).set_warhead_locked(locked != 0))
    })
}

unsafe extern "C" fn warhead_set_enabled(ctx: *mut (), enabled: i32) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if !(0..=1).contains(&enabled) {
            return 3;
        }
        if !(&*api.session).warhead_has_internal_panel() {
            return 2;
        }
        (&mut *api.session).set_warhead_enabled(&mut *api.world, enabled != 0);
        0
    })
}

unsafe extern "C" fn elevator_send(ctx: *mut (), group: i32, level: u32) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let session = &mut *api.session;
        if session.elevators().chamber_index(group).is_none() {
            return 2;
        }
        if (level as usize) >= session.elevators().level_count(group) {
            return 3;
        }
        session.set_elevator_destination(group, level as usize, true, &mut *api.world);
        0
    })
}

unsafe extern "C" fn elevator_set_lock(ctx: *mut (), group: i32, locked: i32) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if !(0..=1).contains(&locked) {
            return 3;
        }
        if api.doors.is_null() {
            return 1;
        }
        if (&*api.session).elevators().chamber_index(group).is_none() {
            return 2;
        }
        (&mut *api.session).set_elevator_dynamic_lock(
            &mut *api.world,
            &mut *api.doors,
            group,
            locked != 0,
        );
        0
    })
}

unsafe extern "C" fn cassie_enqueue(
    ctx: *mut (),
    text_ptr: *const u8,
    text_len: i32,
    background: i32,
    subtitles_mode: i32,
    priority: f32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if text_ptr.is_null()
            || !(1..=16384).contains(&text_len)
            || !(0..=1).contains(&background)
            || !(0..=1).contains(&subtitles_mode)
            || !priority.is_finite()
        {
            return 3;
        }
        let Ok(text) = std::str::from_utf8(std::slice::from_raw_parts(text_ptr, text_len as usize))
        else {
            return 3;
        };
        if text.contains('\0') {
            return 3;
        }
        if (&*api.session).cassie_pending() >= 256 {
            return 2;
        }
        let payload = sl_game::announcements::Payload::tts(
            text.to_owned(),
            subtitles_mode == 1,
            background != 0,
        );
        (&mut *api.session)
            .cassie_enqueue(sl_game::cassie::Announcement::new(payload, priority, 0.0));
        0
    })
}

unsafe extern "C" fn cassie_clear(ctx: *mut ()) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let packet = (&mut *api.session).cassie_clear();
        for conn in (&*api.players).connections() {
            if (&*api.server).is_ready(conn) {
                (&mut *api.server).send_packed(conn, &packet, RELIABLE, api.now);
            }
        }
        0
    })
}

unsafe extern "C" fn cassie_pending(ctx: *mut (), out: *mut i32) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        if out.is_null() {
            return 3;
        }
        *out = (&*api.session).cassie_pending() as i32;
        0
    })
}

unsafe extern "C" fn round_cancel_ending(ctx: *mut ()) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        accepted((&mut *api.session).cancel_round_ending(
            &mut *api.world,
            &mut *api.server,
            api.now,
        ))
    })
}

unsafe extern "C" fn intercom_set_state(ctx: *mut (), state: i32) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        use sl_game::intercom::State;
        let state = match state {
            0 => State::Ready,
            1 => State::Starting,
            2 => State::InUse,
            3 => State::Cooldown,
            _ => return 3,
        };
        let session = &mut *api.session;
        if matches!(state, State::Starting | State::InUse) && session.intercom_speaker().is_none() {
            return 2;
        }
        session.intercom_set_state(state, &mut *api.world, &mut *api.server, api.now);
        if session.intercom_state() == State::NotFound {
            2
        } else {
            0
        }
    })
}

unsafe extern "C" fn engage_all_generators(ctx: *mut ()) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        accepted((&mut *api.session).engage_all_generators(&mut *api.world))
    })
}

unsafe extern "C" fn player_set_scale(ctx: *mut (), handle: Handle, x: f32, y: f32, z: f32) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let components = [x, y, z];
        if !components
            .iter()
            .all(|v| v.is_finite() && *v != 0.0 && v.abs() <= 1000.0)
        {
            return 3;
        }
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        if !(&*api.session)
            .role(conn)
            .is_some_and(|state| sl_game::roles::is_fpc(state.role))
        {
            return 2;
        }
        (&mut *api.session).set_scale(conn, components, &*api.players, &mut *api.server, api.now);
        0
    })
}

unsafe extern "C" fn player_set_gravity(
    ctx: *mut (),
    handle: Handle,
    x: f32,
    y: f32,
    z: f32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let components = [x, y, z];
        if !components
            .iter()
            .all(|v| v.is_finite() && v.abs() <= 100_000.0)
        {
            return 3;
        }
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        (&mut *api.session).set_gravity(conn, components, &*api.players, &mut *api.server, api.now);
        0
    })
}

unsafe extern "C" fn player_set_admin_flag(
    ctx: *mut (),
    handle: Handle,
    flag: u32,
    on: i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if !matches!(flag, 1 | 2 | 4) || !(0..=1).contains(&on) {
            return 3;
        }
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        (&mut *api.session).set_admin_flag(
            conn,
            flag as u8,
            on != 0,
            &*api.players,
            &mut *api.server,
            api.now,
        );
        0
    })
}

unsafe extern "C" fn player_explode(ctx: *mut (), handle: Handle) -> i32 {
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

unsafe extern "C" fn player_kill_reason(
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
unsafe extern "C" fn player_set_fake_role(ctx: *mut (), handle: Handle, role: i32) -> i32 {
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
unsafe extern "C" fn player_set_seen_role(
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
            .then_some(sl_game::session::plugin_players::SeenRole { role, unit_name_id });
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

unsafe extern "C" fn player_set_ghost(ctx: *mut (), handle: Handle, on: i32) -> i32 {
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

unsafe extern "C" fn player_ghost(ctx: *mut (), handle: Handle, out: *mut i32) -> i32 {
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

unsafe extern "C" fn player_console(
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
unsafe extern "C" fn player_facts(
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
        let permissions = session.plugin_account(conn).map_or(0, |known| known.0);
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

unsafe extern "C" fn player_address(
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
        let Some((_, address)) = (&*api.session).plugin_account(conn) else {
            return 2;
        };
        copy_player_buffer(address.as_bytes(), out, cap, count, 256)
    })
}

/// Four numbers of the room's rotation in the world.
unsafe extern "C" fn room_rotation(ctx: *mut (), world_id: u64, index: u32, out: *mut f32) -> i32 {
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
unsafe extern "C" fn door_forward(ctx: *mut (), net_id: u32, out: *mut f32) -> i32 {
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
unsafe extern "C" fn server_command(ctx: *mut (), text: *const u8, len: i32) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(line) = broadcast_text(text, len).filter(|line| !line.contains('\n')) else {
            return 3;
        };
        (&mut *api.session).plugin_command(line);
        0
    })
}

/// The watched player's net id, 0 for nobody.
unsafe extern "C" fn player_spectated(ctx: *mut (), handle: Handle, out: *mut u32) -> i32 {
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

/// `top, right, bottom, left, translate x, translate y, font size` as value and
/// `UnityEngine.UIElements.LengthUnit`, then `TextAnchor` and `FontType`, the left margin, a color
/// and a scale. NaN is unset.
const TEXT_PLACE_VALUES: usize = 23;

fn text_place(values: &[f32; TEXT_PLACE_VALUES]) -> Option<TextPlace> {
    let mut lengths = [None; 8];
    let pairs = values[..14]
        .chunks_exact(2)
        .chain(values[16..18].chunks_exact(2));
    for (length, pair) in lengths.iter_mut().zip(pairs) {
        if pair[0].is_nan() {
            continue;
        }
        if !pair[0].is_finite() || !matches!(pair[1], 0.0 | 1.0) {
            return None;
        }
        *length = Some(Length {
            value: pair[0],
            unit: pair[1] as u8,
        });
    }
    let whole = |value: f32, count: i32| {
        (value.fract() == 0.0 && (0.0..count as f32).contains(&value)).then_some(value as i32)
    };
    // `TextAnchor` has 9 values and `FontType` 22.
    let align = match values[14] {
        value if value.is_nan() => None,
        value => Some(whole(value, 9)?),
    };
    let [top, right, bottom, left, x, y, font_size, margin_left] = lengths;
    let color: [f32; 4] = values[18..22].try_into().ok()?;
    let color = (!color[0].is_nan()).then_some(color);
    let scale = Some(values[22]).filter(|scale| !scale.is_nan());
    if color.is_some_and(|c| c.iter().any(|part| !(0.0..=1.0).contains(part)))
        || scale.is_some_and(|scale| !scale.is_finite())
    {
        return None;
    }
    Some(TextPlace {
        top,
        right,
        bottom,
        left,
        translate: x.zip(y),
        font_size,
        align,
        font: whole(values[15], 22)? as u8,
        margin_left,
        color,
        scale,
    })
}

unsafe extern "C" fn player_show_text(
    ctx: *mut (),
    handle: Handle,
    text: *const u8,
    text_len: i32,
    place: *const f32,
    place_len: i32,
    out: *mut i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if place.is_null() || out.is_null() || place_len != TEXT_PLACE_VALUES as i32 {
            return 3;
        }
        let (Some(text), Some(place)) = (
            broadcast_text(text, text_len),
            text_place(&place.cast::<[f32; TEXT_PLACE_VALUES]>().read_unaligned()),
        ) else {
            return 3;
        };
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        let session = &mut *api.session;
        let Some(id) = session.plugin_show_text(conn, &text, &place, &mut *api.server, api.now)
        else {
            return 2;
        };
        out.write(id);
        0
    })
}

unsafe extern "C" fn player_change_text(
    ctx: *mut (),
    handle: Handle,
    id: i32,
    text: *const u8,
    text_len: i32,
    place: *const f32,
    place_len: i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if place.is_null() || place_len != TEXT_PLACE_VALUES as i32 {
            return 3;
        }
        let (Some(text), Some(place)) = (
            broadcast_text(text, text_len),
            text_place(&place.cast::<[f32; TEXT_PLACE_VALUES]>().read_unaligned()),
        ) else {
            return 3;
        };
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        accepted((&mut *api.session).plugin_change_text(conn, id, &text, Some(&place)))
    })
}

unsafe extern "C" fn player_hide_text(ctx: *mut (), handle: Handle, id: i32) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        accepted((&mut *api.session).plugin_hide_text(conn, id, &mut *api.server, api.now))
    })
}

/// Hints on the screen for this long, in seconds, are as good as forever.
const MAX_HINT_DURATION: f32 = 3600.0;

unsafe extern "C" fn player_hint(
    ctx: *mut (),
    handle: Handle,
    text: *const u8,
    text_len: i32,
    duration: f32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(text) = screen_content(text, text_len) else {
            return 3;
        };
        if !(0.0..=MAX_HINT_DURATION).contains(&duration) {
            return 3;
        }
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        accepted((&*api.session).plugin_hint(conn, &text, duration, &mut *api.server, api.now))
    })
}

/// As [`broadcast_text`], but a text on the screen may be empty.
unsafe fn screen_content(text: *const u8, len: i32) -> Option<String> {
    if len == 0 && !text.is_null() {
        return Some(String::new());
    }
    unsafe { broadcast_text(text, len) }
}

unsafe extern "C" fn screen_open(
    ctx: *mut (),
    handle: Handle,
    has_sort_order: i32,
    sort_order: i32,
    out: *mut i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if out.is_null() {
            return 3;
        }
        let sort_order = (has_sort_order != 0).then_some(sort_order);
        let Some(id) = resolve_player_v1(api, handle)
            .and_then(|conn| (&mut *api.session).plugin_open_screen(conn, sort_order))
        else {
            return 2;
        };
        out.write(id);
        0
    })
}

/// A null text adds a box.
unsafe extern "C" fn screen_add(
    ctx: *mut (),
    handle: Handle,
    screen: i32,
    parent: i32,
    text: *const u8,
    text_len: i32,
    out: *mut i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let content = screen_content(text, text_len);
        if out.is_null() || (content.is_none() && !text.is_null()) {
            return 3;
        }
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        let Some(element) = (&mut *api.session).plugin_add_to_screen(
            conn,
            screen,
            parent,
            content.as_deref(),
            &mut *api.server,
            api.now,
        ) else {
            return 2;
        };
        out.write(element);
        0
    })
}

/// A property and its values.
const STYLE_VALUES: usize = 8;
/// More than there are properties.
const MAX_STYLES: usize = 64;

unsafe extern "C" fn screen_style(
    ctx: *mut (),
    handle: Handle,
    screen: i32,
    element: i32,
    styles: *const f32,
    count: i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(count) = usize::try_from(count)
            .ok()
            .filter(|count| (1..=MAX_STYLES).contains(count) && !styles.is_null())
        else {
            return 3;
        };
        // SAFETY: the caller gives `count` styles that live until this returns.
        let styles = std::slice::from_raw_parts(styles.cast::<[f32; STYLE_VALUES]>(), count);
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        let styles = styles.iter().map(|&[property, ref values @ ..]| {
            // 255 is no property.
            let whole = property.fract() == 0.0 && (0.0..255.0).contains(&property);
            (if whole { property as u8 } else { u8::MAX }, *values)
        });
        accepted((&mut *api.session).plugin_style_screen(conn, screen, element, styles))
    })
}

unsafe extern "C" fn screen_text(
    ctx: *mut (),
    handle: Handle,
    screen: i32,
    element: i32,
    text: *const u8,
    text_len: i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(text) = screen_content(text, text_len) else {
            return 3;
        };
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        accepted((&mut *api.session).plugin_write_on_screen(conn, screen, element, &text))
    })
}

unsafe extern "C" fn screen_show(ctx: *mut (), handle: Handle, screen: i32) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        let session = &mut *api.session;
        accepted(session.plugin_show_screen(conn, screen, &mut *api.server, api.now))
    })
}

unsafe extern "C" fn screen_close(ctx: *mut (), handle: Handle, screen: i32) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        let session = &mut *api.session;
        accepted(session.plugin_close_screen(conn, screen, &mut *api.server, api.now))
    })
}

unsafe extern "C" fn decisions_listen(ctx: *mut (), mask: i32) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if mask & !listen::ALL != 0 {
            return 3;
        }
        (&mut *api.session).plugin_listen(mask);
        0
    })
}

/// `id, kind, player, target, collider, required permissions, require all, can open, locked,
/// open, role, scenario, new role`.
const DECISION_VALUES: usize = 13;

unsafe extern "C" fn decision_next(ctx: *mut (), after: i32, out: *mut i32, len: i32) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        if out.is_null() || len != DECISION_VALUES as i32 {
            return 3;
        }
        let Some(held) = (&*api.session).plugin_next_held(after) else {
            return 2;
        };
        out.cast::<[i32; DECISION_VALUES]>().write_unaligned([
            held.id,
            held.kind,
            held.player_net_id as i32,
            held.target_net_id as i32,
            i32::from(held.collider_id),
            i32::from(held.access.required),
            i32::from(held.access.require_all),
            i32::from(held.access.can_open),
            i32::from(held.access.locked),
            i32::from(held.access.open),
            i32::from(held.role),
            i32::from(held.scenario),
            i32::from(held.new_role),
        ]);
        0
    })
}

unsafe extern "C" fn decision_answer(
    ctx: *mut (),
    id: i32,
    allow: i32,
    grant: i32,
    scenario: i32,
    new_role: i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        // `Escape.EscapeScenarioType` ends with Custom.
        let (Ok(scenario @ 0..=5), Ok(new_role)) = (u8::try_from(scenario), i8::try_from(new_role))
        else {
            return 3;
        };
        if scenario != 0 && !sl_game::roles::is_supported(new_role) {
            return 3;
        }
        accepted((&mut *api.session).plugin_answer(
            id,
            Answer {
                allow: allow != 0,
                grant: grant != 0,
                new_role,
                scenario,
            },
        ))
    })
}

/// `victim, attacker, kind, translation, subtype, weapon, hitbox, killed, role, room`.
const HIT_VALUES: usize = 10;
/// `damage, health, artificial health, hume shield, x, y, z`.
const HIT_AMOUNTS: usize = 7;

fn hit_values(hit: &Hit) -> [i32; HIT_VALUES] {
    [
        hit.victim_net_id as i32,
        hit.attacker_net_id as i32,
        i32::from(hit.kind),
        i32::from(hit.translation),
        i32::from(hit.subtype),
        hit.weapon,
        i32::from(hit.hitbox),
        i32::from(hit.killed),
        i32::from(hit.role),
        hit.room,
    ]
}

fn hit_amounts(hit: &Hit) -> [f32; HIT_AMOUNTS] {
    let [x, y, z] = hit.position;
    [hit.damage, hit.health, hit.ahp, hit.hume_shield, x, y, z]
}

/// `kind, player, intensity`, the values of a hit and of the subject; `duration`, the amounts of a hit; the effect.
/// Intensity, duration, damage and position may be changed. 0 stops what was asked about.
type JudgeFn = unsafe extern "C" fn(*mut i32, *mut f32, *const u8, i32) -> i32;

const SUBJECT_VALUES: usize = 7;
const MAX_JUDGED_TEXT: usize = 64 * 1024;
const SUBJECT_ITEM: usize = 3 + HIT_VALUES + 2;
const SUBJECT_DETAIL: usize = 3 + HIT_VALUES + 5;
const QUESTION_VALUES: usize = 3 + HIT_VALUES + SUBJECT_VALUES;
const QUESTION_AMOUNTS: usize = 1 + HIT_AMOUNTS;

thread_local! {
    /// What the judge changes the text of the question to, until it returns.
    static JUDGED_TEXT: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// Only during a question. Does not touch the game, which is busy then.
unsafe extern "C" fn judge_text(_: *mut (), text: *const u8, len: i32) -> i32 {
    let Ok(len) = usize::try_from(len) else {
        return 3;
    };
    if text.is_null() || len > MAX_JUDGED_TEXT {
        return 3;
    }
    // SAFETY: the caller passes `len` readable bytes.
    let bytes = unsafe { std::slice::from_raw_parts(text, len) };
    let Ok(text) = std::str::from_utf8(bytes) else {
        return 3;
    };
    JUDGED_TEXT.set(Some(text.to_owned()));
    0
}

/// Null removes the judge.
unsafe extern "C" fn set_judge(ctx: *mut (), judge: *mut ()) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let session = &mut *api.session;
        if judge.is_null() {
            session.set_plugin_judge(None);
            return 0;
        }
        // SAFETY: the host passes a JudgeFn that stays valid, as its assembly is never unloaded.
        let judge = std::mem::transmute::<*mut (), JudgeFn>(judge);
        session.set_plugin_judge(Some(Arc::new(move |question: &mut Question| {
            let mut values = [0; QUESTION_VALUES];
            values[0] = question.kind;
            values[1] = question.player_net_id as i32;
            values[2] = i32::from(question.intensity);
            let (hit, subject) = values[3..].split_at_mut(HIT_VALUES);
            hit.copy_from_slice(&hit_values(&question.hit));
            subject.copy_from_slice(&[
                question.subject.net_id as i32,
                i32::from(question.subject.serial),
                question.subject.item,
                i32::from(question.subject.old_serial),
                question.subject.old_item,
                question.subject.detail,
                i32::from(question.subject.action),
            ]);
            let mut amounts = [question.duration; QUESTION_AMOUNTS];
            amounts[1..].copy_from_slice(&hit_amounts(&question.hit));
            JUDGED_TEXT.set(None);
            let effect = question.effect.as_bytes();
            // SAFETY: the arrays have the sizes above and live until the call returns.
            question.allowed = judge(
                values.as_mut_ptr(),
                amounts.as_mut_ptr(),
                effect.as_ptr(),
                effect.len() as i32,
            ) != 0;
            if let Some(text) = JUDGED_TEXT.take() {
                question.effect = text.into();
            }
            question.intensity = u8::try_from(values[2]).unwrap_or(question.intensity);
            question.subject.item = values[SUBJECT_ITEM];
            question.subject.detail = values[SUBJECT_DETAIL];
            question.duration = amounts[0];
            question.hit.damage = amounts[1];
            question
                .hit
                .position
                .copy_from_slice(&amounts[QUESTION_AMOUNTS - 3..]);
        })));
        0
    })
}

unsafe extern "C" fn player_stamina(ctx: *mut (), handle: Handle, out: *mut f32) -> i32 {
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

unsafe extern "C" fn player_set_stamina(ctx: *mut (), handle: Handle, value: f32) -> i32 {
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

unsafe extern "C" fn hit_next(
    ctx: *mut (),
    values: *mut i32,
    values_len: i32,
    amounts: *mut f32,
    amounts_len: i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if values.is_null()
            || amounts.is_null()
            || values_len != HIT_VALUES as i32
            || amounts_len != HIT_AMOUNTS as i32
        {
            return 3;
        }
        let Some(hit) = (&mut *api.session).plugin_next_hit() else {
            return 2;
        };
        values
            .cast::<[i32; HIT_VALUES]>()
            .write_unaligned(hit_values(&hit));
        amounts
            .cast::<[f32; HIT_AMOUNTS]>()
            .write_unaligned(hit_amounts(&hit));
        0
    })
}

/// Bits of `player_flag`.
unsafe extern "C" fn player_flags(ctx: *mut (), handle: Handle, out: *mut i32) -> i32 {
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

unsafe extern "C" fn map_info(ctx: *mut (), seed: *mut i32, holiday: *mut i32) -> i32 {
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
unsafe extern "C" fn room_prefab(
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

/// The type of an item the player has.
unsafe fn owned_item(api: &GameApiContext, conn: i32, serial: i32) -> Option<(u16, i32)> {
    let serial = u16::try_from(serial).ok()?;
    unsafe { &*api.session }
        .inventory_items(conn)
        .iter()
        .find(|(own, _)| *own == serial)
        .map(|&(serial, item)| (serial, item))
}

/// The door permissions of an item, and 0 for an item, 1 for a single use card, 2 for a used one.
unsafe extern "C" fn item_access(
    ctx: *mut (),
    handle: Handle,
    serial: i32,
    door_open: i32,
    permissions: *mut i32,
    single_use: *mut i32,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        if permissions.is_null() || single_use.is_null() {
            return 3;
        }
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        let Some((serial, item)) = owned_item(api, conn, serial) else {
            return 2;
        };
        let Some(inventories) = (&*api.session).inventories() else {
            return 2;
        };
        permissions.write(i32::from(inventories.item_permissions(
            serial,
            item,
            Some(door_open != 0),
        )));
        single_use.write(match inventories.single_use_keycard(serial, item) {
            None => 0,
            Some(used) => 1 + i32::from(used),
        });
        0
    })
}

unsafe extern "C" fn item_spend(ctx: *mut (), handle: Handle, serial: i32) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        let Some((serial, item)) = owned_item(api, conn, serial) else {
            return 2;
        };
        accepted(
            (&mut *api.session)
                .inventories_mut()
                .is_some_and(|inventories| inventories.spend_single_use_keycard(serial, item)),
        )
    })
}

unsafe extern "C" fn player_mute_flags(ctx: *mut (), handle: Handle, out: *mut i32) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        if out.is_null() {
            return 3;
        }
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        *out = i32::from((&*api.session).mute_flags(conn));
        0
    })
}

unsafe extern "C" fn player_set_mute_flags(ctx: *mut (), handle: Handle, flags: i32) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if !(0..=255).contains(&flags) || flags & !0x0F != 0 {
            return 3;
        }
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        (&mut *api.session).set_mute_flags(conn, flags as u8, &mut *api.server, api.now);
        0
    })
}

unsafe extern "C" fn player_disarm(ctx: *mut (), handle: Handle) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        accepted((&mut *api.session).admin_disarm(
            conn,
            &*api.players,
            &mut *api.world,
            &mut *api.server,
            api.now,
        ))
    })
}

unsafe extern "C" fn player_release(ctx: *mut (), handle: Handle) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        if !(&*api.session).is_disarmed(conn) {
            return 2;
        }
        (&mut *api.session).admin_release(conn, &*api.players, &mut *api.server, api.now);
        0
    })
}

unsafe extern "C" fn drop_item(ctx: *mut (), handle: Handle, serial: u32, generation: u64) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Ok(serial) = u16::try_from(serial) else {
            return 3;
        };
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        let session = &mut *api.session;
        if generation != 0
            && !session
                .inventories()
                .is_some_and(|inv| inv.carries_generation(conn, serial, generation))
        {
            return 2;
        }
        accepted(session.plugin_drop_item(
            conn,
            serial,
            &*api.players,
            &mut *api.world,
            &mut *api.server,
            api.now,
        ))
    })
}

unsafe extern "C" fn player_scale(
    ctx: *mut (),
    handle: Handle,
    out_x: *mut f32,
    out_y: *mut f32,
    out_z: *mut f32,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        if out_x.is_null() || out_y.is_null() || out_z.is_null() {
            return 3;
        }
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        // Symmetric with the setter: scale only exists on FPC roles.
        if !(&*api.session)
            .role(conn)
            .is_some_and(|state| sl_game::roles::is_fpc(state.role))
        {
            return 2;
        }
        let value = (&*api.session).scale(conn);
        *out_x = value[0];
        *out_y = value[1];
        *out_z = value[2];
        0
    })
}

unsafe extern "C" fn player_gravity(
    ctx: *mut (),
    handle: Handle,
    out_x: *mut f32,
    out_y: *mut f32,
    out_z: *mut f32,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        if out_x.is_null() || out_y.is_null() || out_z.is_null() {
            return 3;
        }
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        let value = (&*api.session).gravity(conn);
        *out_x = value[0];
        *out_y = value[1];
        *out_z = value[2];
        0
    })
}

unsafe extern "C" fn player_admin_flags(ctx: *mut (), handle: Handle, out: *mut i32) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        if out.is_null() {
            return 3;
        }
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        *out = i32::from((&*api.session).admin_flags(conn));
        0
    })
}

unsafe extern "C" fn intercom_state(ctx: *mut (), out: *mut i32) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        use sl_game::intercom::State;
        if out.is_null() {
            return 3;
        }
        *out = match (&*api.session).intercom_state() {
            State::Ready => 0,
            State::Starting => 1,
            State::InUse => 2,
            State::Cooldown => 3,
            State::NotFound => return 2,
        };
        0
    })
}

unsafe fn state_text(ptr: *const u8, len: i32) -> Option<String> {
    if !(0..=16384).contains(&len) || (len > 0 && ptr.is_null()) {
        return None;
    }
    if len == 0 {
        return Some(String::new());
    }
    let value =
        std::str::from_utf8(unsafe { std::slice::from_raw_parts(ptr, len as usize) }).ok()?;
    if value.contains('\0') {
        return None;
    }
    Some(value.to_owned())
}

unsafe fn write_text_out(value: &str, out: *mut u8, cap: i32, written: *mut i32) -> i32 {
    // A null buffer with zero capacity is the count-only probe.
    if cap < 0 || written.is_null() || (cap > 0 && out.is_null()) {
        return 3;
    }
    let bytes = value.as_bytes();
    let take = bytes.len().min(cap as usize);
    // SAFETY: caller guarantees a writable buffer of `cap` bytes for this call.
    unsafe {
        if take > 0 {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), out, take);
        }
        *written = bytes.len() as i32;
    }
    0
}

unsafe extern "C" fn custom_item_register(
    ctx: *mut (),
    id_ptr: *const u8,
    id_len: i32,
    appearance: i32,
    owner_ptr: *const u8,
    owner_len: i32,
    out_generation: *mut u64,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if out_generation.is_null() {
            return 3;
        }
        let (Some(id), Some(owner)) = (text(id_ptr, id_len), text(owner_ptr, owner_len)) else {
            return 3;
        };
        if id.len() > 128 || owner.len() > 128 {
            return 3;
        }
        match (&mut *api.session).register_custom_item_type(&id, appearance, &owner) {
            Ok(generation) => {
                *out_generation = generation;
                0
            }
            Err(sl_game::custom_items::RegisterError::Invalid) => 3,
            Err(sl_game::custom_items::RegisterError::Conflict) => 2,
        }
    })
}

unsafe extern "C" fn custom_item_unregister_owner(
    ctx: *mut (),
    owner_ptr: *const u8,
    owner_len: i32,
    out_destroyed: *mut i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if out_destroyed.is_null() {
            return 3;
        }
        let Some(owner) = text(owner_ptr, owner_len) else {
            return 3;
        };
        *out_destroyed = (&mut *api.session).unregister_custom_item_owner(
            &owner,
            &*api.players,
            &mut *api.world,
            &mut *api.server,
            api.now,
        ) as i32;
        0
    })
}

unsafe extern "C" fn custom_item_spawn_player(
    ctx: *mut (),
    handle: Handle,
    type_ptr: *const u8,
    type_len: i32,
    out_serial: *mut u32,
    out_generation: *mut u64,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if out_serial.is_null() || out_generation.is_null() {
            return 3;
        }
        let Some(type_id) = text(type_ptr, type_len) else {
            return 3;
        };
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        match (&mut *api.session).spawn_custom_item_to_player(
            conn,
            &type_id,
            &*api.players,
            &mut *api.world,
            &mut *api.server,
            api.now,
        ) {
            Some((serial, generation)) => {
                *out_serial = u32::from(serial);
                *out_generation = generation;
                0
            }
            None => 2,
        }
    })
}

#[allow(clippy::too_many_arguments)]
unsafe extern "C" fn custom_item_spawn_world(
    ctx: *mut (),
    type_ptr: *const u8,
    type_len: i32,
    x: f32,
    y: f32,
    z: f32,
    qx: f32,
    qy: f32,
    qz: f32,
    qw: f32,
    out_serial: *mut u32,
    out_generation: *mut u64,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if out_serial.is_null() || out_generation.is_null() {
            return 3;
        }
        let Some(type_id) = text(type_ptr, type_len) else {
            return 3;
        };
        if ![x, y, z, qx, qy, qz, qw].iter().all(|v| v.is_finite()) {
            return 3;
        }
        match (&mut *api.session).spawn_custom_item_world(
            &type_id,
            [x, y, z],
            [qx, qy, qz, qw],
            &mut *api.world,
            &mut *api.server,
            api.now,
        ) {
            Some((serial, generation)) => {
                *out_serial = u32::from(serial);
                *out_generation = generation;
                0
            }
            None => 2,
        }
    })
}

unsafe extern "C" fn custom_item_set_state(
    ctx: *mut (),
    serial: u32,
    generation: u64,
    text_ptr: *const u8,
    text_len: i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Ok(serial) = u16::try_from(serial) else {
            return 3;
        };
        let Some(state) = state_text(text_ptr, text_len) else {
            return 3;
        };
        accepted((&mut *api.session).set_custom_item_state(serial, generation, &state))
    })
}

unsafe extern "C" fn custom_item_get_state(
    ctx: *mut (),
    serial: u32,
    generation: u64,
    out: *mut u8,
    cap: i32,
    written: *mut i32,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        let Ok(serial) = u16::try_from(serial) else {
            return 3;
        };
        let Some((_, state)) = (&*api.session).custom_item_info(serial, generation) else {
            return 2;
        };
        write_text_out(&state, out, cap, written)
    })
}

unsafe extern "C" fn custom_item_destroy(ctx: *mut (), serial: u32, generation: u64) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Ok(serial) = u16::try_from(serial) else {
            return 3;
        };
        accepted((&mut *api.session).destroy_custom_item(
            serial,
            generation,
            &*api.players,
            &mut *api.world,
            &mut *api.server,
            api.now,
        ))
    })
}

unsafe extern "C" fn custom_item_type_of(
    ctx: *mut (),
    serial: u32,
    generation: u64,
    out: *mut u8,
    cap: i32,
    written: *mut i32,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        let Ok(serial) = u16::try_from(serial) else {
            return 3;
        };
        // Generation 0 is the observation mode (serial only); a nonzero
        // generation additionally requires a current handle.
        let found = if generation == 0 {
            (&*api.session).custom_item_type_of(serial)
        } else {
            (&*api.session)
                .custom_item_info(serial, generation)
                .map(|(type_id, _)| type_id)
        };
        match found {
            Some(type_id) => write_text_out(&type_id, out, cap, written),
            None => 2,
        }
    })
}

unsafe extern "C" fn custom_item_unregister_type(
    ctx: *mut (),
    type_ptr: *const u8,
    type_len: i32,
    generation: u64,
    out_destroyed: *mut i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if out_destroyed.is_null() {
            return 3;
        }
        let Some(type_id) = text(type_ptr, type_len) else {
            return 3;
        };
        // Same owner thread / same guarded call: no callback can replace the type
        // between the generation check and the synchronous removal.
        if (&*api.session).custom_item_type_generation(&type_id) != Some(generation) {
            return 2;
        }
        *out_destroyed = (&mut *api.session).unregister_custom_item_type(
            &type_id,
            &*api.players,
            &mut *api.world,
            &mut *api.server,
            api.now,
        ) as i32;
        0
    })
}

unsafe extern "C" fn custom_effect_register(
    ctx: *mut (),
    id_ptr: *const u8,
    id_len: i32,
    owner_ptr: *const u8,
    owner_len: i32,
    tick_interval: f32,
    out_generation: *mut u64,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if out_generation.is_null() {
            return 3;
        }
        let (Some(id), Some(owner)) = (text(id_ptr, id_len), text(owner_ptr, owner_len)) else {
            return 3;
        };
        if id.len() > 128 || owner.len() > 128 {
            return 3;
        }
        match (&mut *api.session).register_custom_effect_type(&id, &owner, tick_interval) {
            Ok(generation) => {
                *out_generation = generation;
                0
            }
            Err(sl_game::custom_items::RegisterError::Invalid) => 3,
            Err(sl_game::custom_items::RegisterError::Conflict) => 2,
        }
    })
}

unsafe extern "C" fn custom_effect_unregister_owner(
    ctx: *mut (),
    owner_ptr: *const u8,
    owner_len: i32,
    out_removed: *mut i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if out_removed.is_null() {
            return 3;
        }
        let Some(owner) = text(owner_ptr, owner_len) else {
            return 3;
        };
        *out_removed =
            (&mut *api.session).unregister_custom_effect_owner(&owner, &mut *api.server) as i32;
        0
    })
}

unsafe extern "C" fn custom_effect_unregister_type(
    ctx: *mut (),
    type_ptr: *const u8,
    type_len: i32,
    generation: u64,
    out_removed: *mut i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if out_removed.is_null() {
            return 3;
        }
        let Some(type_id) = text(type_ptr, type_len) else {
            return 3;
        };
        let Some(count) = (&mut *api.session).unregister_custom_effect_type(
            &type_id,
            generation,
            &mut *api.server,
        ) else {
            return 2;
        };
        *out_removed = count as i32;
        0
    })
}

#[allow(clippy::too_many_arguments)]
unsafe extern "C" fn custom_effect_apply(
    ctx: *mut (),
    handle: Handle,
    type_ptr: *const u8,
    type_len: i32,
    intensity: f32,
    duration: f32,
    heal_per_sec: f32,
    state_ptr: *const u8,
    state_len: i32,
    out_generation: *mut u64,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if out_generation.is_null() {
            return 3;
        }
        let Some(type_id) = text(type_ptr, type_len) else {
            return 3;
        };
        let Some(state) = state_text(state_ptr, state_len) else {
            return 3;
        };
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        match (&mut *api.session).apply_custom_effect(
            conn,
            &type_id,
            intensity,
            duration,
            heal_per_sec,
            &state,
            &*api.players,
            &mut *api.server,
        ) {
            Some(generation) => {
                *out_generation = generation;
                0
            }
            None => 2,
        }
    })
}

unsafe extern "C" fn custom_effect_remove(
    ctx: *mut (),
    handle: Handle,
    incarnation: u64,
    generation: u64,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        accepted((&mut *api.session).remove_custom_effect(
            conn,
            incarnation,
            generation,
            &mut *api.server,
        ))
    })
}

#[allow(clippy::too_many_arguments)]
unsafe extern "C" fn custom_effect_info(
    ctx: *mut (),
    handle: Handle,
    incarnation: u64,
    generation: u64,
    out_intensity: *mut f32,
    out_remaining: *mut f32,
    out_heal: *mut f32,
    out: *mut u8,
    cap: i32,
    written: *mut i32,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        if out_intensity.is_null() || out_remaining.is_null() || out_heal.is_null() {
            return 3;
        }
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        let Some((_, intensity, remaining, heal, state)) =
            (&*api.session).custom_effect_info(conn, incarnation, generation)
        else {
            return 2;
        };
        *out_intensity = intensity;
        *out_remaining = remaining;
        *out_heal = heal;
        write_text_out(&state, out, cap, written)
    })
}

unsafe extern "C" fn custom_effect_set_state(
    ctx: *mut (),
    handle: Handle,
    incarnation: u64,
    generation: u64,
    state_ptr: *const u8,
    state_len: i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(state) = state_text(state_ptr, state_len) else {
            return 3;
        };
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        accepted((&mut *api.session).set_custom_effect_state(conn, incarnation, generation, &state))
    })
}

unsafe extern "C" fn custom_effect_update_params(
    ctx: *mut (),
    handle: Handle,
    incarnation: u64,
    generation: u64,
    intensity: f32,
    duration: f32,
    heal_per_sec: f32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        accepted((&mut *api.session).update_custom_effect_params(
            conn,
            incarnation,
            generation,
            intensity,
            duration,
            heal_per_sec,
        ))
    })
}

unsafe extern "C" fn custom_effect_list(
    ctx: *mut (),
    handle: Handle,
    incarnation: u64,
    type_ptr: *const u8,
    type_len: i32,
    out: *mut u64,
    cap: i32,
    count: *mut i32,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        let Some(type_id) = text(type_ptr, type_len) else {
            return 3;
        };
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        let values = (&*api.session).custom_effect_generations(conn, incarnation, &type_id);
        copy_player_buffer(&values, out, cap, count, PLAYER_API_MAX_ENTRIES)
    })
}

unsafe extern "C" fn dummies(ctx: *mut (), out: *mut Handle, cap: i32, count: *mut i32) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        api.observe_world();
        match super::collect_player_roster(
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

unsafe extern "C" fn effect_extend(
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

unsafe extern "C" fn item_remove(ctx: *mut (), handle: Handle, serial: i32) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Ok(serial) = u16::try_from(serial) else {
            return 3;
        };
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        accepted((&mut *api.session).plugin_remove_item(
            conn,
            serial,
            &*api.players,
            &mut *api.world,
            &mut *api.server,
            api.now,
        ))
    })
}

/// The ids of `CandyKindID`, one byte each.
unsafe extern "C" fn item_candies(
    ctx: *mut (),
    handle: Handle,
    serial: i32,
    candies: *const u8,
    len: i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let (Ok(serial), Ok(len @ 1..=sl_game::scp330::MAX_CANDIES)) =
            (u16::try_from(serial), usize::try_from(len))
        else {
            return 3;
        };
        if candies.is_null() {
            return 3;
        }
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        // SAFETY: the caller gives `len` readable bytes.
        let candies = std::slice::from_raw_parts(candies, len);
        accepted((&mut *api.session).plugin_set_candies(
            conn,
            serial,
            candies,
            &mut *api.server,
            api.now,
        ))
    })
}

unsafe extern "C" fn item_energy(ctx: *mut (), handle: Handle, serial: i32, energy: f32) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(serial) = u16::try_from(serial).ok().filter(|_| energy.is_finite()) else {
            return 3;
        };
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        accepted((&mut *api.session).plugin_set_energy(conn, serial, energy))
    })
}

/// `AttachmentName`, `AttachmentSlot` and whether it is blacklisted for each attachment of a
/// firearm type, in the order of the bits of its code.
unsafe extern "C" fn attachment_table(
    ctx: *mut (),
    item: i32,
    out: *mut i32,
    cap: i32,
    count: *mut i32,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        let Some(template) = (&*api.session)
            .inventories()
            .and_then(|inventories| inventories.firearms.templates.get(item))
        else {
            return 2;
        };
        let table = &template.attachment_table;
        let values: Vec<i32> = table
            .attachments
            .iter()
            .flat_map(|attachment| {
                let blacklisted = table.blacklisted_names.contains(&attachment.name_id);
                [
                    attachment.name_id,
                    attachment.slot as i32,
                    i32::from(blacklisted),
                ]
            })
            .collect();
        copy_player_buffer(&values, out, cap, count, PLAYER_API_MAX_ENTRIES)
    })
}

/// The fields of `firearms::Details` in their order; weight, length and what follows as the bits of
/// f32s.
unsafe extern "C" fn firearm_details(
    ctx: *mut (),
    handle: Handle,
    serial: i32,
    out: *mut i32,
    cap: i32,
    count: *mut i32,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        let Ok(serial) = u16::try_from(serial) else {
            return 3;
        };
        let Some(gun) = resolve_player_v1(api, handle)
            .and_then(|conn| (&*api.session).plugin_firearm_details(conn, serial))
        else {
            return 2;
        };
        let values = [
            gun.ammo_type,
            gun.ammo_max,
            gun.chamber_max,
            i32::from(gun.open_bolt),
            i32::from(gun.bolt_locked),
            i32::from(gun.magazine_inserted),
            i32::from(gun.reloading),
            i32::from(gun.unloading),
            i32::from(gun.flashlight),
            gun.weight.to_bits() as i32,
            gun.length.to_bits() as i32,
        ];
        let hitreg = gun.hitreg.into_iter().flatten().map(|v| v.to_bits() as i32);
        let values: Vec<i32> = values.into_iter().chain(hitreg).collect();
        copy_player_buffer(&values, out, cap, count, PLAYER_API_MAX_ENTRIES)
    })
}

/// The numbers of the SDK's `FirearmChange`.
unsafe extern "C" fn firearm_change(
    ctx: *mut (),
    handle: Handle,
    serial: i32,
    what: i32,
    value: i32,
) -> i32 {
    use sl_game::firearms::Change;
    with_player_api(ctx, true, |api| unsafe {
        let Ok(serial) = u16::try_from(serial) else {
            return 3;
        };
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        let session = &mut *api.session;
        let change = match what {
            0 => Change::StoredAmmo(value),
            1 => Change::Chambered(value),
            2 => Change::Cocked(value != 0),
            3 => Change::BoltLocked(value != 0),
            4 => Change::MagazineInserted(value != 0),
            5 => Change::Flashlight(value != 0),
            6 => return accepted(session.plugin_change_attachments(conn, serial, value as u32)),
            7 => return accepted(session.plugin_reload(conn, serial, value != 0, api.now)),
            _ => return 3,
        };
        accepted(session.plugin_change_firearm(conn, serial, change))
    })
}

/// Speed, spin and weight as the bits of f32s, whether it is being picked up, and the code of its
/// attachments, and its room or -1.
unsafe extern "C" fn pickup_details(
    ctx: *mut (),
    handle: Handle,
    out: *mut i32,
    cap: i32,
    count: *mut i32,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        if !resolve_object(api, handle) {
            return 2;
        }
        let Some(pickup) = (&*api.session).plugin_pickup_details(handle.id, &*api.world) else {
            return 2;
        };
        let values: Vec<i32> = pickup
            .velocity
            .into_iter()
            .chain(pickup.angular_velocity)
            .chain([pickup.weight])
            .map(|value| value.to_bits() as i32)
            .chain([
                i32::from(pickup.in_use),
                pickup.attachments as i32,
                pickup.room.map_or(-1, |room| room as i32),
            ])
            .collect();
        copy_player_buffer(&values, out, cap, count, PLAYER_API_MAX_ENTRIES)
    })
}

/// For a radio whether it is on, its range and the bits of its battery; for a Jailbird its charges,
/// its wear and whether it charges.
unsafe extern "C" fn item_details(
    ctx: *mut (),
    handle: Handle,
    serial: i32,
    out: *mut i32,
    cap: i32,
    count: *mut i32,
) -> i32 {
    use sl_game::session::plugin_items::ItemDetails;
    with_player_api(ctx, false, |api| unsafe {
        let Ok(serial) = u16::try_from(serial) else {
            return 3;
        };
        let Some(details) = resolve_player_v1(api, handle)
            .and_then(|conn| (&*api.session).plugin_item_details(conn, serial))
        else {
            return 2;
        };
        let values = match details {
            ItemDetails::Radio(radio) => [
                i32::from(radio.enabled),
                i32::from(radio.range),
                radio.battery.to_bits() as i32,
            ],
            ItemDetails::Jailbird {
                charges,
                wear,
                is_charging,
            } => [charges, wear, i32::from(is_charging)],
        };
        copy_player_buffer(&values, out, cap, count, PLAYER_API_MAX_ENTRIES)
    })
}

/// The numbers of the SDK's `PickupChange`.
unsafe extern "C" fn pickup_change(
    ctx: *mut (),
    handle: Handle,
    what: i32,
    values: *const f32,
    len: i32,
) -> i32 {
    use sl_game::session::plugin_items::PickupChange;
    /// Positions and speeds beyond this are a plugin's mistake.
    const FARTHEST: f32 = 100_000.0;
    with_player_api(ctx, true, |api| unsafe {
        let Ok(len @ 1..=4) = usize::try_from(len) else {
            return 3;
        };
        if values.is_null() {
            return 3;
        }
        // SAFETY: the caller gives `len` readable numbers.
        let values = std::slice::from_raw_parts(values, len);
        if !values.iter().all(|v| v.is_finite() && v.abs() <= FARTHEST) {
            return 3;
        }
        let change = match (what, values) {
            (0, &[x, y, z]) => PickupChange::Position([x, y, z]),
            (1, &[x, y, z, w]) if (x * x + y * y + z * z + w * w - 1.0).abs() <= 0.001 => {
                PickupChange::Rotation([x, y, z, w])
            }
            (2, &[x, y, z]) => PickupChange::Velocity([x, y, z]),
            (3, &[x, y, z]) => PickupChange::AngularVelocity([x, y, z]),
            (4, &[locked]) => PickupChange::Locked(locked != 0.0),
            (5, &[weight]) if weight >= 0.0 => PickupChange::Weight(weight),
            (6, &[ammo]) if (0.0..=f32::from(u16::MAX)).contains(&ammo) => {
                PickupChange::Ammo(ammo as u16)
            }
            _ => return 3,
        };
        if !resolve_object(api, handle) {
            return 2;
        }
        accepted((&mut *api.session).plugin_change_pickup(handle.id, change, &mut *api.world))
    })
}

unsafe extern "C" fn pickup_attachments(ctx: *mut (), handle: Handle, code: u32) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if !resolve_object(api, handle) {
            return 2;
        }
        accepted((&mut *api.session).plugin_change_pickup_attachments(handle.id, code, &*api.world))
    })
}

/// A negative fuse keeps the grenade's own.
unsafe extern "C" fn grenade_spawn(
    ctx: *mut (),
    owner: Handle,
    item: i32,
    x: f32,
    y: f32,
    z: f32,
    fuse: f32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if ![x, y, z, fuse].iter().all(|value| value.is_finite()) {
            return 3;
        }
        let Some(conn) = resolve_player_v1(api, owner) else {
            return 2;
        };
        accepted((&mut *api.session).plugin_spawn_grenade(
            conn,
            item,
            [x, y, z],
            (fuse >= 0.0).then_some(f64::from(fuse)),
            &*api.players,
            &mut *api.world,
            &mut *api.server,
            api.now,
        ))
    })
}

unsafe extern "C" fn tantrum_spawn(ctx: *mut (), x: f32, y: f32, z: f32) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if ![x, y, z].iter().all(|value| value.is_finite()) {
            return 3;
        }
        accepted((&mut *api.session).plugin_spawn_tantrum(
            [x, y, z],
            &mut *api.world,
            &mut *api.server,
            api.now,
        ))
    })
}

unsafe extern "C" fn vase_spawn(ctx: *mut (), item: i32, x: f32, y: f32, z: f32) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if ![x, y, z].iter().all(|value| value.is_finite()) {
            return 3;
        }
        let vase = (&mut *api.session).plugin_spawn_vase(
            item,
            [x, y, z],
            &mut *api.world,
            &mut *api.server,
            api.now,
        );
        accepted(vase.is_some())
    })
}

/// `DoorNametagExtension.GetName`.
unsafe extern "C" fn door_tag(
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

pub(super) fn table() -> GameplayApiV1 {
    GameplayApiV1 {
        set_role,
        add_health,
        kill,
        give_item,
        select_item,
        remove_first_item,
        strip,
        effect_intensity,
        set_effect,
        clear_effects,
        firearm,
        pickups,
        rooms,
        current_room,
        room_blackout,
        doors,
        set_door_open,
        round,
        round_lock,
        force_start,
        waves,
        force_wave,
        toys,
        warhead,
        combat_stats,
        broadcast,
        target_broadcast,
        damage,
        raycast,
        hitboxes,
        center_of_mass,
        raycast_players,
        warhead_start,
        warhead_cancel,
        warhead_force_time,
        warhead_set_locked,
        warhead_set_enabled,
        elevator_send,
        elevator_set_lock,
        cassie_enqueue,
        cassie_clear,
        cassie_pending,
        round_cancel_ending,
        intercom_set_state,
        engage_all_generators,
        player_set_scale,
        player_set_gravity,
        player_set_admin_flag,
        player_mute_flags,
        player_set_mute_flags,
        player_disarm,
        player_release,
        drop_item,
        player_scale,
        player_gravity,
        player_admin_flags,
        intercom_state,
        custom_item_register,
        custom_item_unregister_owner,
        custom_item_spawn_player,
        custom_item_spawn_world,
        custom_item_set_state,
        custom_item_get_state,
        custom_item_destroy,
        custom_item_type_of,
        custom_item_unregister_type,
        custom_effect_register,
        custom_effect_unregister_owner,
        custom_effect_unregister_type,
        custom_effect_apply,
        custom_effect_remove,
        custom_effect_info,
        custom_effect_set_state,
        custom_effect_update_params,
        custom_effect_list,
        player_explode,
        player_kill_reason,
        player_set_fake_role,
        player_set_ghost,
        player_ghost,
        player_console,
        player_spectated,
        player_show_text,
        player_change_text,
        player_hide_text,
        decisions_listen,
        decision_next,
        decision_answer,
        hit_next,
        item_access,
        item_spend,
        player_flags,
        map_info,
        room_prefab,
        effect_assign,
        effect_end,
        dummies,
        set_judge,
        player_stamina,
        player_set_stamina,
        effect_extend,
        item_remove,
        item_candies,
        item_energy,
        grenade_spawn,
        tantrum_spawn,
        vase_spawn,
        player_set_seen_role,
        door_tag,
        player_hint,
        screen_open,
        screen_add,
        screen_style,
        screen_text,
        screen_show,
        screen_close,
        attachment_table,
        firearm_details,
        firearm_change,
        pickup_details,
        pickup_change,
        pickup_attachments,
        item_details,
        judge_text,
        player_facts,
        player_address,
        server_command,
        room_rotation,
        door_forward,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slforge_host::game::{DoorStateV1, PickupStateV1};

    #[test]
    fn gameplay_layouts_and_null_context() {
        assert_eq!(
            std::mem::size_of::<GameplayApiV1>(),
            129 * std::mem::size_of::<usize>()
        );
        assert_eq!(std::mem::size_of::<RaycastHitV1>(), 40);
        assert_eq!(std::mem::size_of::<HitboxStateV1>(), 32);
        assert_eq!(std::mem::size_of::<CenterOfMassV1>(), 16);
        assert_eq!(std::mem::size_of::<PlayerHitV1>(), 36);
        assert_eq!(std::mem::size_of::<FirearmStateV1>(), 32);
        assert_eq!(std::mem::size_of::<PickupStateV1>(), 52);
        assert_eq!(std::mem::size_of::<RoomStateV1>(), 40);
        assert_eq!(std::mem::size_of::<DoorStateV1>(), 44);
        assert_eq!(std::mem::size_of::<RoundStateV1>(), 24);
        assert_eq!(std::mem::size_of::<WaveStateV1>(), 24);
        assert_eq!(std::mem::size_of::<ToyStateV1>(), 48);
        assert_eq!(std::mem::size_of::<WarheadStateV1>(), 32);
        assert_eq!(std::mem::size_of::<CombatStatsV1>(), 16);
        let api = table();
        let mut state = RoundStateV1::default();
        // No live runtime exists. Guard must reject without dereferencing any game pointer.
        let status = unsafe { (api.round)(std::ptr::null_mut(), &mut state) };
        assert!(matches!(status, 1 | 2));
    }

    #[test]
    fn effect_name_validation() {
        assert_eq!(
            unsafe { text(b"Bleeding".as_ptr(), 8) }.as_deref(),
            Some("Bleeding")
        );
        assert!(unsafe { text(b"\xff".as_ptr(), 1) }.is_none());
        assert!(unsafe { text(c"x".as_ptr().cast(), 2) }.is_none());
        assert!(unsafe { text(std::ptr::null(), 0) }.is_none());
    }
}
