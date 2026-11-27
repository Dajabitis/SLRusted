use std::process::Command;

#[test]
fn diff_reports_mismatches_without_disclosing_values_or_overwriting_inputs() {
    let dir = std::env::temp_dir().join(format!("oracle-diff-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let first = dir.join("first.json");
    let second = dir.join("second.json");
    let report = dir.join("report.json");
    let first_contents = r#"{"metadata":{"timestamp":1},"token":"synthetic-secret-a","health":90}"#;
    std::fs::write(&first, first_contents).unwrap();
    std::fs::write(
        &second,
        r#"{"metadata":{"timestamp":2},"token":"synthetic-secret-b","health":80}"#,
    )
    .unwrap();

    let result = Command::new(env!("CARGO_BIN_EXE_oracle-normalize"))
        .args([
            "diff",
            first.to_str().unwrap(),
            second.to_str().unwrap(),
            "--ignore-path",
            "/metadata/timestamp",
            "--json",
            report.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(1));
    let text = std::fs::read_to_string(&report).unwrap();
    assert!(!text.contains("synthetic-secret"));
    let doc: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(doc["matches"], false);
    assert_eq!(doc["differences"].as_array().unwrap().len(), 2);
    assert_eq!(doc["options"]["ignored_paths"][0], "/metadata/timestamp");

    let blocked = Command::new(env!("CARGO_BIN_EXE_oracle-normalize"))
        .args([
            "diff",
            first.to_str().unwrap(),
            second.to_str().unwrap(),
            "--json",
            first.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(blocked.status.code(), Some(2));
    assert_eq!(std::fs::read_to_string(&first).unwrap(), first_contents);

    let missing = Command::new(env!("CARGO_BIN_EXE_oracle-normalize"))
        .args([
            "diff",
            first.to_str().unwrap(),
            second.to_str().unwrap(),
            "--ignore-path",
            "/nonexistent",
        ])
        .output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(2));

    for path in [first, second, report] {
        std::fs::remove_file(path).unwrap();
    }
    std::fs::remove_dir(dir).unwrap();
}
