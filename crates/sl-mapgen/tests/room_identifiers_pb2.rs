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

#[test]
fn pb2_copied_096_tag_is_corrected_only_on_the_953_containment_door() {
    const DOOR_096: &str = "HCZ_096/Map_HC_096CR/Keycard BreakableDoor";
    const DOOR_953: &str =
        "HCZ_953/Cullable Bottom Subsection/DOG HALLWAY/PROPS/Keycard BreakableDoor";
    let mut room_096 = room_template("HCZ_096", 10, 2, json!([]));
    room_096["door_nametags"] = json!([
        {"path": DOOR_096, "active": true, "nametag": "096"}
    ]);
    let mut room_953 = room_template("HCZ_953", 45, 2, json!([]));
    room_953["door_nametags"] = json!([
        {"path": DOOR_953, "active": true, "nametag": "096"},
        {"path": "HCZ_953/other", "active": true, "nametag": "096"},
        {"path": "HCZ_953/checkpoint", "active": true, "nametag": "original", "checkpoint": true},
        {"path": "HCZ_953/inactive", "active": false, "nametag": "inactive"}
    ]);
    room_953["checkpoint_parts"] = json!([
        {"name": "CHECKPOINT_A", "position": [0.0, 0.0, 0.0], "max_distance": 1.0}
    ]);
    let data: MapGenData = serde_json::from_value(json!({
        "pair_definitions": [], "generators": [], "connectors": [], "item_scenarios": {},
        "structures": {"spawner_delay": 0.0, "unfreeze_delay": 0.0, "templates": []},
        "rooms": {"096": room_096, "953": room_953}
    }))
    .unwrap();
    assert_eq!(
        data.room("096").door_tags([0.0; 3]).collect::<Vec<_>>(),
        [(DOOR_096, "096")]
    );
    assert_eq!(
        data.room("953").door_tags([0.0; 3]).collect::<Vec<_>>(),
        [
            (DOOR_953, "953"),
            ("HCZ_953/other", "096"),
            ("HCZ_953/checkpoint", "CHECKPOINT_A")
        ]
    );
}

#[test]
fn pb2_extracted_096_and_953_containment_door_tags_are_distinct() {
    let Some(root) = std::env::var_os("SLRUSTED_TEST_DATA") else {
        assert_ne!(
            std::env::var("SLRUSTED_STRICT_FIXTURES").as_deref(),
            Ok("1"),
            "PB2 data path missing"
        );
        eprintln!("skipped: PB2 data path missing");
        return;
    };
    let data = MapGenData::load(std::path::PathBuf::from(root).join("world/mapgen.json"))
        .expect("PB2 extracted mapgen.json");
    let tags = |prefab| {
        let room = data
            .rooms
            .values()
            .find(|room| room.prefab == prefab)
            .unwrap_or_else(|| panic!("missing prefab {prefab}"));
        room.door_tags([0.0; 3])
            .map(|(_, name)| name)
            .collect::<Vec<_>>()
    };
    assert_eq!(tags("HCZ_096"), ["096"]);
    assert_eq!(tags("HCZ_953"), ["953"]);
}
