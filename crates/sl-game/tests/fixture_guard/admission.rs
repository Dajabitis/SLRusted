//! Test-only fixture admission for the Parity 49-HOLD work.
//!
//! This module is **test support only**. It is not production admission code and
//! it is not the authoritative A-admission decision for PB2. In particular the
//! PB2 profile names a local diagnostic candidate whose receipt declares
//! `independent_pair_admission:false`; admitting a root here authorizes reading
//! local diagnostic data in a test, nothing more.
//!
//! Dataset intent is explicit (`PB1-historical` or `PB2`) and the caller supplies
//! an explicit root through an environment lookup. There is no implicit
//! `../../data` fallback and no success value for "absent": every refusal is an
//! error. A root must match the committed, non-data profile for that intent
//! before any pinned file is read.
//!
//! The production entry points are [`try_admit`] / [`require_pb1`] /
//! [`require_pb2`] for environment-sourced roots and [`admit_root`] for a root
//! already in hand. Admission validates every call; it does not cache a
//! previous success, so changed content under a root is refused.
//!
//! Usage:
//!
//! ```ignore
//! let root = fixture_guard::require_pb1("SLRUSTED_TEST_DATA");
//! let items = root.join("world/items.json");
//! ```
//!
//! For PB2 tests use `require_pb2("SLRUSTED_TEST_DATA")` (or the route env var).
//! PB2 admission is a local diagnostic candidate only; see
//! [`PB2_ADMISSION_BASIS`].

// The legacy absence helper is shared with the minimal `fixture_guard` module.
#[path = "missing.rs"]
mod missing_impl;
pub use missing_impl::missing;

// Full implementation, kept private. Only the documented test-support API is
// re-exported below; internal helpers and types stay private to this module.
#[path = "admission_core.rs"]
mod core;

#[cfg(test)]
pub use core::admit_with_profiles;
pub use core::{
    AdmissionError, Dataset, FixtureRoot, PB1_VERSION, PB2_ADMISSION_BASIS, PB2_BUILD,
    PB2_DIAGNOSTIC_ONLY, PB2_VERSION, admit_root, require_pb1, require_pb2, sha256_hex, try_admit,
    try_admit_with_lookup,
};
