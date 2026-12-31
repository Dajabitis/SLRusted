//! Strict local PB2 fixture: generated Surface window registration and ordinary geometry queries.
//! No player, attack, network transport, or fixture substitution.

use base64::{Engine as _, engine::general_purpose::STANDARD};
use sl_game::collision::{Extras, SourceOwners, build_collisions};
use sl_game::doors::Doors;
use sl_game::geometry::{add, rotate};
use sl_game::map::{apply_spawn_state, pb2_map_objects};
use sl_game::windows::BreakableWindows;
use sl_mapgen::{MapGenData, MapGenerator};
use sl_net::{MirrorServer, ServerConfig, world::World};
use sl_physics::data::{ColliderFile, MeshData, ShapeData};
use sl_proto::{Schema, Templates};
use std::{collections::HashMap, path::PathBuf, sync::Arc};

// The two exports describe the same GameObject in room-local coordinates. Compute the
// expected transform independently of WorldBuilder's collider construction.
fn authored_point(matrix: &[f32; 12], p: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| {
        let row = &matrix[4 * i..4 * i + 4];
        row[0] * p[0] + row[1] * p[1] + row[2] * p[2] + row[3]
    })
}

fn assert_near(actual: [f32; 3], expected: [f32; 3], tolerance: f32, label: &str) {
    assert!(
        actual
            .iter()
            .zip(expected)
            .all(|(a, b)| (a - b).abs() <= tolerance),
        "{label}: transform mismatch"
    );
}
// An interior sample of an authored triangle, not the mesh's potentially hollow AABB centre.
fn mesh_sample(mesh: &MeshData) -> [f32; 3] {
    let vertices = STANDARD.decode(&mesh.vertices).unwrap();
    let indices = STANDARD.decode(&mesh.indices).unwrap();
    let read = |vertex: usize| -> [f32; 3] {
        std::array::from_fn(|axis| {
            let start = 12 * vertex + 4 * axis;
            f32::from_le_bytes(vertices[start..start + 4].try_into().unwrap())
        })
    };
    for triangle in indices.chunks_exact(12) {
        let [a, b, c]: [[f32; 3]; 3] = std::array::from_fn(|i| {
            read(u32::from_le_bytes(triangle[4 * i..4 * i + 4].try_into().unwrap()) as usize)
        });
        let u: [f32; 3] = std::array::from_fn(|i| b[i] - a[i]);
        let v: [f32; 3] = std::array::from_fn(|i| c[i] - a[i]);
        let cross = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        if cross.iter().map(|x| x * x).sum::<f32>() > 1e-8 {
            return std::array::from_fn(|i| (a[i] + b[i] + c[i]) / 3.0);
        }
    }
    panic!("authored glass mesh has no non-degenerate face");
}

#[test]
#[ignore = "requires admitted private PB2 data; run explicitly with SLRUSTED_TEST_DATA"]
fn pb2_actual_surface_panes_have_distinct_registered_groups_and_geometry() {
    let root =
        PathBuf::from(std::env::var_os("SLRUSTED_TEST_DATA").expect("exact PB2 data required"));
    let schema = Arc::new(Schema::load(&root.join("schema/schema.json")).unwrap());
    assert_eq!(schema.game_version.as_deref(), Some("15.0.0"));
    let templates = Templates::load(&schema, &root.join("world/identities.json")).unwrap();
    let data = ColliderFile::load(&root.join("world/colliders.json")).unwrap();
    let facility = MapGenerator::new(&MapGenData::load(&root.join("world/mapgen.json")).unwrap())
        .unwrap()
        .generate(12345);
    let (surface_idx, surface) = facility
        .rooms
        .iter()
        .enumerate()
        .find(|(_, room)| room.prefab == "SurfaceZone_ArtPass")
        .expect("authored PB2 non-holiday Surface");
    assert_eq!(surface.room, "sharedassets2.assets:391249");
    let glass = data.layers.iter().position(|l| l == "Glass").unwrap() as u8;
    let rows = &data.prefabs[&format!("room:{}", surface.room)];
    let (mut map, missing) = pb2_map_objects(&facility, &templates);
    assert!(
        !missing
            .iter()
            .any(|m| m.starts_with("SurfaceZone_ArtPass /")),
        "{missing:?}"
    );
    apply_spawn_state(&schema, &mut map, &mut 0).unwrap();
    let mut server = MirrorServer::new(ServerConfig::default());
    let mut world = World::new();
    let mut owners = HashMap::new();
    let mut duplicates = sl_game::collision::DuplicateOwners::new();
    let mut source_owners = SourceOwners::new();
    let mut doors = Doors::new(schema.clone());
    let mut windows = BreakableWindows::default();
    for o in map {
        let id = world.spawn(&mut server, o.object, None, 0.0);
        owners.insert((o.instance, o.path.clone()), id);
        duplicates
            .entry((o.instance, o.path.clone()))
            .or_default()
            .push((id, o.world_position));
        if let Some(source) = o.source_key {
            source_owners.insert((o.instance, source), id);
        }
        doors.add(id, &o.template, o.world_position, o.world_rotation);
        doors.set_object_path(id, o.path);
        windows.add_from_template(id, &o.template, o.world_position, o.world_rotation);
    }
    doors.initialize_airlocks(&mut world, &owners);
    let panels = doors.panel_motions();
    let (mut physics, _) = build_collisions(
        &data,
        &facility,
        &owners,
        Extras {
            source_owners: Some(&source_owners),
            duplicate_owners: Some(&duplicates),
            door_panels: Some(&panels),
            ..Extras::default()
        },
    )
    .unwrap();
    windows.sync_physics(&mut physics);
    let mut counts = [0usize; 3]; // registered mesh, registered box, other glass
    let mut distinct = std::collections::HashSet::new();
    let mut probes = Vec::new();
    for row in rows.iter().filter(|c| c.layer == glass) {
        let expected = row
            .identity_source
            .as_ref()
            .and_then(|s| source_owners.get(&(surface_idx, s.clone())))
            .copied()
            .unwrap_or(0);
        let instances: Vec<_> = physics
            .instances()
            .iter()
            .filter(|i| i.owner == surface_idx as u32 + 1 && i.layer == glass && i.path == row.path)
            .collect();
        assert_eq!(instances.len(), 1, "{}", row.path);
        let instance = instances[0];
        assert_eq!(instance.group, expected, "{}", row.path);
        assert!(!instance.trigger);
        let authored_breakable = row
            .path
            .rsplit('/')
            .next()
            .unwrap()
            .starts_with("BreakableGlass");
        assert_eq!(
            windows.handles(expected),
            authored_breakable,
            "{}",
            row.path
        );
        if !authored_breakable {
            counts[2] += 1;
            continue;
        }
        assert!(distinct.insert(expected));
        let window = &windows.windows[&expected];
        assert_eq!(window.max_health, 20.0);
        assert!(!window.broken);
        // Identity, registered instance, and collider have the same authored transform.
        // For a box, the runtime affine describes its cube (including center and size);
        // for a mesh it describes the GameObject directly. Do not equate bounds center
        // with the stock BreakableGlass pivot, as those can differ substantially.
        let source = row.identity_source.as_ref().unwrap();
        let identity = surface
            .identities
            .iter()
            .find(|i| i.source_key.as_ref() == Some(source))
            .unwrap();
        assert!(identity.active);
        let world_point = |local| {
            add(
                surface.position,
                rotate(surface.rotation, authored_point(&row.matrix, local)),
            )
        };
        let origin = world_point([0.0; 3]);
        assert_near(window.position, origin, 0.001, &row.path);
        assert_near(identity.position, origin, 0.001, &row.path);
        for axis in 0..3 {
            let unit: [f32; 3] = std::array::from_fn(|i| if i == axis { 1.0 } else { 0.0 });
            // Compare the rotation with the matrix column before room translation. This
            // remains well conditioned for the Gate A 0.01-scale panes at Surface altitude.
            let column: [f32; 3] = std::array::from_fn(|i| row.matrix[4 * i + axis]);
            let len = column.iter().map(|x| x * x).sum::<f32>().sqrt();
            assert!(len > 0.0);
            let direction = rotate(surface.rotation, column.map(|x| x / len));
            assert_near(rotate(window.rotation, unit), direction, 0.0001, &row.path);
            assert_near(
                rotate(identity.rotation, unit),
                direction,
                0.0001,
                &row.path,
            );
            assert!((identity.scale[axis] - len).abs() <= 0.0001, "{}", row.path);
        }
        // Check the installed physics transform against the independently evaluated
        // authored matrix at four non-coplanar points, including the box center offset.
        for q in [
            [0.0; 3],
            [0.25, 0.0, 0.0],
            [0.0, 0.25, 0.0],
            [0.0, 0.0, 0.25],
        ] {
            let local = match &row.shape {
                ShapeData::Box { center, size } => {
                    std::array::from_fn(|i| center[i] + size[i] * q[i])
                }
                ShapeData::Mesh { .. } => q,
                _ => panic!("unexpected authored glass shape"),
            };
            assert_near(
                instance.transform.point(q),
                world_point(local),
                0.001,
                &row.path,
            );
        }
        let local = match &row.shape {
            ShapeData::Mesh { mesh, .. } => {
                counts[0] += 1;
                mesh_sample(&data.meshes[*mesh])
            }
            ShapeData::Box { .. } => {
                counts[1] += 1;
                [0.0; 3]
            }
            _ => panic!("unexpected authored glass shape"),
        };
        let sample = instance.transform.point(local);
        // Small shape-only query at an authored surface point. No line-of-sight or gameplay hit
        // geometry; verify the broad/narrow phase actually returns this exact source group.
        assert!(
            physics
                .overlap_sphere(sample, 0.05, 1u32 << glass)
                .iter()
                .any(|o| o.group == expected),
            "{}",
            row.path
        );
        probes.push((expected, sample));
    }
    assert_eq!(counts, [7, 9, 26]);
    assert_eq!(distinct.len(), 16);
    // Shared ordinary breakable-state lifecycle, not an item or player hit path.
    for (id, sample) in probes {
        let window = &windows.windows[&id];
        let component = window.component;
        let var = window.template.behaviours[component]
            .sync_var_index("_isBroken")
            .unwrap();
        assert_eq!(
            world.get(id).unwrap().components[component]
                .state()
                .sync_vars
                .get(var),
            &[0]
        );
        assert!(windows.apply_damage(
            id,
            window.max_health,
            false,
            &schema,
            &mut world,
            Some(&mut physics)
        ));
        assert!(windows.is_broken(id));
        assert_eq!(
            world.get(id).unwrap().components[component]
                .state()
                .sync_vars
                .get(var),
            &[1]
        );
        assert!(
            !physics
                .overlap_sphere(sample, 0.05, 1u32 << glass)
                .iter()
                .any(|o| o.group == id)
        );
    }
    eprintln!(
        "PB2 Surface: {} mesh + {} box pane groups/query/state transitions; {} other glass left unregistered",
        counts[0], counts[1], counts[2]
    );
}
