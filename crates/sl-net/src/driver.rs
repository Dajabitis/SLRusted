//! Runs [`MirrorServer`] over a LiteNetLib UDP host (`LiteNetLib4MirrorServer`).

use std::io;
use std::net::SocketAddr;
use std::time::Instant;

use litenet::{Event, UdpHost};
use mirror_proto::Message;

use crate::server::{ConnectionId, MirrorServer, ServerConfig, is_reliable_delivery};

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

pub struct NetDriver {
    pub udp: UdpHost,
    pub mirror: MirrorServer,
    start: Instant,
}

/// Mirror connection ids are LiteNetLib peer ids plus one.
fn conn_of(peer: litenet::PeerId) -> ConnectionId {
    peer + 1
}

fn peer_of(conn: ConnectionId) -> litenet::PeerId {
    conn - 1
}

impl NetDriver {
    pub fn bind(
        addr: SocketAddr,
        transport: litenet::Config,
        server: ServerConfig,
    ) -> io::Result<Self> {
        Ok(Self {
            udp: UdpHost::bind(addr, transport)?,
            mirror: MirrorServer::new(server),
            start: Instant::now(),
        })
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
        crate::thread_snapshot::TransportSnapshot {
            datagrams,
            bytes,
            reliable_bytes: self.udp.host.reliable_bytes(),
            max_peer_reliable_bytes: self.udp.host.max_peer_reliable_bytes(),
            pending_requests: self.udp.host.pending_requests(),
        }
    }
    /// `NetworkTime.localTime`.
    pub fn now(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }

    pub fn peer_addr(&self, conn: ConnectionId) -> Option<SocketAddr> {
        self.udp.host.peer_addr(peer_of(conn))
    }

    /// One server frame: transport receive (early update), then the send tick (late update).
    /// Game events are left in [`MirrorServer::poll_event`].
    pub fn poll(&mut self, handler: &mut impl NetHandler) -> io::Result<()> {
        self.poll_receive(handler)?;
        self.poll_send(handler)
    }

    /// The receive half of [`Self::poll`]: transport, event translation and Mirror dispatch.
    /// Split out so the caller can time the phases separately.
    pub fn poll_receive(&mut self, handler: &mut impl NetHandler) -> io::Result<()> {
        self.udp.poll()?;
        let now = self.now();
        let events: Vec<Event> = std::iter::from_fn(|| self.udp.host.poll_event()).collect();
        let mut pending = events
            .iter()
            .filter(|e| matches!(e, Event::ConnectionRequest { .. }))
            .count();
        for event in events {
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
                Event::Connected { peer, .. } => self.mirror.on_connected(conn_of(peer), now),
                Event::Disconnected { peer, .. } => self.mirror.on_disconnected(conn_of(peer)),
                Event::Receive { peer, data, .. } => self.mirror.on_data(conn_of(peer), &data, now),
            }
        }
        Ok(())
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
            let result = self
                .udp
                .host
                .send(peer_of(t.conn), t.channel, t.delivery, &t.data);
            if result.is_err() && is_reliable_delivery(t.delivery) {
                // A reliable batch cannot be silently discarded. Queue overflow already
                // disconnects in Host::send; for other errors terminate the affected peer too.
                // If it has already departed, disconnect is a no-op.
                self.udp.host.disconnect(peer_of(t.conn), &[]);
            }
        }
        while let Some(conn) = self.mirror.poll_disconnect() {
            self.udp.host.disconnect(peer_of(conn), &[]);
            self.mirror.on_disconnected(conn);
        }
    }
}
