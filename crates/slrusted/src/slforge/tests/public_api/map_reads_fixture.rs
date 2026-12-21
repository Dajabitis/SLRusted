//! Tests the native producer and existing Greenfield owner-command scope, not a Services binding.
use super::*;
use crate::slforge::gameplay::map_reads::{doors, pickups, rooms};
use slforge_inprocess::production::{DoorStateV1, PickupStateV1, RoomStateV1};

type CopyRows<T> = unsafe extern "C" fn(*mut (), *mut T, i32, *mut i32) -> i32;

fn rejected<T>(read: CopyRows<T>, token: *mut (), value: &mut T) {
    let mut count = 701;
    // SAFETY: count and one row are writable; the tested token is outside a live owner read.
    assert_eq!(unsafe { read(token, value, 1, &mut count) }, 1);
    assert_eq!(count, 701, "rejected read wrote the output count");
}

fn read_all<T: Copy + Default>(read: CopyRows<T>, token: *mut ()) -> Vec<T> {
    let mut count = -1;
    // SAFETY: null/zero is the count probe; count is writable.
    assert_eq!(
        unsafe { read(token, std::ptr::null_mut(), 0, &mut count) },
        0
    );
    assert!(
        count > 0,
        "positive fixture must not use a fabricated empty list"
    );
    let mut rows = vec![T::default(); count as usize];
    let mut written = -1;
    // SAFETY: rows owns count aligned writable rows and written is writable.
    assert_eq!(
        unsafe { read(token, rows.as_mut_ptr(), count, &mut written) },
        0
    );
    assert_eq!(written, count);
    rows
}

#[test]
#[ignore = "requires pinned offline data and exact installed Greenfield managed component"]
fn native_map_readers_use_real_greenfield_owner_scope() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let (mut game, pickup_net_id) =
        Harness::with_managed_backend(false, sl_config::slforge::ManagedBackend::Greenfield);
    assert!(
        game.runtime.host.is_none(),
        "must not bind the global Named GameplayApi"
    );
    let context = game.runtime.game_api.as_ref().unwrap();
    let token = TOKENS.with(|tokens| {
        let tokens = tokens.borrow();
        let mut keys = tokens.iter().filter_map(|record| match &record.context {
            TokenContext::Game(value) if Rc::ptr_eq(value, context) => Some(record.id),
            _ => None,
        });
        let id = keys.next().expect("real Greenfield game token");
        assert!(keys.next().is_none());
        std::ptr::without_provenance_mut(id)
    });
    let callbacks = game.runtime.greenfield.as_ref().unwrap().callback_view();

    let mut outside_room = RoomStateV1 {
        world_id: 650,
        ..Default::default()
    };
    let mut outside_door = DoorStateV1 {
        component: 651,
        ..Default::default()
    };
    let mut outside_pickup = PickupStateV1 {
        serial: 652,
        ..Default::default()
    };
    rejected(rooms, token, &mut outside_room);
    rejected(doors, token, &mut outside_door);
    rejected(pickups, token, &mut outside_pickup);
    assert_eq!(
        (
            outside_room.world_id,
            outside_door.component,
            outside_pickup.serial
        ),
        (650, 651, 652)
    );

    let world_id = game.session.world_id();
    let room_count = game.session.room_count();
    let first_room_position = game.session.room_position(0).expect("fixture room");
    let door_rows = game.doors.ra_doors(&game.world);
    let count_doors = door_rows.len();
    let first_door = door_rows.first().expect("fixture door");
    let door_identity = (
        first_door.net_id,
        first_door.component as u32,
        first_door.position,
    );
    let pickup_rows = game.session.pickup_views(&game.world);
    let pickup = pickup_rows
        .iter()
        .find(|p| p.net_id == pickup_net_id)
        .expect("fixture pickup");
    let (pickup_serial, pickup_position) = (u32::from(pickup.serial), pickup.position);

    Runtime::with_published_command_api(
        game.runtime.game_api.as_ref(),
        &mut game.session, &mut game.world, &mut game.doors, &mut game.server, &game.players, game.now,
        |published| {
            assert!(published, "real owner-command graph must publish its read context");
            // Publication by itself is insufficient; no callback admission is live yet.
            rejected(rooms, token, &mut outside_room);
            callbacks.with_call(|| {
                let room_results = read_all(rooms, token);
                assert_eq!(room_results.len(), room_count);
                assert_eq!((room_results[0].world_id, room_results[0].index, room_results[0].position),
                    (world_id, 0, first_room_position));
                assert!(room_results.iter().all(|r| r.world_id == world_id && r.reserved == 0));
                let door_results = read_all(doors, token);
                assert_eq!(door_results.len(), count_doors);
                let d = door_results.iter().find(|d| (d.handle.id, d.component) == (door_identity.0, door_identity.1)).unwrap();
                assert!(d.handle.generation != 0);
                assert_eq!((d.room, d.position), (0, door_identity.2));
                let pickup_results = read_all(pickups, token);
                let p = pickup_results.iter().find(|p| p.handle.id == pickup_net_id).expect("real pickup must be included");
                assert!(p.handle.generation != 0);
                assert_eq!((p.item_type, p.serial, p.position), (item::MEDKIT, pickup_serial, pickup_position));
                assert!(room_count > 1, "fixture should expose buffer-too-small path");
                let mut count = -1;
                // SAFETY: one writable row but room_count > 1; provider must not copy a partial list.
                assert_eq!(unsafe { rooms(token, &mut outside_room, 1, &mut count) }, 4);
                assert_eq!(count as usize, room_count);
                assert_eq!(outside_room.world_id, 650, "partial room result escaped");
                println!("NATIVE_MAP_OWNER_READ rooms={room_count} doors={count_doors} pickups={} world={world_id}",
                    pickup_results.len());
            }).expect("real Greenfield owner callback admission");
        }
    );

    rejected(rooms, token, &mut outside_room);
    rejected(doors, token, &mut outside_door);
    rejected(pickups, token, &mut outside_pickup);
    assert_eq!(
        (
            outside_room.world_id,
            outside_door.component,
            outside_pickup.serial
        ),
        (650, 651, 652)
    );
    game.runtime.shutdown_with_bus(game.server.plugin_events());
    assert!(game.runtime.shutdown);
    rejected(rooms, token, &mut outside_room);
    println!("NATIVE_MAP_OWNER_READ_RETIRED absent_outside_frame=true");
}
