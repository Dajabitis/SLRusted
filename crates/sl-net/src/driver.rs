//! Runs [`MirrorServer`] over a LiteNetLib UDP host (`LiteNetLib4MirrorServer`).

use std::collections::{BTreeMap, HashMap};
use std::io;
use std::net::{SocketAddr, UdpSocket};
use std::time::Instant;

use litenet::{
    DatagramIo, Event, OrderedOwnerIngress, OwnerIngressLimits, ReceiveGeneration, UdpHost,
};
use mirror_proto::Message;

use crate::server::{
    ConnectionId, MirrorServer, OwnerCloseBarrier, OwnerReceiveSchedule, OwnerServerEvent,
    ServerConfig, is_reliable_delivery,
};

// Bound the owner turn by an existing finite transport-window count.
const SCOPED_OWNER_STEP_LIMIT: usize = litenet::packet::WINDOW_SIZE;

fn disconnect_trace() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("SLRUSTED_DISCONNECT_TRACE").as_deref() == Ok("1"))
}

/// The answer to a LiteNetLib connection request (preauthentication).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RequestAnswer {
    Accept,
    Reject { data: Vec<u8>, force: bool },
    Ignore,
}

/// What the driver asks of the game.
pub trait NetHandler {
    /// Decides on a connection request; `pending` is the number of requests not answered yet
    /// in this poll.
    fn connection_request(
        &mut self,
        addr: SocketAddr,
        data: &[u8],
        pending: usize,
    ) -> RequestAnswer;

    /// Entity state messages for a ready connection, on each send tick.
    fn entity_states(&mut self, _conn: ConnectionId, _now: f64) -> Vec<Message> {
        Vec::new()
    }

    /// Wire-identical fast path: emit already packed entity states. The default delegates to
    /// [`Self::entity_states`] so existing handlers keep working unchanged.
    fn entity_states_packed(&mut self, conn: ConnectionId, now: f64, emit: &mut dyn FnMut(&[u8])) {
        for message in self.entity_states(conn, now) {
            emit(&message.encode());
        }
    }
}

pub struct NetDriver<I = UdpSocket> {
    pub udp: UdpHost<I>,
    pub mirror: MirrorServer,
    start: Instant,
    peers: ConnectionMap<DriverPeer>,
    scoped: ScopedDriver,
}

#[derive(Default)]
struct ScopedDriver {
    waiting: BTreeMap<litenet::PeerId, DriverPeer>,
    closing: BTreeMap<ReceiveGeneration, ScopedClosing>,
    receive: OwnerReceiveSchedule,
    steps_left: usize,
}

struct ScopedClosing {
    conn: ConnectionId,
    has_owner: bool,
    barrier: Option<OwnerCloseBarrier>,
}

struct DriverPeer {
    addr: SocketAddr,
    generation: ReceiveGeneration,
}

/// LiteNetLib recycles peer slots. An owner-visible id must outlive the slot only as an
/// expired address for queued Mirror work, never as the address of a new connection.
pub(crate) struct ConnectionMap<T> {
    next: ConnectionId,
    by_peer: HashMap<litenet::PeerId, ConnectionId>,
    by_connection: HashMap<ConnectionId, (litenet::PeerId, T)>,
}

impl<T> ConnectionMap<T> {
    pub(crate) fn new() -> Self {
        Self {
            next: 0,
            by_peer: HashMap::new(),
            by_connection: HashMap::new(),
        }
    }

    pub(crate) fn open(
        &mut self,
        peer: litenet::PeerId,
        data: T,
    ) -> io::Result<(ConnectionId, Option<ConnectionId>)> {
        let conn = self
            .next
            .checked_add(1)
            .ok_or_else(|| io::Error::other("connection identifier space exhausted"))?;
        self.next = conn;
        let old = self.close(peer);
        self.by_peer.insert(peer, conn);
        self.by_connection.insert(conn, (peer, data));
        Ok((conn, old))
    }

    pub(crate) fn close(&mut self, peer: litenet::PeerId) -> Option<ConnectionId> {
        let conn = self.by_peer.remove(&peer)?;
        self.by_connection.remove(&conn);
        Some(conn)
    }

    pub(crate) fn connection(&self, peer: litenet::PeerId) -> Option<(ConnectionId, &T)> {
        let conn = *self.by_peer.get(&peer)?;
        Some((conn, &self.by_connection.get(&conn)?.1))
    }

    pub(crate) fn transport(&self, conn: ConnectionId) -> Option<(litenet::PeerId, &T)> {
        self.by_connection
            .get(&conn)
            .map(|(peer, data)| (*peer, data))
    }
}

impl NetDriver {
    pub fn bind(
        addr: SocketAddr,
        transport: litenet::Config,
        server: ServerConfig,
    ) -> io::Result<Self> {
        Ok(Self::from_udp(UdpHost::bind(addr, transport)?, server))
    }

    /// Non-threaded gameplay entry. Keep the Mirror limit separate: live slot
    /// counts can change, while a closing generation still owns its old receipt.
    /// Legacy callers which need an unlimited Mirror server still use Self::bind.
    pub fn bind_game_owner(addr: SocketAddr, server: ServerConfig) -> io::Result<Self> {
        let transport = litenet::Config::default();
        let limits = transport.owner_ingress_limits();
        if server.max_connections > limits.generations {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "gameplay slots exceed the supported owner generation range",
            ));
        }
        Self::bind_owner(addr, transport, server, limits)
    }

    /// Bind a fresh UDP owner driver with explicit finite receive credit.
    /// Drain with [`Self::poll_owner_event`] and keep its receipt until the
    /// synchronous callback returns. The legacy bind/pop pair remains intact.
    #[doc(hidden)]
    pub fn bind_owner(
        addr: SocketAddr,
        transport: litenet::Config,
        server: ServerConfig,
        limits: OwnerIngressLimits,
    ) -> io::Result<Self> {
        server
            .validate()
            .map_err(|reason| io::Error::new(io::ErrorKind::InvalidInput, reason))?;
        const MAX_GENERATIONS: usize = u16::MAX as usize;
        let datagram = litenet::packet::MTU;
        if !(1..=MAX_GENERATIONS).contains(&limits.generations)
            || limits.ordinary_units == 0
            || limits.ordinary_bytes == 0
            || limits.progress_bytes < datagram
            || transport.limits.max_receive_per_poll == 0
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "owner UDP requires finite receive turns and nonzero bounded credit",
            ));
        }
        let ingress =
            OrderedOwnerIngress::with_fragment_successor(limits, datagram).ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidInput, "owner receive credit overflow")
            })?;
        Ok(Self::from_udp(
            UdpHost::bind_owner(addr, transport, ingress)?,
            server,
        ))
    }
}

impl<I: DatagramIo> NetDriver<I> {
    fn from_udp(udp: UdpHost<I>, server: ServerConfig) -> Self {
        Self {
            udp,
            mirror: MirrorServer::new(server),
            start: Instant::now(),
            peers: ConnectionMap::new(),
            scoped: ScopedDriver::default(),
        }
    }

    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.udp.local_addr()
    }

    pub fn set_transport_metrics(
        &mut self,
        metrics: std::sync::Arc<sl_metrics::Metrics>,
    ) -> io::Result<()> {
        self.udp.host.set_metrics(metrics);
        Ok(())
    }

    pub fn transport_snapshot(&self) -> crate::thread_snapshot::TransportSnapshot {
        let (datagrams, bytes) = self.udp.host.transmit_queue();
        let (effective_acks, reliable_retransmits) = self.udp.host.reliable_activity();
        crate::thread_snapshot::TransportSnapshot {
            datagrams,
            bytes,
            reliable_bytes: self.udp.host.reliable_bytes(),
            effective_acks,
            reliable_retransmits,
            max_peer_reliable_bytes: self.udp.host.max_peer_reliable_bytes(),
            pending_requests: self.udp.host.pending_requests(),
        }
    }
    /// `NetworkTime.localTime`.
    pub fn now(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }

    pub fn peer_addr(&self, conn: ConnectionId) -> Option<SocketAddr> {
        self.peers.transport(conn).map(|(_, peer)| peer.addr)
    }

    fn connection_for_generation(&self, generation: ReceiveGeneration) -> Option<ConnectionId> {
        let (conn, peer) = self.peers.connection(generation.peer())?;
        (peer.generation == generation).then_some(conn)
    }

    /// One server frame: transport receive (early update), then the send tick (late update).
    /// Legacy game events remain in [`MirrorServer::poll_event`]. An owner
    /// driver must use [`Self::poll_owner_event`] instead.
    pub fn poll(&mut self, handler: &mut impl NetHandler) -> io::Result<()> {
        self.poll_receive(handler)?;
        self.poll_send(handler)
    }

    /// The receive half of [`Self::poll`]: transport, event translation and Mirror dispatch.
    /// Split out so the caller can time the phases separately.
    pub fn poll_receive(&mut self, handler: &mut impl NetHandler) -> io::Result<()> {
        let scoped = self.udp.host.has_scoped_owner_book();
        if scoped {
            self.scoped.steps_left = SCOPED_OWNER_STEP_LIMIT;
            self.service_scoped_closes(self.now())?;
        }
        self.udp.poll()?;
        let now = self.now();
        let mut events = Vec::new();
        let mut pending = 0;
        while let Some(stamped) = self.udp.host.poll_stamped_event() {
            let item = stamped.into_parts();
            if let Event::ConnectionRequest {
                addr, request_id, ..
            } = &item.0
            {
                // Transport timers run before callbacks. Match the worker's request
                // identity check before counting a request or changing preauth state.
                if !self.udp.host.request_is_current(*addr, *request_id) {
                    self.udp.host.discard_request(*addr);
                    continue;
                }
                pending += 1;
            }
            events.push(item);
        }
        for (event, stamp) in events {
            match event {
                Event::ConnectionRequest { addr, data, .. } => {
                    pending -= 1;
                    match handler.connection_request(addr, &data, pending) {
                        RequestAnswer::Accept => {
                            self.udp.host.accept(addr);
                        }
                        RequestAnswer::Reject { data, force } => {
                            self.udp.host.reject(addr, &data, force)
                        }
                        RequestAnswer::Ignore => {}
                    }
                }
                event if scoped => self.apply_scoped_event(event, stamp, now)?,
                Event::Connected { peer, addr } => {
                    let Some(generation) = stamp.filter(|generation| generation.peer() == peer)
                    else {
                        continue;
                    };
                    if self.connection_for_generation(generation).is_some() {
                        continue;
                    }
                    // Legacy still presents its historical ordered prefix: an old Connected
                    // followed by data and close is not remapped to whichever peer is live now.
                    let (conn, old) = self.peers.open(peer, DriverPeer { addr, generation })?;
                    if let Some(old) = old {
                        self.mirror.on_disconnected(old);
                    }
                    self.mirror.on_connected(conn, now);
                }
                Event::Disconnected { peer, reason, .. } => {
                    if let Some(generation) = stamp.filter(|generation| generation.peer() == peer)
                        && let Some(conn) = self.connection_for_generation(generation)
                    {
                        let removed = self.peers.close(peer);
                        debug_assert_eq!(removed, Some(conn));
                        if disconnect_trace() {
                            eprintln!(
                                "disconnect trace conn={conn} source=transport reason={reason:?}"
                            );
                        }
                        self.mirror.on_disconnected(conn);
                    }
                }
                Event::Receive { peer, data, .. } => {
                    if let Some(generation) = stamp.filter(|generation| generation.peer() == peer)
                        && let Some(conn) = self.connection_for_generation(generation)
                    {
                        self.mirror.on_data(conn, &data, now);
                    }
                }
            }
        }
        if scoped {
            // Accepting a pending request and closing an unbound peer can emit more
            // lifecycle records here. No second UDP step or legacy data fallback.
            while let Some(stamped) = self.udp.host.poll_stamped_event() {
                let (event, stamp) = stamped.into_parts();
                self.apply_scoped_event(event, stamp, now)?;
            }
            self.service_scoped_closes(now)?;
            self.relay_scoped_heads(now)?;
        }
        Ok(())
    }

    fn apply_scoped_event(
        &mut self,
        event: Event,
        stamp: Option<ReceiveGeneration>,
        now: f64,
    ) -> io::Result<()> {
        match event {
            Event::Connected { peer, addr } => {
                let generation = stamp
                    .filter(|generation| generation.peer() == peer)
                    .ok_or_else(|| io::Error::other("scoped Connected lacked its stamp"))?;
                self.open_scoped_peer(DriverPeer { addr, generation }, now)?;
            }
            Event::Disconnected { peer, reason, .. } => {
                let generation = stamp
                    .filter(|generation| generation.peer() == peer)
                    .ok_or_else(|| io::Error::other("scoped Disconnected lacked its stamp"))?;
                if self
                    .scoped
                    .waiting
                    .get(&peer)
                    .is_some_and(|p| p.generation == generation)
                {
                    // This replacement closed without ever receiving owner admission.
                    self.scoped.waiting.remove(&peer);
                }
                let Some(conn) = self.connection_for_generation(generation) else {
                    return Ok(());
                };
                if self.scoped.closing.contains_key(&generation) {
                    return Ok(());
                }
                if !self.mirror.note_stamped_owner_close(conn, generation) {
                    return Err(io::Error::other(
                        "stamped scoped close lacked its old owner",
                    ));
                }
                if disconnect_trace() {
                    eprintln!(
                        "disconnect trace conn={conn} source=scoped-transport reason={reason:?}"
                    );
                }
                self.scoped.closing.insert(
                    generation,
                    ScopedClosing {
                        conn,
                        has_owner: true,
                        barrier: None,
                    },
                );
            }
            Event::Receive { .. } => {
                return Err(io::Error::other(
                    "uncredited transport event in scoped receive",
                ));
            }
            Event::ConnectionRequest { .. } => {
                // Requests are processed by the same preauth branch in the initial poll batch.
                return Err(io::Error::other(
                    "unexpected request during scoped lifecycle drain",
                ));
            }
        }
        Ok(())
    }

    fn open_scoped_peer(&mut self, binding: DriverPeer, now: f64) -> io::Result<()> {
        let generation = binding.generation;
        let peer = generation.peer();
        if self.udp.host.receive_generation(peer) != Some(generation) {
            // An unbound historical Connected never obtained receiver custody.
            return Ok(());
        }
        if let Some((_, old)) = self.peers.connection(peer) {
            if old.generation != generation {
                // One current replacement per admitted old raw slot. Unrelated
                // live peers may still bind and progress while this close drains.
                self.scoped.waiting.insert(peer, binding);
            }
            return Ok(());
        }
        let (conn, old) = self.peers.open(peer, binding)?;
        debug_assert!(old.is_none());
        if !self.udp.host.open_current_owner_generation(generation) {
            let removed = self.peers.close(peer);
            debug_assert_eq!(removed, Some(conn));
            // The new transport was never admitted and has acknowledged no app data.
            self.udp.host.disconnect_generation(generation, &[]);
            return Ok(());
        }
        if !self
            .mirror
            .on_stamped_owner_connected(conn, generation, now)
        {
            // No application owner or credit can interleave before this synchronous
            // veto/cap refusal. Retire the genuinely terminal book without a callback.
            self.scoped.closing.insert(
                generation,
                ScopedClosing {
                    conn,
                    has_owner: false,
                    barrier: None,
                },
            );
            self.udp.host.disconnect_generation(generation, &[]);
        }
        Ok(())
    }

    fn service_scoped_closes(&mut self, now: f64) -> io::Result<()> {
        let closing: Vec<_> = self.scoped.closing.keys().copied().collect();
        for generation in closing {
            let conn = self.scoped.closing[&generation].conn;
            if self.connection_for_generation(generation) != Some(conn) {
                return Err(io::Error::other("scoped close lost its generation mapping"));
            }
            let retired = {
                let state = self.scoped.closing.get_mut(&generation).unwrap();
                let ingress = self
                    .udp
                    .host
                    .scoped_owner_book_mut()
                    .ok_or_else(|| io::Error::other("scoped driver lost its owner book"))?;
                if !state.has_owner {
                    ingress
                        .terminal_retire_permit(generation)
                        .is_some_and(|permit| ingress.finish_terminal_close(&permit))
                } else if let Some(barrier) = state.barrier.take() {
                    match barrier.try_retire(ingress) {
                        Ok(()) => true,
                        Err(barrier) => {
                            state.barrier = Some(barrier);
                            false
                        }
                    }
                } else {
                    state.barrier = self
                        .mirror
                        .finish_stamped_owner_disconnect(conn, generation, ingress);
                    false
                }
            };
            if retired {
                self.scoped.closing.remove(&generation);
                let removed = self.peers.close(generation.peer());
                debug_assert_eq!(removed, Some(conn));
                if let Some(replacement) = self.scoped.waiting.remove(&generation.peer()) {
                    self.open_scoped_peer(replacement, now)?;
                }
            }
        }
        Ok(())
    }

    fn relay_scoped_heads(&mut self, now: f64) -> io::Result<()> {
        let peers = &self.peers;
        let ingress = self
            .udp
            .host
            .scoped_owner_book_mut()
            .ok_or_else(|| io::Error::other("scoped driver lost its owner book"))?;
        self.scoped.receive.relay_ready(
            &self.mirror,
            ingress,
            now,
            SCOPED_OWNER_STEP_LIMIT,
            |generation| {
                let (conn, peer) = peers.connection(generation.peer())?;
                (peer.generation == generation).then_some(conn)
            },
        );
        Ok(())
    }

    /// The normal owner loop still consumes its existing events first. A scoped
    /// host may stage more of its bounded cursor after the earlier callback returns.
    pub fn poll_owner_event(&mut self) -> Option<OwnerServerEvent> {
        if let Some(event) = self.mirror.poll_owner_event() {
            return Some(event);
        }
        if !self.udp.host.has_scoped_owner_book() {
            return None;
        }
        while self.scoped.steps_left > 0 {
            self.scoped.steps_left -= 1;
            if !self.scoped.receive.step(&mut self.mirror) {
                break;
            }
            if let Some(event) = self.mirror.poll_owner_event() {
                return Some(event);
            }
        }
        None
    }

    /// The send half of [`Self::poll`]: the Mirror send tick and the transport flush.
    pub fn poll_send(&mut self, handler: &mut impl NetHandler) -> io::Result<()> {
        let now = self.now();
        self.mirror.broadcast_packed(now, |conn, emit| {
            handler.entity_states_packed(conn, now, emit)
        });
        self.pump();
        self.udp.flush()
    }

    /// Sends everything queued now (before shutting down).
    pub fn flush(&mut self) -> io::Result<()> {
        let now = self.now();
        self.mirror.flush(now);
        self.pump();
        self.udp.flush()
    }

    /// Hands queued batches and disconnects to the transport.
    fn pump(&mut self) {
        while let Some(t) = self.mirror.poll_transmit() {
            let Some((_, peer)) = self.peers.transport(t.conn) else {
                continue;
            };
            let generation = peer.generation;
            let result = self
                .udp
                .host
                .send_generation(generation, t.channel, t.delivery, &t.data);
            if result.is_err() && is_reliable_delivery(t.delivery) {
                // A reliable batch cannot be silently discarded. Queue overflow already
                // disconnects in Host::send; for other errors terminate the affected peer too.
                // If it has already departed, disconnect is a no-op.
                self.udp.host.disconnect_generation(generation, &[]);
            }
        }
        while let Some((conn, data)) = self.mirror.poll_disconnect() {
            if disconnect_trace() {
                eprintln!("disconnect trace conn={conn} source=server requested_disconnect");
            }
            if let Some((_, peer)) = self.peers.transport(conn) {
                self.udp
                    .host
                    .disconnect_generation(peer.generation, data.as_deref().unwrap_or(&[]));
            }
            if !self.udp.host.has_scoped_owner_book() {
                self.mirror.on_disconnected(conn);
            }
            // A scoped connection waits for the actually stamped Host terminal event.
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ConnectionMap;

    #[test]
    fn a_reused_peer_cannot_be_addressed_by_an_old_connection_id() {
        let mut connections = ConnectionMap::new();
        let (old, _) = connections.open(0, "old").unwrap();
        let (new, replaced) = connections.open(0, "new").unwrap();
        assert_eq!(replaced, Some(old));
        assert_ne!(old, new);
        assert_eq!(connections.transport(old), None);
        assert_eq!(connections.transport(new), Some((0, &"new")));
        assert_eq!(connections.close(0), Some(new));
        assert_eq!(connections.connection(0), None);
    }
}

#[cfg(test)]
#[path = "netdriver_poll_witness.rs"]
mod netdriver_poll_witness;

#[cfg(test)]
#[path = "netdriver_owner_udp.rs"]
mod netdriver_owner_udp;
