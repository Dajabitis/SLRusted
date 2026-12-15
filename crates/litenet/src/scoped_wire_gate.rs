//! Offline ordinary sender-to-verifier witness. Both hosts are sans IO:
//! only their own normal outbound records are handed across in memory.

use super::*;
use crate::{OwnerBatchLayout, OwnerIngressLimits, ReadyOwnerBatch, ResidentLease};
use std::net::{Ipv4Addr, SocketAddrV4};

const OWNER: SocketAddr = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 38401));
const A: SocketAddr = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 38402));
const B: SocketAddr = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 38403));

fn peer(host: &mut Host, addr: SocketAddr) -> ReceiveGeneration {
    let id = host.next_peer_id();
    host.add_peer(Peer::new(
        id,
        addr,
        ConnectionState::Connected,
        host.config.channels,
    ));
    host.receive_generation(id).unwrap()
}

fn scoped_host(ordinary_bytes: usize) -> Host {
    let mut host = Host::new(Config::default());
    // This module alone may access the private field. There is no production
    // constructor, CLI, config or Cargo feature for selecting that field.
    host.owner_wire_preview = Some(OwnerWirePreview {
        ingress: Some(OrderedOwnerIngress::new(OwnerIngressLimits {
            generations: 2,
            ordinary_units: 1,
            ordinary_bytes,
            progress_bytes: MTU,
        })),
    });
    host
}

fn book(host: &mut Host) -> &mut OrderedOwnerIngress {
    host.scoped_owner_book_mut().unwrap()
}

fn from_sender(host: &mut Host, now: Instant) -> Vec<Vec<u8>> {
    host.update(now);
    std::iter::from_fn(|| host.poll_transmit())
        .map(|(to, bytes)| {
            assert_eq!(to, OWNER);
            bytes
        })
        .collect()
}

fn one_ack(host: &mut Host, expected: SocketAddr) -> Vec<u8> {
    let (to, bytes) = host
        .poll_transmit()
        .expect("normal retained sequence emits an ACK");
    assert_eq!(to, expected);
    let packet = Packet(bytes);
    assert_eq!(packet.property(), Some(Property::Ack));
    packet.0
}

fn one_ordinary(batch: ReadyOwnerBatch, expected: &[u8]) -> ResidentLease {
    let (bytes, layout, guard) = batch.into_parts();
    assert_eq!(
        layout,
        OwnerBatchLayout::ReliableMerged {
            first_end: expected.len() + 2
        }
    );
    assert_eq!(&bytes[2..], expected);
    guard
}

#[test]
fn scoped_owner_gate_decoded_host_retains_before_ack_and_finishes_full_quota() {
    let extent = 2 * (MTU - CHANNELED_HEADER_SIZE - FRAGMENT_HEADER_SIZE);
    let quota = 2 * extent + 2 * std::mem::size_of::<Option<Box<[u8]>>>();
    let mut owner = scoped_host(quota);
    let mut a_sender = Host::new(Config::default());
    let mut b_sender = Host::new(Config::default());
    let a = peer(&mut owner, A);
    let b = peer(&mut owner, B);
    assert!(owner.open_current_owner_generation(a));
    assert!(owner.open_current_owner_generation(b));
    let a_to_owner = peer(&mut a_sender, OWNER);
    let b_to_owner = peer(&mut b_sender, OWNER);
    let now = Instant::now();

    let old = b"normal owner head";
    a_sender
        .send_generation(a_to_owner, 0, DeliveryMethod::ReliableOrdered, old)
        .unwrap();
    let outbound = from_sender(&mut a_sender, now);
    assert_eq!(outbound.len(), 1);
    owner.receive(A, &outbound[0], now);
    assert!(owner.poll_transmit().is_none()); // send tick has not happened yet
    let batch = book(&mut owner).take_ready().unwrap();
    assert_eq!(batch.generation(), a);
    let old_callback = one_ordinary(batch, old);
    owner.update(now + Duration::from_millis(1));
    a_sender.receive(
        OWNER,
        &one_ack(&mut owner, A),
        now + Duration::from_millis(1),
    );
    assert_eq!(a_sender.reliable_bytes(), 0);
    assert!(owner.poll_transmit().is_none());

    let large = vec![b'x'; MTU + 80];
    let start = now + Duration::from_millis(10);
    a_sender
        .send_generation(a_to_owner, 0, DeliveryMethod::ReliableOrdered, &large)
        .unwrap();
    let parts = from_sender(&mut a_sender, start);
    assert_eq!(parts.len(), 2); // standard sender produced its own two parts
    owner.receive(A, &parts[0], start);
    assert_eq!(book(&mut owner).ordinary_occupancy(), (quota, 1));
    owner.receive(A, &parts[0], start + Duration::from_millis(1)); // repeat ordinary accepted part
    assert_eq!(book(&mut owner).ordinary_occupancy(), (quota, 1));
    assert_eq!(book(&mut owner).ready_count(), 0);

    let other = b"independent head";
    let next = start + Duration::from_millis(2);
    b_sender
        .send_generation(b_to_owner, 0, DeliveryMethod::ReliableOrdered, other)
        .unwrap();
    let outbound = from_sender(&mut b_sender, next);
    assert_eq!(outbound.len(), 1);
    owner.receive(B, &outbound[0], next);
    let independent = book(&mut owner).take_ready().unwrap();
    assert_eq!(independent.generation(), b);
    drop(one_ordinary(independent, other));
    assert_eq!(book(&mut owner).ordinary_occupancy(), (quota, 1));

    owner.receive(A, &parts[1], next + Duration::from_millis(1));
    assert_eq!(book(&mut owner).ordinary_occupancy(), (quota, 1));
    assert_eq!(book(&mut owner).ready_count(), 0); // older callback holds A's seat
    owner.update(next + Duration::from_millis(2));
    a_sender.receive(
        OWNER,
        &one_ack(&mut owner, A),
        next + Duration::from_millis(2),
    );
    b_sender.receive(
        OWNER,
        &one_ack(&mut owner, B),
        next + Duration::from_millis(2),
    );
    assert_eq!(a_sender.reliable_bytes(), 0);
    assert_eq!(b_sender.reliable_bytes(), 0);
    assert!(owner.poll_transmit().is_none());

    drop(old_callback);
    owner.update(next + Duration::from_millis(3));
    let complete = book(&mut owner).take_ready().unwrap();
    assert_eq!(complete.generation(), a);
    let (payload, layout, guard) = complete.into_parts();
    assert_eq!(layout, OwnerBatchLayout::Plain);
    assert_eq!(payload, large);
    drop(payload);
    assert_eq!(book(&mut owner).ordinary_occupancy(), (quota, 1));
    drop(guard);
    assert_eq!(book(&mut owner).ordinary_occupancy(), (0, 0));
    assert_eq!(book(&mut owner).ready_count(), 0);
    println!("SCOPED_OWNER_GATE_HOST_PROGRESS_OK");
}

#[test]
fn scoped_owner_gate_unowned_ordinary_gap_remains_with_sender_for_retry() {
    let mut owner = scoped_host(MTU);
    let a = peer(&mut owner, A);
    assert!(owner.open_current_owner_generation(a));
    let mut sender = Host::new(Config::default());
    let remote = peer(&mut sender, OWNER);
    let now = Instant::now();

    // Two fitting ordinary messages that do not share a compound/datagram.
    let first = vec![b'a'; MTU - 64];
    let second = vec![b'b'; MTU - 64];
    sender
        .send_generation(remote, 0, DeliveryMethod::ReliableOrdered, &first)
        .unwrap();
    sender
        .send_generation(remote, 0, DeliveryMethod::ReliableOrdered, &second)
        .unwrap();
    let outbound = from_sender(&mut sender, now);
    assert_eq!(outbound.len(), 2);
    let both = sender.reliable_bytes();

    owner.receive(A, &outbound[1], now);
    owner.update(now + Duration::from_millis(1));
    assert_eq!(book(&mut owner).ready_count(), 0);
    assert_eq!(book(&mut owner).ordinary_occupancy(), (0, 0));
    assert!(owner.poll_transmit().is_none()); // no ownership and no ACK across the ordinary gap

    owner.receive(A, &outbound[0], now + Duration::from_millis(2));
    owner.update(now + Duration::from_millis(3));
    sender.receive(
        OWNER,
        &one_ack(&mut owner, A),
        now + Duration::from_millis(3),
    );
    assert!(sender.reliable_bytes() > 0 && sender.reliable_bytes() < both);
    let ready = book(&mut owner).take_ready().unwrap();
    assert_eq!(ready.generation(), a);
    drop(one_ordinary(ready, &first));

    // Let the actual sender timer produce the ordinary retry, not the fixture.
    let retry_at = now + Duration::from_millis(80);
    let retry = from_sender(&mut sender, retry_at);
    assert_eq!(retry.len(), 1);
    owner.receive(A, &retry[0], retry_at);
    let ready = book(&mut owner).take_ready().unwrap();
    assert_eq!(ready.generation(), a);
    drop(one_ordinary(ready, &second));
    owner.update(retry_at + Duration::from_millis(1));
    sender.receive(
        OWNER,
        &one_ack(&mut owner, A),
        retry_at + Duration::from_millis(1),
    );
    assert_eq!(sender.reliable_bytes(), 0);
    assert_eq!(book(&mut owner).ready_count(), 0);
    println!("SCOPED_OWNER_GATE_RETRY_OK");
}
