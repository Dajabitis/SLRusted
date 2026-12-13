//! Experimental bounded owner/transport-thread boundary.
//!
//! This adapter is not yet wired into `NetDriver` by default. Queue overflow isolates
//! the offending peer (disconnect + shed, accounted in `Stats::overflows`), mirroring
//! the sequential Host's per-peer budgets instead of failing the whole transport.

use std::collections::{HashMap, VecDeque};
use std::io;
use std::net::SocketAddr;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use litenet::{Config, DeliveryMethod, Event, PeerId, UdpHost};

use crate::driver::{ConnectionMap, RequestAnswer};
use crate::server::is_reliable_delivery;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PeerKey {
    pub peer: PeerId,
    pub generation: u64,
}

#[derive(Debug)]
pub enum TransportEvent {
    Request {
        token: u64,
        addr: SocketAddr,
        data: Vec<u8>,
    },
    Connected {
        key: PeerKey,
        addr: SocketAddr,
    },
    Disconnected {
        key: PeerKey,
    },
    Receive {
        key: PeerKey,
        data: Vec<u8>,
    },
}

#[derive(Debug)]
pub enum TransportCommand {
    Decision {
        token: u64,
        addr: SocketAddr,
        answer: RequestAnswer,
    },
    Send {
        key: PeerKey,
        channel: u8,
        delivery: DeliveryMethod,
        data: Vec<u8>,
    },
    Disconnect {
        key: PeerKey,
        data: Vec<u8>,
    },
    SetMetrics(Arc<sl_metrics::Metrics>),
}

/// The peer a command targets, if any (Decision/SetMetrics have none yet).
fn command_peer(command: &TransportCommand) -> Option<PeerKey> {
    match command {
        TransportCommand::Send { key, .. } | TransportCommand::Disconnect { key, .. } => Some(*key),
        TransportCommand::Decision { .. } | TransportCommand::SetMetrics(_) => None,
    }
}

impl TransportEvent {
    /// The peer an event belongs to, if any (connection requests have none yet).
    fn peer_key(&self) -> Option<PeerKey> {
        match self {
            TransportEvent::Connected { key, .. }
            | TransportEvent::Disconnected { key }
            | TransportEvent::Receive { key, .. } => Some(*key),
            TransportEvent::Request { .. } => None,
        }
    }

    fn bytes(&self) -> usize {
        match self {
            Self::Request { data, .. } | Self::Receive { data, .. } => data.len(),
            _ => 0,
        }
    }
}

impl TransportCommand {
    fn bytes(&self) -> usize {
        match self {
            Self::Send { data, .. }
            | Self::Disconnect { data, .. }
            | Self::Decision {
                answer: RequestAnswer::Reject { data, .. },
                ..
            } => data.len(),
            _ => 0,
        }
    }
}

struct Envelope<T> {
    value: T,
    bytes: usize,
    created: Instant,
}

struct Queue<T> {
    entries: VecDeque<Envelope<T>>,
    bytes: usize,
}

impl<T> Default for Queue<T> {
    fn default() -> Self {
        Self {
            entries: VecDeque::new(),
            bytes: 0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub messages: usize,
    pub bytes: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            messages: 8192,
            bytes: 16 * 1024 * 1024,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub stopped: bool,
    pub shutting_down: bool,
    pub failed: bool,
    pub commands: usize,
    pub command_bytes: usize,
    /// Full dequeued batch, charged until its processing completes. It may include commands
    /// already handed to Host within that batch.
    pub in_flight_commands: usize,
    pub in_flight_command_bytes: usize,
    pub events: usize,
    pub event_bytes: usize,
    pub commands_processed: u64,
    pub events_processed: u64,
    pub command_latency_ns: u128,
    pub event_latency_ns: u128,
    pub work_ns: u128,
    pub wait_ns: u128,
    pub stale_commands: u64,
    pub overflows: u64,
    /// Cumulative CPU time on the network thread, sampled at most once per second.
    pub cpu_ns: Option<u64>,
    /// Monotonic elapsed time of the CPU sample since thread startup.
    pub cpu_sample_wall_ns: Option<u64>,
}

#[derive(Default)]
struct State {
    commands: Queue<TransportCommand>,
    events: Queue<TransportEvent>,
    stats: Stats,
    stopped: bool,
    shutdown: bool,
    shutdown_deadline: Option<Instant>,
    shutdown_report: Option<ShutdownReport>,
    error: Option<String>,
    metrics: Option<Arc<sl_metrics::Metrics>>,
    snapshot: crate::thread_snapshot::TransportSnapshot,
}

/// Transport queue charges, not application-message or client-delivery counts.
#[derive(Clone, Copy, Debug, Default)]
pub struct ShutdownReport {
    pub outstanding_reliable_bytes: usize,
    pub discarded_reliable_bytes: u64,
    pub rejected_reliable_commands: u64,
    pub deadline_expired: bool,
}

struct Shared {
    state: Mutex<State>,
    wake: Condvar,
    limits: Limits,
}

fn push<T>(queue: &mut Queue<T>, value: T, bytes: usize, limits: Limits) -> Result<(), T> {
    if queue.entries.len() >= limits.messages || bytes > limits.bytes.saturating_sub(queue.bytes) {
        return Err(value);
    }
    queue.bytes += bytes;
    queue.entries.push_back(Envelope {
        value,
        bytes,
        created: Instant::now(),
    });
    Ok(())
}

fn pop<T>(queue: &mut Queue<T>) -> Option<Envelope<T>> {
    let item = queue.entries.pop_front()?;
    queue.bytes -= item.bytes;
    Some(item)
}

/// The owner never waits on the worker for a command or event. Dropping it requests
/// shutdown, drains accepted commands and joins the worker.
pub struct ThreadTransport {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
    addr: SocketAddr,
}

impl ThreadTransport {
    pub fn bind(addr: SocketAddr, config: Config, limits: Limits) -> io::Result<Self> {
        if limits.messages == 0 || limits.bytes == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "zero transport queue limit",
            ));
        }
        let udp = UdpHost::bind(addr, config)?;
        let addr = udp.local_addr()?;
        let shared = Arc::new(Shared {
            state: Mutex::new(State::default()),
            wake: Condvar::new(),
            limits,
        });
        let thread_shared = shared.clone();
        let thread = thread::Builder::new()
            .name("sl-network-experiment".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    run(udp, &thread_shared)
                }));
                if result.is_err() {
                    let mut state = thread_shared
                        .state
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    state.error = Some("network thread panicked".into());
                    state.stopped = true;
                    if let Some(metrics) = state.metrics.as_ref()
                        && let Some(mut sample) = metrics.network_thread()
                    {
                        sample.state = 3;
                        metrics.set_network_thread(sample);
                    }
                    thread_shared.wake.notify_all();
                }
            })?;
        Ok(Self {
            shared,
            thread: Some(thread),
            addr,
        })
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn submit(&self, command: TransportCommand) -> io::Result<()> {
        let mut state = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        check(&state)?;
        let peer = command_peer(&command);
        let bytes = command.bytes();
        if push(&mut state.commands, command, bytes, self.shared.limits).is_err() {
            // Per-peer isolation, mirroring the sequential Host: an overflow sheds
            // this command and disconnects only the offending peer (its client
            // reconnects); the transport stays alive for everyone else. A peer-less
            // command (Decision/SetMetrics) is simply shed — a lost Decision makes
            // that one client retry its connect, never a server-wide failure.
            state.stats.overflows += 1;
            if let Some(key) = peer {
                let already_disconnecting = state.commands.entries.iter().any(|entry| {
                    matches!(&entry.value, TransportCommand::Disconnect { key: k, .. } if *k == key)
                });
                if !already_disconnecting {
                    state.commands.entries.push_back(Envelope {
                        value: TransportCommand::Disconnect {
                            key,
                            data: Vec::new(),
                        },
                        bytes: 0,
                        created: Instant::now(),
                    });
                }
            }
            self.shared.wake.notify_one();
            return Ok(());
        }
        self.shared.wake.notify_one();
        Ok(())
    }

    pub fn poll_event(&self) -> io::Result<Option<TransportEvent>> {
        let mut state = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        check(&state)?;
        let Some(item) = pop(&mut state.events) else {
            return Ok(None);
        };
        state.stats.events_processed += 1;
        state.stats.event_latency_ns += item.created.elapsed().as_nanos();
        Ok(Some(item.value))
    }

    pub fn stats(&self) -> Stats {
        let state = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        Stats {
            stopped: state.stopped,
            shutting_down: state.shutdown,
            failed: state.error.is_some(),
            commands: state.commands.entries.len(),
            command_bytes: state.commands.bytes,
            events: state.events.entries.len(),
            event_bytes: state.events.bytes,
            ..state.stats
        }
    }

    /// Latest transport snapshot; values can change until the worker polls again.
    pub fn transport_snapshot(&self) -> crate::thread_snapshot::TransportSnapshot {
        self.shared
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .snapshot
    }

    /// Drain admitted work and service ACK/retransmission until empty or the deadline.
    pub fn shutdown(&mut self, timeout: Duration) -> io::Result<ShutdownReport> {
        {
            let mut state = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
            check(&state)?;
            state.shutdown = true;
            state.shutdown_deadline = Instant::now()
                .checked_add(timeout)
                .or_else(|| Some(Instant::now()));
            self.shared.wake.notify_one();
        }
        if let Some(thread) = self.thread.take() {
            thread
                .join()
                .map_err(|_| io::Error::other("network thread panicked"))?;
        }
        let state = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(error) = &state.error {
            return Err(io::Error::other(error.clone()));
        }
        state
            .shutdown_report
            .ok_or_else(|| io::Error::other("network shutdown did not finish"))
    }
}

fn check(state: &State) -> io::Result<()> {
    if let Some(error) = &state.error {
        return Err(io::Error::other(error.clone()));
    }
    if state.stopped || state.shutdown {
        return Err(io::Error::other("transport stopped"));
    }
    Ok(())
}

impl Drop for ThreadTransport {
    fn drop(&mut self) {
        if self.thread.is_none() {
            return;
        }
        let mut state = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        state.shutdown = true;
        state.shutdown_deadline = Some(Instant::now());
        self.shared.wake.notify_one();
        drop(state);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(mut udp: UdpHost, shared: &Shared) {
    let mut peers = HashMap::<PeerId, u64>::new();
    let mut requests = HashMap::<SocketAddr, (u64, Instant, (i64, u8, i32))>::new();
    let request_timeout =
        Duration::from_millis(udp.host.config().limits.pending_request_timeout_ms.into());
    let mut next = 0u64;
    let cpu_origin = sl_profiling::clock::thread_cpu_ns();
    let cpu_sample_origin = Instant::now();
    let mut last_cpu_sample = Instant::now();
    let mut metrics: Option<Arc<sl_metrics::Metrics>> = None;
    let mut shutdown_discard_baseline = None;
    let mut rejected_reliable = 0u64;
    loop {
        let start = Instant::now();
        let (commands, shutdown, flight_bytes) = {
            let mut state = shared.state.lock().unwrap_or_else(|e| e.into_inner());
            if state.stopped {
                if let Some(metrics) = metrics.as_ref()
                    && let Some(mut sample) = metrics.network_thread()
                {
                    sample.state = if state.error.is_some() { 3 } else { 2 };
                    sample.overflows = state.stats.overflows;
                    metrics.set_network_thread(sample);
                }
                break;
            }
            let mut commands = Vec::new();
            while let Some(item) = pop(&mut state.commands) {
                state.stats.commands_processed += 1;
                state.stats.command_latency_ns += item.created.elapsed().as_nanos();
                state.stats.in_flight_commands += 1;
                state.stats.in_flight_command_bytes += item.bytes;
                commands.push(item.value);
            }
            let flight_bytes = state.stats.in_flight_command_bytes;
            (commands, state.shutdown, flight_bytes)
        };
        let has_commands = !commands.is_empty();
        if has_commands && let Some(metrics) = metrics.as_ref().filter(|m| m.enabled()) {
            metrics
                .network_thread_in_flight_commands
                .set(commands.len() as u64);
            metrics
                .network_thread_in_flight_bytes
                .set(flight_bytes as u64);
        }
        let mut stale = 0;
        if shutdown && shutdown_discard_baseline.is_none() {
            shutdown_discard_baseline = Some(udp.host.reliable_discarded_bytes());
        }
        for command in commands {
            match command {
                TransportCommand::SetMetrics(value) => {
                    udp.host.set_metrics(value.clone());
                    shared
                        .state
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .metrics = Some(value.clone());
                    metrics = Some(value);
                }
                TransportCommand::Decision {
                    token,
                    addr,
                    answer,
                } => {
                    if requests.get(&addr).is_none_or(|(current, started, _)| {
                        *current != token || started.elapsed() >= request_timeout
                    }) {
                        stale += 1;
                        continue;
                    }
                    let Some((_, _, request_id)) = requests.remove(&addr) else {
                        stale += 1;
                        continue;
                    };
                    if !udp.host.request_is_current(addr, request_id) {
                        udp.host.discard_request(addr);
                        stale += 1;
                        continue;
                    }
                    match answer {
                        RequestAnswer::Accept => {
                            udp.host.accept(addr);
                        }
                        RequestAnswer::Reject { data, force } => {
                            udp.host.reject(addr, &data, force)
                        }
                        RequestAnswer::Ignore => {}
                    }
                }
                TransportCommand::Send {
                    key,
                    channel,
                    delivery,
                    data,
                } => {
                    if peers.get(&key.peer) != Some(&key.generation) {
                        if shutdown && is_reliable_delivery(delivery) {
                            rejected_reliable += 1;
                        }
                        stale += 1;
                        continue;
                    }
                    if udp.host.send(key.peer, channel, delivery, &data).is_err()
                        && is_reliable_delivery(delivery)
                    {
                        if shutdown {
                            rejected_reliable += 1;
                        }
                        // Match the sequential driver: a failed reliable send terminates
                        // the peer with no disconnect payload, never the message bytes.
                        udp.host.disconnect(key.peer, &[]);
                    }
                }
                TransportCommand::Disconnect { key, data } => {
                    if peers.get(&key.peer) == Some(&key.generation) {
                        udp.host.disconnect(key.peer, &data);
                    } else {
                        stale += 1;
                    }
                }
            }
        }
        requests.retain(|_, (_, started, _)| started.elapsed() < request_timeout);
        let result = udp.poll();
        let mut events = Vec::new();
        while let Some(event) = udp.host.poll_event() {
            let event = match event {
                Event::ConnectionRequest {
                    addr,
                    data,
                    request_id,
                } => {
                    next = next.wrapping_add(1);
                    requests.insert(addr, (next, Instant::now(), request_id));
                    Some(TransportEvent::Request {
                        token: next,
                        addr,
                        data,
                    })
                }
                Event::Connected { peer, addr } => {
                    next = next.wrapping_add(1);
                    peers.insert(peer, next);
                    Some(TransportEvent::Connected {
                        key: PeerKey {
                            peer,
                            generation: next,
                        },
                        addr,
                    })
                }
                Event::Disconnected { peer, .. } => {
                    peers
                        .remove(&peer)
                        .map(|generation| TransportEvent::Disconnected {
                            key: PeerKey { peer, generation },
                        })
                }
                Event::Receive { peer, data, .. } => {
                    peers
                        .get(&peer)
                        .copied()
                        .map(|generation| TransportEvent::Receive {
                            key: PeerKey { peer, generation },
                            data,
                        })
                }
            };
            if let Some(event) = event {
                events.push(event);
            }
        }
        let mut state = shared.state.lock().unwrap_or_else(|e| e.into_inner());
        let (datagrams, bytes) = udp.host.transmit_queue();
        let (effective_acks, reliable_retransmits) = udp.host.reliable_activity();
        let sample_due = last_cpu_sample.elapsed() >= Duration::from_secs(1);
        let max_peer_reliable_bytes = if sample_due {
            udp.host.max_peer_reliable_bytes()
        } else {
            state.snapshot.max_peer_reliable_bytes
        };
        state.snapshot = crate::thread_snapshot::TransportSnapshot {
            datagrams,
            bytes,
            reliable_bytes: udp.host.reliable_bytes(),
            effective_acks,
            reliable_retransmits,
            max_peer_reliable_bytes,
            pending_requests: udp.host.pending_requests(),
        };
        state.stats.in_flight_commands = 0;
        state.stats.in_flight_command_bytes = 0;
        if has_commands && let Some(metrics) = metrics.as_ref().filter(|m| m.enabled()) {
            metrics.network_thread_in_flight_commands.set(0);
            metrics.network_thread_in_flight_bytes.set(0);
        }
        if sample_due {
            state.stats.cpu_ns = sl_profiling::clock::thread_cpu_ns()
                .zip(cpu_origin)
                .map(|(now, start)| now.saturating_sub(start));
            state.stats.cpu_sample_wall_ns = state
                .stats
                .cpu_ns
                .map(|_| u64::try_from(cpu_sample_origin.elapsed().as_nanos()).unwrap_or(u64::MAX));
            last_cpu_sample = Instant::now();
        }
        state.stats.stale_commands += stale;
        state.stats.work_ns += start.elapsed().as_nanos();
        if let Err(error) = result {
            state.error = Some(error.to_string());
            state.stopped = true;
        }
        for event in events {
            if shutdown || state.error.is_some() {
                continue;
            }
            let bytes = event.bytes();
            if let Err(event) = push(&mut state.events, event, bytes, shared.limits) {
                state.stats.overflows += 1;
                if event.peer_key().is_none() || !matches!(event, TransportEvent::Receive { .. }) {
                    // Lifecycle/control events (Request/Connected/Disconnected) must
                    // never be shed: losing a Disconnected strands the owner's Mirror
                    // connection forever. Force-deliver past the limit (accounted).
                    state.events.entries.push_back(Envelope {
                        value: event,
                        bytes,
                        created: Instant::now(),
                    });
                    state.events.bytes += bytes;
                } else if let Some(key) = event.peer_key() {
                    // Data event from a flooding peer: shed it and disconnect only
                    // that peer in Host; the transport keeps serving everyone else.
                    udp.host.disconnect(key.peer, &[]);
                }
            }
        }
        if (sample_due || state.stopped || shutdown)
            && let Some(metrics) = metrics.as_ref()
        {
            let stats = state.stats;
            let sat = |value: u128| u64::try_from(value).unwrap_or(u64::MAX);
            metrics.set_network_thread(sl_metrics::NetworkThreadSnapshot {
                state: if state.error.is_some() {
                    3
                } else if state.stopped {
                    2
                } else if state.shutdown {
                    1
                } else {
                    0
                },
                commands: state.commands.entries.len() as u64,
                command_bytes: state.commands.bytes as u64,
                events: state.events.entries.len() as u64,
                event_bytes: state.events.bytes as u64,
                commands_processed: stats.commands_processed,
                events_processed: stats.events_processed,
                command_latency_ns: sat(stats.command_latency_ns),
                event_latency_ns: sat(stats.event_latency_ns),
                work_ns: sat(stats.work_ns),
                wait_ns: sat(stats.wait_ns),
                cpu_ns: stats.cpu_ns,
                cpu_sample_wall_ns: stats.cpu_sample_wall_ns,
                stale_commands: stats.stale_commands,
                overflows: stats.overflows,
            });
        }
        if state.error.is_some() {
            break;
        }
        if shutdown {
            let outstanding = udp.host.reliable_bytes();
            let expired = state
                .shutdown_deadline
                .is_none_or(|deadline| Instant::now() >= deadline);
            // Admitted commands still sitting in the handoff queue have not reached
            // Host yet: exiting on `outstanding == 0` alone would silently drop them
            // while reporting a clean drain. Wait for the queue to empty first; on
            // expiry, account the queued reliable sends as rejected instead.
            let queued_reliable = state
                .commands
                .entries
                .iter()
                .filter(|entry| {
                    matches!(&entry.value, TransportCommand::Send { delivery, .. } if is_reliable_delivery(*delivery))
                })
                .count() as u64;
            if (outstanding == 0 && state.commands.entries.is_empty()) || expired {
                if expired {
                    rejected_reliable += queued_reliable;
                }
                state.shutdown_report = Some(ShutdownReport {
                    outstanding_reliable_bytes: outstanding,
                    discarded_reliable_bytes: udp
                        .host
                        .reliable_discarded_bytes()
                        .saturating_sub(shutdown_discard_baseline.unwrap_or(0)),
                    rejected_reliable_commands: rejected_reliable,
                    deadline_expired: expired && outstanding != 0,
                });
                break;
            }
        }
        if state.stopped {
            break;
        }
        if state.commands.entries.is_empty() {
            let wait = Instant::now();
            let (mut guard, _) = shared
                .wake
                .wait_timeout(state, Duration::from_millis(1))
                .unwrap_or_else(|e| e.into_inner());
            guard.stats.wait_ns += wait.elapsed().as_nanos();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn connected_transport() -> (ThreadTransport, UdpHost, PeerKey) {
        connected_transport_with_config(Config::default())
    }

    fn connected_transport_with_config(config: Config) -> (ThreadTransport, UdpHost, PeerKey) {
        let any = "127.0.0.1:0".parse().unwrap();
        let transport = ThreadTransport::bind(any, config, Limits::default()).unwrap();
        let mut client = UdpHost::bind(any, Config::default()).unwrap();
        client
            .host
            .connect(transport.local_addr(), b"request")
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            client.poll().unwrap();
            while let Some(event) = transport.poll_event().unwrap() {
                match event {
                    TransportEvent::Request { token, addr, .. } => transport
                        .submit(TransportCommand::Decision {
                            token,
                            addr,
                            answer: RequestAnswer::Accept,
                        })
                        .unwrap(),
                    TransportEvent::Connected { key, .. } => return (transport, client, key),
                    _ => {}
                }
            }
            assert!(Instant::now() < deadline, "connection timed out");
            thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn slow_peer_overflow_does_not_prevent_delivery_to_healthy_peer() {
        let mut config = Config::default();
        config.limits.max_reliable_bytes_per_peer = 64 * 1024;
        let (transport, _slow, slow_key) = connected_transport_with_config(config);
        let any = "127.0.0.1:0".parse().unwrap();
        let mut fast = UdpHost::bind(any, Config::default()).unwrap();
        fast.host.connect(transport.local_addr(), b"fast").unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut fast_key = None;
        while fast_key.is_none() {
            fast.poll().unwrap();
            while let Some(event) = transport.poll_event().unwrap() {
                match event {
                    TransportEvent::Request { token, addr, .. } => transport
                        .submit(TransportCommand::Decision {
                            token,
                            addr,
                            answer: RequestAnswer::Accept,
                        })
                        .unwrap(),
                    TransportEvent::Connected { key, .. } => fast_key = Some(key),
                    _ => {}
                }
            }
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(1));
        }
        for _ in 0..8 {
            transport
                .submit(TransportCommand::Send {
                    key: slow_key,
                    channel: 0,
                    delivery: DeliveryMethod::ReliableOrdered,
                    data: vec![1; 16 * 1024],
                })
                .unwrap();
        }
        transport
            .submit(TransportCommand::Send {
                key: fast_key.unwrap(),
                channel: 0,
                delivery: DeliveryMethod::ReliableOrdered,
                data: b"healthy".to_vec(),
            })
            .unwrap();
        let mut got = Vec::new();
        let mut slow_closed = false;
        while Instant::now() < deadline && (got.is_empty() || !slow_closed) {
            fast.poll().unwrap();
            while let Some(event) = fast.host.poll_event() {
                if let Event::Receive { data, .. } = event {
                    got.push(data);
                }
            }
            while let Some(event) = transport.poll_event().unwrap() {
                if matches!(event, TransportEvent::Disconnected { key } if key == slow_key) {
                    slow_closed = true;
                }
            }
            thread::sleep(Duration::from_millis(1));
        }
        assert!(slow_closed, "slow peer must exceed its own reliable budget");
        assert_eq!(got, vec![b"healthy".to_vec()]);
        assert_eq!(
            transport.stats().overflows,
            0,
            "handoff queue did not overflow"
        );
        let drain_deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < drain_deadline {
            fast.poll().unwrap();
            if transport.stats().command_bytes == 0
                && transport.transport_snapshot().reliable_bytes == 0
            {
                break;
            }
            thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(transport.stats().command_bytes, 0);
        assert_eq!(transport.transport_snapshot().reliable_bytes, 0);
    }

    #[test]
    fn reliable_backlog_drains_after_repeated_bursts() {
        let (transport, mut client, key) = connected_transport();
        for cycle in 0u8..10 {
            for sequence in 0u8..32 {
                transport
                    .submit(TransportCommand::Send {
                        key,
                        channel: 0,
                        delivery: DeliveryMethod::ReliableOrdered,
                        data: vec![cycle, sequence],
                    })
                    .unwrap();
            }
            let deadline = Instant::now() + Duration::from_secs(3);
            let mut received = Vec::new();
            while Instant::now() < deadline {
                client.poll().unwrap();
                while let Some(event) = client.host.poll_event() {
                    if let Event::Receive { data, .. } = event {
                        received.push(data);
                    }
                }
                let stats = transport.stats();
                assert!(
                    stats.commands <= Limits::default().messages
                        && stats.command_bytes <= Limits::default().bytes
                );
                if received.len() == 32
                    && stats.commands == 0
                    && transport.transport_snapshot().reliable_bytes == 0
                {
                    break;
                }
                thread::sleep(Duration::from_millis(1));
            }
            assert_eq!(
                received,
                (0u8..32).map(|seq| vec![cycle, seq]).collect::<Vec<_>>()
            );
            assert_eq!(transport.stats().command_bytes, 0);
            assert_eq!(transport.transport_snapshot().reliable_bytes, 0);
        }
    }

    #[test]
    fn reused_peer_id_rejects_old_generation() {
        let any = "127.0.0.1:0".parse().unwrap();
        let config = Config {
            disconnect_timeout_ms: 60,
            ..Config::default()
        };
        let transport = ThreadTransport::bind(any, config, Limits::default()).unwrap();
        let mut first = UdpHost::bind(any, Config::default()).unwrap();
        first
            .host
            .connect(transport.local_addr(), b"first")
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut old = None;
        while old.is_none() {
            first.poll().unwrap();
            while let Some(event) = transport.poll_event().unwrap() {
                match event {
                    TransportEvent::Request { token, addr, .. } => transport
                        .submit(TransportCommand::Decision {
                            token,
                            addr,
                            answer: RequestAnswer::Accept,
                        })
                        .unwrap(),
                    TransportEvent::Connected { key, .. } => old = Some(key),
                    _ => {}
                }
            }
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(1));
        }
        let old = old.unwrap();
        transport
            .submit(TransportCommand::Disconnect {
                key: old,
                data: Vec::new(),
            })
            .unwrap();
        let mut disconnected = false;
        while !disconnected {
            first.poll().unwrap();
            while let Some(event) = transport.poll_event().unwrap() {
                if matches!(event, TransportEvent::Disconnected { key } if key == old) {
                    disconnected = true;
                }
            }
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(1));
        }
        // Host retains a disconnected slot for one timeout before recycling it.
        thread::sleep(Duration::from_millis(200));
        let mut second = UdpHost::bind(any, Config::default()).unwrap();
        second
            .host
            .connect(transport.local_addr(), b"second")
            .unwrap();
        let mut new = None;
        while new.is_none() {
            second.poll().unwrap();
            while let Some(event) = transport.poll_event().unwrap() {
                match event {
                    TransportEvent::Request { token, addr, .. } => transport
                        .submit(TransportCommand::Decision {
                            token,
                            addr,
                            answer: RequestAnswer::Accept,
                        })
                        .unwrap(),
                    TransportEvent::Connected { key, .. } => new = Some(key),
                    _ => {}
                }
            }
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(1));
        }
        let new = new.unwrap();
        assert_eq!(new.peer, old.peer);
        assert_ne!(new.generation, old.generation);
        for (key, data) in [(old, b"stale".to_vec()), (new, b"current".to_vec())] {
            transport
                .submit(TransportCommand::Send {
                    key,
                    channel: 0,
                    delivery: DeliveryMethod::ReliableOrdered,
                    data,
                })
                .unwrap();
        }
        let mut received = Vec::new();
        let until = Instant::now() + Duration::from_millis(200);
        while Instant::now() < until {
            second.poll().unwrap();
            while let Some(event) = second.host.poll_event() {
                if let Event::Receive { data, .. } = event {
                    received.push(data);
                }
            }
            thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(received, vec![b"current".to_vec()]);
        assert_eq!(transport.stats().stale_commands, 1);
    }

    #[test]
    fn shutdown_reports_unacknowledged_backlog_at_deadline() {
        let (mut transport, _client, key) = connected_transport();
        transport
            .submit(TransportCommand::Send {
                key,
                channel: 0,
                delivery: DeliveryMethod::ReliableOrdered,
                data: vec![5; 4000],
            })
            .unwrap();
        let start = Instant::now();
        let report = transport.shutdown(Duration::from_millis(80)).unwrap();
        assert!(report.deadline_expired);
        assert!(report.outstanding_reliable_bytes >= 4000);
        assert!(start.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn shutdown_drains_acknowledged_fragmented_message() {
        let (mut transport, mut client, key) = connected_transport();
        let payload = vec![0x6a; 4000];
        transport
            .submit(TransportCommand::Send {
                key,
                channel: 0,
                delivery: DeliveryMethod::ReliableOrdered,
                data: payload.clone(),
            })
            .unwrap();
        let receiver = thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(3);
            let mut messages = Vec::new();
            while Instant::now() < deadline {
                client.poll().unwrap();
                while let Some(event) = client.host.poll_event() {
                    if let Event::Receive { data, .. } = event {
                        messages.push(data);
                    }
                }
                if !messages.is_empty() {
                    break;
                }
                thread::sleep(Duration::from_millis(1));
            }
            // Give the server time to receive the ACK after reassembly.
            for _ in 0..50 {
                client.poll().unwrap();
                thread::sleep(Duration::from_millis(1));
            }
            messages
        });
        let report = transport.shutdown(Duration::from_secs(2)).unwrap();
        assert_eq!(receiver.join().unwrap(), vec![payload]);
        assert_eq!(report.outstanding_reliable_bytes, 0);
        assert_eq!(report.discarded_reliable_bytes, 0);
        assert_eq!(report.rejected_reliable_commands, 0);
        assert!(!report.deadline_expired);
    }

    #[test]
    fn reliable_fragment_is_retransmitted_after_udp_loss() {
        use litenet::packet::Property;
        let any = "127.0.0.1:0".parse().unwrap();
        let mut transport =
            ThreadTransport::bind(any, Config::default(), Limits::default()).unwrap();
        let mut client = UdpHost::bind(any, Config::default()).unwrap();
        let client_addr = client.local_addr().unwrap();
        let proxy = std::net::UdpSocket::bind(any).unwrap();
        proxy.set_nonblocking(true).unwrap();
        client
            .host
            .connect(proxy.local_addr().unwrap(), b"request")
            .unwrap();
        let mut key = None;
        let mut sent = false;
        let mut dropped = false;
        let mut received = Vec::new();
        let payload = vec![0x5a; 4000];
        let deadline = Instant::now() + Duration::from_secs(8);
        let mut buf = [0u8; 65536];
        while Instant::now() < deadline && received.is_empty() {
            client.poll().unwrap();
            while let Ok((len, from)) = proxy.recv_from(&mut buf) {
                if from == transport.local_addr() {
                    if sent && !dropped && buf[0] & 0x1f == Property::Channeled as u8 {
                        dropped = true;
                    } else {
                        proxy.send_to(&buf[..len], client_addr).unwrap();
                    }
                } else {
                    proxy.send_to(&buf[..len], transport.local_addr()).unwrap();
                }
            }
            while let Some(event) = transport.poll_event().unwrap() {
                match event {
                    TransportEvent::Request { token, addr, .. } => transport
                        .submit(TransportCommand::Decision {
                            token,
                            addr,
                            answer: RequestAnswer::Accept,
                        })
                        .unwrap(),
                    TransportEvent::Connected { key: connected, .. } => key = Some(connected),
                    _ => {}
                }
            }
            if let Some(key) = key.filter(|_| !sent) {
                transport
                    .submit(TransportCommand::Send {
                        key,
                        channel: 0,
                        delivery: DeliveryMethod::ReliableOrdered,
                        data: payload.clone(),
                    })
                    .unwrap();
                sent = true;
            }
            while let Some(event) = client.host.poll_event() {
                if let Event::Receive { data, .. } = event {
                    received.push(data);
                }
            }
            thread::sleep(Duration::from_millis(1));
        }
        assert!(dropped, "proxy did not drop a channeled packet");
        assert_eq!(received, vec![payload]);
        let snapshot = transport.transport_snapshot();
        assert!(
            snapshot.effective_acks > 0,
            "earlier fragments were acknowledged"
        );
        assert!(
            snapshot.reliable_retransmits > 0,
            "missing fragment was retried"
        );
        let report = transport.shutdown(Duration::from_millis(25)).unwrap();
        assert!(report.outstanding_reliable_bytes > 0 || report.discarded_reliable_bytes == 0);
    }

    #[test]
    fn reliable_order_survives_twelve_seconds_of_total_data_loss() {
        use litenet::packet::Property;
        let any = "127.0.0.1:0".parse().unwrap();
        let mut transport =
            ThreadTransport::bind(any, Config::default(), Limits::default()).unwrap();
        let mut client = UdpHost::bind(any, Config::default()).unwrap();
        let client_addr = client.local_addr().unwrap();
        let proxy = std::net::UdpSocket::bind(any).unwrap();
        proxy.set_nonblocking(true).unwrap();
        client
            .host
            .connect(proxy.local_addr().unwrap(), b"request")
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut loss_until = None;
        let mut dropped = 0;
        let mut received = Vec::new();
        let mut buf = [0u8; 65536];
        while Instant::now() < deadline {
            client.poll().unwrap();
            while let Ok((len, from)) = proxy.recv_from(&mut buf) {
                if from == transport.local_addr() {
                    if loss_until.is_some_and(|until| Instant::now() < until)
                        && buf[0] & 0x1f == Property::Channeled as u8
                    {
                        dropped += 1;
                    } else {
                        proxy.send_to(&buf[..len], client_addr).unwrap();
                    }
                } else {
                    proxy.send_to(&buf[..len], transport.local_addr()).unwrap();
                }
            }
            while let Some(event) = transport.poll_event().unwrap() {
                match event {
                    TransportEvent::Request { token, addr, .. } => transport
                        .submit(TransportCommand::Decision {
                            token,
                            addr,
                            answer: RequestAnswer::Accept,
                        })
                        .unwrap(),
                    TransportEvent::Connected { key, .. } => {
                        loss_until = Some(Instant::now() + Duration::from_secs(12));
                        for seq in 0u8..32 {
                            transport
                                .submit(TransportCommand::Send {
                                    key,
                                    channel: 0,
                                    delivery: DeliveryMethod::ReliableOrdered,
                                    data: vec![seq; 1500],
                                })
                                .unwrap();
                        }
                    }
                    _ => {}
                }
            }
            while let Some(event) = client.host.poll_event() {
                if let Event::Receive { data, .. } = event {
                    received.push(data);
                }
            }
            if received.len() == 32
                && loss_until
                    .is_some_and(|until| Instant::now() > until + Duration::from_millis(250))
            {
                break;
            }
            thread::sleep(Duration::from_millis(1));
        }
        assert!(dropped > 1, "loss window must include retransmissions");
        assert_eq!(
            received,
            (0u8..32).map(|seq| vec![seq; 1500]).collect::<Vec<_>>()
        );
        // Continue relaying ACKs until the actual transport backlog drains.
        let drain = Instant::now() + Duration::from_secs(2);
        while Instant::now() < drain && transport.transport_snapshot().reliable_bytes != 0 {
            client.poll().unwrap();
            while let Ok((len, from)) = proxy.recv_from(&mut buf) {
                proxy
                    .send_to(
                        &buf[..len],
                        if from == transport.local_addr() {
                            client_addr
                        } else {
                            transport.local_addr()
                        },
                    )
                    .unwrap();
            }
            thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(
            transport
                .shutdown(Duration::from_millis(200))
                .unwrap()
                .outstanding_reliable_bytes,
            0
        );
    }

    #[test]
    fn bounded_queue_rejects_count_and_bytes() {
        let mut queue = Queue::default();
        let limits = Limits {
            messages: 2,
            bytes: 3,
        };
        assert!(push(&mut queue, 1, 2, limits).is_ok());
        assert!(push(&mut queue, 2, 2, limits).is_err());
        assert!(push(&mut queue, 3, 1, limits).is_ok());
        assert!(push(&mut queue, 4, 0, limits).is_err());
        assert_eq!(pop(&mut queue).unwrap().value, 1);
        assert_eq!(queue.bytes, 1);
    }

    /// Round-2 review: command-queue overflow sheds the command and disconnects only
    /// that peer; the transport itself stays alive (no fatal error state).
    #[test]
    fn overflow_is_accounted_per_peer_and_transport_survives() {
        let transport = ThreadTransport::bind(
            "127.0.0.1:0".parse().unwrap(),
            Config::default(),
            Limits {
                messages: 1,
                bytes: 1,
            },
        )
        .unwrap();
        let result = transport.submit(TransportCommand::Send {
            key: PeerKey {
                peer: 0,
                generation: 1,
            },
            channel: 0,
            delivery: DeliveryMethod::ReliableOrdered,
            data: vec![1, 2],
        });
        assert!(
            result.is_ok(),
            "overflow is shed per-peer, not a fatal error"
        );
        assert!(transport.poll_event().is_ok());
        assert_eq!(transport.stats().overflows, 1);
        assert!(!transport.stats().failed);
        assert!(!transport.stats().stopped);
    }

    /// Round-2 review: event-queue overflow must isolate the offending peer, not kill
    /// the whole transport (sequential Host disconnects per-peer on overflow too).
    #[test]
    fn full_event_queue_sheds_per_peer_instead_of_failing_transport() {
        let any = "127.0.0.1:0".parse().unwrap();
        let transport = ThreadTransport::bind(
            any,
            Config::default(),
            Limits {
                messages: 1,
                bytes: 1024,
            },
        )
        .unwrap();
        let mut a = UdpHost::bind(any, Config::default()).unwrap();
        let mut b = UdpHost::bind(any, Config::default()).unwrap();
        a.host.connect(transport.local_addr(), b"a").unwrap();
        b.host.connect(transport.local_addr(), b"b").unwrap();
        a.flush().unwrap();
        b.flush().unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        while transport.stats().overflows == 0 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(1));
        }
        assert!(
            transport.stats().overflows >= 1,
            "overflow must be accounted"
        );
        assert!(
            !transport.stats().failed,
            "transport must survive a peer overflow"
        );
        assert!(!transport.stats().stopped);
        assert!(transport.poll_event().is_ok());
    }
    #[test]
    fn replaced_request_cannot_use_an_old_decision() {
        let any = "127.0.0.1:0".parse().unwrap();
        let transport = ThreadTransport::bind(any, Config::default(), Limits::default()).unwrap();
        let socket = std::net::UdpSocket::bind(any).unwrap();
        let mut client = litenet::Host::new(Config::default());
        client.connect(transport.local_addr(), b"original").unwrap();
        let (_, mut request) = client.poll_transmit().unwrap();
        socket.send_to(&request, transport.local_addr()).unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        let (token, addr) = loop {
            match transport.poll_event().unwrap() {
                Some(TransportEvent::Request { token, addr, .. }) => break (token, addr),
                _ if Instant::now() < deadline => thread::sleep(Duration::from_millis(1)),
                _ => panic!("request was not received"),
            }
        };
        let original = i64::from_le_bytes(request[5..13].try_into().unwrap());
        request[5..13].copy_from_slice(&(original + 1).to_le_bytes());
        socket.send_to(&request, transport.local_addr()).unwrap();
        thread::sleep(Duration::from_millis(20));
        transport
            .submit(TransportCommand::Decision {
                token,
                addr,
                answer: RequestAnswer::Accept,
            })
            .unwrap();
        while transport.stats().stale_commands == 0 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(transport.stats().stale_commands, 1);
        assert!(!matches!(
            transport.poll_event().unwrap(),
            Some(TransportEvent::Connected { .. })
        ));
    }
    #[test]
    fn udp_handshake_fragmented_delivery_and_stale_generation() {
        let any = "127.0.0.1:0".parse().unwrap();
        let transport = ThreadTransport::bind(any, Config::default(), Limits::default()).unwrap();
        let mut client = UdpHost::bind(any, Config::default()).unwrap();
        let peer = client
            .host
            .connect(transport.local_addr(), b"request")
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(8);
        let mut key = None;
        let mut received = Vec::new();
        let mut submitted = false;
        let payload = vec![0x5a; 5000];
        while Instant::now() < deadline && received.is_empty() {
            client.poll().unwrap();
            while let Some(event) = transport.poll_event().unwrap() {
                match event {
                    TransportEvent::Request { token, addr, data } => {
                        assert_eq!(data, b"request");
                        transport
                            .submit(TransportCommand::Decision {
                                token,
                                addr,
                                answer: RequestAnswer::Accept,
                            })
                            .unwrap();
                    }
                    TransportEvent::Connected { key: connected, .. } => key = Some(connected),
                    _ => {}
                }
            }
            if let Some(key) = key.filter(|_| !submitted) {
                transport
                    .submit(TransportCommand::Send {
                        key: PeerKey {
                            generation: key.generation.wrapping_add(1),
                            ..key
                        },
                        channel: 0,
                        delivery: DeliveryMethod::ReliableOrdered,
                        data: b"stale".to_vec(),
                    })
                    .unwrap();
                transport
                    .submit(TransportCommand::Send {
                        key,
                        channel: 0,
                        delivery: DeliveryMethod::ReliableOrdered,
                        data: payload.clone(),
                    })
                    .unwrap();
                submitted = true;
            }
            while let Some(event) = client.host.poll_event() {
                if let Event::Receive {
                    peer: from, data, ..
                } = event
                {
                    assert_eq!(peer, from);
                    received.push(data);
                }
            }
            thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(received, vec![payload]);
        assert_eq!(transport.stats().stale_commands, 1);
    }
}

/// Experimental Mirror owner backed by the independent transport thread. The
/// production `NetDriver` remains sequential until this path is integrated and accepted.
pub struct ThreadNetDriver {
    transport: ThreadTransport,
    pub mirror: crate::MirrorServer,
    start: Instant,
    peers: ConnectionMap<(PeerKey, SocketAddr)>,
}

impl ThreadNetDriver {
    pub fn bind(
        addr: SocketAddr,
        transport: Config,
        server: crate::ServerConfig,
    ) -> io::Result<Self> {
        Self::bind_with_limits(addr, transport, server, Limits::default())
    }

    pub fn bind_with_limits(
        addr: SocketAddr,
        transport: Config,
        server: crate::ServerConfig,
        limits: Limits,
    ) -> io::Result<Self> {
        Ok(Self {
            transport: ThreadTransport::bind(addr, transport, limits)?,
            mirror: crate::MirrorServer::new(server),
            start: Instant::now(),
            peers: ConnectionMap::new(),
        })
    }

    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        Ok(self.transport.local_addr())
    }
    pub fn set_transport_metrics(&mut self, metrics: Arc<sl_metrics::Metrics>) -> io::Result<()> {
        self.transport.submit(TransportCommand::SetMetrics(metrics))
    }
    pub fn transport_snapshot(&self) -> crate::thread_snapshot::TransportSnapshot {
        self.transport
            .shared
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .snapshot
    }
    pub fn now(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }
    pub fn stats(&self) -> Stats {
        self.transport.stats()
    }
    pub fn peer_addr(&self, conn: crate::ConnectionId) -> Option<SocketAddr> {
        self.peers.transport(conn).map(|(_, (_, addr))| *addr)
    }

    pub fn poll(&mut self, handler: &mut impl crate::driver::NetHandler) -> io::Result<()> {
        self.poll_receive(handler)?;
        self.poll_send(handler)
    }

    fn connection_for(&self, key: PeerKey) -> Option<crate::ConnectionId> {
        let (conn, (current, _)) = self.peers.connection(key.peer)?;
        (*current == key).then_some(conn)
    }

    fn connect_peer(&mut self, key: PeerKey, addr: SocketAddr, now: f64) -> io::Result<()> {
        if self.connection_for(key).is_some() {
            return Ok(());
        }
        let (conn, old) = self.peers.open(key.peer, (key, addr))?;
        if let Some(old) = old {
            self.mirror.on_disconnected(old);
        }
        self.mirror.on_connected(conn, now);
        Ok(())
    }

    fn disconnect_peer(&mut self, key: PeerKey) {
        if let Some(conn) = self.connection_for(key) {
            self.peers.close(key.peer);
            self.mirror.on_disconnected(conn);
        }
    }
    pub fn poll_receive(&mut self, handler: &mut impl crate::driver::NetHandler) -> io::Result<()> {
        let mut events = Vec::new();
        for _ in 0..self.transport.shared.limits.messages {
            let Some(event) = self.transport.poll_event()? else {
                break;
            };
            events.push(event);
        }
        let mut pending = events
            .iter()
            .filter(|event| matches!(event, TransportEvent::Request { .. }))
            .count();
        let now = self.now();
        for event in events {
            match event {
                TransportEvent::Request { token, addr, data } => {
                    pending -= 1;
                    let answer = handler.connection_request(addr, &data, pending);
                    self.transport.submit(TransportCommand::Decision {
                        token,
                        addr,
                        answer,
                    })?;
                }
                TransportEvent::Connected { key, addr } => {
                    self.connect_peer(key, addr, now)?;
                }
                TransportEvent::Disconnected { key } => {
                    self.disconnect_peer(key);
                }
                TransportEvent::Receive { key, data } => {
                    if let Some(conn) = self.connection_for(key) {
                        self.mirror.on_data(conn, &data, now);
                    }
                }
            }
        }
        Ok(())
    }

    pub fn poll_send(&mut self, handler: &mut impl crate::driver::NetHandler) -> io::Result<()> {
        let now = self.now();
        self.mirror.broadcast_packed(now, |conn, emit| {
            handler.entity_states_packed(conn, now, emit)
        });
        self.pump()
    }

    pub fn flush(&mut self) -> io::Result<()> {
        self.mirror.flush(self.now());
        self.pump()
    }

    pub fn shutdown(&mut self, timeout: Duration) -> io::Result<ShutdownReport> {
        self.flush()?;
        self.transport.shutdown(timeout)
    }

    fn pump(&mut self) -> io::Result<()> {
        while let Some(t) = self.mirror.poll_transmit() {
            if let Some((_, (key, _))) = self.peers.transport(t.conn) {
                self.transport.submit(TransportCommand::Send {
                    key: *key,
                    channel: t.channel,
                    delivery: t.delivery,
                    data: t.data,
                })?;
            }
        }
        while let Some((conn, data)) = self.mirror.poll_disconnect() {
            if let Some((_, (key, _))) = self.peers.transport(conn) {
                self.transport.submit(TransportCommand::Disconnect {
                    key: *key,
                    data: data.unwrap_or_default(),
                })?;
            }
            self.mirror.on_disconnected(conn);
        }
        Ok(())
    }
}

#[cfg(test)]
mod mirror_tests {
    use super::*;
    use crate::driver::NetHandler;
    use mirror_proto::{Batcher, Message, unbatch};

    struct Handler;
    impl NetHandler for Handler {
        fn connection_request(&mut self, _: SocketAddr, data: &[u8], _: usize) -> RequestAnswer {
            assert_eq!(data, b"hello");
            RequestAnswer::Accept
        }
    }

    #[test]
    fn mirror_transmits_cannot_follow_a_recycled_transport_peer() {
        let any = "127.0.0.1:0".parse().unwrap();
        let mut server =
            ThreadNetDriver::bind(any, Config::default(), crate::ServerConfig::default()).unwrap();
        let old = PeerKey {
            peer: 0,
            generation: 1,
        };
        let new = PeerKey {
            generation: 2,
            ..old
        };
        server.connect_peer(old, any, 0.0).unwrap();
        let old_conn = server.connection_for(old).unwrap();
        server.mirror.flush(0.0); // Queue the old connection's Scene batch before recycling.
        assert!(server.mirror.transmit_queue().0 > 0);
        server.disconnect_peer(old);
        server.connect_peer(new, any, 0.1).unwrap();
        let new_conn = server.connection_for(new).unwrap();
        server.disconnect_peer(old); // A late event from the previous transport generation.
        assert!(server.mirror.has_connection(new_conn));
        assert!(!server.mirror.has_connection(old_conn));
        let former = server.mirror.poll_transmit().unwrap();
        assert_eq!(former.conn, old_conn);
        assert!(
            server.peers.transport(former.conn).is_none(),
            "pump cannot address the previous batch"
        );
        assert_eq!(server.connection_for(new), Some(new_conn));
    }

    #[test]
    fn threaded_mirror_reaches_ready() {
        let any = "127.0.0.1:0".parse().unwrap();
        let mut server =
            ThreadNetDriver::bind(any, Config::default(), crate::ServerConfig::default()).unwrap();
        let mut client = UdpHost::bind(any, Config::default()).unwrap();
        let peer = client
            .host
            .connect(server.local_addr().unwrap(), b"hello")
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(8);
        let mut sent_ready = false;
        let mut snapshots = 0;
        while Instant::now() < deadline && snapshots < 2 {
            server.poll_receive(&mut Handler).unwrap();
            server.poll_send(&mut Handler).unwrap();
            client.poll().unwrap();
            while let Some(event) = client.host.poll_event() {
                if let Event::Receive { data, .. } = event {
                    for bytes in unbatch(&data).unwrap().1 {
                        match Message::decode(bytes).unwrap().unwrap() {
                            Message::Scene { .. } if !sent_ready => {
                                let mut batch = Batcher::new(usize::MAX);
                                batch.add_message(&Message::Ready.encode(), 0.0);
                                batch.add_message(&Message::AddPlayer.encode(), 0.0);
                                client
                                    .host
                                    .send(
                                        peer,
                                        0,
                                        DeliveryMethod::ReliableOrdered,
                                        &batch.take_batch().unwrap(),
                                    )
                                    .unwrap();
                                sent_ready = true;
                            }
                            Message::TimeSnapshot => snapshots += 1,
                            _ => {}
                        }
                    }
                }
            }
            thread::sleep(Duration::from_millis(1));
        }
        assert!(server.mirror.is_ready(1));
        assert!(sent_ready && snapshots >= 2);
    }
}
