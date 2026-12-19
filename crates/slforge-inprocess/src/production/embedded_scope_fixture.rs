use super::{attach, EventBus, Host, WaitingForPlayersEntered};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const ACTIVE: [&str; 9] = [
    "mixed.alpha", "mixed.beta", "mixed.delta", "mixed.epsilon", "mixed.gamma",
    "mixed.legacy-a", "mixed.legacy-b", "mixed.omega", "mixed.zeta",
];
const FAIL: &str = "mixed.fail";

// The external admission guard still has to pin the disposable profile and
// exclude linked parents. Replacing a directory entry never mutates the inode
// of the previously admitted artifact, even if an unintended hardlink slipped in.
struct RestoreEntry {
    path: PathBuf,
    backup: PathBuf,
    restored: bool,
}

impl RestoreEntry {
    fn replace(path: &Path, replacement: &[u8]) -> Self {
        use std::io::Write;
        assert!(path.symlink_metadata().unwrap().file_type().is_file());
        let backup = path.with_extension("fixture-original");
        let staged = path.with_extension("fixture-staged");
        assert!(!backup.exists() && !staged.exists(), "profile must not be reused");
        let mut output = std::fs::OpenOptions::new().write(true).create_new(true)
            .open(&staged).unwrap();
        output.write_all(replacement).unwrap();
        output.sync_all().unwrap();
        drop(output);
        std::fs::rename(path, &backup).unwrap();
        let guard = Self { path: path.to_owned(), backup, restored: false };
        std::fs::rename(&staged, path).unwrap();
        guard
    }

    fn restore(mut self) {
        std::fs::rename(&self.backup, &self.path).expect("restore disposable package entry");
        self.restored = true;
    }
}

impl Drop for RestoreEntry {
    fn drop(&mut self) {
        if !self.restored {
            if let Err(error) = std::fs::rename(&self.backup, &self.path) {
                eprintln!("DISCARD disposable profile: could not restore {:?}: {error}", self.path);
            }
        }
    }
}

fn config_path(variable: &str) -> PathBuf {
    let path = PathBuf::from(std::env::var_os(variable).expect(variable));
    assert!(path.is_absolute(), "expected an absolute path for {variable}");
    path
}

fn rows(dir: &Path) -> BTreeMap<String, Vec<String>> {
    fn read(path: &Path, depth: u8, map: &mut BTreeMap<String, Vec<String>>) {
        assert!(depth > 0, "unexpected nested fixture data");
        for entry in path.read_dir().unwrap() {
            let entry = entry.unwrap();
            let kind = entry.file_type().unwrap();
            assert!(!kind.is_symlink(), "invalid symlink in fixture data");
            if kind.is_dir() {
                read(&entry.path(), depth - 1, map);
            } else if entry.file_name() == "activation.tsv" {
                let body = std::fs::read_to_string(entry.path()).unwrap();
                let mut local = BTreeMap::<String, Vec<String>>::new();
                for line in body.lines() {
                    let (id, value) = line.split_once('\t').expect("id/lifecycle row");
                    local.entry(id.to_owned()).or_default().push(value.to_owned());
                }
                assert_eq!(local.len(), 1, "plugin wrote more than one ID into one data tree");
                for (id, values) in local {
                    assert!(map.insert(id, values).is_none(), "plugin has duplicate data trees");
                }
            }
        }
    }

    let mut map = BTreeMap::new();
    read(dir, 4, &mut map);
    map
}

fn drain(host: &Host) {
    for _ in 0..128 {
        host.command(6, ".").unwrap();
        let status = host.command_text(8, ".").unwrap();
        if status.lines().next().unwrap().ends_with("pendingWork=False") {
            return;
        }
    }
    panic!("owner work did not become idle");
}

fn sequence(host: &Host, id: &str) -> u64 {
    host.command_text(7, id)
        .unwrap()
        .lines()
        .find_map(|line| line.strip_prefix("sequence: "))
        .expect("activation sequence")
        .parse()
        .unwrap()
}

fn expect_missing(host: &Host, id: &str) {
    assert_eq!(host.command_text(7, id).as_deref(), Err("not found"));
}

fn generation_rows(generation: u8, items: &[&str]) -> Vec<String> {
    items.iter().map(|item| format!("{generation}\t{item}")).collect()
}

/// Requires a guarded, immutable Host/SDK/package receipt and a new prepared profile.
/// This drives the real in-process Host, lifecycle and Rust event bridge, not Session/gameplay.
#[test]
#[ignore = "requires externally admitted exact Host, SDK, nethost and ten-package fixture"]
fn embedded_mixed_scope_ten_real_host_lifecycle() {
    let root = config_path("SLFORGE_EMBEDDED_MIXED_PROFILE");
    let assembly = config_path("SLFORGE_EMBEDDED_MIXED_HOST");
    let nethost = config_path("SLFORGE_EMBEDDED_MIXED_NETHOST");
    let plugins = root.join("Plugins");
    let deps = root.join("Dependencies");
    let data = root.join("Data");
    assert!(plugins.is_dir() && deps.is_dir() && root.join("Configs").is_dir());
    assert!(data.is_dir() && data.read_dir().unwrap().next().is_none(), "fresh data required");

    fn fixture_json_path(path: &Path) -> String {
        let path = path.to_str().expect("UTF-8 fixture path");
        assert!(!path.chars().any(|ch| ch.is_control() || ch == '"'));
        format!("\"{}\"", path.replace('\\', "\\\\"))
    }

    let scopes = format!(
        r#"[{{"Plugins":{},"Dependencies":[],"Configs":{},"Data":{},"EmbeddedRoot":{}}}]"#,
        fixture_json_path(&plugins),
        fixture_json_path(&root.join("Configs")),
        fixture_json_path(&data),
        fixture_json_path(&root),
    );
    let host = unsafe {
        Host::start(
            &nethost, &assembly, &assembly.with_extension("runtimeconfig.json"), None, None,
        )
    }.unwrap();
    assert!(host.command_text(8, ".").unwrap().lines()
        .any(|line| line == "embedded_scope_layout_v1=true"));
    let mut bus = EventBus::default();
    attach(&mut bus, &host).unwrap();
    host.command(5, &scopes).unwrap();

    let original: BTreeMap<_, _> = ACTIVE.iter().map(|id| (*id, sequence(&host, id))).collect();
    assert_eq!(original.values().copied().collect::<std::collections::BTreeSet<_>>().len(), 9);
    assert!(original["mixed.alpha"] < original["mixed.beta"]);
    assert!(original["mixed.beta"] < original["mixed.gamma"]);
    assert!(original["mixed.delta"] < original["mixed.epsilon"]);
    expect_missing(&host, FAIL);

    drain(&host);
    // V2 is a separately admitted control artifact, never a discovery source.
    let dependency = deps.join("MixedDependency.dll");
    let wrong_version = root.join("Controls").join("MixedDependency.v2.dll");
    assert!(!dependency.symlink_metadata().unwrap().file_type().is_symlink());
    assert!(!wrong_version.symlink_metadata().unwrap().file_type().is_symlink());
    let admitted_v1 = std::fs::read(&dependency).unwrap();
    let wrong_v2 = std::fs::read(&wrong_version).unwrap();
    assert_ne!(admitted_v1, wrong_v2, "version-replacement control is not distinct");
    let replacement = RestoreEntry::replace(&dependency, &wrong_v2);
    bus.dispatch(&mut WaitingForPlayersEntered { scene_id: 9001 });
    drain(&host);
    replacement.restore();
    // Directly corrupt only an admitted test-profile entry and restore it before
    // assertions. This checks an old generation survives refusal, not race timing.
    let omega = plugins.join("MixedOmega.dll");
    assert!(!omega.symlink_metadata().unwrap().file_type().is_symlink());
    let replacement = RestoreEntry::replace(&omega, b"non-PE fixture replacement");
    let rejected_reload = host.command(3, "mixed.omega");
    replacement.restore();
    assert!(rejected_reload.is_err(), "invalid replacement was accepted");
    assert_eq!(sequence(&host, "mixed.omega"), original["mixed.omega"]);
    bus.dispatch(&mut WaitingForPlayersEntered { scene_id: 9000 });
    drain(&host);
    host.command(3, "mixed.omega").unwrap();
    host.command(2, "mixed.zeta").unwrap();
    expect_missing(&host, "mixed.zeta");
    expect_missing(&host, FAIL);
    for id in ACTIVE.into_iter().filter(|id| *id != "mixed.zeta") {
        let now = sequence(&host, id);
        if id == "mixed.omega" {
            assert!(now > original[id]);
        } else {
            assert_eq!(now, original[id], "unrelated activation changed: {id}");
        }
    }
    drain(&host);
    bus.dispatch(&mut WaitingForPlayersEntered { scene_id: 9002 });
    drain(&host);
    host.shutdown().unwrap();

    let observed = rows(&data);
    assert_eq!(observed.len(), 10);
    assert_eq!(observed[FAIL], generation_rows(1, &["enable", "owner-work-enqueued", "disable"]));
    for id in ACTIVE {
        let mut labels = vec!["enable", "owner-work-enqueued"];
        if id == "mixed.beta" {
            labels.push("private-not-yet-loaded");
        }
        labels.push("owner-work");
        let dependency_witness = "private-contract:MixedDependency, Version=1.0.0.0, Culture=neutral, PublicKeyToken=null";
        for scene in ["scene:9001", "scene:9000", "scene:9002"] {
            if scene == "scene:9002" && (id == "mixed.zeta" || id == "mixed.omega") {
                break;
            }
            if id == "mixed.beta" {
                labels.push(dependency_witness);
            }
            labels.push(scene);
        }
        labels.push("disable");
        let mut expected = generation_rows(1, &labels);
        if id == "mixed.omega" {
            expected.extend(generation_rows(2, &[
                "enable", "owner-work-enqueued", "owner-work", "scene:9002", "disable",
            ]));
        }
        assert_eq!(observed[id], expected, "lifecycle ordering or generation for {id}");
    }
}
