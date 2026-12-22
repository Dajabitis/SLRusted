//! The collision world of a generated facility: floors under the spawnpoints, walls around them,
//! door panels that open, and SCP-173 finding teleport destinations. Needs the extracted data
//! (skipped otherwise).

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sha2::{Digest, Sha256};
use sl_game::collision::build_collisions;
use sl_game::map::map_objects;
use sl_game::roles::role;
use sl_game::scp173::{Collisions, Scp173, Scp173Params};
use sl_game::spawnpoints::{HumanRoleData, RoleSpawnpoints};
use sl_mapgen::{MapGenData, MapGenerator};
use sl_physics::data::{ColliderFile, ShapeData, WorldBuilder};
use sl_physics::math::Affine;
use sl_physics::{Filter, Shape};

#[test]
fn facility_collisions() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let paths = [
        root.join("schema/schema.json"),
        root.join("world/identities.json"),
        root.join("world/mapgen.json"),
        root.join("world/roles.json"),
        root.join("world/colliders.json"),
    ];
    if paths.iter().any(|p| !p.exists()) {
        eprintln!("skipped: extracted data missing");
        return;
    }
    let schema = Arc::new(sl_proto::Schema::load(&paths[0]).unwrap());
    let templates = sl_proto::Templates::load(&schema, &paths[1]).unwrap();
    let facility = MapGenerator::new(&MapGenData::load(&paths[2]).unwrap())
        .unwrap()
        .generate(12345);
    let roles: Vec<HumanRoleData> =
        serde_json::from_str(&std::fs::read_to_string(&paths[3]).unwrap()).unwrap();
    let (objects, _) = map_objects(&facility, &templates);
    // Net ids as the server would hand them out, in spawn order.
    let owners: HashMap<(usize, String), u32> = objects
        .iter()
        .enumerate()
        .map(|(i, o)| ((o.instance, o.path.clone()), 100 + i as u32))
        .collect();
    let data = ColliderFile::load(&paths[4]).unwrap();
    let (mut world, missing) =
        build_collisions(&data, &facility, &owners, Default::default()).unwrap();
    assert!(missing.is_empty(), "{missing:?}");
    let default = world.layers().mask(&["Default"]);
    let solid = world.layers().mask(&["Default", "Door"]);

    let mut rng = rand::thread_rng();
    let mut spawnpoints = RoleSpawnpoints::new(&roles, &facility, &mut rng);
    let mut samples = Vec::new();
    for r in [
        role::CLASS_D,
        role::SCIENTIST,
        role::FACILITY_GUARD,
        0,
        3,
        9,
    ] {
        for _ in 0..10 {
            if let Some((p, _)) = spawnpoints.get(r as i32, &mut rng) {
                samples.push(p);
            }
        }
    }
    assert!(samples.len() >= 40);
    let mut floors = 0;
    let mut enclosed = 0;
    for &p in &samples {
        let start = [p[0], p[1] + 1.0, p[2]];
        if let Some(h) = world.raycast(start, [0.0, -1.0, 0.0], 4.0, default) {
            floors += 1;
            assert!(h.normal[1] > 0.5, "floor normal {h:?}");
        }
        let walls = (0..8)
            .filter(|k| {
                let a = *k as f32 * std::f32::consts::FRAC_PI_4;
                world
                    .raycast(start, [a.sin(), 0.0, a.cos()], 80.0, solid)
                    .is_some()
            })
            .count();
        if walls >= 6 {
            enclosed += 1;
        }
    }
    eprintln!("floors {floors}, enclosed {enclosed} of {}", samples.len());
    assert!(
        floors * 10 >= samples.len() * 9,
        "{floors}/{}",
        samples.len()
    );
    assert!(
        enclosed * 10 >= samples.len() * 8,
        "{enclosed}/{}",
        samples.len()
    );

    // Door panels: closing blocks, opening clears.
    let door = world
        .instances()
        .iter()
        .find(|i| i.group != 0)
        .map(|i| i.group)
        .expect("door panels");
    assert!(world.instances().iter().filter(|i| i.group != 0).count() > 100);
    world.set_group_enabled(door, false);
    assert!(world.instances().iter().any(|i| i.group == door));
    world.set_group_enabled(door, true);

    // SCP-173 looking ahead from its own spawnpoints finds somewhere to land.
    let params = Scp173Params::from_roles(&roles).unwrap();
    let c = Collisions::new(&world);
    let mut landed = 0;
    let mut tried = 0;
    for _ in 0..10 {
        let Some((p, _)) = spawnpoints.get(0, &mut rng) else {
            continue;
        };
        let camera = [p[0], p[1] + 0.628 + 0.9, p[2]];
        for k in 0..8 {
            let a = k as f32 * std::f32::consts::FRAC_PI_4;
            tried += 1;
            if let Some(g) =
                Scp173::check_teleport_position(&params, c, camera, [a.sin(), -0.2, a.cos()], 8.0)
            {
                landed += 1;
                assert!((g[1] - p[1]).abs() < 3.0, "landed at {g:?} from {p:?}");
            }
        }
    }
    eprintln!("teleports {landed}/{tried}");
    // Query cost: line of sight checks between spawnpoints.
    let started = std::time::Instant::now();
    let mut blocked = 0;
    let n = 20_000;
    for i in 0..n {
        let a = samples[i % samples.len()];
        let b = samples[(i * 7 + 3) % samples.len()];
        if world.linecast([a[0], a[1] + 1.5, a[2]], [b[0], b[1] + 1.5, b[2]], solid) {
            blocked += 1;
        }
    }
    eprintln!(
        "{n} linecasts in {:?} ({blocked} blocked)",
        started.elapsed()
    );
    assert!(landed * 4 >= tried, "{landed}/{tried}");
}

fn fixture_root() -> PathBuf {
    PathBuf::from(
        std::env::var_os("SLRUSTED_PB2_GEOMETRY_ROOT")
            .expect("explicit pinned PB2 geometry fixture root required"),
    )
}

fn require_sha(path: &Path, expected: &str) {
    let mut file = std::fs::File::open(path).expect("PB2 fixture must exist");
    let mut digest = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let count = file.read(&mut buffer).expect("read PB2 fixture");
        if count == 0 {
            break;
        }
        digest.update(&buffer[..count]);
    }
    assert_eq!(
        format!("{:x}", digest.finalize()),
        expected,
        "{}",
        path.display()
    );
}

const HCZ: &str = "sharedassets2.assets:391005";
const SURFACE: &str = "sharedassets2.assets:391249";
const SURFACE_EXIT: &str = "sharedassets2.assets:415238";
const NEW_OBJECTS: [&str; 2] = ["sharedassets2.assets:410960", "sharedassets2.assets:425351"];

#[test]
#[ignore = "requires exact pinned PB2 fixture; run explicitly"]
fn pb2_actual_layout_and_added_static_boxes() {
    let root = fixture_root();
    let mapgen_path = root.join("mapgen.json");
    let collider_path = root.join("colliders.json");
    require_sha(
        &mapgen_path,
        "9e3eb76017b6a8eceaf08c33faee5523618d06abf0305d309f36b7723b07a39c",
    );
    require_sha(
        &collider_path,
        "eec0c81657dafe40b1b9aad9f2ca93badf0f2894a26bb1190f6c62d13862ab8a",
    );
    let data = MapGenData::load(&mapgen_path).expect("PB2 mapgen");
    let physics = ColliderFile::load(&collider_path).expect("PB2 colliders");
    let room = data.room(HCZ);
    assert_eq!(
        (room.prefab.as_str(), room.name, room.zone, room.shape),
        ("HCZ_953", 45, 2, 3)
    );
    assert_eq!((room.min_amount, room.max_amount), (1, 1));
    assert_eq!(room.lockers.len(), 5);
    let generator = MapGenerator::new(&data).expect("PB2 map generator");
    let facilities = [generator.generate(424242), generator.generate(12345)];
    for facility in &facilities {
        let rooms: Vec<_> = facility.rooms.iter().filter(|r| r.room == HCZ).collect();
        assert_eq!(rooms.len(), 1, "seed {}", facility.seed);
        for source in NEW_OBJECTS {
            let identities: Vec<_> = rooms[0]
                .identities
                .iter()
                .filter(|i| i.source_key.as_deref() == Some(source))
                .collect();
            assert_eq!(
                identities.len(),
                1,
                "seed {}: source {source}",
                facility.seed
            );
            assert!(identities[0].active);
        }
        assert_eq!(
            facility.rooms.iter().filter(|r| r.room == SURFACE).count(),
            1
        );
    }
    let mut cohort = Vec::new();
    for (room, source) in [
        (SURFACE, SURFACE_EXIT),
        (HCZ, NEW_OBJECTS[0]),
        (HCZ, NEW_OBJECTS[1]),
    ] {
        let identities: Vec<_> = data
            .room(room)
            .identities
            .iter()
            .filter(|i| i.source_key.as_deref() == Some(source))
            .collect();
        assert_eq!(identities.len(), 1);
        let key = format!("room:{room}");
        let shapes: Vec<_> = physics.prefabs[&key]
            .iter()
            .filter(|c| {
                c.identity_source.as_deref() == Some(source)
                    && (room != SURFACE
                        || (c.path.ends_with("/Atlas_BinWheelie/Collider")
                            || c.path.ends_with("/Atlas_BinWheelie (1)/Collider")))
            })
            .collect();
        assert_eq!(shapes.len(), if room == SURFACE { 2 } else { 1 });
        let spawned = facilities[0]
            .rooms
            .iter()
            .find(|r| r.room == room)
            .expect("placed room");
        for c in shapes {
            assert_eq!(c.identity.as_deref(), Some(identities[0].path.as_str()));
            assert_eq!(c.layer, if room == SURFACE { 0 } else { 14 });
            cohort.push((key.clone(), c, spawned));
        }
    }
    assert_eq!(cohort.len(), 4);
    assert!(
        cohort
            .iter()
            .any(|(_, _, room)| room.position != [0.0; 3] || room.rotation != [0.0, 0.0, 0.0, 1.0])
    );
    // One exact native row at a time at the generated pose; no stock templates or unrelated shapes.
    for (key, c, room) in cohort {
        let ShapeData::Box { center, size } = &c.shape else {
            panic!("expected authored box");
        };
        assert!(!c.trigger && c.layer < 32);
        assert!(size.iter().all(|v| v.is_finite() && *v > 0.0));
        let transform =
            Affine::from_pose(room.position, room.rotation).then(&Affine::from_rows(&c.matrix));
        let midpoint = transform.point(*center);
        // Transformed positive X face plus 1m outward; builder applies room pose once.
        let face = transform.point([center[0] + size[0] * 0.5, center[1], center[2]]);
        let delta: [f32; 3] = std::array::from_fn(|i| face[i] - midpoint[i]);
        let norm = delta.iter().map(|x| x * x).sum::<f32>().sqrt();
        assert!(norm.is_finite() && norm > 1e-5);
        let outward = delta.map(|v| v / norm);
        let origin = std::array::from_fn(|i| face[i] + outward[i]);
        let inward = outward.map(|v| -v);
        let mut builder = WorldBuilder::new(&physics);
        assert!(
            builder
                .add_prefab_with_panels_filtered(
                    &key,
                    room.position,
                    room.rotation,
                    77,
                    |_| 0,
                    |_| (Vec::new(), [0.0; 3]),
                    |candidate| std::ptr::eq(candidate, c)
                )
                .unwrap()
        );
        let world = builder.build();
        assert_eq!(world.instances().len(), 1);
        let shape = &world.instances()[0];
        assert!(matches!(shape.shape, Shape::Box));
        assert_eq!(
            (&shape.path, shape.layer, shape.owner, shape.trigger),
            (&c.path, c.layer, 77, false)
        );
        let filter = Filter::solid(1_u32 << c.layer);
        let hit = world
            .raycast(origin, inward, 1.5, filter)
            .expect("positive face hit");
        assert_eq!(hit.owner, 77);
        assert!((hit.distance - 1.0).abs() <= 2e-3, "{} {:?}", c.path, hit);
        assert!(world.raycast(origin, outward, 1.5, filter).is_none());
        assert!(
            world
                .raycast(origin, inward, 1.5, Filter::solid(0))
                .is_none()
        );
        assert_eq!(world.overlap_sphere(midpoint, 0.001, filter).len(), 1);
        assert!(world.overlap_sphere(origin, 0.001, filter).is_empty());
    }
}
