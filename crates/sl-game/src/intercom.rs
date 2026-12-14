//! `PlayerRoles.Voice.Intercom` state machine.

use std::collections::HashSet;

use sl_net::ConnectionId;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum State {
    #[default]
    Ready = 0,
    Starting = 1,
    InUse = 2,
    Cooldown = 3,
    NotFound = 4,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transition {
    None,
    StartClip,
    BeginUsage(ConnectionId),
    EndClip,
}

/// Time and speaker state for the single facility intercom.
#[derive(Default)]
pub struct Intercom {
    pub state: State,
    pub next_time: f64,
    pub speaker: Option<ConnectionId>,
    /// `Intercom._adminOverrides`: players who can use the intercom from anywhere.
    overrides: HashSet<ConnectionId>,
    wakeup_time: f32,
    sustain_time: f32,
    speech_time: f32,
    cooldown_time: f32,
    silence_deadline: f64,
}

impl Intercom {
    pub fn configure(&mut self, wakeup: f32, sustain: f32, speech: f32, cooldown: f32) {
        self.wakeup_time = wakeup.abs();
        self.sustain_time = sustain.abs();
        self.speech_time = speech.abs();
        self.cooldown_time = cooldown.abs();
    }

    /// `Intercom.ReloadConfigs`: speech and cooldown come from server config.
    pub fn configure_timings(&mut self, speech: f32, cooldown: f32) {
        self.speech_time = speech.abs();
        self.cooldown_time = cooldown.abs();
    }

    /// Updates one server frame. `eligible` preserves ReferenceHub join order.
    pub fn update(&mut self, now: f64, eligible: &[ConnectionId], bypass: bool) -> Transition {
        match self.state {
            State::Ready => {
                if let Some(&speaker) = eligible.first() {
                    self.speaker = Some(speaker);
                    self.next_time = now + f64::from(self.wakeup_time);
                    self.state = State::Starting;
                    Transition::StartClip
                } else {
                    Transition::None
                }
            }
            State::Starting if now >= self.next_time => {
                let Some(speaker) = self.speaker else {
                    self.state = State::Ready;
                    return Transition::None;
                };
                self.next_time = now + f64::from(self.speech_time);
                self.silence_deadline = now + f64::from(self.sustain_time);
                self.state = State::InUse;
                Transition::BeginUsage(speaker)
            }
            State::Starting => Transition::None,
            State::InUse => {
                if self
                    .speaker
                    .is_some_and(|speaker| eligible.contains(&speaker))
                {
                    self.silence_deadline = now + f64::from(self.sustain_time);
                }
                if now >= self.next_time || now >= self.silence_deadline {
                    self.state = State::Cooldown;
                    self.next_time = if bypass {
                        0.0
                    } else {
                        now + f64::from(self.cooldown_time)
                    };
                    self.speaker = None;
                    Transition::EndClip
                } else {
                    Transition::None
                }
            }
            State::Cooldown if now >= self.next_time => {
                self.state = State::Ready;
                Transition::None
            }
            State::Cooldown | State::NotFound => Transition::None,
        }
    }

    /// `Intercom.State` setter: `Cooldown` restarts the cooldown timer (zero for a speaker in
    /// bypass mode); the other states only change the synced value.
    pub fn set_state(&mut self, state: State, now: f64, bypass: bool) {
        if state == State::Cooldown {
            self.next_time = if bypass {
                0.0
            } else {
                now + f64::from(self.cooldown_time)
            };
        }
        if !matches!(state, State::Starting | State::InUse) {
            self.speaker = None;
        }
        self.state = state;
    }

    /// `Intercom.HasOverride`.
    pub fn has_override(&self, conn: ConnectionId) -> bool {
        self.overrides.contains(&conn)
    }

    /// `Intercom.TrySetOverride`; an absent intercom reports false through the caller.
    pub fn try_set_override(&mut self, conn: ConnectionId, state: bool) -> bool {
        if state {
            self.overrides.insert(conn);
            true
        } else {
            self.overrides.remove(&conn)
        }
    }

    /// Forgets a player who left; their override must not outlive the connection.
    pub fn remove_override(&mut self, conn: ConnectionId) {
        self.overrides.remove(&conn);
    }

    /// `Intercom.CheckPerms`: the intercom mute comes first, then the admin override, then
    /// being the current speaker in range while the intercom is in use.
    pub fn check_perms(&self, conn: ConnectionId, in_range: bool, muted: bool) -> bool {
        if muted {
            return false;
        }
        if self.has_override(conn) {
            return true;
        }
        self.state == State::InUse && in_range && self.speaker == Some(conn)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setting_cooldown_restarts_the_timer_unless_bypassing() {
        let mut intercom = Intercom::default();
        intercom.configure(2.0, 0.2, 5.0, 10.0);
        intercom.set_state(State::Cooldown, 3.0, false);
        assert_eq!(intercom.next_time, 13.0);
        intercom.set_state(State::Ready, 4.0, false);
        assert_eq!(intercom.state, State::Ready);
        assert_eq!(intercom.next_time, 13.0);
        intercom.set_state(State::Cooldown, 5.0, true);
        assert_eq!(intercom.next_time, 0.0);
    }

    #[test]
    fn intercom_waits_for_wakeup_then_sustain_and_cooldown() {
        let mut intercom = Intercom::default();
        intercom.configure(2.0, 0.2, 5.0, 10.0);
        assert_eq!(intercom.update(1.0, &[7], false), Transition::StartClip);
        assert_eq!(intercom.state, State::Starting);
        assert_eq!(intercom.update(2.9, &[7], false), Transition::None);
        assert_eq!(intercom.update(3.0, &[7], false), Transition::BeginUsage(7));
        assert!(intercom.check_perms(7, true, false));
        // Out of range and muted speakers lose the shared intercom.
        assert!(!intercom.check_perms(7, false, false));
        assert!(!intercom.check_perms(7, true, true));
        assert!(!intercom.check_perms(8, true, false));
        assert_eq!(intercom.update(3.1, &[], false), Transition::None);
        assert_eq!(intercom.update(3.31, &[], false), Transition::EndClip);
        assert!(!intercom.check_perms(7, true, false));
        assert!(intercom.try_set_override(8, true));
        assert!(intercom.check_perms(8, false, false));
        assert!(!intercom.check_perms(8, false, true));
        assert!(intercom.try_set_override(8, false));
        assert!(!intercom.try_set_override(8, false));
        assert_eq!(intercom.update(13.31, &[], false), Transition::None);
        assert_eq!(intercom.state, State::Ready);
    }
}
