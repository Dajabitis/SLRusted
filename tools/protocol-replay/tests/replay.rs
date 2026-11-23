//! Replays a recorded local session against the client decoder (skipped without data or a
//! recording). The recording is produced by `protocol-replay record` and stays local.

use std::path::Path;

#[test]
fn recorded_local_session_replays_without_violations() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let schema_path = root.join("data/schema/schema.json");
    if !schema_path.exists() {
        eprintln!("skipped: extracted data missing");
        return;
    }
    // A recording under target/ is local-only; skip when absent.
    let recording = root.join("target/sl-bot-reports/local-session.json");
    if !recording.exists() {
        eprintln!("skipped: no local recording (run `protocol-replay record`)");
        return;
    }
    let schema = sl_proto::Schema::load(&schema_path).unwrap();
    let fixture = protocol_replay::Fixture::load(&recording).unwrap();
    let report = protocol_replay::replay(&fixture, &schema);
    assert!(
        report.ok(),
        "{} violations in {} records",
        report.violations,
        report.records.len()
    );
}

#[test]
fn synthetic_join_fixture_replays() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let schema_path = root.join("data/schema/schema.json");
    if !schema_path.exists() {
        eprintln!("skipped: extracted data missing");
        return;
    }
    let schema = sl_proto::Schema::load(&schema_path).unwrap();
    let fixture = protocol_replay::Fixture::load(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/join-handshake.json"),
    )
    .unwrap();
    let report = protocol_replay::replay(&fixture, &schema);
    assert!(report.ok(), "{report:?}");
}
