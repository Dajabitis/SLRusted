use super::super::{resolve_player_v1, with_player_api};
pub(super) use super::roster::list_players as list_player_roster;
use super::wire::{EntityHandle, ReadStatus, Vec3f};
use core::ffi::c_void;
use slforge_host::game::Handle;

pub(super) unsafe extern "C" fn try_get_effective_view_position(
    context: *mut c_void,
    player: EntityHandle,
    result: *mut Vec3f,
) -> i32 {
    with_player_api(context.cast(), false, |api| {
        if result.is_null() {
            return ReadStatus::InvalidArgument as i32;
        }
        let handle = Handle {
            id: player.id,
            generation: player.generation,
        };
        let Some(viewer) = resolve_player_v1(api, handle) else {
            return ReadStatus::Unavailable as i32;
        };
        // SAFETY: with_player_api holds the owner read permit for the published game context.
        let position = unsafe {
            (&*api.session).ready_effective_player_view_position(
                viewer,
                &*api.players,
                &*api.world,
                &*api.server,
            )
        };
        let Some([x, y, z]) = position else {
            return ReadStatus::Unavailable as i32;
        };
        // SAFETY: the trusted caller supplies aligned writable Vec3f storage for this call.
        unsafe { result.write(Vec3f { x, y, z }) };
        ReadStatus::Ok as i32
    })
}

/// Map readers change only the output projection; the owner gate, world identity,
/// caller-owned bounded copy and all native source records stay shared with Named.
pub(super) unsafe extern "C" fn list_rooms(
    context: *mut c_void,
    output: *mut super::wire::RoomRow,
    capacity: i32,
    count: *mut i32,
) -> i32 {
    // SAFETY: same bounded caller buffer contract as the Named room reader.
    unsafe {
        super::super::gameplay::map_reads::rooms_as(
            context.cast(),
            output,
            capacity,
            count,
            |row| {
                let [x, y, z] = row.position;
                super::wire::RoomRow {
                    world_id: row.world_id,
                    index: row.index,
                    name: row.name,
                    zone: row.zone,
                    has_light: row.has_light,
                    position: Vec3f { x, y, z },
                    reserved: row.reserved,
                }
            },
        )
    }
}

pub(super) unsafe extern "C" fn list_doors(
    context: *mut c_void,
    output: *mut super::wire::DoorRow,
    capacity: i32,
    count: *mut i32,
) -> i32 {
    // SAFETY: same bounded caller buffer contract as the Named door reader.
    unsafe {
        super::super::gameplay::map_reads::doors_as(
            context.cast(),
            output,
            capacity,
            count,
            |row| {
                let [x, y, z] = row.position;
                super::wire::DoorRow {
                    handle: EntityHandle {
                        id: row.handle.id,
                        generation: row.handle.generation,
                    },
                    component: row.component,
                    room: row.room,
                    target_open: row.open,
                    locks: row.locks,
                    card_required: row.card_required,
                    damageable: row.damageable,
                    position: Vec3f { x, y, z },
                }
            },
        )
    }
}

pub(super) unsafe extern "C" fn list_pickups(
    context: *mut c_void,
    output: *mut super::wire::PickupRow,
    capacity: i32,
    count: *mut i32,
) -> i32 {
    // SAFETY: same bounded caller buffer contract as the Named pickup reader.
    unsafe {
        super::super::gameplay::map_reads::pickups_as(
            context.cast(),
            output,
            capacity,
            count,
            |row| {
                let [x, y, z] = row.position;
                let [qx, qy, qz, qw] = row.rotation;
                super::wire::PickupRow {
                    handle: EntityHandle {
                        id: row.handle.id,
                        generation: row.handle.generation,
                    },
                    item_type: row.item_type,
                    serial: row.serial,
                    position: Vec3f { x, y, z },
                    rotation: super::wire::Vec4f {
                        x: qx,
                        y: qy,
                        z: qz,
                        w: qw,
                    },
                    locked: row.locked,
                    saved_ammo: row.saved_ammo,
                }
            },
        )
    }
}

pub(super) unsafe extern "C" fn resolve_command_sender(
    context: *mut c_void,
    connection: i32,
    incarnation: u64,
    result: *mut super::wire::CommandSenderRow,
) -> i32 {
    if result.is_null() || !result.is_aligned() {
        return ReadStatus::InvalidArgument as i32;
    }
    super::commands::with_command_sender(context.cast(), connection, incarnation, |identity| {
        // SAFETY: this trusted caller supplied the aligned, synchronous output cell.
        unsafe {
            result.write(super::wire::CommandSenderRow {
                handle: EntityHandle {
                    id: identity.handle.id,
                    generation: identity.handle.generation,
                },
                net_id: identity.net_id,
                player_id: identity.player_id,
                incarnation: identity.incarnation,
            })
        };
    })
}
