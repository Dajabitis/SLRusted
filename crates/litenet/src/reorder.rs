//! Credits for retained reliable-ordered receive slots only.

use crate::packet::{MAX_PACKET_SIZE, WINDOW_SIZE};

const HOST_FULL_PEER_WINDOWS: usize = 64;
// Same ceiling as the datagram buffer in UdpHost. This admission budget also
// bounds retained Vec capacity when Host is fed by another sans-IO consumer.
const RECEIVE_DATAGRAM_CAPACITY: usize = MAX_PACKET_SIZE * 2;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct ReorderUsage {
    bytes: usize,
    slots: usize,
}

impl ReorderUsage {
    fn allows(self, limit: Self, bytes: usize) -> bool {
        self.slots < limit.slots
            && self
                .bytes
                .checked_add(bytes)
                .is_some_and(|sum| sum <= limit.bytes)
    }

    fn charge(&mut self, bytes: usize) {
        self.bytes += bytes;
        self.slots += 1;
    }

    fn release(&mut self, other: Self) {
        self.bytes -= other.bytes;
        self.slots -= other.slots;
    }
}

pub(crate) struct ReorderBudget {
    used: ReorderUsage,
    per_peer: ReorderUsage,
    per_host: ReorderUsage,
}

impl ReorderBudget {
    pub(crate) fn for_ordered_channels(channels: u8) -> Self {
        let slots = WINDOW_SIZE.saturating_mul(usize::from(channels));
        let bytes = slots.saturating_mul(RECEIVE_DATAGRAM_CAPACITY);
        Self {
            used: ReorderUsage::default(),
            per_peer: ReorderUsage { bytes, slots },
            per_host: ReorderUsage {
                bytes: bytes.saturating_mul(HOST_FULL_PEER_WINDOWS),
                slots: slots.saturating_mul(HOST_FULL_PEER_WINDOWS),
            },
        }
    }

    pub(crate) fn host_slots(&self) -> usize {
        self.per_host.slots
    }

    pub(crate) fn for_peer<'a>(
        &'a mut self,
        peer: &'a mut ReorderUsage,
        accepting: bool,
    ) -> ReorderCredit<'a> {
        ReorderCredit {
            budget: self,
            peer,
            accepting,
        }
    }

    /// The caller destroys this peer's channel windows on shutdown/removal.
    pub(crate) fn release_peer(&mut self, peer: &mut ReorderUsage) {
        self.used.release(std::mem::take(peer));
    }
}

pub(crate) struct ReorderCredit<'a> {
    budget: &'a mut ReorderBudget,
    peer: &'a mut ReorderUsage,
    accepting: bool,
}

impl ReorderCredit<'_> {
    fn reserve(&mut self, bytes: usize) -> bool {
        if !self.accepting
            || !self.peer.allows(self.budget.per_peer, bytes)
            || !self.budget.used.allows(self.budget.per_host, bytes)
        {
            return false;
        }
        self.peer.charge(bytes);
        self.budget.used.charge(bytes);
        true
    }

    fn release(&mut self, bytes: usize) {
        let one = ReorderUsage { bytes, slots: 1 };
        self.peer.release(one);
        self.budget.used.release(one);
    }
}

struct Held<T> {
    sequence: i32,
    bytes: usize,
    item: T,
}

pub(crate) struct ReceiveReorder<T> {
    slots: Vec<Option<Held<T>>>,
}

impl<T> ReceiveReorder<T> {
    pub(crate) fn new() -> Self {
        Self {
            slots: (0..WINDOW_SIZE).map(|_| None).collect(),
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.slots.iter().all(Option::is_none)
    }

    pub(crate) fn store(
        &mut self,
        sequence: i32,
        item: T,
        bytes: usize,
        credit: &mut ReorderCredit<'_>,
    ) -> bool {
        let slot = &mut self.slots[sequence as usize % WINDOW_SIZE];
        if slot.is_some() || !credit.reserve(bytes) {
            return false;
        }
        *slot = Some(Held {
            sequence,
            bytes,
            item,
        });
        true
    }

    pub(crate) fn take_ready(
        &mut self,
        sequence: i32,
        credit: &mut ReorderCredit<'_>,
    ) -> Option<T> {
        let slot = &mut self.slots[sequence as usize % WINDOW_SIZE];
        if slot.as_ref()?.sequence != sequence {
            return None;
        }
        let owned = slot.take()?;
        credit.release(owned.bytes);
        Some(owned.item)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usage(bytes: usize, slots: usize) -> ReorderUsage {
        ReorderUsage { bytes, slots }
    }

    fn fixture() -> ReorderBudget {
        ReorderBudget {
            used: ReorderUsage::default(),
            per_peer: usage(320, 2),
            per_host: usage(600, 4),
        }
    }

    #[test]
    fn receive_reorder_credit_drains_ordinary_order_at_quota() {
        let mut budget = fixture();
        budget.per_host = usage(320, 2);
        let mut peer = ReorderUsage::default();
        let mut window = ReceiveReorder::new();

        assert!(window.store(1, "second", 180, &mut budget.for_peer(&mut peer, true)));
        assert!(window.store(2, "third", 140, &mut budget.for_peer(&mut peer, true)));
        assert_eq!(peer, usage(320, 2));
        assert_eq!(budget.used, usage(320, 2));

        assert!(!window.store(3, "fourth", 16, &mut budget.for_peer(&mut peer, true)));
        assert!(!window.store(1, "duplicate", 180, &mut budget.for_peer(&mut peer, true)));
        assert_eq!(peer, usage(320, 2));
        assert_eq!(budget.used, usage(320, 2));

        // The first item went directly to its caller; it never needed a slot.
        // Now the same drain routine as reliable receive hands back owned items in order.
        let mut credit = budget.for_peer(&mut peer, true);
        assert_eq!(window.take_ready(0, &mut credit), None);
        assert_eq!(window.take_ready(1, &mut credit), Some("second"));
        assert_eq!(window.take_ready(2, &mut credit), Some("third"));
        assert_eq!(window.take_ready(3, &mut credit), None);
        assert_eq!(peer, ReorderUsage::default());
        assert_eq!(budget.used, ReorderUsage::default());
    }

    #[test]
    fn receive_reorder_credit_refusal_and_cancellation_preserve_other_peers() {
        let mut budget = fixture();
        let (mut a, mut b, mut c) = (
            ReorderUsage::default(),
            ReorderUsage::default(),
            ReorderUsage::default(),
        );
        let (mut aw, mut bw, mut cw) = (
            ReceiveReorder::new(),
            ReceiveReorder::new(),
            ReceiveReorder::new(),
        );

        assert!(aw.store(1, 10, 180, &mut budget.for_peer(&mut a, true)));
        assert!(!aw.store(2, 20, 160, &mut budget.for_peer(&mut a, true))); // peer bytes
        assert!(aw.store(2, 20, 120, &mut budget.for_peer(&mut a, true)));
        assert!(!aw.store(3, 30, 16, &mut budget.for_peer(&mut a, true))); // peer slots

        assert!(bw.store(1, 11, 260, &mut budget.for_peer(&mut b, true)));
        assert!(!bw.store(2, 21, 41, &mut budget.for_peer(&mut b, true))); // host bytes
        assert!(bw.store(2, 21, 20, &mut budget.for_peer(&mut b, true)));
        assert!(!cw.store(1, 12, 16, &mut budget.for_peer(&mut c, true))); // host slots
        assert_eq!(budget.used, usage(580, 4));
        assert_eq!(
            (a, b, c),
            (usage(300, 2), usage(280, 2), ReorderUsage::default())
        );

        drop(aw); // Mirrors retiring the owning channels before returning peer credit.
        budget.release_peer(&mut a);
        budget.release_peer(&mut a);
        assert_eq!(budget.used, usage(280, 2));
        assert_eq!(a, ReorderUsage::default());

        assert!(!cw.store(1, 12, 16, &mut budget.for_peer(&mut c, false)));
        assert!(cw.store(1, 12, 16, &mut budget.for_peer(&mut c, true)));
        let mut credit = budget.for_peer(&mut b, true);
        assert_eq!(bw.take_ready(1, &mut credit), Some(11));
        assert_eq!(bw.take_ready(2, &mut credit), Some(21));
        assert_eq!(budget.used, usage(16, 1));
        assert_eq!(b, ReorderUsage::default());
        assert_eq!(
            cw.take_ready(1, &mut budget.for_peer(&mut c, true)),
            Some(12)
        );
        assert_eq!(c, ReorderUsage::default());
        assert_eq!(budget.used, ReorderUsage::default());
    }
}
