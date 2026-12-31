use super::*;
use crate::data::{
    ColliderFile, ShapeData, WorldBuilder, box_transform, sphere_overlaps_primitive,
};

fn layers() -> Layers {
    Layers {
        names: vec!["Default".into()],
        collision_matrix: vec![1],
    }
}

#[test]
fn parallel_box_face_edges_have_a_symmetric_entry_interval() {
    let world = PhysicsWorld::new(
        layers(),
        vec![],
        vec![(Shape::Box, Affine::IDENTITY, 0, false, 0, 0)],
    );
    for travel in 0..3 {
        let tangent = (travel + 1) % 3;
        for face in [-0.5, 0.5] {
            for zero in [-0.0, 0.0] {
                let mut from = [0.0; 3];
                from[travel] = -2.0;
                from[tangent] = face;
                let mut direction = [zero; 3];
                direction[travel] = 1.0;
                let hit = world.raycast(from, direction, 4.0, 1).unwrap();
                assert_eq!(hit.distance, 1.5);
                let mut normal = [0.0; 3];
                normal[travel] = -1.0;
                assert_eq!(hit.normal, normal);
                assert!(world.linecast(from, add(from, scale(direction, 2.0)), 1));
                from[tangent] = face * 1.0002;
                assert!(world.raycast(from, direction, 4.0, 1).is_none());
            }
        }
    }
    assert!(world.raycast([0.0; 3], [1.0, 0.0, 0.0], 4.0, 1).is_none());
}

#[test]
fn sheared_box_sphere_contacts_use_the_nearest_world_face() {
    let transform =
        Affine::from_rows(&[1.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
    let point = [0.5, 0.0, 0.0];
    let normal = normalized([1.0, -1.0, 0.0]);
    let center = add(point, scale(normal, 0.3));
    let world = PhysicsWorld::new(
        layers(),
        vec![],
        vec![(Shape::Box, transform, 0, false, 0, 0)],
    );
    let shape = ShapeData::Box {
        center: [0.0; 3],
        size: [1.0; 3],
    };
    assert!(sphere_overlaps_primitive(&shape, &transform, center, 0.35));
    assert!(world.check_sphere(center, 0.35, 1));
    assert_eq!(world.overlap_sphere(center, 0.35, 1).len(), 1);
    let (contact, direction) = world.sphere_contact_at(0, center, 0.35).unwrap();
    assert!(length(sub(contact, point)) < 1e-5, "{contact:?}");
    assert!(length(sub(direction, normal)) < 1e-5, "{direction:?}");
    assert!(!world.check_sphere(center, 0.29, 1));
    assert!(!sphere_overlaps_primitive(&shape, &transform, center, 0.29));
    assert_eq!(
        world.sphere_cast_all(center, 0.35, normal, 1.0, 1)[0].distance,
        0.0
    );
    assert!(
        world
            .sphere_cast(center, 0.35, scale(normal, -1.0), 1.0, 1)
            .is_none()
    );
}

#[test]
#[ignore = "requires the exact admitted PB2 colliders.json"]
fn admitted_pb2_sheared_box_overlap_matches_sweep() {
    let fixture =
        std::env::var_os("SLRUSTED_STATIC_PB2_COLLIDERS").expect("point at PB2 colliders.json");
    let file = ColliderFile::load(std::path::Path::new(&fixture)).unwrap();
    let prefab = "room:sharedassets2.assets:407434";
    let path = "EZ_GateA/Keycard Pryable GateDoor (3)/ItemCollider/ItemCollider (2)";
    let collider = file.prefabs[prefab]
        .iter()
        .find(|c| c.path == path)
        .expect("PB2 authored box");
    let game_object = Affine::from_rows(&collider.matrix);
    let ShapeData::Box { center, size } = collider.shape else {
        panic!("PB2 authored box")
    };
    let transform = box_transform(&game_object, center, size);
    let inv = transform.inverse().unwrap();
    let face = transform.point([0.5, 0.0, 0.0]);
    let normal = normalized(Affine::normal_from_inverse(&inv, [1.0, 0.0, 0.0]));
    let center = add(face, scale(normal, 0.30));
    let local_clamp = transform.point(inv.point(center).map(|v| v.clamp(-0.5, 0.5)));
    let true_distance = length(sub(center, face));
    let old_distance = length(sub(center, local_clamp));
    assert!(old_distance - true_distance > 0.001);
    let radius = (true_distance + old_distance) * 0.5;
    let mut builder = WorldBuilder::new(&file);
    assert!(
        builder
            .add_prefab_with_panels_filtered(
                prefab,
                [0.0; 3],
                [0.0, 0.0, 0.0, 1.0],
                0,
                |_| 0,
                |_| (vec![], [0.0; 3]),
                |c| c.path == path,
            )
            .unwrap()
    );
    let world = builder.build();
    let layers = 1u32 << collider.layer;
    assert!(sphere_overlaps_primitive(
        &collider.shape,
        &game_object,
        center,
        radius
    ));
    assert_eq!(world.overlap_sphere(center, radius, layers).len(), 1);
    assert!(world.check_sphere(center, radius, layers));
    assert_eq!(
        world.sphere_cast_all(center, radius, normal, 1.0, layers)[0].distance,
        0.0
    );
}
