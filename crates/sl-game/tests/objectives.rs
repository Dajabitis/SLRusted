// Strict fixture mode (REV-0601): a missing fixture must fail instead of
// reporting a silent PASS; the default developer run still records the skip.
macro_rules! strict_fixture_missing {
    () => {{
        assert_ne!(
            std::env::var("SLRUSTED_STRICT_FIXTURES").as_deref(),
            Ok("1"),
            "missing fixture under SLRUSTED_STRICT_FIXTURES=1"
        );
        eprintln!("skipped: missing fixture");
    }};
}
use mirror_proto::{NetworkReader, message_id, unpack};
use sl_game::inventory::{ItemData, item};
use sl_game::objectives::{COMPLETION_MESSAGE, Completion, HubFootprint};
use std::path::Path;

#[test]
fn escape_and_pickup_objectives_use_native_indices_and_footprint_order() {
    let escape = Completion::Escape {
        actor: HubFootprint::new("D-9341", 15),
        influence: 5.0,
        time: -10.0,
    }
    .packet();
    let (id, payload) = unpack(&escape).unwrap();
    assert_eq!(id, message_id(COMPLETION_MESSAGE));
    let mut r = NetworkReader::new(payload);
    assert_eq!(r.read_i32().unwrap(), 1); // FactionInfluenceManager.Objectives[1]
    assert_eq!(r.read_f32().unwrap(), 5.0);
    assert_eq!(r.read_f32().unwrap(), -10.0);
    assert_eq!(r.read_string().unwrap().as_deref(), Some("D-9341"));
    assert_eq!(r.read_i8().unwrap(), 15);
    assert_eq!(r.remaining(), 0);

    let pickup = Completion::ScpItemPickup {
        actor: HubFootprint::new("SCP-939", 22),
        item_type: item::SCP500 as u8,
        influence: 1.0,
        time: -2.0,
    }
    .packet();
    let (id, payload) = unpack(&pickup).unwrap();
    assert_eq!(id, message_id(COMPLETION_MESSAGE));
    let mut r = NetworkReader::new(payload);
    assert_eq!(r.read_i32().unwrap(), 3);
    assert_eq!(r.read_f32().unwrap(), 1.0);
    assert_eq!(r.read_f32().unwrap(), -2.0);
    assert_eq!(r.read_string().unwrap().as_deref(), Some("SCP-939"));
    assert_eq!(r.read_i8().unwrap(), 22);
    assert_eq!(r.read_u8().unwrap(), item::SCP500 as u8);
    assert_eq!(r.remaining(), 0);
}

#[test]
fn scp_item_objective_uses_the_native_consumable_hierarchy() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/world/items.json");
    if !path.exists() {
        strict_fixture_missing!();
        return;
    }
    let json = std::fs::read_to_string(path).unwrap();
    let data = ItemData::parse(&json).unwrap();
    for item_type in [
        item::SCP207,
        item::SCP500,
        item::SCP1853,
        item::SCP021J,
        item::ANTI_SCP207,
    ] {
        assert!(data.is_consumable(item_type));
    }
    assert!(!data.is_consumable(item::SCP330));
}
