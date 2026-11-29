//! Bounded event and deadline queues. Nothing here is dropped silently.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fmt;

use crate::clock::{ClockDomain, Due, DueReason, SystemId, TimerId};
use crate::time::Timestamp;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    pub system: SystemId,
    pub sequence: u64,
    pub arrival: Timestamp,
    pub domain: ClockDomain,
    pub payload: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QueueError {
    pub capacity: usize,
}

impl fmt::Display for QueueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "scheduler queue is full (capacity {})", self.capacity)
    }
}

impl std::error::Error for QueueError {}

/// FIFO of input events for event-driven systems. Capacity is fixed; a full queue returns an
/// error to the producer instead of dropping an event.
#[derive(Clone, Debug)]
pub struct EventQueue {
    capacity: usize,
    events: VecDeque<Event>,
    next_seq: u64,
    rejected: u64,
}

impl EventQueue {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            events: VecDeque::new(),
            next_seq: 0,
            rejected: 0,
        }
    }

    pub fn push(
        &mut self,
        system: SystemId,
        domain: ClockDomain,
        arrival: Timestamp,
        payload: u64,
    ) -> Result<u64, QueueError> {
        if self.events.len() >= self.capacity {
            self.rejected = self.rejected.saturating_add(1);
            return Err(QueueError {
                capacity: self.capacity,
            });
        }
        let sequence = self.next_seq;
        self.next_seq = self.next_seq.saturating_add(1);
        self.events.push_back(Event {
            system,
            sequence,
            arrival,
            domain,
            payload,
        });
        Ok(sequence)
    }

    pub fn drain(
        &mut self,
        max_events: usize,
        wall_now: Timestamp,
        sim_now: Timestamp,
        sequence: &mut u64,
        out: &mut Vec<Due>,
    ) -> usize {
        let mut delivered = 0;
        while delivered < max_events {
            let Some(event) = self.events.pop_front() else {
                break;
            };
            let now = match event.domain {
                ClockDomain::Wall => wall_now,
                ClockDomain::Simulation => sim_now,
            };
            if event.arrival > now {
                self.events.push_front(event);
                break;
            }
            out.push(Due {
                system: event.system,
                domain: event.domain,
                order_time: event.arrival,
                order_seq: *sequence,
                sim_time: sim_now,
                reason: DueReason::Event {
                    event_seq: event.sequence,
                    payload: event.payload,
                },
            });
            *sequence = sequence.saturating_add(1);
            delivered += 1;
        }
        delivered
    }

    pub fn len(&self) -> usize {
        self.events.len()
    }

    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    pub fn rejected(&self) -> u64 {
        self.rejected
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct TimerKey {
    due: Timestamp,
    seq: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Timer {
    id: TimerId,
    domain: ClockDomain,
}

/// One-shot deadlines keyed by caller-owned `TimerId`. Rescheduling replaces the previous
/// entry, so a stalled system cannot accumulate duplicate timers.
#[derive(Clone, Debug)]
pub struct DeadlineQueue {
    capacity: usize,
    timers: BTreeMap<TimerKey, Timer>,
    by_id: HashMap<TimerId, TimerKey>,
    next_seq: u64,
    late_fires: u64,
    rejected: u64,
}

impl DeadlineQueue {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            timers: BTreeMap::new(),
            by_id: HashMap::new(),
            next_seq: 0,
            late_fires: 0,
            rejected: 0,
        }
    }

    pub fn schedule(
        &mut self,
        id: TimerId,
        due: Timestamp,
        domain: ClockDomain,
    ) -> Result<(), QueueError> {
        if let Some(old) = self.by_id.remove(&id) {
            self.timers.remove(&old);
        }
        if self.timers.len() >= self.capacity {
            self.rejected = self.rejected.saturating_add(1);
            return Err(QueueError {
                capacity: self.capacity,
            });
        }
        let key = TimerKey {
            due,
            seq: self.next_seq,
        };
        self.next_seq = self.next_seq.saturating_add(1);
        self.timers.insert(key, Timer { id, domain });
        self.by_id.insert(id, key);
        Ok(())
    }

    pub fn cancel(&mut self, id: TimerId) -> bool {
        let Some(key) = self.by_id.remove(&id) else {
            return false;
        };
        self.timers.remove(&key);
        true
    }

    pub fn contains(&self, id: TimerId) -> bool {
        self.by_id.contains_key(&id)
    }

    /// Fires every due timer, however late. Order is `(deadline, insertion)`, independent of
    /// how many polls were missed.
    pub fn poll(
        &mut self,
        wall_now: Timestamp,
        sim_now: Timestamp,
        sequence: &mut u64,
        out: &mut Vec<Due>,
    ) -> usize {
        let mut delivered = 0;
        loop {
            let next = self.timers.iter().next().map(|(&key, timer)| (key, *timer));
            let Some((key, timer)) = next else {
                break;
            };
            let now = match timer.domain {
                ClockDomain::Wall => wall_now,
                ClockDomain::Simulation => sim_now,
            };
            if key.due > now {
                break;
            }
            let Some((key, timer)) = self.timers.pop_first() else {
                break;
            };
            self.by_id.remove(&timer.id);
            let late_ns = now.as_nanos().saturating_sub(key.due.as_nanos());
            if late_ns > 0 {
                self.late_fires = self.late_fires.saturating_add(1);
            }
            out.push(Due {
                system: SystemId::TIMERS,
                domain: timer.domain,
                order_time: key.due,
                order_seq: *sequence,
                sim_time: sim_now,
                reason: DueReason::Timer {
                    timer: timer.id,
                    due: key.due,
                    late_ns,
                },
            });
            *sequence = sequence.saturating_add(1);
            delivered += 1;
        }
        delivered
    }

    pub fn len(&self) -> usize {
        self.timers.len()
    }

    pub fn is_empty(&self) -> bool {
        self.timers.is_empty()
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    pub fn late_fires(&self) -> u64 {
        self.late_fires
    }

    pub fn rejected(&self) -> u64 {
        self.rejected
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_queues_reject_instead_of_dropping() {
        let mut events = EventQueue::new(1);
        assert_eq!(
            events.push(SystemId::new(1), ClockDomain::Wall, Timestamp::ZERO, 1),
            Ok(0)
        );
        assert!(
            events
                .push(SystemId::new(1), ClockDomain::Wall, Timestamp::ZERO, 2)
                .is_err()
        );
        assert_eq!(events.rejected(), 1);

        let mut timers = DeadlineQueue::new(1);
        assert!(
            timers
                .schedule(TimerId::new(1), Timestamp::ZERO, ClockDomain::Wall)
                .is_ok()
        );
        assert!(
            timers
                .schedule(TimerId::new(2), Timestamp::ZERO, ClockDomain::Wall)
                .is_err()
        );
        assert_eq!(timers.rejected(), 1);
    }

    #[test]
    fn rescheduling_replaces_a_timer_instead_of_duplicating_it() {
        let mut timers = DeadlineQueue::new(2);
        timers
            .schedule(
                TimerId::new(7),
                Timestamp::from_nanos(10),
                ClockDomain::Wall,
            )
            .unwrap();
        timers
            .schedule(
                TimerId::new(7),
                Timestamp::from_nanos(30),
                ClockDomain::Wall,
            )
            .unwrap();
        assert_eq!(timers.len(), 1);
        let mut out = Vec::new();
        let mut sequence = 0;
        timers.poll(
            Timestamp::from_nanos(20),
            Timestamp::ZERO,
            &mut sequence,
            &mut out,
        );
        assert!(out.is_empty());
        timers.poll(
            Timestamp::from_nanos(30),
            Timestamp::ZERO,
            &mut sequence,
            &mut out,
        );
        assert_eq!(out.len(), 1);
        assert!(timers.is_empty());
    }
}
