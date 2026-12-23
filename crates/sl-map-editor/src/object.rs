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
    Generator(GeneratorSpec),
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
}
