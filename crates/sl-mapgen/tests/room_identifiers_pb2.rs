use serde_json::{Value, json};
use sl_mapgen::{Facility, MapGenData, SpawnedRoom};

fn room_template(prefab: &str, name: i32, zone: i32, nested_rooms: Value) -> Value {
    json!({
        "prefab": prefab, "name": name, "shape": 0, "zone": zone,
        "min_amount": 1, "max_amount": 1, "chance_multiplier": 1.0,
        "adjacent_chance_multiplier": 1.0, "first_chance_multiplier": 1.0,
        "special_room": false, "holiday_variants": [], "nested_rooms": nested_rooms,
        "identities": [], "connector_spawnpoints": [], "structure_spawnpoints": [],
        "door_nametags": [], "item_spawnpoints": [], "lockers": [], "hazard_spawnpoints": []
    })
}

fn spawned_room(key: &str, prefab: &str, name: i32, zone: i32) -> SpawnedRoom {
    SpawnedRoom {
        room: key.into(),
        prefab: prefab.into(),
        name,
        shape: 0,
        zone,
        position: [0.0, 0.0, 0.0],
        rotation: [0.0, 0.0, 0.0, 1.0],
        world_bounds: None,
        cullable: false,
        not_aligned_with_grid: true,
        additional_preculling_points: Vec::new(),
        duplicate_id: 0,
        coords: None,
        identities: Vec::new(),
    }
}

#[test]
fn room_identifiers_preserve_serialized_ordinals_instead_of_guessing_from_prefab_labels() {
    // PB2's serialized Surface identifiers can share a raw ordinal with a different room;
    // do not infer an enum value from its prefab label when enumerating active identifiers.
    let nested: Vec<Value> = [
        ("SZ_GATE_A", 45),
        ("SZ_GATE_B", 46),
        ("SZ_CASSIE_ROOM", 47),
        ("SZ_GARAGE", 48),
    ]
    .into_iter()
    .map(|(prefab, name)| {
        json!({
            "prefab": prefab, "name": name, "zone": 4, "shape": 0,
            "local_position": [0.0, 0.0, 0.0], "local_rotation": [0.0, 0.0, 0.0, 1.0]
        })
    })
    .collect();
    let data: MapGenData = serde_json::from_value(json!({
        "pair_definitions": [], "generators": [], "connectors": [], "item_scenarios": {},
        "structures": {"spawner_delay": 0.0, "unfreeze_delay": 0.0, "templates": []},
        "rooms": {
            "surface": room_template("surface", 35, 4, json!(nested)),
            "hcz953": room_template("hcz953", 45, 2, json!([]))
        }
    }))
    .unwrap();
    let facility = Facility {
        rooms: vec![
            spawned_room("surface", "surface", 35, 4),
            spawned_room("hcz953", "hcz953", 45, 2),
        ],
        ..Default::default()
    };
    let ids = facility.room_identifiers(&data);
    let nested_ids: Vec<_> = ids
        .iter()
        .filter(|id| id.nested)
        .map(|id| (id.object.as_str(), id.name))
        .collect();
    assert_eq!(
        nested_ids,
        [
            ("SZ_GATE_A", 45),
            ("SZ_GATE_B", 46),
            ("SZ_CASSIE_ROOM", 47),
            ("SZ_GARAGE", 48)
        ]
    );
    assert_eq!(ids.iter().filter(|id| id.name == 45).count(), 2);
}
