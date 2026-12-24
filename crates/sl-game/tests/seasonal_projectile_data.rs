//! The seasonal projectile fields the server needs live in the prefabs, not in `schema.json`.
//!
//! This test validates a staging export made with the current extractor:
//!   `python -I tools/asset-extract/extract.py <SCPSL_Data> <staging> items`
//! Set `SLRUSTED_STAGE_ITEMS=<staging>/items.json` to run it. It skips when no staging file is
//! available; `data/world/items.json` must be regenerated before these fields are used in prod.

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
use std::path::PathBuf;

use serde_json::Value;

fn close(actual: f64, expected: f64) -> bool {
    (actual - expected).abs() < 1e-5
}

fn item(items: &Value, item_type: i64) -> &Value {
    items
        .as_array()
        .expect("items.json must contain an array")
        .iter()
        .find(|entry| entry["item_type"].as_i64() == Some(item_type))
        .unwrap_or_else(|| panic!("missing item_type {item_type}"))
}

#[test]
fn staged_seasonal_projectiles_keep_their_prefab_settings() {
    let Some(path) = std::env::var_os("SLRUSTED_STAGE_ITEMS") else {
        return;
    };
    let path = PathBuf::from(path);
    if !path.exists() {
        strict_fixture_missing!();
        return;
    }
    let data: Value =
        serde_json::from_str(&std::fs::read_to_string(&path).expect("read staging items"))
            .expect("parse staging items");
    let items = &data["items"];

    let snowball = item(items, 56);
    let coal = item(items, 57);
    let special_coal = item(items, 58);
    assert_eq!(snowball["prefab"], "Snowball");
    assert_eq!(
        snowball["script"],
        "InventorySystem.Items.ThrowableProjectiles.SnowballItem"
    );
    assert_eq!(coal["prefab"], "Coal");
    assert_eq!(special_coal["prefab"], "Scp2536_2");

    for (entry, asset_id) in [
        (snowball, 3223468476_i64),
        (coal, 142820664),
        (special_coal, 2405470903),
    ] {
        let projectile = &entry["throwable"]["projectile"];
        assert_eq!(projectile["asset_id"].as_i64(), Some(asset_id));
        assert_eq!(
            projectile["fields"]["_collisionMask"].as_i64(),
            Some(134234625),
            "layers Default, InteractableNoPlayerCollision, Glass and Door"
        );
    }

    let cooked = &snowball["throwable"]["cooked"];
    assert!(close(
        cooked["StartVelocity"].as_f64().unwrap_or_default(),
        30.0
    ));
    assert!(close(
        cooked["UpwardsFactor"].as_f64().unwrap_or_default(),
        0.07
    ));
    assert!(close(
        cooked["TriggerTime"].as_f64().unwrap_or_default(),
        0.25
    ));
    for axis in ["x", "y", "z"] {
        assert!(close(
            cooked["StartTorque"][axis].as_f64().unwrap_or_default(),
            0.0
        ));
    }
    let relative = &cooked["RelativePosition"];
    assert!(close(relative["x"].as_f64().unwrap_or_default(), 0.049));
    assert!(close(relative["y"].as_f64().unwrap_or_default(), 0.038));
    assert!(close(relative["z"].as_f64().unwrap_or_default(), 0.291));
    let full = &snowball["throwable"]["full"];
    assert!(close(
        full["StartVelocity"].as_f64().unwrap_or_default(),
        15.0
    ));
    let weak = &snowball["throwable"]["weak"];
    assert!(close(
        weak["StartVelocity"].as_f64().unwrap_or_default(),
        4.0
    ));
    assert!(coal["throwable"].get("cooked").is_none_or(Value::is_null));
    assert!(
        special_coal["throwable"]
            .get("cooked")
            .is_none_or(Value::is_null)
    );

    // Regression values from the same prefabs must survive the new extraction.
    for (entry, destroy_time, self_damage_delay, friendly_fire) in [
        (snowball, 2.0, 1.0, 0),
        (coal, 3.0, 1.0, 1),
        (special_coal, 5.0, 0.3, 1),
    ] {
        let fields = &entry["throwable"]["projectile"]["fields"];
        assert!(close(
            fields["_destroyTime"].as_f64().unwrap_or_default(),
            destroy_time
        ));
        assert!(close(
            fields["_selfDamageDelay"].as_f64().unwrap_or_default(),
            self_damage_delay
        ));
        assert_eq!(
            fields["_friendlyFireInteraction"].as_i64(),
            Some(friendly_fire)
        );
        assert!(close(
            fields["<ProjectileRadius>k__BackingField"]
                .as_f64()
                .unwrap_or_default(),
            0.1
        ));
    }

    let snow_explosion = &snowball["throwable"]["projectile"]["destroyed_object"];
    assert_eq!(snow_explosion["name"], "SnowExplosion");
    assert_eq!(
        snow_explosion["fragments"].as_array().map(Vec::len),
        Some(0)
    );
    assert_eq!(
        snowball["throwable"]["projectile"]["bonk_clip"]["name"],
        "bonk"
    );
    for entry in [coal, special_coal] {
        let destroyed = &entry["throwable"]["projectile"]["destroyed_object"];
        assert_eq!(destroyed["name"], "CoalExplosion");
        let fragments = destroyed["fragments"].as_array().expect("fragment array");
        assert_eq!(fragments.len(), 3);
        for name in [
            "SCP_244_A_broken_piece15",
            "SCP_244_A_broken_piece24",
            "SCP_244_A_broken_piece3",
        ] {
            let fragment = fragments
                .iter()
                .find(|f| f["name"] == name)
                .unwrap_or_else(|| panic!("missing fragment {name}"));
            assert_eq!(fragment["layer"].as_i64(), Some(9));
            assert!(close(fragment["mass"].as_f64().unwrap_or_default(), 1.0));
        }
    }
}
