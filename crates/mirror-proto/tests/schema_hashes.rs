//! Cross-checks every message id and remote call hash in the locally extracted schema
//! (`data/schema/schema.json`, produced by `tools/schema-extract`). Skipped when it is absent,
//! since the schema is generated from the user's copy of the game and is not committed.

use std::path::Path;

use mirror_proto::{function_hash, message_id};

#[test]
fn ids_match_extracted_schema() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/schema/schema.json");
    let Ok(text) = std::fs::read_to_string(&path) else {
        eprintln!(
            "skipped: {} not found, run tools/schema-extract first",
            path.display()
        );
        return;
    };
    let schema: serde_json::Value = serde_json::from_str(&text).expect("valid schema json");

    let messages = schema["messages"].as_array().expect("messages");
    for m in messages {
        let name = m["name"].as_str().unwrap();
        assert_eq!(
            message_id(name) as u64,
            m["id"].as_u64().unwrap(),
            "message {name}"
        );
    }

    let mut calls = 0;
    for b in schema["behaviours"].as_array().expect("behaviours") {
        for rc in b["remote_calls"].as_array().unwrap() {
            let sig = rc["signature"].as_str().unwrap();
            assert_eq!(
                function_hash(sig) as u64,
                rc["hash"].as_u64().unwrap(),
                "remote call {sig}"
            );
            calls += 1;
        }
    }
    assert!(messages.len() > 50 && calls > 50, "schema looks incomplete");
}
