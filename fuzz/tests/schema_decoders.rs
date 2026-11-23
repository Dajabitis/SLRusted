//! Schema-aware fuzzing: feeds arbitrary bytes to the bot's identity/component decoder using
//! the real extracted schema and templates. Skipped without the extracted data.

use std::path::Path;

use proptest::prelude::*;

fn load() -> Option<(sl_proto::Schema, sl_proto::Templates)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let schema = root.join("data/schema/schema.json");
    let identities = root.join("data/world/identities.json");
    if !schema.exists() || !identities.exists() {
        eprintln!("skipped: extracted data missing");
        return None;
    }
    let schema = sl_proto::Schema::load(&schema).unwrap();
    let templates = sl_proto::Templates::load(&schema, &identities).unwrap();
    Some((schema, templates))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn identity_decoder_never_panics(data in proptest::collection::vec(any::<u8>(), 0..256)) {
        let Some((schema, templates)) = load() else { return Ok(()); };
        // Try the player prefab and a door prefab: the two shapes that broke early decoders.
        for object in ["Player", "HCZ BreakableDoor"] {
            if let Some(t) = templates.prefabs.values().find(|t| t.object == object) {
                sl_fuzz::fuzz_bot_identity(&schema, &t.behaviours, &data, true);
                sl_fuzz::fuzz_bot_identity(&schema, &t.behaviours, &data, false);
            }
        }
    }
}

/// Offline corpus against the real schema: the exact payloads that exposed decoder bugs.
#[test]
fn regression_corpus_decodes_or_rejects_cleanly() {
    let Some((schema, templates)) = load() else {
        return;
    };
    let door = templates
        .prefabs
        .values()
        .find(|t| t.object == "HCZ BreakableDoor")
        .expect("door prefab");
    // The wall-bitmask delta that first broke the decoder (always-present list mask).
    let payload = [
        0x02u8, 0x11, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1,
    ];
    let result = sl_bot::decode::decode_identity(&schema, &payload, &door.behaviours, false);
    assert!(
        result.is_ok(),
        "the wall-bitmask delta must decode: {result:?}"
    );
}
