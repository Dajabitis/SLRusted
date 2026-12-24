//! Minimal test-only fixture-absence helper.
//!
//! Ordinary fixture-backed tests include this module as `fixture_guard` and use
//! only [`missing`]. The full fail-closed admission helper lives in
//! `admission.rs` and is included explicitly by the admission test targets, so
//! tests that only need the legacy absence helper do not compile unused
//! admission API.

#[path = "missing.rs"]
mod missing_impl;

pub use missing_impl::missing;
