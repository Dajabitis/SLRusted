//! Fail-closed regression controls for the shared fixture admission helper.
//!
//! These tests never read real game data. They build tiny temp roots and
//! synthetic profiles and exercise the same `admit_root` path used by
//! production admission. Process-wide environment variables are never mutated:
//! environment lookups are passed explicitly to `try_admit_with_lookup`, and
//! root-based guards call `admit_root` or the profile-injected form of the same
//! validation path.

#[path = "fixture_guard/admission.rs"]
pub mod fixture_guard;

use std::ffi::OsString;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use fixture_guard::{
    AdmissionError, Dataset, admit_root, admit_with_profiles, try_admit_with_lookup,
};

/// Compile-time invariant: the PB2 admission path is diagnostic-only and must
/// never be presented as authoritative FullParity admission.
const _: () = assert!(fixture_guard::PB2_DIAGNOSTIC_ONLY);

const TEMP_PREFIX: &str = "slrusted-fixture-control-";
static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

/// A fresh, uniquely named directory under the system temp dir.
///
/// The directory is created with `create_dir` (fail if it already exists), and
/// `Drop` removes it only after checking the resolved canonical path, its
/// parent, its prefix, and a private ownership marker. No predictable path and
/// no recursive bulk-delete API is used.
struct TempRoot {
    path: PathBuf,
    owner: String,
}

impl TempRoot {
    fn new(label: &str) -> Self {
        let base = std::env::temp_dir();
        let base = fs::canonicalize(&base).unwrap_or(base);
        for _ in 0..128 {
            let seq = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let path = base.join(format!("{TEMP_PREFIX}{}-{seq}-{label}", std::process::id()));
            match fs::create_dir(&path) {
                Ok(()) => {
                    let owner = format!("{}-{seq}", std::process::id());
                    fs::write(path.join(".owner"), &owner).expect("write ownership marker");
                    return Self { path, owner };
                }
                Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("create unique temp fixture root: {error}"),
            }
        }
        panic!("could not create a unique temp fixture root");
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn write(&self, relative: &str, bytes: &[u8]) {
        let path = self.path.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent dir");
        }
        fs::write(&path, bytes).expect("write synthetic fixture");
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let Ok(resolved) = fs::canonicalize(&self.path) else {
            return;
        };
        if resolved != self.path {
            return;
        }
        let Ok(base) = fs::canonicalize(std::env::temp_dir()) else {
            return;
        };
        if resolved.parent() != Some(base.as_path()) {
            return;
        }
        let Some(name) = resolved.file_name().and_then(|name| name.to_str()) else {
            return;
        };
        if !name.starts_with(TEMP_PREFIX) {
            return;
        }
        let Ok(owner) = fs::read_to_string(resolved.join(".owner")) else {
            return;
        };
        if owner != self.owner {
            return;
        }
        remove_owned_tree(&resolved);
        let _ = fs::remove_dir(&resolved);
    }
}

/// Remove entries without ever descending through a symlink. Only called on a
/// root whose canonical path and ownership marker were verified by `Drop`.
fn remove_owned_tree(root: &Path) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            remove_owned_tree(&path);
            let _ = fs::remove_dir(&path);
        } else if file_type.is_symlink() {
            if fs::remove_file(&path).is_err() {
                let _ = fs::remove_dir(&path);
            }
        } else {
            let _ = fs::remove_file(&path);
        }
    }
}

fn unique_absent_path(label: &str) -> PathBuf {
    let base = std::env::temp_dir();
    for _ in 0..128 {
        let seq = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let candidate = base.join(format!(
            "{TEMP_PREFIX}absent-{}-{seq}-{label}",
            std::process::id()
        ));
        if fs::symlink_metadata(&candidate).is_err() {
            return candidate;
        }
    }
    panic!("could not find an absent temp path");
}

fn synthetic_profile(dataset: &str, version: &str, build: &str, files: &[(&str, &[u8])]) -> String {
    let pins = files
        .iter()
        .map(|(file, bytes)| {
            format!(
                "\"{file}\":{{\"sha256\":\"{}\",\"size\":{}}}",
                fixture_guard::sha256_hex(bytes),
                bytes.len()
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "{{\"dataset\":\"{dataset}\",\"version\":\"{version}\",\"build\":{build},\"files\":{{{pins}}}}}"
    )
}

fn pb1_profile(files: &[(&str, &[u8])]) -> String {
    synthetic_profile("pb1-historical", "pb1-historical", "null", files)
}

fn pb2_profile(files: &[(&str, &[u8])]) -> String {
    synthetic_profile("pb2", "78f82a89", "27538155", files)
}

#[test]
fn missing_environment_fails_closed() {
    let name = "SLRUSTED_FIXTURE_CONTROL_MISSING_ENV";
    match try_admit_with_lookup(Dataset::Pb2, name, |_| None) {
        Err(AdmissionError::MissingEnvironment { env }) => assert_eq!(env, name),
        other => panic!("missing env must not admit: {other:?}"),
    }
}

#[test]
fn empty_environment_fails_closed() {
    let name = "SLRUSTED_FIXTURE_CONTROL_EMPTY_ENV";
    match try_admit_with_lookup(Dataset::Pb2, name, |_| Some(OsString::new())) {
        Err(AdmissionError::MissingEnvironment { env }) => assert_eq!(env, name),
        other => panic!("empty env must not admit: {other:?}"),
    }
}

#[test]
fn missing_root_fails_closed() {
    let absent = unique_absent_path("missing-root");
    match admit_root(Dataset::Pb2, &absent) {
        Err(AdmissionError::MissingRoot { .. }) => {}
        other => panic!("absent root must not admit: {other:?}"),
    }
}

#[test]
fn implicit_repo_data_root_is_refused() {
    // Even if a checkout has a PB1-bearing ../../data, naming that path must not
    // turn the implicit fallback into an admitted root. This calls the
    // production `admit_root` entry point, not a synthetic profile shortcut.
    let implicit = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    match admit_root(Dataset::Pb1Historical, &implicit) {
        Err(AdmissionError::ImplicitRoot { .. }) => {}
        other => panic!("implicit ../../data root must be refused: {other:?}"),
    }
}

#[test]
fn empty_root_fails_against_production_pb1_profile() {
    let temp = TempRoot::new("production-missing-pin");
    match admit_root(Dataset::Pb1Historical, temp.path()) {
        Err(AdmissionError::MissingFile { file }) => {
            assert_eq!(file, "schema/schema.json");
        }
        other => panic!("empty root must not satisfy the production profile: {other:?}"),
    }
}

#[test]
fn empty_root_fails_against_production_pb2_profile() {
    // The committed PB2 profile is the only source of the production PB2
    // version/build/pin contract. Exercise its parse and identity check through
    // `admit_root`, not a synthetic profile, so a malformed or retargeted
    // committed profile is refused before any PB2 root could be admitted.
    let temp = TempRoot::new("production-pb2-missing-pin");
    match admit_root(Dataset::Pb2, temp.path()) {
        Err(AdmissionError::MissingFile { file }) => {
            assert_eq!(file, "schema/schema.json");
        }
        other => panic!("empty root must not satisfy the PB2 production profile: {other:?}"),
    }
}

#[test]
fn pb1_shaped_root_is_refused_for_pb2_intent() {
    let temp = TempRoot::new("cross");
    temp.write("schema/schema.json", b"pb1-schema");
    let pb1 = pb1_profile(&[("schema/schema.json", b"pb1-schema")]);
    let pb2 = pb2_profile(&[("schema/schema.json", b"pb2-schema")]);
    match admit_with_profiles(Dataset::Pb2, temp.path(), &pb2, &pb1) {
        Err(AdmissionError::WrongDataset { expected, found }) => {
            assert_eq!(expected, Dataset::Pb2);
            assert_eq!(found, Dataset::Pb1Historical);
        }
        other => panic!("PB1-shaped root must not satisfy PB2 intent: {other:?}"),
    }
}

#[test]
fn changed_content_after_admission_is_refused() {
    let temp = TempRoot::new("changed");
    temp.write("schema/schema.json", b"schema-ok");
    temp.write("world/items.json", b"items-good");
    let profile = pb1_profile(&[
        ("schema/schema.json", b"schema-ok"),
        ("world/items.json", b"items-good"),
    ]);
    let other = pb2_profile(&[("schema/schema.json", b"pb2-schema")]);
    let admitted = admit_with_profiles(Dataset::Pb1Historical, temp.path(), &profile, &other)
        .expect("synthetic root should initially be admitted");
    assert_eq!(admitted.dataset(), Dataset::Pb1Historical);

    // Same length, different bytes: corruption is detected by SHA-256. A second
    // admission must revalidate rather than trust a cached success.
    temp.write("world/items.json", b"items-evil");
    match admit_with_profiles(Dataset::Pb1Historical, temp.path(), &profile, &other) {
        Err(AdmissionError::HashMismatch { file, .. }) => {
            assert_eq!(file, "world/items.json");
        }
        other => panic!("changed content must not admit: {other:?}"),
    }
}

#[test]
fn missing_pinned_file_fails_closed() {
    let temp = TempRoot::new("missing-file");
    temp.write("schema/schema.json", b"schema-ok");
    let profile = pb1_profile(&[
        ("schema/schema.json", b"schema-ok"),
        ("world/items.json", b"items"),
    ]);
    let other = pb2_profile(&[("schema/schema.json", b"pb2-schema")]);
    match admit_with_profiles(Dataset::Pb1Historical, temp.path(), &profile, &other) {
        Err(AdmissionError::MissingFile { file }) => assert_eq!(file, "world/items.json"),
        other => panic!("missing pinned file must not admit: {other:?}"),
    }
}

#[test]
fn wrong_version_build_and_truncation_alias_fail_closed() {
    let temp = TempRoot::new("identity");
    temp.write("schema/schema.json", b"pb2-schema");
    let other = pb1_profile(&[("schema/schema.json", b"pb1-schema")]);
    let cases = [
        ("78f82a89", "27538154"),
        ("00000000", "27538155"),
        // u32::MAX + 1 + PB2_BUILD: truncating to u32 would alias the real build.
        ("78f82a89", "4318805971"),
        ("78f82a89", "18446744073709551615"),
    ];
    for (version, build) in cases {
        let profile = synthetic_profile(
            "pb2",
            version,
            build,
            &[("schema/schema.json", b"pb2-schema")],
        );
        match admit_with_profiles(Dataset::Pb2, temp.path(), &profile, &other) {
            Err(AdmissionError::ProfileInvalid { .. }) => {}
            other => panic!("bad build/version must not admit: {other:?}"),
        }
    }
}

#[test]
fn unsafe_pin_names_are_refused_before_access() {
    let temp = TempRoot::new("unsafe-pin");
    let other = pb2_profile(&[("schema/schema.json", b"pb2-schema")]);
    let mut pins = vec!["../escape", "world/../../escape", "/absolute/pin"];
    if cfg!(windows) {
        pins.push("C:/absolute/pin");
    }
    for pin in pins {
        let profile = pb1_profile(&[("schema/schema.json", b"schema-ok"), (pin, b"escape")]);
        match admit_with_profiles(Dataset::Pb1Historical, temp.path(), &profile, &other) {
            Err(AdmissionError::ProfileInvalid { .. }) => {}
            other => panic!("unsafe pin {pin:?} must be refused at profile parse: {other:?}"),
        }
    }
}

#[cfg(unix)]
#[test]
fn symlink_pin_escaping_root_is_refused() {
    let temp = TempRoot::new("symlink-root");
    let outside = TempRoot::new("symlink-outside");
    temp.write("schema/schema.json", b"schema-ok");
    outside.write("items.json", b"outside-items");
    std::os::unix::fs::symlink(outside.path(), temp.path().join("world"))
        .expect("create escaping symlink");
    let profile = pb1_profile(&[
        ("schema/schema.json", b"schema-ok"),
        ("world/items.json", b"outside-items"),
    ]);
    let other = pb2_profile(&[("schema/schema.json", b"pb2-schema")]);
    match admit_with_profiles(Dataset::Pb1Historical, temp.path(), &profile, &other) {
        Err(AdmissionError::UnsafePin { file, .. }) => assert_eq!(file, "world/items.json"),
        other => panic!("symlink pin escaping root must be refused: {other:?}"),
    }
}

#[test]
fn pb2_root_is_labeled_diagnostic_only() {
    let basis = Dataset::Pb2.admission_basis();
    assert!(basis.contains("independent_pair_admission=false"));
    assert!(basis.contains("not authoritative FullParity"));
    assert!(
        Dataset::Pb2
            .to_string()
            .contains("not authoritative FullParity")
    );

    let temp = TempRoot::new("pb2-label");
    temp.write("schema/schema.json", b"pb2-schema");
    let profile = pb2_profile(&[("schema/schema.json", b"pb2-schema")]);
    let other = pb1_profile(&[("schema/schema.json", b"pb1-schema")]);
    let root = admit_with_profiles(Dataset::Pb2, temp.path(), &profile, &other)
        .expect("synthetic PB2-shaped root");
    assert_eq!(root.dataset(), Dataset::Pb2);
    assert!(
        root.admission_basis()
            .contains("independent_pair_admission=false")
    );
    assert!(
        root.admission_basis()
            .contains("not authoritative FullParity")
    );
    assert_eq!(root.admission_basis(), fixture_guard::PB2_ADMISSION_BASIS);
}

#[test]
fn sha256_known_vectors() {
    assert_eq!(
        fixture_guard::sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        fixture_guard::sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        fixture_guard::sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
}
