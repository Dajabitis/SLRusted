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

/// `CandyBagGift.BlackCandyChances` and `PinkCandyChances`, as percentages.
const BLACK_CHANCE: f32 = 10.0;
const PINK_CHANCE: f32 = 5.0;

/// `CandyBagGift.ServerGrant`: the six candies a Christmas SCP-2536 gift hands out. The two
/// lines are independent rolls, and the second line overwrites the first candy on a miss: even
/// a Black candy from the 10% roll is replaced by a fresh `Scp330Candies.GetRandom()`.
pub(crate) fn bag_gift_roll(rng: &mut impl Rng) -> [Candy; MAX_CANDIES] {
    std::array::from_fn(|_| {
        let _first = if rng.r#gen::<f32>() * 100.0 <= BLACK_CHANCE {
            Candy::Black
        } else {
            Candy::random(rng)
        };
        if rng.r#gen::<f32>() * 100.0 <= PINK_CHANCE {
            Candy::Pink
        } else {
            Candy::random(rng)
        }
    })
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

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use rand::{Error as RandError, RngCore};

    use super::*;

    /// Chance roll of 25%: a miss for both the 10% and the 5% gates, and an accepted draw
    /// if passed to `gen_range(0..25)` (`v * 25 >> 32 == 15`).
    const CHANCE_MISS: u32 = 0x3FFF_FFFF;
    /// `gen_range(0..25) == 24`: Black from `Scp330Candies.GetRandom()`.
    const BLACK_NORMAL: u32 = 0xF5C2_8F5D;

    /// Supplies exact `u32` draws. `r#gen::<f32>()` consumes one (`value >> 8`), and
    /// `gen_range(0..25)` consumes one accepted draw (`v * 25 >> 32`).
    struct ScriptedRng {
        values: VecDeque<u32>,
    }

    impl ScriptedRng {
        fn new(values: impl IntoIterator<Item = u32>) -> Self {
            Self {
                values: values.into_iter().collect(),
            }
        }
    }

    impl RngCore for ScriptedRng {
        fn next_u32(&mut self) -> u32 {
            self.values
                .pop_front()
                .expect("scripted rng exhausted before the gift was fully rolled")
        }

        fn next_u64(&mut self) -> u64 {
            u64::from(self.next_u32()) | (u64::from(self.next_u32()) << 32)
        }

        fn fill_bytes(&mut self, dest: &mut [u8]) {
            for byte in dest {
                *byte = self.next_u32() as u8;
            }
        }

        fn try_fill_bytes(&mut self, dest: &mut [u8]) -> Result<(), RandError> {
            self.fill_bytes(dest);
            Ok(())
        }
    }

    /// `CandyBagGift.ServerGrant` rolls 10% Black first, then independently rolls 5% Pink,
    /// which replaces even a Black candy with a fresh normal roll when it misses.
    #[test]
    fn candy_bag_rolls_black_before_the_independent_pink_override() {
        // 10% hit, 5% miss, fresh normal roll -> Black.
        let script = [0, CHANCE_MISS, BLACK_NORMAL].repeat(MAX_CANDIES);
        let rolled = bag_gift_roll(&mut ScriptedRng::new(script));
        assert_eq!(rolled, [Candy::Black; MAX_CANDIES]);

        // 10% hit, 5% miss, fresh normal roll -> Green.
        let script = [0, CHANCE_MISS, 0].repeat(MAX_CANDIES);
        let rolled = bag_gift_roll(&mut ScriptedRng::new(script));
        assert_eq!(rolled, [Candy::Green; MAX_CANDIES]);
    }

    #[test]
    fn candy_bag_pink_override_replaces_both_earlier_rolls() {
        // 10% miss, normal Green, 5% hit.
        let script = [CHANCE_MISS, 0, 0].repeat(MAX_CANDIES);
        let rolled = bag_gift_roll(&mut ScriptedRng::new(script));
        assert_eq!(rolled, [Candy::Pink; MAX_CANDIES]);

        // 10% Black hit, 5% hit; no fresh normal roll follows the Pink hit.
        let script = [0, 0].repeat(MAX_CANDIES);
        let rolled = bag_gift_roll(&mut ScriptedRng::new(script));
        assert_eq!(rolled, [Candy::Pink; MAX_CANDIES]);
    }

    /// The C# gates are `10f >= Random.Range(0f, 100f)` and `5f >= ...`, so their boundaries
    /// are inclusive. `r#gen::<f32>()` uses the high 24 bits, making the two values below
    /// straddle each percentage exactly.
    #[test]
    fn candy_bag_chance_rolls_match_the_game_percentages() {
        // Just below 10% and just below 5% both hit: Pink, with only two draws per candy.
        let script = [0x1999_9900, 0x0CCC_CC00].repeat(MAX_CANDIES);
        let rolled = bag_gift_roll(&mut ScriptedRng::new(script));
        assert_eq!(rolled, [Candy::Pink; MAX_CANDIES]);

        // Just above 10% misses, the normal roll is Green, just below 5% hits.
        let script = [0x1999_9A00, 0, 0x0CCC_CC00].repeat(MAX_CANDIES);
        let rolled = bag_gift_roll(&mut ScriptedRng::new(script));
        assert_eq!(rolled, [Candy::Pink; MAX_CANDIES]);
    }
}
