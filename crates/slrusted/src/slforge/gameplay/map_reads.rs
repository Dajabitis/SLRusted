//! Private facility readers shared by Named and prospective scoped service adapters.
//! The existing owner permit is mandatory; these functions do not publish a capability.
use super::{copy_player_buffer, object_handle, with_player_api};
use sl_game::session::Session;
use slforge_inprocess::production::{
    DoorStateV1, PLAYER_API_MAX_ENTRIES, PickupStateV1, RoomStateV1,
};

pub(in crate::slforge) unsafe extern "C" fn pickups(
    ctx: *mut (),
    out: *mut PickupStateV1,
    cap: i32,
    count: *mut i32,
) -> i32 {
    // SAFETY: inherits the native synchronous copy contract.
    unsafe { pickups_as(ctx, out, cap, count, |row| row) }
}

pub(in crate::slforge) unsafe fn pickups_as<T: Copy>(
    ctx: *mut (),
    out: *mut T,
    cap: i32,
    count: *mut i32,
    project: impl Fn(PickupStateV1) -> T,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        api.observe_world();
        let mut views = (&*api.session).pickup_views(&*api.world);
        if views.len() > PLAYER_API_MAX_ENTRIES as usize {
            return 3;
        }
        views.sort_unstable_by_key(|v| v.net_id);
        let mut result = Vec::with_capacity(views.len());
        for p in views {
            let Some(handle) = object_handle(api, p.net_id) else {
                return 2;
            };
            result.push(project(PickupStateV1 {
                handle,
                item_type: p.item_type,
                serial: u32::from(p.serial),
                position: p.position,
                rotation: p.rotation,
                locked: i32::from(p.locked),
                saved_ammo: p.saved_ammo.map_or(-1, i32::from),
            }));
        }
        copy_player_buffer(&result, out, cap, count, PLAYER_API_MAX_ENTRIES)
    })
}

pub(super) fn room_state(session: &Session, room: usize) -> Option<RoomStateV1> {
    Some(RoomStateV1 {
        world_id: session.world_id(),
        index: u32::try_from(room).ok()?,
        name: session.room_name(room)?,
        zone: session.room_zone(room),
        has_light: i32::from(session.room_has_light(room)),
        position: session.room_position(room)?,
        reserved: 0,
    })
}

pub(in crate::slforge) unsafe extern "C" fn rooms(
    ctx: *mut (),
    out: *mut RoomStateV1,
    cap: i32,
    count: *mut i32,
) -> i32 {
    // SAFETY: inherits the native synchronous copy contract.
    unsafe { rooms_as(ctx, out, cap, count, |row| row) }
}

pub(in crate::slforge) unsafe fn rooms_as<T: Copy>(
    ctx: *mut (),
    out: *mut T,
    cap: i32,
    count: *mut i32,
    project: impl Fn(RoomStateV1) -> T,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        let session = &*api.session;
        if session.room_count() > PLAYER_API_MAX_ENTRIES as usize {
            return 3;
        }
        let Some(result) = (0..session.room_count())
            .map(|i| room_state(session, i).map(&project))
            .collect::<Option<Vec<_>>>()
        else {
            return 2;
        };
        copy_player_buffer(&result, out, cap, count, PLAYER_API_MAX_ENTRIES)
    })
}

pub(in crate::slforge) unsafe extern "C" fn doors(
    ctx: *mut (),
    out: *mut DoorStateV1,
    cap: i32,
    count: *mut i32,
) -> i32 {
    // SAFETY: inherits the native synchronous copy contract.
    unsafe { doors_as(ctx, out, cap, count, |row| row) }
}

pub(in crate::slforge) unsafe fn doors_as<T: Copy>(
    ctx: *mut (),
    out: *mut T,
    cap: i32,
    count: *mut i32,
    project: impl Fn(DoorStateV1) -> T,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        if api.doors.is_null() {
            return 1;
        }
        api.observe_world();
        let views = (&*api.doors).ra_doors(&*api.world);
        if views.len() > PLAYER_API_MAX_ENTRIES as usize {
            return 3;
        }
        let mut result = Vec::with_capacity(views.len());
        for d in views {
            let Some(handle) = object_handle(api, d.net_id) else {
                return 2;
            };
            let Ok(component) = u32::try_from(d.component) else {
                return 3;
            };
            let room = match d.room {
                Some(index) => match i32::try_from(index) {
                    Ok(i) => i,
                    Err(_) => return 3,
                },
                None => -1,
            };
            result.push(project(DoorStateV1 {
                handle,
                component,
                room,
                open: i32::from(d.open),
                locks: u32::from(d.locks),
                card_required: i32::from(d.card_required),
                damageable: i32::from(d.damageable),
                position: d.position,
            }));
        }
        copy_player_buffer(&result, out, cap, count, PLAYER_API_MAX_ENTRIES)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_facility_readers_reject_missing_scope_without_writing() {
        let mut room = RoomStateV1 {
            world_id: 17,
            ..Default::default()
        };
        let mut door = DoorStateV1 {
            component: 18,
            ..Default::default()
        };
        let mut pickup = PickupStateV1 {
            serial: 19,
            ..Default::default()
        };
        let mut count = 20;
        // SAFETY: the distinct output records and count are writable. No context was issued.
        unsafe {
            assert_eq!(rooms(std::ptr::null_mut(), &mut room, 1, &mut count), 1);
            assert_eq!(doors(std::ptr::null_mut(), &mut door, 1, &mut count), 1);
            assert_eq!(pickups(std::ptr::null_mut(), &mut pickup, 1, &mut count), 1);
        }
        assert_eq!(
            (room.world_id, door.component, pickup.serial, count),
            (17, 18, 19, 20)
        );
    }
}
