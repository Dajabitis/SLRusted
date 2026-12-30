//! Local diagnostic trace of role changes (SLRusted; disabled by default).
//!
//! The trace records only data the server already knows locally: a stable connection/player
//! id, the old and new role, a call-site source and reason, the active respawn wave, the round
//! phase, spawn flags and whether the player is eligible for a respawn at the moment of the
//! change. It does not record Steam ids, tokens, IP addresses or any secret.

use std::collections::VecDeque;
use std::fmt::Write as _;

use sl_net::ConnectionId;

use crate::respawn::Wave;
use crate::roles::{role, role_name};

/// A stable local identity, without tokens or network addresses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalId {
    pub net_id: Option<u32>,
    pub player_id: Option<i32>,
    pub conn: ConnectionId,
}

impl LocalId {
    /// Fallback for a player whose handle is not available at the call site.
    pub fn from_conn(conn: ConnectionId) -> Self {
        Self {
            net_id: None,
            player_id: None,
            conn,
        }
    }

    /// `conn:<id>` or `net:<id>/player:<id>/conn:<id>`, never a Steam id or a token.
    pub fn format(&self) -> String {
        match (self.net_id, self.player_id) {
            (Some(net), Some(player)) => format!("net:{net}/player:{player}/conn:{}", self.conn),
            (Some(net), None) => format!("net:{net}/conn:{}", self.conn),
            (None, Some(player)) => format!("player:{player}/conn:{}", self.conn),
            (None, None) => format!("conn:{}", self.conn),
        }
    }
}

/// One recorded role change. `source` and `reason` are stable lowercase identifiers of the
/// call site, so a trace can be compared between the official server and the port.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub at: f64,
    pub id: LocalId,
    pub old_role: i8,
    pub new_role: i8,
    pub source: &'static str,
    pub reason: &'static str,
    pub wave: Option<Wave>,
    /// `WaveSpawner.PreviousTeam` for this player at the moment of the change.
    pub previous_wave: Option<Wave>,
    /// `SpectatorRole.ActiveTime`, in seconds, at the moment of the change.
    pub active_time: f64,
    /// Whether the client's role handshake has completed (`NetworkServer.isReady`).
    pub client_ready: bool,
    pub round_started: bool,
    pub respawn_queue: bool,
    /// `PlayerRoleManager.ServerSetRole`'s `RoleChangeReason`, as a numeric schema value.
    pub spawn_reason: u8,
    /// Extra note for diagnostic-only facts (e.g. how an RA target was resolved).
    pub note: &'static str,
}

impl Event {
    /// One line of the `role_trace` console output.
    pub fn format(&self) -> String {
        let wave = self.wave.map(|w| w.as_str()).unwrap_or("none");
        let previous_wave = self.previous_wave.map(|w| w.as_str()).unwrap_or("none");
        format!(
            "{:>9.3} {} {}->{} source={} reason={} wave={} previous_wave={} active_time={:.2} ready={} phase={} respawn_queue={} spawn_reason={} note={}",
            self.at,
            self.id.format(),
            role_name(self.old_role),
            role_name(self.new_role),
            self.source,
            self.reason,
            wave,
            previous_wave,
            self.active_time,
            self.client_ready,
            if self.round_started {
                "started"
            } else {
                "lobby"
            },
            self.respawn_queue,
            self.spawn_reason,
            self.note,
        )
    }

    /// Whether this event matches a command filter. Filters compare the source, reason and
    /// role names case-insensitively and match a prefix of either role name.
    pub fn matches(&self, filter: &str) -> bool {
        if filter.is_empty() {
            return true;
        }
        let needle = filter.to_ascii_lowercase();
        [self.source, self.reason]
            .iter()
            .any(|v| v.to_ascii_lowercase().contains(&needle))
            || role_name(self.old_role)
                .to_ascii_lowercase()
                .contains(&needle)
            || role_name(self.new_role)
                .to_ascii_lowercase()
                .contains(&needle)
    }
}

/// Maximum retained diagnostic events. Older entries are evicted in chronological order.
const ROLE_TRACE_CAPACITY: usize = 4096;

/// The trace buffer. `on` is false by default; recording is a no-op until a console enables it.
#[derive(Clone, Debug)]
pub struct RoleTrace {
    on: bool,
    events: VecDeque<Event>,
    capacity: usize,
    discarded: u64,
}

impl Default for RoleTrace {
    fn default() -> Self {
        Self::with_capacity(ROLE_TRACE_CAPACITY)
    }
}

impl RoleTrace {
    fn with_capacity(capacity: usize) -> Self {
        Self {
            on: false,
            events: VecDeque::new(),
            capacity: capacity.max(1),
            discarded: 0,
        }
    }

    /// Count of oldest events evicted since the last clear/disable.
    pub fn discarded(&self) -> u64 {
        self.discarded
    }

    pub fn enabled(&self) -> bool {
        self.on
    }

    pub fn set_enabled(&mut self, on: bool) {
        self.on = on;
        if !on {
            self.clear();
        }
    }

    pub fn record(&mut self, event: Event) {
        if self.on {
            if self.events.len() == self.capacity {
                let _ = self.events.pop_front();
                self.discarded = self.discarded.saturating_add(1);
            }
            self.events.push_back(event);
        }
    }

    /// Formatted lines for the `role_trace` command, oldest first.
    pub fn lines(&self, filter: &str) -> Vec<String> {
        self.events
            .iter()
            .filter(|e| e.matches(filter))
            .map(Event::format)
            .collect()
    }

    /// Clears the buffered events without changing the on/off state.
    pub fn clear(&mut self) {
        self.events.clear();
        self.discarded = 0;
    }
}

/// The `SpectatorRole.ReadyToRespawn`-based flag reported by the trace: a live role is never
/// queued; a ready spectator is, even when a wave is forced before the round timer starts.
/// The round phase is recorded separately in [`Event::format`].
pub fn in_respawn_queue(old_role: i8, spectator_queued: bool) -> bool {
    old_role == role::SPECTATOR && spectator_queued
}

/// Render a numbered console report, limited to the last `limit` matching events.
pub fn report(lines: &[String], limit: usize) -> String {
    let mut text = String::new();
    if lines.is_empty() {
        let _ = writeln!(text, "role_trace: no matching events");
        return text;
    }
    let start = lines.len().saturating_sub(limit);
    for (i, line) in lines[start..].iter().enumerate() {
        let _ = writeln!(text, "{:>4}: {}", start + i + 1, line);
    }
    let _ = writeln!(text, "role_trace: {} event(s)", lines.len());
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(old: i8, new: i8) -> Event {
        Event {
            at: 12.5,
            id: LocalId::from_conn(7),
            old_role: old,
            new_role: new,
            source: "wave",
            reason: "spectator",
            wave: Some(Wave::Chaos),
            previous_wave: None,
            active_time: 1.0,
            client_ready: true,
            round_started: true,
            respawn_queue: true,
            spawn_reason: 3,
            note: "none",
        }
    }

    #[test]
    fn trace_is_off_until_enabled() {
        let mut trace = RoleTrace::default();
        assert!(!trace.enabled());
        trace.record(event(role::SPECTATOR, role::CHAOS_CONSCRIPT));
        assert!(trace.lines("").is_empty());
        trace.set_enabled(true);
        trace.record(event(role::SPECTATOR, role::CHAOS_CONSCRIPT));
        let lines = trace.lines("");
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains("conn:7"));
        assert!(!lines[0].contains("steam"));
        trace.set_enabled(false);
        assert!(trace.lines("").is_empty());
    }

    #[test]
    fn diagnostic_retention_keeps_recent_events_and_reports_evictions() {
        let mut trace = RoleTrace::with_capacity(2);
        trace.set_enabled(true);
        for (i, new_role) in [role::CLASS_D, role::TUTORIAL, role::CHAOS_CONSCRIPT]
            .into_iter()
            .enumerate()
        {
            let mut item = event(role::SPECTATOR, new_role);
            item.at = i as f64;
            trace.record(item);
        }
        assert_eq!(trace.events.len(), 2);
        assert_eq!(trace.events[0].new_role, role::TUTORIAL);
        assert_eq!(trace.events[1].new_role, role::CHAOS_CONSCRIPT);
        assert_eq!(trace.discarded(), 1);
        assert_eq!(trace.lines("tutorial").len(), 1);
        trace.clear();
        assert!(trace.enabled());
        assert_eq!(trace.discarded(), 0);
        assert!(trace.events.is_empty());
        trace.record(event(role::SPECTATOR, role::CLASS_D));
        trace.set_enabled(false);
        assert!(trace.events.is_empty());
        assert_eq!(trace.discarded(), 0);
    }

    #[test]
    fn filters_and_limits_work() {
        let mut trace = RoleTrace::default();
        trace.set_enabled(true);
        for _ in 0..4 {
            trace.record(event(role::TUTORIAL, role::CHAOS_CONSCRIPT));
        }
        trace.record(event(role::SPECTATOR, role::CLASS_D));
        assert_eq!(trace.lines("wave").len(), 5);
        assert_eq!(trace.lines("tutorial").len(), 4);
        assert_eq!(trace.lines("nonexistent").len(), 0);
        let text = report(&trace.lines(""), 2);
        assert!(text.contains("4:"));
        assert!(text.contains("5:"));
        assert!(!text.contains("3:"));
    }

    #[test]
    fn only_spectators_are_in_the_respawn_queue() {
        assert!(in_respawn_queue(role::SPECTATOR, true));
        assert!(!in_respawn_queue(role::TUTORIAL, true));
        assert!(!in_respawn_queue(role::SPECTATOR, false));
    }

    #[test]
    fn trace_reports_candidate_facts_without_secrets() {
        let mut e = event(role::SPECTATOR, role::CHAOS_RIFLEMAN);
        e.previous_wave = Some(Wave::Ntf);
        e.active_time = 12.5;
        e.client_ready = false;
        e.note = "ra_target_by_player_id";
        let line = e.format();
        assert!(line.contains("Spectator->ChaosRifleman"), "{line}");
        assert!(line.contains("previous_wave=ntf"), "{line}");
        assert!(line.contains("active_time=12.50"), "{line}");
        assert!(line.contains("ready=false"), "{line}");
        assert!(line.contains("note=ra_target_by_player_id"), "{line}");
        assert!(!line.contains("steam"), "{line}");
    }
}
