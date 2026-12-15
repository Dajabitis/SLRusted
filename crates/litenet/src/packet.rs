//! Wire format of the Northwood fork of LiteNetLib (protocol id 13).
//!
//! Every datagram starts with one header byte: bits 0-4 the [`Property`], bits 5-6 the
//! connection number, bit 7 the fragment flag. Multi-byte values are little-endian.

/// `NetConstants.ProtocolId`.
pub const PROTOCOL_ID: i32 = 13;
/// Sequence numbers wrap at this value (`NetConstants.MaxSequence`).
pub const MAX_SEQUENCE: i32 = 32768;
const HALF_MAX_SEQUENCE: i32 = 16384;
/// Reliable window (`NetConstants.DefaultWindowSize`).
pub const WINDOW_SIZE: usize = 64;
/// MTU used by SCP:SL: MTU discovery is off, so it stays at `PossibleMtu[0]`.
pub const MTU: usize = 1024;
/// Largest datagram LiteNetLib produces (`NetConstants.MaxPacketSize`).
pub const MAX_PACKET_SIZE: usize = 1432;
/// Header of channeled packets: property, sequence (u16), channel id.
pub const CHANNELED_HEADER_SIZE: usize = 4;
/// Extra header of fragments: fragment id, part, total (u16 each).
pub const FRAGMENT_HEADER_SIZE: usize = 6;
/// `NetConstants.MaxConnectionNumber`.
pub const MAX_CONNECTION_NUMBER: u8 = 4;

/// `LiteNetLib.PacketProperty`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Property {
    Unreliable = 0,
    Channeled = 1,
    Ack = 2,
    Ping = 3,
    Pong = 4,
    ConnectRequest = 5,
    ConnectAccept = 6,
    Disconnect = 7,
    UnconnectedMessage = 8,
    MtuCheck = 9,
    MtuOk = 10,
    Broadcast = 11,
    Merged = 12,
    ShutdownOk = 13,
    PeerNotFound = 14,
    InvalidProtocol = 15,
    NatMessage = 16,
    Empty = 17,
    ReliableMerged = 18,
}

impl Property {
    pub fn from_byte(b: u8) -> Option<Self> {
        use Property::*;
        Some(match b & 0x1F {
            0 => Unreliable,
            1 => Channeled,
            2 => Ack,
            3 => Ping,
            4 => Pong,
            5 => ConnectRequest,
            6 => ConnectAccept,
            7 => Disconnect,
            8 => UnconnectedMessage,
            9 => MtuCheck,
            10 => MtuOk,
            11 => Broadcast,
            12 => Merged,
            13 => ShutdownOk,
            14 => PeerNotFound,
            15 => InvalidProtocol,
            16 => NatMessage,
            17 => Empty,
            18 => ReliableMerged,
            _ => return None,
        })
    }

    /// `NetPacket.HeaderSizes`.
    pub fn header_size(self) -> usize {
        match self {
            Property::Channeled | Property::Ack | Property::ReliableMerged => 4,
            Property::Ping => 3,
            Property::ConnectRequest => 18,
            Property::ConnectAccept => 15,
            Property::Disconnect => 9,
            Property::Pong => 11,
            _ => 1,
        }
    }
}

/// `LiteNetLib.DeliveryMethod`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum DeliveryMethod {
    ReliableUnordered = 0,
    Sequenced = 1,
    ReliableOrdered = 2,
    ReliableSequenced = 3,
    Unreliable = 4,
}

impl DeliveryMethod {
    pub fn from_byte(b: u8) -> Option<Self> {
        Some(match b {
            0 => DeliveryMethod::ReliableUnordered,
            1 => DeliveryMethod::Sequenced,
            2 => DeliveryMethod::ReliableOrdered,
            3 => DeliveryMethod::ReliableSequenced,
            4 => DeliveryMethod::Unreliable,
            _ => return None,
        })
    }
}

/// One existing ReliableMerged child span, relative to the compound body.
/// The legacy walk may stop after a valid prefix; the credited route verifies
/// the whole compound before recording its ACK.
pub fn reliable_merged_child(body: &[u8], at: usize) -> Option<std::ops::Range<usize>> {
    let start = at.checked_add(2)?;
    let size = usize::from(u16::from_le_bytes(body.get(at..start)?.try_into().ok()?));
    let end = start.checked_add(size)?;
    (size != 0 && end <= body.len()).then_some(start..end)
}

/// A packet: the raw datagram bytes, header included.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Packet(pub Vec<u8>);

impl Packet {
    /// A zeroed packet with the header of `property` and `payload_size` bytes after it.
    pub fn new(property: Property, payload_size: usize) -> Self {
        let mut data = vec![0u8; property.header_size() + payload_size];
        data[0] = property as u8;
        Packet(data)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn property(&self) -> Option<Property> {
        Property::from_byte(self.0[0])
    }

    pub fn set_property(&mut self, p: Property) {
        self.0[0] = (self.0[0] & 0xE0) | p as u8;
    }

    pub fn connection_number(&self) -> u8 {
        (self.0[0] & 0x60) >> 5
    }

    pub fn set_connection_number(&mut self, n: u8) {
        self.0[0] = (self.0[0] & 0x9F) | (n << 5);
    }

    pub fn is_fragmented(&self) -> bool {
        self.0[0] & 0x80 != 0
    }

    pub fn mark_fragmented(&mut self) {
        self.0[0] |= 0x80;
    }

    pub fn sequence(&self) -> u16 {
        read_u16(&self.0, 1)
    }

    pub fn set_sequence(&mut self, s: u16) {
        write_u16(&mut self.0, 1, s);
    }

    pub fn channel_id(&self) -> u8 {
        self.0[3]
    }

    pub fn set_channel_id(&mut self, id: u8) {
        self.0[3] = id;
    }

    pub fn fragment_id(&self) -> u16 {
        read_u16(&self.0, 4)
    }

    pub fn fragment_part(&self) -> u16 {
        read_u16(&self.0, 6)
    }

    pub fn fragments_total(&self) -> u16 {
        read_u16(&self.0, 8)
    }

    pub fn set_fragment(&mut self, id: u16, part: u16, total: u16) {
        write_u16(&mut self.0, 4, id);
        write_u16(&mut self.0, 6, part);
        write_u16(&mut self.0, 8, total);
        self.mark_fragmented();
    }

    /// `NetPacket.Verify`: known property and enough bytes for its header.
    pub fn verify(&self) -> bool {
        verify(&self.0)
    }
}

/// `NetPacket.Verify` on raw bytes.
pub fn verify(data: &[u8]) -> bool {
    let Some(&first) = data.first() else {
        return false;
    };
    let Some(property) = Property::from_byte(first) else {
        return false;
    };
    let header = property.header_size();
    if first & 0x80 != 0 {
        data.len() >= header + FRAGMENT_HEADER_SIZE
    } else {
        data.len() >= header
    }
}

/// `NetUtils.RelativeSequenceNumber`: signed distance from `expected` to `number`, wrapping.
pub fn relative_sequence(number: i32, expected: i32) -> i32 {
    (number - expected + MAX_SEQUENCE + HALF_MAX_SEQUENCE) % MAX_SEQUENCE - HALF_MAX_SEQUENCE
}

pub(crate) fn read_u16(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

pub(crate) fn write_u16(b: &mut [u8], at: usize, v: u16) {
    b[at..at + 2].copy_from_slice(&v.to_le_bytes());
}

pub(crate) fn read_i32(b: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

pub(crate) fn write_i32(b: &mut [u8], at: usize, v: i32) {
    b[at..at + 4].copy_from_slice(&v.to_le_bytes());
}

pub(crate) fn read_i64(b: &[u8], at: usize) -> i64 {
    i64::from_le_bytes(b[at..at + 8].try_into().unwrap())
}

pub(crate) fn write_i64(b: &mut [u8], at: usize, v: i64) {
    b[at..at + 8].copy_from_slice(&v.to_le_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_bits() {
        let mut p = Packet::new(Property::Channeled, 0);
        p.set_connection_number(3);
        p.mark_fragmented();
        assert_eq!(p.0[0], 0x80 | (3 << 5) | 1);
        assert_eq!(p.property(), Some(Property::Channeled));
        assert_eq!(p.connection_number(), 3);
        p.set_property(Property::Ack);
        assert_eq!(p.connection_number(), 3);
        assert!(p.is_fragmented());
    }

    #[test]
    fn relative_sequence_wraps() {
        assert_eq!(relative_sequence(5, 3), 2);
        assert_eq!(relative_sequence(3, 5), -2);
        assert_eq!(relative_sequence(1, 32767), 2);
        assert_eq!(relative_sequence(32767, 1), -2);
    }

    #[test]
    fn verify_checks_header_size() {
        assert!(!verify(&[]));
        assert!(!verify(&[Property::Channeled as u8, 0, 0]));
        assert!(verify(&[Property::Channeled as u8, 0, 0, 0]));
        assert!(!verify(&[0x80 | Property::Channeled as u8, 0, 0, 0]));
        assert!(!verify(&[19]));
    }
}
