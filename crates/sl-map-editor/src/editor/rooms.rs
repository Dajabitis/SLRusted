//! The facility's rooms, which map objects are anchored to.

use crate::files::map::Anchor;
use crate::math::Vec3;
use crate::math::transform::Transform;

/// The room of the surface, whose objects keep world coordinates.
pub(super) const OUTSIDE: &str = "Outside";
/// `ExtendedRoomName`'s additions: rooms the game leaves unnamed, told apart by their prefab.
const PREFAB_NAMES: [&str; 9] = [
    "HczCornerDeep",
    "EzCafeteria",
    "EzChef",
    "EzSmallRooms1",
    "EzSmallRooms2",
    "EzStraightColumn",
    "HczIntersectionJunk",
    "HczStraightC",
    "HczStraightPipeRoom",
];

/// A room objects can be anchored to.
#[derive(Clone, Debug)]
pub struct RoomFrame {
    /// `Zone_Shape_Name`, `GetRoomStringId`.
    pub(super) id: String,
    pub(super) frame: Transform,
}

impl RoomFrame {
    pub fn new(
        zone: &str,
        shape: &str,
        name: &str,
        prefab: &str,
        position: Vec3,
        rotation: [f32; 4],
    ) -> Self {
        let name = match name {
            "SzExterior" => OUTSIDE,
            "Unnamed" => {
                let prefab = prefab.replace('_', "");
                PREFAB_NAMES
                    .into_iter()
                    .find(|name| name.eq_ignore_ascii_case(&prefab))
                    .unwrap_or("Unnamed")
            }
            name => name,
        };
        let frame = if name == OUTSIDE {
            Transform::new([0.0; 3], [0.0, 0.0, 0.0, 1.0], [1.0; 3])
        } else {
            Transform::new(position, rotation, [1.0; 3])
        };
        Self {
            id: format!("{zone}_{shape}_{name}"),
            frame,
        }
    }

    pub(super) fn is_outside(&self) -> bool {
        self.id.ends_with("_Outside")
    }
}

/// The world frames an anchor selects.
pub(super) fn frames(anchor: &Anchor, rooms: &[RoomFrame]) -> Vec<Transform> {
    let world = Transform::new([0.0; 3], [0.0, 0.0, 0.0, 1.0], [1.0; 3]);
    let outside = anchor.room.split('_').count() != 3
        || anchor.room.ends_with("_Outside")
        || anchor.room.ends_with("_SzExterior");
    if outside {
        // There is one surface, and a disabled facility has no rooms at all.
        return if anchor.index <= 0 {
            vec![world]
        } else {
            Vec::new()
        };
    }
    rooms
        .iter()
        .filter(|room| room.id.eq_ignore_ascii_case(&anchor.room))
        .enumerate()
        .filter(|(i, _)| anchor.index < 0 || anchor.index as usize == *i)
        .map(|(_, room)| room.frame)
        .collect()
}
