//! `Scp079Recontainer`: the HCZ_079 containment sequence. The scene component watches the
//! engaged generators, opens the containment gates when all are engaged (or the last other
//! SCP dies), and runs the overcharge when the activator glass breaks: kill every SCP-079,
//! lock the permissionless HCZ doors with `NoPower`, flicker the HCZ lights, then restore.
//!
//! The CASSIE lines are the prefab's serialized strings (`mapgen.json`); the client plays the
//! audio. The countdown is a `Cassie079RecontainAnnouncement`: the overcharge begins when
//! `OnFinishedPlaying` fires, which `Session` observes through the CASSIE completion event.
//! The delayed variant waits three seconds before it can play, as in the game.

use sl_mapgen::data::Scp079RecontainerData;
use sl_net::ConnectionId;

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
    /// `_containmentUnlocked`: set by `UpdateStatus` when every generator is engaged.
    containment_unlocked: bool,
    already_recontained: bool,
    /// The overcharge is running: when it ends, whether a 079 was killed.
    overcharge_until: Option<f64>,
    overcharge_success: bool,
    /// The countdown is queued; the overcharge waits for its CASSIE completion callback.
    countdown_waiting: bool,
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
    /// `IScp106PassableDoor.IsScp106Passable = true` on each containment gate.
    GatesPassableFor106,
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
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Subtitle {
    /// GeneratorsActivated {0} of {1}.
    Progress {
        engaged: usize,
        total: usize,
    },
    /// AllGeneratorsEngaged.
    AllEngaged,
    /// OverchargeIn; `delay` is `Cassie079RecontainAnnouncement`'s three-second start delay.
    OverchargeIn {
        delay: bool,
    },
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
            containment_unlocked: false,
            already_recontained: false,
            overcharge_until: None,
            overcharge_success: false,
            countdown_waiting: false,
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
        scp079_alive: bool,
        warhead_detonated: bool,
        now: f64,
    ) -> Vec<Action> {
        let mut out = Vec::new();
        // RefreshActivator: the broken glass starts the countdown (no delay).
        if glass_broken {
            out.extend(self.recontain(false));
        }
        // `UpdateStatus` latches `_containmentUnlocked` on the all-engaged step even when
        // the announcement below is already suppressed by an earlier recontainment.
        if total > 0 && engaged >= total && engaged > self.prev_engaged && !warhead_detonated {
            self.containment_unlocked = true;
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
                    self.containment_unlocked = true;
                    out.push(Action::Gates {
                        open: true,
                        locked: scp079_alive,
                    });
                    out.push(Action::GatesPassableFor106);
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
        // The overcharge ends after the lockdown duration.
        if let Some(until) = self.overcharge_until
            && now >= until
        {
            self.overcharge_until = None;
            if !self.overcharge_success {
                // `EndOvercharge` announces the failure before unlocking the doors.
                out.push(Action::Announce {
                    content: self.announcement_failure.clone(),
                    subtitle: Subtitle::OperationalMode,
                });
            }
            out.push(Action::UnlockHcz);
        }
        out
    }

    /// A generator is gone: the next one to engage is announced again.
    pub fn generator_removed(&mut self, engaged: usize) {
        self.prev_engaged = self.prev_engaged.min(engaged);
    }

    /// `OnServerRoleChanged`: the last non-079 SCP died while a 079 lives.
    pub fn last_scp_died(&mut self, scp079_alive: bool) -> Vec<Action> {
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
        out.extend(self.recontain(true));
        out
    }

    /// `Recontain(delay)`: the countdown announcement, once.
    fn recontain(&mut self, delay: bool) -> Vec<Action> {
        if self.already_recontained {
            return Vec::new();
        }
        self.already_recontained = true;
        self.countdown_waiting = true;
        vec![Action::Announce {
            content: self.announcement_countdown.clone(),
            subtitle: Subtitle::OverchargeIn { delay },
        }]
    }

    /// `Cassie079RecontainAnnouncement.OnFinishedPlaying` → `BeginOvercharge`. The attacker is
    /// the window's `LastAttacker` at the moment the callback fires, as in `TryKill079`.
    pub fn on_countdown_finished(
        &mut self,
        attacker: Option<ConnectionId>,
        now: f64,
    ) -> Vec<Action> {
        if !self.countdown_waiting {
            return Vec::new();
        }
        self.countdown_waiting = false;
        self.begin_overcharge(attacker, now)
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

    /// `Scp079Recontainer.IsPreventingHunterAtlas` (`!_containmentUnlocked`): until every
    /// generator is engaged, Hunter's Atlas may not emerge beside the containment gates
    /// (`DoorVariant.IsHunterAtlasPrevented`), even after an overcharge opens them.
    pub fn prevents_hunter_atlas(&self) -> bool {
        !self.containment_unlocked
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
    fn engaged_generators_announce_each_step_then_open_the_gates() {
        let mut r = Recontainer::new(&data(), vec![1, 2], Some(3));
        let first = r.update(1, 3, false, true, false, 10.0);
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
        let second = r.update(2, 3, false, true, false, 15.0);
        assert_eq!(
            second,
            vec![Action::Announce {
                content: "2 outof 3 generators activated".into(),
                subtitle: Subtitle::Progress {
                    engaged: 2,
                    total: 3
                },
            }]
        );
        let all = r.update(3, 3, false, true, false, 20.0);
        assert!(all.contains(&Action::Gates {
            open: true,
            locked: true
        }));
        assert!(all.contains(&Action::GatesPassableFor106));
        assert!(all.iter().any(|a| matches!(
            a,
            Action::Announce {
                content,
                subtitle: Subtitle::AllEngaged,
                ..
            } if content == "3 outof 3 generators activated . allgeneratorsengaged"
        )));
        // No 079 alive: the gates open unlocked.
        let mut r = Recontainer::new(&data(), vec![1], None);
        let all = r.update(3, 3, false, false, false, 20.0);
        assert!(all.contains(&Action::Gates {
            open: true,
            locked: false
        }));
    }

    #[test]
    fn hunter_atlas_stays_prevented_until_every_generator_is_engaged() {
        let mut r = Recontainer::new(&data(), vec![1], None);
        assert!(r.prevents_hunter_atlas());
        // An overcharge (broken glass) opens the gates without unlocking containment.
        r.update(0, 3, true, true, false, 10.0);
        r.on_countdown_finished(None, 20.0);
        assert!(r.prevents_hunter_atlas());
        r.update(3, 3, false, true, false, 30.0);
        assert!(!r.prevents_hunter_atlas());
        // A detonated warhead suppresses `UpdateStatus`, so containment stays locked.
        let mut r = Recontainer::new(&data(), vec![1], None);
        r.update(3, 3, false, true, true, 30.0);
        assert!(r.prevents_hunter_atlas());
    }

    #[test]
    fn broken_glass_runs_the_overcharge_when_cassie_reports_finished() {
        let mut r = Recontainer::new(&data(), vec![1, 2], Some(3));
        let announced = r.update(0, 3, true, true, false, 10.0);
        assert_eq!(
            announced,
            vec![Action::Announce {
                content: "overcharge in 3 2 1".into(),
                subtitle: Subtitle::OverchargeIn { delay: false },
            }]
        );
        // No estimate: the overcharge starts only when CASSIE calls back.
        assert!(r.update(0, 3, true, true, false, 100.0).is_empty());
        let overcharge = r.on_countdown_finished(Some(7), 20.0);
        assert!(overcharge.contains(&Action::Kill079 { attacker: Some(7) }));
        assert!(overcharge.contains(&Action::FlickerHcz));
        assert!(overcharge.contains(&Action::Gates {
            open: true,
            locked: false
        }));
        assert!(r.on_countdown_finished(Some(7), 21.0).is_empty());
        // The lockdown ends: the failure line comes before the doors are unlocked.
        r.set_kill_result(false);
        let end = r.update(0, 3, true, false, false, 30.1);
        assert_eq!(
            end,
            vec![
                Action::Announce {
                    content: "facility is back in operational mode".into(),
                    subtitle: Subtitle::OperationalMode,
                },
                Action::UnlockHcz,
            ]
        );
    }

    #[test]
    fn last_scp_death_engages_everything_and_delays_the_countdown() {
        let mut r = Recontainer::new(&data(), vec![1], None);
        let out = r.last_scp_died(true);
        assert!(out.contains(&Action::EngageAll));
        assert!(out.contains(&Action::Gates {
            open: true,
            locked: true
        }));
        assert!(out.iter().any(|a| matches!(
            a,
            Action::Announce {
                subtitle: Subtitle::OverchargeIn { delay: true },
                ..
            }
        )));
        // The three-second wait belongs to the CASSIE announcement, not the overcharge timer.
        assert!(r.update(3, 3, false, true, false, 100.0).is_empty());
        assert!(
            r.on_countdown_finished(None, 110.0)
                .contains(&Action::FlickerHcz)
        );
        // Without a 079 nothing happens.
        let mut r = Recontainer::new(&data(), vec![1], None);
        assert!(r.last_scp_died(false).is_empty());
    }
}
