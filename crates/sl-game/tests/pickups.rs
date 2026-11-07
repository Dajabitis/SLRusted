use std::path::Path;

use mirror_proto::NetworkReader;
use sl_game::pickups::instantiate_pickup;
use sl_mapgen::pickups::{PickupSource, SpawnedPickup};

#[test]
fn every_pickup_template_gets_item_info_and_world_pose() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    if !root.join("world/items.json").exists() {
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
        let object = instantiate_pickup(&schema, t, &pickup, 123).unwrap();
        assert_eq!(object.position, pickup.position);
        assert_eq!(object.rotation, pickup.rotation);
        let component = t
            .behaviours
            .iter()
            .position(|b| b.sync_var_index("Info").is_some())
            .unwrap();
        let index = t.behaviours[component].sync_var_index("Info").unwrap();
        let mut r = NetworkReader::new(object.components[component].state().sync_vars.get(index));
        assert_eq!(r.read_i8().unwrap(), pickup.item_type as i8);
        assert_eq!(r.read_u16().unwrap(), 123);
        assert_eq!(r.read_f32().unwrap(), 1.25);
        assert_eq!(r.read_u8().unwrap(), 1);
        assert_eq!(r.remaining(), 0);
        count += 1;
    }
    assert!(count >= 60, "checked {count} pickup templates");
}
