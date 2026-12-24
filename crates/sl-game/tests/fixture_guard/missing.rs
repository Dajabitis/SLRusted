use std::fmt;

/// Optional fixture absence. This is the legacy non-strict helper and it does
/// not admit anything: a missing fixture may skip in a developer run, but under
/// `SLRUSTED_STRICT_FIXTURES=1` it fails. It is never a PASS and it is not a
/// substitute for the fail-closed admission entry points in the full fixture
/// guard, which refuse an absent fixture even outside strict mode.
pub fn missing(input: impl fmt::Display) {
    assert_ne!(
        std::env::var("SLRUSTED_STRICT_FIXTURES").as_deref(),
        Ok("1"),
        "missing fixture under SLRUSTED_STRICT_FIXTURES=1: {input}"
    );
    eprintln!("skipped: missing fixture: {input}");
}
