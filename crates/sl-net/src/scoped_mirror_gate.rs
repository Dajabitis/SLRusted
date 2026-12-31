//! Offline Host stamp -> existing Mirror cursor -> owner callback receipt.
//! No UDP socket or selectable wire-preview mode is involved in this witness.

use super::*;
use litenet::{
    Config, Event, Host, OrderedFragmentPart, OrderedHeadResult, OwnerIngressLimits, SendError,
};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::time::{Duration, Instant};

const OWNER: SocketAddr = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 38501));
const FIRST: SocketAddr = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 38502));
const NEXT: SocketAddr = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 38503));

fn credits() -> OrderedOwnerIngress {
    OrderedOwnerIngress::new(OwnerIngressLimits {
        generations: 2,
        ordinary_units: 1,
        ordinary_bytes: 8192,
        progress_bytes: 128,
    })
}

fn connected(host: &mut Host, from: SocketAddr, now: Instant) -> ReceiveGeneration {
    let mut sender = Host::new(Config::default());
    sender.connect(OWNER, &[]).unwrap();
    let (to, ordinary_request) = sender.poll_transmit().unwrap();
    assert_eq!(to, OWNER);
    host.receive(from, &ordinary_request, now);
    let (event, stamp) = host.poll_stamped_event().unwrap().into_parts();
    assert!(matches!(event, Event::ConnectionRequest { addr, .. } if addr == from));
    assert!(stamp.is_none());
    let peer = host.accept(from).unwrap();
    let (event, stamp) = host.poll_stamped_event().unwrap().into_parts();
    assert_eq!(event, Event::Connected { peer, addr: from });
    let stamp = stamp.expect("Connected carries emission-time generation");
    assert_eq!(host.receive_generation(peer), Some(stamp));
    while host.poll_transmit().is_some() {} // discard only fixture control output in memory
    stamp
}

fn packed(message: Message) -> Box<[u8]> {
    let mut batch = Batcher::new(64);
    batch.add_message(&message.encode(), 1.0);
    batch.take_batch().unwrap().into_boxed_slice()
}

#[test]
fn scoped_owner_gate_mirror_guard_retires_only_exact_terminal_generation() {
    let mut host = Host::new(Config::default());
    let mut book = credits();
    let now = Instant::now();
    let old = connected(&mut host, FIRST, now);
    assert!(book.open(old));

    let mut mirror = MirrorServer::new(ServerConfig::default());
    assert!(mirror.on_stamped_owner_connected(11, old, 0.0));
    assert_eq!(mirror.poll_event(), Some(ServerEvent::Connected(11)));
    mirror.set_ready(11);

    assert_eq!(
        host.stage_owner_ordered_head(old, 0, packed(Message::AddPlayer), &mut book),
        OrderedHeadResult::Accepted
    );
    // A genuine normal partial group is still waiting at terminal.
    assert_eq!(
        host.stage_owner_ordered_fragment_at(
            old,
            1,
            OrderedFragmentPart {
                group: 1,
                index: 0,
                total: 2
            },
            Box::from(&packed(Message::Ready)[..]),
            &mut book,
            now,
        ),
        OrderedHeadResult::Accepted
    );
    let mut schedule = OwnerReceiveSchedule::default();
    assert_eq!(
        schedule.relay_ready(&mirror, &mut book, 1.0, 1, |_| Some(99)),
        0
    );
    assert_eq!(book.ready_count(), 1);
    assert_eq!(
        schedule.relay_ready(&mirror, &mut book, 1.0, 1, |stamp| (stamp == old)
            .then_some(11)),
        1
    );
    assert_eq!(book.ready_count(), 0);
    let mut actual_callback = None;
    for _ in 0..16 {
        assert!(schedule.step(&mut mirror));
        if let Some(event) = mirror.poll_owner_event() {
            let (event, receipt) = event.into_parts();
            assert_eq!(event, ServerEvent::AddPlayer(11));
            actual_callback = receipt;
            break;
        }
    }
    let actual_callback = actual_callback.expect("real owner event retains its receive lease");
    assert!(book.terminal_retire_permit(old).is_none()); // merely having work is not terminal

    assert!(host.disconnect_generation(old, &[]));
    let (closed, stamp) = host.poll_stamped_event().unwrap().into_parts();
    assert!(matches!(closed, Event::Disconnected { peer, .. } if peer == old.peer()));
    assert_eq!(stamp, Some(old));
    assert!(mirror.note_stamped_owner_close(11, stamp.unwrap()));
    assert!(host.finish_owner_transport(old, &mut book));
    assert!(
        mirror
            .finish_stamped_owner_disconnect(11, old, &book)
            .is_none()
    );

    let reuse_at =
        Instant::now() + Duration::from_millis(u64::from(host.config().disconnect_timeout_ms) + 1);
    host.update(reuse_at);
    let replacement = connected(&mut host, NEXT, reuse_at);
    assert_eq!(replacement.peer(), old.peer());
    assert_ne!(replacement, old);
    assert!(!book.open(replacement));
    assert!(!mirror.note_stamped_owner_close(11, replacement));
    assert!(host.finish_owner_transport(old, &mut book)); // idempotent terminal seal
    assert_eq!(
        host.send_generation(
            old,
            0,
            DeliveryMethod::ReliableOrdered,
            b"ordinary old update"
        ),
        Err(SendError::NotConnected)
    );
    assert!(!host.disconnect_generation(old, &[]));
    assert_eq!(
        host.receive_generation(replacement.peer()),
        Some(replacement)
    );

    drop(actual_callback);
    for _ in 0..16 {
        if !schedule.step(&mut mirror) {
            break;
        }
        assert!(mirror.poll_owner_event().is_none());
    }
    let close_barrier = mirror
        .finish_stamped_owner_disconnect(11, old, &book)
        .unwrap();
    assert!(mirror.poll_event().is_none()); // the legacy reader cannot consume this guarded close
    let close_barrier = close_barrier.try_retire(&mut book).err().unwrap();
    let (event, disconnect_callback) = mirror.poll_owner_event().unwrap().into_parts();
    assert_eq!(event, ServerEvent::Disconnected(11));
    let disconnect_callback = disconnect_callback.expect("popping the close is not completion");
    let close_barrier = close_barrier.try_retire(&mut book).err().unwrap();
    assert!(!book.open(replacement));

    drop(disconnect_callback);
    let mut other_book = credits();
    assert!(other_book.open(old));
    assert!(host.finish_owner_transport(old, &mut other_book));
    assert!(other_book.terminal_retire_permit(old).is_some());
    let close_barrier = close_barrier.try_retire(&mut other_book).err().unwrap();
    assert!(close_barrier.try_retire(&mut book).is_ok());
    assert!(book.terminal_retire_permit(old).is_none());
    assert_eq!(book.ready_count(), 0);
    assert!(book.open(replacement));
    assert!(mirror.on_stamped_owner_connected(12, replacement, 2.0));
    assert_eq!(mirror.poll_event(), Some(ServerEvent::Connected(12)));
    assert!(!mirror.note_stamped_owner_close(12, old));
    assert!(mirror.poll_owner_event().is_none());
    println!("SCOPED_OWNER_GATE_MIRROR_TERMINAL_OK");
}
