//! `RoomUtils`: which room, and so which `FacilityZone`, a position is in.

use std::collections::HashMap;

use sl_mapgen::{Facility, MapGenData};
use sl_net::ConnectionId;
use sl_physics::PhysicsWorld;

use crate::collision::ELEVATOR_OWNER;
use crate::geometry::{Bounds, Vec3, add, rotate};

/// `MapGeneration.FacilityZone`.
pub mod zone {
    pub const NONE: i32 = 0;
    pub const LIGHT_CONTAINMENT: i32 = 1;
    pub const HEAVY_CONTAINMENT: i32 = 2;
    pub const ENTRANCE: i32 = 3;
    pub const SURFACE: i32 = 4;
    pub const OTHER: i32 = 5;
}

/// `MapGeneration.RoomName` values the game logic names.
pub mod room_name {
    pub const POCKET: i32 = 36;
}

/// `RoomIdentifier.GridScale`.
pub(crate) const GRID_SCALE: Vec3 = [15.0, 100.0, 15.0];
/// `RoomUtils.TryRaycastRoom`: how far up and down room colliders are looked for.
const RAYCAST_DISTANCE: f32 = 15.0;
/// `RoomUtils.RoomDetectionMask`.
pub(crate) const DETECTION_LAYERS: [&str; 3] = ["Default", "InvisibleCollider", "Fence"];

/// `RoomUtils.PositionToCoords` (`Mathf.RoundToInt` rounds halves to even).
pub fn coords(position: Vec3) -> [i32; 3] {
    std::array::from_fn(|i| (position[i] / GRID_SCALE[i]).round_ties_even() as i32)
}

/// `RoomIdentifier.RoomsByCoords`: every room registers the grid cell of its position.
#[derive(Default)]
pub struct Rooms {
    zones: HashMap<[i32; 3], i32>,
    /// The room index registered at each grid cell.
    index: HashMap<[i32; 3], usize>,
    /// (position, zone) of every room by index: what collider owners point to.
    rooms: Vec<(Vec3, i32)>,
    /// The room root's world rotation by index.
    rotations: Vec<[f32; 4]>,
    /// Whether the room prefab carries a `CullableRoom` (per room index).
    cullable: Vec<bool>,
    /// `RoomIdentifier.Name` of every room by index.
    names: Vec<i32>,
    /// `RoomIdentifier.Shape` of every room by index.
    shapes: Vec<i32>,
    /// The spawned prefab key of every room by index (`SpawnedRoom::prefab`).
    prefabs: Vec<String>,
    /// The mapgen room key (`SpawnedRoom::room`): the key of the room's collider prefab.
    room_keys: Vec<String>,
    bounds: Vec<Option<Bounds>>,
    /// First generated nested anchor per name, only for the roomtp command.
    nested_room_tp_anchors: HashMap<i32, Vec3>,
    /// `RoomIdentifier.Name` of every nested prefab child (`AllRoomIdentifiers`
    /// includes them; `ridlist` counts them by name).
    nested_room_names: Vec<i32>,
    /// `CurrentRoomPlayerCache.TryGetLastValid`: the zone of the last room each player was in.
    last_known: HashMap<ConnectionId, i32>,
    last_known_room: HashMap<ConnectionId, usize>,
}

impl Rooms {
    pub fn new(facility: &Facility) -> Self {
        // `RoomIdentifier.RegisterCoords`: not-aligned rooms never register;
        // aligned rooms register their origin cell plus every additional
        // preculling point's cell (later registrations overwrite earlier).
        let mut index: HashMap<[i32; 3], usize> = HashMap::new();
        for (i, r) in facility.rooms.iter().enumerate() {
            if r.not_aligned_with_grid {
                continue;
            }
            index.insert(coords(r.position), i);
            for p in &r.additional_preculling_points {
                index.insert(coords(add(r.position, rotate(r.rotation, *p))), i);
            }
        }
        Self {
            zones: facility
                .rooms
                .iter()
                .map(|r| (coords(r.position), r.zone))
                .collect(),
            index,
            rooms: facility
                .rooms
                .iter()
                .map(|r| (r.position, r.zone))
                .collect(),
            rotations: facility.rooms.iter().map(|r| r.rotation).collect(),
            cullable: facility.rooms.iter().map(|r| r.cullable).collect(),
            names: facility.rooms.iter().map(|r| r.name).collect(),
            shapes: facility.rooms.iter().map(|r| r.shape).collect(),
            prefabs: facility.rooms.iter().map(|r| r.prefab.clone()).collect(),
            room_keys: facility.rooms.iter().map(|r| r.room.clone()).collect(),
            bounds: facility
                .rooms
                .iter()
                .map(|r| r.world_bounds.map(|[min, max]| Bounds { min, max }))
                .collect(),
            nested_room_tp_anchors: HashMap::new(),
            nested_room_names: Vec::new(),
            last_known: HashMap::new(),
            last_known_room: HashMap::new(),
        }
    }

    /// Capture expanded child anchors without inserting them into physical room indices,
    /// grid/zone ownership, or network prefab spawn lists.
    pub fn with_nested_room_tp_anchors(mut self, facility: &Facility, mapgen: &MapGenData) -> Self {
        self.nested_room_tp_anchors.clear();
        self.nested_room_names.clear();
        for room in facility.room_identifiers(mapgen) {
            if room.nested && room.name != 0 {
                self.nested_room_names.push(room.name);
                self.nested_room_tp_anchors
                    .entry(room.name)
                    .or_insert(room.position);
            }
        }
        self
    }

    pub(crate) fn nested_room_tp_anchor(&self, name: i32) -> Option<Vec3> {
        self.nested_room_tp_anchors.get(&name).copied()
    }

    /// `RoomIdentifier.Name` of every active nested prefab child, in generation
    /// order.  PB2 `RoomIdentifier.Awake` adds these to `AllRoomIdentifiers`, so
    /// `RidListCommand` counts them like the physical rooms.
    pub fn nested_room_names(&self) -> impl Iterator<Item = i32> + '_ {
        self.nested_room_names.iter().copied()
    }

    /// `RoomIdentifier.Name` of the room at `index`.
    pub fn room_name(&self, index: usize) -> Option<i32> {
        self.names.get(index).copied()
    }

    /// The number of registered rooms.
    pub fn count(&self) -> usize {
        self.rooms.len()
    }

    /// Every room whose `RoomIdentifier.Name` is `name`.
    pub fn rooms_named(&self, name: i32) -> Vec<usize> {
        self.names
            .iter()
            .enumerate()
            .filter(|(_, n)| **n == name)
            .map(|(i, _)| i)
            .collect()
    }

    /// `RoomIdentifier.transform.position` of the room at `index`.
    pub fn room_position(&self, index: usize) -> Option<Vec3> {
        self.rooms.get(index).map(|r| r.0)
    }

    /// The number of generated rooms.
    pub fn room_count(&self) -> usize {
        self.rooms.len()
    }

    /// Whether room `index` carries a `CullableRoom` (`RoomLink.Valid` needs
    /// one on each linked room).
    pub fn room_cullable(&self, index: usize) -> bool {
        self.cullable.get(index).copied().unwrap_or(false)
    }

    /// `RoomIdentifier.Shape` of a room.
    pub fn room_shape(&self, index: usize) -> Option<i32> {
        self.shapes.get(index).copied()
    }

    /// The room root's world rotation (`Scp3114InitialRagdollSpawner` transforms its local
    /// spawn poses by `foundRoom.transform`).
    pub fn room_rotation(&self, index: usize) -> Option<[f32; 4]> {
        self.rotations.get(index).copied()
    }

    /// The spawned prefab key of the room (`SpawnedRoom::prefab`), for the holiday spawnpoints
    /// `data/world/seasonal.json` keyed by prefab name.
    pub fn room_prefab(&self, index: usize) -> Option<&str> {
        self.prefabs.get(index).map(String::as_str)
    }

    /// The mapgen room key (`SpawnedRoom::room`) of the room at `index`.
    pub fn room_key(&self, index: usize) -> Option<&str> {
        self.room_keys.get(index).map(String::as_str)
    }

    /// Every room's index and world position.
    pub fn all_positions(&self) -> impl Iterator<Item = (usize, Vec3)> + '_ {
        self.rooms.iter().enumerate().map(|(i, (p, _))| (i, *p))
    }

    /// The index of the room whose origin is closest to `position`.
    pub fn nearest_room(&self, position: Vec3) -> Option<usize> {
        self.closest_index(position)
    }

    pub(crate) fn has_renderer_bounds(&self) -> bool {
        self.bounds.iter().any(Option::is_some)
    }

    pub(crate) fn renderer_bounds(&self, index: usize) -> Option<Bounds> {
        self.bounds.get(index).copied().flatten()
    }

    pub(crate) fn grid_room(&self, coords: [i32; 3]) -> Option<usize> {
        self.index.get(&coords).copied()
    }

    /// `RoomUtils.TryGetRoom`: the room index at a position.
    pub fn room_at(&self, position: Vec3, physics: Option<&PhysicsWorld>) -> Option<usize> {
        if let Some(index) = self.grid_room(coords(position)) {
            return Some(index);
        }
        let physics = physics?;
        let mask = physics.layers().mask(&DETECTION_LAYERS);
        for dir in [[0.0, 1.0, 0.0], [0.0, -1.0, 0.0]] {
            let Some(hit) = physics.raycast(position, dir, RAYCAST_DISTANCE, mask) else {
                continue;
            };
            match hit.owner {
                0 => {}
                ELEVATOR_OWNER => {
                    if let Some(index) = self.closest_index(hit.point) {
                        return Some(index);
                    }
                }
                owner => {
                    return self
                        .rooms
                        .get(owner as usize - 1)
                        .map(|_| owner as usize - 1);
                }
            }
        }
        None
    }

    /// `RoomIdentifier.MainCoords` of the room at `position`, or of the nearest room
    /// (`Scp079CameraToy.SetRoom`'s fallback). `[0, 0, 0]` when there are no rooms.
    pub fn main_coords(&self, position: Vec3, physics: Option<&PhysicsWorld>) -> [i8; 3] {
        self.room_at(position, physics)
            .or_else(|| self.closest_index(position))
            .and_then(|i| self.rooms.get(i))
            .map_or([0; 3], |r| coords(r.0).map(|v| v as i8))
    }

    /// The `FacilityZone` of the room at `index` (what collider owners and
    /// `FacilityObjects::blackout_zone` point to).
    pub fn room_zone(&self, index: usize) -> i32 {
        self.rooms.get(index).map_or(zone::NONE, |r| r.1)
    }

    /// `Vector3.GetZone` (`TryGetRoom`): the zone of the room registered at the position's
    /// cell, else of the room whose collider is within 15 m above, else below (multi-cell rooms,
    /// shafts, connectors). A chamber's collider gives the room closest to the hit.
    pub fn zone_at(&self, position: Vec3, physics: Option<&PhysicsWorld>) -> i32 {
        if let Some(z) = self.grid_zone(position) {
            return z;
        }
        let Some(physics) = physics else {
            return zone::NONE;
        };
        let mask = physics.layers().mask(&DETECTION_LAYERS);
        for dir in [[0.0, 1.0, 0.0], [0.0, -1.0, 0.0]] {
            let Some(hit) = physics.raycast(position, dir, RAYCAST_DISTANCE, mask) else {
                continue;
            };
            if let Some(z) = self.zone_from_hit(&hit) {
                return z;
            }
        }
        zone::NONE
    }

    /// `RoomIdentifier.RoomsByCoords` lookup without the collider fallback. `None` means the
    /// position is outside every registered grid cell and `zone_at` would raycast for it.
    pub(crate) fn grid_zone(&self, position: Vec3) -> Option<i32> {
        self.zones.get(&coords(position)).copied()
    }

    /// The zone a `TryRaycastRoom` hit identifies, or `None` for an unowned collider.
    pub(crate) fn zone_from_hit(&self, hit: &sl_physics::Hit) -> Option<i32> {
        match hit.owner {
            0 => None,
            ELEVATOR_OWNER => self.closest(hit.point),
            owner => self.rooms.get(owner as usize - 1).map(|room| room.1),
        }
    }

    /// The raycast filter `TryRaycastRoom` uses. The visibility preparation tags its batched
    /// queries with the same filter so their results match `zone_at`.
    pub(crate) fn detection_mask(physics: &PhysicsWorld) -> sl_physics::Filter {
        physics.layers().mask(&DETECTION_LAYERS).into()
    }

    /// `TryRaycastRoom`'s vertical probe distance.
    pub(crate) const RAY_DISTANCE: f32 = RAYCAST_DISTANCE;

    fn closest_index(&self, position: Vec3) -> Option<usize> {
        self.rooms
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| {
                let d = |p: &Vec3| (0..3).map(|i| (p[i] - position[i]).powi(2)).sum::<f32>();
                d(&a.0).total_cmp(&d(&b.0))
            })
            .map(|(i, _)| i)
    }

    fn closest(&self, position: Vec3) -> Option<i32> {
        self.rooms
            .iter()
            .map(|(p, z)| {
                (
                    (0..3).map(|i| (p[i] - position[i]).powi(2)).sum::<f32>(),
                    *z,
                )
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, z)| z)
    }

    /// `CurrentRoomPlayerCache` update: a player's current zone, remembered while it is valid.
    pub fn track(
        &mut self,
        conn: ConnectionId,
        position: Vec3,
        physics: Option<&PhysicsWorld>,
    ) -> i32 {
        let room = self.room_at(position, physics);
        if let Some(room) = room {
            self.last_known_room.insert(conn, room);
        }
        let zone = room.map_or_else(|| self.zone_at(position, physics), |i| self.room_zone(i));
        if zone != zone::NONE {
            self.last_known.insert(conn, zone);
        }
        zone
    }

    /// `GetLastKnownZone`.
    pub fn last_known_zone(&self, conn: ConnectionId) -> i32 {
        self.last_known.get(&conn).copied().unwrap_or(zone::NONE)
    }

    pub(crate) fn last_known_room(&self, conn: ConnectionId) -> Option<usize> {
        self.last_known_room.get(&conn).copied()
    }

    pub fn forget(&mut self, conn: ConnectionId) {
        self.last_known.remove(&conn);
        self.last_known_room.remove(&conn);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_cells_round_halves_to_even() {
        assert_eq!(coords([7.4, 0.0, -7.4]), [0, 0, 0]);
        assert_eq!(coords([7.5, 49.0, 22.5]), [0, 0, 2]);
        assert_eq!(coords([30.0, -1000.0, -15.0]), [2, -10, -1]);
    }

    #[test]
    fn room_indices_and_names() {
        let mut rooms = Rooms::default();
        rooms.rooms.push(([0.0; 3], zone::LIGHT_CONTAINMENT));
        rooms.rooms.push(([15.0; 3], zone::HEAVY_CONTAINMENT));
        rooms.names = vec![0, 7];
        rooms.index.insert(coords([0.0; 3]), 0);
        assert_eq!(rooms.room_at([0.0; 3], None), Some(0));
        assert_eq!(rooms.room_at([15.0; 3], None), None);
        assert_eq!(rooms.rooms_named(7), vec![1]);
        assert_eq!(rooms.room_name(1), Some(7));
        assert_eq!(rooms.room_position(1), Some([15.0; 3]));
        assert_eq!(rooms.room_zone(1), zone::HEAVY_CONTAINMENT);
        assert_eq!(rooms.room_zone(2), zone::NONE);
    }

    #[test]
    fn nested_room_identifiers_are_recorded_for_ridlist() {
        use sl_mapgen::SpawnedRoom;

        let data: MapGenData = serde_json::from_value(serde_json::json!({
            "pair_definitions": [],
            "generators": [],
            "rooms": {
                "test_room": {
                    "prefab": "test_room",
                    "name": 46,
                    "shape": 0,
                    "zone": 0,
                    "min_amount": 0,
                    "max_amount": 0,
                    "chance_multiplier": 1.0,
                    "adjacent_chance_multiplier": 1.0,
                    "first_chance_multiplier": 1.0,
                    "special_room": false,
                    "holiday_variants": [],
                    "identities": [],
                    "connector_spawnpoints": [],
                    "structure_spawnpoints": [],
                    "door_nametags": [],
                    "item_spawnpoints": [],
                    "lockers": [],
                    "hazard_spawnpoints": [],
                    "nested_rooms": [
                        {"prefab": "nested_a", "name": 47, "zone": 0, "shape": 0,
                         "local_position": [0.0, 0.0, 0.0], "local_rotation": [0.0, 0.0, 0.0, 1.0]},
                        {"prefab": "nested_b", "name": 47, "zone": 0, "shape": 0,
                         "local_position": [15.0, 0.0, 0.0], "local_rotation": [0.0, 0.0, 0.0, 1.0]},
                        {"prefab": "nested_c", "name": 48, "zone": 0, "shape": 0,
                         "local_position": [30.0, 0.0, 0.0], "local_rotation": [0.0, 0.0, 0.0, 1.0]}
                    ]
                }
            },
            "connectors": [],
            "structures": {"spawner_delay": 0.0, "unfreeze_delay": 0.0, "templates": []},
            "item_scenarios": {}
        }))
        .unwrap();
        let facility = Facility {
            rooms: vec![SpawnedRoom {
                room: "test_room".into(),
                prefab: "test_room".into(),
                name: 46,
                shape: 0,
                zone: 0,
                position: [0.0; 3],
                rotation: [0.0, 0.0, 0.0, 1.0],
                world_bounds: None,
                cullable: false,
                not_aligned_with_grid: false,
                additional_preculling_points: Vec::new(),
                duplicate_id: 0,
                coords: None,
                identities: Vec::new(),
            }],
            ..Default::default()
        };

        let rooms = Rooms::new(&facility).with_nested_room_tp_anchors(&facility, &data);
        // PB2 `RoomIdentifier.Awake` registers active nested prefab children in
        // `AllRoomIdentifiers`; `RidListCommand` counts them by name.  The
        // physical room count itself stays unchanged.
        assert_eq!(rooms.room_count(), 1);
        assert_eq!(rooms.nested_room_names().collect::<Vec<_>>(), vec![47, 47, 48]);
    }

    #[test]
    fn last_known_zone_survives_unknown_cells() {
        let mut rooms = Rooms::default();
        rooms.zones.insert([0, 0, 0], zone::LIGHT_CONTAINMENT);
        assert_eq!(
            rooms.track(1, [1.0, 1.0, 1.0], None),
            zone::LIGHT_CONTAINMENT
        );
        assert_eq!(rooms.track(1, [500.0, 1.0, 1.0], None), zone::NONE);
        assert_eq!(rooms.last_known_zone(1), zone::LIGHT_CONTAINMENT);
        rooms.forget(1);
        assert_eq!(rooms.last_known_zone(1), zone::NONE);
    }
}
