//! Grounded motor's added unraised face sample must not convert rounded step
//! contacts or grouped/trigger geometry into continuous steep slopes.
use sl_physics::{Filter, Layers, PhysicsWorld, Shape, math::Affine};

fn world(placement: (Shape, Affine, u8, bool, u32, u32)) -> PhysicsWorld {
    PhysicsWorld::new(
        Layers { names: vec!["Player".into()], collision_matrix: vec![1] },
        Vec::new(), vec![placement],
    )
}

fn ramp_pose() -> Affine {
    let (s, c) = 50.0_f32.to_radians().sin_cos();
    Affine([
        [4.0 * c, -0.2 * s, 0.0, 0.8 + 2.0 * c + 0.1 * s],
        [4.0 * s, 0.2 * c, 0.0, 2.0 * s - 0.1 * c],
        [0.0, 0.0, 8.0, 0.0],
    ])
}

#[test]
fn static_face_cast_keeps_true_steep_face_and_excludes_rounded_step_edges() {
    let steep = |n: [f32; 3]| n[1] > 0.0 && n[1] < 45.0_f32.to_radians().cos();
    let origin = [0.0, 0.42, 0.0];
    let dir = [1.0, 0.0, 0.0];
    let ramp = world((Shape::Box, ramp_pose(), 0, false, 0, 0));
    let regular = ramp
        .sphere_cast_with_normal(origin, 0.36, dir, 2.0, Filter::solid(1), steep)
        .expect("continuous ramp face");
    let face = ramp
        .sphere_cast_static_face_with_normal(origin, 0.36, dir, 2.0, Filter::solid(1), steep)
        .expect("same continuous ramp face");
    assert!((face.distance - regular.distance).abs() < 1e-5, "{face:?} {regular:?}");
    assert!((face.distance - 0.6824753).abs() < 1e-4, "{face:?}");
    let step = world((
        Shape::Box,
        Affine([
            [1.0, 0.0, 0.0, 2.0],
            [0.0, 0.25, 0.0, 0.125],
            [0.0, 0.0, 8.0, 0.0],
        ]),
        0, false, 0, 0,
    ));
    assert!(step.sphere_cast_with_normal(origin, 0.36, dir, 2.0, Filter::solid(1), steep).is_some());
    assert!(step.sphere_cast_static_face_with_normal(origin, 0.36, dir, 2.0, Filter::solid(1), steep).is_none());
}

#[test]
fn static_face_cast_does_not_change_grouped_or_trigger_contacts() {
    let steep = |n: [f32; 3]| n[1] > 0.0 && n[1] < 45.0_f32.to_radians().cos();
    let origin = [0.0, 0.42, 0.0];
    let dir = [1.0, 0.0, 0.0];
    for (trigger, group) in [(false, 31), (true, 0)] {
        let physics = world((Shape::Box, ramp_pose(), 0, trigger, group, 0));
        // Explicit trigger-inclusive regular query proves the fixture is present.
        assert!(physics.sphere_cast_with_normal(origin, 0.36, dir, 2.0, 1_u32, steep).is_some());
        assert!(physics.sphere_cast_static_face_with_normal(origin, 0.36, dir, 2.0, 1_u32, steep).is_none());
    }
}