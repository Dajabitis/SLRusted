//! Items, firearms, pickups and what can be spawned.

use slforge_host::game::{Handle, PLAYER_API_MAX_ENTRIES};

use super::super::{GameApiContext, copy_player_buffer, resolve_player_v1, with_player_api};
use super::{accepted, resolve_object};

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
pub(super) unsafe extern "C" fn item_access(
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

pub(super) unsafe extern "C" fn item_spend(ctx: *mut (), handle: Handle, serial: i32) -> i32 {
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

pub(super) unsafe extern "C" fn item_remove(ctx: *mut (), handle: Handle, serial: i32) -> i32 {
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
pub(super) unsafe extern "C" fn item_candies(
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

pub(super) unsafe extern "C" fn item_energy(
    ctx: *mut (),
    handle: Handle,
    serial: i32,
    energy: f32,
) -> i32 {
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
pub(super) unsafe extern "C" fn attachment_table(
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
pub(super) unsafe extern "C" fn firearm_details(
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
pub(super) unsafe extern "C" fn firearm_change(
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
pub(super) unsafe extern "C" fn pickup_details(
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
pub(super) unsafe extern "C" fn item_details(
    ctx: *mut (),
    handle: Handle,
    serial: i32,
    out: *mut i32,
    cap: i32,
    count: *mut i32,
) -> i32 {
    use sl_game::session::plugins::items::ItemDetails;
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
pub(super) unsafe extern "C" fn pickup_change(
    ctx: *mut (),
    handle: Handle,
    what: i32,
    values: *const f32,
    len: i32,
) -> i32 {
    use sl_game::session::plugins::items::PickupChange;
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

pub(super) unsafe extern "C" fn pickup_attachments(ctx: *mut (), handle: Handle, code: u32) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if !resolve_object(api, handle) {
            return 2;
        }
        accepted((&mut *api.session).plugin_change_pickup_attachments(handle.id, code, &*api.world))
    })
}

/// A negative fuse keeps the grenade's own.
pub(super) unsafe extern "C" fn grenade_spawn(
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
        accepted(
            (&mut *api.session)
                .plugin_spawn_grenade(
                    conn,
                    item,
                    sl_physics::dynamics::Motion::at([x, y, z], [0.0, 0.0, 0.0, 1.0]),
                    (fuse >= 0.0).then_some(f64::from(fuse)),
                    &*api.players,
                    &mut *api.world,
                    &mut *api.server,
                    api.now,
                )
                .is_some(),
        )
    })
}

pub(super) unsafe extern "C" fn tantrum_spawn(ctx: *mut (), x: f32, y: f32, z: f32) -> i32 {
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

pub(super) unsafe extern "C" fn vase_spawn(ctx: *mut (), item: i32, x: f32, y: f32, z: f32) -> i32 {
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
