//! What the editor asks the game to place, in the terms of a map or schematic.

pub(crate) mod placed;

use crate::math::Vec3;
use placed::PlacedKind;

/// `AdminToyBase.MovementSmoothing` ProjectMER gives its toys.
pub(crate) const SMOOTHING: u8 = 60;
/// `TextToy.DefaultDisplaySize`.
pub(crate) const TEXT_SIZE: [f32; 2] = [200.0, 50.0];

/// Names only the game knows.
#[derive(Clone, Debug, Default)]
pub struct Catalog {
    /// `ItemType`.
    pub items: Vec<String>,
    /// `RoleTypeId` with each role's color.
    pub roles: Vec<(String, [f32; 4])>,
    /// What each type of locker holds unless a map says otherwise.
    pub lockers: Vec<LockerSpec>,
}

pub(crate) fn target(kind: i32) -> PlacedKind {
    match kind {
        0 => PlacedKind::SportTarget,
        1 => PlacedKind::DboyTarget,
        _ => PlacedKind::BinaryTarget,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    Toy(PlacedKind),
    Pickup {
        /// `ItemType` name or number.
        item: String,
        /// Percent.
        chance: f32,
        locked: bool,
    },
    Door(DoorSpec),
    Tesla(TeslaSpec),
    Elevator(ElevatorSpec),
    Generator(GeneratorSpec),
    Locker(LockerSpec),
    Workstation {
        interactable: bool,
    },
    /// One of [`PREFAB_TYPES`](crate::PREFAB_TYPES).
    Prefab(i32),
    /// `SpawnableCullingParent`: clients switch off what belongs to it while they do not see this box.
    CullingParent {
        size: Vec3,
    },
}

/// `LockerLoot`: what the chambers of a locker draw from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LockerLoot {
    /// `ItemType` name or number.
    pub item: String,
    /// How many chambers can draw it.
    pub uses: i32,
    /// `ProbabilityPoints`: this many more tickets than one.
    pub points: i32,
    pub min: i32,
    pub max: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LockerChamber {
    /// Empty means any item.
    pub items: Vec<String>,
    pub open: bool,
    /// `DoorPermissionFlags`; every one is needed.
    pub permissions: u16,
}

/// A locker as a map describes it. `None` is the prefab's own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LockerSpec {
    /// ProjectMER's `LockerType`, 0 to 16.
    pub kind: i32,
    pub loot: Option<Vec<LockerLoot>>,
    /// Chambers past the end of the list keep the prefab's settings.
    pub chambers: Option<Vec<LockerChamber>>,
}

/// A door as a map describes it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DoorSpec {
    /// ProjectMER's `DoorType`, 0 to 11.
    pub kind: i32,
    pub open: bool,
    pub locked: bool,
    /// `DoorPermissionFlags`.
    pub permissions: u16,
    /// Every permission is needed, not just one.
    pub require_all: bool,
}

/// A tesla gate as a map describes it. Below zero is the game's own value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TeslaSpec {
    pub trigger_range: f32,
    pub idle_range: f32,
    pub windup_time: f32,
    pub cooldown_time: f32,
}

impl Default for TeslaSpec {
    fn default() -> Self {
        Self {
            trigger_range: -1.0,
            idle_range: -1.0,
            windup_time: -1.0,
            cooldown_time: -1.0,
        }
    }
}

/// An elevator between two stops. The object itself is the cabin at the first one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElevatorSpec {
    /// The second stop as the cabin sees it from the first, in meters.
    pub top_offset: Vec3,
    /// Seconds between the stops.
    pub travel_time: f32,
    /// ProjectMER's `DoorType` of the doors at the stops, 0 to 11.
    pub door: i32,
}

impl Default for ElevatorSpec {
    fn default() -> Self {
        Self {
            top_offset: [0.0, 10.0, 0.0],
            travel_time: 5.0,
            door: 0,
        }
    }
}

/// The middle of the cabin from its floor, and its size inside.
pub const CABIN_CENTER: Vec3 = [0.0, 1.7918, -0.2625];
pub const CABIN_SIZE: Vec3 = [4.066, 4.1005, 4.3777];

/// An SCP-079 generator as a map describes it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GeneratorSpec {
    /// Seconds.
    pub activation_time: f32,
    pub deactivation_time: f32,
    pub open: bool,
    pub unlocked: bool,
    pub engaged: bool,
    pub activating: bool,
    /// `DoorPermissionFlags`.
    pub permissions: u16,
}

impl Default for GeneratorSpec {
    fn default() -> Self {
        Self {
            activation_time: 125.0,
            deactivation_time: 125.0,
            open: false,
            unlocked: false,
            engaged: false,
            activating: false,
            permissions: 256,
        }
    }
}

/// One object to spawn, in world space.
#[derive(Clone, Debug, PartialEq)]
pub struct Placement {
    pub content: Content,
    pub position: Vec3,
    pub rotation: [f32; 4],
    pub scale: Vec3,
    pub smoothing: u8,
    pub is_static: bool,
    /// Only those a `CullingZone` shows it to have it.
    pub hidden: bool,
    /// The place of its [`Content::CullingParent`] among the placements.
    pub parent: Option<usize>,
}
