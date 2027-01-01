//! Built-in map editor, a port of the ProjectMER (MapEditorReborn) plugin: schematics and maps
//! in its file formats, placed from Remote Admin with `mp`.
//!
//! Objects are spawned flattened: every toy gets its world pose and no parent, so a schematic
//! costs exactly its visible blocks. Only a primitive that its parents shear keeps them, as no
//! rotation and scale of its own give that shape. Spawning is spread over ticks. The state belongs to the
//! round's `Session`: like ProjectMER, a new round starts with no maps, and `config.yml` can
//! load some again.
//!
//! - `editor`: the maps in use, editing, the tool gun and what is in the world.
//! - `files`: ProjectMER's map and schematic files, and imported models.
//! - `object`: what the editor asks the game to place.
//! - `math`: Unity's vectors and transform hierarchy.

mod editor;
mod files;
mod math;
mod object;

pub use editor::edit::{Look, Part as TransformPart, Surface};
pub use editor::gameplay::Teleported;
pub use editor::live::{Change, Pose, Spawned, Work};
pub use editor::rooms::RoomFrame;
pub use editor::scene::DoorChange;
pub use editor::scene::culling::View;
pub use editor::tool_gun::{Hud, Mode, SCHEMATIC_SETTING, Setting, settings};
pub use editor::{MapEditor, Round, UNTITLED, User};
pub use files::map::CREATABLE;
pub use files::values::{LOCKER_TYPES, PREFAB_TYPES, parse_html_color};
pub use math::transform::Transform;
pub use object::placed::PlacedKind;
pub use object::{
    Catalog, Content, DoorSpec, GeneratorSpec, LockerChamber, LockerLoot, LockerSpec, Placement,
    TeslaSpec,
};
