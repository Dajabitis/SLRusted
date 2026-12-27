//! The colour of a console line that was logged without one. The original server colours few of
//! its lines; this follows the same meanings (red for errors, yellow for warnings, dark cyan
//! for shutdown, cyan for the Central Server) for everything SLRusted prints.

use std::net::SocketAddr;
use std::time::{Duration, Instant};

use sl_console::{ConsoleColor, Level, SERVER};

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
    "server started in ",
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

/// Lines for the log file only: how the server was put together, and every packet's outcome.
const FILE_ONLY: &[&str] = &[
    "app folder: ",
    "cached central server token key",
    "collision world: ",
    "config ",
    "config files loaded from ",
    "created ",
    "door ",
    "door panels: ",
    "explicit toml settings ",
    "generated ",
    "hitbox locomotion captures ",
    "loaded ",
    "no translations/",
    "preauthenticated ",
    "rapier",
    "round restart removed ",
    "scp-173 (connection ",
    "scp-173's gate ",
    "spawned ",
    "translations loaded from ",
    "world data extracted ",
];

/// Counts of what the map has, such as "974 CASSIE lines".
const FILE_ONLY_COUNTS: &[&str] = &[
    " admin toy prefabs",
    " cassie lines",
    " elevator chambers",
    " firearms",
    " relative positioning waypoints",
    " speakers",
    " throwable grenades",
];

/// Whether a line is a detail that the screen does without. Errors never are.
pub fn is_detail(text: &str) -> bool {
    // The screen has `Visit`'s lines instead.
    if is_join(text) {
        return true;
    }
    let lower = text.to_ascii_lowercase();
    if default_color(text) == ConsoleColor::Red || lower.contains("invalid value") {
        return false;
    }
    if lower.starts_with("rejected connection") {
        return lower.ends_with("(reason 13)");
    }
    if let Some(rest) = lower.strip_prefix("connection ") {
        return !rest.contains("malformed") && !rest.contains("invalid ");
    }
    FILE_ONLY.iter().any(|start| lower.starts_with(start))
        || lower.contains(" shared mesh variants, ")
        || lower.starts_with(|c: char| c.is_ascii_digit())
            && FILE_ONLY_COUNTS.iter().any(|end| lower.ends_with(end))
}

/// The part of the server that a source file of this crate belongs to.
pub fn file_source(file: &str) -> &'static str {
    let file = file.replace('\\', "/");
    let path = file
        .rsplit_once("slrusted/src/")
        .map_or("", |(_, path)| path);
    match path {
        "central_listing.rs" => "Central",
        "monitor_telemetry.rs" => "Monitor",
        "tick_runtime.rs" => "Runtime",
        _ if path.starts_with("slforge") => "SLForge",
        _ => SERVER,
    }
}

const AUTH: &[&str] = &[
    "Player ",
    "Nickname of ",
    "preauthenticated ",
    "rejected connection ",
    "offline mode: ",
    "Central Server ",
    "cached Central Server ",
    "no cached Central Server ",
    "getting the Central Server key ",
    "could not cache the token key",
    "could not start the Central Server ",
    "reading the ban lists failed",
];

const NETWORK: &[&str] = &[
    "listening on ",
    "network shutdown",
    "experimental network ",
    "metrics endpoint ",
    "Redirecting players ",
    "Dropped ",
    "Query ",
];

const CONFIG: &[&str] = &[
    "config ",
    "config_",
    "config reload",
    "Config files loaded ",
    "Configuration ",
    "Explicit TOML settings ",
    "Error during copying config file",
    "-configpath ",
    "app folder: ",
    "created ",
    "loaded ",
    "permissions reload",
    "translations ",
    "Translations ",
    "no Translations/",
];

const MAP: &[&str] = &[
    "map ",
    "generated ",
    "spawned ",
    "bound ",
    "door ",
    "door panels: ",
    "collision ",
    "could not start the collision ",
    "chopper ",
    "hitbox ",
    "holiday objects ",
    "reloading Facility",
    "round restart removed ",
    "world data ",
    "world/",
    "LCZ decontamination ",
    "no colliders ",
    "no elevators ",
    "no template ",
    "no world/",
    "no CASSIE ",
    "no LCZ ",
    "no Alpha ",
];

/// Lines about a connection itself; the others are about what its player does.
const CONNECTION: &[&str] = &[
    " from ",
    " disconnected",
    " asked for ",
    " malformed ",
    " invalid ",
    " sent ",
    " called ",
];

/// The part of the server that one of its lines is about, such as `Server.Auth`. It goes by how a
/// line starts, where no player's name can be.
pub fn server_part(text: &str) -> &'static str {
    let starts = |words: &[&str]| words.iter().any(|word| text.starts_with(word));
    if is_join(text) {
        return "Server.Players";
    }
    if text.starts_with("connection ") {
        return match CONNECTION.iter().any(|word| text.contains(word)) {
            true => "Server.Network",
            false => "Server.Players",
        };
    }
    // Everything a user id starts: who authenticated, joined and left.
    let endpoint = text.split_once(' ').and_then(|(_, rest)| {
        let (action, _) = rest.split_once(" from endpoint ")?;
        Some(action)
    });
    if starts(AUTH) || matches!(endpoint, Some("authenticated" | "joined" | "disconnected")) {
        return "Server.Auth";
    }
    if starts(NETWORK) {
        return "Server.Network";
    }
    if starts(CONFIG) {
        return "Server.Config";
    }
    let count = text.starts_with(|c: char| c.is_ascii_digit())
        && FILE_ONLY_COUNTS
            .iter()
            .any(|end| text.to_ascii_lowercase().ends_with(end));
    if starts(MAP) || count {
        return "Server.Map";
    }
    SERVER
}

/// The part of the server that a `log` record comes from, by its module. `None` for libraries.
fn module_source(module: &str) -> Option<&'static str> {
    let (name, path) = module.split_once("::").unwrap_or((module, ""));
    Some(match name {
        "slrusted" if path.starts_with("slforge") => "SLForge",
        "slrusted" => SERVER,
        "slforge_host" | "slforge_modules" => "SLForge",
        "sl_map_editor" => "MapEditor",
        "sl_game" if path.starts_with("session::map_") => "MapEditor",
        "sl_game" => "Game",
        "sl_physics" => "Physics",
        "sl_net" | "litenet" | "mirror_proto" => "Network",
        "sl_auth" => "Auth",
        "sl_admin" => "Admin",
        "sl_config" => "Config",
        "sl_world" => "World",
        _ => return None,
    })
}

/// The source, level and text of a line from a C# plugin or its host: `[SLForge:<plugin>] INFO:
/// text` from a plugin's `Log`, `SLForge: text` from the host, and anything a plugin prints.
pub fn managed_line(line: &str) -> (&str, Level, &str) {
    let logged = line.strip_prefix("[SLForge").and_then(|rest| {
        let (plugin, rest) = rest.split_once("] ")?;
        let (level, text) = rest.split_once(": ")?;
        let level = match level {
            "DEBUG" => Level::Debug,
            "INFO" => Level::Info,
            "WARN" => Level::Warn,
            "ERROR" => Level::Error,
            _ => return None,
        };
        let plugin = plugin.strip_prefix(':').filter(|id| !id.is_empty());
        Some((plugin.unwrap_or("SLForge"), level, text))
    });
    logged.unwrap_or_else(|| {
        let text = line.strip_prefix("SLForge: ").unwrap_or(line);
        ("SLForge", Level::of(default_color(text)), text)
    })
}

/// Takes what the other crates log with the `log` macros.
pub struct CrateLogs;

impl log::Log for CrateLogs {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        module_source(metadata.target()).is_some()
    }

    fn log(&self, record: &log::Record) {
        let Some(source) = module_source(record.target()) else {
            return;
        };
        let (level, color) = match record.level() {
            log::Level::Error => (Level::Error, ConsoleColor::Red),
            log::Level::Warn => (Level::Warn, ConsoleColor::Yellow),
            log::Level::Info => (Level::Info, ConsoleColor::Gray),
            log::Level::Debug | log::Level::Trace => (Level::Debug, ConsoleColor::DarkGray),
        };
        crate::log_entry(source, level, &record.args().to_string(), color);
    }

    fn flush(&self) {}
}

/// How long the server took to start, for people: "1 s 234 ms".
pub fn seconds_and_millis(time: std::time::Duration) -> String {
    format!("{} s {} ms", time.as_secs(), time.subsec_millis())
}

/// A player's stay on the server, for the lines about who came and went. The name comes last, so
/// that it cannot pass for another part of the line.
pub struct Visit {
    user_id: String,
    address: String,
    name: String,
    since: Instant,
}

impl Visit {
    pub fn new(name: &str, user_id: &str, address: Option<&SocketAddr>) -> Self {
        Self {
            user_id: user_id.to_owned(),
            address: address_text(address),
            name: name.to_owned(),
            since: Instant::now(),
        }
    }

    pub fn joined(&self, players: usize, slots: u16) -> String {
        format!(
            "{} joined from endpoint {}. Players: {players}/{slots}. Nickname: {}.",
            self.user_id, self.address, self.name
        )
    }

    pub fn left(&self, players: usize, slots: u16) -> String {
        let time = duration(self.since.elapsed());
        format!(
            "{} disconnected from endpoint {}. Time on the server: {time}. \
             Players: {players}/{slots}. Nickname: {}.",
            self.user_id, self.address, self.name
        )
    }
}

/// Someone who connected, but was gone before they were in the game.
pub fn left_early(user_id: Option<&str>, address: Option<&SocketAddr>) -> String {
    format!(
        "{} disconnected from endpoint {} before joining.",
        user_id.unwrap_or("Unknown"),
        address_text(address)
    )
}

pub fn address_text(address: Option<&SocketAddr>) -> String {
    address.map_or_else(|| "?".to_owned(), SocketAddr::to_string)
}

/// "1 h 5 min 3 s", without leading zero parts.
fn duration(time: Duration) -> String {
    let seconds = time.as_secs();
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    match (hours, minutes) {
        (0, 0) => format!("{seconds} s"),
        (0, _) => format!("{minutes} min {seconds} s"),
        _ => format!("{hours} h {minutes} min {seconds} s"),
    }
}

/// The Central Server reached this server and got the right answer. The protocol sends that
/// answer as a rejection, `VerificationAccepted`.
pub const VERIFICATION_PASSED: &str =
    "The Central Server has checked this server. Its answer comes here within 5 minutes.";

/// `RejectionReason` in words.
pub fn rejection(reason: u8) -> &'static str {
    match reason {
        1 => "the server is full",
        2 => "invalid token",
        3 => "other game version",
        4 => "malformed request",
        5 => "authentication required",
        6 => "banned",
        7 => "not on the whitelist",
        8 => "globally banned",
        9 => "blocked country",
        11 => "expired authentication",
        12 => "too many attempts",
        13 => "asked to solve the challenge",
        14 | 15 => "wrong challenge answer",
        17 => "asked to wait",
        19 => "wrong verification challenge",
        20 => "refused by the Central Server",
        _ => "other reason",
    }
}

pub fn default_color(text: &str) -> ConsoleColor {
    if is_join(text) {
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
            ("disabled: no host", Red),
            ("generated 118 rooms, spawned 597 map objects", Gray),
        ] {
            assert_eq!(default_color(line), color, "{line}");
        }
    }

    #[test]
    fn the_screen_keeps_what_an_operator_needs() {
        for line in [
            "slrusted 0.1.0-alpha.5 (0387a46c)",
            "map seed 651661062",
            "offline mode: players are not authenticated",
            "listening on UDP 0.0.0.0:7777 (20 slots, tickrate 60)",
            "Server started in 0 s 621 ms",
            "connection 1: malformed SSSClientResponse (3 bytes), disconnecting",
            "rejected connection from 127.0.0.1:1: banned (reason 6)",
            "config reload failed, keeping the current settings: x",
            "collision world not loaded: no such file",
            "config_gameplay.txt: invalid value for 'max_players', using the default",
            "SCP-953 terminal physics unavailable: x. Run tools/x.py",
            "demo map has been loaded! (9 objects)",
            "greenfield managed routes: 5",
            "cost witness/round-post: calls=1",
        ] {
            assert!(!is_detail(line), "{line}");
        }
        for line in [
            "config map_seed: 0 (source: slrusted.toml)",
            "collision world: 13603 colliders, 451694 triangles (468 ms)",
            "974 CASSIE lines",
            "12 keycards, 14 firearms",
            "12630 map colliders, 775 shared mesh variants, 53 pickup/projectile prototypes, 0 skipped shapes",
            "20 elevator chambers",
            "generated 118 rooms, spawned 597 map objects",
            "preauthenticated 7656@steam from 127.0.0.1:1",
            "connection 1 from 127.0.0.1:1",
            "player 2 joined on connection 1 (net id 838)",
            "connection 1 (127.0.0.1:1) disconnected",
            "connection 1: elevator rejected",
            "connection 1: door interaction Ignored",
            "connection 1 holds item 15 (serial 172)",
            "rejected connection from 127.0.0.1:1 (reason 13)",
            "SCP-173 (connection -2) has 1 observers",
            "SCP-173's gate unlocked (0 opened)",
        ] {
            assert!(is_detail(line), "{line}");
        }
    }

    #[test]
    fn lines_are_named_after_the_code_they_come_from() {
        for (file, source) in [
            (
                "crates/slrusted/src/slforge/greenfield/events.rs",
                "SLForge",
            ),
            ("crates\\slrusted\\src\\slforge.rs", "SLForge"),
            ("crates/slrusted/src/central_listing.rs", "Central"),
            ("crates/slrusted/src/main.rs", "Server"),
        ] {
            assert_eq!(file_source(file), source, "{file}");
        }
        assert_eq!(file_source(file!()), "Server");
        for (module, source) in [
            ("sl_game::session::map_objects::lockers", Some("MapEditor")),
            ("sl_game::elevators", Some("Game")),
            ("sl_map_editor::editor", Some("MapEditor")),
            ("rustls::client", None),
        ] {
            assert_eq!(module_source(module), source, "{module}");
        }
    }

    #[test]
    fn plugin_lines_keep_their_plugin_and_level() {
        for (line, expected) in [
            (
                "[SLForge:AdminTools] INFO: enabled",
                ("AdminTools", Level::Info, "enabled"),
            ),
            ("[SLForge] WARN: a: b", ("SLForge", Level::Warn, "a: b")),
            (
                "[SLForge] INFO: Enabled ErrorLog 1.0.0 by Someone",
                (
                    "SLForge",
                    Level::Info,
                    "Enabled ErrorLog 1.0.0 by Someone",
                ),
            ),
            (
                "SLForge: start failed: x",
                ("SLForge", Level::Error, "start failed: x"),
            ),
            ("[SLForge:x", ("SLForge", Level::Info, "[SLForge:x")),
        ] {
            assert_eq!(managed_line(line), expected, "{line}");
        }
    }

    #[test]
    fn start_time_is_in_seconds_and_milliseconds() {
        let time = std::time::Duration::from_micros(1_034_900);
        assert_eq!(seconds_and_millis(time), "1 s 34 ms");
    }

    #[test]
    fn server_lines_name_their_part() {
        for (line, part) in [
            ("Central Server api: token key SHA-256 7810", "Server.Auth"),
            (
                "Player 7656@steam preauthenticated from endpoint 1.2.3.4:5.",
                "Server.Auth",
            ),
            (
                "7656@steam authenticated from endpoint 1.2.3.4:5. Player ID",
                "Server.Auth",
            ),
            ("Nickname of 7656@steam is now map seed.", "Server.Auth"),
            (
                "7656@steam disconnected from endpoint 1.2.3.4:5. Time on the server: 1 s.",
                "Server.Auth",
            ),
            ("connection 1: door interaction Ignored", "Server.Players"),
            ("connection 1 from 1.2.3.4:5", "Server.Network"),
            (
                "listening on UDP 0.0.0.0:7777 (20 slots, tickrate 60)",
                "Server.Network",
            ),
            (
                "config map_seed: 0 (source: slrusted.toml)",
                "Server.Config",
            ),
            ("map seed 107142804", "Server.Map"),
            ("974 CASSIE lines", "Server.Map"),
            ("Server started in 0 s 839 ms", "Server"),
            ("slrusted 0.1.0-alpha.5 (9828ccbf)", "Server"),
        ] {
            assert_eq!(server_part(line), part, "{line}");
            assert!(sl_console::is_server(part));
        }
        assert!(!sl_console::is_server("ServerTools"));
    }

    #[test]
    fn a_visit_says_who_from_where_and_how_long() {
        let address = "10.0.0.1:5".parse().unwrap();
        let mut visit = Visit::new("map seed", "7656@steam", Some(&address));
        assert_eq!(
            visit.joined(1, 20),
            "7656@steam joined from endpoint 10.0.0.1:5. Players: 1/20. Nickname: map seed."
        );
        visit.since -= Duration::from_secs(65);
        assert_eq!(
            visit.left(0, 20),
            "7656@steam disconnected from endpoint 10.0.0.1:5. Time on the server: 1 min 5 s. \
             Players: 0/20. Nickname: map seed."
        );
        assert_eq!(duration(Duration::from_secs(3_723)), "1 h 2 min 3 s");
        assert_eq!(
            left_early(None, None),
            "Unknown disconnected from endpoint ? before joining."
        );
    }
}
