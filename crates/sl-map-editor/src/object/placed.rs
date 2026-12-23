//! What the editor asks the game to place.

/// What to place, with the SyncVars the toy starts with.
#[derive(Clone, Debug, PartialEq)]
pub enum PlacedKind {
    Primitive {
        /// `PrimitiveType` (Unity's enum value).
        shape: i32,
        /// Components above 1 are allowed: the client renders them as glow.
        color: [f32; 4],
        flags: u8,
    },
    /// `PlayerBlockerObject`: an invisible primitive that stops every player but those of `roles`.
    Blocker {
        shape: i32,
        items_allowed: bool,
        bullets_allowed: bool,
        /// `RoleTypeId` names or numbers.
        roles: Vec<String>,
    },
    Light {
        color: [f32; 4],
        intensity: f32,
        range: f32,
        /// `LightShadows`, `LightType` and `LightShape` (Unity's enum values).
        shadow_type: i32,
        shadow_strength: f32,
        light_type: i32,
        shape: i32,
        spot_angle: f32,
        inner_spot_angle: f32,
    },
    Text {
        format: String,
        display_size: [f32; 2],
    },
    Interactable {
        /// `InvisibleInteractableToy.ColliderShape`.
        shape: i32,
        duration: f32,
        locked: bool,
    },
    /// The toy's `scale` is `WaypointToy.BoundsSize`.
    Waypoint {
        priority: f32,
        visualize: bool,
    },
    Capybara {
        collisions: bool,
    },
    /// A camera SCP-079 can switch to.
    Camera {
        /// ProjectMER's `CameraType`, 0 to 4.
        variant: i32,
        label: String,
    },
    SportTarget,
    DboyTarget,
    BinaryTarget,
}
