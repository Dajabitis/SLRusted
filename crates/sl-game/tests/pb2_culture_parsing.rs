//! PB2 culture-explicit parser contracts for rows 7, 15 and 23.
//!
//! PB2 command paths use `float.TryParse(string, out float)` with the default
//! number styles and the *current thread culture*:
//!
//! - `CommandSystem\Commands\RemoteAdmin\Decontamination\DecontaminationSetTimeCommand.cs:26`
//!   (`decont settime`)
//! - `CommandSystem\Commands\RemoteAdmin\SetGravityCommand.cs:34,39,44` (`setgravity`)
//! - `CommandSystem\Commands\RemoteAdmin\LongerGrappleCommand.cs:39` (`longergrapple`)
//! - `CommandSystem\Commands\RemoteAdmin\StareCommand.cs:41`,
//!   `CommandSystem\Commands\RemoteAdmin\Warhead\SetTimeCommand.cs:27`,
//!   `CommandSystem\Commands\Console\LineDurationCommand.cs:22`
//!   (other RA/console numeric parsing)
//!
//! `TranslationReader.Refresh` (`TranslationReader.cs:79-98`) chooses the first
//! valid `TranslationManifest.InterfaceLocales` entry and assigns
//! `CultureInfo.CurrentCulture` / `CurrentUICulture` on the refresh thread.  The
//! stock PB2 manifest `Translations/en/manifest.json` has
//! `InterfaceLocales = ["en-GB", "en"]` (Sem 2013 ruling,
//! `20261224-2013-sem-contract-rulings.md`), so the stock post-refresh parsing
//! target is **en-GB**.  The tests below pin only finite en-GB spellings through
//! the existing Rust parser APIs.  They do not assume the invariant culture,
//! the Windows/ru-RU host locale, or a comma-to-dot rewrite.  The **actual
//! command-thread culture** and the native Unity/Mono non-finite/overflow
//! behavior both remain HOLD.
//!
//! These tests are data-independent and deliberately do not use a fixture root.

use sl_game::admin::text::{parse_float, parse_float_any};

/// PB2's stock post-refresh culture, from the `InterfaceLocales` manifest
/// selection in `TranslationReader.Refresh` (`TranslationReader.cs:79-98`).
const PB2_STOCK_POST_REFRESH_CULTURE: &str = "en-GB";

/// Settime and setgravity spell finite decimals with `.`, including the
/// negative and whitespace-padded forms used by their PB1/PB2 tests.
#[test]
fn pb2_en_gb_ra_and_settime_decimal_arguments_use_dot_without_normalisation() {
    for (text, expected) in [
        ("2.25", 2.25_f32),
        ("-2.25", -2.25),
        ("-7.5", -7.5),
        ("0.5", 0.5),
        ("1234.5", 1234.5),
        ("  2.25  ", 2.25),
        ("+1.5", 1.5),
        ("1e3", 1000.0),
    ] {
        assert_eq!(
            parse_float(text),
            Some(expected),
            "PB2 {} finite parse of {text:?}",
            PB2_STOCK_POST_REFRESH_CULTURE
        );
    }
}

/// In en-GB a comma is the group separator, never the decimal point.  `1,5`
/// must therefore not turn into `1.5`; the stock Rust parser strips group
/// separators instead of normalising a comma to a dot.
#[test]
fn pb2_en_gb_comma_is_grouping_and_never_becomes_a_decimal_point() {
    assert_eq!(parse_float("1,000"), Some(1_000.0));
    assert_eq!(parse_float("1,234.5"), Some(1_234.5));
    assert_eq!(
        parse_float("1,5"),
        Some(15.0),
        "PB2 {} grouping: 1,5 is fifteen, not one point five",
        PB2_STOCK_POST_REFRESH_CULTURE
    );
    assert_ne!(
        parse_float("1,5"),
        Some(1.5),
        "no comma-to-dot normalisation"
    );
    // The shared RA/console variable parser has the same finite grouping rule.
    assert_eq!(parse_float_any("1,5"), Some(15.0));
    assert_eq!(parse_float_any("2.25"), Some(2.25));
}

/// The selected culture is explicit: do not infer ru-RU (comma decimal),
/// en-US space grouping, or a comma-to-dot fallback from the host machine.
#[test]
fn pb2_en_gb_parsing_is_not_the_host_culture_or_a_space_grouped_locale() {
    // Dot stays the decimal separator even on hosts whose locale uses a comma.
    assert_eq!(parse_float("1.5"), Some(1.5));
    // Space and NBSP grouping used by other cultures is not en-GB input.
    assert_eq!(parse_float("1 5"), None);
    assert_eq!(parse_float("1\u{00a0}5"), None);
    // Non-numeric text still fails closed before reaching any command.
    assert_eq!(parse_float("not-a-number"), None);
    assert_eq!(parse_float("1 2"), None);
}
