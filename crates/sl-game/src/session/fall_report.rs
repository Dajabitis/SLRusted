//! Console lines about a death in a pit: where the player was for the last seconds, on the
//! server and by their own account. A floor that only one of the two has shows here.

use std::collections::VecDeque;

use sl_net::ConnectionId;
use sl_physics::Filter;

use super::Session;
use crate::geometry::Vec3;
use crate::players::Players;

const SAMPLE_INTERVAL: f64 = 0.25;
const SAMPLES: usize = 14;
/// How far below the last footing its collider is looked for.
const FOOTING_REACH: f32 = 3.0;

#[derive(Clone, Copy, Debug)]
pub(super) struct FallSample {
    pub at: f64,
    pub server: Vec3,
    pub client: Option<Vec3>,
    pub grounded: bool,
    /// The server sent the client back to its own position.
    pub corrected: bool,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct FallTrace {
    samples: VecDeque<FallSample>,
    footing: Option<Vec3>,
}

impl FallTrace {
    pub(super) fn note(&mut self, sample: FallSample) {
        if sample.grounded {
            self.footing = Some(sample.server);
        }
        let landed_or_left = self
            .samples
            .back()
            .is_none_or(|last| last.grounded != sample.grounded);
        let due = self
            .samples
            .back()
            .is_none_or(|last| sample.at - last.at >= SAMPLE_INTERVAL);
        if !due && !landed_or_left && !sample.corrected {
            return;
        }
        if self.samples.len() == SAMPLES {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);
    }

    fn lines(&self, now: f64) -> impl Iterator<Item = String> {
        self.samples.iter().map(move |s| {
            format!(
                "  {:5.2} s ago: server {}, client {}{}{}",
                now - s.at,
                place(s.server),
                s.client.map_or_else(|| "-".to_owned(), place),
                if s.grounded { ", on the ground" } else { "" },
                if s.corrected { ", moved back" } else { "" },
            )
        })
    }
}

fn place([x, y, z]: Vec3) -> String {
    format!("({x:.2}, {y:.2}, {z:.2})")
}

impl Session {
    /// The lines for the console since the last call.
    pub fn take_fall_reports(&mut self) -> Vec<String> {
        std::mem::take(&mut self.fall_reports)
    }

    pub(super) fn report_pit_death(
        &mut self,
        conn: ConnectionId,
        role: i8,
        mask: Option<u32>,
        players: &Players,
        now: f64,
    ) {
        let Some(trace) = self.fall_traces.remove(&conn) else {
            return;
        };
        let player = players.get(conn).map_or(0, |p| p.player_id);
        self.fall_reports.push(format!(
            "Player {player} (role {role}) died in a pit. Where they were:"
        ));
        self.fall_reports.extend(trace.lines(now));
        // The last footing can be the bottom of the pit itself, so it comes with its place.
        let footing =
            trace
                .footing
                .zip(self.physics.as_ref())
                .zip(mask)
                .and_then(|((at, physics), mask)| {
                    let hit = physics.raycast(
                        at,
                        [0.0, -1.0, 0.0],
                        FOOTING_REACH,
                        Filter::solid(mask),
                    )?;
                    Some((at, physics.instance(hit.instance)?.path.clone()))
                });
        if let Some((at, path)) = footing {
            self.fall_reports
                .push(format!("  last footing {}: {path}", place(at)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(at: f64, grounded: bool, corrected: bool) -> FallSample {
        FallSample {
            at,
            server: [1.0, 2.0, 3.0],
            client: None,
            grounded,
            corrected,
        }
    }

    #[test]
    fn a_trace_keeps_the_last_seconds_and_every_change() {
        let mut trace = FallTrace::default();
        for i in 0..600 {
            trace.note(sample(f64::from(i) / 60.0, true, false));
        }
        assert_eq!(trace.samples.len(), SAMPLES);
        assert!(trace.samples[0].at > 6.0);
        trace.note(sample(10.0, false, false));
        trace.note(sample(10.01, false, false));
        trace.note(sample(10.02, false, true));
        let lines: Vec<_> = trace.lines(10.02).collect();
        assert_eq!(lines.len(), SAMPLES);
        assert!(lines[SAMPLES - 2].starts_with("   0.02 s ago"));
        assert!(!lines[SAMPLES - 2].contains("ground"));
        assert!(lines[SAMPLES - 1].ends_with("moved back"));
        assert!(trace.footing.is_some());
    }
}
