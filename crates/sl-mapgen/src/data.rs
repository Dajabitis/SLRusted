//! Input data of the generator: `data/world/mapgen.json`, produced by `tools/asset-extract`.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

/// `MapGeneration.RoomName.HczCheckpointToEntranceZone`.
pub const ROOM_NAME_HCZ_CHECKPOINT_TO_ENTRANCE: i32 = 13;
/// `MapGeneration.RoomShape.Straight`.
pub const ROOM_SHAPE_STRAIGHT: i32 = 2;

/// `MapGeneration.Holidays.HolidayType`. The 14.2.9 build has `None` compiled in
/// (`GameCore.Version.ActiveHoliday`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(i32)]
pub enum Holiday {
    #[default]
    None = 0,
    Christmas = 1,
    Halloween = 2,
    AprilFools = 3,
}

#[derive(Debug, Deserialize)]
pub struct MapGenData {
    pub pair_definitions: Vec<GlyphShapePair>,
    pub generators: Vec<GeneratorData>,
    /// `SpawnableRoom` prefabs keyed by a stable asset id.
    pub rooms: BTreeMap<String, RoomData>,
    /// Registered room connectors, in registration order.
    pub connectors: Vec<ConnectorTemplate>,
    pub structures: StructureSettings,
}

impl MapGenData {
    pub fn load(path: impl AsRef<Path>) -> Result<Self, LoadError> {
        let text = std::fs::read_to_string(path)?;
        Ok(serde_json::from_str(&text)?)
    }

    pub fn room(&self, key: &str) -> &RoomData {
        &self.rooms[key]
    }
}

#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    #[error("cannot read map generation data: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid map generation data: {0}")]
    Json(#[from] serde_json::Error),
}

/// `MapGeneration.GlyphShapePair`.
#[derive(Debug, Deserialize)]
pub struct GlyphShapePair {
    pub color: [u8; 4],
    pub center_offset: [i32; 2],
    pub shape: i32,
    pub specific_rooms: Vec<i32>,
    pub rotations: Vec<f32>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum GeneratorData {
    /// `AtlasZoneGenerator`.
    Atlas(AtlasGeneratorData),
    /// `LightContainmentZoneGenerator`: an atlas generator that also relabels rooms (visual only).
    Lcz(AtlasGeneratorData),
    /// `EntranceZoneGenerator`: an atlas generator aligned to the HCZ checkpoints.
    Ez {
        #[serde(flatten)]
        atlas: AtlasGeneratorData,
        /// Index of the HCZ generator in `MapGenData::generators`.
        hcz_generator: usize,
        hard_position_offset: [f32; 3],
        hard_rotation_offset: f32,
    },
    /// `SingleRoomZoneGenerator`.
    Single {
        object: Option<String>,
        target_zone: i32,
        room: String,
        position: [f32; 3],
        rotation: [f32; 4],
    },
}

#[derive(Debug, Deserialize)]
pub struct AtlasGeneratorData {
    pub object: Option<String>,
    pub target_zone: i32,
    pub zone_height: f32,
    pub atlases: Vec<AtlasData>,
    /// Keys into `MapGenData::rooms`, in the generator's order.
    pub compatible_rooms: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct AtlasData {
    pub name: String,
    pub width: usize,
    pub height: usize,
    /// Hex RGBA rows; row 0 is the bottom row (Unity texture orientation).
    pub rows: Vec<String>,
}

/// `MapGeneration.SpawnableRoom` together with its `RoomIdentifier`.
#[derive(Debug, Deserialize)]
pub struct RoomData {
    pub prefab: String,
    pub name: i32,
    pub shape: i32,
    pub zone: i32,
    pub min_amount: i32,
    pub max_amount: i32,
    pub chance_multiplier: f32,
    pub adjacent_chance_multiplier: f32,
    pub first_chance_multiplier: f32,
    pub special_room: bool,
    pub holiday_variants: Vec<HolidayVariant>,
    /// Networked children in `GetComponentsInChildren<NetworkIdentity>(true)` order.
    pub identities: Vec<IdentityData>,
    /// Room connector spawnpoints in hierarchy (wake-up) order.
    pub connector_spawnpoints: Vec<SpawnpointData>,
    /// `StructureSpawnpoint`s (lockers, generators, workstations...).
    pub structure_spawnpoints: Vec<StructureSpawnpointData>,
    /// `DoorNametagExtension`s of doors inside the room.
    pub door_nametags: Vec<DoorNametagData>,
}

/// `MapGeneration.Distributors.StructureSpawnpoint` inside a room prefab.
#[derive(Clone, Debug, Deserialize)]
pub struct StructureSpawnpointData {
    pub path: String,
    pub active: bool,
    pub local_position: [f32; 3],
    pub local_rotation: [f32; 4],
    /// `StructureType` values this spawnpoint accepts.
    pub compatible: Vec<i32>,
    /// When it names an existing door, the structure is only spawned once that door opens.
    pub trigger_door_name: String,
}

/// `DoorNametagExtension` of a door inside a room prefab.
#[derive(Clone, Debug, Deserialize)]
pub struct DoorNametagData {
    pub path: String,
    pub active: bool,
    pub nametag: String,
}

/// `SpawnablesDistributorSettings` as used by the `StructureDistributor`.
#[derive(Clone, Debug, Deserialize)]
pub struct StructureSettings {
    /// Seconds after generation before structures are placed.
    pub spawner_delay: f32,
    pub unfreeze_delay: f32,
    pub templates: Vec<StructureTemplate>,
}

/// `MapGeneration.Distributors.SpawnableStructure` prefab.
#[derive(Clone, Debug, Deserialize)]
pub struct StructureTemplate {
    pub prefab: String,
    pub script: String,
    pub asset_id: Option<u32>,
    pub structure_type: i32,
    /// `MinMaxProbability`: amount to spawn, read at a random point in [0, 1].
    pub curve: AnimationCurveData,
}

#[derive(Clone, Debug, Deserialize)]
pub struct AnimationCurveData {
    pub keys: Vec<KeyframeData>,
    pub pre_infinity: i32,
    pub post_infinity: i32,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyframeData {
    pub time: f32,
    pub value: f32,
    #[serde(deserialize_with = "float_or_infinity")]
    pub in_slope: f32,
    #[serde(deserialize_with = "float_or_infinity")]
    pub out_slope: f32,
    pub weighted_mode: i32,
    pub in_weight: f32,
    pub out_weight: f32,
}

/// `RoomConnectorSpawnpointBase` (Simple or Advanced) inside a room prefab.
#[derive(Clone, Debug, Deserialize)]
pub struct SpawnpointData {
    pub kind: SpawnpointKind,
    pub path: String,
    /// `activeInHierarchy` within the prefab; inactive spawnpoints never wake up.
    pub active: bool,
    pub local_position: [f32; 3],
    pub local_rotation: [f32; 4],
    pub desired_nametag: String,
    pub connector_priority: i32,
    pub spawn_priority: i32,
    pub fallback_type: u8,
    /// Simple: `RoomConnectorTypes`.
    #[serde(default)]
    pub types: Vec<u8>,
    /// Advanced: `Connectors`.
    #[serde(default)]
    pub connectors: Vec<ChancePair>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SpawnpointKind {
    Simple,
    Advanced,
}

/// `AdvancedRoomConnectorSpawnpoint.ConnectorTypesChancePair`.
#[derive(Clone, Debug, Deserialize)]
pub struct ChancePair {
    pub chance: f32,
    pub types: Vec<u8>,
}

/// An entry of `RoomConnectorDistributorSettings.RegisteredConnectors`.
#[derive(Clone, Debug, Deserialize)]
pub struct ConnectorTemplate {
    pub prefab: String,
    pub script: String,
    pub asset_id: Option<u32>,
    /// The template carries a `DoorVariant` (it receives the spawnpoint's nametag).
    pub is_door: bool,
    #[serde(rename = "type")]
    pub connector_type: u8,
    pub min_instances: i32,
    pub max_instances: i32,
    pub min_percent: f32,
    pub max_percent: f32,
}

/// A `NetworkIdentity` inside a room prefab.
#[derive(Debug, Deserialize)]
pub struct IdentityData {
    /// Hierarchy path from the room root, e.g. `LCZ_ClassDSpawn/NewDoors/Prison BreakableDoor (14)`.
    pub path: String,
    pub object: String,
    /// Position relative to the room root (root rotation/position not applied).
    pub local_position: [f32; 3],
}

#[derive(Debug, Deserialize)]
pub struct HolidayVariant {
    pub holiday: i32,
    pub room: String,
}

/// A float that may be written as `"Infinity"` / `"-Infinity"` (JSON has no infinities).
fn float_or_infinity<'de, D: serde::Deserializer<'de>>(d: D) -> Result<f32, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Repr {
        Number(f32),
        Text(String),
    }
    match Repr::deserialize(d)? {
        Repr::Number(v) => Ok(v),
        Repr::Text(t) if t == "Infinity" => Ok(f32::INFINITY),
        Repr::Text(t) if t == "-Infinity" => Ok(f32::NEG_INFINITY),
        Repr::Text(t) => Err(serde::de::Error::custom(format!("invalid float {t:?}"))),
    }
}
