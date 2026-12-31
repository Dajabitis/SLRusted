use super::*;
use sl_physics::{Filter, Layers, Placement, Shape, math::Affine};

#[test]
fn replacing_physics_world_reapplies_unchanged_door_state() {
    let group = 47;
    let make_world = || {
        let placed: Placement = (Shape::Box, Affine::IDENTITY, 0, false, group, group);
        PhysicsWorld::new(
            Layers {
                names: vec!["Door".into()],
                collision_matrix: vec![1],
            },
            Vec::new(),
            vec![placed],
        )
    };
    let blocked = |session: &Session| {
        !session
            .physics()
            .unwrap()
            .overlap_sphere([0.0; 3], 0.2, Filter::solid(1))
            .is_empty()
    };
    let world = World::new();
    let mut session = super::view_yaw_tests::test_session();
    session.set_physics(make_world(), &world);
    assert!(blocked(&session));
    session.sync_doors([(group, true)]);
    assert!(!blocked(&session));

    // The logical door remains open. Even so, a new collision world has its
    // own collider state and must receive the open state on the next sync.
    session.set_physics(make_world(), &world);
    assert!(blocked(&session));
    session.sync_doors([(group, true)]);
    assert!(!blocked(&session));
    session.sync_doors([(group, false)]);
    assert!(blocked(&session));
}

#[test]
fn rotating_chamber_carries_dummy_world_yaw_without_changing_client_yaw() {
    let rotation = crate::geometry::yaw_rotation(90.0);
    let offset = [12.0, 3.0, -40.0];
    let transform = |position| add(offset, crate::geometry::rotate(rotation, position));
    let passenger = PlayerRole {
        role: role::CLASS_D,
        position: [1.0, 0.0, 0.0],
        yaw: 300.0,
        ..Default::default()
    };
    let mut dummy = passenger;
    let mut remote = passenger;
    carry_chamber_passenger(&mut dummy, -1, rotation, transform);
    carry_chamber_passenger(&mut remote, 1, rotation, transform);

    assert!(crate::geometry::length(sub(dummy.position, [12.0, 3.0, -41.0])) < 0.001);
    assert_eq!(remote.position, dummy.position);
    assert!((dummy.yaw - 30.0).abs() < 0.001);
    assert_eq!(remote.yaw, passenger.yaw);

    // Inverse turn preserves the original heading, modulo 360 degrees.
    let inverse = crate::geometry::yaw_rotation(-90.0);
    carry_chamber_passenger(&mut dummy, -1, inverse, |p| {
        crate::geometry::rotate(inverse, sub(p, offset))
    });
    assert!(crate::geometry::length(sub(dummy.position, passenger.position)) < 0.001);
    assert!((dummy.yaw - passenger.yaw).abs() < 0.001);
}
