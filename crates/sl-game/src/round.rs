//! The lobby and the round start (`CharacterClassManager.Init`, `ForceRoundStart`).
//!
//! While waiting for players the host counts down `RoundStart.Timer` once a second once there
//! are at least two players; `-2` means "waiting for players". `ForceRoundStart` sets the timer
//! to `-1`, and the lobby loop sees it on its next second and starts the round.

/// What the game has to do after an update.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RoundEvent {
    /// `RoundStart.NetworkTimer = value`.
    Timer(i16),
    /// `NetworkRoundStarted = true`, `RpcRoundStarted`, then roles are assigned.
    Started,
}

#[derive(Debug)]
pub struct Round {
    /// `lobby_waiting_time`.
    original_time: i16,
    time_left: i16,
    top_players: usize,
    /// `RoundStart.Timer` as last set.
    timer: i16,
    /// `CustomNetworkManager.ReservedMaxPlayers`: the round starts at once when this many play.
    reserved_max_players: usize,
    /// `RoundStart.LobbyLock`.
    pub lobby_lock: bool,
    next_tick: Option<f64>,
    started: bool,
}

impl Round {
    pub fn new(lobby_waiting_time: i16, reserved_max_players: usize) -> Self {
        Self {
            original_time: lobby_waiting_time,
            time_left: lobby_waiting_time,
            top_players: 2,
            timer: -2,
            reserved_max_players,
            lobby_lock: false,
            next_tick: None,
            started: false,
        }
    }

    pub fn started(&self) -> bool {
        self.started
    }

    pub fn timer(&self) -> i16 {
        self.timer
    }

    /// `ConfigFile.ReloadGameConfigs` re-reads `lobby_waiting_time`; the lobby countdown
    /// uses the new value from its next tick (a started round is unaffected).
    pub fn set_lobby_waiting_time(&mut self, seconds: i16) {
        self.original_time = seconds;
    }

    /// `CustomNetworkManager.ReservedMaxPlayers` after a `max_players` reload.
    pub fn set_reserved_max_players(&mut self, players: usize) {
        self.reserved_max_players = players;
    }

    /// `CharacterClassManager.ForceRoundStart`: false if the round already started.
    pub fn force_start(&mut self) -> Option<RoundEvent> {
        if self.started || self.timer == -1 {
            return None;
        }
        self.timer = -1;
        Some(RoundEvent::Timer(-1))
    }

    /// The lobby coroutine, run every frame; `players` counts ready clients (authenticated).
    pub fn update(&mut self, now: f64, players: usize) -> Vec<RoundEvent> {
        let mut events = Vec::new();
        if self.started {
            return events;
        }
        let due = self.next_tick.is_none_or(|t| now >= t);
        if !due {
            return events;
        }
        self.next_tick = Some(now + 1.0);
        if self.timer == -1 {
            self.started = true;
            events.push(RoundEvent::Started);
            return events;
        }
        if self.time_left == -2 {
            self.time_left = self.original_time;
        }
        let mut start = false;
        if !self.lobby_lock && players > 1 {
            if players > self.top_players {
                self.top_players = players;
                if self.time_left < self.original_time {
                    loop {
                        self.time_left += 1;
                        if !(self.time_left % 5 == 0 && self.time_left < self.original_time) {
                            break;
                        }
                    }
                }
            } else {
                self.time_left -= 1;
            }
            if players >= self.reserved_max_players {
                self.time_left = -1;
            }
            if self.time_left == -1 {
                start = true;
            }
        } else {
            self.time_left = -2;
        }
        if start {
            events.extend(self.force_start());
        }
        if self.timer != -1 && self.timer != self.time_left {
            self.timer = self.time_left;
            events.push(RoundEvent::Timer(self.time_left));
        }
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_for_two_players_then_counts_down() {
        let mut r = Round::new(3, 20);
        assert_eq!(r.update(0.0, 1), vec![]);
        assert_eq!(r.timer(), -2);
        assert_eq!(r.update(1.0, 2), vec![RoundEvent::Timer(2)]);
        assert_eq!(r.update(2.0, 2), vec![RoundEvent::Timer(1)]);
        assert_eq!(r.update(3.0, 2), vec![RoundEvent::Timer(0)]);
        assert_eq!(r.update(4.0, 2), vec![RoundEvent::Timer(-1)]);
        assert_eq!(r.update(5.0, 2), vec![RoundEvent::Started]);
        assert!(r.started());
    }

    #[test]
    fn forced_start_takes_effect_on_the_next_second() {
        let mut r = Round::new(20, 20);
        r.update(0.0, 1);
        assert_eq!(r.force_start(), Some(RoundEvent::Timer(-1)));
        assert_eq!(r.update(0.5, 1), vec![]);
        assert_eq!(r.update(1.0, 1), vec![RoundEvent::Started]);
        assert_eq!(r.force_start(), None);
    }
}
