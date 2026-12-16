//! Optional in developer runs. A strict release gate must execute the assertions.
use std::fmt::Display;

pub fn missing(input: impl Display) {
    assert_ne!(
        std::env::var("SLRUSTED_STRICT_FIXTURES").as_deref(),
        Ok("1"),
        "missing fixture under SLRUSTED_STRICT_FIXTURES=1: {input}"
    );
    eprintln!("skipped: missing fixture: {input}");
}
