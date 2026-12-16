//! After-only, value snapshots of completed SCP-914 item operations.

/// The setting captured by the machine when it processed the source.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
#[non_exhaustive]
pub enum Scp914ItemSetting {
    Rough = 0,
    Coarse = 1,
    OneToOne = 2,
    Fine = 3,
    VeryFine = 4,
}

impl TryFrom<u8> for Scp914ItemSetting {
    type Error = ();

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Rough),
            1 => Ok(Self::Coarse),
            2 => Ok(Self::OneToOne),
            3 => Ok(Self::Fine),
            4 => Ok(Self::VeryFine),
            _ => Err(()),
        }
    }
}

/// A copied item identity, not a handle or a grant of access to an owner.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Scp914ItemSource {
    WorldPickup {
        item_type: i32,
        serial: u16,
        net_id: u32,
    },
    InventoryItem {
        item_type: i32,
        serial: u16,
        was_held: bool,
    },
}

/// A committed result. World positions and round counts are copied at the
/// commit; a result may have moved or been collected by the time it is read.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum Scp914ItemOutput {
    WorldPickup {
        item_type: i32,
        serial: u16,
        net_id: u32,
        position: Option<[f32; 3]>,
        ammo_rounds: Option<u16>,
    },
    InventoryItem {
        item_type: i32,
        serial: u16,
    },
    ReserveAmmo {
        item_type: i32,
        rounds: u16,
    },
}

/// One successfully processed input. An empty output list means the item
/// was consumed, not ignored or unsuccessfully delivered. Retained items
/// keep their original identity. Serials are observations, not live handles.
#[derive(Clone, Debug, PartialEq)]
pub struct Scp914ItemOutcome {
    scene: u64,
    setting: Scp914ItemSetting,
    source: Scp914ItemSource,
    outputs: Vec<Scp914ItemOutput>,
}

impl Scp914ItemOutcome {
    pub fn new(
        scene: u64,
        setting: Scp914ItemSetting,
        source: Scp914ItemSource,
        outputs: Vec<Scp914ItemOutput>,
    ) -> Self {
        Self {
            scene,
            setting,
            source,
            outputs,
        }
    }

    pub fn scene(&self) -> u64 {
        self.scene
    }

    pub fn setting(&self) -> Scp914ItemSetting {
        self.setting
    }

    pub fn source(&self) -> Scp914ItemSource {
        self.source
    }

    pub fn outputs(&self) -> &[Scp914ItemOutput] {
        &self.outputs
    }
}
