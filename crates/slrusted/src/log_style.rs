//! The colour of a console line that was logged without one. The original server colours few of
//! its lines; this follows the same meanings (red for errors, yellow for warnings, dark cyan
//! for shutdown, cyan for the Central Server) for everything SLRusted prints.

use sl_console::ConsoleColor;

/// Something is broken or was lost.
const ERRORS: &[&str] = &[
    "error",
    "failed",
    "could not",
    "couldn't",
    "panicked",
    "disabled: ",
    "refresh thread ended",
];

/// The server goes on without something, or turned something down.
const WARNINGS: &[&str] = &[
    "warning",
    "regenerate",
    "unavailable",
    "missing",
    "lacks",
    "no cached",
    "not loaded",
    "not started",
    "not handled",
    "not spawned",
    "not supported",
    "ignored:",
    "dropped",
    "dropping",
    "deferred",
    "refused",
    "rejected",
    "malformed",
    "invalid",
    "unknown action",
    "no map matches",
    "kicked",
    "players are not authenticated",
];

const READY: &[&str] = &[
    "listening on ",
    "waiting for players",
    "new lobby ready",
    "configuration reloaded",
    "translations have been reloaded",
];

const LIFECYCLE: &[&str] = &[
    "shutting down",
    "restarting the server",
    "redirecting players",
    "reloading facility",
    "round restart",
    "network shutdown: ",
    "server has entered the idle",
    "server has exited the idle",
];

/// Startup details, and what players do minute by minute.
const DETAILS: &[&str] = &["config ", "metrics", "rapier", "worker runtime", "door "];

pub fn default_color(text: &str) -> ConsoleColor {
    // Lines with a nickname come first: a player's name must not choose the colour.
    if text.contains(" authenticated as ") || is_join(text) {
        return ConsoleColor::Green;
    }
    let lower = text.to_ascii_lowercase();
    let any = |words: &[&str]| words.iter().any(|word| lower.contains(word));
    let starts = |words: &[&str]| words.iter().any(|word| lower.starts_with(word));
    if starts(LIFECYCLE) {
        return ConsoleColor::DarkCyan;
    }
    // Every client is first turned away with a challenge; the retry gets in.
    if lower.starts_with("rejected connection") && lower.ends_with("(reason 13)") {
        return ConsoleColor::DarkGray;
    }
    if starts(READY) {
        return ConsoleColor::Green;
    }
    // Missing extracted data quotes the I/O error but only turns one feature off.
    if lower.contains("run tools/") {
        return ConsoleColor::Yellow;
    }
    if any(ERRORS) {
        return ConsoleColor::Red;
    }
    // Interactions report outcomes such as "Ignored"; only bad packets are worth a warning.
    let connection = lower.starts_with("connection ");
    if any(WARNINGS) {
        return ConsoleColor::Yellow;
    }
    if connection && lower.ends_with(" disconnected") {
        return ConsoleColor::DarkYellow;
    }
    if lower.starts_with("preauthenticated ") || connection && lower.contains(" from ") {
        return ConsoleColor::Cyan;
    }
    if connection || starts(DETAILS) {
        return ConsoleColor::DarkGray;
    }
    if lower.contains("central server") {
        return ConsoleColor::Cyan;
    }
    if lower.starts_with("slforge") || lower.starts_with("map editor") {
        return ConsoleColor::Magenta;
    }
    if lower.starts_with("slrusted ") || lower.starts_with("map seed ") {
        return ConsoleColor::White;
    }
    ConsoleColor::Gray
}

fn is_join(text: &str) -> bool {
    text.starts_with("player ") && text.contains(" joined on connection ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_lines_get_the_colour_of_their_meaning() {
        use ConsoleColor::*;
        for (line, color) in [
            (
                "listening on UDP 127.0.0.1:7777 (20 slots, tickrate 120)",
                Green,
            ),
            ("player 2 joined on connection 1 (net id 838)", Green),
            ("Central Server api: token key SHA-256 7810", Cyan),
            ("getting the Central Server key failed: timeout", Red),
            (
                "no cached Central Server key for online authentication",
                Yellow,
            ),
            (
                "SCP-953 terminal physics unavailable: No such file (os error 2). Run tools/x.py",
                Yellow,
            ),
            ("rejected connection from 127.0.0.1:1 (reason 13)", DarkGray),
            ("rejected connection from 127.0.0.1:1 (reason 6)", Yellow),
            ("preauthenticated 7656@steam from 127.0.0.1:1", Cyan),
            ("connection 1 from 127.0.0.1:1", Cyan),
            ("connection 1: door interaction Ignored", DarkGray),
            (
                "connection 1: malformed SSSClientResponse (3 bytes), disconnecting",
                Yellow,
            ),
            ("connection 1 (7656@steam) disconnected", DarkYellow),
            ("Shutting down the server...", DarkCyan),
            (
                "network shutdown: 0 bytes outstanding, 0 rejected reliable commands",
                DarkCyan,
            ),
            ("network shutdown failed: timeout", Red),
            ("collision physics build panicked", Red),
            ("config map_seed: 0 (source: slrusted.toml)", DarkGray),
            ("SLForge disabled: no host", Red),
            ("map editor: demo map has been loaded! (9 objects)", Magenta),
            ("generated 118 rooms, spawned 597 map objects", Gray),
        ] {
            assert_eq!(default_color(line), color, "{line}");
        }
    }

    #[test]
    fn a_nickname_does_not_choose_the_colour() {
        for name in ["error", "WARNING", "Shutting down"] {
            let line = format!("7656@steam authenticated as {name:?} (connection 1)");
            assert_eq!(default_color(&line), ConsoleColor::Green);
        }
    }
}
