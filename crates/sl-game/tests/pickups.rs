use std::path::Path;

use mirror_proto::{NetworkReader, NetworkWriter, component::serialize_component};
use sl_game::pickups::instantiate_pickup;
use sl_mapgen::pickups::{PickupSource, SpawnedPickup};

#[test]
fn every_pickup_template_gets_item_info_and_world_pose() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    if [
        "world/items.json",
        "schema/schema.json",
        "world/identities.json",
    ]
    .iter()
    .any(|file| !root.join(file).exists())
    {
        return;
    }
    let schema = sl_proto::Schema::load(&root.join("schema/schema.json")).unwrap();
    let templates =
        sl_proto::Templates::load(&schema, &root.join("world/identities.json")).unwrap();
    let items: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("world/items.json")).unwrap())
            .unwrap();
    let mut count = 0;
    for item in items["items"].as_array().unwrap() {
        let Some(asset) = item["pickup"]["asset_id"].as_u64() else {
            continue;
        };
        let t = &templates.prefabs[&(asset as u32)];
        let pickup = SpawnedPickup {
            item_type: item["item_type"].as_i64().unwrap() as i32,
            position: [1.0, 2.0, 3.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            weight: Some(1.25),
            locked: true,
            source: PickupSource::Spawnpoint("test".into()),
            deferred: None,
        };
        for elevator in [false, true] {
            let mut waypoints = sl_game::waypoints::Waypoints::from_net_ids(vec![(1, [0.0; 3])]);
            if elevator {
                // A quarter turn around Y: pickup rotation must be relative to the cabin.
                let half = std::f32::consts::FRAC_1_SQRT_2;
                waypoints.set_movable(1, [0.0; 3], [0.0, half, 0.0, half], [0.0; 3], [20.0; 3]);
            }
            let object = instantiate_pickup(&schema, t, &pickup, 123, &waypoints).unwrap();
            assert_eq!(object.position, pickup.position);
            assert_eq!(object.rotation, pickup.rotation);
            let component = t
                .behaviours
                .iter()
                .position(|b| b.sync_var_index("Info").is_some())
                .unwrap();
            let index = t.behaviours[component].sync_var_index("Info").unwrap();
            let mut r =
                NetworkReader::new(object.components[component].state().sync_vars.get(index));
            assert_eq!(r.read_i8().unwrap(), pickup.item_type as i8);
            assert_eq!(r.read_u16().unwrap(), 123);
            assert_eq!(r.read_f32().unwrap(), 1.25);
            assert_eq!(r.read_u8().unwrap(), 1);
            assert_eq!(r.remaining(), 0);
            let state = object.components[component].state();
            let mut wire = NetworkWriter::new();
            serialize_component(&*object.components[component], &mut wire, true);
            let mut envelope = NetworkReader::new(wire.as_bytes());
            assert_eq!(
                usize::from(envelope.read_u8().unwrap()),
                (wire.len() - 1) & 255
            );
            let count = envelope.read_u32().unwrap() as usize;
            assert!(count > 0, "{} has empty physics sync data", t.object);
            let physics = (0..count)
                .map(|_| envelope.read_u8().unwrap())
                .collect::<Vec<_>>();
            assert_eq!(envelope.read_u32().unwrap(), 0, "initial change count");
            for list in state.lists.iter().skip(1) {
                assert_eq!(envelope.read_u32().unwrap() as usize, list.items().len());
                for value in list.items() {
                    for byte in value {
                        assert_eq!(envelope.read_u8().unwrap(), *byte);
                    }
                }
                assert_eq!(envelope.read_u32().unwrap(), 0);
            }
            // Mirror reads SyncVars only after the physics OnModified callback succeeds.
            for before in 0..index {
                for byte in state.sync_vars.get(before) {
                    assert_eq!(envelope.read_u8().unwrap(), *byte);
                }
            }
            assert_eq!(envelope.read_i8().unwrap(), pickup.item_type as i8);
            assert_eq!(envelope.read_u16().unwrap(), 123);
            assert_eq!(envelope.read_f32().unwrap(), 1.25);
            assert_eq!(envelope.read_u8().unwrap(), 1);
            for after in index + 1..state.sync_vars.len() {
                for byte in state.sync_vars.get(after) {
                    assert_eq!(envelope.read_u8().unwrap(), *byte);
                }
            }
            assert_eq!(envelope.remaining(), 0, "{} component framing", t.object);
            let mut r = NetworkReader::new(&physics);
            assert_eq!(r.read_u8().unwrap(), 0);
            let relative = sl_game::waypoints::RelativePosition::read(&mut r).unwrap();
            assert_eq!(relative.waypoint, if elevator { 1 } else { 32 });
            for (actual, expected) in waypoints.world(&relative).into_iter().zip(pickup.position) {
                assert!((actual - expected).abs() <= 1.0 / 128.0);
            }
            let rotation = [
                r.read_i8().unwrap(),
                r.read_i8().unwrap(),
                r.read_i8().unwrap(),
                r.read_i8().unwrap(),
            ];
            assert_eq!(
                rotation,
                if elevator {
                    [0, -89, 0, 89]
                } else {
                    [0, 0, 0, 127]
                }
            );
            assert_eq!(r.read_vector3().unwrap(), [0.0; 3]);
            assert_eq!(r.read_vector3().unwrap(), [0.0; 3]);
            assert_eq!(r.remaining(), 0);
        }
        count += 1;
    }
    assert!(count >= 60, "checked {count} pickup templates");
}
