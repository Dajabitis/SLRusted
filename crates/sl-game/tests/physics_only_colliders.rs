//! Physics-only colliders: server-side collision with no replicated object at all.
//! Synthetic world (no extracted data): a spawned collider blocks raycasts under its
//! handle id, moves and destroys through the handle, and a collider spawned before the
//! physics world arrived attaches when it does. The static hierarchy never changes.

use sl_game::admin_toys::{AdminToys, PhysicsBatchError, PhysicsColliderEdit as Edit};
use sl_net::world::World;
use sl_physics::body_batch::{BodyBatchError, MAX_BODY_EDITS};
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

const UNIT: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

// One synthetic pickup *prototype* makes layer zero relevant to Rapier, but no item is
// spawned. Counting only query bodies would miss leaked/absent solver colliders.
fn with_solver() -> PhysicsWorld {
    let file: sl_physics::data::ColliderFile = serde_json::from_str(
        r#"{
        "layers":["Default"], "collision_matrix":[1], "meshes":[], "terrains":[],
        "prefabs":{"pickup:1":[{"layer":0,"path":"test","matrix":[1,0,0,0,0,1,0,0,0,0,1,0],
             "shape":"box","center":[0,0,0],"size":[1,1,1]}]},
        "dynamics":{"gravity":[0,-9.81,0],"fixed_step":0.02,
          "pickups":{"1":{"mass":1,"linear_damping":0,"angular_damping":0,
          "gravity":true,"kinematic":false,"constraints":0}}}
    }"#,
    )
    .unwrap();
    sl_physics::data::WorldBuilder::new(&file)
        .build_with_dynamics()
        .unwrap()
}

fn spawn(x: usize) -> Edit {
    Edit::Spawn {
        placements: box_placement(false),
        position: [2.0 * x as f32, 0.0, 5.0],
        rotation: UNIT,
        scale: Some([1.0, 1.0, 0.2]),
    }
}

#[test]
fn batch_rejects_bad_tail_without_moving_removing_or_consuming_ids() {
    let mut toys = AdminToys::default();
    let mut physics = with_solver();
    let ids = toys
        .apply_physics_batch(vec![spawn(0), spawn(1)], &mut physics)
        .unwrap();
    let a = ids[0];
    let b = ids[1];
    let initial = physics.batch_stamp();
    let count = physics.dynamic_rebuild_count();
    let before = physics.bodies();
    let move_a = Edit::Move {
        handle: a,
        position: [0.0, 0.0, 7.0],
        rotation: UNIT,
        scale: None,
    };
    let mut placements = box_placement(false);
    placements.push(ColliderPlacement::new((
        Shape::Mesh(23),
        Affine::IDENTITY,
        0,
        false,
        0,
        0,
    )));
    let invalid = Edit::Spawn {
        placements,
        position: [0.0; 3],
        rotation: UNIT,
        scale: None,
    };
    for (edits, cause) in [
        (
            vec![move_a.clone(), Edit::Destroy(b), spawn(2), invalid],
            BodyBatchError::Invalid,
        ),
        (
            vec![move_a.clone(), Edit::Destroy(a)],
            BodyBatchError::Duplicate,
        ),
        (vec![spawn(2); MAX_BODY_EDITS + 1], BodyBatchError::Limit),
        (
            vec![
                spawn(2),
                Edit::Spawn {
                    placements: vec![box_placement(false).remove(0); MAX_BODY_EDITS],
                    position: [0.0; 3],
                    rotation: UNIT,
                    scale: None,
                },
            ],
            BodyBatchError::Limit,
        ),
        (
            vec![
                Edit::Destroy(b),
                Edit::Spawn {
                    placements: box_placement(false),
                    position: [0.0; 3],
                    rotation: UNIT,
                    scale: Some([f32::NAN; 3]),
                },
            ],
            BodyBatchError::Invalid,
        ),
    ] {
        assert_eq!(
            toys.apply_physics_batch(edits, &mut physics),
            Err(PhysicsBatchError::Body(cause))
        );
        assert_eq!(physics.batch_stamp(), initial);
        assert_eq!(physics.bodies(), before);
        assert_eq!(physics.dynamic_rebuild_count(), count);
        assert!(toys.has_physics_collider(a) && toys.has_physics_collider(b));
        let solver = physics.dynamics().unwrap();
        assert_eq!(solver.collider_count(), 2);
        assert_eq!(solver.chamber_motion(a.id()).unwrap().position, before[0].1);
        assert_eq!(solver.group_colliders(b.id()), (1, 1));
    }
    let fresh = toys
        .apply_physics_batch(
            vec![Edit::Destroy(b), spawn(2), move_a, spawn(3)],
            &mut physics,
        )
        .unwrap();
    assert_eq!(
        fresh.iter().map(|h| h.id()).collect::<Vec<_>>(),
        [b.id() + 1, b.id() + 2]
    );
    assert_eq!(physics.dynamic_rebuild_count(), count + 1);
    assert!(!toys.has_physics_collider(b));
    assert_eq!(physics.dynamics().unwrap().group_colliders(b.id()), (0, 0));
    let hit = physics
        .raycast([0.0; 3], [0.0, 0.0, 1.0], 10.0, 1u32)
        .unwrap();
    assert_eq!(hit.owner, a.id());
    assert!((hit.distance - 6.9).abs() < 1e-4, "None preserves scale");
    assert_eq!(
        toys.apply_physics_batch(vec![spawn(4), Edit::Destroy(b)], &mut physics),
        Err(PhysicsBatchError::InactiveHandle)
    );
    assert_eq!(toys.physics_collider_count(), 3);
    assert_eq!(toys.clear_physics_colliders(Some(&mut physics)), 3);
    assert_eq!(physics.dynamic_rebuild_count(), count + 2);
    assert_eq!(physics.dynamics().unwrap().collider_count(), 0);
}

#[test]
fn batch_create_move_destroy_has_one_zero_one_rebuilds() {
    use std::time::Instant;
    let runs = if std::env::var("SLFORGE_BATCH_PROFILE").as_deref() == Ok("1") {
        100
    } else {
        1
    };
    for n in [100, 1000, 5000] {
        let mut elapsed = [Vec::new(), Vec::new(), Vec::new()];
        for _ in 0..runs {
            let mut toys = AdminToys::default();
            let mut physics = with_solver();
            let revision = physics.revision();
            let count = physics.dynamic_rebuild_count();
            let creates = (0..n).map(spawn).collect();
            let start = Instant::now();
            let ids = toys.apply_physics_batch(creates, &mut physics).unwrap();
            elapsed[0].push(start.elapsed().as_micros());
            assert_eq!(ids.len(), n);
            assert!(ids.windows(2).all(|pair| pair[0].id() + 1 == pair[1].id()));
            assert_eq!(physics.dynamic_rebuild_count(), count + 1);
            assert_eq!(physics.dynamics().unwrap().collider_count(), n);
            assert_eq!(physics.bodies().len(), n);
            let moves = ids
                .iter()
                .enumerate()
                .map(|(i, &handle)| Edit::Move {
                    handle,
                    position: [2.0 * i as f32, 0.0, 8.0],
                    rotation: UNIT,
                    scale: None,
                })
                .collect();
            let start = Instant::now();
            let moved = toys.apply_physics_batch(moves, &mut physics).unwrap();
            elapsed[1].push(start.elapsed().as_micros());
            assert!(moved.is_empty());
            assert_eq!(physics.dynamic_rebuild_count(), count + 1);
            assert!(physics.bodies().iter().all(|(_, p, _)| p[2] == 8.0));
            let hit = physics
                .raycast([0.0; 3], [0.0, 0.0, 1.0], 10.0, 1u32)
                .unwrap();
            assert!((hit.distance - 7.9).abs() < 1e-4);
            let destroys = ids.iter().copied().map(Edit::Destroy).collect();
            let start = Instant::now();
            let removed = toys.apply_physics_batch(destroys, &mut physics).unwrap();
            elapsed[2].push(start.elapsed().as_micros());
            assert!(removed.is_empty());
            assert_eq!(physics.dynamic_rebuild_count(), count + 2);
            assert_eq!(physics.revision(), revision + 3);
            assert_eq!(toys.physics_collider_count(), 0);
            assert!(physics.bodies().is_empty());
            let solver = physics.dynamics().unwrap();
            assert_eq!(solver.collider_count(), 0);
            assert!(ids.iter().all(|h| solver.chamber_motion(h.id()).is_none()));
        }
        if runs == 100 {
            for (name, mut times) in ["create", "move", "destroy"].into_iter().zip(elapsed) {
                times.sort_unstable();
                println!(
                    "n={n} op={name} samples=100 owner_us p50={} p95={} p99={}",
                    times[49], times[94], times[98]
                );
            }
        }
    }
}

#[test]
fn pending_attach_and_clear_batch_valid_siblings_not_missing_meshes() {
    let mut toys = AdminToys::default();
    for x in 0..1000 {
        toys.spawn_physics_collider(box_placement(false), [x as f32, 0.0, 0.0], UNIT, None, None)
            .unwrap();
    }
    let missing = toys
        .spawn_physics_collider(
            vec![ColliderPlacement::new((
                Shape::Mesh(99),
                Affine::IDENTITY,
                0,
                false,
                0,
                0,
            ))],
            [0.0; 3],
            UNIT,
            None,
            None,
        )
        .unwrap();
    let mut physics = with_solver();
    let count = physics.dynamic_rebuild_count();
    let world = World::new();
    toys.attach_physics(&mut physics, &world);
    toys.attach_physics(&mut physics, &world);
    assert_eq!(physics.dynamic_rebuild_count(), count + 1);
    assert_eq!(physics.dynamics().unwrap().collider_count(), 1000);
    assert_eq!(physics.bodies().len(), 1000);
    assert!(
        physics
            .dynamics()
            .unwrap()
            .chamber_motion(missing.id())
            .is_none()
    );
    assert_eq!(toys.clear_physics_colliders(Some(&mut physics)), 1001);
    assert_eq!(physics.dynamic_rebuild_count(), count + 2);
    assert_eq!(physics.dynamics().unwrap().collider_count(), 0);
    assert!(physics.bodies().is_empty());
}

#[test]
fn approximate_capsule_sweep_can_miss_a_thin_obstacle_between_samples() {
    let mut physics = empty_physics();
    let mut toys = AdminToys::default();
    let id = toys
        .apply_physics_batch(
            vec![Edit::Spawn {
                placements: box_placement(false),
                position: [0.0, 0.0, 5.0],
                rotation: UNIT,
                scale: Some([0.05, 1.0, 0.05]),
            }],
            &mut physics,
        )
        .unwrap()[0];
    let sweep = |samples| {
        physics.capsule_cast_sampled(
            [-1.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            0.1,
            [0.0, 0.0, 1.0],
            10.0,
            1u32,
            samples,
        )
    };
    assert!(sweep(2).is_none());
    assert_eq!(sweep(3).unwrap().owner, id.id());
}

#[test]
fn batch_rejects_unbuildable_solver_geometry_before_publication() {
    let mut physics = with_solver();
    let mut toys = AdminToys::default();
    // Valid query index and finite bounds, but too few vertices for a Rapier convex hull.
    let index = physics.add_mesh(sl_physics::TriangleMesh::new(
        vec![[0.0; 3], [1.0; 3]],
        vec![[0, 1, 1]],
    ));
    let placement = ColliderPlacement::new((Shape::Mesh(index), Affine::IDENTITY, 0, false, 0, 0))
        .with_convex(true);
    assert!(physics.can_place_body(std::slice::from_ref(&placement), [0.0; 3], UNIT, [1.0; 3]));
    let stamp = physics.batch_stamp();
    let count = physics.dynamic_rebuild_count();
    let result = toys.apply_physics_batch(
        vec![
            spawn(0),
            Edit::Spawn {
                placements: vec![placement],
                position: [0.0; 3],
                rotation: UNIT,
                scale: None,
            },
        ],
        &mut physics,
    );
    assert_eq!(
        result,
        Err(PhysicsBatchError::Body(BodyBatchError::Invalid))
    );
    assert_eq!(physics.batch_stamp(), stamp);
    assert_eq!(physics.dynamic_rebuild_count(), count);
    assert_eq!(toys.physics_collider_count(), 0);
    assert!(physics.bodies().is_empty());
    let solver = physics.dynamics().unwrap();
    assert_eq!(solver.collider_count(), 0);
    assert_eq!(solver.skipped_shape_count(), 0);
    assert_eq!(solver.shared_mesh_count(), 0);
}
