//! `RoundSummary`: count living factions, select the winner and time the end-of-round RPCs.

use mirror_proto::NetworkWriter;

use crate::roles::{role, team};

pub const COMPONENT: &str = "RoundSummary";
pub const SHOW: &str = "System.Void RoundSummary::RpcShowRoundSummary(RoundSummary/SumInfo_ClassList,RoundSummary/SumInfo_ClassList,RoundSummary/LeadingTeam,System.Int32,System.Int32,System.Int32,System.Int32,System.Int32)";
pub const DIM: &str = "System.Void RoundSummary::RpcDimScreen()";

const CHECK_INTERVAL: f64 = 2.5;
const MIN_SCENE_AGE: f64 = 15.0;
const SHOW_DELAY: f64 = 1.5;

/// `RoundSummary.LeadingTeam` (byte in the RPC).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Winner {
    FacilityForces = 0,
    ChaosInsurgency = 1,
    Anomalies = 2,
    Flamingos = 3,
    Draw = 4,
}

/// `RoundSummary.SumInfo_ClassList`, in its wire order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClassList {
    class_ds: i32,
    scientists: i32,
    chaos: i32,
    foundation: i32,
    scps: i32,
    zombies: i32,
    warhead_kills: i32,
    flamingos: i32,
}

impl ClassList {
    pub fn add(&mut self, role_id: i8, team_id: u8) {
        let count = match team_id {
            team::CLASS_D => &mut self.class_ds,
            team::SCIENTISTS => &mut self.scientists,
            team::CHAOS_INSURGENCY => &mut self.chaos,
            team::FOUNDATION_FORCES => &mut self.foundation,
            team::SCPS if role_id == role::SCP_049_2 => &mut self.zombies,
            team::SCPS => &mut self.scps,
            team::FLAMINGOS => &mut self.flamingos,
            _ => return,
        };
        *count += 1;
    }

    pub fn targets(&self) -> i32 {
        self.class_ds + self.scientists + self.chaos + self.foundation + self.flamingos
    }

    fn winner(&self, escaped_class_ds: i32, escaped_scientists: i32) -> Option<Winner> {
        let foundation = self.foundation + self.scientists > 0;
        let chaos = self.chaos + self.class_ds > 0;
        let anomalies = self.scps + self.zombies > 0;
        let flamingos = self.flamingos > 0;
        if [foundation, chaos, anomalies, flamingos]
            .into_iter()
            .filter(|alive| *alive)
            .count()
            > 1
        {
            return None;
        }
        Some(match (foundation, chaos, anomalies, flamingos) {
            (true, _, _, _) if escaped_scientists >= escaped_class_ds => Winner::FacilityForces,
            (_, true, _, _) if escaped_class_ds >= escaped_scientists => Winner::ChaosInsurgency,
            (_, _, true, _) if escaped_class_ds > self.scps => Winner::ChaosInsurgency,
            (_, _, true, _) if self.scps > escaped_scientists => Winner::Anomalies,
            (_, _, _, true) => Winner::Flamingos,
            _ => Winner::Draw,
        })
    }

    fn write(self, w: &mut NetworkWriter) {
        for count in [
            self.class_ds,
            self.scientists,
            self.chaos,
            self.foundation,
            self.scps,
            self.zombies,
            self.warhead_kills,
            self.flamingos,
        ] {
            w.write_i32(count);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Summary {
    start: ClassList,
    finish: ClassList,
    pub winner: Winner,
    escaped_class_ds: i32,
    escaped_scientists: i32,
    scp_kills: i32,
    countdown: i32,
    duration: i32,
}

impl Summary {
    pub fn payload(self) -> Vec<u8> {
        let mut w = NetworkWriter::new();
        self.start.write(&mut w);
        self.finish.write(&mut w);
        w.write_u8(self.winner as u8)
            .write_i32(self.escaped_class_ds)
            .write_i32(self.escaped_scientists)
            .write_i32(self.scp_kills)
            .write_i32(self.countdown)
            .write_i32(self.duration);
        w.into_bytes()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Show(Summary),
    Dim,
    Restart,
}

#[derive(Debug, Default)]
enum Phase {
    #[default]
    Playing,
    Pending {
        summary: Summary,
        at: f64,
        started_at: f64,
    },
    Showing {
        dim_at: f64,
    },
    Dimmed {
        restart_at: f64,
    },
    Restarting,
}

#[derive(Debug)]
pub struct RoundEnd {
    loaded_at: f64,
    next_check: f64,
    phase: Phase,
    pub starting: ClassList,
    pub scp_kills: i32,
    pub escaped_class_ds: i32,
    pub escaped_scientists: i32,
}

impl RoundEnd {
    pub fn new(now: f64) -> Self {
        Self {
            loaded_at: now,
            next_check: now + CHECK_INTERVAL,
            phase: Phase::Playing,
            starting: ClassList::default(),
            scp_kills: 0,
            escaped_class_ds: 0,
            escaped_scientists: 0,
        }
    }

    pub fn playing(&self) -> bool {
        matches!(self.phase, Phase::Playing)
    }

    pub fn showing(&self) -> bool {
        matches!(self.phase, Phase::Showing { .. } | Phase::Dimmed { .. })
    }

    pub fn check_due(&mut self, now: f64) -> bool {
        if !self.playing() || now < self.next_check {
            return false;
        }
        self.next_check = now + CHECK_INTERVAL;
        true
    }

    pub fn try_finish(
        &mut self,
        mut finish: ClassList,
        started_at: f64,
        restart_time: i32,
        now: f64,
    ) -> Option<Winner> {
        if !self.playing() || now - self.loaded_at < MIN_SCENE_AGE {
            return None;
        }
        let winner = finish.winner(self.escaped_class_ds, self.escaped_scientists)?;
        // The warhead has not detonated (AlphaWarheadController.Detonated).
        finish.warhead_kills = -1;
        let summary = Summary {
            start: self.starting,
            finish,
            winner,
            escaped_class_ds: self.escaped_class_ds,
            escaped_scientists: self.escaped_scientists,
            scp_kills: self.scp_kills,
            countdown: restart_time.clamp(5, 1000),
            duration: 0,
        };
        self.phase = Phase::Pending {
            summary,
            at: now + SHOW_DELAY,
            started_at,
        };
        Some(winner)
    }

    pub fn advance(&mut self, now: f64) -> Option<Action> {
        match self.phase {
            Phase::Pending {
                mut summary,
                at,
                started_at,
            } if now >= at => {
                // The RPC reports RoundStart.RoundLength at the time it is sent.
                summary.duration = (now - started_at) as i32;
                self.phase = Phase::Showing {
                    dim_at: now + (summary.countdown - 1) as f64,
                };
                Some(Action::Show(summary))
            }
            Phase::Showing { dim_at } if now >= dim_at => {
                self.phase = Phase::Dimmed {
                    restart_at: now + 1.0,
                };
                Some(Action::Dim)
            }
            Phase::Dimmed { restart_at } if now >= restart_at => {
                self.phase = Phase::Restarting;
                Some(Action::Restart)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mirror_proto::NetworkReader;

    #[test]
    fn surviving_factions_and_escapes_choose_the_winner() {
        let mut finish = ClassList::default();
        assert_eq!(finish.winner(0, 0), Some(Winner::Draw));
        finish.add(role::CLASS_D, team::CLASS_D);
        assert_eq!(finish.winner(0, 1), Some(Winner::Draw));
        assert_eq!(finish.winner(1, 1), Some(Winner::ChaosInsurgency));
        finish.add(role::FACILITY_GUARD, team::FOUNDATION_FORCES);
        assert_eq!(finish.winner(0, 0), None);
        let scps = ClassList {
            scps: 1,
            zombies: 2,
            ..ClassList::default()
        };
        assert_eq!(scps.winner(0, 0), Some(Winner::Anomalies));
        assert_eq!(scps.winner(2, 0), Some(Winner::ChaosInsurgency));
        assert_eq!(scps.winner(1, 1), Some(Winner::Draw));
    }

    #[test]
    fn summary_wire_layout_and_restart_timing() {
        let mut end = RoundEnd::new(0.0);
        end.starting.add(role::CLASS_D, team::CLASS_D);
        end.scp_kills = 2;
        end.escaped_scientists = 1;
        let finish = ClassList {
            foundation: 1,
            ..ClassList::default()
        };
        assert_eq!(end.try_finish(finish, 10.0, 1, 14.9), None);
        assert_eq!(
            end.try_finish(finish, 10.0, 1, 15.0),
            Some(Winner::FacilityForces)
        );
        assert_eq!(end.advance(16.49), None);
        let Some(Action::Show(summary)) = end.advance(16.5) else {
            panic!("missing summary")
        };
        let bytes = summary.payload();
        let mut r = NetworkReader::new(&bytes);
        let mut read_list = |want| {
            let list = (0..8).map(|_| r.read_i32().unwrap()).collect::<Vec<_>>();
            assert_eq!(list, want);
        };
        read_list([1, 0, 0, 0, 0, 0, 0, 0]);
        read_list([0, 0, 0, 1, 0, 0, -1, 0]);
        assert_eq!(r.read_u8().unwrap(), Winner::FacilityForces as u8);
        assert_eq!(
            (
                r.read_i32().unwrap(),
                r.read_i32().unwrap(),
                r.read_i32().unwrap()
            ),
            (0, 1, 2)
        );
        assert_eq!((r.read_i32().unwrap(), r.read_i32().unwrap()), (5, 6));
        assert_eq!(r.remaining(), 0);
        assert_eq!(end.advance(20.49), None);
        assert_eq!(end.advance(20.5), Some(Action::Dim));
        assert_eq!(end.advance(21.49), None);
        assert_eq!(end.advance(21.5), Some(Action::Restart));
        assert_eq!(end.advance(22.0), None);
    }
}
