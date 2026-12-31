//! `NetManager` / `NetPeer` as a sans-IO state machine: feed it datagrams and time, take
//! datagrams to send and events back out.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::net::SocketAddr;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use sl_metrics::Metrics;

use crate::channel::{Channel, ChannelIo, OrderedHeadResult, Received, ReliableChannel};
use crate::owner_ingress::{
    OrderedFragmentPart, OrderedOwnerIngress, OwnerFragmentLimits, ReceiveGeneration,
};
use crate::packet::{
    CHANNELED_HEADER_SIZE, DeliveryMethod, FRAGMENT_HEADER_SIZE, MAX_CONNECTION_NUMBER,
    MAX_PACKET_SIZE, MTU, PROTOCOL_ID, Packet, Property, read_i32, read_i64, read_u16,
    relative_sequence, verify, write_i32, write_i64, write_u16,
};
use crate::reorder::{ReorderBudget, ReorderUsage};

/// `LiteNetLib.DisconnectReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisconnectReason {
    ConnectionFailed,
    Timeout,
    HostUnreachable,
    NetworkUnreachable,
    RemoteConnectionClose,
    DisconnectPeerCalled,
    ConnectionRejected,
    InvalidProtocol,
    UnknownHost,
    Reconnect,
    PeerToPeerConnection,
    PeerNotFound,
    /// Reliable backlog exceeded a configured limit.
    ReliableQueueOverflow,
}

/// Peer id (`NetPeer.Id`); Mirror's connection id is this plus one.
pub type PeerId = i32;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// An incoming connection request; answer with [`Host::accept`] or [`Host::reject`].
    ConnectionRequest {
        addr: SocketAddr,
        data: Vec<u8>,
        request_id: (i64, u8, i32),
    },
    Connected {
        peer: PeerId,
        addr: SocketAddr,
    },
    Disconnected {
        peer: PeerId,
        reason: DisconnectReason,
        data: Vec<u8>,
    },
    Receive {
        peer: PeerId,
        channel: u8,
        delivery: DeliveryMethod,
        data: Vec<u8>,
    },
}

/// Captures transport identity when the event is emitted, not when a later
/// consumer happens to pop its recyclable raw peer slot. Requests have not
/// acquired a transport generation yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StampedTransportEvent {
    event: Event,
    generation: Option<ReceiveGeneration>,
}

impl StampedTransportEvent {
    fn request(event: Event) -> Self {
        Self {
            event,
            generation: None,
        }
    }

    fn peer(event: Event, generation: ReceiveGeneration) -> Self {
        Self {
            event,
            generation: Some(generation),
        }
    }

    pub fn into_parts(self) -> (Event, Option<ReceiveGeneration>) {
        (self.event, self.generation)
    }
}

/// `NetManager` settings. Defaults are the ones SCP:SL sets on its transport.
#[derive(Clone, Debug)]
pub struct Config {
    /// Number of channel numbers (`ChannelsCount`); SCP:SL uses 6.
    pub channels: u8,
    pub ping_interval_ms: u32,
    pub disconnect_timeout_ms: u32,
    pub reconnect_delay_ms: u32,
    pub max_connect_attempts: u32,
    pub max_fragments: u16,
    /// Resource guards (see [`Limits`]); compatibility of every default under all legitimate
    /// client workloads has not been established.
    pub limits: Limits,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            channels: 6,
            ping_interval_ms: 1000,
            disconnect_timeout_ms: 5000,
            reconnect_delay_ms: 1200,
            max_connect_attempts: 22,
            max_fragments: u16::MAX,
            limits: Limits::default(),
        }
    }
}

impl Config {
    /// Fixed receive book for the gameplay driver, independent of live slot reloads.
    /// Use the old host reorder slot ceiling for *all* queued ordinary units and
    /// the host reassembly ceiling for their combined byte charges. Eight legacy
    /// group credits cover both copies and descriptors of a maximum owner group.
    #[doc(hidden)]
    pub fn owner_ingress_limits(&self) -> crate::OwnerIngressLimits {
        crate::OwnerIngressLimits {
            generations: usize::from(u16::MAX),
            ordinary_units: ReorderBudget::for_ordered_channels(self.channels).host_slots(),
            ordinary_bytes: ReassemblyBudget::for_config(self).per_host.bytes,
            progress_bytes: MTU,
        }
    }
}

/// Defensive resource limits the original transport does not enforce. Every default is far
/// above legitimate traffic (a full 60-slot server's join burst, the largest inventory or
/// SSS payload), so they only trip on abuse or a stuck peer. They are documented in
/// `docs/resource-limits.md`.
#[derive(Clone, Debug)]
pub struct Limits {
    /// Largest reassembled reliable message accepted, bytes. The wire allows
    /// `max_fragments * (MTU - 10)` (~66 MB). The 8 MiB default is below that wire maximum;
    /// the largest legitimate message has not been established exhaustively.
    pub max_reassembled_size: usize,
    /// How long an incomplete fragment assembly may live before it is dropped. A reliable
    /// sender retries missing parts, but severe loss may delay assembly past this timeout.
    pub fragment_timeout_ms: u32,
    /// Most pending (unanswered) connection requests kept at once. Preauth answers each in
    /// well under a millisecond; 4096 covers a join storm far beyond the slot count.
    pub max_pending_requests: usize,
    /// How long a pending connection request may sit unanswered before it is dropped.
    pub pending_request_timeout_ms: u32,
    /// Most datagrams queued for the socket at once (per host). The send tick drains every
    /// frame; 65536 datagrams (~64 MB) is far beyond a full server's per-tick output.
    pub max_transmit_queue: usize,
    /// Most unreliable packets queued per peer before the oldest are dropped. Unreliable
    /// data (movement, voice) is superseded by the next packet, so dropping the backlog is
    /// safe; 4096 covers a long stall.
    pub max_unreliable_queue: usize,
    /// Maximum successful receives, connection resets and interrupted calls combined per
    /// [`UdpHost::poll`]. `WouldBlock` does not consume a slot. Bounds receive work under
    /// floods; 0 means unlimited. Defaults to 4096.
    pub max_receive_per_poll: usize,
    /// Maximum queued and in-flight reliable packet bytes per peer.
    pub max_reliable_bytes_per_peer: usize,
    /// Maximum queued and in-flight reliable packet bytes across the host.
    pub max_reliable_bytes_global: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_reassembled_size: 8 * 1024 * 1024,
            fragment_timeout_ms: 10_000,
            max_pending_requests: 4096,
            pending_request_timeout_ms: 10_000,
            max_transmit_queue: 65_536,
            max_unreliable_queue: 4096,
            max_receive_per_poll: 4096,
            max_reliable_bytes_per_peer: 8 * 1024 * 1024,
            max_reliable_bytes_global: 64 * 1024 * 1024,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectionState {
    Outgoing,
    Connected,
    ShutdownRequested,
    Disconnected,
}

/// `ResendFixedDelay` / `ResendRttMultiplier`.
const RESEND_FIXED_DELAY: f32 = 25.0;
const RESEND_RTT_MULTIPLIER: f32 = 2.1;
const SHUTDOWN_RESEND: Duration = Duration::from_millis(300);
/// Ticks of `DateTime` at the Unix epoch.
const UNIX_EPOCH_TICKS: i64 = 621_355_968_000_000_000;

fn utc_ticks() -> i64 {
    let since = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO);
    UNIX_EPOCH_TICKS + (since.as_nanos() / 100) as i64
}

// An admission credit, not an exact allocator measurement. Account for the retained
// datagram plus a fixed amount per stored part, and cap the number of parts separately.
const REASSEMBLY_PART_OVERHEAD_CREDIT: usize = 64;
const REASSEMBLY_PEER_GROUP_CREDITS: usize = 2;
const REASSEMBLY_HOST_GROUP_CREDITS: usize = 8;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct ReassemblyCharge {
    bytes: usize,
    parts: usize,
}

impl ReassemblyCharge {
    fn checked_sum(self, other: Self) -> Option<Self> {
        Some(Self {
            bytes: self.bytes.checked_add(other.bytes)?,
            parts: self.parts.checked_add(other.parts)?,
        })
    }

    fn within(self, limit: Self) -> bool {
        self.bytes <= limit.bytes && self.parts <= limit.parts
    }

    fn scaled(self, n: usize) -> Self {
        Self {
            bytes: self.bytes.saturating_mul(n),
            parts: self.parts.saturating_mul(n),
        }
    }

    fn release(&mut self, amount: Self) {
        self.bytes -= amount.bytes;
        self.parts -= amount.parts;
    }
}

struct ReassemblyBudget {
    used: ReassemblyCharge,
    per_peer: ReassemblyCharge,
    per_host: ReassemblyCharge,
}

impl ReassemblyBudget {
    fn for_config(config: &Config) -> Self {
        let parts = usize::from(config.max_fragments);
        let overhead =
            CHANNELED_HEADER_SIZE + FRAGMENT_HEADER_SIZE + REASSEMBLY_PART_OVERHEAD_CREDIT;
        let group = ReassemblyCharge {
            bytes: config
                .limits
                .max_reassembled_size
                .saturating_add(parts.saturating_mul(overhead)),
            parts,
        };
        Self {
            used: ReassemblyCharge::default(),
            per_peer: group.scaled(REASSEMBLY_PEER_GROUP_CREDITS),
            per_host: group.scaled(REASSEMBLY_HOST_GROUP_CREDITS),
        }
    }

    fn reserve(&mut self, peer: &mut ReassemblyCharge, amount: ReassemblyCharge) -> bool {
        let Some(next_peer) = peer
            .checked_sum(amount)
            .filter(|sum| sum.within(self.per_peer))
        else {
            return false;
        };
        let Some(next_host) = self
            .used
            .checked_sum(amount)
            .filter(|sum| sum.within(self.per_host))
        else {
            return false;
        };
        *peer = next_peer;
        self.used = next_host;
        true
    }
}

#[derive(Debug)]
struct ReassemblyOverflow;

struct IncomingFragments {
    /// Allocate storage only for fragments actually received, in part order.
    parts: BTreeMap<u16, Packet>,
    total: u16,
    total_size: usize,
    charge: ReassemblyCharge,
    channel_id: u8,
    /// When the first part arrived, for the assembly timeout.
    started: Instant,
}

struct GracefulClose {
    started: Instant,
    last_notice: Instant,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PeerReceiveMode {
    Unassigned,
    Legacy,
    Owner,
}

struct Peer {
    id: PeerId,
    receive_ordinal: u64,
    receive_mode: PeerReceiveMode,
    addr: SocketAddr,
    state: ConnectionState,
    connect_time: i64,
    connection_number: u8,
    remote_id: i32,
    channels: Vec<Option<Channel>>,
    channel_active: Vec<bool>,
    unreliable: Vec<Packet>,
    merge: Vec<u8>,
    merge_pos: usize,
    merge_count: usize,
    ping_packet: Packet,
    pong_packet: Packet,
    ping_send_timer: f32,
    ping_started: Option<Instant>,
    rtt: i32,
    rtt_count: i32,
    avg_rtt: i32,
    rtt_reset_timer: f32,
    resend_delay: f32,
    /// Monotonic activity epoch. A receive can occur long after the previous
    /// poll, so the host-wide timer delta cannot represent this peer's idle age.
    last_packet_at: Option<Instant>,
    connect_timer: f32,
    connect_attempts: u32,
    graceful_close: Option<GracefulClose>,
    connect_request: Option<Packet>,
    connect_accept: Option<Packet>,
    shutdown_packet: Option<Packet>,
    fragment_id: u16,
    fragments: HashMap<u16, IncomingFragments>,
    reassembly_charge: ReassemblyCharge,
    reorder_usage: ReorderUsage,
    was_connected: bool,
}

impl Peer {
    fn new(id: PeerId, addr: SocketAddr, state: ConnectionState, channels: u8) -> Self {
        let mut merge = vec![0u8; MAX_PACKET_SIZE];
        merge[0] = Property::Merged as u8;
        let mut ping_packet = Packet::new(Property::Ping, 0);
        ping_packet.set_sequence(1);
        Self {
            id,
            receive_ordinal: 0,
            receive_mode: PeerReceiveMode::Unassigned,
            addr,
            state,
            connect_time: 0,
            connection_number: 0,
            remote_id: 0,
            channels: (0..channels as usize * 4).map(|_| None).collect(),
            channel_active: vec![false; channels as usize * 4],
            unreliable: Vec::new(),
            merge,
            merge_pos: 0,
            merge_count: 0,
            ping_packet,
            pong_packet: Packet::new(Property::Pong, 0),
            ping_send_timer: 0.0,
            ping_started: None,
            rtt: 0,
            rtt_count: 0,
            avg_rtt: 0,
            rtt_reset_timer: 0.0,
            resend_delay: 27.0,
            last_packet_at: None,
            connect_timer: 0.0,
            connect_attempts: 0,
            graceful_close: None,
            connect_request: None,
            connect_accept: None,
            shutdown_packet: None,
            fragment_id: 0,
            fragments: HashMap::new(),
            reassembly_charge: ReassemblyCharge::default(),
            reorder_usage: ReorderUsage::default(),
            was_connected: false,
        }
    }

    fn note_activity(&mut self, now: Instant) {
        self.last_packet_at = Some(self.last_packet_at.map_or(now, |last| last.max(now)));
    }

    fn generation(&self) -> ReceiveGeneration {
        ReceiveGeneration::new(self.id, self.receive_ordinal)
    }

    fn take_received_group(
        &mut self,
        budget: &mut ReassemblyBudget,
        id: u16,
    ) -> Option<IncomingFragments> {
        let group = self.fragments.remove(&id)?;
        self.reassembly_charge.release(group.charge);
        budget.used.release(group.charge);
        Some(group)
    }

    fn clear_received_groups(&mut self, budget: &mut ReassemblyBudget) {
        self.fragments = HashMap::new();
        budget
            .used
            .release(std::mem::take(&mut self.reassembly_charge));
    }

    fn expire_received_groups(
        &mut self,
        budget: &mut ReassemblyBudget,
        now: Instant,
        timeout: Duration,
    ) -> u64 {
        let retained = &mut self.reassembly_charge;
        let mut expired = 0;
        self.fragments.retain(|_, group| {
            if now.saturating_duration_since(group.started) < timeout {
                return true;
            }
            retained.release(group.charge);
            budget.used.release(group.charge);
            expired += 1;
            false
        });
        expired
    }

    fn acknowledge_shutdown(&mut self) {
        if self.state == ConnectionState::ShutdownRequested {
            self.state = ConnectionState::Disconnected;
        }
    }

    fn reliable_bytes(&self) -> usize {
        self.channels
            .iter()
            .flatten()
            .map(Channel::reliable_bytes)
            .sum()
    }

    fn update_round_trip_time(&mut self, rtt: i32) {
        self.rtt += rtt;
        self.rtt_count += 1;
        self.avg_rtt = self.rtt / self.rtt_count;
        self.resend_delay = RESEND_FIXED_DELAY + self.avg_rtt as f32 * RESEND_RTT_MULTIPLIER;
    }

    /// `SendUserData`: small packets are merged into one datagram. `queue` enforces the
    /// host's transmit-queue bound on each datagram produced.
    fn send_user_data(&mut self, mut packet: Packet, queue: &mut impl FnMut(SocketAddr, Vec<u8>)) {
        packet.set_connection_number(self.connection_number);
        let needed = 1 + packet.len() + 2;
        if needed + 20 >= MTU {
            queue(self.addr, packet.0);
            return;
        }
        if self.merge_pos + needed > MTU {
            self.send_merged(queue);
        }
        write_u16(&mut self.merge, self.merge_pos + 1, packet.len() as u16);
        self.merge[self.merge_pos + 3..self.merge_pos + 3 + packet.len()]
            .copy_from_slice(&packet.0);
        self.merge_pos += packet.len() + 2;
        self.merge_count += 1;
    }

    fn send_merged(&mut self, queue: &mut impl FnMut(SocketAddr, Vec<u8>)) {
        if self.merge_count == 0 {
            return;
        }
        let data = if self.merge_count > 1 {
            // The outer datagram is validated before its inner packets. Reconnects
            // (including preauth challenge retries) can use a nonzero connection number.
            self.merge[0] = (self.merge[0] & 0x9F) | (self.connection_number << 5);
            self.merge[..1 + self.merge_pos].to_vec()
        } else {
            self.merge[3..3 + self.merge_pos - 2].to_vec()
        };
        queue(self.addr, data);
        self.merge_pos = 0;
        self.merge_count = 0;
    }

    fn channel(&mut self, idx: u8) -> &mut Channel {
        self.channels[idx as usize].get_or_insert_with(|| Channel::new(idx))
    }
}

/// A fresh owner-driven UDP host may install this private decoded receive book.
struct OwnerWirePreview {
    // While moved into a host operation, an absent book must never mean legacy.
    ingress: Option<OrderedOwnerIngress>,
}

/// A LiteNetLib host (server and/or client), sans IO.
pub struct Host {
    config: Config,
    owner_wire_preview: Option<OwnerWirePreview>,
    start: Instant,
    /// Monotonic owner time for local close grace and retries, not peer activity.
    close_clock: Instant,
    last_update: Option<Instant>,
    peers: Vec<Option<Peer>>,
    by_addr: HashMap<SocketAddr, PeerId>,
    free_ids: VecDeque<PeerId>,
    next_id: PeerId,
    next_receive_ordinal: u64,
    /// Pending connection requests (`_requestsDict`): addr -> (time, number, remote id, arrival).
    requests: HashMap<SocketAddr, (i64, u8, i32, Instant)>,
    transmit: VecDeque<(SocketAddr, Vec<u8>)>,
    /// Total bytes currently in `transmit`, maintained incrementally so the queue bound is
    /// O(1) to check (the queue can hold tens of thousands of datagrams).
    transmit_bytes: usize,
    reliable_bytes: usize,
    reassembly_budget: ReassemblyBudget,
    reorder_budget: ReorderBudget,
    reliable_discarded_bytes: u64,
    effective_acks: u64,
    reliable_retransmits: u64,
    events: VecDeque<StampedTransportEvent>,
    metrics: Option<std::sync::Arc<Metrics>>,
}

impl Host {
    pub fn new(config: Config) -> Self {
        Self::new_inner(config, None)
    }

    pub(super) fn with_owner_ingress(config: Config, ingress: OrderedOwnerIngress) -> Self {
        Self::new_inner(config, Some(ingress))
    }

    fn new_inner(config: Config, ingress: Option<OrderedOwnerIngress>) -> Self {
        let reassembly_budget = ReassemblyBudget::for_config(&config);
        let reorder_budget = ReorderBudget::for_ordered_channels(config.channels);
        let start = Instant::now();
        Self {
            config,
            owner_wire_preview: ingress.map(|ingress| OwnerWirePreview {
                ingress: Some(ingress),
            }),
            start,
            close_clock: start,
            last_update: None,
            peers: Vec::new(),
            by_addr: HashMap::new(),
            free_ids: VecDeque::new(),
            next_id: 0,
            next_receive_ordinal: 0,
            requests: HashMap::new(),
            transmit: VecDeque::new(),
            transmit_bytes: 0,
            reliable_bytes: 0,
            reassembly_budget,
            reorder_budget,
            reliable_discarded_bytes: 0,
            effective_acks: 0,
            reliable_retransmits: 0,
            events: VecDeque::new(),
            metrics: None,
        }
    }

    /// Attaches the metric registry (transport counters; off unless the registry is enabled).
    pub fn set_metrics(&mut self, metrics: std::sync::Arc<Metrics>) {
        self.metrics = Some(metrics);
    }

    /// The host configuration (limits, channels, timeouts).
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// Whether this exact request still occupies the address's pending slot.
    pub fn request_is_current(&self, addr: SocketAddr, request_id: (i64, u8, i32)) -> bool {
        self.requests
            .get(&addr)
            .is_some_and(|(time, number, remote, _)| (*time, *number, *remote) == request_id)
    }

    /// Remove an unanswered request so its sender can retry after replacement.
    pub fn discard_request(&mut self, addr: SocketAddr) {
        self.requests.remove(&addr);
    }
    /// Pending unanswered connection requests (`_requestsDict`).
    pub fn pending_requests(&self) -> usize {
        self.requests.len()
    }

    /// Datagrams queued for the socket, and their total size.
    pub fn transmit_queue(&self) -> (usize, usize) {
        (self.transmit.len(), self.transmit_bytes)
    }

    /// ACK packets that released reliable bytes and retries scheduled by the channel.
    /// Neither counter confirms delivery to the application or a successful socket write.
    pub fn reliable_activity(&self) -> (u64, u64) {
        (self.effective_acks, self.reliable_retransmits)
    }

    /// Queued and in-flight reliable bytes across all peers.
    pub fn reliable_bytes(&self) -> usize {
        self.reliable_bytes
    }

    /// Reliable queue charges discarded on peer teardown, including packet headers.
    pub fn reliable_discarded_bytes(&self) -> u64 {
        self.reliable_discarded_bytes
    }

    /// Queued and in-flight reliable bytes for a peer.
    pub fn peer_reliable_bytes(&self, peer: PeerId) -> Option<usize> {
        self.peer_ref(peer).map(Peer::reliable_bytes)
    }

    /// The largest per-peer reliable backlog (queued plus in flight). One pass over the peer
    /// slots; used by the Monitor gauge to expose a slow peer before it reaches the budget.
    pub fn max_peer_reliable_bytes(&self) -> usize {
        self.peers
            .iter()
            .flatten()
            .map(Peer::reliable_bytes)
            .max()
            .unwrap_or(0)
    }

    /// Next datagram to send.
    pub fn poll_transmit(&mut self) -> Option<(SocketAddr, Vec<u8>)> {
        let out = self.transmit.pop_front();
        if let Some((_, data)) = &out {
            self.transmit_bytes = self.transmit_bytes.saturating_sub(data.len());
            if let Some(m) = &self.metrics {
                m.datagrams_out.inc();
                m.bytes_out.add(data.len() as u64);
            }
        }
        out
    }

    /// Queues a datagram, enforcing the transmit-queue bound. Over the limit the datagram is
    /// dropped (counted) rather than growing the queue without bound; reliable data is resent
    /// by its channel, so a dropped batch recovers on the next resend.
    fn queue_transmit(&mut self, to: SocketAddr, data: Vec<u8>) {
        if self.transmit.len() >= self.config.limits.max_transmit_queue {
            if let Some(m) = &self.metrics {
                m.send_queue_drops.inc();
            }
            return;
        }
        self.transmit_bytes += data.len();
        self.transmit.push_back((to, data));
    }

    pub fn poll_event(&mut self) -> Option<Event> {
        self.poll_stamped_event().map(|stamped| stamped.event)
    }

    /// The same queue and order as `poll_event`, with the emission-time
    /// generation still attached. Popping a record consumes it exactly once.
    pub fn poll_stamped_event(&mut self) -> Option<StampedTransportEvent> {
        self.events.pop_front()
    }

    pub fn peer_state(&self, peer: PeerId) -> Option<ConnectionState> {
        self.peer_ref(peer).map(|p| p.state)
    }

    pub fn peer_addr(&self, peer: PeerId) -> Option<SocketAddr> {
        self.peer_ref(peer).map(|p| p.addr)
    }

    /// Average round trip time in milliseconds.
    pub fn round_trip_time(&self, peer: PeerId) -> Option<i32> {
        self.peer_ref(peer).map(|p| p.avg_rtt)
    }

    fn peer_ref(&self, peer: PeerId) -> Option<&Peer> {
        self.peers.get(peer as usize).and_then(Option::as_ref)
    }

    fn advance_close_clock(&mut self, observed: Instant) -> Instant {
        self.close_clock = self.close_clock.max(observed);
        self.close_clock
    }

    fn ticks(&self, now: Instant) -> i64 {
        (now.saturating_duration_since(self.start).as_nanos() / 100) as i64
    }

    fn next_peer_id(&mut self) -> PeerId {
        self.free_ids.pop_front().unwrap_or_else(|| {
            self.next_id += 1;
            self.next_id - 1
        })
    }

    fn add_peer(&mut self, mut peer: Peer) {
        // Directly added peers start idle accounting at their local creation.
        // Accept can already provide the newer real request/owner observation.
        peer.last_packet_at.get_or_insert(self.close_clock);
        self.next_receive_ordinal = self
            .next_receive_ordinal
            .checked_add(1)
            .expect("receive generation space exhausted");
        peer.receive_ordinal = self.next_receive_ordinal;
        let id = peer.id as usize;
        if self.peers.len() <= id {
            self.peers.resize_with(id + 1, || None);
        }
        self.by_addr.insert(peer.addr, peer.id);
        self.peers[id] = Some(peer);
    }

    fn remove_peer(&mut self, id: PeerId) {
        if let Some(mut peer) = self.peers.get_mut(id as usize).and_then(Option::take) {
            peer.clear_received_groups(&mut self.reassembly_budget);
            self.reorder_budget.release_peer(&mut peer.reorder_usage);
            self.reliable_discarded_bytes = self
                .reliable_discarded_bytes
                .saturating_add(peer.reliable_bytes() as u64);
            self.reliable_bytes -= peer.reliable_bytes();
            if self.by_addr.get(&peer.addr) == Some(&id) {
                self.by_addr.remove(&peer.addr);
            }
            self.free_ids.push_back(id);
        }
    }

    /// The stable identity must be captured before the recyclable transport id is reused.
    pub fn receive_generation(&self, peer: PeerId) -> Option<ReceiveGeneration> {
        let peer = self.peer_ref(peer)?;
        (peer.state == ConnectionState::Connected).then(|| peer.generation())
    }

    /// No caller can change a host's receive mode through this observer.
    pub fn has_scoped_owner_book(&self) -> bool {
        self.owner_wire_preview.is_some()
    }

    /// Borrow only the already installed transport book. Hosts made by the
    /// normal constructor have no book; this never selects a receive mode.
    pub fn scoped_owner_book_mut(&mut self) -> Option<&mut OrderedOwnerIngress> {
        self.owner_wire_preview.as_mut()?.ingress.as_mut()
    }

    /// Bind only an emission-stamped generation that is still the live slot.
    /// The same book prevents opening a raw slot while its old owner is draining.
    pub fn open_current_owner_generation(&mut self, key: ReceiveGeneration) -> bool {
        if self.receive_generation(key.peer()) != Some(key) {
            return false;
        }
        self.scoped_owner_book_mut()
            .is_some_and(|ingress| ingress.open_current_transport(key))
    }

    /// Typed transport-side port for a verified plain channel-0 ordered body. Not called by
    /// the default UDP driver: other reliable forms must share the same ownership first.
    pub fn stage_owner_ordered_head(
        &mut self,
        key: ReceiveGeneration,
        sequence: u16,
        body: Box<[u8]>,
        ingress: &mut OrderedOwnerIngress,
    ) -> OrderedHeadResult {
        if body.len() > MTU - CHANNELED_HEADER_SIZE {
            return OrderedHeadResult::OutsideSlice(body);
        }
        self.with_owner_ordered(key, body, |channel, body| {
            channel.stage_owner_ordered_head(key, sequence, body, ingress)
        })
    }

    /// A verified channel-0 ReliableMerged body. This port is off default; the
    /// Channel checks the whole compound before any owning ACK.
    pub fn stage_owner_ordered_merged(
        &mut self,
        key: ReceiveGeneration,
        sequence: u16,
        body: Box<[u8]>,
        ingress: &mut OrderedOwnerIngress,
    ) -> OrderedHeadResult {
        if body.len() > MTU - CHANNELED_HEADER_SIZE {
            return OrderedHeadResult::OutsideSlice(body);
        }
        self.with_owner_ordered(key, body, |channel, body| {
            channel.stage_owner_ordered_merged(key, sequence, body, ingress)
        })
    }

    /// Verified unfragmented ReliableUnordered plain or ReliableMerged data from the
    /// given transport channel; the default Mirror mapping uses channel 4.
    /// The raw port must still route fragmented input separately.
    pub fn stage_owner_reliable_unordered(
        &mut self,
        key: ReceiveGeneration,
        channel: u8,
        sequence: u16,
        body: Box<[u8]>,
        merged: bool,
        ingress: &mut OrderedOwnerIngress,
    ) -> OrderedHeadResult {
        let Some(id) = channel
            .checked_mul(4)
            .and_then(|index| index.checked_add(DeliveryMethod::ReliableUnordered as u8))
        else {
            return OrderedHeadResult::OutsideSlice(body);
        };
        if body.len() > MTU - CHANNELED_HEADER_SIZE {
            return OrderedHeadResult::OutsideSlice(body);
        }
        self.with_owner_channel(key, id, body, |channel, body| {
            let Channel::Reliable(channel) = channel else {
                unreachable!("reliable-unordered slot");
            };
            channel.stage_owner_unordered(key, sequence, body, merged, ingress)
        })
    }

    /// Independently fragmented ReliableUnordered on a configured channel. Its
    /// first retained part may be any valid index. This port is off by default.
    pub fn stage_owner_reliable_unordered_fragment(
        &mut self,
        key: ReceiveGeneration,
        channel: u8,
        sequence: u16,
        part: OrderedFragmentPart,
        body: Box<[u8]>,
        ingress: &mut OrderedOwnerIngress,
    ) -> OrderedHeadResult {
        let Some(id) = channel
            .checked_mul(4)
            .and_then(|index| index.checked_add(DeliveryMethod::ReliableUnordered as u8))
        else {
            return OrderedHeadResult::OutsideSlice(body);
        };
        let Some(limits) = self.owner_fragment_limits(part, body.len(), Instant::now()) else {
            return OrderedHeadResult::OutsideSlice(body);
        };
        self.stage_owner_fragment_for_channel(key, id, sequence, (part, limits), body, ingress)
    }

    /// Verified, unfragmented ReliableSequenced on the supplied transport channel.
    /// The normal Mirror mapping uses channel 3. No default driver selects this port.
    pub fn stage_owner_reliable_sequenced(
        &mut self,
        key: ReceiveGeneration,
        channel: u8,
        sequence: u16,
        body: Box<[u8]>,
        ingress: &mut OrderedOwnerIngress,
    ) -> OrderedHeadResult {
        let Some(id) = channel
            .checked_mul(4)
            .and_then(|index| index.checked_add(DeliveryMethod::ReliableSequenced as u8))
        else {
            return OrderedHeadResult::OutsideSlice(body);
        };
        if body.len() > MTU - CHANNELED_HEADER_SIZE {
            return OrderedHeadResult::OutsideSlice(body);
        }
        self.with_owner_channel(key, id, body, |channel, body| {
            let Channel::Sequenced(channel) = channel else {
                unreachable!("reliable-sequenced slot");
            };
            channel.stage_owner_latest(key, sequence, body, ingress)
        })
    }

    /// A verified channel-0 fragment at the same ordered frontier. This off-default
    /// port handles only one contiguous group; it never accepts a held or merged input.
    pub fn stage_owner_ordered_fragment(
        &mut self,
        key: ReceiveGeneration,
        sequence: u16,
        part: OrderedFragmentPart,
        body: Box<[u8]>,
        ingress: &mut OrderedOwnerIngress,
    ) -> OrderedHeadResult {
        self.stage_owner_ordered_fragment_at(key, sequence, part, body, ingress, Instant::now())
    }

    pub fn stage_owner_ordered_fragment_at(
        &mut self,
        key: ReceiveGeneration,
        sequence: u16,
        part: OrderedFragmentPart,
        body: Box<[u8]>,
        ingress: &mut OrderedOwnerIngress,
        observed: Instant,
    ) -> OrderedHeadResult {
        let Some(limits) = self.owner_fragment_limits(part, body.len(), observed) else {
            return OrderedHeadResult::OutsideSlice(body);
        };
        self.stage_owner_fragment_for_channel(
            key,
            DeliveryMethod::ReliableOrdered as u8,
            sequence,
            (part, limits),
            body,
            ingress,
        )
    }

    fn stage_owner_fragment_for_channel(
        &mut self,
        key: ReceiveGeneration,
        id: u8,
        sequence: u16,
        fragment: (OrderedFragmentPart, OwnerFragmentLimits),
        body: Box<[u8]>,
        ingress: &mut OrderedOwnerIngress,
    ) -> OrderedHeadResult {
        let (part, limits) = fragment;
        let result = self.with_owner_channel(key, id, body, |channel, body| match channel {
            Channel::Reliable(channel) if id % 4 == DeliveryMethod::ReliableOrdered as u8 => {
                channel.stage_owner_fragment_part(key, sequence, part, body, limits, ingress)
            }
            Channel::Reliable(channel) if id % 4 == DeliveryMethod::ReliableUnordered as u8 => {
                channel.stage_owner_unordered_fragment(key, sequence, part, body, limits, ingress)
            }
            _ => OrderedHeadResult::OutsideSlice(body),
        });
        if result == OrderedHeadResult::Accepted {
            ingress.publish_owner_frontier(key);
        }
        result
    }

    fn owner_fragment_limits(
        &mut self,
        part: OrderedFragmentPart,
        length: usize,
        observed: Instant,
    ) -> Option<OwnerFragmentLimits> {
        let part_bytes = MTU - CHANNELED_HEADER_SIZE - FRAGMENT_HEADER_SIZE;
        if part.total > self.config.max_fragments || length > part_bytes {
            return None;
        }
        Some(OwnerFragmentLimits {
            part_bytes,
            message_bytes: self.config.limits.max_reassembled_size,
            // Same per-peer group-count ceiling as the legacy reassembler, including
            // any completed receipts still parked in this generation's frontier.
            groups_per_generation: 32 * usize::from(self.config.channels) * 2,
            timeout: Duration::from_millis(self.config.limits.fragment_timeout_ms.into()),
            observed: self.advance_close_clock(observed),
        })
    }

    /// Called when transport timeout or disconnect has actually made the captured
    /// generation terminal. Releasing only its incomplete assembly is safe then;
    /// already-complete owner data still has to drain and close in order.
    pub fn finish_owner_transport(
        &self,
        key: ReceiveGeneration,
        ingress: &mut OrderedOwnerIngress,
    ) -> bool {
        if self.peer_ref(key.peer()).is_some_and(|peer| {
            peer.generation() == key
                && matches!(
                    peer.state,
                    ConnectionState::Connected | ConnectionState::Outgoing
                )
        }) {
            return false;
        }
        ingress.transport_terminal(key)
    }

    fn with_owner_ordered(
        &mut self,
        key: ReceiveGeneration,
        body: Box<[u8]>,
        stage: impl FnOnce(&mut ReliableChannel, Box<[u8]>) -> OrderedHeadResult,
    ) -> OrderedHeadResult {
        self.with_owner_channel(
            key,
            DeliveryMethod::ReliableOrdered as u8,
            body,
            |channel, body| {
                let Channel::Reliable(channel) = channel else {
                    unreachable!("channel-0 ordered slot");
                };
                stage(channel, body)
            },
        )
    }

    fn with_owner_channel(
        &mut self,
        key: ReceiveGeneration,
        id: u8,
        body: Box<[u8]>,
        stage: impl FnOnce(&mut Channel, Box<[u8]>) -> OrderedHeadResult,
    ) -> OrderedHeadResult {
        if self.receive_generation(key.peer()) != Some(key) {
            return OrderedHeadResult::OutsideSlice(body);
        }
        let peer = self.peers[key.peer() as usize].as_mut().unwrap();
        let idx = usize::from(id);
        if idx >= peer.channels.len()
            || !peer.fragments.is_empty()
            || peer.receive_mode == PeerReceiveMode::Legacy
        {
            return OrderedHeadResult::OutsideSlice(body);
        }
        let channel = peer.channels[idx].get_or_insert_with(|| Channel::new(id));
        let result = stage(channel, body);
        if matches!(
            result,
            OrderedHeadResult::Accepted | OrderedHeadResult::Duplicate
        ) {
            peer.receive_mode = PeerReceiveMode::Owner;
            peer.channel_active[idx] = true;
        }
        result
    }

    /// Starts connecting to `addr` with `data` as the connection request payload.
    pub fn connect(&mut self, addr: SocketAddr, data: &[u8]) -> Option<PeerId> {
        if self.requests.contains_key(&addr) {
            return None;
        }
        let mut connection_number = 0;
        if let Some(&id) = self.by_addr.get(&addr) {
            let existing = self.peers[id as usize].as_ref().unwrap();
            if matches!(
                existing.state,
                ConnectionState::Outgoing | ConnectionState::Connected
            ) {
                return Some(id);
            }
            connection_number = (existing.connection_number + 1) % MAX_CONNECTION_NUMBER;
            self.remove_peer(id);
        }
        let id = self.next_peer_id();
        let mut peer = Peer::new(id, addr, ConnectionState::Outgoing, self.config.channels);
        peer.connect_time = utc_ticks();
        peer.connection_number = connection_number;
        let address = socket_address_bytes(addr);
        let mut request = Packet::new(Property::ConnectRequest, data.len() + address.len());
        write_i32(&mut request.0, 1, PROTOCOL_ID);
        write_i64(&mut request.0, 5, peer.connect_time);
        write_i32(&mut request.0, 13, id);
        request.0[17] = address.len() as u8;
        request.0[18..18 + address.len()].copy_from_slice(&address);
        request.0[18 + address.len()..].copy_from_slice(data);
        request.set_connection_number(connection_number);
        self.queue_transmit(addr, request.0.clone());
        peer.connect_request = Some(request);
        self.add_peer(peer);
        Some(id)
    }

    /// Accepts a pending request from `addr` (`ConnectionRequest.Accept`).
    pub fn accept(&mut self, addr: SocketAddr) -> Option<PeerId> {
        let (time, number, remote_id, arrived) = self.requests.remove(&addr)?;
        if let Some(&id) = self.by_addr.get(&addr) {
            return Some(id);
        }
        let id = self.next_peer_id();
        let mut peer = Peer::new(id, addr, ConnectionState::Connected, self.config.channels);
        peer.note_activity(self.close_clock.max(arrived));
        peer.connect_time = time;
        peer.connection_number = number;
        peer.remote_id = remote_id;
        peer.was_connected = true;
        let mut accept = Packet::new(Property::ConnectAccept, 0);
        write_i64(&mut accept.0, 1, time);
        accept.0[9] = number;
        write_i32(&mut accept.0, 11, id);
        self.queue_transmit(addr, accept.0.clone());
        peer.connect_accept = Some(accept);
        self.add_peer(peer);
        let generation = self
            .receive_generation(id)
            .expect("new accepted transport peer");
        self.events.push_back(StampedTransportEvent::peer(
            Event::Connected { peer: id, addr },
            generation,
        ));
        Some(id)
    }

    /// Rejects a pending request. `force` sends a single Disconnect without keeping any state
    /// (`RejectForce`); otherwise a short-lived peer repeats it until acknowledged (`Reject`).
    pub fn reject(&mut self, addr: SocketAddr, data: &[u8], force: bool) {
        let Some((time, number, _, _)) = self.requests.remove(&addr) else {
            return;
        };
        if force {
            if !data.is_empty() {
                let mut p = Packet::new(Property::Disconnect, data.len());
                p.set_connection_number(number);
                write_i64(&mut p.0, 1, time);
                if p.len() < MTU {
                    p.0[9..].copy_from_slice(data);
                }
                self.queue_transmit(addr, p.0);
            }
            return;
        }
        if self.by_addr.contains_key(&addr) {
            return;
        }
        let id = self.next_peer_id();
        let mut peer = Peer::new(id, addr, ConnectionState::Connected, self.config.channels);
        peer.connect_time = time;
        peer.connection_number = number;
        self.add_peer(peer);
        self.shutdown(id, data, false, Instant::now());
    }

    /// Queue data only to the still-live transport generation chosen by the owner.
    pub fn send_generation(
        &mut self,
        generation: ReceiveGeneration,
        channel: u8,
        delivery: DeliveryMethod,
        data: &[u8],
    ) -> Result<(), SendError> {
        if self.receive_generation(generation.peer()) != Some(generation) {
            return Err(SendError::NotConnected);
        }
        self.send(generation.peer(), channel, delivery, data)
    }

    /// Queues `data` to a connected peer.
    pub fn send(
        &mut self,
        peer: PeerId,
        channel: u8,
        delivery: DeliveryMethod,
        data: &[u8],
    ) -> Result<(), SendError> {
        let max_fragments = self.config.max_fragments;
        let channels = self.config.channels;
        let max_unreliable = self.config.limits.max_unreliable_queue;
        let peer_limit = self.config.limits.max_reliable_bytes_per_peer;
        let global_limit = self.config.limits.max_reliable_bytes_global;
        let peer_id = peer;
        let peer = self
            .peers
            .get_mut(peer as usize)
            .and_then(Option::as_mut)
            .ok_or(SendError::NotConnected)?;
        if peer.state != ConnectionState::Connected || channel >= channels {
            return Err(SendError::NotConnected);
        }
        if delivery == DeliveryMethod::Unreliable {
            if data.len() + 1 > MTU {
                return Err(SendError::TooBig);
            }
            // Unreliable data (movement, voice) is superseded by the next packet; over the
            // bound, drop the oldest backlog rather than grow it without limit.
            if max_unreliable == 0 {
                return Ok(());
            }
            while peer.unreliable.len() >= max_unreliable {
                peer.unreliable.remove(0);
                if let Some(m) = &self.metrics {
                    m.send_queue_drops.inc();
                }
            }
            let mut p = Packet::new(Property::Unreliable, data.len());
            p.0[1..].copy_from_slice(data);
            peer.unreliable.push(p);
            return Ok(());
        }
        let idx = channel * 4 + delivery as u8;
        let header = CHANNELED_HEADER_SIZE;
        let reliable = delivery != DeliveryMethod::Sequenced;
        let fragment_count = if data.len() > MTU - header {
            if !matches!(
                delivery,
                DeliveryMethod::ReliableOrdered | DeliveryMethod::ReliableUnordered
            ) {
                return Err(SendError::TooBig);
            }
            let count = data.len().div_ceil(MTU - header - FRAGMENT_HEADER_SIZE);
            if count > max_fragments as usize {
                return Err(SendError::TooBig);
            }
            count
        } else {
            1
        };
        let charge = data
            .len()
            .checked_add(fragment_count * header)
            .and_then(|n| {
                n.checked_add(if fragment_count > 1 {
                    fragment_count * FRAGMENT_HEADER_SIZE
                } else {
                    0
                })
            })
            .ok_or(SendError::TooBig)?;
        if reliable
            && (charge > peer_limit.saturating_sub(peer.reliable_bytes())
                || charge > global_limit.saturating_sub(self.reliable_bytes))
        {
            if let Some(metrics) = &self.metrics {
                metrics.reliable_queue_overflows.inc();
            }
            self.disconnect_peer(
                peer_id,
                DisconnectReason::ReliableQueueOverflow,
                false,
                &[],
                Vec::new(),
            );
            return Err(SendError::ReliableQueueFull);
        }
        if reliable {
            self.reliable_bytes += charge;
        }
        if fragment_count > 1 {
            let per_fragment = MTU - header - FRAGMENT_HEADER_SIZE;
            peer.fragment_id = peer.fragment_id.wrapping_add(1);
            let fragment_id = peer.fragment_id;
            for (part, chunk) in data.chunks(per_fragment).enumerate() {
                let mut p = Packet::new(Property::Channeled, FRAGMENT_HEADER_SIZE + chunk.len());
                p.set_fragment(fragment_id, part as u16, fragment_count as u16);
                p.0[header + FRAGMENT_HEADER_SIZE..].copy_from_slice(chunk);
                peer.channel(idx).add_to_queue(p);
            }
        } else {
            let mut p = Packet::new(Property::Channeled, data.len());
            p.0[header..].copy_from_slice(data);
            peer.channel(idx).add_to_queue(p);
        }
        peer.channel_active[idx as usize] = true;
        Ok(())
    }

    /// Close only the live transport generation addressed by the owner, never
    /// whatever connection now happens to use its old raw peer slot.
    pub fn disconnect_generation(&mut self, generation: ReceiveGeneration, data: &[u8]) -> bool {
        if self.receive_generation(generation.peer()) != Some(generation) {
            return false;
        }
        self.disconnect(generation.peer(), data);
        true
    }

    /// Gracefully disconnects a peer (`DisconnectPeer`), sending `data` with the Disconnect.
    pub fn disconnect(&mut self, peer: PeerId, data: &[u8]) {
        self.disconnect_peer(
            peer,
            DisconnectReason::DisconnectPeerCalled,
            false,
            data,
            Vec::new(),
        );
    }

    fn disconnect_peer(
        &mut self,
        id: PeerId,
        reason: DisconnectReason,
        force: bool,
        data: &[u8],
        event_data: Vec<u8>,
    ) {
        self.disconnect_peer_at(id, reason, force, data, event_data, Instant::now());
    }

    fn disconnect_peer_at(
        &mut self,
        id: PeerId,
        reason: DisconnectReason,
        force: bool,
        data: &[u8],
        event_data: Vec<u8>,
        observed: Instant,
    ) {
        let generation = self.peer_ref(id).map(Peer::generation);
        if !self.shutdown(id, data, force, observed) {
            return;
        }
        self.events.push_back(StampedTransportEvent::peer(
            Event::Disconnected {
                peer: id,
                reason,
                data: event_data,
            },
            generation.expect("successful shutdown belongs to an allocated peer"),
        ));
    }

    /// `LiteNetPeer.Shutdown`; returns false when the peer was already shut down.
    fn shutdown(&mut self, id: PeerId, data: &[u8], force: bool, observed: Instant) -> bool {
        let close_now = self.advance_close_clock(observed);
        let Some(peer) = self.peers.get_mut(id as usize).and_then(Option::as_mut) else {
            return false;
        };
        if matches!(
            peer.state,
            ConnectionState::Disconnected | ConnectionState::ShutdownRequested
        ) {
            return false;
        }
        self.reliable_discarded_bytes = self
            .reliable_discarded_bytes
            .saturating_add(peer.reliable_bytes() as u64);
        self.reliable_bytes -= peer.reliable_bytes();
        peer.channels.iter_mut().for_each(|channel| *channel = None);
        peer.channel_active.fill(false);
        self.reorder_budget.release_peer(&mut peer.reorder_usage);
        peer.clear_received_groups(&mut self.reassembly_budget);
        if force {
            peer.state = ConnectionState::Disconnected;
            return true;
        }
        peer.note_activity(close_now);
        let mut p = Packet::new(Property::Disconnect, data.len());
        p.set_connection_number(peer.connection_number);
        write_i64(&mut p.0, 1, peer.connect_time);
        if p.len() < MTU {
            p.0[9..].copy_from_slice(data);
        }
        peer.state = ConnectionState::ShutdownRequested;
        peer.graceful_close = Some(GracefulClose {
            started: close_now,
            last_notice: close_now,
        });
        let addr = peer.addr;
        peer.shutdown_packet = Some(p.clone());
        self.queue_transmit(addr, p.0);
        true
    }

    fn close_on_reassembly_overflow(&mut self, id: PeerId, now: Instant) {
        // This is the same terminal reliable-overflow path as outbound admission.
        // Frames may already have reached the channel's ACK window; clear that
        // channel before the send tick instead of silently continuing the stream.
        self.disconnect_peer_at(
            id,
            DisconnectReason::ReliableQueueOverflow,
            false,
            &[],
            Vec::new(),
            now,
        );
    }

    fn accepts_datagram_size(size: usize) -> bool {
        size <= MAX_PACKET_SIZE
    }

    fn accepts_merged_member(property: Property) -> bool {
        property != Property::Merged
    }

    /// Handles one received datagram.
    pub fn receive(&mut self, from: SocketAddr, data: &[u8], now: Instant) {
        #[cfg(feature = "profiling")]
        let _span = sl_profiling::begin(sl_profiling::scopes::NET_RECEIVE);
        if let Some(m) = &self.metrics {
            m.datagrams_in.inc();
            m.bytes_in.add(data.len() as u64);
        }
        // A source port of 0 is not a routable reply target: the OS rejects a send to it and
        // would crash the owner. Such a datagram can only be spoofed, so drop it before a peer
        // is ever created for it.
        if from.port() == 0 || !Self::accepts_datagram_size(data.len()) || !verify(data) {
            return;
        }
        let packet = Packet(data.to_vec());
        let property = packet.property().expect("verified");
        match property {
            Property::ConnectRequest => {
                if read_i32(data, 1) != PROTOCOL_ID {
                    self.queue_transmit(from, vec![Property::InvalidProtocol as u8]);
                    return;
                }
            }
            Property::Broadcast | Property::UnconnectedMessage | Property::NatMessage => return,
            _ => {}
        }
        let peer_id = self.by_addr.get(&from).copied();
        match property {
            Property::ConnectRequest => self.on_connect_request(from, peer_id, &packet, now),
            Property::PeerNotFound => {
                if let Some(id) = peer_id {
                    let peer = self.peers[id as usize].as_ref().unwrap();
                    if peer.state == ConnectionState::Connected
                        && packet.len() == 2
                        && packet.0[1] == 1
                    {
                        self.disconnect_peer(
                            id,
                            DisconnectReason::PeerNotFound,
                            true,
                            &[],
                            Vec::new(),
                        );
                    }
                } else if packet.len() > 1 {
                    self.queue_transmit(from, vec![Property::PeerNotFound as u8, 1]);
                }
            }
            Property::InvalidProtocol => {
                if let Some(id) = peer_id
                    && self.peers[id as usize].as_ref().unwrap().state == ConnectionState::Outgoing
                {
                    self.disconnect_peer(
                        id,
                        DisconnectReason::InvalidProtocol,
                        true,
                        &[],
                        Vec::new(),
                    );
                }
            }
            Property::Disconnect => {
                if let Some(id) = peer_id {
                    let peer = self.peers[id as usize].as_ref().unwrap();
                    let matches = matches!(
                        peer.state,
                        ConnectionState::Connected | ConnectionState::Outgoing
                    ) && packet.len() >= 9
                        && read_i64(data, 1) == peer.connect_time
                        && packet.connection_number() == peer.connection_number;
                    if matches {
                        let reason = if peer.state == ConnectionState::Connected {
                            DisconnectReason::RemoteConnectionClose
                        } else {
                            DisconnectReason::ConnectionRejected
                        };
                        self.disconnect_peer(id, reason, true, &[], data[9..].to_vec());
                    }
                }
                self.queue_transmit(from, vec![Property::ShutdownOk as u8]);
            }
            Property::ConnectAccept => {
                let Some(id) = peer_id else { return };
                if packet.len() != 15
                    || packet.0[9] >= MAX_CONNECTION_NUMBER
                    || packet.0[10] > 1
                    || read_i32(data, 11) < 0
                {
                    return;
                }
                let peer = self.peers[id as usize].as_mut().unwrap();
                if peer.state != ConnectionState::Outgoing || read_i64(data, 1) != peer.connect_time
                {
                    return;
                }
                peer.connection_number = packet.0[9];
                peer.remote_id = read_i32(data, 11);
                peer.note_activity(now);
                peer.state = ConnectionState::Connected;
                peer.was_connected = true;
                let addr = peer.addr;
                let generation = peer.generation();
                self.events.push_back(StampedTransportEvent::peer(
                    Event::Connected { peer: id, addr },
                    generation,
                ));
            }
            _ => match peer_id {
                Some(id) => self.process_packet(id, packet, now),
                None => self.queue_transmit(from, vec![Property::PeerNotFound as u8]),
            },
        }
    }

    fn on_connect_request(
        &mut self,
        from: SocketAddr,
        peer_id: Option<PeerId>,
        packet: &Packet,
        now: Instant,
    ) {
        if packet.connection_number() >= MAX_CONNECTION_NUMBER {
            return;
        }
        let data = &packet.0;
        let time = read_i64(data, 5);
        let remote_id = read_i32(data, 13);
        let address_size = data[17] as usize;
        if address_size != 16 && address_size != 28 || data.len() < 18 + address_size {
            return;
        }
        let payload = data[18 + address_size..].to_vec();
        let mut number = packet.connection_number();
        if let Some(id) = peer_id {
            let peer = self.peers[id as usize].as_ref().unwrap();
            let result = match peer.state {
                ConnectionState::Outgoing => {
                    // Simultaneous connects only matter for peer to peer; a server never has this.
                    return;
                }
                ConnectionState::Connected => {
                    if time == peer.connect_time {
                        if let Some(accept) = &peer.connect_accept {
                            self.queue_transmit(from, accept.0.clone());
                        }
                        return;
                    } else if time > peer.connect_time {
                        DisconnectReason::Reconnect
                    } else {
                        return;
                    }
                }
                ConnectionState::ShutdownRequested | ConnectionState::Disconnected => {
                    if time < peer.connect_time {
                        return;
                    }
                    DisconnectReason::ConnectionFailed // new connection, no event
                }
            };
            number = (peer.connection_number + 1) % MAX_CONNECTION_NUMBER;
            if result == DisconnectReason::Reconnect {
                self.disconnect_peer(id, DisconnectReason::Reconnect, true, &[], Vec::new());
            }
            self.remove_peer(id);
        }
        if let Some(existing) = self.requests.get_mut(&from) {
            // ConnectionRequest.UpdateRequest
            if time >= existing.0 && (time != existing.0 || number != existing.1) {
                *existing = (time, number, remote_id, now);
            }
            return;
        }
        if self.requests.len() >= self.config.limits.max_pending_requests {
            // A request storm beyond any legitimate join burst: refuse the newcomer rather
            // than grow without bound. The sender retries (reconnect_delay) like any reject.
            if let Some(m) = &self.metrics {
                m.preauth_rejected.inc();
            }
            return;
        }
        self.requests.insert(from, (time, number, remote_id, now));
        self.events
            .push_back(StampedTransportEvent::request(Event::ConnectionRequest {
                addr: from,
                data: payload,
                request_id: (time, number, remote_id),
            }));
    }

    fn with_wire_owner(&mut self, f: impl FnOnce(&mut Self, &mut OrderedOwnerIngress)) {
        let Some(mut ingress) = self
            .owner_wire_preview
            .as_mut()
            .and_then(|preview| preview.ingress.take())
        else {
            return;
        };
        f(self, &mut ingress);
        self.owner_wire_preview.as_mut().unwrap().ingress = Some(ingress);
    }

    /// All owner-mode application data reaches this verified branch, including each
    /// child of the existing transport Merged walk. No refusal calls the legacy path.
    fn relay_owner_data(
        &mut self,
        key: ReceiveGeneration,
        packet: &Packet,
        observed: Instant,
        ingress: &mut OrderedOwnerIngress,
    ) {
        if !ingress.admits_generation(key) || packet.len() > MTU {
            return;
        }
        let property = packet.property().expect("verified data property");
        if property == Property::Unreliable {
            if !packet.is_fragmented() {
                let body = Box::from(&packet.0[property.header_size()..]);
                // The rejected body was never owned by the queue and has no ACK.
                let _ = ingress.stage_lossy_head(key, body);
            }
            return;
        }

        let id = packet.channel_id();
        let channel = id / 4;
        if channel >= self.config.channels {
            return;
        }
        let delivery = DeliveryMethod::from_byte(id % 4).expect("configured channel class");
        let sequence = packet.sequence();
        let merged = property == Property::ReliableMerged;
        let fragmented = packet.is_fragmented();
        if (merged && fragmented)
            || ((merged || fragmented)
                && !matches!(
                    delivery,
                    DeliveryMethod::ReliableOrdered | DeliveryMethod::ReliableUnordered
                ))
        {
            return; // never hand an unsupported lane to a legacy ACK path
        }

        if fragmented {
            let payload = &packet.0[CHANNELED_HEADER_SIZE + FRAGMENT_HEADER_SIZE..];
            let part = fragment_fields(packet);
            let Some(limits) = self.owner_fragment_limits(part, payload.len(), observed) else {
                return;
            };
            let _ = self.stage_owner_fragment_for_channel(
                key,
                id,
                sequence,
                (part, limits),
                Box::from(payload),
                ingress,
            );
            return;
        }

        // On refusal, only this transient view/copy is released. For reliable
        // delivery the sender retains responsibility because no new ACK was recorded.
        let body = Box::from(&packet.0[CHANNELED_HEADER_SIZE..]);
        let _ = match delivery {
            DeliveryMethod::ReliableOrdered => {
                self.with_owner_channel(key, id, body, |channel, body| {
                    let Channel::Reliable(channel) = channel else {
                        unreachable!("reliable-ordered slot");
                    };
                    if merged {
                        channel.stage_owner_ordered_merged(key, sequence, body, ingress)
                    } else {
                        channel.stage_owner_ordered_head(key, sequence, body, ingress)
                    }
                })
            }
            DeliveryMethod::ReliableUnordered => {
                self.stage_owner_reliable_unordered(key, channel, sequence, body, merged, ingress)
            }
            DeliveryMethod::ReliableSequenced => {
                self.stage_owner_reliable_sequenced(key, channel, sequence, body, ingress)
            }
            DeliveryMethod::Sequenced => self.with_owner_channel(key, id, body, |channel, body| {
                let Channel::Sequenced(channel) = channel else {
                    unreachable!("sequenced slot");
                };
                channel.stage_owner_lossy_latest(key, sequence, body, ingress)
            }),
            DeliveryMethod::Unreliable => unreachable!("unchanneled data is handled above"),
        };
    }

    fn process_packet(&mut self, id: PeerId, packet: Packet, now: Instant) {
        #[cfg(feature = "profiling")]
        let _span = sl_profiling::begin(sl_profiling::scopes::PACKET_PARSE);
        let ticks = self.ticks(now);
        let channels = self.config.channels;
        let Some(peer) = self.peers[id as usize].as_mut() else {
            return;
        };
        let property = packet.property().expect("verified");
        if peer.state != ConnectionState::Connected {
            if peer.state == ConnectionState::ShutdownRequested && property == Property::ShutdownOk
            {
                peer.acknowledge_shutdown();
            }
            return;
        }
        if packet.connection_number() != peer.connection_number {
            return;
        }
        if matches!(
            property,
            Property::Channeled | Property::ReliableMerged | Property::Unreliable
        ) {
            if self.owner_wire_preview.is_some() {
                if peer.state != ConnectionState::Connected
                    || peer.receive_mode == PeerReceiveMode::Legacy
                {
                    return;
                }
                // Capture identity from the already-verified, live transport slot,
                // never by resolving a queued raw PeerId later.
                let key = peer.generation();
                peer.receive_mode = PeerReceiveMode::Owner;
                peer.note_activity(now);
                self.with_wire_owner(|host, ingress| {
                    host.relay_owner_data(key, &packet, now, ingress);
                });
                return; // includes zero credit, unsupported class and unavailable owner book
            }
            if peer.receive_mode == PeerReceiveMode::Owner {
                // A typed owner generation cannot fall back to legacy data processing.
                return;
            }
            peer.receive_mode = PeerReceiveMode::Legacy;
        }
        peer.note_activity(now);
        let generation = peer.generation();
        match property {
            Property::Merged => {
                let mut at = 1;
                let mut inner = Vec::new();
                while at < packet.len() {
                    if packet.len() - at < 2 {
                        return;
                    }
                    let size = read_u16(&packet.0, at) as usize;
                    at += 2;
                    if size == 0 || packet.len() - at < size {
                        return;
                    }
                    let frame = &packet.0[at..at + size];
                    if !verify(frame)
                        || !Property::from_byte(frame[0]).is_some_and(Self::accepts_merged_member)
                    {
                        return;
                    }
                    at += size;
                    inner.push(Packet(frame.to_vec()));
                }
                for p in inner {
                    self.process_packet(id, p, now);
                }
            }
            Property::Ping => {
                if relative_sequence(packet.sequence() as i32, peer.pong_packet.sequence() as i32)
                    > 0
                {
                    write_i64(&mut peer.pong_packet.0, 3, utc_ticks());
                    peer.pong_packet.set_sequence(packet.sequence());
                    let mut pong = peer.pong_packet.clone();
                    pong.set_connection_number(peer.connection_number);
                    let (addr, data) = (peer.addr, pong.0);
                    self.queue_transmit(addr, data);
                }
            }
            Property::Pong => {
                if packet.sequence() == peer.ping_packet.sequence()
                    && let Some(started) = peer.ping_started.take()
                {
                    let rtt = now.saturating_duration_since(started).as_millis() as i32;
                    peer.update_round_trip_time(rtt);
                }
            }
            Property::Channeled | Property::Ack | Property::ReliableMerged => {
                let idx = packet.channel_id();
                if idx as usize >= channels as usize * 4 {
                    return;
                }
                if peer.channels[idx as usize].is_none() && property == Property::Ack {
                    return;
                }
                let mtu = MTU;
                let resend_delay = peer.resend_delay;
                let mut send = Vec::new();
                let mut received = Vec::new();
                let before = peer.reliable_bytes();
                let active = {
                    let mut io = ChannelIo {
                        now_ticks: ticks,
                        resend_delay,
                        mtu,
                        send: &mut send,
                        received: &mut received,
                        retransmits: &mut 0,
                    };
                    let accepting = peer.state == ConnectionState::Connected;
                    let mut reorder = self
                        .reorder_budget
                        .for_peer(&mut peer.reorder_usage, accepting);
                    peer.channels[usize::from(idx)]
                        .get_or_insert_with(|| Channel::new(idx))
                        .process_packet(packet, &mut io, &mut reorder)
                };
                let released = before - peer.reliable_bytes();
                self.reliable_bytes -= released;
                if property == Property::Ack && released > 0 {
                    self.effective_acks += 1;
                    if let Some(metrics) = self.metrics.as_ref().filter(|m| m.enabled()) {
                        metrics.reliable_effective_acks.inc();
                    }
                }
                if active {
                    peer.channel_active[idx as usize] = true;
                }
                // The channel's replies are queued after the peer borrow ends (below), so
                // `queue_transmit` can take `&mut self`. Collect them with their destination.
                let mut outgoing = Vec::new();
                for p in send {
                    peer.send_user_data(p, &mut |to, data| outgoing.push((to, data)));
                }
                for r in received {
                    match r {
                        Received::Direct(p, method) => {
                            self.events.push_back(StampedTransportEvent::peer(
                                Event::Receive {
                                    peer: id,
                                    channel: p.channel_id() / 4,
                                    delivery: method,
                                    data: p.0[CHANNELED_HEADER_SIZE..].to_vec(),
                                },
                                generation,
                            ))
                        }
                        Received::Reliable(p, method) => {
                            let peer = self.peers[id as usize].as_mut().unwrap();
                            let mut dropped = 0;
                            let delivered = add_reliable_packet(
                                peer,
                                p,
                                &self.config,
                                &mut self.reassembly_budget,
                                now,
                                &mut dropped,
                            );
                            if dropped > 0
                                && let Some(m) = &self.metrics
                            {
                                m.fragments_dropped.add(dropped);
                            }
                            match delivered {
                                Ok(Some((channel, data))) => {
                                    self.events.push_back(StampedTransportEvent::peer(
                                        Event::Receive {
                                            peer: id,
                                            channel,
                                            delivery: method,
                                            data,
                                        },
                                        generation,
                                    ))
                                }
                                Ok(None) => {}
                                Err(ReassemblyOverflow) => {
                                    self.close_on_reassembly_overflow(id, now);
                                    return;
                                }
                            }
                        }
                    }
                }
                for (to, data) in outgoing {
                    self.queue_transmit(to, data);
                }
            }
            Property::Unreliable => self.events.push_back(StampedTransportEvent::peer(
                Event::Receive {
                    peer: id,
                    channel: 0,
                    delivery: DeliveryMethod::Unreliable,
                    data: packet.0[1..].to_vec(),
                },
                generation,
            )),
            Property::MtuCheck => {
                // MTU discovery is off on both sides in SCP:SL; answer checks anyway, like LiteNetLib.
                let size = packet.len();
                if size >= MTU
                    && read_i32(&packet.0, 1) as usize == size
                    && read_i32(&packet.0, size - 4) as usize == size
                {
                    let mut ok = packet;
                    ok.set_property(Property::MtuOk);
                    let addr = peer.addr;
                    self.queue_transmit(addr, ok.0);
                }
            }
            _ => {}
        }
    }

    /// The existing fragment age budget, applied without silently discarding ACKed
    /// parts on a live connection. Invoke at the owner transport tick before ACK/flush.
    pub fn expire_owner_fragment_receives(
        &mut self,
        observed: Instant,
        ingress: &mut OrderedOwnerIngress,
    ) -> u64 {
        let now = self.advance_close_clock(observed);
        let timeout = Duration::from_millis(self.config.limits.fragment_timeout_ms.into());
        let mut expired = 0;
        let mut previous = None;
        while let Some(key) = ingress.expired_incomplete_fragment(now, timeout, previous) {
            previous = Some(key);
            let live = self.receive_generation(key.peer()) == Some(key);
            if live {
                // Existing explicit Disconnect packet, retry grace and Disconnected
                // owner event. Shutdown clears this generation's old ACK channel.
                self.disconnect_peer_at(
                    key.peer(),
                    DisconnectReason::Timeout,
                    false,
                    &[],
                    Vec::new(),
                    now,
                );
            }
            if !self.finish_owner_transport(key, ingress) {
                // Never loop or release anything if the terminal authority was denied.
                break;
            }
            expired += u64::from(live);
        }
        if expired > 0
            && let Some(metrics) = &self.metrics
        {
            metrics.fragment_timeouts.add(expired);
        }
        expired
    }

    /// Tick the earlier typed port. A host with the private decoded relay owns
    /// its book and advances it through `update` instead of accepting another book.
    pub fn update_with_owner_ingress(&mut self, now: Instant, ingress: &mut OrderedOwnerIngress) {
        if self.owner_wire_preview.is_none() {
            self.update_owner_transport(now, ingress);
        }
    }

    fn update_owner_transport(&mut self, now: Instant, ingress: &mut OrderedOwnerIngress) {
        let now = self.advance_close_clock(now);
        self.expire_owner_fragment_receives(now, ingress);
        self.update_transport(now);
        let mut previous = None;
        while let Some(key) = ingress.next_unsealed_generation(previous) {
            previous = Some(key);
            // Normal idle timeout and real transport close use the same owner seal.
            // Live generations are untouched by finish_owner_transport.
            self.finish_owner_transport(key, ingress);
        }
        // Resume old complete FIFO heads even when no further input arrives.
        // This only fills an available seat per generation, not a second backlog.
        ingress.publish_pending_heads();
    }

    /// Advances timers: pings, resends, timeouts, connection attempts. Call every few ms.
    pub fn update(&mut self, now: Instant) {
        if self.owner_wire_preview.is_some() {
            self.with_wire_owner(|host, ingress| host.update_owner_transport(now, ingress));
            return;
        }
        self.update_transport(now);
    }

    fn update_transport(&mut self, now: Instant) {
        let close_now = self.advance_close_clock(now);
        let close_grace = Duration::from_millis(self.config.disconnect_timeout_ms.into());
        let elapsed = match self.last_update.replace(now) {
            Some(last) => now.saturating_duration_since(last).as_secs_f32() * 1000.0,
            None => 0.0,
        };
        let delta = if elapsed <= 0.0 { 0.001 } else { elapsed };
        let ticks = self.ticks(now);
        let timeout = close_grace;
        // Resource guards: drop stale fragment assemblies and unanswered connection requests.
        let fragment_timeout = Duration::from_millis(self.config.limits.fragment_timeout_ms.into());
        let request_timeout =
            Duration::from_millis(self.config.limits.pending_request_timeout_ms.into());
        let mut expired_fragments = 0u64;
        for slot in self.peers.iter_mut() {
            let Some(peer) = slot.as_mut() else { continue };
            expired_fragments +=
                peer.expire_received_groups(&mut self.reassembly_budget, now, fragment_timeout);
        }
        if expired_fragments > 0
            && let Some(m) = &self.metrics
        {
            m.fragment_timeouts.add(expired_fragments);
        }
        self.requests.retain(|_, (_, _, _, arrived)| {
            now.saturating_duration_since(*arrived) < request_timeout
        });
        let mut remove = Vec::new();
        let mut force_disconnect = Vec::new();
        let mut retransmits = 0;
        // Split borrows: the peer loop mutates `peers` while datagrams go to the transmit
        // queue, so the queue bound is checked against the disjoint queue fields directly.
        let peers = &mut self.peers;
        let reliable_bytes = &mut self.reliable_bytes;
        let transmit = &mut self.transmit;
        let transmit_bytes = &mut self.transmit_bytes;
        let max_transmit = self.config.limits.max_transmit_queue;
        let metrics = self.metrics.as_deref();
        let mut queue = |to: SocketAddr, data: Vec<u8>| {
            if transmit.len() >= max_transmit {
                if let Some(m) = metrics {
                    m.send_queue_drops.inc();
                }
                return;
            }
            *transmit_bytes += data.len();
            transmit.push_back((to, data));
        };
        for slot in peers.iter_mut() {
            let Some(peer) = slot.as_mut() else { continue };
            if let Some(close) = &mut peer.graceful_close {
                // Keep the address/slot through the grace even after the acknowledgement.
                // Neither receive activity nor another close request can extend it.
                if close_now.saturating_duration_since(close.started) >= close_grace {
                    remove.push(peer.id);
                } else if peer.state == ConnectionState::ShutdownRequested
                    && close_now.saturating_duration_since(close.last_notice) >= SHUTDOWN_RESEND
                {
                    close.last_notice = close_now;
                    if let Some(packet) = &peer.shutdown_packet {
                        queue(peer.addr, packet.0.clone());
                    }
                }
                continue;
            }
            let idle = close_now.saturating_duration_since(
                peer.last_packet_at
                    .expect("inserted peer has a local activity epoch"),
            );
            if peer.state == ConnectionState::Disconnected && idle > timeout {
                remove.push(peer.id);
                continue;
            }
            match peer.state {
                ConnectionState::Connected => {
                    if idle > timeout {
                        force_disconnect.push((peer.id, DisconnectReason::Timeout));
                        continue;
                    }
                }
                ConnectionState::Outgoing => {
                    peer.connect_timer += delta;
                    if peer.connect_timer > self.config.reconnect_delay_ms as f32 {
                        peer.connect_timer = 0.0;
                        peer.connect_attempts += 1;
                        if peer.connect_attempts > self.config.max_connect_attempts {
                            force_disconnect.push((peer.id, DisconnectReason::ConnectionFailed));
                        } else if let Some(p) = &peer.connect_request {
                            let (addr, data) = (peer.addr, p.0.clone());
                            queue(addr, data);
                        }
                    }
                    continue;
                }
                ConnectionState::Disconnected | ConnectionState::ShutdownRequested => continue,
            }
            // Connected: ping, channels, unreliable queue.
            peer.ping_send_timer += delta;
            if peer.ping_send_timer >= self.config.ping_interval_ms as f32 {
                peer.ping_send_timer = 0.0;
                let next = peer.ping_packet.sequence().wrapping_add(1);
                peer.ping_packet.set_sequence(next);
                if let Some(started) = peer.ping_started {
                    let rtt = now.saturating_duration_since(started).as_millis() as i32;
                    peer.update_round_trip_time(rtt);
                }
                peer.ping_started = Some(now);
                let mut ping = peer.ping_packet.clone();
                ping.set_connection_number(peer.connection_number);
                let addr = peer.addr;
                queue(addr, ping.0);
            }
            peer.rtt_reset_timer += delta;
            if peer.rtt_reset_timer >= self.config.ping_interval_ms as f32 * 3.0 {
                peer.rtt_reset_timer = 0.0;
                peer.rtt = peer.avg_rtt;
                peer.rtt_count = 1;
            }
            let resend_delay = peer.resend_delay;
            let mut send = Vec::new();
            for idx in 0..peer.channels.len() {
                if !peer.channel_active[idx] {
                    continue;
                }
                let Some(channel) = peer.channels[idx].as_mut() else {
                    continue;
                };
                let mut received = Vec::new();
                let mut io = ChannelIo {
                    now_ticks: ticks,
                    resend_delay,
                    mtu: MTU,
                    send: &mut send,
                    received: &mut received,
                    retransmits: &mut retransmits,
                };
                let before = channel.reliable_bytes();
                peer.channel_active[idx] = channel.send_next_packets(&mut io);
                *reliable_bytes -= before - channel.reliable_bytes();
            }
            for p in send {
                peer.send_user_data(p, &mut queue);
            }
            for p in std::mem::take(&mut peer.unreliable) {
                peer.send_user_data(p, &mut queue);
            }
            peer.send_merged(&mut queue);
        }
        drop(queue);
        self.reliable_retransmits += retransmits;
        if retransmits > 0
            && let Some(metrics) = metrics.filter(|m| m.enabled())
        {
            metrics.reliable_retransmits.add(retransmits);
        }
        for (id, reason) in force_disconnect {
            self.disconnect_peer(id, reason, true, &[], Vec::new());
        }
        for id in remove {
            self.remove_peer(id);
        }
        if let Some(metrics) = &self.metrics
            && metrics.enabled()
        {
            let assemblies = self
                .peers
                .iter()
                .flatten()
                .map(|peer| peer.fragments.len() as u64)
                .sum();
            metrics.fragment_assemblies.set(assemblies);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SendError {
    #[error("peer is not connected (or the channel number is out of range)")]
    NotConnected,
    #[error("packet too big for its delivery method")]
    TooBig,
    #[error("reliable queue limit exceeded; peer disconnected")]
    ReliableQueueFull,
}

/// `AddReliablePacket`: delivers whole packets or reassembles fragments. The original
/// per-group drops return `Ok(None)`; a failed aggregate reservation is terminal.
/// `dropped` counts fragments refused by a resource limit (for metrics).
fn add_reliable_packet(
    peer: &mut Peer,
    packet: Packet,
    config: &Config,
    budget: &mut ReassemblyBudget,
    now: Instant,
    dropped: &mut u64,
) -> Result<Option<(u8, Vec<u8>)>, ReassemblyOverflow> {
    if !packet.is_fragmented() {
        return Ok(Some((
            packet.channel_id() / 4,
            packet.0[CHANNELED_HEADER_SIZE..].to_vec(),
        )));
    }
    if peer.state != ConnectionState::Connected {
        return Ok(None);
    }
    let OrderedFragmentPart {
        group: fragment_id,
        index: part,
        total,
    } = fragment_fields(&packet);
    if total > config.max_fragments {
        *dropped += 1;
        return Ok(None);
    }
    let channel_id = packet.channel_id();
    let current = peer.fragments.get(&fragment_id);
    if let Some(entry) = current {
        if part >= entry.total || entry.parts.contains_key(&part) || channel_id != entry.channel_id
        {
            return Ok(None);
        }
    } else {
        if total == 0 || part >= total {
            return Ok(None);
        }
        if peer.fragments.len() >= 32 * usize::from(config.channels) * 2 {
            *dropped += 1;
            return Ok(None);
        }
    }
    let part_size = packet.len() - CHANNELED_HEADER_SIZE - FRAGMENT_HEADER_SIZE;
    let Some(next_size) = current
        .map_or(0, |entry| entry.total_size)
        .checked_add(part_size)
        .filter(|&size| size <= config.limits.max_reassembled_size)
    else {
        drop(peer.take_received_group(budget, fragment_id));
        *dropped += 1;
        return Ok(None);
    };
    let charge = ReassemblyCharge {
        bytes: packet.len().saturating_add(REASSEMBLY_PART_OVERHEAD_CREDIT),
        parts: 1,
    };
    let Some(next_charge) = current
        .map_or_else(ReassemblyCharge::default, |entry| entry.charge)
        .checked_sum(charge)
    else {
        *dropped += 1;
        return Err(ReassemblyOverflow);
    };
    if !budget.reserve(&mut peer.reassembly_charge, charge) {
        *dropped += 1;
        return Err(ReassemblyOverflow);
    }
    let entry = peer
        .fragments
        .entry(fragment_id)
        .or_insert_with(|| IncomingFragments {
            parts: BTreeMap::new(),
            total,
            total_size: 0,
            charge: ReassemblyCharge::default(),
            channel_id,
            started: now,
        });
    entry.total_size = next_size;
    entry.charge = next_charge;
    entry.parts.insert(part, packet);
    if entry.parts.len() != usize::from(entry.total) {
        return Ok(None);
    }
    let Some(entry) = peer.take_received_group(budget, fragment_id) else {
        return Ok(None);
    };
    let mut data = Vec::with_capacity(entry.total_size);
    for p in entry.parts.into_values() {
        data.extend_from_slice(&p.0[CHANNELED_HEADER_SIZE + FRAGMENT_HEADER_SIZE..]);
    }
    Ok(Some((channel_id / 4, data)))
}

fn fragment_fields(packet: &Packet) -> OrderedFragmentPart {
    OrderedFragmentPart {
        group: packet.fragment_id(),
        index: packet.fragment_part(),
        total: packet.fragments_total(),
    }
}

/// `SocketAddress` bytes as .NET serializes an endpoint (16 bytes for IPv4, 28 for IPv6):
/// family (u16, Windows values), port (big-endian), then the address.
fn socket_address_bytes(addr: SocketAddr) -> Vec<u8> {
    match addr {
        SocketAddr::V4(a) => {
            let mut b = vec![0u8; 16];
            b[0..2].copy_from_slice(&2u16.to_le_bytes());
            b[2..4].copy_from_slice(&a.port().to_be_bytes());
            b[4..8].copy_from_slice(&a.ip().octets());
            b
        }
        SocketAddr::V6(a) => {
            let mut b = vec![0u8; 28];
            b[0..2].copy_from_slice(&23u16.to_le_bytes());
            b[2..4].copy_from_slice(&a.port().to_be_bytes());
            b[4..8].copy_from_slice(&a.flowinfo().to_be_bytes());
            b[8..24].copy_from_slice(&a.ip().octets());
            b[24..28].copy_from_slice(&a.scope_id().to_le_bytes());
            b
        }
    }
}

#[cfg(test)]
mod merged_tests {
    use super::*;

    #[test]
    fn merged_datagram_keeps_the_connection_number() {
        for number in 0..MAX_CONNECTION_NUMBER {
            let mut peer = Peer::new(
                0,
                "127.0.0.1:7777".parse().unwrap(),
                ConnectionState::Connected,
                1,
            );
            peer.connection_number = number;
            let mut out = VecDeque::new();
            let mut queue = |to, data| out.push_back((to, data));
            peer.send_user_data(Packet::new(Property::Unreliable, 1), &mut queue);
            peer.send_user_data(Packet::new(Property::Unreliable, 1), &mut queue);
            peer.send_merged(&mut queue);
            drop(queue);
            let (_, data) = out.pop_front().unwrap();
            let packet = Packet(data);
            assert_eq!(packet.property(), Some(Property::Merged));
            assert_eq!(packet.connection_number(), number);
            assert!(out.is_empty());
        }
    }
}

#[cfg(test)]
mod fragment_tests {
    use super::*;

    fn fragment(id: u16, part: u16, total: u16, payload: &[u8]) -> Packet {
        let mut packet = Packet::new(Property::Channeled, FRAGMENT_HEADER_SIZE + payload.len());
        packet.set_fragment(id, part, total);
        packet.0[CHANNELED_HEADER_SIZE + FRAGMENT_HEADER_SIZE..].copy_from_slice(payload);
        packet
    }

    fn peer() -> Peer {
        Peer::new(
            0,
            "127.0.0.1:7777".parse().unwrap(),
            ConnectionState::Connected,
            1,
        )
    }

    fn config() -> Config {
        Config {
            channels: 1,
            ..Config::default()
        }
    }

    #[test]
    fn first_fragment_does_not_allocate_every_declared_slot() {
        let mut peer = peer();
        let config = config();
        let mut budget = ReassemblyBudget::for_config(&config);
        let mut dropped = 0;
        let packet = fragment(1, 0, u16::MAX, b"x");
        assert!(
            add_reliable_packet(
                &mut peer,
                packet,
                &config,
                &mut budget,
                Instant::now(),
                &mut dropped
            )
            .unwrap()
            .is_none()
        );
        assert_eq!(
            peer.fragments[&1].parts.len(),
            1,
            "store only received fragments"
        );
        assert_eq!(dropped, 0);
    }

    #[test]
    fn fragments_reassemble_in_order_and_ignore_duplicates() {
        let mut peer = peer();
        let config = config();
        let mut budget = ReassemblyBudget::for_config(&config);
        let mut dropped = 0;
        let now = Instant::now();
        let mut add = |part: u16, payload: &[u8]| {
            add_reliable_packet(
                &mut peer,
                fragment(1, part, 3, payload),
                &config,
                &mut budget,
                now,
                &mut dropped,
            )
            .unwrap()
        };
        assert!(add(2, b"c").is_none());
        assert!(add(2, b"duplicate").is_none());
        assert!(add(0, b"a").is_none());
        assert_eq!(add(1, b"b"), Some((0, b"abc".to_vec())));
        assert!(peer.fragments.is_empty());
        assert_eq!(dropped, 0);
    }

    #[test]
    fn invalid_first_fragment_does_not_retain_an_assembly() {
        let mut peer = peer();
        let config = config();
        let mut budget = ReassemblyBudget::for_config(&config);
        let mut dropped = 0;
        let now = Instant::now();
        for packet in [fragment(1, 0, 0, b"x"), fragment(2, 2, 2, b"x")] {
            assert!(
                add_reliable_packet(&mut peer, packet, &config, &mut budget, now, &mut dropped)
                    .unwrap()
                    .is_none()
            );
        }
        assert!(peer.fragments.is_empty());
    }
}

#[cfg(test)]
mod reassembly_accounting_tests {
    use super::*;

    fn charge(bytes: usize, parts: usize) -> ReassemblyCharge {
        ReassemblyCharge { bytes, parts }
    }

    fn fixture() -> Host {
        let mut host = Host::new(Config {
            limits: Limits {
                fragment_timeout_ms: 10,
                ..Limits::default()
            },
            ..Config::default()
        });
        let config = host.config();
        let full = charge(
            config.limits.max_reassembled_size
                + usize::from(config.max_fragments)
                    * (CHANNELED_HEADER_SIZE
                        + FRAGMENT_HEADER_SIZE
                        + REASSEMBLY_PART_OVERHEAD_CREDIT),
            usize::from(config.max_fragments),
        );
        assert!(full.within(host.reassembly_budget.per_peer));
        assert!(full.within(host.reassembly_budget.per_host));
        host.reassembly_budget.per_peer = charge(640, 4);
        host.reassembly_budget.per_host = charge(1_000, 6);
        for id in 0..2 {
            host.add_peer(Peer::new(
                id,
                SocketAddr::from(([127, 0, 0, 1], 7000 + id as u16)),
                ConnectionState::Connected,
                host.config.channels,
            ));
        }
        host
    }

    // Model an ordinary reservation without creating packets. The budget and
    // terminal cleanup are the same ones the receive path uses.
    fn admit(
        host: &mut Host,
        peer: usize,
        id: u16,
        held: ReassemblyCharge,
        started: Instant,
    ) -> bool {
        let peer = host.peers[peer].as_mut().unwrap();
        assert!(!peer.fragments.contains_key(&id));
        if !host
            .reassembly_budget
            .reserve(&mut peer.reassembly_charge, held)
        {
            return false;
        }
        peer.fragments.insert(
            id,
            IncomingFragments {
                parts: BTreeMap::new(),
                total: 3,
                total_size: 0,
                charge: held,
                channel_id: 0,
                started,
            },
        );
        true
    }

    #[test]
    fn receive_reassembly_budget_bounds_bytes_and_parts_and_releases_completion() {
        let mut host = fixture();
        let now = Instant::now();
        assert!(admit(&mut host, 0, 1, charge(400, 2), now));
        assert!(admit(&mut host, 0, 2, charge(240, 1), now));
        assert!(!admit(&mut host, 0, 3, charge(80, 1), now)); // peer bytes
        assert!(admit(&mut host, 1, 1, charge(360, 2), now));
        assert!(!admit(&mut host, 1, 2, charge(80, 1), now)); // host bytes
        assert_eq!(host.reassembly_budget.used, charge(1_000, 5));

        let peer = host.peers[0].as_mut().unwrap();
        assert_eq!(
            peer.take_received_group(&mut host.reassembly_budget, 1)
                .unwrap()
                .charge,
            charge(400, 2)
        );
        assert!(
            peer.take_received_group(&mut host.reassembly_budget, 1)
                .is_none()
        );
        assert_eq!(peer.reassembly_charge, charge(240, 1));
        assert_eq!(host.reassembly_budget.used, charge(600, 3));

        assert!(admit(&mut host, 1, 2, charge(160, 2), now));
        assert!(!admit(&mut host, 1, 3, charge(80, 1), now)); // peer parts
        assert!(!admit(&mut host, 0, 3, charge(160, 2), now)); // host parts
        assert_eq!(host.reassembly_budget.used, charge(760, 5));
        assert_eq!(host.peer_ref(0).unwrap().fragments.len(), 1);
        assert_eq!(host.peer_ref(1).unwrap().fragments.len(), 2);
    }

    #[test]
    fn receive_reassembly_budget_releases_on_expiry_and_terminal_close_once() {
        let mut host = fixture();
        let started = Instant::now();
        let fresh = started + Duration::from_millis(5);
        assert!(admit(&mut host, 0, 1, charge(80, 1), started));
        assert!(admit(&mut host, 1, 1, charge(96, 1), fresh));
        host.update(started + Duration::from_millis(10)); // Existing expiry policy.
        assert_eq!(host.peer_state(0), Some(ConnectionState::Connected));
        assert!(host.peer_ref(0).unwrap().fragments.is_empty());
        assert_eq!(host.reassembly_budget.used, charge(96, 1));

        host.close_on_reassembly_overflow(1, started + Duration::from_millis(10));
        assert!(matches!(
            host.poll_event(),
            Some(Event::Disconnected {
                peer: 1,
                reason: DisconnectReason::ReliableQueueOverflow,
                ..
            })
        ));
        assert_eq!(host.peer_state(1), Some(ConnectionState::ShutdownRequested));
        assert!(host.peer_ref(1).unwrap().fragments.is_empty());
        assert_eq!(host.reassembly_budget.used, ReassemblyCharge::default());
        host.close_on_reassembly_overflow(1, started + Duration::from_millis(10));
        assert!(host.poll_event().is_none());
        host.remove_peer(1);

        assert!(admit(&mut host, 0, 2, charge(80, 1), fresh));
        host.remove_peer(0); // Removal without an earlier close also frees its charge.
        assert_eq!(host.reassembly_budget.used, ReassemblyCharge::default());
    }
}

#[cfg(test)]
mod graceful_close_clock_tests {
    use super::*;

    const GRACE_MS: u32 = 700;
    const ADDR: SocketAddr = SocketAddr::V4(std::net::SocketAddrV4::new(
        std::net::Ipv4Addr::LOCALHOST,
        7000,
    ));

    fn fixture() -> (Host, Instant) {
        let config = Config {
            disconnect_timeout_ms: GRACE_MS,
            ..Config::default()
        };
        let mut host = Host::new(config);
        host.add_peer(Peer::new(
            0,
            ADDR,
            ConnectionState::Connected,
            host.config.channels,
        ));
        let started = host.start;
        close(&mut host, started);
        assert_eq!(host.transmit_queue().0, 1);
        assert!(matches!(
            host.poll_event(),
            Some(Event::Disconnected {
                peer: 0,
                reason: DisconnectReason::DisconnectPeerCalled,
                ..
            })
        ));
        (host, started)
    }

    fn close(host: &mut Host, observed: Instant) {
        host.disconnect_peer_at(
            0,
            DisconnectReason::DisconnectPeerCalled,
            false,
            &[],
            Vec::new(),
            observed,
        );
    }

    #[test]
    fn ingress_admits_only_supported_sizes_and_merge_members() {
        assert!(Host::accepts_datagram_size(MAX_PACKET_SIZE));
        assert!(!Host::accepts_datagram_size(MAX_PACKET_SIZE + 1));
        assert!(Host::accepts_merged_member(Property::Unreliable));
        assert!(Host::accepts_merged_member(Property::ReliableMerged));
        assert!(!Host::accepts_merged_member(Property::Merged));
    }

    #[test]
    fn closing_peer_ignores_application_data_and_accepts_shutdown_ack() {
        let (mut host, started) = fixture();
        let data = Packet::new(Property::Unreliable, 1);
        host.receive(ADDR, &data.0, started);
        assert!(host.poll_event().is_none());
        let ack = Packet::new(Property::ShutdownOk, 0);
        host.receive(ADDR, &ack.0, started);
        assert_eq!(host.peer_state(0), Some(ConnectionState::Disconnected));
    }

    #[test]
    fn graceful_close_clock_never_extends_and_retires_once_at_deadline() {
        let (mut host, started) = fixture();
        host.update(started + SHUTDOWN_RESEND);
        assert_eq!(host.transmit_queue().0, 2);
        host.update(started + Duration::from_millis(100)); // out-of-order local sample
        assert_eq!(host.close_clock, started + SHUTDOWN_RESEND);
        assert_eq!(host.transmit_queue().0, 2);

        host.peers[0]
            .as_mut()
            .unwrap()
            .note_activity(started + Duration::from_millis(400));
        close(&mut host, started + Duration::from_millis(400));
        assert_eq!(
            host.peer_ref(0)
                .unwrap()
                .graceful_close
                .as_ref()
                .unwrap()
                .started,
            started
        );
        assert!(host.poll_event().is_none());

        host.update(started + Duration::from_millis(u64::from(GRACE_MS - 1)));
        assert_eq!(host.peer_state(0), Some(ConnectionState::ShutdownRequested));
        assert_eq!(host.by_addr.get(&ADDR), Some(&0));
        let notices = host.transmit_queue().0;
        host.update(started + Duration::from_millis(u64::from(GRACE_MS)));
        assert_eq!(host.peer_state(0), None);
        assert!(!host.by_addr.contains_key(&ADDR));
        assert_eq!(host.transmit_queue().0, notices);

        host.update(started + Duration::from_secs(2));
        assert!(host.free_ids.iter().copied().eq([0]));
        assert!(host.poll_event().is_none());
    }

    #[test]
    fn graceful_close_clock_acknowledgement_stops_resends_without_recycling_early() {
        let (mut host, started) = fixture();
        host.update(started + Duration::from_millis(100));
        // Exercise the state transition shared with ShutdownOk, without constructing
        // a transport packet or sending/receiving anything.
        host.peers[0].as_mut().unwrap().acknowledge_shutdown();
        host.update(started + Duration::from_millis(400));
        assert_eq!(host.peer_state(0), Some(ConnectionState::Disconnected));
        assert_eq!(host.by_addr.get(&ADDR), Some(&0));
        assert_eq!(host.transmit_queue().0, 1);
        assert!(host.free_ids.is_empty());
        assert!(host.poll_event().is_none());

        host.update(started + Duration::from_millis(u64::from(GRACE_MS)));
        assert_eq!(host.peer_state(0), None);
        assert!(!host.by_addr.contains_key(&ADDR));
        assert!(host.free_ids.iter().copied().eq([0]));
        assert!(host.poll_event().is_none());
    }
}

#[cfg(test)]
mod reliable_admission_tests {
    use super::*;

    fn host(peer_limit: usize, global_limit: usize) -> Host {
        let mut config = Config::default();
        config.limits.max_reliable_bytes_per_peer = peer_limit;
        config.limits.max_reliable_bytes_global = global_limit;
        let mut host = Host::new(config);
        for id in 0..2 {
            host.add_peer(Peer::new(
                id,
                format!("127.0.0.1:{}", 7000 + id).parse().unwrap(),
                ConnectionState::Connected,
                6,
            ));
        }
        host
    }

    #[test]
    fn fragment_admission_is_atomic_and_overflow_disconnects() {
        let mut host = host(MTU, MTU * 10);
        assert_eq!(
            host.send(0, 0, DeliveryMethod::ReliableOrdered, &vec![0; MTU]),
            Err(SendError::ReliableQueueFull)
        );
        assert_eq!(host.reliable_bytes(), 0);
        assert_eq!(host.peer_reliable_bytes(0), Some(0));
        assert_eq!(host.peer_state(0), Some(ConnectionState::ShutdownRequested));
        assert!(matches!(
            host.poll_event(),
            Some(Event::Disconnected {
                reason: DisconnectReason::ReliableQueueOverflow,
                ..
            })
        ));
    }

    #[test]
    fn admitted_fragments_are_charged_until_each_ack() {
        let mut host = host(MTU * 4, MTU * 4);
        host.send(0, 0, DeliveryMethod::ReliableOrdered, &vec![0; MTU])
            .unwrap();
        let overhead = 2 * (CHANNELED_HEADER_SIZE + FRAGMENT_HEADER_SIZE);
        assert_eq!(host.reliable_bytes(), MTU + overhead);
        let now = Instant::now();
        host.update(now);
        let mut ack = Packet::new(Property::Ack, (crate::packet::WINDOW_SIZE - 1) / 8 + 2);
        ack.set_channel_id(DeliveryMethod::ReliableOrdered as u8);
        ack.0[4] = 1;
        host.process_packet(0, ack.clone(), now);
        assert_eq!(host.reliable_bytes(), overhead);
        ack.0[4] = 3;
        host.process_packet(0, ack, now);
        assert_eq!(host.reliable_bytes(), 0);
    }

    #[test]
    fn removing_peer_releases_queued_bytes() {
        let mut host = host(100, 100);
        host.send(0, 0, DeliveryMethod::ReliableOrdered, b"abc")
            .unwrap();
        host.remove_peer(0);
        assert_eq!(host.reliable_bytes(), 0);
    }

    #[test]
    fn global_limit_and_shutdown_release_accounting() {
        let mut host = host(100, 12);
        assert_eq!(
            host.send(0, 0, DeliveryMethod::ReliableOrdered, b"abc"),
            Ok(())
        );
        assert_eq!(host.reliable_bytes(), 7);
        assert_eq!(
            host.send(1, 0, DeliveryMethod::ReliableOrdered, b"ab"),
            Err(SendError::ReliableQueueFull)
        );
        assert_eq!(host.reliable_bytes(), 7);
        host.disconnect(0, &[]);
        assert_eq!(host.reliable_bytes(), 0);
        host.remove_peer(0);
        assert_eq!(host.reliable_bytes(), 0);
    }

    #[test]
    fn merged_pending_bytes_release_once_on_ack() {
        let mut host = host(100, 100);
        host.send(0, 0, DeliveryMethod::ReliableOrdered, b"abc")
            .unwrap();
        host.send(0, 0, DeliveryMethod::ReliableOrdered, b"de")
            .unwrap();
        assert_eq!(host.reliable_bytes(), 13);
        let now = Instant::now();
        host.update(now);
        assert_eq!(host.reliable_bytes(), 13);
        assert_eq!(host.reliable_activity(), (0, 0));
        let mut ack = Packet::new(Property::Ack, (crate::packet::WINDOW_SIZE - 1) / 8 + 2);
        ack.set_channel_id(DeliveryMethod::ReliableOrdered as u8);
        ack.0[4] = 1;
        host.process_packet(0, ack.clone(), now);
        assert_eq!(host.reliable_bytes(), 0);
        assert_eq!(host.reliable_activity(), (1, 0));
        host.process_packet(0, ack, now);
        assert_eq!(host.reliable_bytes(), 0);
        assert_eq!(host.reliable_activity(), (1, 0));
    }

    #[test]
    fn reliable_sequenced_replaces_pending_and_ack_releases() {
        let mut host = host(100, 100);
        let now = Instant::now();
        host.send(0, 0, DeliveryMethod::ReliableSequenced, b"abc")
            .unwrap();
        host.update(now);
        assert_eq!(host.reliable_bytes(), 7);
        host.send(0, 0, DeliveryMethod::ReliableSequenced, b"d")
            .unwrap();
        host.update(now);
        assert_eq!(host.reliable_bytes(), 5);
        let mut ack = Packet::new(Property::Ack, 0);
        ack.set_channel_id(DeliveryMethod::ReliableSequenced as u8);
        ack.set_sequence(2);
        host.process_packet(0, ack, now);
        assert_eq!(host.reliable_bytes(), 0);
    }
}

#[cfg(test)]
mod owner_ordered_front_tests {
    use super::*;
    use crate::OwnerIngressLimits;

    #[test]
    fn owner_ordered_front_host_keeps_old_generation_ownership_after_slot_reuse() {
        let config = Config::default();
        let mut ingress = OrderedOwnerIngress::new(OwnerIngressLimits {
            generations: 1,
            ordinary_units: 1,
            ordinary_bytes: 12,
            progress_bytes: 64,
        });
        let addr = "127.0.0.1:19021".parse().unwrap();
        let mut host = Host::new(config.clone());
        let slot = host.next_peer_id();
        host.add_peer(Peer::new(
            slot,
            addr,
            ConnectionState::Connected,
            config.channels,
        ));
        let old = host.receive_generation(slot).unwrap();
        assert!(ingress.open(old));
        assert_eq!(
            host.stage_owner_ordered_head(
                old,
                0,
                Box::from(&b"ordinary payload"[..]),
                &mut ingress
            ),
            OrderedHeadResult::Accepted
        );
        let outstanding = ingress.take_ready().unwrap();
        assert_eq!(outstanding.generation(), old);

        assert!(ingress.begin_close(old));
        host.remove_peer(slot);
        let slot2 = host.next_peer_id();
        assert_eq!(slot2, slot);
        host.add_peer(Peer::new(
            slot2,
            addr,
            ConnectionState::Connected,
            config.channels,
        ));
        let new_key = host.receive_generation(slot2).unwrap();
        assert_ne!(new_key, old);
        assert!(!ingress.open(new_key));
        let typed_body = Box::<[u8]>::from(&b"ordinary payload"[..]);
        assert_eq!(
            host.stage_owner_ordered_head(old, 1, typed_body.clone(), &mut ingress),
            OrderedHeadResult::OutsideSlice(typed_body)
        );
        assert!(!ingress.finish_close(old));
        let (bytes, _layout, lease) = outstanding.into_parts();
        assert_eq!(bytes.as_slice(), b"ordinary payload");
        drop(bytes);
        drop(lease);
        assert!(ingress.finish_close(old));
        assert!(ingress.open(new_key));
        assert_eq!(
            host.stage_owner_ordered_head(
                new_key,
                0,
                Box::from(&b"normal new work"[..]),
                &mut ingress,
            ),
            OrderedHeadResult::Accepted
        );
        println!("ORDERED_OWNER_CREDIT_GENERATION_VERIFIED");
    }

    #[test]
    fn owner_fragment_frontier_host_commits_continuation_before_ack_and_drains_old_generation() {
        let config = Config::default();
        // One prefunded ordinary group; a separate progress head and owner callback
        // can still occupy the same generation.
        let mut ingress = OrderedOwnerIngress::new(OwnerIngressLimits {
            generations: 1,
            ordinary_units: 1,
            ordinary_bytes: 4096,
            progress_bytes: 64,
        });
        let addr = "127.0.0.1:19023".parse().unwrap();
        let mut host = Host::new(config.clone());
        let slot = host.next_peer_id();
        host.add_peer(Peer::new(
            slot,
            addr,
            ConnectionState::Connected,
            config.channels,
        ));
        let old = host.receive_generation(slot).unwrap();
        assert!(ingress.open(old));

        let waiting = ingress.quote_ordinary(old, 1).unwrap();
        assert_eq!(
            host.stage_owner_ordered_head(old, 0, Box::from(&b"prior head"[..]), &mut ingress),
            OrderedHeadResult::Accepted
        );
        let first = OrderedFragmentPart {
            group: 10,
            index: 0,
            total: 2,
        };
        let second = OrderedFragmentPart { index: 1, ..first };
        assert_eq!(
            host.stage_owner_ordered_fragment(
                old, 1, first, Box::from(&b"map "[..]), &mut ingress,
            ),
            OrderedHeadResult::Deferred(Box::from(&b"map "[..]))
        );
        drop(waiting);
        assert_eq!(
            host.stage_owner_ordered_fragment(
                old, 1, first, Box::from(&b"map "[..]), &mut ingress,
            ),
            OrderedHeadResult::Accepted
        );
        assert_eq!(
            host.stage_owner_ordered_fragment(
                old, 1, first, Box::from(&b"map "[..]), &mut ingress,
            ),
            OrderedHeadResult::Duplicate
        );
        assert_eq!(
            host.stage_owner_ordered_head(old, 0, Box::from(&b"prior head"[..]), &mut ingress),
            OrderedHeadResult::Duplicate
        );
        assert_eq!(
            host.stage_owner_ordered_head(old, 2, Box::from(&b"later head"[..]), &mut ingress),
            OrderedHeadResult::Deferred(Box::from(&b"later head"[..]))
        );
        // Same next sequence still available: refusal above did not record it.
        assert_eq!(
            host.stage_owner_ordered_fragment(
                old,
                2,
                second,
                Box::from(&b"room"[..]),
                &mut ingress,
            ),
            OrderedHeadResult::Accepted
        );
        assert_eq!(
            host.stage_owner_ordered_head(old, 3, Box::from(&b"later head"[..]), &mut ingress),
            OrderedHeadResult::Deferred(Box::from(&b"later head"[..]))
        );
        assert!(!ingress.publish_completed_owner_fragment(old));

        assert!(ingress.begin_close(old));
        host.remove_peer(slot);
        let replacement = host.next_peer_id();
        assert_eq!(replacement, slot);
        host.add_peer(Peer::new(
            replacement,
            addr,
            ConnectionState::Connected,
            config.channels,
        ));
        let new_key = host.receive_generation(replacement).unwrap();
        assert_ne!(new_key, old);
        assert!(!ingress.open(new_key));

        let preceding = ingress.take_ready().unwrap();
        assert_eq!(preceding.generation(), old);
        let (bytes, _layout, prior_credit) = preceding.into_parts();
        assert_eq!(bytes.as_slice(), b"prior head");
        drop(bytes);
        assert!(!ingress.publish_completed_owner_fragment(old));
        drop(prior_credit);
        assert!(ingress.publish_completed_owner_fragment(old));
        assert!(!ingress.publish_completed_owner_fragment(old)); // only once
        let completed = ingress.take_ready().unwrap();
        assert_eq!(completed.generation(), old);
        let (bytes, _layout, group_credit) = completed.into_parts();
        assert_eq!(bytes.as_slice(), b"map room");
        assert!(!ingress.close_ready(old));
        drop(bytes);
        drop(group_credit);
        assert!(ingress.close_ready(old));
        assert!(ingress.finish_close(old));
        assert!(ingress.open(new_key));
        assert!(ingress.take_ready().is_none());
        println!("OWNER_FRAGMENT_HOST_FRONTIER_VERIFIED");
    }

    #[test]
    fn owner_fragment_frontier_terminal_partial_frees_credit_and_other_peer_completes() {
        let config = Config::default();
        let extent = 2 * (MTU - CHANNELED_HEADER_SIZE - FRAGMENT_HEADER_SIZE);
        let full = 2 * extent + 2 * std::mem::size_of::<Option<Box<[u8]>>>();
        let mut ingress = OrderedOwnerIngress::new(OwnerIngressLimits {
            generations: 2,
            ordinary_units: 1,
            ordinary_bytes: full,
            progress_bytes: 64,
        });
        let mut host = Host::new(config.clone());
        let a = host.next_peer_id();
        let b = host.next_peer_id();
        host.add_peer(Peer::new(
            a,
            "127.0.0.1:19024".parse().unwrap(),
            ConnectionState::Connected,
            config.channels,
        ));
        host.add_peer(Peer::new(
            b,
            "127.0.0.1:19025".parse().unwrap(),
            ConnectionState::Connected,
            config.channels,
        ));
        let first_peer = host.receive_generation(a).unwrap();
        let second_peer = host.receive_generation(b).unwrap();
        assert!(ingress.open(first_peer));
        assert!(ingress.open(second_peer));
        let first = OrderedFragmentPart {
            group: 12,
            index: 0,
            total: 2,
        };
        let second = OrderedFragmentPart { index: 1, ..first };

        assert_eq!(
            host.stage_owner_ordered_fragment(
                first_peer,
                0,
                first,
                Box::from(&b"partial "[..]),
                &mut ingress,
            ),
            OrderedHeadResult::Accepted
        );
        assert_eq!(ingress.ordinary_occupancy(), (full, 1));
        assert_eq!(
            host.stage_owner_ordered_fragment(
                first_peer,
                0,
                first,
                Box::from(&b"partial "[..]),
                &mut ingress,
            ),
            OrderedHeadResult::Duplicate
        );
        assert_eq!(ingress.ordinary_occupancy(), (full, 1));
        assert!(!host.finish_owner_transport(first_peer, &mut ingress));
        assert!(ingress.quote_ordinary(second_peer, 1).is_none());
        assert_eq!(
            host.stage_owner_ordered_head(
                second_peer,
                0,
                Box::from(&b"other peer progresses"[..]),
                &mut ingress,
            ),
            OrderedHeadResult::Accepted
        );

        let now = Instant::now();
        host.disconnect_peer_at(a, DisconnectReason::Timeout, true, &[], Vec::new(), now);
        assert!(matches!(host.poll_event(), Some(Event::Disconnected {
            peer, reason: DisconnectReason::Timeout, ..
        }) if peer == a));
        assert!(host.finish_owner_transport(first_peer, &mut ingress));
        assert_eq!(ingress.ordinary_occupancy(), (0, 0));
        assert!(host.finish_owner_transport(first_peer, &mut ingress));
        assert_eq!(ingress.ordinary_occupancy(), (0, 0));
        assert!(ingress.close_ready(first_peer));
        assert!(ingress.finish_close(first_peer));

        let prior = ingress.take_ready().unwrap();
        assert_eq!(prior.generation(), second_peer);
        let (prior_bytes, _layout, prior_credit) = prior.into_parts();
        assert_eq!(prior_bytes.as_slice(), b"other peer progresses");
        drop(prior_bytes);
        assert_eq!(
            host.stage_owner_ordered_fragment(
                second_peer,
                1,
                first,
                Box::from(&b"normal "[..]),
                &mut ingress,
            ),
            OrderedHeadResult::Accepted
        );
        assert_eq!(ingress.ordinary_occupancy(), (full, 1));
        assert_eq!(
            host.stage_owner_ordered_fragment(
                second_peer,
                2,
                second,
                Box::from(&b"completion"[..]),
                &mut ingress,
            ),
            OrderedHeadResult::Accepted
        );
        assert_eq!(ingress.ordinary_occupancy(), (full, 1));
        assert!(!ingress.publish_completed_owner_fragment(second_peer));
        host.disconnect_peer_at(
            b,
            DisconnectReason::DisconnectPeerCalled,
            true,
            &[],
            Vec::new(),
            now,
        );
        assert!(host.finish_owner_transport(second_peer, &mut ingress));
        assert_eq!(ingress.ordinary_occupancy(), (full, 1));
        assert!(!ingress.close_ready(second_peer));
        drop(prior_credit);
        assert!(ingress.publish_completed_owner_fragment(second_peer));
        assert_eq!(ingress.ordinary_occupancy(), (full, 1));
        let ready = ingress.take_ready().unwrap();
        let (bytes, _layout, credit) = ready.into_parts();
        assert_eq!(bytes.as_slice(), b"normal completion");
        assert!(!ingress.close_ready(second_peer));
        drop(bytes);
        drop(credit);
        assert_eq!(ingress.ordinary_occupancy(), (0, 0));
        assert!(ingress.close_ready(second_peer));
        assert!(ingress.finish_close(second_peer));
        println!("OWNER_FRAGMENT_TERMINAL_AND_FULL_BUDGET_VERIFIED");
    }

    #[test]
    fn owner_held_frontier_known_successor_reuses_lease_after_fragment_at_full_budget() {
        let config = Config::default();
        let extent = 2 * (MTU - CHANNELED_HEADER_SIZE - FRAGMENT_HEADER_SIZE);
        let bytes = 2 * extent + 2 * std::mem::size_of::<Option<Box<[u8]>>>();
        let mut ingress = OrderedOwnerIngress::with_fragment_successor(
            OwnerIngressLimits {
                generations: 1,
                ordinary_units: 1,
                ordinary_bytes: bytes,
                progress_bytes: 64,
            },
            64,
        )
        .unwrap();
        let addr = "127.0.0.1:19026".parse().unwrap();
        let mut host = Host::new(config.clone());
        let slot = host.next_peer_id();
        host.add_peer(Peer::new(
            slot,
            addr,
            ConnectionState::Connected,
            config.channels,
        ));
        let key = host.receive_generation(slot).unwrap();
        assert!(ingress.open(key));

        assert_eq!(
            host.stage_owner_ordered_head(key, 0, Box::from(&b"previous"[..]), &mut ingress),
            OrderedHeadResult::Accepted
        );
        let first = OrderedFragmentPart {
            group: 15,
            index: 0,
            total: 2,
        };
        let last = OrderedFragmentPart { index: 1, ..first };
        assert_eq!(
            host.stage_owner_ordered_fragment(
                key,
                1,
                first,
                Box::from(&b"assembly "[..]),
                &mut ingress,
            ),
            OrderedHeadResult::Accepted
        );
        assert_eq!(ingress.ordinary_occupancy(), (bytes, 1));
        assert_eq!(
            host.stage_owner_ordered_head(key, 3, Box::from(&b"successor"[..]), &mut ingress),
            OrderedHeadResult::Accepted
        );
        assert_eq!(
            host.stage_owner_ordered_head(key, 3, Box::from(&b"successor"[..]), &mut ingress),
            OrderedHeadResult::Duplicate
        );
        assert_eq!(ingress.ordinary_occupancy(), (bytes, 1));
        assert!(!ingress.publish_owner_frontier(key));

        // The missing predecessor already owns its whole continuation and completion space.
        assert_eq!(
            host.stage_owner_ordered_fragment(
                key,
                2,
                last,
                Box::from(&b"complete"[..]),
                &mut ingress,
            ),
            OrderedHeadResult::Accepted
        );
        assert_eq!(ingress.ordinary_occupancy(), (bytes, 1));
        let (previous, _layout, previous_guard) = ingress.take_ready().unwrap().into_parts();
        assert_eq!(previous.as_slice(), b"previous");
        assert!(!ingress.publish_owner_frontier(key));
        drop(previous);
        drop(previous_guard);
        assert!(ingress.publish_owner_frontier(key));
        let (fragment, _layout, fragment_guard) = ingress.take_ready().unwrap().into_parts();
        assert_eq!(fragment.as_slice(), b"assembly complete");
        assert!(!ingress.publish_owner_frontier(key));
        drop(fragment);
        drop(fragment_guard);
        assert_eq!(ingress.ordinary_occupancy(), (0, 0));

        assert!(ingress.publish_owner_frontier(key));
        let (successor, _layout, successor_guard) = ingress.take_ready().unwrap().into_parts();
        assert_eq!(successor.as_slice(), b"successor");
        // The successor still owns the delivery front, not the ordinary budget.
        // A contiguous body may be funded now, but cannot overtake the held head.
        assert_eq!(
            host.stage_owner_ordered_head(key, 4, Box::from(&b"after"[..]), &mut ingress),
            OrderedHeadResult::Accepted
        );
        assert_eq!(ingress.ordinary_occupancy(), (5, 1));
        assert_eq!(
            host.stage_owner_ordered_head(key, 4, Box::from(&b"after"[..]), &mut ingress),
            OrderedHeadResult::Duplicate
        );
        assert_eq!(ingress.ordinary_occupancy(), (5, 1));
        assert!(!ingress.publish_owner_frontier(key));
        assert!(ingress.take_ready().is_none());
        assert_eq!(
            host.stage_owner_ordered_head(key, 5, Box::from(&b"later"[..]), &mut ingress),
            OrderedHeadResult::Deferred(Box::from(&b"later"[..]))
        );
        drop(successor);
        drop(successor_guard);
        assert!(ingress.publish_owner_frontier(key));
        let (after, layout, after_guard) = ingress.take_ready().unwrap().into_parts();
        assert_eq!(layout, crate::OwnerBatchLayout::Plain);
        assert_eq!(after.as_slice(), b"after");
        assert_eq!(ingress.ordinary_occupancy(), (5, 1));
        drop(after);
        drop(after_guard);
        assert_eq!(ingress.ordinary_occupancy(), (0, 0));
        assert!(!ingress.publish_owner_frontier(key));
        assert!(ingress.take_ready().is_none());
        assert_eq!(
            host.stage_owner_ordered_head(key, 5, Box::from(&b"later"[..]), &mut ingress),
            OrderedHeadResult::Accepted
        );
        let (later, layout, later_guard) = ingress.take_ready().unwrap().into_parts();
        assert_eq!(layout, crate::OwnerBatchLayout::Plain);
        assert_eq!(later.as_slice(), b"later");
        drop(later);
        drop(later_guard);
        assert_eq!(ingress.ordinary_occupancy(), (0, 0));
        assert!(!ingress.publish_owner_frontier(key));
        assert!(ingress.take_ready().is_none());
        println!("OWNER_HELD_FRAGMENT_FRONTIER_VERIFIED");
    }

    #[test]
    fn owner_reliable_sequenced_refusal_keeps_last_owned_ack_and_ready_prefix() {
        let config = Config::default();
        let mut ingress = OrderedOwnerIngress::new(OwnerIngressLimits {
            generations: 1,
            ordinary_units: 1,
            ordinary_bytes: 64,
            progress_bytes: 64,
        });
        let mut host = Host::new(config.clone());
        let index = host.next_peer_id();
        host.add_peer(Peer::new(
            index,
            "127.0.0.1:19027".parse().unwrap(),
            ConnectionState::Connected,
            config.channels,
        ));
        let key = host.receive_generation(index).unwrap();
        assert!(ingress.open(key));
        let mirror_channel = 3;
        let slot = usize::from(mirror_channel * 4 + DeliveryMethod::ReliableSequenced as u8);
        let ack = |host: &Host| {
            let Some(Channel::Sequenced(channel)) =
                host.peer_ref(index).unwrap().channels[slot].as_ref()
            else {
                panic!("expected the real reliable-sequenced channel slot");
            };
            channel.owner_ack_state()
        };

        assert_eq!(
            host.stage_owner_ordered_head(key, 0, Box::from(&b"ordered first"[..]), &mut ingress),
            OrderedHeadResult::Accepted
        );
        assert_eq!(
            host.stage_owner_reliable_sequenced(
                key,
                mirror_channel,
                1,
                Box::from(&b"first update"[..]),
                &mut ingress,
            ),
            OrderedHeadResult::Deferred(Box::from(&b"first update"[..]))
        );
        assert_eq!(ack(&host), (0, false));
        let (ordered, _layout, prior) = ingress.take_ready().unwrap().into_parts();
        assert_eq!(ordered.as_slice(), b"ordered first");
        drop(ordered);
        drop(prior);

        assert_eq!(
            host.stage_owner_reliable_sequenced(
                key,
                mirror_channel,
                1,
                Box::from(&b"first update"[..]),
                &mut ingress,
            ),
            OrderedHeadResult::Accepted
        );
        assert_eq!(ack(&host), (1, true));
        let (first, _layout, callback) = ingress.take_ready().unwrap().into_parts();
        assert_eq!(first.as_slice(), b"first update");
        assert_eq!(
            host.stage_owner_reliable_sequenced(
                key,
                mirror_channel,
                2,
                Box::from(&b"middle update"[..]),
                &mut ingress,
            ),
            OrderedHeadResult::Deferred(Box::from(&b"middle update"[..]))
        );
        assert_eq!(ack(&host), (1, true));
        assert_eq!(
            host.stage_owner_reliable_sequenced(
                key,
                mirror_channel,
                1,
                Box::from(&b"first update"[..]),
                &mut ingress,
            ),
            OrderedHeadResult::Duplicate
        );
        assert_eq!(ack(&host), (1, true));
        assert!(ingress.take_ready().is_none());
        drop(first);
        drop(callback);

        // The sender can naturally supersede an unaccepted update with a newer one.
        // That must not imply that the refused seq=2 was ever accepted or replaced.
        assert_eq!(
            host.stage_owner_reliable_sequenced(
                key,
                mirror_channel,
                3,
                Box::from(&b"latest update"[..]),
                &mut ingress,
            ),
            OrderedHeadResult::Accepted
        );
        assert_eq!(
            host.stage_owner_reliable_sequenced(
                key,
                mirror_channel,
                2,
                Box::from(&b"middle update"[..]),
                &mut ingress,
            ),
            OrderedHeadResult::Duplicate
        );
        assert_eq!(ack(&host), (3, true));
        let (latest, _layout, callback) = ingress.take_ready().unwrap().into_parts();
        assert_eq!(latest.as_slice(), b"latest update");
        drop(latest);
        drop(callback);
        assert!(ingress.take_ready().is_none());
        println!("OWNER_RELIABLE_SEQUENCED_ACK_AND_PREFIX_VERIFIED");
    }

    #[test]
    fn owner_live_fragment_timeout_expires_only_incomplete_generation_after_original_deadline() {
        let mut config = Config::default();
        config.limits.fragment_timeout_ms = 20;
        let extent = 2 * (MTU - CHANNELED_HEADER_SIZE - FRAGMENT_HEADER_SIZE);
        let full = 2 * extent + 2 * std::mem::size_of::<Option<Box<[u8]>>>();
        let mut ingress = OrderedOwnerIngress::with_fragment_successor(
            OwnerIngressLimits {
                generations: 2,
                ordinary_units: 2,
                ordinary_bytes: 2 * full,
                progress_bytes: 64,
            },
            64,
        )
        .unwrap();
        let mut host = Host::new(config.clone());
        let pending = host.next_peer_id();
        let completed = host.next_peer_id();
        for (id, addr) in [(pending, "127.0.0.1:19028"), (completed, "127.0.0.1:19029")] {
            host.add_peer(Peer::new(
                id,
                addr.parse().unwrap(),
                ConnectionState::Connected,
                config.channels,
            ));
        }
        let a = host.receive_generation(pending).unwrap();
        let b = host.receive_generation(completed).unwrap();
        assert!(ingress.open(a));
        assert!(ingress.open(b));
        let start = Instant::now();
        let before = start + Duration::from_millis(19);
        let deadline = start + Duration::from_millis(20);
        let first = OrderedFragmentPart {
            group: 17,
            index: 0,
            total: 2,
        };
        let last = OrderedFragmentPart { index: 1, ..first };

        assert_eq!(
            host.stage_owner_ordered_head(a, 0, Box::from(&b"old prefix"[..]), &mut ingress),
            OrderedHeadResult::Accepted
        );
        assert_eq!(
            host.stage_owner_ordered_fragment_at(
                a,
                1,
                first,
                Box::from(&b"incomplete "[..]),
                &mut ingress,
                start,
            ),
            OrderedHeadResult::Accepted
        );
        assert_eq!(
            host.stage_owner_ordered_head(a, 3, Box::from(&b"held suffix"[..]), &mut ingress),
            OrderedHeadResult::Accepted
        );
        assert_eq!(
            host.stage_owner_ordered_fragment_at(
                b,
                0,
                first,
                Box::from(&b"complete "[..]),
                &mut ingress,
                start,
            ),
            OrderedHeadResult::Accepted
        );
        assert_eq!(
            host.stage_owner_ordered_fragment_at(
                b,
                1,
                last,
                Box::from(&b"other peer"[..]),
                &mut ingress,
                start,
            ),
            OrderedHeadResult::Accepted
        );
        assert_eq!(ingress.ordinary_occupancy(), (2 * full, 2));

        assert_eq!(
            host.stage_owner_ordered_fragment_at(
                a,
                1,
                first,
                Box::from(&b"incomplete "[..]),
                &mut ingress,
                before,
            ),
            OrderedHeadResult::Duplicate
        );
        assert_eq!(host.expire_owner_fragment_receives(before, &mut ingress), 0);
        assert_eq!(host.receive_generation(pending), Some(a));
        assert_eq!(
            host.expire_owner_fragment_receives(deadline, &mut ingress),
            1
        );
        assert_eq!(
            host.peer_state(pending),
            Some(ConnectionState::ShutdownRequested)
        );
        assert!(matches!(host.poll_event(), Some(Event::Disconnected {
            peer, reason: DisconnectReason::Timeout, ..
        }) if peer == pending));
        assert_eq!(ingress.ordinary_occupancy(), (full, 1));
        assert_eq!(host.receive_generation(completed), Some(b));
        assert_eq!(
            host.expire_owner_fragment_receives(deadline + Duration::from_millis(20), &mut ingress),
            0
        );
        assert!(host.poll_event().is_none());

        let old = ingress.take_ready().unwrap();
        assert_eq!(old.generation(), a);
        let (body, _layout, old_guard) = old.into_parts();
        assert_eq!(body.as_slice(), b"old prefix");
        assert!(!ingress.close_ready(a));
        drop(body);
        drop(old_guard);
        assert!(ingress.close_ready(a)); // the order-blocked suffix is gone
        assert!(ingress.finish_close(a));

        let other = ingress.take_ready().unwrap();
        assert_eq!(other.generation(), b);
        let (body, _layout, guard) = other.into_parts();
        assert_eq!(body.as_slice(), b"complete other peer");
        drop(body);
        drop(guard);
        assert_eq!(ingress.ordinary_occupancy(), (0, 0));
        assert!(ingress.take_ready().is_none());
        println!("OWNER_LIVE_FRAGMENT_TIMEOUT_TERMINAL_VERIFIED");
    }
}

#[cfg(test)]
#[path = "scoped_wire_gate.rs"]
mod scoped_wire_gate;
