//! Test-only Host→Mirror handoff contract. It owns admission/transfer/scheduling, not transport
//! sequence numbers or sockets. An upstream receipt is priced at its entire resident extent
//! before it may be accepted, and reports a completed unit in existing transport delivery order.

use std::{
    collections::{BTreeMap, VecDeque},
    mem::size_of,
};

use mirror_proto::{
    batch::{BatchStep, OwnedBatchCursor},
    buffer::ReadError,
};

use crate::ConnectionId;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Occupancy {
    bytes: usize,
    units: usize,
}

impl Occupancy {
    fn added(self, bytes: usize, cap: Self) -> Option<Self> {
        let next = Self {
            bytes: self.bytes.checked_add(bytes)?,
            units: self.units.checked_add(1)?,
        };
        (next.bytes <= cap.bytes && next.units <= cap.units).then_some(next)
    }

    fn release(&mut self, bytes: usize) {
        self.bytes -= bytes;
        self.units -= 1;
    }
}

struct Limits {
    host: Occupancy,
    generation: Occupancy,
    generation_slots: usize,
    /// Dedicated transient space for one finished payload while its input parts still exist.
    /// No ordinary admission or paused cursor can consume it.
    completion_bytes: usize,
    completion_parts: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Ticket {
    conn: ConnectionId,
    serial: u64,
}

#[derive(Clone, Copy)]
struct Lease {
    resident: usize,
    output_limit: usize,
    accepted: bool,
}

struct Work {
    resident: usize,
    observed_at: f64,
    cursor: OwnedBatchCursor,
}

#[derive(Default)]
struct Generation {
    occupied: Occupancy,
    ingress: BTreeMap<u64, Lease>,
    ready: VecDeque<Work>,
    // The generation record itself reserves both lifecycle notifications, separately from
    // data credit. They cannot consume data slots or be displaced by a full data queue.
    connected: bool,
    closing: bool,
    blocked_by_old: bool,
    successor: Option<ConnectionId>,
    scheduled: bool,
}

enum OwnerStep<'a> {
    Connected(ConnectionId),
    Validated(ConnectionId, f64, usize),
    Frame(ConnectionId, f64, f64, &'a [u8]),
    Malformed(ConnectionId, ReadError),
    Disconnected(ConnectionId),
}

struct Handoff {
    limits: Limits,
    occupied: Occupancy,
    generations: BTreeMap<ConnectionId, Generation>,
    active: VecDeque<ConnectionId>,
    newest: ConnectionId,
    serial: u64,
}

impl Handoff {
    fn new(limits: Limits) -> Self {
        Self {
            limits,
            occupied: Occupancy::default(),
            generations: BTreeMap::new(),
            active: VecDeque::new(),
            newest: 0,
            serial: 0,
        }
    }

    /// The caller assigns a monotonic identity before a raw transport slot may be recycled.
    /// If this replaces a live closing generation, its own Connected cannot overtake the
    /// previous generation's Disconnected. A false result does not consume lifecycle work.
    fn open(&mut self, conn: ConnectionId, old: Option<ConnectionId>) -> bool {
        if conn <= self.newest || self.generations.len() >= self.limits.generation_slots {
            return false;
        }
        if let Some(old) = old {
            let Some(state) = self.generations.get_mut(&old) else {
                return false;
            };
            if !state.closing || state.successor.is_some() {
                return false;
            }
            state.successor = Some(conn);
        }
        self.newest = conn;
        self.generations.insert(
            conn,
            Generation {
                blocked_by_old: old.is_some(),
                ..Generation::default()
            },
        );
        self.schedule(conn);
        true
    }

    /// One eventual ready unit, priced before acceptance. For incomplete work, resident
    /// covers the allowed entire input (not only today's fragments) and its eventual output.
    /// Transfers keep the same resident charge until the last owner step releases it.
    fn reserve(
        &mut self,
        conn: ConnectionId,
        resident: usize,
        output_limit: usize,
    ) -> Option<Ticket> {
        if output_limit > resident || output_limit > self.limits.completion_bytes {
            return None;
        }
        let state = self.generations.get_mut(&conn)?;
        if state.closing {
            return None;
        }
        let peer = state.occupied.added(resident, self.limits.generation)?;
        let host = self.occupied.added(resident, self.limits.host)?;
        let serial = self.serial.checked_add(1)?;
        self.serial = serial;
        state.occupied = peer;
        self.occupied = host;
        state.ingress.insert(
            serial,
            Lease {
                resident,
                output_limit,
                accepted: false,
            },
        );
        Some(Ticket { conn, serial })
    }

    /// Change the lease to an ownership obligation before the transport records acceptance.
    fn accept(&mut self, ticket: Ticket) -> bool {
        let Some(state) = self.generations.get_mut(&ticket.conn) else {
            return false;
        };
        if state.closing {
            return false;
        }
        let Some(lease) = state.ingress.get_mut(&ticket.serial) else {
            return false;
        };
        if lease.accepted {
            return false;
        }
        lease.accepted = true;
        true
    }

    /// Roll back only a quote never committed upstream. Accepted work cannot be cancelled by
    /// this path (including after a closing barrier was requested).
    fn release_quote(&mut self, ticket: Ticket) -> bool {
        let Some(state) = self.generations.get_mut(&ticket.conn) else {
            return false;
        };
        if !matches!(
            state.ingress.get(&ticket.serial),
            Some(Lease {
                accepted: false,
                ..
            })
        ) {
            return false;
        }
        let lease = state.ingress.remove(&ticket.serial).unwrap();
        self.release(ticket.conn, lease.resident);
        self.schedule(ticket.conn);
        true
    }

    fn accepted(&self, ticket: Ticket) -> Option<Lease> {
        self.generations
            .get(&ticket.conn)?
            .ingress
            .get(&ticket.serial)
            .copied()
            .filter(|lease| lease.accepted)
    }

    /// Publish an already-owned immutable batch, never allocating another payload buffer.
    /// On caller contract failure, returns the buffer and leaves the ownership unchanged.
    fn publish(
        &mut self,
        ticket: Ticket,
        data: Box<[u8]>,
        observed_at: f64,
    ) -> Result<(), Box<[u8]>> {
        if self
            .accepted(ticket)
            .is_none_or(|lease| data.len() > lease.output_limit)
        {
            return Err(data);
        }
        self.append(ticket, data, observed_at);
        Ok(())
    }

    /// Completion is synchronous and exclusive: at most one max-sized output coexists with
    /// accepted input parts, even if ordinary byte/slot capacity is fully booked. There is
    /// no new admission test here for output that fits the original lease. On contract
    /// failure the caller retains its parts AND its outstanding ownership.
    fn finish_parts(
        &mut self,
        ticket: Ticket,
        parts: Box<[Box<[u8]>]>,
        observed_at: f64,
    ) -> Result<(), Box<[Box<[u8]>]>> {
        let Some(lease) = self.accepted(ticket) else {
            return Err(parts);
        };
        if parts.is_empty() || parts.len() > self.limits.completion_parts {
            return Err(parts);
        }
        let Some(len) = parts
            .iter()
            .try_fold(0usize, |n, part| n.checked_add(part.len()))
        else {
            return Err(parts);
        };
        let resident_input = parts
            .len()
            .checked_mul(size_of::<Box<[u8]>>())
            .and_then(|descriptors| descriptors.checked_add(len));
        if len > lease.output_limit || resident_input.is_none_or(|n| n > lease.resident) {
            return Err(parts);
        }
        // Exactly one new buffer. Transfer works without issuing a second lease or copying
        // descriptors. Source allocations are released before publication.
        let mut data = vec![0u8; len].into_boxed_slice();
        let mut offset = 0;
        for part in parts {
            let end = offset + part.len(); // partial sum of the checked total above
            data[offset..end].copy_from_slice(&part);
            offset = end;
        }
        self.append(ticket, data, observed_at);
        Ok(())
    }

    fn append(&mut self, ticket: Ticket, data: Box<[u8]>, observed_at: f64) {
        let state = self.generations.get_mut(&ticket.conn).unwrap();
        let lease = state.ingress.remove(&ticket.serial).unwrap();
        debug_assert!(lease.accepted);
        state.ready.push_back(Work {
            resident: lease.resident,
            observed_at,
            cursor: OwnedBatchCursor::new(data),
        });
        self.schedule(ticket.conn);
    }

    /// No new quotes; prior receipts may still complete. We do not fabricate completion, drop
    /// outstanding work or close a reliable stream merely because its data quota filled.
    fn close(&mut self, conn: ConnectionId) -> bool {
        let Some(state) = self.generations.get_mut(&conn) else {
            return false;
        };
        if state.closing {
            return false;
        }
        state.closing = true;
        self.schedule(conn);
        true
    }

    fn schedule(&mut self, conn: ConnectionId) {
        let state = self.generations.get_mut(&conn).unwrap();
        if !state.scheduled
            && !state.blocked_by_old
            && (!state.connected
                || !state.ready.is_empty()
                || (state.closing && state.ingress.is_empty()))
        {
            state.scheduled = true;
            self.active.push_back(conn);
        }
    }

    fn release(&mut self, conn: ConnectionId, resident: usize) {
        self.generations
            .get_mut(&conn)
            .unwrap()
            .occupied
            .release(resident);
        self.occupied.release(resident);
    }

    /// One generation, at most one framing or delivery step. A ready generation goes back
    /// behind others; within it only the head batch can advance. Consumer must finish the
    /// borrow synchronously; an actual owner retaining decoded events needs transferred credit.
    fn step(&mut self, consume: impl FnOnce(OwnerStep<'_>)) -> bool {
        let Some(conn) = self.active.pop_front() else {
            return false;
        };
        let state = self.generations.get_mut(&conn).unwrap();
        state.scheduled = false;
        let mut done = false;
        if !state.connected {
            state.connected = true;
            consume(OwnerStep::Connected(conn));
        } else if let Some(work) = state.ready.front_mut() {
            match work.cursor.step() {
                BatchStep::Checking => {}
                BatchStep::Validated { timestamp, count } => {
                    consume(OwnerStep::Validated(conn, timestamp, count));
                }
                BatchStep::Frame { timestamp, data } => {
                    consume(OwnerStep::Frame(conn, work.observed_at, timestamp, data));
                }
                BatchStep::Malformed(error) => {
                    consume(OwnerStep::Malformed(conn, error));
                    done = true;
                }
                BatchStep::Finished => done = true,
            }
        } else {
            debug_assert!(state.closing && state.ingress.is_empty());
            debug_assert_eq!(state.occupied, Occupancy::default());
            consume(OwnerStep::Disconnected(conn));
            let state = self.generations.remove(&conn).unwrap();
            if let Some(next) = state.successor {
                self.generations.get_mut(&next).unwrap().blocked_by_old = false;
                self.schedule(next);
            }
            return true;
        }
        if done {
            let completed = state.ready.pop_front().unwrap();
            let resident = completed.resident;
            drop(completed);
            self.release(conn, resident);
        }
        self.schedule(conn);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mirror_proto::{batch::Batcher, messages::Message};

    #[derive(Debug, PartialEq)]
    enum Seen {
        Open(ConnectionId),
        Headers(ConnectionId, f64, usize),
        Frame(ConnectionId, f64, f64, Vec<u8>),
        Close(ConnectionId),
    }

    fn trace(out: &mut Vec<Seen>, event: OwnerStep<'_>) {
        out.push(match event {
            OwnerStep::Connected(conn) => Seen::Open(conn),
            OwnerStep::Validated(conn, timestamp, count) => Seen::Headers(conn, timestamp, count),
            OwnerStep::Frame(conn, observed, timestamp, data) => {
                Seen::Frame(conn, observed, timestamp, data.to_vec())
            }
            OwnerStep::Malformed(conn, error) => panic!("ordinary fixture {conn}: {error:?}"),
            OwnerStep::Disconnected(conn) => Seen::Close(conn),
        });
    }

    fn drain(handoff: &mut Handoff, out: &mut Vec<Seen>) {
        for _ in 0..96 {
            if !handoff.step(|event| trace(out, event)) {
                return;
            }
        }
        panic!("ordinary fixture must make bounded progress");
    }

    fn batch(timestamp: f64, messages: &[Message]) -> Box<[u8]> {
        let mut batcher = Batcher::new(1024);
        for message in messages {
            batcher.add_message(&message.encode(), timestamp);
        }
        let bytes = batcher.take_batch().unwrap().into_boxed_slice();
        assert!(batcher.take_batch().is_none());
        bytes
    }

    fn quote(handoff: &mut Handoff, conn: ConnectionId, bytes: usize) -> Ticket {
        let ticket = handoff.reserve(conn, bytes, bytes).unwrap();
        assert!(handoff.accept(ticket));
        ticket
    }

    fn stage(handoff: &mut Handoff, conn: ConnectionId, data: Box<[u8]>, observed: f64) {
        let ticket = quote(handoff, conn, data.len());
        assert_eq!(handoff.publish(ticket, data, observed), Ok(()));
    }

    fn standard() -> Handoff {
        Handoff::new(Limits {
            host: Occupancy {
                bytes: 512,
                units: 5,
            },
            generation: Occupancy {
                bytes: 256,
                units: 2,
            },
            generation_slots: 3,
            completion_bytes: 128,
            completion_parts: 4,
        })
    }

    #[test]
    fn receive_handoff_owned_cursor_validates_before_replaying_and_holds_credit() {
        let data = batch(1.25, &[Message::Ready, Message::AddPlayer]);
        let cap = Occupancy {
            bytes: data.len(),
            units: 1,
        };
        let mut h = Handoff::new(Limits {
            host: cap,
            generation: cap,
            generation_slots: 1,
            completion_bytes: cap.bytes,
            completion_parts: 2,
        });
        assert!(h.open(1, None));
        stage(&mut h, 1, data, 51.5);

        let mut seen = Vec::new();
        // Connected, fixed header, two check steps and complete validation; no frame yet.
        for _ in 0..5 {
            assert!(h.step(|event| trace(&mut seen, event)));
        }
        assert_eq!(seen, [Seen::Open(1), Seen::Headers(1, 1.25, 2)]);
        for _ in 0..2 {
            assert!(h.step(|event| trace(&mut seen, event)));
            assert_eq!(h.occupied, cap);
            assert!(h.reserve(1, 1, 1).is_none());
        }
        assert_eq!(
            seen[2..],
            [
                Seen::Frame(1, 51.5, 1.25, Message::Ready.encode()),
                Seen::Frame(1, 51.5, 1.25, Message::AddPlayer.encode()),
            ]
        );
        assert!(h.step(|event| trace(&mut seen, event)));
        assert_eq!(h.occupied, Occupancy::default());
        assert!(!h.step(|event| trace(&mut seen, event)));
    }

    #[test]
    fn receive_handoff_completion_headroom_survives_full_resident_charge() {
        let data = batch(2.5, &[Message::Ready, Message::AddPlayer]);
        let resident = data.len() + 2 * size_of::<Box<[u8]>>();
        let cap = Occupancy {
            bytes: 2 * resident,
            units: 2,
        };
        let mut h = Handoff::new(Limits {
            host: cap,
            generation: Occupancy {
                bytes: resident,
                units: 1,
            },
            generation_slots: 3,
            completion_bytes: data.len(),
            completion_parts: 2,
        });
        for conn in [1, 2, 3] {
            assert!(h.open(conn, None));
        }
        let a = h.reserve(1, resident, data.len()).unwrap();
        let b = h.reserve(2, resident, data.len()).unwrap();
        assert!(h.accept(a));
        assert!(h.accept(b));
        assert_eq!(h.occupied, cap);
        assert!(h.reserve(1, 1, 1).is_none());
        assert!(h.reserve(3, 1, 1).is_none());

        // Normal input parts, with the largest output this fixture admits. Finishing each
        // accepted unit requires no second resident slot, even while the other one is ready.
        let parts = || {
            let (left, right) = data.split_at(data.len() / 2);
            Box::new([Box::<[u8]>::from(left), Box::<[u8]>::from(right)])
        };
        assert_eq!(h.finish_parts(a, parts(), 4.0), Ok(()));
        assert_eq!(h.occupied, cap);
        assert_eq!(h.finish_parts(b, parts(), 5.0), Ok(()));
        assert_eq!(h.occupied, cap);
        let mut seen = Vec::new();
        drain(&mut h, &mut seen);
        assert_eq!(h.occupied, Occupancy::default());
        assert_eq!(
            seen.iter()
                .filter(|event| matches!(event, Seen::Frame(..)))
                .count(),
            4
        );
    }

    #[test]
    fn receive_handoff_rotates_generations_and_preserves_delivery_fifo() {
        let mut h = standard();
        assert!(h.open(1, None));
        assert!(h.open(2, None));
        stage(
            &mut h,
            1,
            batch(1.0, &[Message::Ready, Message::AddPlayer]),
            8.0,
        );
        stage(&mut h, 1, batch(2.0, &[Message::TimeSnapshot]), 9.0);
        stage(
            &mut h,
            2,
            batch(3.0, &[Message::AddPlayer, Message::Ready]),
            10.0,
        );
        let mut seen = Vec::new();
        drain(&mut h, &mut seen);
        let frames: Vec<_> = seen
            .into_iter()
            .filter(|event| matches!(event, Seen::Frame(..)))
            .collect();
        assert_eq!(
            frames,
            [
                Seen::Frame(1, 8.0, 1.0, Message::Ready.encode()),
                Seen::Frame(2, 10.0, 3.0, Message::AddPlayer.encode()),
                Seen::Frame(1, 8.0, 1.0, Message::AddPlayer.encode()),
                Seen::Frame(2, 10.0, 3.0, Message::Ready.encode()),
                Seen::Frame(1, 9.0, 2.0, Message::TimeSnapshot.encode()),
            ]
        );
        assert_eq!(h.occupied, Occupancy::default());
    }

    #[test]
    fn receive_handoff_closing_waits_for_owned_work_and_orders_slot_replacement() {
        let mut h = standard();
        assert!(h.open(1, None));
        assert!(h.open(2, None));
        let old_data = batch(1.0, &[Message::Ready]);
        let owned = quote(&mut h, 1, old_data.len());
        let unaccepted = h.reserve(1, 12, 12).unwrap();
        assert!(h.close(1));
        assert!(!h.close(1));
        assert!(!h.accept(unaccepted));
        assert!(h.release_quote(unaccepted));
        assert!(!h.release_quote(unaccepted));
        assert!(!h.release_quote(owned));
        assert!(h.reserve(1, 1, 1).is_none());
        assert!(h.open(3, Some(1)));

        stage(&mut h, 3, batch(3.0, &[Message::Ready]), 11.0);
        stage(&mut h, 2, batch(2.0, &[Message::TimeSnapshot]), 10.0);
        let mut seen = Vec::new();
        drain(&mut h, &mut seen);
        assert_eq!(
            seen,
            [
                Seen::Open(1),
                Seen::Open(2),
                Seen::Headers(2, 2.0, 1),
                Seen::Frame(2, 10.0, 2.0, Message::TimeSnapshot.encode()),
            ]
        );
        assert!(h.publish(owned, old_data, 9.0).is_ok());
        drain(&mut h, &mut seen);
        assert_eq!(
            seen[4..],
            [
                Seen::Headers(1, 1.0, 1),
                Seen::Frame(1, 9.0, 1.0, Message::Ready.encode()),
                Seen::Close(1),
                Seen::Open(3),
                Seen::Headers(3, 3.0, 1),
                Seen::Frame(3, 11.0, 3.0, Message::Ready.encode()),
            ]
        );
        assert_eq!(h.occupied, Occupancy::default());
        assert!(!h.open(1, None));
        assert!(!h.close(1));
        let retained = batch(4.0, &[Message::Ready]);
        assert_eq!(h.publish(owned, retained.clone(), 12.0), Err(retained));
    }
}
