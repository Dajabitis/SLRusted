//! Candy IDs and the `Scp330NetworkHandler` wire format.

use mirror_proto::{NetworkReader, NetworkWriter, message_id, pack};
use rand::Rng;

pub const SELECT: &str = "InventorySystem.Items.Usables.Scp330.SelectScp330Message";
pub const SYNC: &str = "InventorySystem.Items.Usables.Scp330.SyncScp330Message";
pub const BOWL: &str = "Interactables.Interobjects.Scp330Interobject";
pub const PICKUP: &str = "InventorySystem.Items.Usables.Scp330.Scp330Pickup";
pub const KIND: &str = "InventorySystem.Items.Usables.Scp330.CandyKindID";
/// `Scp330Bag.MaxCandies`.
pub const MAX_CANDIES: usize = 6;

/// The normal `CandyKindID` values, from the extracted enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Candy {
    Rainbow = 1,
    Yellow = 2,
    Purple = 3,
    Red = 4,
    Green = 5,
    Blue = 6,
    Pink = 7,
    Black = 11,
}

impl Candy {
    pub fn from_id(id: u8) -> Option<Self> {
        [
            Self::Rainbow,
            Self::Yellow,
            Self::Purple,
            Self::Red,
            Self::Green,
            Self::Blue,
            Self::Pink,
            Self::Black,
        ]
        .into_iter()
        .find(|&candy| candy as u8 == id)
    }

    /// `Scp330Candies.NormalCandies`: six weight-1 colors, Pink weight 0, Black weight 0.25.
    pub fn random(rng: &mut impl Rng) -> Self {
        match rng.gen_range(0..25) / 4 {
            0 => Self::Green,
            1 => Self::Purple,
            2 => Self::Rainbow,
            3 => Self::Red,
            4 => Self::Yellow,
            5 => Self::Blue,
            _ => Self::Black,
        }
    }
}

pub(crate) struct Selection {
    pub serial: u16,
    pub index: usize,
    pub drop: bool,
}

impl Selection {
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let mut reader = NetworkReader::new(bytes);
        let serial = reader.read_u16().ok()?;
        let encoded = reader.read_i8().ok()?;
        let index = usize::from(encoded.unsigned_abs()).checked_sub(1)?;
        (reader.remaining() == 0 && index < MAX_CANDIES).then_some(Self {
            serial,
            index,
            drop: encoded < 0,
        })
    }
}

/// The client sends an index; the server announces the selected candy kind.
pub(crate) fn selected(serial: u16, candy: Candy) -> Vec<u8> {
    let mut writer = NetworkWriter::new();
    writer.write_u16(serial).write_i8(candy as i8 + 1);
    pack(message_id(SELECT), writer.as_bytes())
}

pub(crate) fn sync(serial: u16, candies: &[Candy]) -> Vec<u8> {
    let mut writer = NetworkWriter::new();
    writer.write_u16(serial).write_u8(candies.len() as u8);
    for &candy in candies {
        writer.write_u8(candy as u8);
    }
    pack(message_id(SYNC), writer.as_bytes())
}
