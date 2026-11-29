//! The multi-rate timeline: registration, ordered wake-ups, legacy mode and metrics.
//!
//! This is a standalone decision engine. It owns no game state and starts no threads; the
//! integrator feeds it a monotonic wall timestamp and applies the returned due work on the
//! authoritative thread in the returned order.

use std::fmt;

use crate::clock::{
    ClockDomain, ClockError, ClockMetrics, Due, Rate, Schedule, SystemClock, SystemId, TimerId,
};
use crate::deadlines::{DeadlineQueue, EventQueue, QueueError};
use crate::time::{Scale, SimulationTime, Timestamp};

pub const DEFAULT_EVENT_CAPACITY: usize = 4_096;
pub const DEFAULT_TIMER_CAPACITY: usize = 4_096;
pub const DEFAULT_MAX_EVENTS_PER_POLL: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimelineError {
    ReservedSystemId,
    AlreadyRegistered(SystemId),
    UnknownSystem(SystemId),
    NotEventDriven(SystemId),
    Clock(ClockError),
    Queue(QueueError),
}

impl fmt::Display for TimelineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ReservedSystemId => write!(f, "system id is reserved for timers"),
            Self::AlreadyRegistered(id) => write!(f, "system {:?} is already registered", id),
            Self::UnknownSystem(id) => write!(f, "system {:?} is not registered", id),
            Self::NotEventDriven(id) => write!(f, "system {:?} is not event-driven", id),
            Self::Clock(error) => write!(f, "clock: {error}"),
            Self::Queue(error) => write!(f, "queue: {error}"),
        }
    }
}

impl std::error::Error for TimelineError {}

impl From<ClockError> for TimelineError {
    fn from(error: ClockError) -> Self {
        Self::Clock(error)
    }
}

impl From<QueueError> for TimelineError {
    fn from(error: QueueError) -> Self {
        Self::Queue(error)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Advance {
    pub wall: Timestamp,
    pub simulation: Timestamp,
    pub delivered: usize,
}

/// One authoritative timeline. Registration order breaks ties between equal deadlines, so a
/// sequential replay of the same inputs produces exactly the same order of due work.
#[derive(Clone, Debug)]
pub struct Timeline {
    wall: Timestamp,
    simulation: SimulationTime,
    clocks: Vec<SystemClock>,
    events: EventQueue,
    timers: DeadlineQueue,
    sequence: u64,
    max_events_per_poll: usize,
}

impl Timeline {
    pub fn new(start: Timestamp) -> Self {
        Self::with_limits(
            start,
            DEFAULT_EVENT_CAPACITY,
            DEFAULT_TIMER_CAPACITY,
            DEFAULT_MAX_EVENTS_PER_POLL,
        )
    }

    pub fn with_limits(
        start: Timestamp,
        event_capacity: usize,
        timer_capacity: usize,
        max_events_per_poll: usize,
    ) -> Self {
        Self {
            wall: start,
            simulation: SimulationTime::new(start, Scale::ONE),
            clocks: Vec::new(),
            events: EventQueue::new(event_capacity),
            timers: DeadlineQueue::new(timer_capacity),
            sequence: 0,
            max_events_per_poll: max_events_per_poll.max(1),
        }
    }

    pub fn register(&mut self, id: SystemId, schedule: Schedule) -> Result<(), TimelineError> {
        if id == SystemId::TIMERS {
            return Err(TimelineError::ReservedSystemId);
        }
        if self.clocks.iter().any(|clock| clock.id() == id) {
            return Err(TimelineError::AlreadyRegistered(id));
        }
        self.clocks.push(SystemClock::new(id, schedule, self.wall));
        Ok(())
    }

    /// Queues a rate change. It is installed at the next step boundary, and is deferred while
    /// earlier fixed steps are still pending.
    pub fn set_rate(&mut self, id: SystemId, rate: Rate) -> Result<(), TimelineError> {
        let clock = self
            .clocks
            .iter_mut()
            .find(|clock| clock.id() == id)
            .ok_or(TimelineError::UnknownSystem(id))?;
        clock.set_rate(rate)?;
        Ok(())
    }

    /// Changes the simulation/wall ratio at the next update boundary.
    pub fn set_scale(&mut self, scale: Scale) {
        self.simulation.set_scale(scale);
    }

    pub fn schedule_timer(
        &mut self,
        id: TimerId,
        due: Timestamp,
        domain: ClockDomain,
    ) -> Result<(), TimelineError> {
        self.timers.schedule(id, due, domain)?;
        Ok(())
    }

    pub fn cancel_timer(&mut self, id: TimerId) -> bool {
        self.timers.cancel(id)
    }

    /// Pushes an event for an event-driven system with the current time of its domain as the
    /// arrival stamp. A full queue reports an error; the event is never silently discarded.
    pub fn push_event(&mut self, system: SystemId, payload: u64) -> Result<(), TimelineError> {
        let schedule = self
            .clocks
            .iter()
            .find(|clock| clock.id() == system)
            .map(SystemClock::schedule)
            .ok_or(TimelineError::UnknownSystem(system))?;
        let Schedule::EventDriven { domain } = schedule else {
            return Err(TimelineError::NotEventDriven(system));
        };
        let arrival = self.domain_now(domain);
        self.events.push(system, domain, arrival, payload)?;
        Ok(())
    }

    /// Advances both clocks to `wall_now` and appends all due work to `out`, ordered by
    /// `(domain, deadline, insertion, system)`. Existing entries in `out` are not reordered.
    pub fn advance(&mut self, wall_now: Timestamp, out: &mut Vec<Due>) -> Advance {
        if wall_now > self.wall {
            self.wall = wall_now;
        }
        let sim_now = self.simulation.advance(self.wall);
        let start = out.len();
        for clock in &mut self.clocks {
            clock.poll(self.wall, sim_now, &mut self.sequence, out);
        }
        self.events.drain(
            self.max_events_per_poll,
            self.wall,
            sim_now,
            &mut self.sequence,
            out,
        );
        self.timers
            .poll(self.wall, sim_now, &mut self.sequence, out);
        out[start..].sort_by_key(Due::sort_key);
        Advance {
            wall: self.wall,
            simulation: sim_now,
            delivered: out.len() - start,
        }
    }

    pub fn clock(&self, id: SystemId) -> Option<&SystemClock> {
        self.clocks.iter().find(|clock| clock.id() == id)
    }

    pub fn metrics(&self, id: SystemId) -> Option<ClockMetrics> {
        let clock = self.clock(id)?;
        let now = self.domain_now(clock.schedule().domain());
        Some(clock.metrics(now))
    }

    /// Re-anchors a clock after a round restart. Discards its pending fixed steps and is
    /// recorded in `ClockMetrics::resyncs`; not for ordinary frames.
    pub fn resync(&mut self, id: SystemId) -> Option<()> {
        let now = self.domain_now(self.clock(id)?.schedule().domain());
        self.clocks
            .iter_mut()
            .find(|clock| clock.id() == id)?
            .resync(now);
        Some(())
    }

    pub fn reset_metrics(&mut self, id: SystemId) -> Option<()> {
        let now = self.domain_now(self.clock(id)?.schedule().domain());
        self.clocks
            .iter_mut()
            .find(|clock| clock.id() == id)?
            .reset_metrics(now);
        Some(())
    }

    pub fn wall_now(&self) -> Timestamp {
        self.wall
    }

    pub fn simulation_now(&self) -> Timestamp {
        self.simulation.now()
    }

    pub fn scale(&self) -> Scale {
        self.simulation.scale()
    }

    pub fn pending_events(&self) -> usize {
        self.events.len()
    }

    pub fn pending_timers(&self) -> usize {
        self.timers.len()
    }

    pub fn late_timer_fires(&self) -> u64 {
        self.timers.late_fires()
    }

    fn domain_now(&self, domain: ClockDomain) -> Timestamp {
        match domain {
            ClockDomain::Wall => self.wall,
            ClockDomain::Simulation => self.simulation.now(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::{CatchUp, DueReason};

    fn timeline() -> Timeline {
        Timeline::new(Timestamp::ZERO)
    }

    #[test]
    fn registration_rejects_duplicates_and_reserved_ids() {
        let mut timeline = timeline();
        let id = SystemId::new(5);
        assert!(
            timeline
                .register(
                    id,
                    Schedule::Fixed {
                        domain: ClockDomain::Wall,
                        rate: Rate::new(60).unwrap(),
                        catch_up: CatchUp::new(4),
                    }
                )
                .is_ok()
        );
        assert_eq!(
            timeline.register(
                id,
                Schedule::EventDriven {
                    domain: ClockDomain::Wall,
                }
            ),
            Err(TimelineError::AlreadyRegistered(id))
        );
        assert_eq!(
            timeline.register(
                SystemId::TIMERS,
                Schedule::EventDriven {
                    domain: ClockDomain::Wall,
                }
            ),
            Err(TimelineError::ReservedSystemId)
        );
    }

    #[test]
    fn unknown_systems_and_wrong_event_targets_are_rejected() {
        let mut timeline = timeline();
        let unknown = SystemId::new(42);
        assert_eq!(
            timeline.push_event(unknown, 1),
            Err(TimelineError::UnknownSystem(unknown))
        );
        assert_eq!(
            timeline.set_rate(unknown, Rate::new(60).unwrap()),
            Err(TimelineError::UnknownSystem(unknown))
        );
        let fixed = SystemId::new(1);
        timeline
            .register(
                fixed,
                Schedule::Fixed {
                    domain: ClockDomain::Wall,
                    rate: Rate::new(60).unwrap(),
                    catch_up: CatchUp::new(1),
                },
            )
            .unwrap();
        assert_eq!(
            timeline.push_event(fixed, 1),
            Err(TimelineError::NotEventDriven(fixed))
        );
    }

    #[test]
    fn advance_keeps_existing_output_and_returns_only_new_due_work() {
        let mut timeline = timeline();
        timeline
            .register(
                SystemId::new(1),
                Schedule::EventDriven {
                    domain: ClockDomain::Wall,
                },
            )
            .unwrap();
        let mut out = vec![Due {
            system: SystemId::new(99),
            domain: ClockDomain::Wall,
            order_time: Timestamp::ZERO,
            order_seq: 0,
            sim_time: Timestamp::ZERO,
            reason: DueReason::Timer {
                timer: TimerId::new(1),
                due: Timestamp::ZERO,
                late_ns: 0,
            },
        }];
        let first = timeline.advance(Timestamp::ZERO, &mut out);
        assert_eq!((first.delivered, out.len()), (0, 1));
        timeline.push_event(SystemId::new(1), 7).unwrap();
        let second = timeline.advance(Timestamp::ZERO, &mut out);
        assert_eq!((second.delivered, out.len()), (1, 2));
        assert_eq!(out[0].system, SystemId::new(99));
    }
}
