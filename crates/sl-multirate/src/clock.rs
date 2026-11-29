//! Independent per-system clocks with fixed timesteps, bounded catch-up and metrics.
//!
//! A clock does not execute work. It only reports the ordered deadlines at which a system is
//! allowed to run. Deadlines are derived from an absolute `(anchor, tick, rate)` triple with
//! integer arithmetic, so a long run never accumulates rounding error.

use std::fmt;
use std::num::NonZeroU32;
use std::time::Duration;

use crate::time::Timestamp;

pub const NANOS_PER_SECOND: u128 = 1_000_000_000;

/// Identifies one registered subsystem clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SystemId(u16);

impl SystemId {
    /// Reserved for timer fires; timers do not need a registered system.
    pub const TIMERS: Self = Self(u16::MAX);

    pub const fn new(id: u16) -> Self {
        Self(id)
    }

    pub const fn get(self) -> u16 {
        self.0
    }
}

/// Which time scale drives a clock. Wall time never slows down in idle mode; simulation time
/// follows `IdleMode`'s 0.01 scale.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ClockDomain {
    Wall,
    Simulation,
}

impl ClockDomain {
    pub const fn rank(self) -> u8 {
        match self {
            Self::Wall => 0,
            Self::Simulation => 1,
        }
    }
}

/// Target frequency of a clock. Bounded to keep deadline arithmetic predictable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rate(NonZeroU32);

impl Rate {
    pub const MAX_HZ: u32 = 1_000;

    pub fn new(hz: u32) -> Option<Self> {
        if hz == 0 || hz > Self::MAX_HZ {
            return None;
        }
        NonZeroU32::new(hz).map(Self)
    }

    pub const fn hz(self) -> u32 {
        self.0.get()
    }

    pub fn period_ns(self) -> u128 {
        NANOS_PER_SECOND / u128::from(self.hz())
    }

    /// Legacy gate uses `Duration::from_secs_f64(1.0 / tickrate)`, which rounds differently
    /// from the exact rational grid. Preserving it keeps compatibility mode byte-for-byte
    /// equivalent to the current `IdleMode::gameplay_due`.
    pub fn legacy_period(self) -> Duration {
        Duration::from_secs_f64(1.0 / f64::from(self.hz()))
    }
}

/// Maximum number of fixed steps issued in one poll.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CatchUp {
    max_steps: u16,
}

impl CatchUp {
    pub const fn new(max_steps: u16) -> Self {
        Self {
            max_steps: if max_steps == 0 { 1 } else { max_steps },
        }
    }

    pub const fn max_steps(self) -> usize {
        self.max_steps as usize
    }
}

/// How a system is woken. Frequencies are experimental; nothing is wired to the server loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Schedule {
    /// Exact fixed grid with bounded catch-up. Missing steps are deferred, never skipped.
    Fixed {
        domain: ClockDomain,
        rate: Rate,
        catch_up: CatchUp,
    },
    /// Previous sequential gate: one step at most, `next = now + interval`, no catch-up.
    Legacy { domain: ClockDomain, rate: Rate },
    /// Runs only when an event is pushed; polling never generates work for it.
    EventDriven { domain: ClockDomain },
}

impl Schedule {
    pub const fn domain(&self) -> ClockDomain {
        match self {
            Self::Fixed { domain, .. }
            | Self::Legacy { domain, .. }
            | Self::EventDriven { domain } => *domain,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TimerId(u64);

impl TimerId {
    pub const fn new(id: u64) -> Self {
        Self(id)
    }

    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Why a system was woken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DueReason {
    FixedStep {
        /// Integer ceiling of the ideal deadline on the clock's grid.
        deadline: Timestamp,
        /// Monotonic 1-based step number of this clock.
        step: u64,
    },
    Event {
        /// Insertion sequence of the event in the event queue.
        event_seq: u64,
        /// Opaque payload supplied by the caller; the scheduler never interprets it.
        payload: u64,
    },
    Timer {
        timer: TimerId,
        due: Timestamp,
        late_ns: u128,
    },
}

/// One ordered unit of due work. The caller applies it on the owner thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Due {
    pub system: SystemId,
    pub domain: ClockDomain,
    /// Deadline (fixed/timer) or arrival (event) on `domain`'s time scale.
    pub order_time: Timestamp,
    /// Stable tie-break assigned by the scheduler; earlier registration/insertion wins.
    pub order_seq: u64,
    /// Simulation time sampled when the work was issued.
    pub sim_time: Timestamp,
    pub reason: DueReason,
}

impl Due {
    /// Wall and simulation times are separate scales and are never compared to each other.
    pub(crate) fn sort_key(&self) -> (u8, u128, u64, u16) {
        (
            self.domain.rank(),
            self.order_time.as_nanos(),
            self.order_seq,
            self.system.get(),
        )
    }
}

/// Independent metrics per clock. `actual_hz` is the average since construction or the last
/// [`SystemClock::reset_metrics`] call, measured on the clock's own time scale.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ClockMetrics {
    pub target_hz: f64,
    pub actual_hz: f64,
    pub missed_deadlines: u64,
    pub late_deliveries: u64,
    pub backlog: u64,
    pub delivered_steps: u64,
    pub resyncs: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClockError {
    EventDrivenHasNoRate,
}

impl fmt::Display for ClockError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EventDrivenHasNoRate => write!(f, "event-driven clocks have no tick rate"),
        }
    }
}

impl std::error::Error for ClockError {}

/// One subsystem's clock. No threads, no shared state, no unsafe code.
#[derive(Clone, Debug)]
pub struct SystemClock {
    id: SystemId,
    schedule: Schedule,
    active_rate: Option<Rate>,
    pending_rate: Option<Rate>,
    /// Fixed: immutable origin of the current grid. Legacy: next gate timestamp.
    anchor: Timestamp,
    last_deadline: Option<Timestamp>,
    tick: u64,
    total_ticks: u64,
    missed_deadlines: u64,
    late_deliveries: u64,
    window_start: Timestamp,
    window_ticks: u64,
    resyncs: u64,
}

impl SystemClock {
    pub(crate) fn new(id: SystemId, schedule: Schedule, now: Timestamp) -> Self {
        let active_rate = match schedule {
            Schedule::Fixed { rate, .. } | Schedule::Legacy { rate, .. } => Some(rate),
            Schedule::EventDriven { .. } => None,
        };
        Self {
            id,
            schedule,
            active_rate,
            pending_rate: None,
            anchor: now,
            last_deadline: None,
            tick: 0,
            total_ticks: 0,
            missed_deadlines: 0,
            late_deliveries: 0,
            window_start: now,
            window_ticks: 0,
            resyncs: 0,
        }
    }

    pub const fn id(&self) -> SystemId {
        self.id
    }

    pub const fn schedule(&self) -> Schedule {
        self.schedule
    }

    /// Change rate safely: the new rate is installed only at a step boundary, and never while
    /// earlier fixed steps are still backlogged.
    pub fn set_rate(&mut self, rate: Rate) -> Result<(), ClockError> {
        if matches!(self.schedule, Schedule::EventDriven { .. }) {
            return Err(ClockError::EventDrivenHasNoRate);
        }
        if self.active_rate == Some(rate) {
            self.pending_rate = None;
        } else {
            self.pending_rate = Some(rate);
        }
        Ok(())
    }

    pub fn pending_rate(&self) -> Option<Rate> {
        self.pending_rate
    }

    /// Next deadline on this clock's time scale, if it has one.
    pub fn next_deadline(&self) -> Option<Timestamp> {
        let rate = self.pending_rate.or(self.active_rate)?;
        match self.schedule {
            Schedule::Fixed { .. } => Some(self.deadline(self.tick + 1, rate)),
            Schedule::Legacy { .. } => Some(self.anchor),
            Schedule::EventDriven { .. } => None,
        }
    }

    pub fn last_deadline(&self) -> Option<Timestamp> {
        self.last_deadline
    }

    /// Fixed steps waiting for a future poll. A counter, not a growing queue.
    pub fn backlog(&self, now: Timestamp) -> u64 {
        match self.schedule {
            Schedule::Fixed { .. } => {
                let rate = self.active_rate.expect("fixed clock always has a rate");
                let elapsed = now.as_nanos().saturating_sub(self.anchor.as_nanos());
                let due = elapsed
                    .saturating_mul(u128::from(rate.hz()))
                    .saturating_div(NANOS_PER_SECOND);
                due.saturating_sub(u128::from(self.tick))
                    .min(u64::MAX as u128) as u64
            }
            Schedule::Legacy { .. } | Schedule::EventDriven { .. } => 0,
        }
    }

    pub fn metrics(&self, now: Timestamp) -> ClockMetrics {
        let elapsed = now.as_nanos().saturating_sub(self.window_start.as_nanos());
        let actual_hz = if elapsed == 0 {
            0.0
        } else {
            self.window_ticks as f64 * NANOS_PER_SECOND as f64 / elapsed as f64
        };
        ClockMetrics {
            target_hz: self.active_rate.map_or(0.0, |rate| f64::from(rate.hz())),
            actual_hz,
            missed_deadlines: self.missed_deadlines,
            late_deliveries: self.late_deliveries,
            backlog: self.backlog(now),
            delivered_steps: self.total_ticks,
            resyncs: self.resyncs,
        }
    }

    /// Explicitly re-anchors the grid at a safe boundary (round restart). Pending fixed steps
    /// are intentionally discarded and counted; never call this from an ordinary frame.
    pub fn resync(&mut self, now: Timestamp) {
        self.anchor = now;
        self.last_deadline = None;
        self.tick = 0;
        self.pending_rate = None;
        self.resyncs = self.resyncs.saturating_add(1);
        self.reset_metrics(now);
    }

    pub fn reset_metrics(&mut self, now: Timestamp) {
        self.window_start = now;
        self.window_ticks = 0;
    }

    pub(crate) fn poll(
        &mut self,
        wall: Timestamp,
        sim: Timestamp,
        sequence: &mut u64,
        out: &mut Vec<Due>,
    ) {
        let domain = self.schedule.domain();
        let now = Self::domain_now(domain, wall, sim);
        match self.schedule {
            Schedule::Fixed { catch_up, .. } => self.poll_fixed(now, sim, catch_up, sequence, out),
            Schedule::Legacy { .. } => self.poll_legacy(now, sim, sequence, out),
            Schedule::EventDriven { .. } => {}
        }
    }

    fn domain_now(domain: ClockDomain, wall: Timestamp, sim: Timestamp) -> Timestamp {
        match domain {
            ClockDomain::Wall => wall,
            ClockDomain::Simulation => sim,
        }
    }

    fn poll_fixed(
        &mut self,
        now: Timestamp,
        sim: Timestamp,
        catch_up: CatchUp,
        sequence: &mut u64,
        out: &mut Vec<Due>,
    ) {
        self.apply_pending_rate(now);
        let rate = self.active_rate.expect("fixed clock always has a rate");
        let mut issued = 0;
        while issued < catch_up.max_steps() && self.deadline_reached(now, rate) {
            let deadline = self.deadline(self.tick + 1, rate);
            let late_ns = now.as_nanos().saturating_sub(deadline.as_nanos());
            let step = self.tick.saturating_add(1);
            self.emit(
                out,
                sequence,
                sim,
                deadline,
                DueReason::FixedStep { deadline, step },
            );
            self.last_deadline = Some(deadline);
            self.tick = step;
            self.total_ticks = self.total_ticks.saturating_add(1);
            self.window_ticks = self.window_ticks.saturating_add(1);
            if late_ns > 0 {
                self.late_deliveries = self.late_deliveries.saturating_add(1);
            }
            if late_ns >= rate.period_ns() {
                self.missed_deadlines = self.missed_deadlines.saturating_add(1);
            }
            issued += 1;
        }
        if issued > 0 {
            self.apply_pending_rate(now);
        }
    }

    fn poll_legacy(
        &mut self,
        now: Timestamp,
        sim: Timestamp,
        sequence: &mut u64,
        out: &mut Vec<Due>,
    ) {
        if now < self.anchor {
            return;
        }
        let rate = self
            .pending_rate
            .or(self.active_rate)
            .expect("legacy clock has a rate");
        let deadline = self.anchor;
        self.emit(
            out,
            sequence,
            sim,
            deadline,
            DueReason::FixedStep {
                deadline,
                step: self.tick.saturating_add(1),
            },
        );
        self.last_deadline = Some(deadline);
        self.tick = self.tick.saturating_add(1);
        self.total_ticks = self.total_ticks.saturating_add(1);
        self.window_ticks = self.window_ticks.saturating_add(1);
        if now > deadline {
            self.late_deliveries = self.late_deliveries.saturating_add(1);
        }
        // The old gate anchors on the observation time, so skipped intervals are not replayed.
        self.anchor = now + rate.legacy_period();
        self.active_rate = Some(rate);
        self.pending_rate = None;
    }

    fn apply_pending_rate(&mut self, now: Timestamp) {
        let Some(rate) = self.pending_rate else {
            return;
        };
        if self.backlog(now) != 0 {
            return;
        }
        self.anchor = self.last_deadline().unwrap_or(self.anchor);
        self.last_deadline = Some(self.anchor);
        self.tick = 0;
        self.active_rate = Some(rate);
        self.pending_rate = None;
    }

    /// Exact integer grid test: tick `k` is due when `elapsed * hz >= k * 1e9`.
    fn deadline_reached(&self, now: Timestamp, rate: Rate) -> bool {
        let elapsed = now.as_nanos().saturating_sub(self.anchor.as_nanos());
        let target = u128::from(self.tick.saturating_add(1)).saturating_mul(NANOS_PER_SECOND);
        elapsed.saturating_mul(u128::from(rate.hz())) >= target
    }

    /// Ceiling of the ideal deadline, so the reported time is never earlier than the exact
    /// grid point at which the step became due.
    fn deadline(&self, step: u64, rate: Rate) -> Timestamp {
        let numerator = u128::from(step).saturating_mul(NANOS_PER_SECOND);
        let hz = u128::from(rate.hz());
        let offset = numerator.saturating_add(hz - 1) / hz;
        Timestamp::from_nanos(self.anchor.as_nanos().saturating_add(offset))
    }

    fn emit(
        &self,
        out: &mut Vec<Due>,
        sequence: &mut u64,
        sim: Timestamp,
        order_time: Timestamp,
        reason: DueReason,
    ) {
        out.push(Due {
            system: self.id,
            domain: self.schedule.domain(),
            order_time,
            order_seq: *sequence,
            sim_time: sim,
            reason,
        });
        *sequence = sequence.saturating_add(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixed(hz: u32, max_steps: u16) -> SystemClock {
        SystemClock::new(
            SystemId::new(1),
            Schedule::Fixed {
                domain: ClockDomain::Wall,
                rate: Rate::new(hz).unwrap(),
                catch_up: CatchUp::new(max_steps),
            },
            Timestamp::ZERO,
        )
    }

    #[test]
    fn rate_validation_rejects_zero_and_absurd_values() {
        assert!(Rate::new(0).is_none());
        assert!(Rate::new(Rate::MAX_HZ + 1).is_none());
        assert_eq!(Rate::new(255).unwrap().hz(), 255);
    }

    #[test]
    fn first_fixed_deadline_uses_exact_grid() {
        let mut clock = fixed(60, 4);
        let mut out = Vec::new();
        let mut sequence = 0;
        clock.poll(
            Timestamp::from_nanos(16_666_666),
            Timestamp::ZERO,
            &mut sequence,
            &mut out,
        );
        assert!(out.is_empty());
        clock.poll(
            Timestamp::from_nanos(16_666_667),
            Timestamp::ZERO,
            &mut sequence,
            &mut out,
        );
        assert_eq!(out.len(), 1);
        assert_eq!(
            out[0].reason,
            DueReason::FixedStep {
                deadline: Timestamp::from_nanos(16_666_667),
                step: 1,
            }
        );
    }

    #[test]
    fn catch_up_is_bounded_and_backlog_is_a_counter() {
        let mut clock = fixed(100, 2);
        let mut out = Vec::new();
        let mut sequence = 0;
        clock.poll(
            Timestamp::from_duration(Duration::from_secs(1)),
            Timestamp::ZERO,
            &mut sequence,
            &mut out,
        );
        assert_eq!(out.len(), 2);
        assert_eq!(
            clock.backlog(Timestamp::from_duration(Duration::from_secs(1))),
            98
        );
        out.clear();
        clock.poll(
            Timestamp::from_duration(Duration::from_secs(1)),
            Timestamp::ZERO,
            &mut sequence,
            &mut out,
        );
        assert_eq!(out.len(), 2);
        assert_eq!(
            out[0].reason,
            DueReason::FixedStep {
                deadline: Timestamp::from_duration(Duration::from_millis(30)),
                step: 3,
            }
        );
    }

    #[test]
    fn event_driven_clock_never_produces_ticks() {
        let mut clock = SystemClock::new(
            SystemId::new(2),
            Schedule::EventDriven {
                domain: ClockDomain::Wall,
            },
            Timestamp::ZERO,
        );
        assert_eq!(
            clock.set_rate(Rate::new(255).unwrap()),
            Err(ClockError::EventDrivenHasNoRate)
        );
        let mut out = Vec::new();
        let mut sequence = 0;
        clock.poll(
            Timestamp::from_duration(Duration::from_secs(60)),
            Timestamp::ZERO,
            &mut sequence,
            &mut out,
        );
        assert!(out.is_empty());
        assert_eq!(
            clock
                .metrics(Timestamp::from_duration(Duration::from_secs(60)))
                .target_hz,
            0.0
        );
    }
}
