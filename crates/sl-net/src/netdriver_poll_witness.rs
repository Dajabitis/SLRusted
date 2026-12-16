//! Ordinary NetDriver::poll / poll_owner_event witness. All peers are
//! sans-IO Hosts and the dev transport only moves their output in memory.

use super::*;
use crate::server::{OwnerDispatchLease, ServerEvent};
use litenet::packet::{CHANNELED_HEADER_SIZE, FRAGMENT_HEADER_SIZE, MTU};
use litenet::udp::scoped_driver_witness::{
    OrdinaryDatagram, WitnessDatagramIo, WitnessLink, ordinary_occupancy, scoped_memory_udp,
};
use litenet::{Config, DeliveryMethod, Host, OrderedOwnerIngress, OwnerIngressLimits, PeerId};
use mirror_proto::Batcher;
use std::net::{Ipv4Addr, SocketAddrV4};

const OWNER: SocketAddr = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 38601));
const A: SocketAddr = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 38602));
const B: SocketAddr = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 38603));
const HELLO: &[u8] = b"ordinary scoped poll witness";

type WitnessDriver = NetDriver<WitnessDatagramIo>;

#[derive(Default)]
struct AcceptWitness {
    requests: usize,
}

impl NetHandler for AcceptWitness {
    fn connection_request(&mut self, addr: SocketAddr, data: &[u8], _: usize) -> RequestAnswer {
        assert!(addr == A || addr == B);
        assert_eq!(data, HELLO);
        self.requests += 1;
        RequestAnswer::Accept
    }
}

fn ordinary_out(peer: &mut Host, from: SocketAddr) -> Vec<OrdinaryDatagram> {
    peer.update(Instant::now());
    std::iter::from_fn(|| WitnessLink::take_client_send(peer, from)).collect()
}

fn offer_client(peer: &mut Host, from: SocketAddr, link: &mut WitnessLink) -> usize {
    let frames = ordinary_out(peer, from);
    let count = frames.len();
    for frame in frames {
        link.offer(frame);
    }
    count
}

fn app(peer: &mut Host, connection: PeerId, message: Message) {
    let mut batcher = Batcher::new(MTU);
    batcher.add_message(&message.encode(), 1.0);
    let body = batcher.take_batch().unwrap();
    assert!(batcher.take_batch().is_none());
    peer.send(connection, 0, DeliveryMethod::ReliableOrdered, &body)
        .unwrap();
}

fn event(driver: &mut WitnessDriver, expected: ServerEvent) -> Option<OwnerDispatchLease> {
    let (actual, receipt) = driver
        .poll_owner_event()
        .expect("ordinary owner event")
        .into_parts();
    assert_eq!(actual, expected);
    receipt
}

fn connected(driver: &mut WitnessDriver, addr: SocketAddr) -> (ConnectionId, ReceiveGeneration) {
    let (event, receipt) = driver
        .poll_owner_event()
        .expect("ordinary Connected")
        .into_parts();
    let ServerEvent::Connected(conn) = event else {
        panic!("expected Connected, got {event:?}")
    };
    assert!(receipt.is_none());
    assert_eq!(driver.peer_addr(conn), Some(addr));
    (conn, driver.peers.transport(conn).unwrap().1.generation)
}

#[test]
fn owner_poll_counts_only_live_requests_before_callback() {
    for (timeout_ms, live) in [(0, false), (60_000, true)] {
        let config = Config {
            limits: litenet::Limits {
                pending_request_timeout_ms: timeout_ms,
                ..Default::default()
            },
            ..Config::default()
        };
        let ingress = OrderedOwnerIngress::new(OwnerIngressLimits {
            generations: 1,
            ordinary_units: 1,
            ordinary_bytes: MTU,
            progress_bytes: MTU,
        });
        let (udp, mut link) = scoped_memory_udp(OWNER, config, ingress);
        let mut driver = NetDriver::from_udp(udp, ServerConfig::default());
        let mut handler = AcceptWitness::default();
        let mut client = Host::new(Config::default());
        client.connect(OWNER, HELLO).unwrap();
        assert_eq!(offer_client(&mut client, A, &mut link), 1);

        driver.poll(&mut handler).unwrap();
        assert_eq!(driver.udp.receive_stats().datagrams(), 1);
        assert_eq!(driver.udp.host.pending_requests(), 0);
        assert_eq!(handler.requests, usize::from(live));
        if live {
            connected(&mut driver, A);
        }
        assert!(driver.poll_owner_event().is_none());
    }
}

#[test]
fn scoped_netdriver_poll_gate_ordinary_fragment_pressure_and_stamped_cleanup() {
    let transport = Config {
        ping_interval_ms: 60_000,
        ..Config::default()
    };
    let mirror = ServerConfig {
        scene_name: String::new(),
        max_connections: 2,
        ..ServerConfig::default()
    };
    let extent = 2 * (MTU - CHANNELED_HEADER_SIZE - FRAGMENT_HEADER_SIZE);
    let quota = 2 * extent + 2 * std::mem::size_of::<Option<Box<[u8]>>>();
    let ingress = OrderedOwnerIngress::new(OwnerIngressLimits {
        generations: 2,
        ordinary_units: 1,
        ordinary_bytes: quota,
        progress_bytes: MTU,
    });
    assert!(!Host::new(transport.clone()).has_scoped_owner_book());
    let (udp, mut link) = scoped_memory_udp(OWNER, transport.clone(), ingress);
    let mut driver = NetDriver::from_udp(udp, mirror);
    let mut handler = AcceptWitness::default();
    let mut a = Host::new(transport.clone());
    let mut b = Host::new(transport.clone());
    let a_peer = a.connect(OWNER, HELLO).unwrap();
    let b_peer = b.connect(OWNER, HELLO).unwrap();
    assert_eq!(offer_client(&mut a, A, &mut link), 1);
    assert_eq!(offer_client(&mut b, B, &mut link), 1);
    driver.poll(&mut handler).unwrap();
    assert_eq!(driver.udp.receive_stats().datagrams(), 2);
    assert_eq!(handler.requests, 2);
    assert!(link.deliver_to(A, &mut a, Instant::now()) > 0);
    assert!(link.deliver_to(B, &mut b, Instant::now()) > 0);
    let (a_conn, old) = connected(&mut driver, A);
    let (b_conn, other) = connected(&mut driver, B);
    assert_ne!(old, other);
    assert!(driver.poll_owner_event().is_none());

    app(&mut a, a_peer, Message::Ready);
    assert_eq!(offer_client(&mut a, A, &mut link), 1);
    driver.poll(&mut handler).unwrap();
    assert!(link.deliver_to(A, &mut a, Instant::now()) > 0);
    assert_eq!(a.reliable_bytes(), 0);
    let first_callback = event(&mut driver, ServerEvent::Ready(a_conn)).unwrap();

    let payload = vec![b'w'; MTU + 80];
    app(
        &mut a,
        a_peer,
        Message::EntityState {
            net_id: 7,
            payload: payload.clone(),
        },
    );
    let parts: [OrdinaryDatagram; 2] = ordinary_out(&mut a, A)
        .try_into()
        .ok()
        .expect("ordinary Host fragment pair");
    let [first, tail] = parts;
    link.offer(first);
    app(&mut b, b_peer, Message::Ready);
    assert_eq!(offer_client(&mut b, B, &mut link), 1);
    driver.poll(&mut handler).unwrap();
    assert_eq!(ordinary_occupancy(&mut driver.udp), (quota, 1));
    assert!(link.deliver_to(A, &mut a, Instant::now()) > 0);
    assert!(link.deliver_to(B, &mut b, Instant::now()) > 0);
    assert!(a.reliable_bytes() > 0); // ordinary tail is still sender-owned
    assert_eq!(b.reliable_bytes(), 0); // this connection has unrelated progress
    assert!(driver.poll_owner_event().is_none()); // one owner callback at a time

    drop(first_callback);
    driver.poll(&mut handler).unwrap();
    drop(event(&mut driver, ServerEvent::Ready(b_conn)).unwrap());
    assert_eq!(ordinary_occupancy(&mut driver.udp), (quota, 1)); // B didn't need A's ordinary credit
    link.offer(tail);
    driver.poll(&mut handler).unwrap();
    assert!(link.deliver_to(A, &mut a, Instant::now()) > 0);
    assert_eq!(a.reliable_bytes(), 0);
    let final_callback = event(
        &mut driver,
        ServerEvent::EntityState {
            conn: a_conn,
            net_id: 7,
            payload,
        },
    )
    .unwrap();
    assert_eq!(ordinary_occupancy(&mut driver.udp), (quota, 1));

    // Ordinary remote close followed by a same-address reconnect. The
    // stamped replacement may handshake, but it cannot yet bind a game owner.
    a.disconnect(a_peer, &[]);
    assert_eq!(offer_client(&mut a, A, &mut link), 1);
    driver.poll(&mut handler).unwrap();
    assert!(link.deliver_to(A, &mut a, Instant::now()) > 0);
    assert!(driver.poll_owner_event().is_none());
    assert_eq!(driver.connection_for_generation(old), Some(a_conn));

    let mut replacement = Host::new(transport);
    let replacement_peer = replacement.connect(OWNER, HELLO).unwrap();
    assert_eq!(offer_client(&mut replacement, A, &mut link), 1);
    driver.poll(&mut handler).unwrap();
    assert!(link.deliver_to(A, &mut replacement, Instant::now()) > 0);
    assert!(replacement.receive_generation(replacement_peer).is_some());
    assert_eq!(handler.requests, 3);
    let next = driver
        .udp
        .host
        .receive_generation(old.peer())
        .expect("reused raw slot");
    assert_ne!(next, old);
    assert_eq!(
        driver.scoped.waiting.get(&old.peer()).unwrap().generation,
        next
    );
    assert!(driver.connection_for_generation(next).is_none());
    assert_eq!(driver.connection_for_generation(other), Some(b_conn));
    assert!(driver.poll_owner_event().is_none());

    drop(final_callback);
    driver.poll(&mut handler).unwrap();
    let close_callback = event(&mut driver, ServerEvent::Disconnected(a_conn)).unwrap();
    assert_eq!(ordinary_occupancy(&mut driver.udp), (0, 0));
    // A pop alone is not completion; the same callback lease is still live.
    driver.poll(&mut handler).unwrap();
    assert!(driver.connection_for_generation(next).is_none());
    assert!(driver.poll_owner_event().is_none());
    drop(close_callback);

    driver.poll(&mut handler).unwrap();
    let (new_conn, new_stamp) = connected(&mut driver, A);
    assert_eq!(new_stamp, next);
    assert_ne!(new_conn, a_conn);
    assert!(driver.connection_for_generation(old).is_none());
    assert!(driver.scoped.waiting.is_empty());
    assert!(driver.scoped.closing.is_empty());
    assert_eq!(driver.connection_for_generation(other), Some(b_conn));
    assert_eq!(
        driver.udp.host.receive_generation(other.peer()),
        Some(other)
    );

    app(&mut replacement, replacement_peer, Message::Ready);
    assert_eq!(offer_client(&mut replacement, A, &mut link), 1);
    driver.poll(&mut handler).unwrap();
    assert!(link.deliver_to(A, &mut replacement, Instant::now()) > 0);
    assert_eq!(replacement.reliable_bytes(), 0);
    drop(event(&mut driver, ServerEvent::Ready(new_conn)).unwrap());
    assert!(driver.poll_owner_event().is_none());
    assert_eq!(ordinary_occupancy(&mut driver.udp), (0, 0));
    println!("SCOPED_NETDRIVER_POLL_GATE_ORDINARY_OK");
}
