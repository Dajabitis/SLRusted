//! Ordinary scene parity: native connector decoration is destroyed on an authored
//! room ClutterBlocker intersection, not merely because the player walks near it.
use serde_json::{Value, json};
use sl_game::collision::build_collisions;
use sl_game::geometry::{add, rotate};
use sl_mapgen::{Facility, MapGenData, MapGenerator, SpawnedConnector, SpawnedRoom};
use sl_physics::PhysicsWorld;
use sl_physics::data::ColliderFile;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

type Vec3 = [f32; 3];
const IDENTITY: [f32; 4] = [0., 0., 0., 1.];

fn room() -> SpawnedRoom {
    SpawnedRoom {
        room: "fixture".into(),
        prefab: "room".into(),
        name: 0,
        shape: 0,
        zone: 2,
        position: [0.; 3],
        rotation: IDENTITY,
        world_bounds: None,
        cullable: false,
        not_aligned_with_grid: true,
        additional_preculling_points: Vec::new(),
        duplicate_id: 0,
        coords: None,
        identities: Vec::new(),
    }
}
fn connector(position: Vec3) -> SpawnedConnector {
    SpawnedConnector {
        connector_type: 8,
        prefab: "decor".into(),
        asset_id: None,
        position,
        rotation: IDENTITY,
        nametag: None,
        spawnpoint: "fixture".into(),
        unseeded_candidates: None,
        has_culling_connection: false,
        is_door: false,
    }
}
fn fixture() -> Value {
    let row = |path, center| {
        json!({"layer":0,"matrix":[1,0,0,0,0,1,0,0,0,0,1,0],
        "identity":null,"path":path,"shape":"box","center":center,"size":[0.5,0.5,0.5]})
    };
    json!({"layers":["Default"],"collision_matrix":[1],"meshes":[],"terrains":[],
        "prefabs":{"room:fixture":[row("room wall",[0.,0.,5.])],
          "connector:decor":[row("same label",[0.,0.,0.]),row("same label",[4.,0.,0.]),row("unrelated",[8.,0.,0.])]},
        "clutter_conflicts":{"room_blockers":{"room:fixture":[{"source":"blocker","center":[0.,0.,0.],"size_vector":[1.,1.,1.]}]},
          "connector_targets":{"connector:decor":[{"source":"A","center":[0.,0.,0.],"size_vector":[1.,1.,1.],"collider_indices":[0],"row_bindings":[{"index":0,"path":"same label","matrix":[1,0,0,0,0,1,0,0,0,0,1,0],"identity_source":null}]},
            {"source":"B","center":[4.,0.,0.],"size_vector":[1.,1.,1.],"collider_indices":[1],"row_bindings":[{"index":1,"path":"same label","matrix":[1,0,0,0,0,1,0,0,0,0,1,0],"identity_source":null}]}]}}})
}
#[test]
fn ordinary_clutter_conflict_removes_only_the_exact_target_at_conflicting_placement() {
    let data: ColliderFile = serde_json::from_value(fixture()).unwrap();
    let facility = Facility {
        rooms: vec![room()],
        connectors: vec![connector([0.; 3]), connector([20., 0., 0.])],
        ..Default::default()
    };
    let (world, missing) =
        build_collisions(&data, &facility, &HashMap::new(), Default::default()).unwrap();
    assert!(missing.is_empty(), "{missing:?}");
    let mut same: Vec<_> = world
        .instances()
        .iter()
        .filter(|i| i.path == "same label")
        .map(|i| i.transform.point([0.; 3])[0])
        .collect();
    same.sort_by(f32::total_cmp);
    // Same-name sibling and nonconflicting copy must remain, as must unrelated geometry.
    assert_eq!(same, vec![4., 20., 24.]);
    assert_eq!(
        world
            .instances()
            .iter()
            .filter(|i| i.path == "unrelated")
            .count(),
        2
    );
    assert_eq!(
        world
            .instances()
            .iter()
            .filter(|i| i.path == "room wall")
            .count(),
        1
    );
}

#[test]
fn clutter_binding_mismatch_does_not_remove_other_geometry() {
    let mut doc = fixture();
    doc["clutter_conflicts"]["connector_targets"]["connector:decor"][0]["row_bindings"][0]["path"] =
        json!("other label");
    let data: ColliderFile = serde_json::from_value(doc).unwrap();
    let facility = Facility {
        rooms: vec![room()],
        connectors: vec![connector([0.; 3])],
        ..Default::default()
    };
    let (world, missing) =
        build_collisions(&data, &facility, &HashMap::new(), Default::default()).unwrap();
    assert!(missing.is_empty());
    assert_eq!(world.instances().len(), 4);
}

#[test]
fn clutter_metadata_never_omits_nonordinary_collider() {
    let mut doc = fixture();
    doc["prefabs"]["connector:decor"][0]["trigger"] = json!(true);
    let data: ColliderFile = serde_json::from_value(doc).unwrap();
    let facility = Facility {
        rooms: vec![room()],
        connectors: vec![connector([0.; 3])],
        ..Default::default()
    };
    let (world, missing) =
        build_collisions(&data, &facility, &HashMap::new(), Default::default()).unwrap();
    assert!(missing.is_empty());
    assert_eq!(world.instances().len(), 4);
    assert!(
        world
            .instances()
            .iter()
            .any(|i| i.path == "same label" && i.trigger)
    );
}
fn counts(world: &PhysicsWorld) -> BTreeMap<String, usize> {
    let mut count = BTreeMap::new();
    for i in world.instances() {
        *count.entry(i.path.clone()).or_default() += 1;
    }
    count
}
fn world_bounds(row: &Value, pos: Vec3, rotation: [f32; 4]) -> (Vec3, Vec3) {
    let center: Vec3 = serde_json::from_value(row["center"].clone()).unwrap();
    let signed_size: Vec3 = serde_json::from_value(row["size_vector"].clone()).unwrap();
    (
        add(pos, rotate(rotation, center)),
        rotate(rotation, signed_size).map(|x| x.abs() * 0.5),
    )
}
fn intersects(a: (Vec3, Vec3), b: (Vec3, Vec3)) -> bool {
    (0..3).all(|i| (a.0[i] - b.0[i]).abs() <= a.1[i] + b.1[i])
}
#[test]
#[ignore = "requires admitted PB2 mapgen and exact clutter metadata overlay"]
fn pb2_generated_connector_clutter_matches_authored_room_blockers() {
    let root = PathBuf::from(std::env::var_os("SLRUSTED_TEST_DATA").expect("PB2 data root"));
    let overlay =
        PathBuf::from(std::env::var_os("SLRUSTED_CLUTTER_COLLIDERS").expect("exact overlay"));
    let map = MapGenData::load(root.join("world/mapgen.json")).unwrap();
    let generator = MapGenerator::new(&map).unwrap();
    let base = ColliderFile::load(&root.join("world/colliders.json")).unwrap();
    let raw: Value = serde_json::from_reader(std::io::BufReader::new(
        std::fs::File::open(&overlay).unwrap(),
    ))
    .unwrap();
    let meta = &raw["clutter_conflicts"];
    assert!(
        meta["room_blockers"]
            .as_object()
            .is_some_and(|o| !o.is_empty())
    );
    assert!(
        meta["connector_targets"]
            .as_object()
            .is_some_and(|o| !o.is_empty())
    );
    // Compare the rendered static collision world, not the independent rigidbody solver.
    let mut base = base;
    base.dynamics = None;
    let mut data: ColliderFile = serde_json::from_value(raw.clone()).unwrap();
    data.dynamics = None;
    let mut matches = 0;
    let mut total_removed = 0;
    let mut preserved = 0;
    for seed in [12345, 424242, 20261230, 1, 42] {
        let facility = generator.generate(seed);
        let mut blockers = Vec::new();
        for room in &facility.rooms {
            let key = format!("room:{}", room.room);
            if let Some(rows) = meta["room_blockers"][&key].as_array() {
                for b in rows {
                    blockers.push((
                        room.prefab.as_str(),
                        world_bounds(b, room.position, room.rotation),
                    ));
                }
            }
        }
        let mut expected = BTreeMap::new();
        for connector in &facility.connectors {
            let key = format!("connector:{}", connector.prefab);
            if let Some(targets) = meta["connector_targets"][&key].as_array() {
                for target in targets {
                    let bounds = world_bounds(target, connector.position, connector.rotation);
                    if blockers.iter().any(|(_, b)| intersects(*b, bounds)) {
                        if connector.prefab == "Simple Boxes Open Connector"
                            && blockers
                                .iter()
                                .any(|(room, b)| *room == "HCZ_953" && intersects(*b, bounds))
                        {
                            matches += 1;
                        }
                        for i in target["collider_indices"].as_array().unwrap() {
                            let row = &base.prefabs[&key][i.as_u64().unwrap() as usize];
                            *expected.entry(row.path.clone()).or_insert(0usize) += 1;
                            total_removed += 1;
                        }
                    } else {
                        preserved += target["collider_indices"].as_array().unwrap().len();
                    }
                }
            }
        }
        let (original, missing) =
            build_collisions(&base, &facility, &HashMap::new(), Default::default()).unwrap();
        let (fixed, missing_fixed) =
            build_collisions(&data, &facility, &HashMap::new(), Default::default()).unwrap();
        assert_eq!(missing, missing_fixed);
        let old = counts(&original);
        let new = counts(&fixed);
        let delta: BTreeMap<_, _> = old
            .iter()
            .filter_map(|(p, n)| {
                let retained = new.get(p).copied().unwrap_or(0);
                assert!(retained <= *n, "unexpected extra collider {p}");
                (*n > retained).then(|| (p.clone(), n - retained))
            })
            .collect();
        assert!(new.keys().all(|p| old.contains_key(p)));
        eprintln!(
            "seed={seed} expected omitted={} actual omitted={}",
            expected.values().sum::<usize>(),
            delta.values().sum::<usize>()
        );
        assert_eq!(delta, expected, "seed {seed}");
    }
    assert!(
        total_removed > 0 && preserved > 0,
        "fixture must cover both conflict and nonconflict"
    );
    eprintln!(
        "generated omitted={total_removed} retained={preserved} HCZ953/box conflicts={matches}"
    );
}
