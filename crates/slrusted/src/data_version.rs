//! Whether the `data` folder has everything this server reads.

use std::path::Path;

/// `DATA` of `tools/asset-extract/make_data.py`, which writes it to `world/version.json`.
const NEEDED: u64 = 2;
/// Data from before there was a number.
const UNNUMBERED: u64 = 1;

/// The version of a folder that is older than this server.
pub fn outdated(data: &Path) -> Option<u64> {
    let version = std::fs::read_to_string(data.join("world/version.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|note| note["data"].as_u64())
        .unwrap_or(UNNUMBERED);
    (version < NEEDED).then_some(version)
}

/// What the owner should do about it.
pub fn advice(version: u64) -> String {
    format!(
        "The data folder is from an older version ({version}, this server reads {NEEDED}), so parts of the game are missing. \
         Make it anew: press Reinstall in the panel, run install.sh without one, or use tools/asset-extract/make_data.py"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_extractors_write_the_version_the_server_needs() {
        let script = include_str!("../../../tools/asset-extract/make_data.py");
        assert!(script.contains(&format!("\nDATA = {NEEDED}\n")));
    }

    #[test]
    fn only_older_data_is_outdated() {
        let data =
            std::env::temp_dir().join(format!("slrusted-data-version-{}", std::process::id()));
        let world = data.join("world");
        std::fs::create_dir_all(&world).unwrap();
        assert_eq!(outdated(&data), Some(UNNUMBERED));
        for (note, expected) in [
            ("{}", Some(UNNUMBERED)),
            ("cut", Some(UNNUMBERED)),
            (r#"{"build": 27538155, "data": 2}"#, None),
            (r#"{"data": 3}"#, None),
        ] {
            std::fs::write(world.join("version.json"), note).unwrap();
            assert_eq!(outdated(&data), expected, "{note}");
        }
        std::fs::remove_dir_all(&data).unwrap();
    }
}
