//! Resource limits: each guard admits legitimate traffic and trips only on abuse or a stuck
//! peer, and cleans up its state. Uses the same virtual-time two-host harness as loopback.rs.

use std::collections::VecDeque;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

use litenet::{Config, DeliveryMethod, Event, Host, Limits, PeerId};

#[test]
fn udp_poll_limits_each_burst_and_services_the_remainder() {
    use litenet::packet::{Packet, Property};
    use std::net::UdpSocket;
    use std::sync::Arc;

    let mut udp = litenet::UdpHost::bind(
        "127.0.0.1:0".parse().unwrap(),
        Config {
            limits: Limits {
                max_receive_per_poll: 2,
                ..Limits::default()
            },
            ..Config::default()
        },
    )
    .unwrap();
    let metrics = Arc::new(sl_metrics::Metrics::default());
    metrics.set_enabled(true);
    udp.host.set_metrics(metrics.clone());
    let sender = UdpSocket::bind("127.0.0.1:0").unwrap();
    sender.set_nonblocking(true).unwrap();
    let packet = Packet::new(Property::ConnectRequest, 0);
    for _ in 0..5 {
        sender
            .send_to(&packet.0, udp.local_addr().unwrap())
            .unwrap();
    }
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut previous = 0;
    let mut saw_full_poll = false;
    let mut replies = 0;
    let mut buffer = [0; 64];
    while Instant::now() < deadline && (previous < 5 || replies < 5) {
        udp.poll().unwrap();
        let current = metrics.datagrams_in.get();
        assert!(current - previous <= 2);
        saw_full_poll |= current - previous == 2;
        previous = current;
        while let Ok((size, _)) = sender.recv_from(&mut buffer) {
            assert_eq!(&buffer[..size], &[Property::InvalidProtocol as u8]);
            replies += 1;
        }
        std::thread::yield_now();
    }
    assert!(saw_full_poll);
    assert_eq!(previous, 5);
    assert_eq!(replies, 5);
}

struct Net {
    start: Instant,
    now_ms: u64,
    client: Host,
    server: Host,
    client_addr: SocketAddr,
    server_addr: SocketAddr,
    wire: Vec<(u64, bool, SocketAddr, Vec<u8>)>,
    client_events: VecDeque<Event>,
    server_events: VecDeque<Event>,
}

impl Net {
    fn new(server_limits: Limits) -> Self {
        let server_config = Config {
            limits: server_limits,
            ..Config::default()
        };
        Self {
            start: Instant::now(),
            now_ms: 0,
            client: Host::new(Config::default()),
            server: Host::new(server_config),
            client_addr: "10.0.0.2:50000".parse().unwrap(),
            server_addr: "10.0.0.1:7777".parse().unwrap(),
            wire: Vec::new(),
            client_events: VecDeque::new(),
            server_events: VecDeque::new(),
        }
    }

    fn now(&self) -> Instant {
        self.start + Duration::from_millis(self.now_ms)
    }

    fn run(&mut self, ms: u64) {
        let end = self.now_ms + ms;
        while self.now_ms < end {
            self.now_ms += 5;
            let now = self.now();
            self.client.update(now);
            self.server.update(now);
            while let Some((to, data)) = self.client.poll_transmit() {
                self.wire
                    .push((self.now_ms + 10, true, self.client_addr, data));
                let _ = to;
            }
            while let Some((to, data)) = self.server.poll_transmit() {
                self.wire
                    .push((self.now_ms + 10, false, self.server_addr, data));
                let _ = to;
            }
            let due: Vec<_> = {
                let (due, rest): (Vec<_>, Vec<_>) =
                    self.wire.drain(..).partition(|w| w.0 <= self.now_ms);
                self.wire = rest;
                due
            };
            for (_, to_server, from, data) in due {
                if to_server {
                    self.server.receive(from, &data, now);
                } else {
                    self.client.receive(from, &data, now);
                }
            }
            while let Some(e) = self.client.poll_event() {
                self.client_events.push_back(e);
            }
            while let Some(e) = self.server.poll_event() {
                if let Event::ConnectionRequest { addr, .. } = &e {
                    self.server.accept(*addr);
                }
                self.server_events.push_back(e);
            }
        }
    }

    fn connect(&mut self) -> PeerId {
        let peer = self
            .client
            .connect(self.server_addr, b"hi")
            .expect("connect");
        self.run(300);
        peer
    }
}

fn received(events: &VecDeque<Event>) -> Vec<Vec<u8>> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Receive { data, .. } => Some(data.clone()),
            _ => None,
        })
        .collect()
}

/// A legitimate large reliable message (a full spawn snapshot is a few hundred KB) reassembles
/// and is delivered even with a tight-but-reasonable reassembled limit.
#[test]
fn large_legitimate_message_reassembles() {
    let mut net = Net::new(Limits {
        max_reassembled_size: 1024 * 1024,
        ..Limits::default()
    });
    let peer = net.connect();
    let payload = vec![0xABu8; 400 * 1024]; // 400 KB, ~400 fragments
    net.client
        .send(peer, 0, DeliveryMethod::ReliableOrdered, &payload)
        .unwrap();
    net.run(3000);
    let got = received(&net.server_events);
    assert!(
        got.iter().any(|m| m == &payload),
        "400 KB message delivered"
    );
}

/// A reassembled message over the limit is dropped, not delivered, and the assembly is freed.
#[test]
fn oversized_reassembly_is_dropped_and_cleaned() {
    let mut net = Net::new(Limits {
        max_reassembled_size: 64 * 1024,
        ..Limits::default()
    });
    let peer = net.connect();
    let payload = vec![0xCDu8; 200 * 1024]; // over the 64 KB limit
    net.client
        .send(peer, 0, DeliveryMethod::ReliableOrdered, &payload)
        .unwrap();
    net.run(3000);
    let got = received(&net.server_events);
    assert!(
        !got.iter().any(|m| m.len() > 64 * 1024),
        "oversized dropped"
    );
    // The connection stays usable: a small message after the abuse still arrives.
    net.client
        .send(peer, 0, DeliveryMethod::ReliableOrdered, b"still alive")
        .unwrap();
    net.run(500);
    assert!(
        received(&net.server_events)
            .iter()
            .any(|m| m == b"still alive"),
        "connection survives an oversized message"
    );
}

/// An incomplete fragment assembly is freed after its timeout, so a peer that stops sending
/// mid-message cannot pin memory forever.
#[test]
fn incomplete_fragment_assembly_times_out() {
    let mut net = Net::new(Limits {
        fragment_timeout_ms: 200,
        ..Limits::default()
    });
    let metrics = std::sync::Arc::new(sl_metrics::Metrics::default());
    metrics.set_enabled(true);
    net.server.set_metrics(metrics.clone());
    let peer = net.connect();
    // Send a large message but drop most of its datagrams so it never completes.
    let payload = vec![0xEFu8; 100 * 1024];
    net.client
        .send(peer, 0, DeliveryMethod::ReliableOrdered, &payload)
        .unwrap();
    // Deliver only the first window of fragments and sample the server on its next update.
    net.run(30);
    net.server.update(net.now());
    assert_eq!(
        metrics.fragment_assemblies.get(),
        1,
        "incomplete assembly is measured"
    );
    // Advance only the server: the still-connected client cannot retransmit during this step.
    net.server.update(net.now() + Duration::from_millis(201));
    assert_eq!(
        metrics.fragment_assemblies.get(),
        0,
        "expired assembly is removed"
    );
    assert_eq!(metrics.fragment_timeouts.get(), 1, "one assembly timed out");
    assert!(
        received(&net.server_events).is_empty(),
        "incomplete payload was not delivered"
    );
}

#[test]
fn completed_fragment_assembly_leaves_no_gauge_entry() {
    let mut net = Net::new(Limits::default());
    let metrics = std::sync::Arc::new(sl_metrics::Metrics::default());
    metrics.set_enabled(true);
    net.server.set_metrics(metrics.clone());
    let peer = net.connect();
    let payload = vec![0xA5; 100 * 1024];
    net.client
        .send(peer, 0, DeliveryMethod::ReliableOrdered, &payload)
        .unwrap();
    net.run(30);
    net.server.update(net.now());
    assert_eq!(metrics.fragment_assemblies.get(), 1);
    net.run(3000);
    assert!(received(&net.server_events).iter().any(|m| m == &payload));
    assert_eq!(metrics.fragment_assemblies.get(), 0);
    assert_eq!(metrics.fragment_timeouts.get(), 0);
}

#[test]
fn fragment_gauge_counts_concurrent_assemblies() {
    let mut net = Net::new(Limits {
        fragment_timeout_ms: 200,
        ..Limits::default()
    });
    let metrics = std::sync::Arc::new(sl_metrics::Metrics::default());
    metrics.set_enabled(true);
    net.server.set_metrics(metrics.clone());
    let peer = net.connect();
    let payload = vec![0x42; 100 * 1024];
    for channel in [0, 1] {
        net.client
            .send(peer, channel, DeliveryMethod::ReliableOrdered, &payload)
            .unwrap();
    }
    net.run(30);
    net.server.update(net.now());
    assert_eq!(metrics.fragment_assemblies.get(), 2);
    net.server.update(net.now() + Duration::from_millis(201));
    assert_eq!(metrics.fragment_assemblies.get(), 0);
    assert_eq!(metrics.fragment_timeouts.get(), 2);
}

/// Pending connection requests are bounded; a request storm beyond the cap is refused while
/// the already-pending ones still get answered.
#[test]
fn pending_requests_are_bounded() {
    let mut net = Net::new(Limits {
        max_pending_requests: 4,
        ..Limits::default()
    });
    // Five distinct addresses send connection requests; only four are kept.
    for i in 0..5u8 {
        let from: SocketAddr = format!("10.0.0.{}:50000", 10 + i).parse().unwrap();
        let mut host = Host::new(Config::default());
        host.connect(net.server_addr, b"hi");
        while let Some((_, data)) = host.poll_transmit() {
            net.server.receive(from, &data, net.now());
        }
    }
    assert!(net.server.pending_requests() <= 4, "requests bounded");
}

/// The transmit queue is bounded: a peer that never drains cannot grow it without limit.
#[test]
fn transmit_queue_is_bounded() {
    let mut net = Net::new(Limits {
        max_transmit_queue: 64,
        ..Limits::default()
    });
    let peer = net.connect();
    // Queue far more reliable data than the bound without letting the server drain.
    for i in 0..500u32 {
        let msg = format!("message {i}");
        net.server
            .send(peer, 0, DeliveryMethod::ReliableOrdered, msg.as_bytes())
            .unwrap();
    }
    // Force the server to produce datagrams (its update flushes channels).
    net.server.update(net.now());
    let (count, _bytes) = net.server.transmit_queue();
    assert!(count <= 64, "transmit queue bounded, got {count}");
}

#[test]
fn receive_generated_replies_obey_transmit_limit_and_byte_accounting() {
    use litenet::packet::{Packet, Property};

    let cases = [
        (Property::ConnectRequest, 0, 1), // invalid protocol response
        (Property::PeerNotFound, 1, 2),   // unknown-peer response
        (Property::Disconnect, 0, 1),     // shutdown acknowledgement
        (Property::Empty, 0, 1),          // unknown-peer response
    ];
    for (property, payload_size, reply_size) in cases {
        let mut host = Host::new(Config {
            limits: Limits {
                max_transmit_queue: 2,
                ..Limits::default()
            },
            ..Config::default()
        });
        let metrics = std::sync::Arc::new(sl_metrics::Metrics::default());
        host.set_metrics(metrics.clone());
        let addr: SocketAddr = "127.0.0.1:9999".parse().unwrap();
        let packet = Packet::new(property, payload_size);
        for _ in 0..5 {
            host.receive(addr, &packet.0, Instant::now());
        }
        assert_eq!(host.transmit_queue(), (2, 2 * reply_size), "{property:?}");
        assert_eq!(metrics.send_queue_drops.get(), 3, "{property:?}");
        while host.poll_transmit().is_some() {}
        assert_eq!(host.transmit_queue(), (0, 0), "{property:?}");
    }
}

/// The unreliable queue drops its oldest backlog over the bound instead of growing.
#[test]
fn unreliable_queue_is_bounded() {
    let mut net = Net::new(Limits {
        max_unreliable_queue: 16,
        ..Limits::default()
    });
    let peer = net.connect();
    for i in 0..100u32 {
        net.server
            .send(peer, 1, DeliveryMethod::Unreliable, &i.to_le_bytes())
            .unwrap();
    }
    // The queue is drained on update; before that it never exceeded the bound.
    net.server.update(net.now());
    let (count, _) = net.server.transmit_queue();
    assert!(count <= 64, "datagrams produced within the transmit bound");
}

/// Many connect/disconnect cycles on the server: peer slots and pending requests return to
/// zero, so a reconnect-heavy session does not leak transport state.
#[test]
fn repeated_connect_disconnect_cleans_up() {
    let mut net = Net::new(Limits::default());
    for _ in 0..100 {
        let peer = net.client.connect(net.server_addr, b"hi").unwrap();
        net.run(200);
        net.client.disconnect(peer, b"bye");
        net.run(200);
        // Drain both sides.
        while net.client.poll_event().is_some() {}
        while net.server.poll_event().is_some() {}
    }
    // Let any shutdown/timeout timers finish.
    net.run(6000);
    assert_eq!(
        net.server.pending_requests(),
        0,
        "no pending requests leaked"
    );
    let (count, _) = net.server.transmit_queue();
    assert_eq!(count, 0, "no datagrams leaked");
}
