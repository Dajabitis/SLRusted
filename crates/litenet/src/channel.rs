//! `ReliableChannel` and `SequencedChannel`.

use std::collections::VecDeque;

use crate::owner_ingress::{
    OrderedFragmentPart, OrderedOwnerIngress, OwnerBatchLayout, OwnerFragmentLimits,
    OwnerStageRefusal, ReceiveGeneration,
};
use crate::packet::{
    CHANNELED_HEADER_SIZE, DeliveryMethod, MAX_SEQUENCE, Packet, Property, WINDOW_SIZE,
    relative_sequence, reliable_merged_child, write_u16,
};
use crate::reorder::{ReceiveReorder, ReorderCredit};

/// What a channel hands back to its peer.
pub(crate) struct ChannelIo<'a> {
    /// `DateTime.UtcNow.Ticks`-like clock (100 ns units) for resend timing.
    pub now_ticks: i64,
    /// `LiteNetPeer.ResendDelay` in milliseconds.
    pub resend_delay: f32,
    pub mtu: usize,
    /// Packets for `LiteNetPeer.SendUserData`.
    pub send: &'a mut Vec<Packet>,
    /// Received packets: for reliable channels they go through `AddReliablePacket` (fragment
    /// reassembly), for sequenced channels straight to the user.
    pub received: &'a mut Vec<Received>,
    pub retransmits: &'a mut u64,
}

pub(crate) enum Received {
    /// Channeled packet (4-byte header, possibly a fragment) for `AddReliablePacket`.
    Reliable(Packet, DeliveryMethod),
    /// Channeled packet delivered as is (payload after the 4-byte header).
    Direct(Packet, DeliveryMethod),
}

pub(crate) enum Channel {
    Reliable(ReliableChannel),
    Sequenced(SequencedChannel),
}

impl Channel {
    /// `NetPeer.CreateChannel`: the delivery method is `id % 4`.
    pub fn new(id: u8) -> Self {
        match DeliveryMethod::from_byte(id % 4).expect("id % 4 is a valid delivery method") {
            DeliveryMethod::ReliableUnordered => Channel::Reliable(ReliableChannel::new(false, id)),
            DeliveryMethod::Sequenced => Channel::Sequenced(SequencedChannel::new(false, id)),
            DeliveryMethod::ReliableOrdered => Channel::Reliable(ReliableChannel::new(true, id)),
            DeliveryMethod::ReliableSequenced => {
                Channel::Sequenced(SequencedChannel::new(true, id))
            }
            DeliveryMethod::Unreliable => unreachable!("id % 4 < 4"),
        }
    }

    pub fn add_to_queue(&mut self, packet: Packet) {
        match self {
            Channel::Reliable(c) => {
                c.bytes += packet.len();
                c.outgoing.push_back(packet);
            }
            Channel::Sequenced(c) => {
                if c.reliable {
                    c.bytes += packet.len();
                }
                c.outgoing.push_back(packet);
            }
        }
    }

    pub fn reliable_bytes(&self) -> usize {
        match self {
            Channel::Reliable(c) => c.bytes,
            Channel::Sequenced(c) => c.bytes,
        }
    }

    /// Returns whether the channel still has work (`SendNextPackets`).
    pub fn send_next_packets(&mut self, io: &mut ChannelIo) -> bool {
        match self {
            Channel::Reliable(c) => c.send_next_packets(io),
            Channel::Sequenced(c) => c.send_next_packets(io),
        }
    }

    /// `ProcessPacket`. Returns whether the channel now has something to send.
    pub fn process_packet(
        &mut self,
        packet: Packet,
        io: &mut ChannelIo,
        reorder: &mut ReorderCredit<'_>,
    ) -> bool {
        match self {
            Channel::Reliable(c) => c.process_packet(packet, io, reorder),
            Channel::Sequenced(c) => c.process_packet(packet, io),
        }
    }
}

#[derive(Clone)]
struct PendingPacket {
    packet: Option<Packet>,
    timestamp: i64,
    sent: bool,
    charge: usize,
}

impl PendingPacket {
    /// Sends (or re-sends after the resend delay); returns whether it is still pending.
    fn try_send(&mut self, io: &mut ChannelIo) -> bool {
        let Some(packet) = &self.packet else {
            return false;
        };
        if self.sent && ((io.now_ticks - self.timestamp) as f64) < io.resend_delay as f64 * 10000.0
        {
            return true;
        }
        self.timestamp = io.now_ticks;
        *io.retransmits += u64::from(self.sent);
        self.sent = true;
        io.send.push(packet.clone());
        true
    }
}

/// Result of a credited transport input. A deferred or
/// out-of-scope input has not been acknowledged and is returned intact.
#[derive(Debug, PartialEq, Eq)]
pub enum OrderedHeadResult {
    Accepted,
    Duplicate,
    Deferred(Box<[u8]>),
    OutsideSlice(Box<[u8]>),
}

enum ReceivePosition {
    Outside,
    Recorded,
    Fresh(i32),
}

enum OwnerOrderedUnit {
    Complete(OwnerBatchLayout),
    Fragment(OrderedFragmentPart, OwnerFragmentLimits),
}

#[derive(Clone, Copy)]
enum ReceiveMode {
    Unassigned,
    Legacy,
    Owner(ReceiveGeneration),
}

pub struct ReliableChannel {
    id: u8,
    receive_mode: ReceiveMode,
    delivery: DeliveryMethod,
    outgoing: VecDeque<Packet>,
    bytes: usize,
    outgoing_acks: Packet,
    pending: Vec<PendingPacket>,
    received_packets: Option<ReceiveReorder<Packet>>,
    early_received: Vec<bool>,
    local_sequence: i32,
    remote_sequence: i32,
    local_window_start: i32,
    remote_window_start: i32,
    must_send_acks: bool,
}

/// `ReliableChannel.MergeSizeThreshold`.
const MERGE_SIZE_THRESHOLD: usize = 20;

impl ReliableChannel {
    fn new(ordered: bool, id: u8) -> Self {
        let mut outgoing_acks = Packet::new(Property::Ack, (WINDOW_SIZE - 1) / 8 + 2);
        outgoing_acks.set_channel_id(id);
        Self {
            id,
            receive_mode: ReceiveMode::Unassigned,
            delivery: if ordered {
                DeliveryMethod::ReliableOrdered
            } else {
                DeliveryMethod::ReliableUnordered
            },
            outgoing: VecDeque::new(),
            bytes: 0,
            outgoing_acks,
            pending: vec![
                PendingPacket {
                    packet: None,
                    timestamp: 0,
                    sent: false,
                    charge: 0,
                };
                WINDOW_SIZE
            ],
            received_packets: ordered.then(ReceiveReorder::new),
            early_received: vec![false; WINDOW_SIZE],
            local_sequence: 0,
            remote_sequence: 0,
            local_window_start: 0,
            remote_window_start: 0,
            must_send_acks: false,
        }
    }

    /// Construct the same channel-0 reliable-ordered state used by the Host channel slot.
    pub fn owner_ordered_front() -> Self {
        Self::new(true, DeliveryMethod::ReliableOrdered as u8)
    }

    fn receive_position(&self, seq: i32) -> ReceivePosition {
        if seq >= MAX_SEQUENCE {
            return ReceivePosition::Outside;
        }
        let relative = relative_sequence(seq, self.remote_window_start);
        if relative_sequence(seq, self.remote_sequence) >= WINDOW_SIZE as i32
            || relative < 0
            || relative >= WINDOW_SIZE as i32 * 2
        {
            return ReceivePosition::Outside;
        }
        let idx = seq as usize % WINDOW_SIZE;
        // A window advance clears the reused bit. An already-owned position only needs
        // another ACK and does not create another owner receipt.
        if relative < WINDOW_SIZE as i32
            && self.outgoing_acks.0[4 + idx / 8] & (1 << (idx % 8)) != 0
        {
            return ReceivePosition::Recorded;
        }
        ReceivePosition::Fresh(relative)
    }

    /// The caller selected a complete unfragmented ordered payload on this channel.
    /// A future position is eligible only behind a known funded prefix.
    pub fn stage_owner_ordered_head(
        &mut self,
        key: ReceiveGeneration,
        sequence: u16,
        body: Box<[u8]>,
        ingress: &mut OrderedOwnerIngress,
    ) -> OrderedHeadResult {
        self.commit_owner_ordered_input(
            key,
            sequence,
            body,
            ingress,
            OwnerOrderedUnit::Complete(OwnerBatchLayout::Plain),
        )
    }

    /// One verified unfragmented unordered receipt, possibly an intact ReliableMerged.
    /// A fresh position can publish out of sequence, as in the legacy unordered channel,
    /// but its body and old-generation lease must be retained before we record its ACK.
    pub(crate) fn stage_owner_unordered(
        &mut self,
        key: ReceiveGeneration,
        sequence: u16,
        body: Box<[u8]>,
        merged: bool,
        ingress: &mut OrderedOwnerIngress,
    ) -> OrderedHeadResult {
        let layout = if merged {
            let Some(layout) = OwnerBatchLayout::validated_reliable_merged(&body) else {
                return OrderedHeadResult::OutsideSlice(body);
            };
            layout
        } else {
            OwnerBatchLayout::Plain
        };
        self.commit_owner_unordered_input(key, sequence, body, ingress, |ingress, body| {
            ingress
                .stage_independent_head(key, body, layout)
                .map_err(OwnerStageRefusal::Deferred)
        })
    }

    /// Seed or complete a prefunded group on this verified wire channel. The
    /// unordered receive frontier never imposes a part-index delivery order.
    pub(crate) fn stage_owner_unordered_fragment(
        &mut self,
        key: ReceiveGeneration,
        sequence: u16,
        part: OrderedFragmentPart,
        body: Box<[u8]>,
        limits: OwnerFragmentLimits,
        ingress: &mut OrderedOwnerIngress,
    ) -> OrderedHeadResult {
        let id = self.id;
        self.commit_owner_unordered_input(key, sequence, body, ingress, |ingress, body| {
            ingress
                .stage_fragment_part(key, id, (part, limits), body, 0)
                .map(|_| ())
        })
    }

    fn commit_owner_unordered_input(
        &mut self,
        key: ReceiveGeneration,
        sequence: u16,
        body: Box<[u8]>,
        ingress: &mut OrderedOwnerIngress,
        retain: impl FnOnce(&mut OrderedOwnerIngress, Box<[u8]>) -> Result<(), OwnerStageRefusal>,
    ) -> OrderedHeadResult {
        if self.delivery != DeliveryMethod::ReliableUnordered {
            return OrderedHeadResult::OutsideSlice(body);
        }
        match self.receive_mode {
            ReceiveMode::Legacy => return OrderedHeadResult::OutsideSlice(body),
            ReceiveMode::Owner(bound) if bound != key => {
                return OrderedHeadResult::OutsideSlice(body);
            }
            _ => {}
        }
        let seq = i32::from(sequence);
        let relative = match self.receive_position(seq) {
            ReceivePosition::Outside => return OrderedHeadResult::OutsideSlice(body),
            ReceivePosition::Recorded => {
                self.must_send_acks = true;
                return OrderedHeadResult::Duplicate;
            }
            ReceivePosition::Fresh(relative) => relative,
        };
        match retain(ingress, body) {
            Ok(()) => {}
            Err(OwnerStageRefusal::Deferred(body)) => return OrderedHeadResult::Deferred(body),
            Err(OwnerStageRefusal::OutsideSlice(body)) => {
                return OrderedHeadResult::OutsideSlice(body);
            }
        }
        self.receive_mode = ReceiveMode::Owner(key);
        self.record_received_ack(seq, relative);
        self.note_unordered_received(seq);
        OrderedHeadResult::Accepted
    }

    /// A value is recorded here only after it has been accepted. The unordered receive
    /// frontier is used for the ACK window; it is not an application delivery gate.
    fn note_unordered_received(&mut self, seq: i32) {
        debug_assert!(self.received_packets.is_none());
        if seq != self.remote_sequence {
            self.early_received[seq as usize % WINDOW_SIZE] = true;
            return;
        }
        self.remote_sequence = (self.remote_sequence + 1) % MAX_SEQUENCE;
        while self.early_received[self.remote_sequence as usize % WINDOW_SIZE] {
            self.early_received[self.remote_sequence as usize % WINDOW_SIZE] = false;
            self.remote_sequence = (self.remote_sequence + 1) % MAX_SEQUENCE;
        }
    }

    /// One intact, fully framed ReliableMerged body, charged and committed as one
    /// receipt even when held as the known successor of a funded fragment group.
    pub(crate) fn stage_owner_ordered_merged(
        &mut self,
        key: ReceiveGeneration,
        sequence: u16,
        body: Box<[u8]>,
        ingress: &mut OrderedOwnerIngress,
    ) -> OrderedHeadResult {
        let Some(layout) = OwnerBatchLayout::validated_reliable_merged(&body) else {
            return OrderedHeadResult::OutsideSlice(body);
        };
        self.commit_owner_ordered_input(
            key,
            sequence,
            body,
            ingress,
            OwnerOrderedUnit::Complete(layout),
        )
    }

    pub(crate) fn stage_owner_fragment_part(
        &mut self,
        key: ReceiveGeneration,
        sequence: u16,
        part: OrderedFragmentPart,
        body: Box<[u8]>,
        limits: OwnerFragmentLimits,
        ingress: &mut OrderedOwnerIngress,
    ) -> OrderedHeadResult {
        self.commit_owner_ordered_input(
            key,
            sequence,
            body,
            ingress,
            OwnerOrderedUnit::Fragment(part, limits),
        )
    }

    fn commit_owner_ordered_input(
        &mut self,
        key: ReceiveGeneration,
        sequence: u16,
        body: Box<[u8]>,
        ingress: &mut OrderedOwnerIngress,
        unit: OwnerOrderedUnit,
    ) -> OrderedHeadResult {
        if self.delivery != DeliveryMethod::ReliableOrdered {
            return OrderedHeadResult::OutsideSlice(body);
        }
        match self.receive_mode {
            ReceiveMode::Legacy => return OrderedHeadResult::OutsideSlice(body),
            ReceiveMode::Owner(bound) if bound != key => {
                return OrderedHeadResult::OutsideSlice(body);
            }
            _ => {}
        }
        let seq = i32::from(sequence);
        let relative = match self.receive_position(seq) {
            ReceivePosition::Outside => return OrderedHeadResult::OutsideSlice(body),
            ReceivePosition::Recorded => {
                self.must_send_acks = true;
                return OrderedHeadResult::Duplicate;
            }
            ReceivePosition::Fresh(relative) => relative,
        };
        if !self
            .received_packets
            .as_ref()
            .is_some_and(ReceiveReorder::is_empty)
        {
            return OrderedHeadResult::OutsideSlice(body);
        }
        let ahead = relative_sequence(seq, self.remote_sequence);
        if ahead < 0 {
            return OrderedHeadResult::OutsideSlice(body);
        }
        if ahead >= WINDOW_SIZE as i32 {
            // The ordinary sender stops short of this distance while its head
            // is pending. Never slide a credited ACK window past an unresolved head.
            return OrderedHeadResult::Deferred(body);
        }
        let retained = match unit {
            OwnerOrderedUnit::Complete(layout) if ahead == 0 => ingress
                .stage_contiguous_ordered(key, (self.id, sequence), body, layout)
                .map(|()| 1)
                .map_err(OwnerStageRefusal::Deferred),
            OwnerOrderedUnit::Complete(layout) => ingress
                .hold_funded_successor(
                    key,
                    self.id,
                    (self.remote_sequence as u16, sequence),
                    body,
                    layout,
                )
                .map(|()| 0),
            OwnerOrderedUnit::Fragment(part, limits) => {
                ingress.stage_fragment_part(key, self.id, (part, limits), body, ahead as u16)
            }
        };
        let advance = match retained {
            Ok(advance) => i32::from(advance),
            Err(OwnerStageRefusal::Deferred(body)) => return OrderedHeadResult::Deferred(body),
            Err(OwnerStageRefusal::OutsideSlice(body)) => {
                return OrderedHeadResult::OutsideSlice(body);
            }
        };
        // No position is ACKed until its complete body or priced fragment part is owned.
        self.receive_mode = ReceiveMode::Owner(key);
        self.record_received_ack(seq, relative);
        if advance > 0 {
            self.remote_sequence = (self.remote_sequence + advance) % MAX_SEQUENCE;
            while ingress.mark_successor_at_front(key, self.id, self.remote_sequence as u16) {
                // Already ACKed on retention: transfer into ready FIFO, don't charge again.
                self.remote_sequence = (self.remote_sequence + 1) % MAX_SEQUENCE;
            }
        }
        OrderedHeadResult::Accepted
    }

    /// `GetNextOutgoingPacket`: packs as many small queued packets as fit into a ReliableMerged.
    fn next_outgoing_packet(&mut self, mtu: usize) -> (Packet, usize) {
        let capacity = mtu - CHANNELED_HEADER_SIZE;
        let mut merged: Option<Packet> = None;
        let mut used = 0usize;
        let mut charge = 0usize;
        while let Some(next) = self.outgoing.front() {
            if next.is_fragmented() {
                break;
            }
            let payload = next.len() - CHANNELED_HEADER_SIZE;
            let total = used + 2 + payload;
            if (total + MERGE_SIZE_THRESHOLD > capacity && used > 0) || total > capacity {
                break;
            }
            let m = merged.get_or_insert_with(|| {
                let mut p = Packet(vec![0u8; mtu]);
                p.set_property(Property::ReliableMerged);
                p
            });
            let at = CHANNELED_HEADER_SIZE + used;
            write_u16(&mut m.0, at, payload as u16);
            m.0[at + 2..at + 2 + payload].copy_from_slice(&next.0[CHANNELED_HEADER_SIZE..]);
            used += payload + 2;
            charge += next.len();
            self.outgoing.pop_front();
        }
        match merged {
            Some(mut m) => {
                m.0.truncate(CHANNELED_HEADER_SIZE + used);
                (m, charge)
            }
            None => {
                let packet = self
                    .outgoing
                    .pop_front()
                    .expect("called with a non-empty queue");
                let charge = packet.len();
                (packet, charge)
            }
        }
    }

    fn send_next_packets(&mut self, io: &mut ChannelIo) -> bool {
        if self.must_send_acks {
            self.must_send_acks = false;
            io.send.push(self.outgoing_acks.clone());
        }
        while !self.outgoing.is_empty()
            && relative_sequence(self.local_sequence, self.local_window_start) < WINDOW_SIZE as i32
        {
            let (mut packet, charge) = self.next_outgoing_packet(io.mtu);
            packet.set_sequence(self.local_sequence as u16);
            packet.set_channel_id(self.id);
            let slot = &mut self.pending[self.local_sequence as usize % WINDOW_SIZE];
            slot.packet = Some(packet);
            slot.charge = charge;
            slot.sent = false;
            self.local_sequence = (self.local_sequence + 1) % MAX_SEQUENCE;
        }
        let mut has_pending = false;
        let mut seq = self.local_window_start;
        while seq != self.local_sequence {
            if self.pending[seq as usize % WINDOW_SIZE].try_send(io) {
                has_pending = true;
            }
            seq = (seq + 1) % MAX_SEQUENCE;
        }
        has_pending || self.must_send_acks || !self.outgoing.is_empty()
    }

    fn process_ack(&mut self, packet: &Packet) {
        if packet.len() != self.outgoing_acks.len() {
            return;
        }
        let ack_window_start = packet.sequence() as i32;
        let distance = relative_sequence(self.local_window_start, ack_window_start);
        if ack_window_start >= MAX_SEQUENCE || distance < 0 || distance >= WINDOW_SIZE as i32 {
            return;
        }
        let mut seq = self.local_window_start;
        while seq != self.local_sequence
            && relative_sequence(seq, ack_window_start) < WINDOW_SIZE as i32
        {
            let idx = seq as usize % WINDOW_SIZE;
            if packet.0[4 + idx / 8] & (1 << (idx % 8)) != 0 {
                if seq == self.local_window_start {
                    self.local_window_start = (self.local_window_start + 1) % MAX_SEQUENCE;
                }
                if self.pending[idx].packet.take().is_some() {
                    self.bytes -= self.pending[idx].charge;
                    self.pending[idx].charge = 0;
                }
            }
            seq = (seq + 1) % MAX_SEQUENCE;
        }
    }

    fn process_incoming(&self, packet: Packet, io: &mut ChannelIo) {
        if packet.property() != Some(Property::ReliableMerged) {
            io.received.push(Received::Reliable(packet, self.delivery));
            return;
        }
        let Some(body) = packet.0.get(CHANNELED_HEADER_SIZE..) else {
            return;
        };
        let mut at = 0;
        while let Some(range) = reliable_merged_child(body, at) {
            at = range.end;
            let bytes = &body[range];
            let mut inner = Packet::new(Property::Channeled, bytes.len());
            inner.set_channel_id(packet.channel_id());
            inner.0[CHANNELED_HEADER_SIZE..].copy_from_slice(bytes);
            io.received.push(Received::Reliable(inner, self.delivery));
        }
    }

    fn record_received_ack(&mut self, seq: i32, relative: i32) {
        if relative >= WINDOW_SIZE as i32 {
            let new_start =
                (self.remote_window_start + relative - WINDOW_SIZE as i32 + 1) % MAX_SEQUENCE;
            self.outgoing_acks.set_sequence(new_start as u16);
            while self.remote_window_start != new_start {
                let idx = self.remote_window_start as usize % WINDOW_SIZE;
                self.outgoing_acks.0[4 + idx / 8] &= !(1u8 << (idx % 8));
                self.remote_window_start = (self.remote_window_start + 1) % MAX_SEQUENCE;
            }
        }
        self.must_send_acks = true;
        let idx = seq as usize % WINDOW_SIZE;
        self.outgoing_acks.0[4 + idx / 8] |= 1 << (idx % 8);
    }

    fn acknowledge_if_retained(
        &mut self,
        seq: i32,
        relative: i32,
        retain: impl FnOnce(&mut ReceiveReorder<Packet>) -> bool,
    ) -> bool {
        if !self.received_packets.as_mut().is_some_and(retain) {
            // Do not advance the ACK window when no storage was committed.
            return false;
        }
        self.record_received_ack(seq, relative);
        true
    }

    fn process_packet(
        &mut self,
        packet: Packet,
        io: &mut ChannelIo,
        reorder: &mut ReorderCredit<'_>,
    ) -> bool {
        if packet.property() == Some(Property::Ack) {
            self.process_ack(&packet);
            return false;
        }
        if matches!(self.receive_mode, ReceiveMode::Owner(_)) {
            return false; // no legacy ingress around an enabled ownership contract
        }
        self.receive_mode = ReceiveMode::Legacy;
        let seq = i32::from(packet.sequence());
        let relative = match self.receive_position(seq) {
            ReceivePosition::Outside => return false,
            ReceivePosition::Recorded => {
                self.must_send_acks = true;
                return true;
            }
            ReceivePosition::Fresh(relative) => relative,
        };
        if seq != self.remote_sequence && self.received_packets.is_some() {
            let bytes = packet.0.capacity();
            return self.acknowledge_if_retained(seq, relative, |window| {
                window.store(seq, packet, bytes, reorder)
            });
        }

        self.record_received_ack(seq, relative);
        if self.received_packets.is_none() {
            let at_front = seq == self.remote_sequence;
            if !at_front {
                self.note_unordered_received(seq);
            }
            self.process_incoming(packet, io);
            if at_front {
                self.note_unordered_received(seq);
            }
            return true;
        }

        // Out-of-order input on an ordered channel was handled by the reorder window.
        self.process_incoming(packet, io);
        self.remote_sequence = (self.remote_sequence + 1) % MAX_SEQUENCE;
        while let Some(p) = self
            .received_packets
            .as_mut()
            .and_then(|window| window.take_ready(self.remote_sequence, reorder))
        {
            self.process_incoming(p, io);
            self.remote_sequence = (self.remote_sequence + 1) % MAX_SEQUENCE;
        }
        true
    }
}

#[cfg(test)]
#[expect(
    clippy::items_after_test_module,
    reason = "keep the reliable receive tests adjacent to their channel implementation"
)]
mod receive_reorder_ack_tests {
    use super::*;

    #[test]
    fn receive_window_is_half_open_across_sequence_wrap() {
        let mut channel = ReliableChannel::new(true, 2);
        for front in [0, MAX_SEQUENCE - 1] {
            channel.remote_sequence = front;
            channel.remote_window_start = front;
            let at = |offset| (front + offset) % MAX_SEQUENCE;
            assert!(matches!(
                channel.receive_position(at(0)),
                ReceivePosition::Fresh(0)
            ));
            assert!(matches!(
                channel.receive_position(at(WINDOW_SIZE as i32 - 1)),
                ReceivePosition::Fresh(_)
            ));
            assert!(matches!(
                channel.receive_position(at(WINDOW_SIZE as i32)),
                ReceivePosition::Outside
            ));
            assert_eq!(channel.remote_window_start, front);
        }
    }

    #[test]
    fn receive_reorder_credit_withheld_leaves_ack_state_unchanged() {
        let mut channel = ReliableChannel::new(true, 2);
        let before = channel.outgoing_acks.clone();
        let cursor = (channel.remote_sequence, channel.remote_window_start);
        // Model a storage refusal for ordinary pending work using the exact
        // pre-ACK handoff. No input datagram or wire bytes are provided.
        assert!(!channel.acknowledge_if_retained(1, 1, |_| false));
        assert_eq!(channel.outgoing_acks, before);
        assert_eq!(
            (channel.remote_sequence, channel.remote_window_start),
            cursor
        );
        assert!(!channel.must_send_acks);
    }
}

pub(crate) struct SequencedChannel {
    id: u8,
    receive_mode: ReceiveMode,
    reliable: bool,
    bytes: usize,
    outgoing: VecDeque<Packet>,
    local_sequence: i32,
    remote_sequence: u16,
    last_packet: Option<Packet>,
    last_packet_send_time: i64,
    ack_packet: Option<Packet>,
    must_send_ack: bool,
}

impl SequencedChannel {
    fn new(reliable: bool, id: u8) -> Self {
        let ack_packet = reliable.then(|| {
            let mut p = Packet::new(Property::Ack, 0);
            p.set_channel_id(id);
            p
        });
        Self {
            id,
            receive_mode: ReceiveMode::Unassigned,
            reliable,
            bytes: 0,
            outgoing: VecDeque::new(),
            local_sequence: 0,
            remote_sequence: 0,
            last_packet: None,
            last_packet_send_time: 0,
            ack_packet,
            must_send_ack: false,
        }
    }

    fn send_next_packets(&mut self, io: &mut ChannelIo) -> bool {
        if self.reliable && self.outgoing.is_empty() {
            let elapsed = (io.now_ticks - self.last_packet_send_time) as f32;
            if elapsed >= io.resend_delay * 10000.0
                && let Some(last) = &self.last_packet
            {
                self.last_packet_send_time = io.now_ticks;
                *io.retransmits += 1;
                io.send.push(last.clone());
            }
        } else {
            while let Some(mut packet) = self.outgoing.pop_front() {
                self.local_sequence = (self.local_sequence + 1) % MAX_SEQUENCE;
                packet.set_sequence(self.local_sequence as u16);
                packet.set_channel_id(self.id);
                io.send.push(packet.clone());
                if self.reliable && self.outgoing.is_empty() {
                    if let Some(old) = self.last_packet.replace(packet) {
                        self.bytes -= old.len();
                    }
                    self.last_packet_send_time = io.now_ticks;
                } else if self.reliable {
                    self.bytes -= packet.len();
                }
            }
        }
        if self.reliable && self.must_send_ack {
            self.must_send_ack = false;
            let ack = self
                .ack_packet
                .as_mut()
                .expect("reliable channels have an ack packet");
            ack.set_sequence(self.remote_sequence);
            io.send.push(ack.clone());
        }
        self.last_packet.is_some()
    }

    fn receives_newer(&self, sequence: u16) -> bool {
        let seq = i32::from(sequence);
        seq < MAX_SEQUENCE && relative_sequence(seq, i32::from(self.remote_sequence)) > 0
    }

    /// Typed, off-default reliable-sequenced input. Retain the new body and its generation
    /// lease before acknowledging it. A previously accepted body is never evicted by pressure.
    pub(crate) fn stage_owner_latest(
        &mut self,
        key: ReceiveGeneration,
        sequence: u16,
        body: Box<[u8]>,
        ingress: &mut OrderedOwnerIngress,
    ) -> OrderedHeadResult {
        if !self.reliable || i32::from(sequence) >= MAX_SEQUENCE {
            return OrderedHeadResult::OutsideSlice(body);
        }
        match self.receive_mode {
            ReceiveMode::Legacy => return OrderedHeadResult::OutsideSlice(body),
            ReceiveMode::Owner(bound) if bound != key => {
                return OrderedHeadResult::OutsideSlice(body);
            }
            _ => {}
        }
        if !self.receives_newer(sequence) {
            // The wire ACK is the most recently accepted sequence, not the input's number.
            self.receive_mode = ReceiveMode::Owner(key);
            self.must_send_ack = true;
            return OrderedHeadResult::Duplicate;
        }
        if let Err(body) = ingress.stage_independent_head(key, body, OwnerBatchLayout::Plain) {
            // The existing pending ACK, if any, still refers to remote_sequence.
            return OrderedHeadResult::Deferred(body);
        }
        self.receive_mode = ReceiveMode::Owner(key);
        self.remote_sequence = sequence;
        self.must_send_ack = true;
        OrderedHeadResult::Accepted
    }

    /// Ordinary Sequenced observes newest first, but never acknowledges or owns
    /// a body when the owner FIFO has no spare lossy admission. The caller may
    /// discard that unadmitted body. Advancing newest-seen also suppresses stale
    /// data that arrives after the refused update.
    pub(crate) fn stage_owner_lossy_latest(
        &mut self,
        key: ReceiveGeneration,
        sequence: u16,
        body: Box<[u8]>,
        ingress: &mut OrderedOwnerIngress,
    ) -> OrderedHeadResult {
        if self.reliable || i32::from(sequence) >= MAX_SEQUENCE {
            return OrderedHeadResult::OutsideSlice(body);
        }
        match self.receive_mode {
            ReceiveMode::Legacy => return OrderedHeadResult::OutsideSlice(body),
            ReceiveMode::Owner(bound) if bound != key => {
                return OrderedHeadResult::OutsideSlice(body);
            }
            _ => {}
        }
        self.receive_mode = ReceiveMode::Owner(key);
        if !self.receives_newer(sequence) {
            return OrderedHeadResult::Duplicate;
        }
        self.remote_sequence = sequence;
        match ingress.stage_lossy_head(key, body) {
            Ok(()) => OrderedHeadResult::Accepted,
            Err(body) => OrderedHeadResult::Deferred(body),
        }
    }

    #[cfg(test)]
    pub(crate) fn owner_ack_state(&self) -> (u16, bool) {
        (self.remote_sequence, self.must_send_ack)
    }

    fn process_packet(&mut self, packet: Packet, io: &mut ChannelIo) -> bool {
        if packet.is_fragmented() {
            return false;
        }
        if packet.property() == Some(Property::Ack) {
            if self.reliable
                && self
                    .last_packet
                    .as_ref()
                    .is_some_and(|l| l.sequence() == packet.sequence())
                && let Some(last) = self.last_packet.take()
            {
                self.bytes -= last.len();
            }
            return false;
        }
        if matches!(self.receive_mode, ReceiveMode::Owner(_)) {
            return false;
        }
        self.receive_mode = ReceiveMode::Legacy;
        if self.receives_newer(packet.sequence()) {
            self.remote_sequence = packet.sequence();
            let method = if self.reliable {
                DeliveryMethod::ReliableSequenced
            } else {
                DeliveryMethod::Sequenced
            };
            io.received.push(Received::Direct(packet, method));
        }
        if self.reliable {
            self.must_send_ack = true;
            return true;
        }
        false
    }
}
