//! What a plugin's ray meets, and what plugins do with buttons, lockers and throwables.

use sl_game::doors::permission;
use sl_game::session::plugins::items::ThrowableChange;
use sl_physics::dynamics::Motion;
use slforge_host::game::Handle;

use super::super::{copy_player_buffer, resolve_player_v1, with_player_api};
use super::accepted;

/// Longest name of an object that is told.
const MAX_NAME: i32 = 256;
/// More chambers or floors than anything of the game has.
const MAX_PARTS: i32 = 64;

/// Reads finite numbers. The pointer must be readable for all of them.
unsafe fn numbers<const N: usize>(values: *const f32) -> Option<[f32; N]> {
    if values.is_null() {
        return None;
    }
    let values = unsafe { values.cast::<[f32; N]>().read_unaligned() };
    values
        .iter()
        .all(|value| value.is_finite())
        .then_some(values)
}

/// The ray is an origin, a direction and a length. `facts` are the kind, the net id, the part, the
/// layer and the group; `place` is the point, the normal and the distance. The count is -1 for a
/// miss.
#[allow(clippy::too_many_arguments)]
pub(super) unsafe extern "C" fn ray_aim(
    ctx: *mut (),
    ray: *const f32,
    mask: u32,
    facts: *mut i32,
    place: *mut f32,
    name: *mut u8,
    capacity: i32,
    count: *mut i32,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        let Some([ox, oy, oz, dx, dy, dz, length]) = numbers::<7>(ray) else {
            return 3;
        };
        if facts.is_null()
            || place.is_null()
            || count.is_null()
            || !(0.0..=4096.0).contains(&length)
            || dx * dx + dy * dy + dz * dz == 0.0
        {
            return 3;
        }
        if api.doors.is_null() {
            return 1;
        }
        let aim = (&*api.session).plugin_aim(
            [ox, oy, oz],
            [dx, dy, dz],
            length,
            mask,
            &*api.doors,
            &*api.world,
        );
        let Some(aim) = aim else {
            count.write(-1);
            return 0;
        };
        let status = copy_player_buffer(aim.name.as_bytes(), name, capacity, count, MAX_NAME);
        if status == 0 {
            facts.cast::<[i32; 5]>().write_unaligned([
                aim.kind as i32,
                aim.net_id.cast_signed(),
                aim.part,
                i32::from(aim.layer),
                aim.group.cast_signed(),
            ]);
            let ([x, y, z], [nx, ny, nz]) = (aim.point, aim.normal);
            place
                .cast::<[f32; 7]>()
                .write_unaligned([x, y, z, nx, ny, nz, aim.distance]);
        }
        status
    })
}

/// `facts` are the kind, the permissions, whether all of them are needed and whether it moves;
/// `times` the animation cooldown and the two of a checkpoint.
pub(super) unsafe extern "C" fn door_facts(
    ctx: *mut (),
    net_id: u32,
    component: u32,
    facts: *mut i32,
    times: *mut f32,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        if facts.is_null() || times.is_null() {
            return 3;
        }
        if api.doors.is_null() {
            return 1;
        }
        let Some(door) = (&*api.doors).facts(&*api.world, (net_id, component as usize)) else {
            return 2;
        };
        facts.cast::<[i32; 4]>().write_unaligned([
            door.kind as i32,
            i32::from(door.permissions),
            i32::from(door.require_all),
            i32::from(door.is_moving),
        ]);
        times.cast::<[f32; 3]>().write_unaligned([
            door.animation_cooldown,
            door.open_loop_time,
            door.warning_time,
        ]);
        0
    })
}

fn permissions(value: i32) -> Option<u16> {
    u16::try_from(value)
        .ok()
        .filter(|value| value & !permission::ALL == 0)
}

pub(super) unsafe extern "C" fn door_deny(
    ctx: *mut (),
    net_id: u32,
    component: u32,
    held: i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Some(held) = permissions(held) else {
            return 3;
        };
        if api.doors.is_null() {
            return 1;
        }
        accepted((&*api.doors).permissions_denied(
            &*api.world,
            &mut *api.server,
            (net_id, component as usize),
            held,
            api.now,
        ))
    })
}

/// The kind of the locker, then a number for each chamber: its permissions, whether it is open
/// (bit 16) and whether it can be used now (bit 17).
pub(super) unsafe extern "C" fn locker_facts(
    ctx: *mut (),
    net_id: u32,
    out: *mut i32,
    capacity: i32,
    count: *mut i32,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        let Some((kind, chambers)) = (&*api.session).lockers().facts(net_id, api.now) else {
            return 2;
        };
        let chambers = chambers.iter().map(|chamber| {
            i32::from(chamber.permissions)
                | i32::from(chamber.open) << 16
                | i32::from(chamber.can_interact) << 17
        });
        let facts: Vec<i32> = std::iter::once(kind as i32).chain(chambers).collect();
        copy_player_buffer(&facts, out, capacity, count, MAX_PARTS)
    })
}

/// `what` is 0 to open or close a chamber and 1 to refuse with the permissions in `value`.
pub(super) unsafe extern "C" fn locker_change(
    ctx: *mut (),
    net_id: u32,
    chamber: i32,
    what: i32,
    value: i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Ok(chamber) = u8::try_from(chamber) else {
            return 3;
        };
        let (session, world, server) = (&mut *api.session, &mut *api.world, &mut *api.server);
        accepted(match what {
            0 if (0..=1).contains(&value) => {
                session.plugin_set_locker(net_id, chamber, value != 0, world, server, api.now)
            }
            1 => {
                let Some(held) = permissions(value) else {
                    return 3;
                };
                session.plugin_deny_locker(net_id, chamber, held, world, server, api.now)
            }
            _ => return 3,
        })
    })
}

/// The sequence, the level it goes to, the next one, the locks that any and that all of its doors
/// have, then the net ids of the doors. `times` are those of the trip, of opening and of closing.
pub(super) unsafe extern "C" fn elevator_facts(
    ctx: *mut (),
    group: i32,
    out: *mut i32,
    capacity: i32,
    count: *mut i32,
    times: *mut f32,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        if times.is_null() {
            return 3;
        }
        if api.doors.is_null() {
            return 1;
        }
        let elevators = (&*api.session).elevators();
        let Some(elevator) = elevators.facts(&*api.world, &*api.doors, group) else {
            return 2;
        };
        let mut facts = vec![
            elevator.sequence as i32,
            elevator.destination as i32,
            elevator.next_level as i32,
            i32::from(elevator.locks_of_any),
            i32::from(elevator.locks_of_all),
        ];
        facts.extend(elevator.doors.iter().map(|door| door.cast_signed()));
        let status = copy_player_buffer(&facts, out, capacity, count, MAX_PARTS);
        if status == 0 {
            times.cast::<[f32; 3]>().write_unaligned([
                elevator.travel_time,
                elevator.door_open_time,
                elevator.door_close_time,
            ]);
        }
        status
    })
}

/// Seconds until it can be started again after a stop, and whether the button on the surface is
/// unlocked.
pub(super) unsafe extern "C" fn warhead_panel(
    ctx: *mut (),
    cooldown: *mut f32,
    unlocked: *mut i32,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        if cooldown.is_null() || unlocked.is_null() {
            return 3;
        }
        let session = &*api.session;
        let Some(warhead) = session.warhead() else {
            return 2;
        };
        cooldown.write((warhead.cooldown_end() - api.now).max(0.0) as f32);
        unlocked.write(i32::from(session.warhead_unlocked()));
        0
    })
}

/// `what` is 0 for a new owner, 1 for a speed to add (three numbers), 2 for a fuse (one number),
/// 3 to shatter it and 4 for a force (three numbers).
pub(super) unsafe extern "C" fn throwable_change(
    ctx: *mut (),
    net_id: u32,
    what: i32,
    owner: Handle,
    values: *const f32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let change = match what {
            0 => match resolve_player_v1(api, owner) {
                Some(conn) => ThrowableChange::Owner(conn),
                None => return 2,
            },
            1 => match numbers::<3>(values) {
                Some(push) => ThrowableChange::Push(push),
                None => return 3,
            },
            2 => match numbers::<1>(values) {
                Some([fuse]) if fuse >= 0.0 => ThrowableChange::Fuse(f64::from(fuse)),
                _ => return 3,
            },
            3 => ThrowableChange::Shatter,
            4 => match numbers::<3>(values) {
                Some(force) => ThrowableChange::Force(force),
                None => return 3,
            },
            _ => return 3,
        };
        accepted((&mut *api.session).plugin_change_throwable(
            net_id,
            change,
            &*api.players,
            &mut *api.world,
            &mut *api.server,
            api.now,
        ))
    })
}

/// Where the player looks from, then the yaw and the pitch in degrees, positive up.
pub(super) unsafe extern "C" fn player_camera(ctx: *mut (), player: Handle, view: *mut f32) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        if view.is_null() {
            return 3;
        }
        let camera =
            resolve_player_v1(api, player).and_then(|conn| (&*api.session).camera_of(conn));
        let Some(camera) = camera else {
            return 2;
        };
        let [x, y, z] = camera.position;
        view.cast::<[f32; 5]>()
            .write_unaligned([x, y, z, camera.yaw, camera.pitch]);
        0
    })
}

/// A position, a rotation, a speed and a fuse. A negative fuse keeps the grenade's own.
pub(super) unsafe extern "C" fn grenade_throw(
    ctx: *mut (),
    owner: Handle,
    item: i32,
    values: *const f32,
    net_id: *mut u32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if net_id.is_null() {
            return 3;
        }
        let Some([px, py, pz, x, y, z, w, vx, vy, vz, fuse]) = numbers::<11>(values) else {
            return 3;
        };
        if (x * x + y * y + z * z + w * w - 1.0).abs() > 0.001 {
            return 3;
        }
        let Some(conn) = resolve_player_v1(api, owner) else {
            return 2;
        };
        let mut motion = Motion::at([px, py, pz], [x, y, z, w]);
        motion.velocity = [vx, vy, vz];
        let spawned = (&mut *api.session).plugin_spawn_grenade(
            conn,
            item,
            motion,
            (fuse >= 0.0).then_some(f64::from(fuse)),
            &*api.players,
            &mut *api.world,
            &mut *api.server,
            api.now,
        );
        if let Some(id) = spawned {
            net_id.write(id);
        }
        accepted(spawned.is_some())
    })
}
