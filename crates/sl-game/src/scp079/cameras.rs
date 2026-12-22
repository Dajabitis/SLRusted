//! Facility cameras and speakers (`Scp079InteractableBase`, `Scp079Camera`, `Scp079Speaker`).
//!
//! Every active camera and speaker inside the generated room prefabs joins one registry at
//! `MapGenerationPhase.ParentRoomRegistration`: `RegisterIds` insertion-sorts the instances by
//! world position (x, then y, then z) and hands out 1-based `SyncId`s. Admin camera toys append
//! after the map's count (`AdminToys::set_camera_map_count`). Nothing here invents positions:
//! the transforms come from the room prefabs of the current seed (`mapgen.json`).

use sl_mapgen::data::{Scp079AxisData, Scp079CameraData};
use sl_mapgen::{Facility, MapGenData};

use crate::geometry::{Vec3, add, rotate};
use crate::roles::role;
use crate::zones::{Rooms, coords};

/// `Scp079CurrentCameraSync.DefaultCameraName`.
const DEFAULT_CAMERA_LABEL: &str = "079 CONT CHAMBER";
/// `MapGeneration.RoomName.Hcz079` (schema.json).
pub const ROOM_HCZ_079: i32 = 18;

/// One camera axis: the constraint range and the current target value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Axis {
    pub min: f32,
    pub max: f32,
    pub value: f32,
}

impl Axis {
    /// `CameraAxisBase.TargetValue` setter: `Clamp(value % 360, min, max)`.
    pub fn set(&mut self, value: f32) {
        self.value = (value % 360.0).clamp(self.min, self.max);
    }

    /// `Value16BitCompression` / `Value8BitCompression` (`Compress`).
    pub fn compress(&self, max_val: f32) -> f32 {
        if self.max == self.min {
            return 0.0;
        }
        (((self.value - self.min) / (self.max - self.min)).clamp(0.0, 1.0) * max_val)
            .round_ties_even()
    }

    /// `Uncompress`: `Lerp(min, max, v / maxVal)`, then the `TargetValue` setter.
    pub fn uncompress(&mut self, v: f32, max_val: f32) {
        let t = v / max_val;
        self.set(self.min + (self.max - self.min) * t);
    }
}

/// `CameraRotationAxis.Awake`: the pivot's local Euler angle normalized into the range.
fn rotation_axis(data: &Scp079AxisData, vertical: bool) -> Axis {
    let euler = crate::geometry::euler_angles(data.pivot_rotation);
    let mut angle = if vertical { euler[0] } else { euler[1] };
    while angle < data.min {
        angle += 360.0;
    }
    while angle > data.max {
        angle -= 360.0;
    }
    Axis {
        min: data.min,
        max: data.max,
        value: angle.clamp(data.min, data.max),
    }
}

/// A facility camera (`Scp079Camera`).
#[derive(Clone, Debug)]
pub struct Camera {
    /// `SyncId` (1-based; 0 is never a camera).
    pub id: u16,
    /// The room prefab instance the camera lives in.
    pub room: usize,
    pub position: Vec3,
    pub label: String,
    pub is_main: bool,
    pub vertical: Axis,
    pub horizontal: Axis,
    pub zoom: Axis,
}

impl Camera {
    /// `Scp079Camera.WriteAxes`.
    pub fn write_axes(&self, w: &mut mirror_proto::NetworkWriter) {
        w.write_u16(self.vertical.compress(65535.0) as u16)
            .write_u16(self.horizontal.compress(65535.0) as u16)
            .write_u8(self.zoom.compress(255.0) as u8);
    }

    /// `Scp079Camera.ApplyAxes`.
    pub fn apply_axes(
        &mut self,
        r: &mut mirror_proto::NetworkReader,
    ) -> Result<(), mirror_proto::ReadError> {
        let v = r.read_u16()?;
        let h = r.read_u16()?;
        let z = r.read_u8()?;
        self.vertical.uncompress(f32::from(v), 65535.0);
        self.horizontal.uncompress(f32::from(h), 65535.0);
        self.zoom.uncompress(f32::from(z), 255.0);
        Ok(())
    }
}

/// A facility speaker (`Scp079Speaker`).
#[derive(Clone, Debug)]
pub struct Speaker {
    pub id: u16,
    pub room: usize,
    pub position: Vec3,
}

/// An admin-spawned camera toy joining the registry (`Scp079CameraToy.OnStartServer`).
#[derive(Clone, Debug)]
pub struct ToyCamera {
    pub id: u16,
    pub position: Vec3,
    pub label: String,
    pub vertical: Axis,
    pub horizontal: Axis,
    pub zoom: Axis,
}

/// The camera registry of one generated map.
#[derive(Clone, Debug, Default)]
pub struct Cameras {
    /// Map cameras, in `SyncId` order (index + 1).
    cameras: Vec<Camera>,
    speakers: Vec<Speaker>,
    toys: Vec<ToyCamera>,
}

/// One instance before the ids are handed out: its position signature decides the order.
struct Instance {
    position: Vec3,
    kind: InstanceKind,
}

enum InstanceKind {
    Camera { room: usize, data: Scp079CameraData },
    Speaker { room: usize },
}

impl Cameras {
    /// `Scp079InteractableBase.RegisterIds` for the generated facility: every active camera and
    /// speaker of every spawned room, insertion-sorted by world position (x, then y, then z,
    /// `Mathf.Approximately` for equality), then numbered from 1.
    pub fn build(data: &MapGenData, facility: &Facility) -> Self {
        let mut instances: Vec<Instance> = Vec::new();
        for (room_index, room) in facility.rooms.iter().enumerate() {
            let template = data.room(&room.room);
            let world = |local: [f32; 3]| add(room.position, rotate(room.rotation, local));
            for camera in &template.scp079_cameras {
                instances.push(Instance {
                    position: world(camera.local_position),
                    kind: InstanceKind::Camera {
                        room: room_index,
                        data: camera.clone(),
                    },
                });
            }
            for speaker in &template.scp079_speakers {
                instances.push(Instance {
                    position: world(speaker.local_position),
                    kind: InstanceKind::Speaker { room: room_index },
                });
            }
        }
        // HandleInstance: insert before the first instance the new one sorts ahead of.
        let mut ordered: Vec<&Instance> = Vec::with_capacity(instances.len());
        for instance in &instances {
            let at = ordered
                .iter()
                .position(|other| sorts_before(instance.position, other.position))
                .unwrap_or(ordered.len());
            ordered.insert(at, instance);
        }
        let mut result = Self::default();
        for (i, instance) in ordered.into_iter().enumerate() {
            let id = i as u16 + 1;
            match &instance.kind {
                InstanceKind::Camera { room, data } => {
                    result.cameras.push(Camera {
                        id,
                        room: *room,
                        position: instance.position,
                        label: data.label.clone(),
                        is_main: data.is_main,
                        vertical: rotation_axis(&data.vertical, true),
                        horizontal: rotation_axis(&data.horizontal, false),
                        // CameraZoomAxis.Awake: TargetValue = 0.
                        zoom: Axis {
                            min: data.zoom.min,
                            max: data.zoom.max,
                            value: 0.0f32.clamp(data.zoom.min, data.zoom.max),
                        },
                    });
                }
                InstanceKind::Speaker { room } => {
                    result.speakers.push(Speaker {
                        id,
                        room: *room,
                        position: instance.position,
                    });
                }
            }
        }
        result
    }

    /// `Scp079InteractableBase.InstancesCount` of the map (the toy ids continue after it).
    pub fn map_count(&self) -> u16 {
        (self.cameras.len() + self.speakers.len()) as u16
    }

    pub fn camera(&self, id: u16) -> Option<&Camera> {
        self.cameras.iter().find(|c| c.id == id)
    }

    pub fn camera_mut(&mut self, id: u16) -> Option<&mut Camera> {
        self.cameras.iter_mut().find(|c| c.id == id)
    }

    pub fn cameras(&self) -> &[Camera] {
        &self.cameras
    }

    /// `Scp079Camera.TryGetClosestCamera(amount, position, predicate, out closest)`:
    /// the closest camera (map or toy) in `room` to `position`. Ties go to
    /// the later candidate (`<=` in vanilla). Toy rooms resolve through
    /// `toy_room` (`RoomUtils.TryGetRoom` of the toy's position).
    pub fn closest_in_room(
        &self,
        room: usize,
        position: Vec3,
        toy_room: impl Fn(Vec3) -> Option<usize>,
    ) -> Option<u16> {
        let mut best: Option<(u16, f32)> = None;
        let consider = |id: u16, at: Vec3, best: &mut Option<(u16, f32)>| {
            let distance = crate::geometry::sqr_distance(at, position);
            if best.is_none_or(|(_, d)| distance <= d) {
                *best = Some((id, distance));
            }
        };
        for camera in &self.cameras {
            if camera.room == room {
                consider(camera.id, camera.position, &mut best);
            }
        }
        for toy in &self.toys {
            if toy_room(toy.position) == Some(room) {
                consider(toy.id, toy.position, &mut best);
            }
        }
        best.map(|(id, _)| id)
    }

    /// `TryGetInteractable<Scp079Camera>` including admin toys.
    pub fn any_camera(&self, id: u16) -> Option<CameraRef<'_>> {
        self.camera(id)
            .map(CameraRef::Map)
            .or_else(|| self.toys.iter().find(|t| t.id == id).map(CameraRef::Toy))
    }

    /// The camera's position whether it is a map camera or a toy.
    pub fn position_of(&self, id: u16) -> Option<Vec3> {
        self.any_camera(id).map(|c| c.position())
    }

    /// The room of a map camera (toys resolve their room through `Rooms::room_at`).
    pub fn room_of(&self, id: u16) -> Option<usize> {
        self.camera(id).map(|c| c.room)
    }

    /// `Scp079CurrentCameraSync.TryGetDefaultCamera`: the "079 CONT CHAMBER" camera of the
    /// Hcz079 room, else the first registered camera.
    pub fn default_camera(&self, rooms: &Rooms) -> Option<u16> {
        self.cameras
            .iter()
            .find(|c| {
                rooms.room_name(c.room) == Some(ROOM_HCZ_079)
                    && c.label.eq_ignore_ascii_case(DEFAULT_CAMERA_LABEL)
            })
            .or_else(|| self.cameras.first())
            .map(|c| c.id)
    }

    /// `Scp079Speaker.TryGetSpeaker`: the nearest speaker in the camera's room.
    pub fn speaker_near(&self, camera: &Camera) -> Option<&Speaker> {
        self.speakers
            .iter()
            .filter(|s| s.room == camera.room)
            .min_by(|a, b| {
                let d = |s: &Speaker| crate::geometry::sqr_distance(s.position, camera.position);
                d(a).total_cmp(&d(b))
            })
    }

    /// `Scp079CameraToy.OnStartServer`: an admin camera joins after the map's ids.
    pub fn add_toy(
        &mut self,
        id: u16,
        position: Vec3,
        label: String,
        vertical: (f32, f32),
        horizontal: (f32, f32),
        zoom: (f32, f32),
    ) {
        self.toys.push(ToyCamera {
            id,
            position,
            label,
            vertical: Axis {
                min: vertical.0,
                max: vertical.1,
                value: 0.0,
            },
            horizontal: Axis {
                min: horizontal.0,
                max: horizontal.1,
                value: 0.0,
            },
            zoom: Axis {
                min: zoom.0,
                max: zoom.1,
                value: 0.0,
            },
        });
    }

    pub fn move_toy(&mut self, id: u16, position: Vec3) {
        if let Some(toy) = self.toys.iter_mut().find(|t| t.id == id) {
            toy.position = position;
        }
    }

    /// `Scp079InteractableBase.OnDestroy` of a destroyed toy.
    pub fn remove_toy(&mut self, id: u16) {
        self.toys.retain(|t| t.id != id);
    }

    /// `Scp079Role.IsInIdleRange`: the camera's grid cell equals the gate's
    /// (`RoomUtils.CompareCoords` with `RoomIdentifier.GridScale` (15, 100, 15)), not a
    /// distance check.
    pub fn same_cell(a: Vec3, b: Vec3) -> bool {
        coords(a) == coords(b)
    }
}

/// A map camera or an admin toy, as the switch and rotation sync see them.
#[derive(Clone, Copy, Debug)]
pub enum CameraRef<'a> {
    Map(&'a Camera),
    Toy(&'a ToyCamera),
}

impl CameraRef<'_> {
    pub fn position(&self) -> Vec3 {
        match self {
            Self::Map(c) => c.position,
            Self::Toy(t) => t.position,
        }
    }

    pub fn label(&self) -> &str {
        match self {
            Self::Map(c) => &c.label,
            Self::Toy(t) => &t.label,
        }
    }
}

/// `CheckPriority`: the first differing coordinate decides; `Mathf.Approximately` treats tiny
/// differences as equal (the game throws on an exact signature collision, which the extracted
/// prefabs never produce).
fn sorts_before(a: Vec3, b: Vec3) -> bool {
    for i in 0..3 {
        if !approximately(a[i], b[i]) {
            return a[i] < b[i];
        }
    }
    false
}

/// `Mathf.Approximately`.
fn approximately(a: f32, b: f32) -> bool {
    (a - b).abs() < (a.abs().max(b.abs()) * 1e-6).max(f32::EPSILON * 8.0)
}

/// The role constant this module serves (kept here so callers do not repeat the number).
pub const ROLE: i8 = role::SCP_079;

#[cfg(test)]
mod tests {
    use super::*;

    fn axis(min: f32, max: f32, value: f32) -> Axis {
        Axis { min, max, value }
    }

    #[test]
    fn axis_compression_round_trips() {
        let mut a = axis(-2.0, 42.0, 20.0);
        let compressed = a.compress(65535.0) as u16;
        a.set(0.0);
        a.uncompress(f32::from(compressed), 65535.0);
        assert!((a.value - 20.0).abs() < 0.001);
        // TargetValue clamps into the range after the modulo.
        a.set(400.0);
        assert_eq!(a.value, 40.0);
        a.set(-400.0);
        assert_eq!(a.value, -2.0);
    }

    #[test]
    fn position_sort_compares_x_then_y_then_z() {
        assert!(sorts_before([0.0, 5.0, 5.0], [1.0, 0.0, 0.0]));
        assert!(sorts_before([1.0, 0.0, 9.0], [1.0, 1.0, 0.0]));
        assert!(sorts_before([1.0, 1.0, 0.0], [1.0, 1.0, 1.0]));
        assert!(!sorts_before([1.0, 1.0, 1.0], [1.0, 1.0, 1.0]));
        // Approximately equal coordinates fall through to the next axis.
        assert!(sorts_before([1.0, 0.0, 0.0], [1.0 + 1e-9, 1.0, 0.0]));
    }
}
