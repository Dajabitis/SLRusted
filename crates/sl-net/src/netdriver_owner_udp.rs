#![cfg(test)]

//! Ordinary headless loopback acceptance. Ignored by default and never launches
//! the game. A runner must independently verify no non-loopback egress first.

use super::*;
use crate::server::{OwnerDispatchLease, ServerEvent};
use litenet::packet::{CHANNELED_HEADER_SIZE, FRAGMENT_HEADER_SIZE, MAX_PACKET_SIZE, MTU};
use litenet::udp::scoped_driver_witness::ordinary_occupancy;
use litenet::{Config, DeliveryMethod, Host, PeerId};
use mirror_proto::Batcher;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::time::Duration;

const LOOPBACK_EPHEMERAL: SocketAddr = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0));
const HELLO: &[u8] = b"ordinary owner loopback";

fn expect_loopback(addr: SocketAddr) {
    assert_eq!(addr.ip(), Ipv4Addr::LOCALHOST);
    assert_ne!(addr.port(), 0);
}

struct LoopbackPeer {
    socket: UdpSocket,
    address: SocketAddr,
    host: Host,
}

impl LoopbackPeer {
    fn new(config: Config) -> Self {
        let socket = UdpSocket::bind(LOOPBACK_EPHEMERAL).unwrap();
        socket.set_nonblocking(true).unwrap();
        let address = socket.local_addr().unwrap();
        expect_loopback(address);
        Self {
            socket,
            address,
            host: Host::new(config),
        }
    }

    fn transmit(&self, (to, bytes): (SocketAddr, Vec<u8>), owner: SocketAddr) {
        assert_eq!(to, owner);
        expect_loopback(to);
        expect_loopback(self.address);
        assert_eq!(self.socket.send_to(&bytes, to).unwrap(), bytes.len());
    }

    fn outgoing(&mut self) -> Vec<(SocketAddr, Vec<u8>)> {
        self.host.update(Instant::now());
        let output: Vec<_> = std::iter::from_fn(|| self.host.poll_transmit())
            .take(9)
            .collect();
        assert!(output.len() <= 8);
        output
    }

    fn flush(&mut self, owner: SocketAddr) {
        for frame in self.outgoing() {
            self.transmit(frame, owner);
        }
    }

    fn receive(&mut self, owner: SocketAddr) {
        let mut buf = [0; MAX_PACKET_SIZE * 2];
        for _ in 0..16 {
            match self.socket.recv_from(&mut buf) {
                Ok((size, from)) => {
                    assert_eq!(from, owner);
                    expect_loopback(from);
                    self.host.receive(from, &buf[..size], Instant::now());
                }
                Err(err) if err.kind() == io::ErrorKind::WouldBlock => return,
                Err(err) => panic!("ordinary loopback receive failed: {err}"),
            }
        }
        panic!("ordinary loopback receive bound reached");
    }

    fn enqueue(&mut self, connection: PeerId, message: Message) {
        let mut batch = Batcher::new(MTU);
        batch.add_message(&message.encode(), 1.0);
        self.host
            .send(
                connection,
                0,
                DeliveryMethod::ReliableOrdered,
                &batch.take_batch().unwrap(),
            )
            .unwrap();
        assert!(batch.take_batch().is_none());
    }
}

struct AcceptLocal {
    addresses: [SocketAddr; 2],
    requests: usize,
}

impl NetHandler for AcceptLocal {
    fn connection_request(&mut self, addr: SocketAddr, data: &[u8], _: usize) -> RequestAnswer {
        expect_loopback(addr);
        assert!(self.addresses.contains(&addr));
        assert_eq!(data, HELLO);
        self.requests += 1;
        RequestAnswer::Accept
    }
}

fn until(
    driver: &mut NetDriver,
    handler: &mut AcceptLocal,
    peers: [&mut LoopbackPeer; 2],
    mut done: impl FnMut(&mut NetDriver, &LoopbackPeer, &LoopbackPeer) -> bool,
) {
    let owner = driver.local_addr().unwrap();
    let [a, b] = peers;
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        driver.poll(handler).unwrap();
        a.receive(owner);
        b.receive(owner);
        if done(driver, a, b) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "ordinary local step did not complete"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn connected(driver: &mut NetDriver, address: SocketAddr) -> (ConnectionId, ReceiveGeneration) {
    let (event, credit) = driver.poll_owner_event().unwrap().into_parts();
    let ServerEvent::Connected(conn) = event else {
        panic!("expected owner Connected, got {event:?}");
    };
    assert!(credit.is_none());
    assert_eq!(driver.peer_addr(conn), Some(address));
    (conn, driver.peers.transport(conn).unwrap().1.generation)
}

fn callback(driver: &mut NetDriver, expected: ServerEvent) -> OwnerDispatchLease {
    let (event, receipt) = driver.poll_owner_event().unwrap().into_parts();
    assert_eq!(event, expected);
    receipt.expect("receipt remains live throughout the owner callback")
}

fn require_isolated_loopback() {
    // This runner interlock is not proof of isolation: the caller must independently
    // verify the process has only loopback networking before requesting this case.
    assert_eq!(
        std::env::var("SLRUSTED_CONFIRMED_ISOLATED_LOOPBACK")
            .ok()
            .as_deref(),
        Some("1"),
        "no independently verified loopback executor"
    );
}

#[test]
#[ignore = "requires independently verified no-egress executor before any socket bind"]
fn owner_udp_loopback_isolated_ordinary_fragment_and_cleanup() {
    require_isolated_loopback();
    let transport = Config {
        ping_interval_ms: 60_000,
        ..Config::default()
    };
    let server = ServerConfig {
        scene_name: String::new(),
        max_connections: 2,
        ..ServerConfig::default()
    };
    let extent = 2 * (MTU - CHANNELED_HEADER_SIZE - FRAGMENT_HEADER_SIZE);
    let quota = 2 * extent + 2 * std::mem::size_of::<Option<Box<[u8]>>>();
    let limits = OwnerIngressLimits {
        generations: 2,
        ordinary_units: 1,
        ordinary_bytes: quota,
        progress_bytes: MTU,
    };
    let mut driver = NetDriver::bind_owner(LOOPBACK_EPHEMERAL, transport.clone(), server, limits)
        .expect("headless owner UDP fixture");
    let owner = driver.local_addr().unwrap();
    expect_loopback(owner);
    assert!(driver.udp.host.has_scoped_owner_book());

    let mut a = LoopbackPeer::new(transport.clone());
    let mut b = LoopbackPeer::new(transport);
    let mut handler = AcceptLocal {
        addresses: [a.address, b.address],
        requests: 0,
    };
    let a_peer = a.host.connect(owner, HELLO).unwrap();
    a.flush(owner);
    until(&mut driver, &mut handler, [&mut a, &mut b], |_, a, _| {
        a.host.receive_generation(a_peer).is_some()
    });
    let (a_conn, a_generation) = connected(&mut driver, a.address);
    let b_peer = b.host.connect(owner, HELLO).unwrap();
    b.flush(owner);
    until(&mut driver, &mut handler, [&mut a, &mut b], |_, _, b| {
        b.host.receive_generation(b_peer).is_some()
    });
    let (b_conn, b_generation) = connected(&mut driver, b.address);
    assert_eq!(handler.requests, 2);

    a.enqueue(a_peer, Message::Ready);
    a.flush(owner);
    until(&mut driver, &mut handler, [&mut a, &mut b], |_, a, _| {
        a.host.reliable_bytes() == 0
    });
    let first = callback(&mut driver, ServerEvent::Ready(a_conn));

    let payload = vec![b'w'; MTU + 80];
    a.enqueue(
        a_peer,
        Message::EntityState {
            net_id: 7,
            payload: payload.clone(),
        },
    );
    let [first_part, tail]: [(SocketAddr, Vec<u8>); 2] = a
        .outgoing()
        .try_into()
        .expect("ordinary sender fragment pair");
    a.transmit(first_part, owner);
    b.enqueue(b_peer, Message::Ready);
    b.flush(owner);
    until(
        &mut driver,
        &mut handler,
        [&mut a, &mut b],
        |driver, _, b| {
            ordinary_occupancy(&mut driver.udp) == (quota, 1) && b.host.reliable_bytes() == 0
        },
    );
    assert!(a.host.reliable_bytes() > 0);
    assert!(driver.poll_owner_event().is_none());

    drop(first);
    drop(callback(&mut driver, ServerEvent::Ready(b_conn)));
    assert_eq!(ordinary_occupancy(&mut driver.udp), (quota, 1));

    a.transmit(tail, owner);
    until(&mut driver, &mut handler, [&mut a, &mut b], |_, a, _| {
        a.host.reliable_bytes() == 0
    });
    let owner_credit = callback(
        &mut driver,
        ServerEvent::EntityState {
            conn: a_conn,
            net_id: 7,
            payload,
        },
    );
    assert_eq!(ordinary_occupancy(&mut driver.udp), (quota, 1));

    a.host.disconnect(a_peer, &[]);
    a.flush(owner);
    until(
        &mut driver,
        &mut handler,
        [&mut a, &mut b],
        |driver, _, _| driver.scoped.closing.contains_key(&a_generation),
    );
    assert!(driver.poll_owner_event().is_none());
    assert_eq!(driver.connection_for_generation(a_generation), Some(a_conn));
    drop(owner_credit);

    driver.poll(&mut handler).unwrap();
    let close = callback(&mut driver, ServerEvent::Disconnected(a_conn));
    assert_eq!(ordinary_occupancy(&mut driver.udp), (0, 0));
    driver.poll(&mut handler).unwrap();
    assert_eq!(driver.connection_for_generation(a_generation), Some(a_conn));
    drop(close);
    driver.poll(&mut handler).unwrap();
    assert_eq!(driver.connection_for_generation(a_generation), None);
    assert_eq!(driver.connection_for_generation(b_generation), Some(b_conn));
    assert!(driver.poll_owner_event().is_none());

    b.host.disconnect(b_peer, &[]);
    b.flush(owner);
    until(
        &mut driver,
        &mut handler,
        [&mut a, &mut b],
        |driver, _, _| driver.scoped.closing.contains_key(&b_generation),
    );
    drop(callback(&mut driver, ServerEvent::Disconnected(b_conn)));
    driver.poll(&mut handler).unwrap();
    assert!(driver.scoped.closing.is_empty());
    assert_eq!(driver.connection_for_generation(b_generation), None);
    assert!(driver.poll_owner_event().is_none());
    assert_eq!(ordinary_occupancy(&mut driver.udp), (0, 0));
    assert!(driver.udp.receive_stats().datagrams() >= 8);
    println!("OWNER_UDP_LOOPBACK_ORDINARY_OK");
}

#[test]
#[ignore = "requires independently verified no-egress executor before any socket bind"]
fn owner_udp_game_default_reliable_order_and_release() {
    require_isolated_loopback();
    // Exactly the constructor selected by the normal executable. No test
    // ingress, reduced limits, scene override or witness transport.
    let mut driver = NetDriver::bind_game_owner(
        LOOPBACK_EPHEMERAL,
        ServerConfig {
            max_connections: 1,
            ..ServerConfig::default()
        },
    )
    .unwrap();
    let owner = driver.local_addr().unwrap();
    expect_loopback(owner);
    assert!(driver.udp.host.has_scoped_owner_book());
    let transport = driver.udp.host.config();
    let limits = transport.owner_ingress_limits();
    let descriptor = std::mem::size_of::<Option<Box<[u8]>>>();
    let part_size = MTU - CHANNELED_HEADER_SIZE - FRAGMENT_HEADER_SIZE;
    let max_parts = usize::from(transport.max_fragments);
    let extent = transport
        .limits
        .max_reassembled_size
        .min(max_parts * part_size);
    assert_eq!(limits.generations, usize::from(u16::MAX));
    assert!(limits.ordinary_units >= transport.limits.max_receive_per_poll);
    assert!(limits.ordinary_bytes >= 2 * extent + max_parts * descriptor);
    assert_eq!(limits.progress_bytes, MTU);

    // Keep peer pings out of the three-datagram observation. The actual
    // gameplay transport and its clock use their unmodified defaults.
    let peer = Config {
        ping_interval_ms: 60_000,
        ..Config::default()
    };
    let mut a = LoopbackPeer::new(peer.clone());
    let mut b = LoopbackPeer::new(peer);
    let mut handler = AcceptLocal {
        addresses: [a.address, b.address],
        requests: 0,
    };
    let a_peer = a.host.connect(owner, HELLO).unwrap();
    a.flush(owner);
    until(&mut driver, &mut handler, [&mut a, &mut b], |_, a, _| {
        a.host.receive_generation(a_peer).is_some()
    });
    let (a_conn, a_generation) = connected(&mut driver, a.address);
    driver.mirror.set_live_config(120, 2);
    let b_peer = b.host.connect(owner, HELLO).unwrap();
    b.flush(owner);
    until(&mut driver, &mut handler, [&mut a, &mut b], |_, _, b| {
        b.host.receive_generation(b_peer).is_some()
    });
    let (b_conn, b_generation) = connected(&mut driver, b.address);
    assert_eq!(handler.requests, 2);

    // The normal sender merges two small reliable batches. Both reach the
    // real Mirror cursor once and in order, never crossing an owner callback.
    a.enqueue(a_peer, Message::Ready);
    a.enqueue(a_peer, Message::AddPlayer);
    a.flush(owner);
    until(&mut driver, &mut handler, [&mut a, &mut b], |_, a, _| {
        a.host.reliable_bytes() == 0
    });
    let ready = callback(&mut driver, ServerEvent::Ready(a_conn));
    assert!(driver.poll_owner_event().is_none());
    drop(ready);
    drop(callback(&mut driver, ServerEvent::AddPlayer(a_conn)));
    assert!(driver.poll_owner_event().is_none());
    assert_eq!(ordinary_occupancy(&mut driver.udp), (0, 0));

    a.flush(owner); // any outstanding scene ACK, before observing the fragments
    driver.poll(&mut handler).unwrap();
    let payload = vec![b'w'; 2 * MTU + 80];
    a.enqueue(
        a_peer,
        Message::EntityState {
            net_id: 7,
            payload: payload.clone(),
        },
    );
    let [first, middle, last]: [_; 3] = a.outgoing().try_into().unwrap();
    // Only normal sender-produced datagrams. Before the prefix arrives
    // a reordered tail is not owned. Once funded, a duplicate costs nothing.
    let before = driver.udp.receive_stats().datagrams();
    let pending = a.host.reliable_bytes();
    a.transmit(last.clone(), owner);
    until(
        &mut driver,
        &mut handler,
        [&mut a, &mut b],
        |driver, _, _| driver.udp.receive_stats().datagrams() > before,
    );
    assert_eq!(a.host.reliable_bytes(), pending);
    assert_eq!(ordinary_occupancy(&mut driver.udp), (0, 0));
    assert!(driver.poll_owner_event().is_none());
    a.transmit(first, owner);
    a.transmit(last.clone(), owner);
    a.transmit(last, owner);
    b.enqueue(b_peer, Message::Ready);
    b.flush(owner);
    until(&mut driver, &mut handler, [&mut a, &mut b], |_, a, b| {
        a.host.reliable_bytes() == MTU && b.host.reliable_bytes() == 0
    });
    let group = (3 * (2 * part_size + descriptor), 1);
    assert_eq!(ordinary_occupancy(&mut driver.udp), group);
    drop(callback(&mut driver, ServerEvent::Ready(b_conn)));
    assert!(driver.poll_owner_event().is_none());

    a.transmit(middle, owner);
    until(&mut driver, &mut handler, [&mut a, &mut b], |_, a, _| {
        a.host.reliable_bytes() == 0
    });
    let receipt = callback(
        &mut driver,
        ServerEvent::EntityState {
            conn: a_conn,
            net_id: 7,
            payload,
        },
    );
    assert_eq!(ordinary_occupancy(&mut driver.udp), group);
    drop(receipt);
    assert_eq!(ordinary_occupancy(&mut driver.udp), (0, 0));
    assert!(driver.poll_owner_event().is_none());

    for (peer, id, conn, generation) in [
        (&mut a, a_peer, a_conn, a_generation),
        (&mut b, b_peer, b_conn, b_generation),
    ] {
        peer.host.disconnect(id, &[]);
        peer.flush(owner);
        let deadline = Instant::now() + Duration::from_secs(2);
        while !driver.scoped.closing.contains_key(&generation) {
            assert!(Instant::now() < deadline);
            driver.poll_receive(&mut handler).unwrap();
        }
        drop(callback(&mut driver, ServerEvent::Disconnected(conn)));
        driver.poll_send(&mut handler).unwrap();
        driver.poll(&mut handler).unwrap();
        assert_eq!(driver.connection_for_generation(generation), None);
    }
    assert!(driver.scoped.closing.is_empty());
    assert!(driver.poll_owner_event().is_none());
    assert_eq!(ordinary_occupancy(&mut driver.udp), (0, 0));
    println!("OWNER_UDP_GAME_DEFAULT_RELIABLE_OK");
}
