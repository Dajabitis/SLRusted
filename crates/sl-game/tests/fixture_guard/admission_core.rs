//! Shared implementation of the test-only fixture admission guard.
//!
//! This file is included only by the test-support API modules. It is **test
//! support only** and is not production admission code; it does not make the
//! authoritative A-admission decision for PB2. See `admission.rs` for the public
//! test-support API and the dataset/admission-basis contract.

use std::ffi::OsString;
use std::fmt;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use sha2::{Digest, Sha256};

/// PB2 version token pinned by the diagnostic candidate.
pub const PB2_VERSION: &str = "78f82a89";
/// PB2 Steam build pinned by the diagnostic candidate.
pub const PB2_BUILD: u32 = 27538155;
/// PB1-historical has no PB2 build identifier.
pub const PB1_VERSION: &str = "pb1-historical";
/// PB2 admission is diagnostic-only and must never be reported as FullParity
/// authority.
pub const PB2_DIAGNOSTIC_ONLY: bool = true;
/// Human-readable admission basis for PB2 roots.
pub const PB2_ADMISSION_BASIS: &str = "local diagnostic candidate (independent_pair_admission=false); not authoritative FullParity admission";

/// Which historical dataset a test is written against. This is explicit intent,
/// not something inferred from the root's contents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Dataset {
    /// The pre-PB2 (PB1) fixture set used by the existing historical tests.
    Pb1Historical,
    /// The PB2 build `78f82a89` / Steam build `27538155` diagnostic candidate.
    Pb2,
}

impl Dataset {
    pub fn label(self) -> &'static str {
        match self {
            Dataset::Pb1Historical => "PB1-historical",
            Dataset::Pb2 => "PB2",
        }
    }

    pub fn admission_basis(self) -> &'static str {
        match self {
            Dataset::Pb1Historical => "PB1-historical test fixture set",
            Dataset::Pb2 => PB2_ADMISSION_BASIS,
        }
    }

    fn other(self) -> Dataset {
        match self {
            Dataset::Pb1Historical => Dataset::Pb2,
            Dataset::Pb2 => Dataset::Pb1Historical,
        }
    }

    fn profile_json(self) -> &'static str {
        match self {
            Dataset::Pb1Historical => include_str!("profiles/pb1-historical.json"),
            Dataset::Pb2 => include_str!("profiles/pb2-local-27538155.json"),
        }
    }

    /// The version/build a profile for this intent must declare. PB1 snapshots
    /// predate the PB2 build identifiers, so PB1 is identified by its historical
    /// file hashes and carries a fixed `pb1-historical` version label.
    fn expected_identity(self) -> (&'static str, Option<u32>) {
        match self {
            Dataset::Pb1Historical => ("pb1-historical", None),
            Dataset::Pb2 => ("78f82a89", Some(27538155)),
        }
    }
}

impl fmt::Display for Dataset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Dataset::Pb1Historical => f.write_str("PB1-historical"),
            Dataset::Pb2 => write!(
                f,
                "PB2 local diagnostic candidate (not authoritative FullParity admission)"
            ),
        }
    }
}

/// The only value returned after a complete profile check. Callers read files
/// from this root; the helper itself never reads fixture *content* until every
/// pin in the profile has matched.
#[derive(Debug, Clone)]
pub struct FixtureRoot {
    dataset: Dataset,
    root: PathBuf,
}

impl FixtureRoot {
    pub fn dataset(&self) -> Dataset {
        self.dataset
    }

    pub fn path(&self) -> &Path {
        &self.root
    }

    pub fn join(&self, relative: impl AsRef<Path>) -> PathBuf {
        self.root.join(relative)
    }

    /// How much authority this admission carries. For PB2 this is always the
    /// diagnostic-only basis, never FullParity admission.
    pub fn admission_basis(&self) -> &'static str {
        self.dataset.admission_basis()
    }
}

/// Why admission was refused. All variants are failures; there is no "absent"
/// or "skip" value in this type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdmissionError {
    MissingEnvironment {
        env: String,
    },
    MissingRoot {
        root: PathBuf,
    },
    /// The root resolves to this checkout's implicit `../../data` fallback.
    ImplicitRoot {
        root: PathBuf,
    },
    /// The committed profile is malformed or its identity is not the expected one.
    ProfileInvalid {
        detail: String,
    },
    /// A pin name is absolute/traversal, or a pinned file resolves through a
    /// symlink to a location outside the admitted root.
    UnsafePin {
        file: String,
        detail: String,
    },
    /// The root carries the other dataset's schema pin.
    WrongDataset {
        expected: Dataset,
        found: Dataset,
    },
    MissingFile {
        file: String,
    },
    SizeMismatch {
        file: String,
        expected: u64,
        actual: u64,
    },
    HashMismatch {
        file: String,
        expected: String,
        actual: String,
    },
    Io {
        file: String,
        detail: String,
    },
}

impl fmt::Display for AdmissionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AdmissionError::MissingEnvironment { env } => write!(
                f,
                "fixture admission failed: {env} is not set; an explicit dataset root is required"
            ),
            AdmissionError::MissingRoot { root } => write!(
                f,
                "fixture admission failed: dataset root does not exist or is not a directory: {}",
                root.display()
            ),
            AdmissionError::ImplicitRoot { root } => write!(
                f,
                "fixture admission failed: refusing implicit ../../data root {}; point an explicit env var at the admitted root",
                root.display()
            ),
            AdmissionError::ProfileInvalid { detail } => {
                write!(
                    f,
                    "fixture admission failed: invalid fixture profile: {detail}"
                )
            }
            AdmissionError::UnsafePin { file, detail } => {
                write!(f, "fixture admission failed: unsafe pin {file}: {detail}")
            }
            AdmissionError::WrongDataset { expected, found } => write!(
                f,
                "fixture admission failed: {expected} intent was given a {found} root (dataset cross refused)"
            ),
            AdmissionError::MissingFile { file } => {
                write!(
                    f,
                    "fixture admission failed: pinned file is missing: {file}"
                )
            }
            AdmissionError::SizeMismatch {
                file,
                expected,
                actual,
            } => write!(
                f,
                "fixture admission failed: pinned file has wrong size: {file} (expected {expected}, got {actual})"
            ),
            AdmissionError::HashMismatch {
                file,
                expected,
                actual,
            } => write!(
                f,
                "fixture admission failed: pinned file has wrong SHA-256: {file} (expected {expected}, got {actual})"
            ),
            AdmissionError::Io { file, detail } => {
                write!(
                    f,
                    "fixture admission failed: could not read {file}: {detail}"
                )
            }
        }
    }
}

impl std::error::Error for AdmissionError {}

/// Admit a PB1-historical root, panicking on any refusal. Use this in tests
/// whose assertions require the historical dataset.
pub fn require_pb1(env_var: &str) -> FixtureRoot {
    require(Dataset::Pb1Historical, env_var)
}

/// Admit a PB2 build 78f82a89 / 27538155 root, panicking on any refusal. This is
/// a local diagnostic candidate only, never authoritative FullParity admission.
pub fn require_pb2(env_var: &str) -> FixtureRoot {
    require(Dataset::Pb2, env_var)
}

fn require(dataset: Dataset, env_var: &str) -> FixtureRoot {
    match try_admit(dataset, env_var) {
        Ok(root) => root,
        Err(error) => panic!("{error}"),
    }
}

/// Fail-closed admission returning a typed error instead of panicking.
pub fn try_admit(dataset: Dataset, env_var: &str) -> Result<FixtureRoot, AdmissionError> {
    try_admit_with_lookup(dataset, env_var, |name| std::env::var_os(name))
}

/// Pure environment-lookup form of [`try_admit`]. The caller supplies the
/// lookup, so tests do not mutate process-wide environment variables.
pub fn try_admit_with_lookup(
    dataset: Dataset,
    env_var: &str,
    lookup: impl FnOnce(&str) -> Option<OsString>,
) -> Result<FixtureRoot, AdmissionError> {
    let raw = lookup(env_var).ok_or_else(|| AdmissionError::MissingEnvironment {
        env: env_var.to_string(),
    })?;
    if raw.is_empty() {
        return Err(AdmissionError::MissingEnvironment {
            env: env_var.to_string(),
        });
    }
    admit_root(dataset, Path::new(&raw))
}

/// Fail-closed admission over an explicit root. Every call revalidates the
/// committed profile; no successful admission is cached.
pub fn admit_root(dataset: Dataset, root: &Path) -> Result<FixtureRoot, AdmissionError> {
    admit_root_with(
        dataset,
        root,
        dataset.profile_json(),
        dataset.other().profile_json(),
    )
}

/// Shared admission path: implicit-root guard, root check, profile identity,
/// pin-path safety, and hash/size validation. The production functions above
/// supply the committed profiles; the test entry point below passes synthetic
/// profiles through this exact path so guards can be exercised without game
/// data.
fn admit_root_with(
    dataset: Dataset,
    root: &Path,
    profile_json: &str,
    other_profile_json: &str,
) -> Result<FixtureRoot, AdmissionError> {
    let absolute = absolutize(root);
    if is_implicit_data_root(&absolute) {
        return Err(AdmissionError::ImplicitRoot { root: absolute });
    }
    if !absolute.is_dir() {
        return Err(AdmissionError::MissingRoot { root: absolute });
    }
    let canonical_root =
        std::fs::canonicalize(&absolute).map_err(|_| AdmissionError::MissingRoot {
            root: absolute.clone(),
        })?;
    let profile = parse_profile(profile_json)?;
    let other_profile = parse_profile(other_profile_json)?;
    validate_profile_root(dataset, &canonical_root, &profile, &other_profile)?;
    Ok(FixtureRoot {
        dataset,
        root: canonical_root,
    })
}

/// Test-only entry point for deterministic controls. It calls the same
/// `admit_root_with` used by production admission, passing synthetic profiles so
/// corrupt/missing/cross-intent roots can be built without game data. It does
/// not bypass the implicit-root, path-safety, identity, size, or hash guards.
#[cfg(test)]
#[doc(hidden)]
pub fn admit_with_profiles(
    dataset: Dataset,
    root: &Path,
    profile_json: &str,
    other_profile_json: &str,
) -> Result<FixtureRoot, AdmissionError> {
    admit_root_with(dataset, root, profile_json, other_profile_json)
}

fn parse_profile(json: &str) -> Result<Profile, AdmissionError> {
    let value: serde_json::Value =
        serde_json::from_str(json).map_err(|error| AdmissionError::ProfileInvalid {
            detail: format!("profile is not valid JSON: {error}"),
        })?;
    let dataset = match value.get("dataset").and_then(|v| v.as_str()) {
        Some("pb1-historical") => Dataset::Pb1Historical,
        Some("pb2") => Dataset::Pb2,
        other => {
            return Err(AdmissionError::ProfileInvalid {
                detail: format!("unknown or missing dataset: {other:?}"),
            });
        }
    };
    let version = value
        .get("version")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    let build = match value.get("build") {
        None => None,
        Some(v) if v.is_null() => None,
        Some(v) => {
            let raw = v.as_u64().ok_or_else(|| AdmissionError::ProfileInvalid {
                detail: "profile build must be an unsigned integer or null".to_string(),
            })?;
            let build = u32::try_from(raw).map_err(|_| AdmissionError::ProfileInvalid {
                detail: format!("profile build {raw} does not fit in u32"),
            })?;
            Some(build)
        }
    };
    let (expected_version, expected_build) = dataset.expected_identity();
    if version != expected_version || build != expected_build {
        return Err(AdmissionError::ProfileInvalid {
            detail: format!(
                "{dataset} profile declares version={version:?} build={build:?}; expected version={expected_version:?} build={expected_build:?}"
            ),
        });
    }
    let files_value = value
        .get("files")
        .and_then(|v| v.as_object())
        .ok_or_else(|| AdmissionError::ProfileInvalid {
            detail: "profile has no files object".to_string(),
        })?;
    let mut files = Vec::with_capacity(files_value.len());
    for (file, pin) in files_value {
        validate_pin_name(file)?;
        let sha256 = pin
            .get("sha256")
            .and_then(|v| v.as_str())
            .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or_else(|| AdmissionError::ProfileInvalid {
                detail: format!("{file}: sha256 must be 64 hex digits"),
            })?
            .to_ascii_lowercase();
        let size = pin.get("size").and_then(|v| v.as_u64()).ok_or_else(|| {
            AdmissionError::ProfileInvalid {
                detail: format!("{file}: size must be an unsigned integer"),
            }
        })?;
        files.push(Pin {
            file: file.clone(),
            sha256,
            size,
        });
    }
    if files.is_empty() {
        return Err(AdmissionError::ProfileInvalid {
            detail: "profile has no pinned files".to_string(),
        });
    }
    if !files.iter().any(|pin| pin.file == "schema/schema.json") {
        return Err(AdmissionError::ProfileInvalid {
            detail: "profile must pin schema/schema.json as its dataset identity".to_string(),
        });
    }
    files.sort_by(|a, b| a.file.cmp(&b.file));
    Ok(Profile { dataset, files })
}

fn validate_pin_name(file: &str) -> Result<(), AdmissionError> {
    let components_are_normal = Path::new(file)
        .components()
        .all(|component| matches!(component, Component::Normal(_)));
    if file.is_empty() || !components_are_normal {
        return Err(AdmissionError::ProfileInvalid {
            detail: format!(
                "pin path {file:?} must be a relative path of normal components (no absolute paths or traversal)"
            ),
        });
    }
    Ok(())
}

#[derive(Debug)]
struct Pin {
    file: String,
    sha256: String,
    size: u64,
}

#[derive(Debug)]
struct Profile {
    dataset: Dataset,
    files: Vec<Pin>,
}

fn validate_profile_root(
    dataset: Dataset,
    canonical_root: &Path,
    profile: &Profile,
    other_profile: &Profile,
) -> Result<(), AdmissionError> {
    if profile.dataset != dataset || other_profile.dataset == dataset {
        return Err(AdmissionError::ProfileInvalid {
            detail: "profile dataset does not match the requested intent".to_string(),
        });
    }

    // Refuse the opposite dataset by its schema identity before reporting a
    // generic hash mismatch. This is the PB1-vs-PB2 cross guard. The root's
    // schema is resolved through the same inside-root path check used for pins.
    if let Some(other_schema) = other_profile
        .files
        .iter()
        .find(|pin| pin.file == "schema/schema.json")
        && let Ok(schema_path) = canonical_pin_path(canonical_root, "schema/schema.json")
        && let Ok(actual) = sha256_hex_file(&schema_path)
        && actual == other_schema.sha256
    {
        return Err(AdmissionError::WrongDataset {
            expected: dataset,
            found: other_profile.dataset,
        });
    }

    for pin in &profile.files {
        let resolved = canonical_pin_path(canonical_root, &pin.file)?;
        let metadata = std::fs::metadata(&resolved).map_err(|_| AdmissionError::MissingFile {
            file: pin.file.clone(),
        })?;
        if !metadata.is_file() {
            return Err(AdmissionError::MissingFile {
                file: pin.file.clone(),
            });
        }
        if metadata.len() != pin.size {
            return Err(AdmissionError::SizeMismatch {
                file: pin.file.clone(),
                expected: pin.size,
                actual: metadata.len(),
            });
        }
        let actual = sha256_hex_file(&resolved).map_err(|error| AdmissionError::Io {
            file: pin.file.clone(),
            detail: error.to_string(),
        })?;
        if actual != pin.sha256 {
            return Err(AdmissionError::HashMismatch {
                file: pin.file.clone(),
                expected: pin.sha256.clone(),
                actual,
            });
        }
    }
    Ok(())
}

/// Resolve a pinned path and require the canonical target to stay inside the
/// admitted root. Absolute/traversal pin names are rejected earlier, at profile
/// parse time; this catches symlinks and other reparse points that escape root.
fn canonical_pin_path(root: &Path, file: &str) -> Result<PathBuf, AdmissionError> {
    let candidate = root.join(file);
    let resolved = std::fs::canonicalize(&candidate).map_err(|_| AdmissionError::MissingFile {
        file: file.to_string(),
    })?;
    if !resolved.starts_with(root) {
        return Err(AdmissionError::UnsafePin {
            file: file.to_string(),
            detail: format!(
                "resolves to {}, outside admitted root {}",
                resolved.display(),
                root.display()
            ),
        });
    }
    Ok(resolved)
}

fn implicit_data_root() -> PathBuf {
    absolutize(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("data"),
    )
}

fn is_implicit_data_root(root: &Path) -> bool {
    let implicit = implicit_data_root();
    if same_path(root, &implicit) {
        return true;
    }
    match (
        std::fs::canonicalize(root),
        std::fs::canonicalize(&implicit),
    ) {
        (Ok(left), Ok(right)) => same_path(&left, &right),
        _ => false,
    }
}

fn same_path(left: &Path, right: &Path) -> bool {
    if cfg!(windows) {
        let left = left
            .to_string_lossy()
            .replace('/', "\\")
            .to_ascii_lowercase();
        let right = right
            .to_string_lossy()
            .replace('/', "\\")
            .to_ascii_lowercase();
        left == right
    } else {
        left == right
    }
}

fn absolutize(path: &Path) -> PathBuf {
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(path)
    };
    let mut normalized = PathBuf::new();
    for component in joined.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !normalized.pop() {
                    normalized.push("..");
                }
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    normalized
}

/// Return the lowercase hex SHA-256 of `data`.
pub fn sha256_hex(data: &[u8]) -> String {
    hex_encode(&Sha256::digest(data))
}

fn sha256_hex_file(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex_encode(&hasher.finalize()))
}

fn hex_encode(bytes: &[u8]) -> String {
    use std::fmt::Write as _;

    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}
