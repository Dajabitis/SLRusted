//! What is kept for a report while `rspark profiler` records.

use std::time::{Duration, Instant};

use super::parts::Pieces;
use super::plugins::{Cost, Host, Usage, Usages, add_usage, doing, host, shown};
use super::report::{self, Heading};

pub(super) const LONGEST_RECORDING: Duration = Duration::from_secs(3600);
pub(super) const SLOWEST_TICKS: usize = 10;
/// A plugin call that took less than this part of a slow tick is not why it was slow.
pub(super) const WORTH_NAMING: u64 = 10;

/// One second of a recording.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Point {
    pub(super) ticks: u32,
    /// The ticks, and the passes of an idle server.
    pub(super) passes: u32,
    pub(super) idle: bool,
    pub(super) busy_ns: u64,
    pub(super) slowest_ns: u64,
}

#[derive(Clone, Debug)]
pub(super) struct SlowTick {
    pub(super) after: Duration,
    pub(super) pieces: Pieces,
    /// The plugin call that took longest.
    pub(super) plugin: Option<SlowCall>,
}

#[derive(Clone, Debug)]
pub(super) struct SlowCall {
    pub(super) plugin: String,
    pub(super) host: Host,
    pub(super) operation: String,
    pub(super) ns: u64,
}

impl SlowTick {
    pub(super) fn busy_ns(&self) -> u64 {
        self.pieces.iter().sum()
    }
}

#[derive(Debug)]
pub(super) struct Recording {
    pub(super) started: Instant,
    pub(super) ends: Instant,
    pub(super) points: Vec<Point>,
    /// How long every tick took, and every pass of an idle server.
    pub(super) ticks: Vec<u64>,
    pub(super) pieces: Pieces,
    pub(super) usages: Usages,
    pub(super) slowest: Vec<SlowTick>,
    pub(super) most_players: usize,
}

/// A finished recording, to be written to a file.
#[derive(Debug)]
pub struct Report {
    pub(super) recording: Recording,
    pub(super) lasted: Duration,
    pub(super) tickrate: u32,
}

impl Report {
    pub fn html(&self, heading: &Heading) -> String {
        report::html(self, heading)
    }

    /// How long the server idled.
    pub(super) fn idled(&self) -> Duration {
        let points = self.recording.points.iter().enumerate();
        points
            .filter(|(_, point)| point.idle)
            .map(|(second, _)| {
                let left = self
                    .lasted
                    .saturating_sub(Duration::from_secs(second as u64));
                left.min(Duration::from_secs(1))
            })
            .sum()
    }

    /// The ticks per second while it did not idle, if that was long enough to tell.
    pub(super) fn tps(&self) -> Option<f64> {
        let awake = self.lasted.saturating_sub(self.idled()).as_secs_f64();
        let points = self.recording.points.iter().filter(|point| !point.idle);
        let ticks: u32 = points.map(|point| point.ticks).sum();
        if self.idled() == Duration::ZERO {
            Some(f64::from(ticks) / awake.max(1.0))
        } else {
            (awake >= 1.0).then(|| f64::from(ticks) / awake)
        }
    }
}

impl Recording {
    pub(super) fn tick(
        &mut self,
        now: Instant,
        pieces: Pieces,
        costs: &[Cost],
        is_tick: bool,
        idle: bool,
    ) {
        let after = now.saturating_duration_since(self.started);
        let busy_ns: u64 = pieces.iter().sum();
        // A second in which the server stood still has a point too.
        let second = after.as_secs() as usize;
        if self.points.len() <= second {
            self.points.resize(second + 1, Point::default());
        }
        let point = &mut self.points[second];
        point.ticks += u32::from(is_tick);
        point.passes += 1;
        point.idle |= idle;
        point.busy_ns += busy_ns;
        point.slowest_ns = point.slowest_ns.max(busy_ns);
        self.ticks.push(busy_ns);
        for (sum, piece) in self.pieces.iter_mut().zip(pieces) {
            *sum += piece;
        }
        for cost in costs {
            let usage = Usage {
                calls: cost.calls,
                total_ns: cost.total_ns,
                max_ns: cost.max_ns,
            };
            add_usage(&mut self.usages, &cost.plugin, &cost.operation, usage);
        }
        let is_slow = self.slowest.len() < SLOWEST_TICKS
            || self
                .slowest
                .last()
                .is_some_and(|last| busy_ns > last.busy_ns());
        if is_slow {
            let plugin = costs
                .iter()
                .max_by_key(|cost| cost.max_ns)
                .filter(|cost| cost.max_ns >= busy_ns / WORTH_NAMING)
                .map(|cost| SlowCall {
                    plugin: shown(&cost.plugin),
                    host: host(&cost.plugin),
                    operation: doing(&cost.operation).to_owned(),
                    ns: cost.max_ns,
                });
            self.slowest.push(SlowTick {
                after,
                pieces,
                plugin,
            });
            self.slowest
                .sort_by_key(|tick| std::cmp::Reverse(tick.busy_ns()));
            self.slowest.truncate(SLOWEST_TICKS);
        }
    }
}
