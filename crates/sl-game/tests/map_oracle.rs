//! The facility's networked objects against the official server for the oracle's seed
//! (`data/oracle-spawns`): which objects exist, their asset ids and positions, and the initial
//! state of every component. Strict runs require the paired map and spawn capture.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use mirror_proto::NetworkWriter;
use mirror_proto::component::serialize_component;
use sl_game::map::map_objects;
use sl_mapgen::{MapGenData, MapGenerator};
use sl_proto::{Schema, Templates};

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02X}")).collect()
}

fn dist(a: [f32; 3], b: [f64; 3]) -> f64 {
    (0..3)
        .map(|i| (a[i] as f64 - b[i]).powi(2))
        .sum::<f64>()
        .sqrt()
}

/// The spawn message's local position, rotation and scale.
type SpawnTransform = (Vec<f64>, Vec<f64>, Vec<f64>);

#[test]
fn map_objects_match_the_official_server() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let spawns = root.join("oracle-spawns/spawns.json");
    // The oracle dumps one map per run: map_<seed>.json.
    let map = std::fs::read_dir(root.join("oracle-spawns"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("map_"))
        })
        .unwrap_or_default();
    if !spawns.exists() || !map.exists() || !root.join("world/mapgen.json").exists() {
        assert_ne!(
            std::env::var("SLRUSTED_STRICT_FIXTURES").as_deref(),
            Ok("1"),
            "strict map comparison requires mapgen.json and paired oracle-spawns data"
        );
        eprintln!("skipped: oracle spawns or extracted data missing");
        return;
    }
    let schema = Arc::new(Schema::load(&root.join("schema/schema.json")).unwrap());
    let templates = Templates::load(&schema, &root.join("world/identities.json")).unwrap();
    let data = MapGenData::load(root.join("world/mapgen.json")).unwrap();
    let seed: i32 = map.file_stem().unwrap().to_string_lossy()["map_".len()..]
        .parse()
        .unwrap();
    let facility = MapGenerator::new(&data).unwrap().generate(seed);
    let (mut objects, missing) = map_objects(&facility, &templates);
    sl_game::map::apply_spawn_state(&schema, &mut objects, &mut 0).unwrap();
    assert!(
        missing.is_empty(),
        "objects without a template: {missing:?}"
    );

    let oracle_map: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&map).unwrap()).unwrap();
    let oracle_spawns: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&spawns).unwrap()).unwrap();
    assert_eq!(oracle_map["seed"].as_i64(), Some(i64::from(seed)));
    let version = oracle_map["game_version"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .expect("map capture must identify its Dedicated build");
    assert_eq!(oracle_spawns["game_version"].as_str(), Some(version));
    // net id → (asset id, world position, components)
    let positions: BTreeMap<u64, (u64, [f64; 3])> = oracle_map["identities"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| {
            let p: Vec<f64> = i["position"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_f64().unwrap())
                .collect();
            (
                i["net_id"].as_u64().unwrap(),
                (i["asset_id"].as_u64().unwrap(), [p[0], p[1], p[2]]),
            )
        })
        .collect();
    let locals: BTreeMap<u64, SpawnTransform> = oracle_spawns["spawned"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| {
            let v = |k: &str| {
                o[k].as_array()
                    .unwrap()
                    .iter()
                    .map(|x| x.as_f64().unwrap())
                    .collect::<Vec<_>>()
            };
            (
                o["net_id"].as_u64().unwrap(),
                (v("local_position"), v("local_rotation"), v("local_scale")),
            )
        })
        .collect();
    let mut wrong_transforms = Vec::new();
    let mut wrong_scales = Vec::new();
    let components: BTreeMap<u64, &Vec<serde_json::Value>> = oracle_spawns["spawned"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| {
            (
                o["net_id"].as_u64().unwrap(),
                o["behaviours"].as_array().unwrap(),
            )
        })
        .collect();

    let mut unmatched = Vec::new();
    let mut used = std::collections::HashSet::new();
    let mut differing: BTreeMap<String, (usize, String, String)> = BTreeMap::new();
    let mut matched_components = 0;
    for o in &objects {
        let found = positions
            .iter()
            .filter(|(id, (asset, p))| {
                !used.contains(*id)
                    && *asset == o.object.asset_id as u64
                    && dist(o.world_position, *p) < 0.05
            })
            .map(|(id, _)| *id)
            .next();
        let Some(net_id) = found else {
            unmatched.push(o.source.clone());
            continue;
        };
        used.insert(net_id);
        // The spawn message's local transform.
        let (lp, lr, ls) = &locals[&net_id];
        let pos_ok = (0..3).all(|i| (o.object.position[i] as f64 - lp[i]).abs() < 2e-3);
        let dot: f64 = (0..4).map(|i| o.object.rotation[i] as f64 * lr[i]).sum();
        if !pos_ok || dot.abs() < 0.9999 {
            wrong_transforms.push(format!(
                "{} ours {:?} {:?} theirs {lp:?} {lr:?}",
                o.source, o.object.position, o.object.rotation
            ));
        }
        // StaticBaker reparents extracted objects to a scale-1 root: their spawn localScale is the
        // accumulated (lossy) scale, not their own prefab scale.
        let scale_ok = (0..3).all(|i| (o.object.scale[i] as f64 - ls[i]).abs() < 2e-3);
        if !scale_ok {
            wrong_scales.push(format!(
                "{} ours {:?} theirs {ls:?}",
                o.source, o.object.scale
            ));
        }
        let theirs = components[&net_id];
        assert_eq!(o.object.components.len(), theirs.len(), "{}", o.source);
        if std::env::var("MAP_ORACLE_TRACE").is_ok() {
            let ids: Vec<String> = theirs
                .iter()
                .map(|t| t["initial"].as_str().unwrap().to_owned())
                .collect();
            let ours: Vec<String> = o
                .object
                .components
                .iter()
                .map(|c| {
                    let mut w = NetworkWriter::new();
                    serialize_component(&**c, &mut w, true);
                    hex(w.as_bytes())
                })
                .collect();
            eprintln!("TRACE {net_id} {} {:?} {:?}", o.source, ids, ours);
        }
        for (c, t) in o.object.components.iter().zip(theirs.iter()) {
            let mut w = NetworkWriter::new();
            serialize_component(&**c, &mut w, true);
            let script = t["script"].as_str().unwrap().to_owned();
            if hex(w.as_bytes()) == t["initial"].as_str().unwrap() {
                matched_components += 1;
            } else {
                let e = differing.entry(script).or_insert((
                    0,
                    hex(w.as_bytes()),
                    t["initial"].as_str().unwrap().to_owned(),
                ));
                e.0 += 1;
            }
        }
    }
    eprintln!(
        "{} map objects, {} matched, {} components identical",
        objects.len(),
        used.len(),
        matched_components
    );
    for (script, (n, ours, theirs)) in &differing {
        eprintln!(
            "{n:>4} x {script}\n       ours   {}\n       theirs {}",
            &ours[..ours.len().min(120)],
            &theirs[..theirs.len().min(120)]
        );
    }
    assert!(
        unmatched.is_empty(),
        "objects the official server does not have: {unmatched:?}"
    );
    assert!(
        wrong_transforms.is_empty(),
        "{} spawn transforms differ: {:#?}",
        wrong_transforms.len(),
        &wrong_transforms[..wrong_transforms.len().min(8)]
    );
    assert!(
        wrong_scales.is_empty(),
        "{} spawn scales differ: {:#?}",
        wrong_scales.len(),
        &wrong_scales[..wrong_scales.len().min(8)]
    );
    // Not ported yet: the doors opened by elevator chambers and airlocks, and the SCP-079
    // containment gates. Structure positions may differ in the last bit of a float (Unity composes
    // the transform with its own matrix math). WallableSmallNodeRoomConnector bitmasks are detected
    // at runtime against the collision world (see the connector_walls test), not at spawn.
    let known: Vec<&str> = differing.keys().map(String::as_str).collect();
    for script in &known {
        assert!(
            [
                "MapGeneration.RoomConnectors.WallableSmallNodeRoomConnector",
                "Interactables.Interobjects.ElevatorDoor",
                "Interactables.Interobjects.BreakableDoor",
                "Interactables.Interobjects.PryableDoor",
                "MapGeneration.Distributors.StructurePositionSync",
            ]
            .contains(script),
            "unexpected difference in {script}"
        );
    }
}
