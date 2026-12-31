//! `rspark`: what a tick of the server spends its time on, and which plugin takes how much of it.
//! The idea is that of spark by lucko for Minecraft; the code is not.
//!
//! The game loop tells about every pass and every tick. The last minutes are always kept, and a
//! recording can be turned on for a report. Nothing here knows players by name, id or address.

mod parts;
mod plugins;
mod recording;
mod report;
mod text;

use std::collections::VecDeque;
use std::time::{Duration, Instant};

pub use parts::{Piece, Pieces};
pub use plugins::Cost;
use plugins::{Usage, Usages, add_usage, take_apart};
pub use recording::Report;
use recording::{LONGEST_RECORDING, Recording};
pub use report::Heading;

/// The windows of `rspark tps`.
const WINDOWS: [(&str, Duration); 3] = [
    ("10 s", Duration::from_secs(10)),
    ("1 min", Duration::from_secs(60)),
    ("5 min", Duration::from_secs(300)),
];
/// What `rspark plugins` looks back at.
const PLUGIN_SECONDS: usize = 60;

#[derive(Clone, Copy, Debug, Default)]
pub struct Health {
    /// Of one core, so more than 100 with several.
    pub cpu_percent: Option<f64>,
    pub memory_bytes: Option<u64>,
    pub players: usize,
    pub objects: usize,
}

#[derive(Debug)]
struct Tick {
    at: Instant,
    busy_ns: u64,
    /// Not one of the passes without a tick that an idle server makes.
    is_tick: bool,
}

#[derive(Debug, Default)]
struct Second {
    /// With the passes of an idle server.
    ticks: u32,
    usages: Usages,
}

#[derive(Debug)]
pub struct Rspark {
    /// The first tick.
    started: Option<Instant>,
    tickrate: u32,
    /// Since the last tick.
    pieces: Pieces,
    ticks: VecDeque<Tick>,
    seconds: VecDeque<Second>,
    second_started: Instant,
    health: Health,
    recording: Option<Recording>,
    finished: Option<Report>,
}

impl Rspark {
    pub fn new(now: Instant, tickrate: u32) -> Self {
        Self {
            started: None,
            tickrate: tickrate.max(1),
            pieces: Pieces::default(),
            ticks: VecDeque::new(),
            seconds: VecDeque::from([Second::default()]),
            second_started: now,
            health: Health::default(),
            recording: None,
            finished: None,
        }
    }

    pub fn set_tickrate(&mut self, tickrate: u32) {
        self.tickrate = tickrate.max(1);
    }

    /// A pass of the game loop, which is there several times for every tick.
    pub fn pass(&mut self, pieces: Pieces) {
        for (sum, piece) in self.pieces.iter_mut().zip(pieces) {
            *sum += piece;
        }
    }

    /// The last pass had a tick. `costs` is what plugins did since the one before.
    pub fn tick(&mut self, now: Instant, costs: Vec<Cost>) {
        self.add(now, costs, true, false);
    }

    /// The last pass was one of an idle server. It has a tick only about once a second then, but
    /// passes go on, and all of them together would look like one tick that took far too long.
    pub fn idle_pass(&mut self, now: Instant, costs: Vec<Cost>, is_tick: bool) {
        self.add(now, costs, is_tick, true);
    }

    fn add(&mut self, now: Instant, mut costs: Vec<Cost>, is_tick: bool, idle: bool) {
        take_apart(&mut costs);
        // The server may take long to start, which is not a time without ticks.
        self.started.get_or_insert(now);
        let pieces = std::mem::take(&mut self.pieces);
        let busy_ns = pieces.iter().sum();
        self.ticks.push_back(Tick {
            at: now,
            busy_ns,
            is_tick,
        });
        let longest = WINDOWS[WINDOWS.len() - 1].1;
        while self
            .ticks
            .front()
            .is_some_and(|tick| now.saturating_duration_since(tick.at) > longest)
        {
            self.ticks.pop_front();
        }
        if let Some(second) = self.seconds.back_mut() {
            second.ticks += 1;
            for cost in &costs {
                let usage = Usage {
                    calls: cost.calls,
                    total_ns: cost.total_ns,
                    max_ns: cost.max_ns,
                };
                add_usage(&mut second.usages, &cost.plugin, &cost.operation, usage);
            }
        }
        if let Some(recording) = &mut self.recording {
            recording.tick(now, pieces, &costs, is_tick, idle);
            if now >= recording.ends {
                self.stop(now);
            }
        }
    }

    /// Whether a second is over and [`Self::second`] wants to be told about the server.
    pub fn is_second_over(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.second_started) >= Duration::from_secs(1)
    }

    pub fn second(&mut self, now: Instant, health: Health) {
        self.second_started = now;
        self.health = health;
        self.seconds.push_back(Second::default());
        // The one that has just begun is there too.
        while self.seconds.len() > PLUGIN_SECONDS + 1 {
            self.seconds.pop_front();
        }
        if let Some(recording) = &mut self.recording {
            recording.most_players = recording.most_players.max(health.players);
        }
    }

    pub fn is_recording(&self) -> bool {
        self.recording.is_some()
    }

    /// How long the recording runs and how long it still goes on.
    pub fn recording(&self, now: Instant) -> Option<(Duration, Duration)> {
        self.recording.as_ref().map(|recording| {
            (
                now.saturating_duration_since(recording.started),
                recording.ends.saturating_duration_since(now),
            )
        })
    }

    /// Records until [`Self::stop`], or for `length`, which is an hour at most.
    pub fn start(&mut self, now: Instant, length: Option<Duration>) -> Result<Duration, String> {
        if self.is_recording() {
            return Err("Already recording. Use \"rspark profiler stop\" first.".to_owned());
        }
        let length = length.unwrap_or(LONGEST_RECORDING).min(LONGEST_RECORDING);
        self.recording = Some(Recording {
            started: now,
            ends: now + length,
            points: Vec::new(),
            ticks: Vec::new(),
            pieces: Pieces::default(),
            usages: Usages::new(),
            slowest: Vec::new(),
            most_players: self.health.players,
        });
        Ok(length)
    }

    /// Ends the recording; [`Self::take_report`] has it then.
    pub fn stop(&mut self, now: Instant) -> bool {
        let Some(recording) = self.recording.take() else {
            return false;
        };
        self.finished = Some(Report {
            lasted: now.saturating_duration_since(recording.started),
            recording,
            tickrate: self.tickrate,
        });
        true
    }

    /// Forgets the recording.
    pub fn cancel(&mut self) -> bool {
        self.recording.take().is_some()
    }

    pub fn take_report(&mut self) -> Option<Report> {
        self.finished.take()
    }

    fn budget_ns(&self) -> u64 {
        1_000_000_000 / u64::from(self.tickrate)
    }
}

#[cfg(test)]
mod tests;
