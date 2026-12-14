//! Physics-only colliders: server-side collision with no replicated object at all.
//! Synthetic world (no extracted data): a spawned collider blocks raycasts under its
//! handle id, moves and destroys through the handle, and a collider spawned before the
//! physics world arrived attaches when it does. The static hierarchy never changes.

use sl_game::admin_toys::AdminToys;
use sl_net::world::World;
use sl_physics::math::Affine;
use sl_physics::{ColliderPlacement, Layers, PhysicsWorld, Shape};

fn empty_physics() -> PhysicsWorld {
    PhysicsWorld::new(
        Layers {
            names: vec!["Default".to_string()],
            collision_matrix: vec![u32::MAX],
        },
        Vec::new(),
        Vec::new(),
    )
}

fn box_placement(trigger: bool) -> Vec<ColliderPlacement> {
    vec![ColliderPlacement::new((
        Shape::Box,
        Affine::IDENTITY,
        0,
        trigger,
        0,
        0,
    ))]
}

#[test]
fn physics_only_collider_blocks_without_any_replicated_object() {
    let mut toys = AdminToys::default();
    let mut physics = empty_physics();
    let statics = physics.instances().len();

    let handle = toys
        .spawn_physics_collider(
            box_placement(false),
            [0.0, 0.0, 5.0],
            [0.0, 0.0, 0.0, 1.0],
            Some([2.0, 2.0, 0.2]),
            Some(&mut physics),
        )
        .expect("collider spawns");
    assert_eq!(toys.physics_collider_count(), 1);
    assert_eq!(
        physics.instances().len(),
        statics,
        "static hierarchy untouched"
    );

    let hit = physics
        .raycast([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 10.0, 1u32)
        .expect("the physics-only wall blocks the ray");
    assert_eq!(hit.owner, handle.id());
    assert!(
        (hit.distance - 4.9).abs() < 1e-4,
        "distance {}",
        hit.distance
    );

    // Moving the collider moves the block; the old position is clear again.
    assert!(toys.set_physics_collider_transform(
        handle,
        [0.0, 0.0, -5.0],
        [0.0, 0.0, 0.0, 1.0],
        Some([2.0, 2.0, 0.2]),
        Some(&mut physics),
    ));
    assert!(
        physics
            .raycast([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 10.0, 1u32)
            .is_none()
    );

    // Destroying through the handle removes the block for good.
    assert!(toys.destroy_physics_collider(handle, Some(&mut physics)));
    assert!(!toys.destroy_physics_collider(handle, Some(&mut physics)));
    assert_eq!(toys.physics_collider_count(), 0);
    assert!(
        physics
            .raycast([0.0, 0.0, -10.0], [0.0, 0.0, 1.0], 20.0, 1u32)
            .is_none()
    );
}

#[test]
fn physics_only_collider_spawned_before_physics_attaches_later() {
    let mut toys = AdminToys::default();
    let handle = toys
        .spawn_physics_collider(
            box_placement(false),
            [0.0, 0.0, 5.0],
            [0.0, 0.0, 0.0, 1.0],
            Some([1.0, 1.0, 1.0]),
            None,
        )
        .expect("collider registers without a physics world");

    let mut physics = empty_physics();
    assert!(
        physics
            .raycast([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 10.0, 1u32)
            .is_none()
    );
    let world = World::new();
    toys.attach_physics(&mut physics, &world);
    let hit = physics
        .raycast([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 10.0, 1u32)
        .expect("pending collider attached");
    assert_eq!(hit.owner, handle.id());
}

#[test]
fn physics_only_collider_rejects_invalid_poses_and_unplaceable_shapes() {
    let mut toys = AdminToys::default();
    let mut physics = empty_physics();
    // Zero/negative scale and non-finite or zero rotation are rejected at spawn and move.
    for (rotation, scale) in [
        ([0.0, 0.0, 0.0, 0.0], Some([1.0, 1.0, 1.0])),
        ([f32::NAN, 0.0, 0.0, 1.0], Some([1.0, 1.0, 1.0])),
        ([0.0, 0.0, 0.0, 1.0], Some([0.0, 1.0, 1.0])),
        ([0.0, 0.0, 0.0, 1.0], Some([-1.0, 1.0, 1.0])),
    ] {
        assert!(
            toys.spawn_physics_collider(
                box_placement(false),
                [0.0, 0.0, 0.0],
                rotation,
                scale,
                Some(&mut physics),
            )
            .is_none(),
            "pose {rotation:?} scale {scale:?}"
        );
    }
    // A placement referencing a mesh this world does not have places nothing: no handle.
    let foreign = vec![ColliderPlacement::new((
        Shape::Mesh(99),
        Affine::IDENTITY,
        0,
        false,
        0,
        0,
    ))];
    assert!(
        toys.spawn_physics_collider(
            foreign,
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
            None,
            Some(&mut physics),
        )
        .is_none()
    );
    assert_eq!(toys.physics_collider_count(), 0);

    let handle = toys
        .spawn_physics_collider(
            box_placement(false),
            [0.0, 0.0, 5.0],
            [0.0, 0.0, 0.0, 2.0], // non-unit: normalized on the way in
            Some([1.0, 1.0, 1.0]),
            Some(&mut physics),
        )
        .expect("non-unit rotation normalizes");
    assert!(
        physics
            .raycast([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 10.0, 1u32)
            .is_some()
    );
    assert!(!toys.set_physics_collider_transform(
        handle,
        [f32::NAN, 0.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
        Some([1.0, 1.0, 1.0]),
        Some(&mut physics),
    ));
    assert!(
        physics
            .raycast([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 10.0, 1u32)
            .is_some(),
        "rejected move keeps the collider in place"
    );
}

#[test]
fn physics_only_collider_rejects_empty_placements() {
    let mut toys = AdminToys::default();
    let mut physics = empty_physics();
    assert!(
        toys.spawn_physics_collider(
            Vec::new(),
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
            None,
            Some(&mut physics),
        )
        .is_none()
    );
    assert_eq!(toys.physics_collider_count(), 0);
}
