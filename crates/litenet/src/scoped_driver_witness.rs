//! Dev-dependency witness for the actual UdpHost poll, using only in-memory
//! records from ordinary Host sends. This module cannot construct a socket.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::io;
use std::net::SocketAddr;
use std::rc::Rc;
use std::time::Instant;

use super::{DatagramIo, MAX_PACKET_SIZE, UdpHost};
use crate::{Config, Host, OrderedOwnerIngress};

const WITNESS_QUEUE_LIMIT: usize = 32;

pub struct OrdinaryDatagram {
    from: SocketAddr,
    to: SocketAddr,
    bytes: Vec<u8>,
}

#[derive(Default)]
struct Queues {
    incoming: VecDeque<OrdinaryDatagram>,
    outgoing: VecDeque<OrdinaryDatagram>,
}

/// Passive in-memory I/O used only by the witness Host; no socket API.
pub struct WitnessDatagramIo {
    queues: Rc<RefCell<Queues>>,
    address: SocketAddr,
}

impl DatagramIo for WitnessDatagramIo {
    fn recv_from(&mut self, buf: &mut [u8]) -> io::Result<(usize, SocketAddr)> {
        let Some(frame) = self.queues.borrow_mut().incoming.pop_front() else {
            return Err(io::ErrorKind::WouldBlock.into());
        };
        if frame.to != self.address || frame.bytes.len() > buf.len() {
            return Err(io::Error::other(
                "ordinary witness datagram does not fit its receiver",
            ));
        }
        buf[..frame.bytes.len()].copy_from_slice(&frame.bytes);
        Ok((frame.bytes.len(), frame.from))
    }

    fn send_to(&mut self, buf: &[u8], to: SocketAddr) -> io::Result<usize> {
        let mut queues = self.queues.borrow_mut();
        if queues.outgoing.len() >= WITNESS_QUEUE_LIMIT || buf.len() > MAX_PACKET_SIZE * 2 {
            return Err(io::Error::other("bounded witness output exceeded"));
        }
        queues.outgoing.push_back(OrdinaryDatagram {
            from: self.address,
            to,
            bytes: buf.to_vec(),
        });
        Ok(buf.len())
    }

    fn local_addr(&self) -> io::Result<SocketAddr> {
        Ok(self.address)
    }
}

pub struct WitnessLink {
    queues: Rc<RefCell<Queues>>,
}

impl WitnessLink {
    /// Only records emitted by a normal sans-IO Host can enter the witness input.
    pub fn take_client_send(sender: &mut Host, from: SocketAddr) -> Option<OrdinaryDatagram> {
        let (to, bytes) = sender.poll_transmit()?;
        Some(OrdinaryDatagram { from, to, bytes })
    }

    pub fn offer(&mut self, frame: OrdinaryDatagram) {
        let mut queues = self.queues.borrow_mut();
        assert!(queues.incoming.len() < WITNESS_QUEUE_LIMIT);
        queues.incoming.push_back(frame);
    }

    /// Deliver ordinary output to a modeled Host, never to the network.
    pub fn deliver_to(&mut self, to: SocketAddr, peer: &mut Host, now: Instant) -> usize {
        let mut queues = self.queues.borrow_mut();
        let mut delivered = 0;
        for _ in 0..queues.outgoing.len() {
            let frame = queues.outgoing.pop_front().unwrap();
            if frame.to == to {
                peer.receive(frame.from, &frame.bytes, now);
                delivered += 1;
            } else {
                queues.outgoing.push_back(frame);
            }
        }
        delivered
    }
}

/// This fixture constructor installs the book on a fresh memory backend.
pub fn scoped_memory_udp(
    addr: SocketAddr,
    config: Config,
    ingress: OrderedOwnerIngress,
) -> (UdpHost<WitnessDatagramIo>, WitnessLink) {
    let queues = Rc::<RefCell<Queues>>::default();
    let link = WitnessLink {
        queues: Rc::clone(&queues),
    };
    let udp = UdpHost::with_host(
        WitnessDatagramIo {
            queues,
            address: addr,
        },
        Host::with_owner_ingress(config, ingress),
    );
    (udp, link)
}

pub fn ordinary_occupancy(udp: &mut UdpHost<impl DatagramIo>) -> (usize, usize) {
    udp.host
        .scoped_owner_book_mut()
        .unwrap()
        .ordinary_occupancy()
}
