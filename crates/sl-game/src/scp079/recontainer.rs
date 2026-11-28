//! `Scp079Recontainer`: the HCZ_079 containment sequence. The scene component watches the
//! engaged generators, opens the containment gates when all are engaged (or the last other
//! SCP dies), and runs the overcharge when the activator glass breaks: kill every SCP-079,
//! lock the permissionless HCZ doors with `NoPower`, flicker the HCZ lights, then restore.
//!
//! The CASSIE lines are the prefab's serialized strings (`mapgen.json`); the client plays the
//! audio. The overcharge begins after the countdown announcement's minimum delay — the game
//! waits for the line to finish playing on the client, which the server cannot observe; the
//! port uses the line's speaking-time estimate plus the 3 s minimum (documented limitation).

use sl_mapgen::data::Scp079RecontainerData;
use sl_net::ConnectionId;

/// `Cassie079RecontainAnnouncement.MinDelay`.
const MIN_DELAY: f64 = 3.0;
/// The countdown line's speaking time estimate ("overcharge in 3 2 1" with the spacing
/// tokens): the game plays it on the client and calls back when it finishes. The port waits
/// this long after the announcement is sent (plus `MIN_DELAY` for the delayed variant).
const COUNTDOWN_SPEAKING_TIME: f64 = 6.0;

/// The recontainer of one round (the HCZ_079 room's component).
#[derive(Clone, Debug)]
pub struct Recontainer {
    /// The containment gate doors (net ids).
    pub gates: Vec<u32>,
    /// The activator's `BreakableWindow` net id.
    pub glass: Option<u32>,
    pub lockdown_duration: f32,
    pub announcement_progress: String,
    pub announcement_all_activated: String,
    pub announcement_countdown: String,
    pub announcement_success: String,
    pub announcement_failure: String,
    /// `_prevEngaged`.
    prev_engaged: usize,
    already_recontained: bool,
    /// The overcharge is running: when it ends, whether a 079 was killed.
    overcharge_until: Option<f64>,
    overcharge_success: bool,
    /// The countdown was announced at this time; the overcharge begins after the delay.
    countdown_at: Option<(f64, bool)>,
    /// The doors locked with `NoPower` during the overcharge.
    locked_doors: Vec<u32>,
}

/// What the session does for the recontainer.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// A CASSIE line to every authenticated client (the payload is built by the session).
    Announce { content: String, subtitle: Subtitle },
    /// `SetContainmentDoors(opened, locked)`.
    Gates { open: bool, locked: bool },
    /// `TryKill079`: kill every living SCP-079 with the recontainment handler.
    Kill079 { attacker: Option<ConnectionId> },
    /// Lock every permissionless HCZ BasicDoor with `NoPower` (closed unless the warhead is
    /// in progress); the session resolves the doors.
    LockHcz { warhead_in_progress: bool },
    /// Flicker every HCZ light for the lockdown duration.
    FlickerHcz,
    /// `EndOvercharge`: unlock the NoPower doors (elevator destination doors reopen).
    UnlockHcz,
    /// Force every generator's `Engaged` flag (the last other SCP died).
    EngageAll,
}

/// The subtitle parts of an announcement (`Subtitles.SubtitleType`).
#[derive(Clone, Debug, PartialEq)]
pub enum Subtitle {
    /// GeneratorsActivated {0} of {1}.
    Progress {
        engaged: usize,
        total: usize,
    },
    /// AllGeneratorsEngaged.
    AllEngaged,
    /// OverchargeIn.
    OverchargeIn,
    /// OperationalMode.
    OperationalMode,
    None,
}

impl Recontainer {
    /// The room prefab's component data, with the gates and glass resolved to net ids.
    pub fn new(data: &Scp079RecontainerData, gates: Vec<u32>, glass: Option<u32>) -> Self {
        Self {
            gates,
            glass,
            lockdown_duration: data.lockdown_duration,
            announcement_progress: data.announcement_progress.clone(),
            announcement_all_activated: data.announcement_all_activated.clone(),
            announcement_countdown: data.announcement_countdown.clone(),
            announcement_success: data.announcement_success.clone(),
            announcement_failure: data.announcement_failure.clone(),
            prev_engaged: 0,
            already_recontained: false,
            overcharge_until: None,
            overcharge_success: false,
            countdown_at: None,
            locked_doors: Vec::new(),
        }
    }

    /// `Start`: the containment gates are closed and locked.
    pub fn initial(&self) -> Vec<Action> {
        vec![Action::Gates {
            open: false,
            locked: true,
        }]
    }

    /// `Update`: `RefreshActivator`, `RefreshAmount` and the overcharge timer.
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        engaged: usize,
        total: usize,
        glass_broken: bool,
        glass_attacker: Option<ConnectionId>,
        scp079_alive: bool,
        warhead_detonated: bool,
        now: f64,
    ) -> Vec<Action> {
        let mut out = Vec::new();
        // RefreshActivator: the broken glass starts the countdown (no delay).
        if glass_broken {
            out.extend(self.recontain(false, now));
        }
        // RefreshAmount: a newly engaged generator announces the progress.
        if !self.already_recontained && engaged > self.prev_engaged {
            self.prev_engaged = engaged;
            if !warhead_detonated {
                let content = self
                    .announcement_progress
                    .replace("{0}", &engaged.to_string())
                    .replace("{1}", &total.to_string());
                if engaged >= total {
                    out.push(Action::Gates {
                        open: true,
                        locked: scp079_alive,
                    });
                    out.push(Action::Announce {
                        content: format!("{content}{}", self.announcement_all_activated),
                        subtitle: Subtitle::AllEngaged,
                    });
                } else {
                    out.push(Action::Announce {
                        content,
                        subtitle: Subtitle::Progress { engaged, total },
                    });
                }
            }
        }
        // The countdown announcement finishes playing: begin the overcharge.
        if let Some((at, delayed)) = self.countdown_at {
            let delay = COUNTDOWN_SPEAKING_TIME + if delayed { MIN_DELAY } else { 0.0 };
            if now - at >= delay {
                self.countdown_at = None;
                out.extend(self.begin_overcharge(glass_attacker, now));
            }
        }
        // The overcharge ends after the lockdown duration.
        if let Some(until) = self.overcharge_until
            && now >= until
        {
            self.overcharge_until = None;
            out.push(Action::UnlockHcz);
            if !self.overcharge_success {
                out.push(Action::Announce {
                    content: self.announcement_failure.clone(),
                    subtitle: Subtitle::OperationalMode,
                });
            }
        }
        out
    }

    /// `OnServerRoleChanged`: the last non-079 SCP died while a 079 lives.
    pub fn last_scp_died(&mut self, scp079_alive: bool, now: f64) -> Vec<Action> {
        if !scp079_alive {
            return Vec::new();
        }
        let mut out = vec![
            Action::Gates {
                open: true,
                locked: true,
            },
            Action::EngageAll,
        ];
        out.extend(self.recontain(true, now));
        out
    }

    /// `Recontain(delay)`: the countdown announcement, once.
    fn recontain(&mut self, delay: bool, now: f64) -> Vec<Action> {
        if self.already_recontained {
            return Vec::new();
        }
        self.already_recontained = true;
        self.countdown_at = Some((now, delay));
        vec![Action::Announce {
            content: self.announcement_countdown.clone(),
            subtitle: Subtitle::OverchargeIn,
        }]
    }

    /// `BeginOvercharge`.
    fn begin_overcharge(&mut self, attacker: Option<ConnectionId>, now: f64) -> Vec<Action> {
        self.overcharge_success = true; // TryKill079 kills every living 079; the session reports
        self.overcharge_until = Some(now + f64::from(self.lockdown_duration));
        vec![
            Action::Kill079 { attacker },
            Action::LockHcz {
                warhead_in_progress: false, // filled by the session
            },
            Action::FlickerHcz,
            Action::Gates {
                open: true,
                locked: false,
            },
        ]
    }

    /// The session's `TryKill079` result: whether any 079 was actually killed.
    pub fn set_kill_result(&mut self, killed: bool) {
        self.overcharge_success = killed;
    }

    /// The doors the overcharge locked (for `EndOvercharge`).
    pub fn set_locked_doors(&mut self, doors: Vec<u32>) {
        self.locked_doors = doors;
    }

    pub fn locked_doors(&self) -> &[u32] {
        &self.locked_doors
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data() -> Scp079RecontainerData {
        Scp079RecontainerData {
            path: "HCZ_079/Root/Models/Recontainment".into(),
            containment_gates: vec![],
            activator_glass: None,
            lockdown_duration: 10.0,
            announcement_progress: "{0} outof {1} generators activated".into(),
            announcement_all_activated: " . allgeneratorsengaged".into(),
            announcement_countdown: "overcharge in 3 2 1".into(),
            announcement_success: "scp 0 7 9 containedsuccessfully".into(),
            announcement_failure: "facility is back in operational mode".into(),
        }
    }

    #[test]
    fn gates_start_closed_and_locked() {
        let r = Recontainer::new(&data(), vec![1, 2], Some(3));
        assert_eq!(
            r.initial(),
            vec![Action::Gates {
                open: false,
                locked: true
            }]
        );
    }

    #[test]
    fn engaged_generators_announce_progress_then_open_the_gates() {
        let mut r = Recontainer::new(&data(), vec![1, 2], Some(3));
        let first = r.update(1, 3, false, None, true, false, 10.0);
        assert_eq!(
            first,
            vec![Action::Announce {
                content: "1 outof 3 generators activated".into(),
                subtitle: Subtitle::Progress {
                    engaged: 1,
                    total: 3
                },
            }]
        );
        let all = r.update(3, 3, false, None, true, false, 20.0);
        assert!(all.contains(&Action::Gates {
            open: true,
            locked: true
        }));
        assert!(all.iter().any(|a| matches!(
            a,
            Action::Announce {
                subtitle: Subtitle::AllEngaged,
                ..
            }
        )));
        // No 079 alive: the gates open unlocked.
        let mut r = Recontainer::new(&data(), vec![1], None);
        let all = r.update(3, 3, false, None, false, false, 20.0);
        assert!(all.contains(&Action::Gates {
            open: true,
            locked: false
        }));
    }

    #[test]
    fn broken_glass_runs_the_overcharge_after_the_countdown() {
        let mut r = Recontainer::new(&data(), vec![1, 2], Some(3));
        let announced = r.update(0, 3, true, Some(7), true, false, 10.0);
        assert_eq!(
            announced,
            vec![Action::Announce {
                content: "overcharge in 3 2 1".into(),
                subtitle: Subtitle::OverchargeIn,
            }]
        );
        // Not yet: the countdown is still playing.
        assert!(r.update(0, 3, true, Some(7), true, false, 12.0).is_empty());
        let overcharge = r.update(
            0,
            3,
            true,
            Some(7),
            true,
            false,
            10.0 + COUNTDOWN_SPEAKING_TIME,
        );
        assert!(overcharge.contains(&Action::Kill079 { attacker: Some(7) }));
        assert!(overcharge.contains(&Action::FlickerHcz));
        assert!(overcharge.contains(&Action::Gates {
            open: true,
            locked: false
        }));
        // The lockdown ends: unlock, and the failure line when nothing was killed.
        r.set_kill_result(false);
        let end = r.update(
            0,
            3,
            true,
            Some(7),
            false,
            false,
            10.0 + COUNTDOWN_SPEAKING_TIME + 10.0,
        );
        assert!(end.contains(&Action::UnlockHcz));
        assert!(end.iter().any(|a| matches!(
            a,
            Action::Announce {
                subtitle: Subtitle::OperationalMode,
                ..
            }
        )));
    }

    #[test]
    fn last_scp_death_engages_everything_and_delays_the_countdown() {
        let mut r = Recontainer::new(&data(), vec![1], None);
        let out = r.last_scp_died(true, 10.0);
        assert!(out.contains(&Action::EngageAll));
        assert!(out.contains(&Action::Gates {
            open: true,
            locked: true
        }));
        // The delayed variant waits the extra 3 seconds.
        let early = r.update(
            3,
            3,
            false,
            None,
            true,
            false,
            10.0 + COUNTDOWN_SPEAKING_TIME,
        );
        assert!(!early.contains(&Action::FlickerHcz));
        let late = r.update(
            3,
            3,
            false,
            None,
            true,
            false,
            10.0 + COUNTDOWN_SPEAKING_TIME + MIN_DELAY,
        );
        assert!(late.contains(&Action::FlickerHcz));
        // Without a 079 nothing happens.
        let mut r = Recontainer::new(&data(), vec![1], None);
        assert!(r.last_scp_died(false, 10.0).is_empty());
    }
}
