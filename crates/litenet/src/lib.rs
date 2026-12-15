//! Reimplementation of the Northwood fork of LiteNetLib (protocol id 13), the UDP transport
//! under SCP:SL's Mirror networking.
//!
//! [`Host`] is a sans-IO state machine (`receive` datagrams, `update` timers, `poll_transmit`
//! and `poll_event`); [`UdpHost`] drives it over a real socket.

mod channel;
pub mod data;
pub mod host;
mod owner_ingress;
pub mod packet;
mod reorder;
pub mod udp;

pub use channel::{OrderedHeadResult, ReliableChannel};
pub use data::{DataReader, DataWriter, Malformed};
pub use host::{
    Config, ConnectionState, DisconnectReason, Event, Host, Limits, PeerId, SendError,
    StampedTransportEvent,
};
pub use owner_ingress::{
    CompleteOwnerFragments, CompletionLease, OrderedFragmentPart, OrderedOwnerIngress,
    OwnerBatchLayout, OwnerFragmentGroup, OwnerIngressLimits, OwnerRetirePermit, ReadyOwnerBatch,
    ReceiveGeneration, ResidentLease,
};
pub use packet::DeliveryMethod;
pub use udp::{DatagramIo, ReceivePollStats, UdpHost};
