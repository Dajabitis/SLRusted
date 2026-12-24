//! Read-only probe of PB2 review data against the existing sl-proto interfaces.
//! The negative loader test expects the first unresolved class. Never start a server.
use mirror_proto::NetworkWriter;
use serde_json::Value;
use sl_proto::{Schema, templates::EffectSlot, values::encode};
use std::collections::BTreeMap;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args_os().nth(1).ok_or("missing review input")?;
    let data: Value = serde_json::from_slice(&std::fs::read(path)?)?;
    assert_eq!(data["format"], "pb2-ordinary-review-v1");
    assert_eq!(data["complete_runtime"], false);
    assert_eq!(data["build"], 27538155);
    let mut projection = data["contracts"].clone();
    projection["messages"] = data["message_catalog"].clone();
    projection["writers"] = data["registered_writers"].clone();
    projection["status_effects"] = data["sections"]["status_effects"].clone();
    projection["enums"] = data["sections"]["enums"].clone();
    projection["game_version"] = data["version"].clone();
    let schema: Schema = serde_json::from_value(projection)?;
    assert_eq!(schema.game_message_ids().count(), 96);
    let mut missing = vec![];
    let mut decoded = 0;
    let mut ordinary = 0;
    let mut failed = BTreeMap::new();
    let mut player_fields = 0;
    for owner in data["owners"].as_object().ok_or("owners")?.values() {
        let player = owner["object"] == "Player";
        if player {
            let all = owner["all_slots"].as_array().ok_or("player indices")?;
            assert_eq!(all.len(), 24);
            for (index, slot) in all.iter().enumerate() {
                assert_eq!(slot["index"], index);
                let name = slot["script"].as_str().ok_or("script")?;
                if schema.hierarchy(name).is_empty() {
                    assert_ne!(slot["scope"], "gameplay");
                    missing.push((index, name));
                }
            }
        }
        for slot in owner["known_slots"].as_array().ok_or("slots")? {
            let name = slot["script"].as_str().ok_or("script")?;
            if player {
                ordinary += 1;
            }
            if name == "PlayerEffectsController" {
                let effects: Vec<EffectSlot> = serde_json::from_value(slot["effects"].clone())?;
                let count = effects
                    .iter()
                    .filter(|e| {
                        e.active && matches!(schema.status_effects.get(&e.script), Some(None))
                    })
                    .count();
                assert_eq!(count, 61);
                println!("effects={} unconditional_active={count}", effects.len());
            }
            let chain = schema.hierarchy(name);
            assert!(!chain.is_empty());
            for class in chain {
                for var in &class.sync_vars {
                    let value = slot["authored"]
                        .get(&var.name)
                        .filter(|v| !v.is_null())
                        .or(var.initializer.as_ref());
                    let mut writer = NetworkWriter::new();
                    match encode(&schema, &mut writer, &var.ty, value) {
                        Ok(()) => {
                            decoded += 1;
                            if player {
                                player_fields += 1;
                            }
                        }
                        Err(err) => {
                            *failed
                                .entry(format!("{}.{} {err}", class.name, var.name))
                                .or_insert(0) += 1
                        }
                    }
                }
            }
        }
    }
    println!(
        "player_gameplay={ordinary} player_fields_encoded={player_fields} unresolved={missing:?}"
    );
    println!("encoded={decoded} unsupported={failed:?}");
    assert_eq!(decoded, 1661);
    assert_eq!(failed.len(), 1);
    assert!(failed.iter().any(|(name, count)| {
        name.starts_with("PlayerRoles.Ragdolls.BasicRagdoll.Info ") && *count == 15
    }));
    assert_eq!(ordinary, 15);
    assert_eq!(player_fields, 17);
    assert_eq!(missing.iter().map(|m| m.0).collect::<Vec<_>>(), [7, 8, 15]);
    let probe = std::env::args_os()
        .nth(2)
        .ok_or("missing negative test path")?;
    let probe = std::path::Path::new(&probe);
    assert_eq!(
        probe.file_name().and_then(|n| n.to_str()),
        Some("player-load-probe.json")
    );
    let mut scene = Vec::new();
    let mut prefabs = Vec::new();
    let mut nested = Vec::new();
    let mut resources = Vec::new();
    for row in data["owners"].as_object().ok_or("owners")?.values() {
        let player = row["object"] == "Player";
        let is_scene = row["source_key"]
            .as_str()
            .ok_or("key")?
            .starts_with("level2:");
        let mut r = row.clone();
        r["scene_id"] = row["authored_scene_id_hex"].clone();
        r["asset_id"] = row["authored_asset_id"].clone();
        r["server_only"] = row["authored_server_only"].clone();
        r["behaviours"] = row[if player { "all_slots" } else { "known_slots" }].clone();
        for b in r["behaviours"].as_array_mut().ok_or("behaviours")? {
            if let Some(fields) = b.get("authored").cloned() {
                b["sync_vars"] = fields;
            }
        }
        if player {
            prefabs.push(r);
        } else if is_scene {
            scene.push(r);
        } else if row["parent_transform_id"] == 0 {
            resources.push(r);
        } else {
            nested.push(r);
        }
    }
    assert_eq!((scene.len(), prefabs.len()), (8, 1));
    assert_eq!((resources.len(), nested.len()), (167, 404));
    let path = probe.with_file_name("environment-load-probe.json");
    let environment = serde_json::json!({"complete_runtime":false,"scene":scene,"prefabs":resources,"nested":nested});
    serde_json::to_writer(std::fs::File::create_new(&path)?, &environment)?;
    let templates = sl_proto::Templates::load(&schema, &path)?;
    assert_eq!(templates.scene.len(), 8);
    assert_eq!(templates.prefabs.len(), 167);
    assert_eq!(templates.nested_by_source.len(), 404);
    assert_eq!(templates.nested.len(), 383);
    let mut slots = 0;
    for row in &nested {
        let template =
            &templates.nested_by_source[row["source_key"].as_str().ok_or("source key")?];
        assert_eq!(template.object, row["object"]);
        let expected = row["behaviours"].as_array().ok_or("behaviours")?;
        assert_eq!(template.behaviours.len(), expected.len());
        for (parsed, original) in template.behaviours.iter().zip(expected) {
            assert_eq!(parsed.script, original["script"]);
            assert_eq!(parsed.enabled, original["enabled"]);
            slots += 1;
        }
    }
    println!(
        "environment: 8 scene, 167 resource roots, 404 nested by source, 383 path keys, {slots} nested slots"
    );
    resources.extend(prefabs);
    let input = serde_json::json!({"complete_runtime":false,"scene":scene,"prefabs":resources,"nested":nested});
    serde_json::to_writer(std::fs::File::create_new(probe)?, &input)?;
    match sl_proto::Templates::load(&schema, probe) {
        Err(sl_proto::templates::TemplateError::UnknownBehaviour { object, script })
            if object == "Player" && script == missing[0].1 =>
        {
            println!("expected loader rejection: {object} {script}")
        }
        Err(err) => return Err(err.into()),
        Ok(_) => return Err("partial Player unexpectedly loaded".into()),
    }
    Ok(())
}
