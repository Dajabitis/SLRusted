//! Release workspace preflight: fail closed when strict fixtures are requested.

mod release_artifact;

use std::path::{Path, PathBuf};

const WORLD_JSON: &[&str] = &[
    "world/identities.json",
    "world/mapgen.json",
    "world/colliders.json",
    "world/items.json",
    "world/roles.json",
    "world/elevators.json",
    "world/chopper.json",
    "world/seasonal.json",
    "world/cassie.json",
    "world/locker_anim.json",
    "world/hitbox_poses.json",
    "world/server_roles.json",
    "oracle/extended.json",
    "oracle/items.json",
    "oracle-hitboxes/hitbox_poses.json",
    "oracle-spawns/spawns.json",
    "research/round51-reference/elevators-v1.json",
    "research/round52-reference/elevator-second-seed/elevators-v1.json",
    "research/round55-reference/gameplay-pickups-v1.json",
    "research/round52-reference/decontamination-v1.json",
    "research/round52-reference/decontamination-enabled-v1.json",
    "research/round53-reference/decontamination-boundaries-v1.json",
];

fn enabled(value: Option<&str>) -> Result<bool, String> {
    match value {
        None | Some("0") => Ok(false),
        Some("1") => Ok(true),
        _ => Err("SLRUSTED_STRICT_FIXTURES must be 0 or 1".into()),
    }
}

fn json_file(path: &Path) -> Result<serde_json::Value, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let value: serde_json::Value = serde_json::from_slice(&bytes)
        .map_err(|e| format!("{}: invalid JSON: {e}", path.display()))?;
    if value.as_array().is_some_and(Vec::is_empty)
        || value.as_object().is_some_and(serde_json::Map::is_empty)
        || !value.is_array() && !value.is_object()
    {
        return Err(format!(
            "{}: expected nonempty JSON object or array",
            path.display()
        ));
    }
    Ok(value)
}

fn check_game_version(value: &serde_json::Value) -> Result<(), &'static str> {
    if value.get("game_version").and_then(|v| v.as_str()) != Some("15.0.0") {
        return Err("schema is not for game version 15.0.0");
    }
    Ok(())
}

fn check_runtime_schema(value: serde_json::Value) -> Result<(), String> {
    check_game_version(&value).map_err(str::to_owned)?;
    if value
        .get("complete_runtime")
        .is_some_and(|v| v.as_bool() != Some(true))
    {
        return Err("scoped or invalid complete_runtime marker on runtime schema".into());
    }
    let schema: sl_proto::schema::Schema =
        serde_json::from_value(value).map_err(|e| format!("invalid runtime schema: {e}"))?;
    if schema.messages.is_empty()
        || schema.behaviours.is_empty()
        || schema.writers.is_empty()
        || schema.generated_writers.is_empty()
    {
        return Err("empty required runtime schema section".into());
    }
    Ok(())
}

fn required_file(path: &Path) -> Result<(), String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !meta.is_file() || meta.len() == 0 {
        return Err(format!("{}: expected a nonempty file", path.display()));
    }
    Ok(())
}

fn check(root: &Path, data: &Path, managed: &Path, replay: &Path) -> Result<(), String> {
    for relative in WORLD_JSON {
        json_file(&data.join(relative))?;
    }
    check_runtime_schema(json_file(&data.join("schema/schema.json"))?)?;
    for relative in [
        "crates/mirror-proto/tests/fixtures/mirror_vectors.json",
        "crates/sl-auth/tests/fixtures/game_auth_vectors.json",
    ] {
        json_file(&root.join(relative))?;
    }
    let recording = json_file(replay)?;
    if recording
        .get("records")
        .and_then(|r| r.as_array())
        .is_none_or(Vec::is_empty)
    {
        return Err(format!("{}: recording has no records", replay.display()));
    }
    for file in [
        "Northwood.SCPSL.dll",
        "LiteNetLib4Mirror.dll",
        "Mirror.dll",
        "UnityEngine.CoreModule.dll",
        "BouncyCastle.Cryptography.dll",
    ] {
        required_file(&managed.join(file))?;
    }
    required_file(&root.join("tools/litenet-harness/bin/Release/net10.0/litenet-harness.dll"))?;
    Ok(())
}

#[test]
fn strict_release_workspace_fixtures() {
    let value = std::env::var("SLRUSTED_STRICT_FIXTURES").ok();
    if !enabled(value.as_deref()).expect("invalid strict fixture mode") {
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let data = root.join("data");
    let managed = std::env::var_os("SL_MANAGED")
        .map(PathBuf::from)
        .expect("SL_MANAGED must point to the 15.0 Managed directory");
    // The replay harness reads this checkout-local recording, not an arbitrary
    // recording from a different branch in CARGO_TARGET_DIR.
    let replay = root.join("target/sl-bot-reports/local-session.json");
    check(&root, &data, &managed, &replay)
        .unwrap_or_else(|e| panic!("required release fixture missing or invalid: {e}"));
    let bot_data = std::env::var_os("SLRUSTED_TEST_DATA")
        .map(PathBuf::from)
        .expect("SLRUSTED_TEST_DATA must point to the release data directory");
    assert_eq!(
        std::fs::canonicalize(&bot_data).expect("SLRUSTED_TEST_DATA does not exist"),
        std::fs::canonicalize(&data).expect("release data does not exist"),
        "SLRUSTED_TEST_DATA must match the workspace data directory"
    );
    for (variable, suffix) in [("SLFORGE_NETHOST", ""), ("SLFORGE_GAMEPLAY_HOST", "")] {
        let value = std::env::var_os(variable)
            .map(PathBuf::from)
            .unwrap_or_else(|| panic!("{variable} must be configured for release checks"));
        let path = if suffix.is_empty() {
            value
        } else {
            value.join(suffix)
        };
        required_file(&path).unwrap_or_else(|e| panic!("{variable}: {e}"));
    }
    assert!(
        std::env::var_os("SLFORGE_TEST_LOG").is_some(),
        "SLFORGE_TEST_LOG must be configured for release checks"
    );
    release_artifact::verify(&root);
}

#[test]
fn strict_mode_requires_expected_values() {
    assert!(!enabled(None).unwrap());
    assert!(!enabled(Some("0")).unwrap());
    assert!(enabled(Some("1")).unwrap());
    assert!(enabled(Some("yes")).is_err());
}

#[test]
fn missing_fixture_fails_validation() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("missing-fixture-never-created.json");
    assert!(json_file(&path).is_err());
    assert!(required_file(&path).is_err());
    assert!(check(&path, &path, &path, &path).is_err());
}

#[test]
fn incompatible_game_version_fails_validation() {
    assert!(check_game_version(&serde_json::json!({"game_version":"14.2.8"})).is_err());
    assert!(check_game_version(&serde_json::json!({})).is_err());
    assert!(check_game_version(&serde_json::json!({"game_version":"15.0.0"})).is_ok());
}

#[test]
fn empty_and_corrupt_json_fail_validation() {
    let dir = std::env::temp_dir().join(format!("slrusted-strict-fixture-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let empty = dir.join("empty.json");
    let corrupt = dir.join("corrupt.json");
    std::fs::write(&empty, "{}").unwrap();
    std::fs::write(&corrupt, "{").unwrap();
    assert!(json_file(&empty).is_err());
    assert!(json_file(&corrupt).is_err());
    std::fs::remove_file(empty).unwrap();
    std::fs::remove_file(corrupt).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn scoped_or_incomplete_data_is_not_a_release_schema() {
    use serde_json::json;
    let valid = json!({
        "game_version":"15.0.0", "messages":[{"name":"Sample", "id":1}],
        "behaviours":[{"name":"Example","is_abstract":false,"overrides_on_serialize":false,
                        "sync_vars":[],"sync_objects":[],"remote_calls":[]}],
        "writers":{"Sample":"WriteSample"}, "generated_writers":{"Sample":[]}
    });
    assert!(check_runtime_schema(valid.clone()).is_ok());
    for key in ["messages", "behaviours", "writers", "generated_writers"] {
        let mut missing = valid.clone();
        missing.as_object_mut().unwrap().remove(key);
        assert!(check_runtime_schema(missing).is_err(), "{key}");
        let mut empty = valid.clone();
        empty[key] = if valid[key].is_array() {
            json!([])
        } else {
            json!({})
        };
        assert!(check_runtime_schema(empty).is_err(), "{key}");
    }
    for marker in [json!(false), json!("true"), json!(null)] {
        let mut partial = valid.clone();
        partial["complete_runtime"] = marker;
        assert!(check_runtime_schema(partial).is_err());
    }
}
