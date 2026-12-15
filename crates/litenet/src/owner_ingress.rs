//! Internal owner-credit port for the non-threaded gameplay driver.
//! A generation orders ready work; independent incomplete groups hold their own quotes.

use std::{
    collections::{BTreeMap, VecDeque},
    mem::size_of,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use crate::{
    PeerId,
    packet::{DeliveryMethod, MAX_SEQUENCE, WINDOW_SIZE, relative_sequence, reliable_merged_child},
};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct ReceiveGeneration {
    peer: PeerId,
    ordinal: u64,
}

impl ReceiveGeneration {
    /// Supply the Host-owned ordinal, stamped when the slot was allocated.
    pub fn new(peer: PeerId, ordinal: u64) -> Self {
        Self { peer, ordinal }
    }

    pub fn peer(self) -> PeerId {
        self.peer
    }
}

#[derive(Clone, Copy, Debug)]
pub struct OwnerIngressLimits {
    pub generations: usize,
    pub ordinary_units: usize,
    pub ordinary_bytes: usize,
    /// Dedicated capacity for one ordered head per admitted generation.
    pub progress_bytes: usize,
}

#[derive(Default)]
struct GenerationUse {
    closing: bool,
    transport_final: bool,
    ordinary: usize,
    progress: bool,
    successor: bool,
    front: bool,
}

struct Charges {
    limits: OwnerIngressLimits,
    successor_bytes: usize,
    latest: u64,
    generations: BTreeMap<ReceiveGeneration, GenerationUse>,
    ordinary_units: usize,
    ordinary_bytes: usize,
    completing: bool,
}

/// Exact-book retirement authority for a truly terminal generation after
/// transport and resident work are drained. The owner still holds its own
/// lifecycle callback barrier before consuming this permit.
#[must_use]
pub struct OwnerRetirePermit {
    charges: Arc<Mutex<Charges>>,
    key: ReceiveGeneration,
}

#[derive(Clone, Copy)]
enum Pool {
    Ordinary,
    Progress,
    Successor,
}

/// One outstanding owner delivery. On a committed receipt this travels with the payload,
/// and then stays alive until the synchronous gameplay callback finishes.
#[must_use]
pub struct ResidentLease {
    charges: Arc<Mutex<Charges>>,
    key: ReceiveGeneration,
    pool: Pool,
    bytes: usize,
    front: bool,
}

impl ResidentLease {
    fn accepting(&self) -> bool {
        self.charges
            .lock()
            .unwrap()
            .generations
            .get(&self.key)
            .is_some_and(|usage| !usage.closing)
    }

    fn claim_front(&mut self) -> bool {
        if self.front || !matches!(self.pool, Pool::Ordinary | Pool::Successor) {
            return false;
        }
        let mut charges = self.charges.lock().unwrap();
        let usage = charges.generations.get_mut(&self.key).unwrap();
        // An already owned complete group may drain after admission has closed.
        if usage.front {
            return false;
        }
        debug_assert!(match self.pool {
            Pool::Ordinary => usage.ordinary > 0,
            Pool::Successor => usage.successor,
            Pool::Progress => false,
        });
        usage.front = true;
        self.front = true;
        true
    }

    pub fn try_completion(&self) -> Option<CompletionLease> {
        let mut charges = self.charges.lock().unwrap();
        if charges.completing {
            return None;
        }
        charges.completing = true;
        Some(CompletionLease(Arc::clone(&self.charges)))
    }
}

impl Drop for ResidentLease {
    fn drop(&mut self) {
        let mut charges = self.charges.lock().unwrap();
        let usage = charges.generations.get_mut(&self.key).unwrap();
        if self.front {
            debug_assert!(usage.front);
            usage.front = false;
        }
        match self.pool {
            Pool::Ordinary => {
                debug_assert!(usage.ordinary > 0);
                usage.ordinary -= 1;
                charges.ordinary_units -= 1;
                charges.ordinary_bytes -= self.bytes;
            }
            Pool::Progress => {
                debug_assert!(usage.progress);
                usage.progress = false;
            }
            Pool::Successor => {
                debug_assert!(usage.successor);
                usage.successor = false;
            }
        }
    }
}

/// One transient framing/dispatch turn, separate from ordinary and ordered-head storage.
/// It reserves concurrency, not a byte claim about an arbitrary application decoder.
#[must_use]
pub struct CompletionLease(Arc<Mutex<Charges>>);

impl Drop for CompletionLease {
    fn drop(&mut self) {
        let mut charges = self.0.lock().unwrap();
        debug_assert!(charges.completing);
        charges.completing = false;
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OwnerBatchLayout {
    Plain,
    ReliableMerged { first_end: usize },
}

impl OwnerBatchLayout {
    /// Only a completely framed compound is eligible for the credited route.
    pub(crate) fn validated_reliable_merged(body: &[u8]) -> Option<Self> {
        let first = reliable_merged_child(body, 0)?;
        let mut at = first.end;
        while at < body.len() {
            at = reliable_merged_child(body, at)?.end;
        }
        Some(Self::ReliableMerged {
            first_end: first.end,
        })
    }
}

#[must_use]
pub struct ReadyOwnerBatch {
    key: ReceiveGeneration,
    layout: OwnerBatchLayout,
    bytes: Vec<u8>,
    lease: ResidentLease,
}

impl ReadyOwnerBatch {
    pub fn generation(&self) -> ReceiveGeneration {
        self.key
    }

    pub fn layout(&self) -> OwnerBatchLayout {
        self.layout
    }

    pub fn byte_len(&self) -> usize {
        self.bytes.len()
    }

    pub fn into_parts(self) -> (Vec<u8>, OwnerBatchLayout, ResidentLease) {
        (self.bytes, self.layout, self.lease)
    }
}

/// Fragment ordinal projected from a verified transport header or from a typed owner
/// fixture. This by itself is not authority to acknowledge a transport sequence.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OrderedFragmentPart {
    pub group: u16,
    pub index: u16,
    pub total: u16,
}

pub(crate) struct OwnerFragmentLimits {
    pub part_bytes: usize,
    pub message_bytes: usize,
    pub groups_per_generation: usize,
    pub timeout: Duration,
    pub observed: Instant,
}

pub(crate) enum OwnerStageRefusal {
    Deferred(Box<[u8]>),
    OutsideSlice(Box<[u8]>),
}

struct OwnerFragmentLane {
    channel_id: u8,
    total: u16,
    ordered_next: u16,
    started: Instant,
    gathering: Option<OwnerFragmentGroup>,
    complete: Option<PendingOwnerUnit>,
}

/// A typed, not-yet-complete fragment group, priced at its entire original
/// extent and its destination before accepting the first part.
#[must_use]
pub struct OwnerFragmentGroup {
    lease: ResidentLease,
    parts: Vec<Option<Box<[u8]>>>,
    output: Vec<u8>,
    part_limit: usize,
    stored: usize,
    body_bytes: usize,
}

/// The original resident lease now owns the prefunded output. This is not yet a
/// delivery head; keep it with its transport ordering state until it can publish.
#[must_use]
pub struct CompleteOwnerFragments(ReadyOwnerBatch);

impl OwnerFragmentGroup {
    /// Ordinal and group identity have already been classified by the transport. Reject
    /// an unaccepted part without changing the grant. This does not assign a wire ACK.
    pub fn store_part(&mut self, ordinal: usize, bytes: Box<[u8]>) -> Result<(), Box<[u8]>> {
        let Some(part) = self.parts.get_mut(ordinal) else {
            return Err(bytes);
        };
        let Some(next) = self.body_bytes.checked_add(bytes.len()) else {
            return Err(bytes);
        };
        if part.is_some()
            || bytes.len() > self.part_limit
            || next > self.output.capacity()
            || !self.lease.accepting()
        {
            return Err(bytes);
        }
        *part = Some(bytes);
        self.body_bytes = next;
        self.stored += 1;
        Ok(())
    }

    /// A quote not used to accept any part can be cancelled. Accepted work is returned
    /// intact; uncompleted transport cancellation/expiry still needs its explicit owner.
    pub fn cancel_unaccepted(self) -> Result<(), Self> {
        if self.stored == 0 { Ok(()) } else { Err(self) }
    }

    /// Move admitted parts into the already-owned output, in transport part order.
    /// No allocation, resize beyond capacity, or second credit admission takes place.
    pub fn finish(self) -> Result<CompleteOwnerFragments, Self> {
        if self.stored != self.parts.len() {
            return Err(self);
        }
        let Self {
            lease,
            parts,
            mut output,
            body_bytes,
            ..
        } = self;
        debug_assert!(output.is_empty() && body_bytes <= output.capacity());
        for part in parts {
            output.extend_from_slice(&part.expect("counted part must be owned"));
        }
        debug_assert_eq!(output.len(), body_bytes);
        Ok(CompleteOwnerFragments(ReadyOwnerBatch {
            key: lease.key,
            layout: OwnerBatchLayout::Plain,
            bytes: output,
            lease,
        }))
    }
}

#[derive(Clone, Copy)]
enum PendingOwnerSlot {
    Fragment(u16),
    Successor { channel: u8, sequence: u16 },
}

struct PendingOwnerUnit {
    ready: ReadyOwnerBatch,
    next: Option<PendingOwnerSlot>,
}

impl PendingOwnerUnit {
    fn new(ready: ReadyOwnerBatch) -> Self {
        Self { ready, next: None }
    }
}

struct HeldOwnerSuccessor {
    ordered: bool,
    unit: PendingOwnerUnit,
}

#[derive(Default)]
struct OwnerGenerationFrontier {
    // The sender's fragment ID belongs to the peer, not to a single channel. The
    // admitted entry carries its wire channel, and a different channel cannot join it.
    fragments: BTreeMap<u16, OwnerFragmentLane>,
    ordered_fragments: BTreeMap<u8, u16>,
    successors: BTreeMap<(u8, u16), HeldOwnerSuccessor>,
    pending_first: Option<PendingOwnerSlot>,
    pending_last: Option<PendingOwnerSlot>,
}

impl OwnerGenerationFrontier {
    fn ordered_lane(&self, channel: u8) -> Option<&OwnerFragmentLane> {
        self.fragments.get(self.ordered_fragments.get(&channel)?)
    }

    fn has_successor(&self, channel: u8) -> bool {
        self.successors
            .range((channel, 0)..=(channel, u16::MAX))
            .next()
            .is_some()
    }

    fn pending_mut(&mut self, slot: PendingOwnerSlot) -> &mut PendingOwnerUnit {
        match slot {
            PendingOwnerSlot::Fragment(id) => self
                .fragments
                .get_mut(&id)
                .expect("pending group owns its slot")
                .complete
                .as_mut()
                .expect("pending group is complete"),
            PendingOwnerSlot::Successor { channel, sequence } => {
                &mut self
                    .successors
                    .get_mut(&(channel, sequence))
                    .expect("pending successor is owned")
                    .unit
            }
        }
    }

    /// The link lives in the already owned receipt. Completing a group never reserves
    /// another queue node, allocation or quota slot, even with an owner callback held.
    fn append_pending(&mut self, slot: PendingOwnerSlot) {
        debug_assert!(self.pending_mut(slot).next.is_none());
        if let Some(previous) = self.pending_last.replace(slot) {
            self.pending_mut(previous).next = Some(slot);
        } else {
            debug_assert!(self.pending_first.is_none());
            self.pending_first = Some(slot);
        }
    }

    fn publish_next(&mut self) -> Option<ReadyOwnerBatch> {
        let slot = self.pending_first?;
        let pending = self.pending_mut(slot);
        if !pending.ready.lease.claim_front() {
            return None;
        }
        let next = pending.next;
        self.pending_first = next;
        if self.pending_first.is_none() {
            self.pending_last = None;
        }
        let pending = match slot {
            PendingOwnerSlot::Fragment(id) => {
                let lane = self.fragments.remove(&id).unwrap();
                if self.ordered_fragments.get(&lane.channel_id) == Some(&id) {
                    self.ordered_fragments.remove(&lane.channel_id);
                }
                lane.complete.unwrap()
            }
            PendingOwnerSlot::Successor { channel, sequence } => {
                self.successors.remove(&(channel, sequence)).unwrap().unit
            }
        };
        Some(pending.ready)
    }
}

/// One published head per generation, FIFO of deliverable work. Incomplete
/// independent groups do not hold this seat or take a place in the ready FIFO.
pub struct OrderedOwnerIngress {
    charges: Arc<Mutex<Charges>>,
    ready: VecDeque<ReadyOwnerBatch>,
    frontiers: BTreeMap<ReceiveGeneration, OwnerGenerationFrontier>,
}

impl OrderedOwnerIngress {
    pub fn new(limits: OwnerIngressLimits) -> Self {
        Self::new_inner(limits, 0)
    }

    /// Hold complete successors behind a funded fragment prefix.
    /// The first available dedicated seat is independent of ordinary and direct progress;
    /// additional receipts must buy their own ordinary credit before ACK.
    pub fn with_fragment_successor(
        limits: OwnerIngressLimits,
        successor_bytes: usize,
    ) -> Option<Self> {
        limits
            .progress_bytes
            .checked_add(successor_bytes)?
            .checked_mul(limits.generations)?
            .checked_add(limits.ordinary_bytes)?;
        Some(Self::new_inner(limits, successor_bytes))
    }

    fn new_inner(limits: OwnerIngressLimits, successor_bytes: usize) -> Self {
        let ready = VecDeque::with_capacity(limits.generations);
        Self {
            charges: Arc::new(Mutex::new(Charges {
                limits,
                successor_bytes,
                latest: 0,
                generations: BTreeMap::new(),
                ordinary_units: 0,
                ordinary_bytes: 0,
                completing: false,
            })),
            ready,
            frontiers: BTreeMap::new(),
        }
    }

    /// Register at Connected, not lazily after a recycled peer slot delivers data.
    pub fn open(&mut self, key: ReceiveGeneration) -> bool {
        self.open_generation(key, false)
    }

    /// Only Host may use this after checking liveness in its own current slot.
    /// A delayed replacement can be legitimately older than another peer's
    /// already opened ordinal; it still cannot reuse an active raw slot here.
    pub(crate) fn open_current_transport(&mut self, key: ReceiveGeneration) -> bool {
        self.open_generation(key, true)
    }

    fn open_generation(&mut self, key: ReceiveGeneration, proven_live: bool) -> bool {
        let mut charges = self.charges.lock().unwrap();
        if (!proven_live && key.ordinal <= charges.latest)
            || charges.generations.len() >= charges.limits.generations
            || charges.generations.keys().any(|k| k.peer == key.peer)
        {
            return false;
        }
        charges.latest = charges.latest.max(key.ordinal);
        charges.generations.insert(key, GenerationUse::default());
        drop(charges);
        self.frontiers
            .insert(key, OwnerGenerationFrontier::default());
        true
    }

    /// An observed transport slot is not itself an owner binding. The exact
    /// generation must already have a live book entry before raw data can enter.
    pub(crate) fn admits_generation(&self, key: ReceiveGeneration) -> bool {
        self.charges
            .lock()
            .unwrap()
            .generations
            .get(&key)
            .is_some_and(|usage| !usage.closing)
    }

    /// Stop new admission without cancelling any committed payload.
    pub fn begin_close(&mut self, key: ReceiveGeneration) -> bool {
        let mut charges = self.charges.lock().unwrap();
        let Some(usage) = charges.generations.get_mut(&key) else {
            return false;
        };
        if usage.closing {
            return false;
        }
        usage.closing = true;
        true
    }

    /// Select an actually incomplete, aged group. Complete and published work
    /// has no fragment-assembly deadline and retains its owner lease.
    pub(crate) fn expired_incomplete_fragment(
        &self,
        now: Instant,
        timeout: Duration,
        after: Option<ReceiveGeneration>,
    ) -> Option<ReceiveGeneration> {
        use std::ops::Bound::{Excluded, Unbounded};
        let lower = after.map_or(Unbounded, Excluded);
        self.frontiers
            .range((lower, Unbounded))
            .find_map(|(&key, frontier)| {
                frontier
                    .fragments
                    .values()
                    .any(|lane| {
                        lane.gathering.is_some()
                            && now.saturating_duration_since(lane.started) >= timeout
                    })
                    .then_some(key)
            })
    }

    /// Walk current generation records without building another event/key queue.
    pub(crate) fn next_unsealed_generation(
        &self,
        after: Option<ReceiveGeneration>,
    ) -> Option<ReceiveGeneration> {
        use std::ops::Bound::{Excluded, Unbounded};
        let lower = after.map_or(Unbounded, Excluded);
        self.charges
            .lock()
            .unwrap()
            .generations
            .range((lower, Unbounded))
            .find_map(|(&key, usage)| (!usage.transport_final).then_some(key))
    }

    /// Actual transport termination, not ordinary pressure or a live group's timeout hint.
    /// Retire incomplete work once, but keep every deliverable completed or published unit.
    pub(crate) fn transport_terminal(&mut self, key: ReceiveGeneration) -> bool {
        {
            let mut charges = self.charges.lock().unwrap();
            let Some(usage) = charges.generations.get_mut(&key) else {
                return false;
            };
            usage.closing = true;
            usage.transport_final = true;
        }
        let frontier = self.frontiers.get_mut(&key).unwrap();
        // Host has confirmed terminal close. Legacy retires incomplete assemblies
        // and its blocked reorder window, not events already emitted to the owner.
        // Release outside the ledger lock because each removed lane owns a lease.
        frontier.fragments.retain(|_, lane| lane.complete.is_some());
        let fragments = &frontier.fragments;
        frontier
            .ordered_fragments
            .retain(|_, id| fragments.contains_key(id));
        frontier.successors.retain(|_, held| held.ordered);
        true
    }

    #[cfg(any(test, feature = "scoped-driver-witness"))]
    pub(crate) fn ordinary_occupancy(&self) -> (usize, usize) {
        let charges = self.charges.lock().unwrap();
        (charges.ordinary_bytes, charges.ordinary_units)
    }

    pub fn close_ready(&self, key: ReceiveGeneration) -> bool {
        matches!(
            self.charges.lock().unwrap().generations.get(&key),
            Some(GenerationUse {
                closing: true,
                ordinary: 0,
                progress: false,
                successor: false,
                front: false,
                ..
            })
        )
    }

    /// Prepare retirement only after genuine transport terminal and complete
    /// resident drain. Beginning a close or a timeout hint does not suffice.
    pub fn terminal_retire_permit(&self, key: ReceiveGeneration) -> Option<OwnerRetirePermit> {
        let charges = self.charges.lock().unwrap();
        matches!(
            charges.generations.get(&key),
            Some(GenerationUse {
                closing: true,
                transport_final: true,
                ordinary: 0,
                progress: false,
                successor: false,
                front: false,
            })
        )
        .then(|| OwnerRetirePermit {
            charges: Arc::clone(&self.charges),
            key,
        })
    }

    /// Consume retirement authority only against its original ledger. Reuse of
    /// a raw peer slot, or another book with that raw id, cannot satisfy it.
    pub fn finish_terminal_close(&mut self, permit: &OwnerRetirePermit) -> bool {
        Arc::ptr_eq(&self.charges, &permit.charges) && self.finish_close(permit.key)
    }

    /// Call after the old owner Disconnected callback. Outstanding bytes are never reclaimed
    /// merely because a peer slot may now belong to a newer connection.
    pub fn finish_close(&mut self, key: ReceiveGeneration) -> bool {
        let mut charges = self.charges.lock().unwrap();
        if !matches!(
            charges.generations.get(&key),
            Some(GenerationUse {
                closing: true,
                ordinary: 0,
                progress: false,
                successor: false,
                front: false,
                ..
            })
        ) {
            return false;
        }
        charges.generations.remove(&key);
        drop(charges);
        self.frontiers.remove(&key);
        true
    }

    /// Reserve one ordinary unit from the bounded shared bytes and slots. It
    /// cannot consume the separate published-head or owner completion seat.
    pub fn quote_ordinary(&self, key: ReceiveGeneration, bytes: usize) -> Option<ResidentLease> {
        self.quote(key, bytes, Pool::Ordinary)
    }

    /// Price the whole group before any part may be accepted. The quote includes maximum
    /// retained input, part descriptors and the separate completion allocation simultaneously.
    /// Owner limits are supplied by the future validated transport adapter, not by this port.
    pub fn reserve_fragment_group(
        &self,
        key: ReceiveGeneration,
        part_count: usize,
        part_limit: usize,
        message_limit: usize,
    ) -> Option<OwnerFragmentGroup> {
        let extent = part_count.checked_mul(part_limit)?.min(message_limit);
        if extent == 0 {
            return None;
        }
        let descriptors = part_count.checked_mul(size_of::<Option<Box<[u8]>>>())?;
        let resident = extent.checked_mul(2)?.checked_add(descriptors)?;
        let lease = self.quote_ordinary(key, resident)?;

        let mut output = Vec::new();
        output.try_reserve_exact(extent).ok()?;
        let mut parts = Vec::new();
        parts.try_reserve_exact(part_count).ok()?;
        if output.capacity() != extent || parts.capacity() != part_count {
            return None; // do not retain storage larger than the pre-accepted quote
        }
        parts.resize_with(part_count, || None);
        Some(OwnerFragmentGroup {
            lease,
            parts,
            output,
            part_limit,
            stored: 0,
            body_bytes: 0,
        })
    }

    /// Only the transport's next ordered unit may call this. This seat additionally enforces
    /// that it cannot overtake an older published head (even one currently in an owner
    /// callback). A blocked publication returns the whole completed group with its old charge.
    pub fn publish_fragment_head(
        &mut self,
        complete: CompleteOwnerFragments,
    ) -> Result<(), CompleteOwnerFragments> {
        if self
            .charges
            .lock()
            .unwrap()
            .generations
            .get(&complete.0.key)
            .is_some_and(|usage| usage.transport_final)
        {
            return Err(complete);
        }
        if self
            .frontiers
            .get(&complete.0.key)
            .is_some_and(|frontier| frontier.pending_first.is_some())
        {
            return Err(complete);
        }
        self.publish_existing_fragment(complete)
    }

    fn publish_existing_fragment(
        &mut self,
        mut complete: CompleteOwnerFragments,
    ) -> Result<(), CompleteOwnerFragments> {
        let ready = &mut complete.0;
        if !Arc::ptr_eq(&self.charges, &ready.lease.charges) || !ready.lease.claim_front() {
            return Err(complete);
        }
        // There is at most one queued/published head per recorded generation.
        debug_assert!(self.ready.len() < self.ready.capacity());
        self.ready.push_back(complete.0);
        Ok(())
    }

    fn quote(&self, key: ReceiveGeneration, bytes: usize, pool: Pool) -> Option<ResidentLease> {
        let mut charges = self.charges.lock().unwrap();
        let usage = charges.generations.get(&key)?;
        if usage.closing {
            return None;
        }
        match pool {
            Pool::Ordinary => {
                if charges.ordinary_units >= charges.limits.ordinary_units
                    || bytes > charges.limits.ordinary_bytes - charges.ordinary_bytes
                {
                    return None;
                }
                // Per-generation occupancy is at most the host total.
                charges.generations.get_mut(&key).unwrap().ordinary += 1;
                charges.ordinary_units += 1;
                charges.ordinary_bytes += bytes;
            }
            Pool::Progress => {
                if usage.front || bytes > charges.limits.progress_bytes {
                    return None;
                }
                let usage = charges.generations.get_mut(&key).unwrap();
                usage.progress = true;
                usage.front = true;
            }
            Pool::Successor => {
                if usage.successor
                    || charges.successor_bytes == 0
                    || bytes > charges.successor_bytes
                {
                    return None;
                }
                charges.generations.get_mut(&key).unwrap().successor = true;
            }
        }
        Some(ResidentLease {
            charges: Arc::clone(&self.charges),
            key,
            pool,
            bytes,
            front: matches!(pool, Pool::Progress),
        })
    }

    /// Retain a part before ACK. An ordered future part is only eligible if the
    /// already funded same-channel prefix fixes its group and ordinal exactly.
    /// Return the number of consecutive transport positions now deliverable.
    pub(crate) fn stage_fragment_part(
        &mut self,
        key: ReceiveGeneration,
        channel_id: u8,
        fragment: (OrderedFragmentPart, OwnerFragmentLimits),
        body: Box<[u8]>,
        ahead: u16,
    ) -> Result<u16, OwnerStageRefusal> {
        let (part, limits) = fragment;
        let delivery = channel_id % 4;
        let ordered = delivery == DeliveryMethod::ReliableOrdered as u8;
        if (!ordered && (delivery != DeliveryMethod::ReliableUnordered as u8 || ahead != 0))
            || part.total < 2
            || part.index >= part.total
            || body.len() > limits.part_bytes
        {
            return Err(OwnerStageRefusal::OutsideSlice(body));
        }
        let Some(frontier) = self.frontiers.get_mut(&key) else {
            return Err(OwnerStageRefusal::Deferred(body));
        };
        if ordered
            && frontier
                .ordered_fragments
                .get(&channel_id)
                .is_some_and(|&id| id != part.group)
        {
            return Err(
                if ahead != 0
                    || frontier
                        .ordered_lane(channel_id)
                        .is_some_and(|lane| lane.complete.is_some())
                {
                    OwnerStageRefusal::Deferred(body)
                } else {
                    OwnerStageRefusal::OutsideSlice(body)
                },
            );
        }
        if let Some(lane) = frontier.fragments.get_mut(&part.group) {
            let Some(group) = lane.gathering.as_mut() else {
                // The old completed ID drains first. A legal wrapped ID can retry.
                return Err(OwnerStageRefusal::Deferred(body));
            };
            if lane.channel_id != channel_id || lane.total != part.total {
                return Err(OwnerStageRefusal::OutsideSlice(body));
            }
            if limits.observed.saturating_duration_since(lane.started) >= limits.timeout {
                return Err(OwnerStageRefusal::Deferred(body));
            }
            let index = usize::from(part.index);
            if group.parts[index].is_some()
                || (ordered && lane.ordered_next.checked_add(ahead) != Some(part.index))
            {
                return Err(OwnerStageRefusal::OutsideSlice(body));
            }
            group
                .store_part(index, body)
                .map_err(OwnerStageRefusal::Deferred)?;
            let advance = if !ordered {
                1
            } else if ahead > 0 {
                0
            } else {
                // Stored future parts used this same index-to-sequence mapping.
                // Consume only the now-contiguous prefix from the channel frontier.
                let contiguous = group.parts[index..]
                    .iter()
                    .take_while(|p| p.is_some())
                    .count();
                let advance = u16::try_from(contiguous).expect("bounded by fragment count");
                lane.ordered_next += advance;
                advance
            };
            if group.stored == usize::from(lane.total)
                && (!ordered || lane.ordered_next == lane.total)
            {
                match lane.gathering.take().unwrap().finish() {
                    Ok(complete) => {
                        lane.complete = Some(PendingOwnerUnit::new(complete.0));
                        frontier.append_pending(PendingOwnerSlot::Fragment(part.group));
                    }
                    Err(still_owned) => lane.gathering = Some(still_owned),
                }
            }
            return Ok(advance);
        }
        if ordered && ahead != 0 {
            // No whole-group quote for the unknown gap. Do not take custody:
            // the normal sender still owns this position and can retry it.
            return Err(OwnerStageRefusal::Deferred(body));
        }
        if ordered && part.index != 0 {
            return Err(OwnerStageRefusal::OutsideSlice(body));
        }
        if frontier.fragments.len() >= limits.groups_per_generation
            || (ordered && frontier.has_successor(channel_id))
        {
            return Err(OwnerStageRefusal::Deferred(body));
        }
        let Some(mut group) = self.reserve_fragment_group(
            key,
            usize::from(part.total),
            limits.part_bytes,
            limits.message_bytes,
        ) else {
            return Err(OwnerStageRefusal::Deferred(body));
        };
        group
            .store_part(usize::from(part.index), body)
            .map_err(OwnerStageRefusal::Deferred)?;
        let frontier = self.frontiers.get_mut(&key).unwrap();
        frontier.fragments.insert(
            part.group,
            OwnerFragmentLane {
                channel_id,
                total: part.total,
                ordered_next: u16::from(ordered),
                started: limits.observed,
                gathering: Some(group),
                complete: None,
            },
        );
        if ordered {
            frontier.ordered_fragments.insert(channel_id, part.group);
        }
        Ok(1)
    }

    /// Hold a contiguous run immediately after a group whose whole remaining
    /// input/output is already funded. No position beyond an unknown gap is ACKed.
    pub(crate) fn hold_funded_successor(
        &mut self,
        key: ReceiveGeneration,
        channel: u8,
        positions: (u16, u16),
        bytes: Box<[u8]>,
        layout: OwnerBatchLayout,
    ) -> Result<(), OwnerStageRefusal> {
        let (front, sequence) = positions;
        let Some(frontier) = self.frontiers.get(&key) else {
            return Err(OwnerStageRefusal::Deferred(bytes));
        };
        let Some(lane) = frontier.ordered_lane(channel) else {
            return Err(OwnerStageRefusal::Deferred(bytes));
        };
        let remaining = i32::from(lane.total - lane.ordered_next);
        let ahead = relative_sequence(i32::from(sequence), i32::from(front));
        if lane.gathering.is_none() || remaining == 0 || ahead >= WINDOW_SIZE as i32 {
            return Err(OwnerStageRefusal::Deferred(bytes));
        }
        if ahead < remaining {
            // A complete body cannot occupy a position within this announced group.
            return Err(OwnerStageRefusal::OutsideSlice(bytes));
        }
        for offset in remaining..ahead {
            let older = ((i32::from(front) + offset) % MAX_SEQUENCE) as u16;
            if !frontier
                .successors
                .get(&(channel, older))
                .is_some_and(|held| !held.ordered)
            {
                // An unfunded predecessor may require more than a whole body.
                return Err(OwnerStageRefusal::Deferred(bytes));
            }
        }
        if frontier.successors.contains_key(&(channel, sequence))
            || self.charges.lock().unwrap().successor_bytes == 0
        {
            return Err(OwnerStageRefusal::Deferred(bytes));
        }
        let Some(lease) = self
            .quote(key, bytes.len(), Pool::Successor)
            .or_else(|| self.quote_ordinary(key, bytes.len()))
        else {
            return Err(OwnerStageRefusal::Deferred(bytes));
        };
        let frontier = self.frontiers.get_mut(&key).unwrap();
        frontier.successors.insert(
            (channel, sequence),
            HeldOwnerSuccessor {
                ordered: false,
                unit: PendingOwnerUnit::new(ReadyOwnerBatch {
                    key,
                    layout,
                    bytes: bytes.into_vec(),
                    lease,
                }),
            },
        );
        Ok(())
    }

    /// Its same-channel predecessor group is complete; link each already
    /// acknowledged successor in channel order without a second quote or ACK.
    pub(crate) fn mark_successor_at_front(
        &mut self,
        key: ReceiveGeneration,
        channel: u8,
        sequence: u16,
    ) -> bool {
        let Some(frontier) = self.frontiers.get_mut(&key) else {
            return false;
        };
        if !frontier
            .ordered_lane(channel)
            .is_some_and(|lane| lane.complete.is_some())
        {
            return false;
        }
        let Some(held) = frontier.successors.get_mut(&(channel, sequence)) else {
            return false;
        };
        if held.ordered {
            return false;
        }
        held.ordered = true;
        frontier.append_pending(PendingOwnerSlot::Successor { channel, sequence });
        true
    }

    /// Publish the oldest eligible receipt without overtaking any older owner callback.
    /// Incomplete independent groups have no links in this deliverable prefix.
    pub fn publish_owner_frontier(&mut self, key: ReceiveGeneration) -> bool {
        let Some(ready) = self
            .frontiers
            .get_mut(&key)
            .and_then(OwnerGenerationFrontier::publish_next)
        else {
            return false;
        };
        debug_assert!(self.ready.len() < self.ready.capacity());
        self.ready.push_back(ready);
        true
    }

    /// Fill available front seats after a timer/owner turn, including generations
    /// already terminal but with acknowledged work to drain. No input is requoted.
    pub(crate) fn publish_pending_heads(&mut self) {
        for frontier in self.frontiers.values_mut() {
            if let Some(ready) = frontier.publish_next() {
                debug_assert!(self.ready.len() < self.ready.capacity());
                self.ready.push_back(ready);
            }
        }
    }

    /// Retry a fragment already committed at the front, even after its transport slot
    /// was retired. A different older completion cannot be skipped.
    pub fn publish_completed_owner_fragment(&mut self, key: ReceiveGeneration) -> bool {
        if !matches!(
            self.frontiers
                .get(&key)
                .and_then(|frontier| frontier.pending_first),
            Some(PendingOwnerSlot::Fragment(_))
        ) {
            return false;
        }
        self.publish_owner_frontier(key)
    }

    /// Real pre-ACK commit: accepted bytes and their charge are already in the handoff when
    /// this returns success. On refusal the input was not accepted and is returned unchanged.
    pub(crate) fn stage_contiguous_ordered(
        &mut self,
        key: ReceiveGeneration,
        position: (u8, u16),
        bytes: Box<[u8]>,
        layout: OwnerBatchLayout,
    ) -> Result<(), Box<[u8]>> {
        let (channel, sequence) = position;
        let Some(frontier) = self.frontiers.get(&key) else {
            return Err(bytes);
        };
        if frontier
            .ordered_lane(channel)
            .is_some_and(|lane| lane.gathering.is_some())
            || frontier.successors.contains_key(&position)
        {
            // A live assembly or a still-owned sequence after wrap cannot be replaced.
            return Err(bytes);
        }
        let bytes = match self.stage_independent_head(key, bytes, layout) {
            Ok(()) => return Ok(()),
            Err(bytes) => bytes,
        };

        // The channel proved the current contiguous sequence, so no missing older
        // intake needs escrow. Queue this complete unit with ordinary credit only.
        // It joins the existing FIFO even if another callback still owns the seat.
        let Some(lease) = self.quote_ordinary(key, bytes.len()) else {
            return Err(bytes);
        };
        let frontier = self.frontiers.get_mut(&key).unwrap();
        frontier.successors.insert(
            position,
            HeldOwnerSuccessor {
                ordered: true,
                unit: PendingOwnerUnit::new(ReadyOwnerBatch {
                    key,
                    layout,
                    bytes: bytes.into_vec(),
                    lease,
                }),
            },
        );
        frontier.append_pending(PendingOwnerSlot::Successor { channel, sequence });
        self.publish_owner_frontier(key);
        Ok(())
    }

    /// An independent channel can publish while another channel is still assembling.
    /// A completed group or ordered held unit is already the older FIFO prefix.
    pub(crate) fn stage_independent_head(
        &mut self,
        key: ReceiveGeneration,
        bytes: Box<[u8]>,
        layout: OwnerBatchLayout,
    ) -> Result<(), Box<[u8]>> {
        self.stage_available_head(key, bytes, layout, Pool::Progress)
    }

    /// Nonreliable data uses only available ordinary credit and cannot evict
    /// existing data, overtake the ready prefix or spend reliable progress credit.
    pub(crate) fn stage_lossy_head(
        &mut self,
        key: ReceiveGeneration,
        bytes: Box<[u8]>,
    ) -> Result<(), Box<[u8]>> {
        self.stage_available_head(key, bytes, OwnerBatchLayout::Plain, Pool::Ordinary)
    }

    fn stage_available_head(
        &mut self,
        key: ReceiveGeneration,
        bytes: Box<[u8]>,
        layout: OwnerBatchLayout,
        pool: Pool,
    ) -> Result<(), Box<[u8]>> {
        if self
            .frontiers
            .get(&key)
            .is_some_and(|frontier| frontier.pending_first.is_some())
        {
            return Err(bytes);
        }
        let Some(mut lease) = self.quote(key, bytes.len(), pool) else {
            return Err(bytes);
        };
        if !lease.front && !lease.claim_front() {
            // No receipt was accepted. The temporary ordinary quote is returned.
            return Err(bytes);
        }
        debug_assert!(self.ready.len() < self.ready.capacity());
        self.ready.push_back(ReadyOwnerBatch {
            key,
            layout,
            bytes: bytes.into_vec(),
            lease,
        });
        Ok(())
    }

    pub fn take_ready(&mut self) -> Option<ReadyOwnerBatch> {
        self.ready.pop_front()
    }

    pub fn ready_count(&self) -> usize {
        self.ready.len()
    }

    /// Return an unconsumed owner input to the same bounded queue. Its original
    /// front lease remains held and guarantees there isn't a second ready head
    /// for this generation. Other generations need not wait on this parked head.
    pub fn return_ready(&mut self, ready: ReadyOwnerBatch) -> Result<(), ReadyOwnerBatch> {
        if !Arc::ptr_eq(&self.charges, &ready.lease.charges) || !ready.lease.front {
            return Err(ready);
        }
        debug_assert!(self.ready.len() < self.ready.capacity());
        self.ready.push_back(ready);
        Ok(())
    }
}

#[cfg(test)]
mod fragment_transfer_tests {
    use super::*;
    use crate::{OrderedHeadResult, ReliableChannel};

    #[test]
    fn owner_contiguous_fifo_keeps_complete_backlog_under_credit() {
        let mut ingress = OrderedOwnerIngress::new(OwnerIngressLimits {
            generations: 2,
            ordinary_units: 2,
            ordinary_bytes: 6,
            progress_bytes: 16,
        });
        let a = ReceiveGeneration::new(6, 1);
        let b = ReceiveGeneration::new(7, 2);
        assert!(ingress.open(a));
        assert!(ingress.open(b));
        let mut channel = ReliableChannel::owner_ordered_front();
        let mut other = ReliableChannel::owner_ordered_front();
        let stage = |channel: &mut ReliableChannel,
                     key,
                     seq,
                     body: &[u8],
                     ingress: &mut OrderedOwnerIngress| {
            channel.stage_owner_ordered_head(key, seq, Box::from(body), ingress)
        };
        let take = |ingress: &mut OrderedOwnerIngress, key, expected: &[u8]| {
            let ready = ingress.take_ready().expect("standalone owner delivery");
            assert_eq!(ready.generation(), key);
            let (bytes, layout, lease) = ready.into_parts();
            assert_eq!(layout, OwnerBatchLayout::Plain);
            assert_eq!(bytes.as_slice(), expected);
            lease
        };

        assert_eq!(
            stage(&mut channel, a, 0, b"one", &mut ingress),
            OrderedHeadResult::Accepted
        );
        let first = take(&mut ingress, a, b"one");
        assert_eq!(
            stage(&mut channel, a, 1, b"two", &mut ingress),
            OrderedHeadResult::Accepted
        );
        assert_eq!(
            stage(&mut channel, a, 2, b"end", &mut ingress),
            OrderedHeadResult::Accepted
        );
        assert_eq!(
            stage(&mut channel, a, 1, b"two", &mut ingress),
            OrderedHeadResult::Duplicate
        );
        assert_eq!(ingress.ordinary_occupancy(), (6, 2));
        assert_eq!(
            stage(&mut channel, a, 3, b"new", &mut ingress),
            OrderedHeadResult::Deferred(Box::from(&b"new"[..]))
        );
        assert!(ingress.take_ready().is_none());
        assert_eq!(
            stage(&mut other, b, 0, b"peer", &mut ingress),
            OrderedHeadResult::Accepted
        );
        drop(take(&mut ingress, b, b"peer"));
        assert_eq!(ingress.ordinary_occupancy(), (6, 2));

        drop(first);
        ingress.publish_pending_heads();
        let second = take(&mut ingress, a, b"two");
        assert_eq!(ingress.ordinary_occupancy(), (6, 2));
        assert!(!ingress.publish_owner_frontier(a));
        drop(second);
        assert_eq!(ingress.ordinary_occupancy(), (3, 1));
        assert_eq!(
            stage(&mut channel, a, 3, b"new", &mut ingress),
            OrderedHeadResult::Accepted
        );
        assert!(ingress.transport_terminal(a));
        assert!(ingress.terminal_retire_permit(a).is_none());

        drop(take(&mut ingress, a, b"end"));
        ingress.publish_pending_heads();
        drop(take(&mut ingress, a, b"new"));
        assert_eq!(ingress.ordinary_occupancy(), (0, 0));
        assert!(ingress.take_ready().is_none());
        let permit = ingress.terminal_retire_permit(a).unwrap();
        assert!(ingress.finish_terminal_close(&permit));
        println!("OWNER_CONTIGUOUS_FIFO_VERIFIED");
    }

    #[test]
    fn owner_fragment_completion_uses_prefunded_output_and_cancels_unused_quote_once() {
        let extent = 16;
        let resident = 2 * extent + 2 * size_of::<Option<Box<[u8]>>>();
        let mut ingress = OrderedOwnerIngress::new(OwnerIngressLimits {
            generations: 1,
            ordinary_units: 1,
            ordinary_bytes: resident,
            progress_bytes: 16,
        });
        let key = ReceiveGeneration::new(6, 1);
        assert!(ingress.open(key));

        let empty = ingress.reserve_fragment_group(key, 2, 8, extent).unwrap();
        assert!(ingress.quote_ordinary(key, 1).is_none());
        assert!(empty.cancel_unaccepted().is_ok());
        assert_eq!(ingress.charges.lock().unwrap().ordinary_bytes, 0);
        let whole_slot = ingress.quote_ordinary(key, resident).unwrap();
        assert!(ingress.quote_ordinary(key, 1).is_none());
        drop(whole_slot);

        let mut group = ingress.reserve_fragment_group(key, 2, 8, extent).unwrap();
        let original = group.output.as_ptr();
        group.store_part(1, Box::from(&b"room"[..])).unwrap();
        let mut group = match group.cancel_unaccepted() {
            Err(still_owned) => still_owned,
            Ok(()) => panic!("normal accepted part is not a cancellable quote"),
        };
        group.store_part(0, Box::from(&b"map "[..])).unwrap();
        let done = match group.finish() {
            Ok(complete) => complete,
            Err(_held) => panic!("fixture's two parts complete the group"),
        };
        assert_eq!(done.0.bytes.as_slice(), b"map room");
        assert_eq!(done.0.bytes.as_ptr(), original);
        assert_eq!(done.0.bytes.capacity(), extent);
        assert_eq!(ingress.charges.lock().unwrap().ordinary_bytes, resident);
        assert!(ingress.publish_fragment_head(done).is_ok());
        let (bytes, _layout, credit) = ingress.take_ready().unwrap().into_parts();
        assert_eq!(bytes.as_ptr(), original);
        drop(bytes);
        assert!(ingress.quote_ordinary(key, 1).is_none());
        drop(credit);
        assert_eq!(ingress.charges.lock().unwrap().ordinary_bytes, 0);
        assert_eq!(ingress.charges.lock().unwrap().ordinary_units, 0);
        assert!(ingress.quote_ordinary(key, resident).is_some());
        println!("OWNER_FRAGMENT_PREFUNDED_CANCELLATION_VERIFIED");
    }
}
