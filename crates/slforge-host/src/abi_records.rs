// Copied ABI values only. A carried serial is paired with its insertion generation.
// Private visuals use a round-local monotonic net ID, independent of the object epoch.
game_records! {
    PlayerStateV1 {
        pub role_id: i32,
        pub team_id: i32,
        pub alive: i32,
        pub position: [f32; 3],
        pub yaw: f32,
        pub has_health: i32,
        pub health: f32,
        pub max_health: f32,
        pub current_serial: u32,
        pub incarnation: u64,
    }
    InventoryEntryV1 {
        pub serial: u32,
        pub item_type: i32,
        pub generation: u64,
    }
    AmmoEntryV1 {
        pub item_type: i32,
        pub amount: u32,
    }
    FirearmStateV1 {
        pub item_type: i32,
        pub magazine: i32,
        pub chambered: i32,
        pub cocked: i32,
        pub busy: i32,
        pub equipped: i32,
        pub personal: i32,
        pub attachment_code: u32,
    }
    PickupStateV1 {
        pub handle: Handle,
        pub item_type: i32,
        pub serial: u32,
        pub position: [f32; 3],
        pub rotation: [f32; 4],
        pub locked: i32,
        pub saved_ammo: i32,
    }
    RoomStateV1 {
        pub world_id: u64,
        pub index: u32,
        pub name: i32,
        pub zone: i32,
        pub has_light: i32,
        pub position: [f32; 3],
        pub reserved: u32,
    }
    DoorStateV1 {
        pub handle: Handle,
        pub component: u32,
        pub room: i32,
        pub open: i32,
        pub locks: u32,
        pub card_required: i32,
        pub damageable: i32,
        pub position: [f32; 3],
    }
    RoundStateV1 {
        pub started: i32,
        pub summary_active: i32,
        pub locked: i32,
        pub has_length: i32,
        pub length: f64,
    }
    WaveStateV1 {
        pub wave: i32,
        pub tokens: i32,
        pub influence: f32,
        pub threshold: f32,
        pub time_left: f32,
        pub paused: i32,
    }
    ToyStateV1 {
        pub handle: Handle,
        pub position: [f32; 3],
        pub rotation: [f32; 4],
        pub scale: [f32; 3],
    }
    WarheadStateV1 {
        pub enabled: i32,
        pub in_progress: i32,
        pub detonated: i32,
        pub deadman_started: i32,
        pub remaining: f64,
        pub locked: i32,
    }
    CombatStatsV1 {
        pub health: f32,
        pub max_health: f32,
        pub hume_shield: f32,
        pub artificial_health: f32,
    }
    PoseV1 {
        pub position: [f32; 3],
        pub rotation: [f32; 4],
        pub scale: [f32; 3],
    }
    PrimitiveV1 {
        pub pose: PoseV1,
        pub color: [f32; 4],
        pub shape: i32,
        pub flags: u32,
    }
    PrivateVisualV1 {
        pub world_id: u64,
        pub net_id: u32,
        pub recipient_net_id: u32,
    }
    RaycastHitV1 {
        pub position: [f32; 3],
        pub normal: [f32; 3],
        pub distance: f32,
        pub hit: i32,
        pub layer: i32,
        pub group: u32,
    }
    HitboxStateV1 {
        pub kind: i32,
        pub index: i32,
        pub center: [f32; 3],
        pub size: [f32; 3],
    }
    CenterOfMassV1 {
        pub position: [f32; 3],
        pub yaw: f32,
    }
    PlayerHitV1 {
        pub handle: Handle,
        pub kind: i32,
        pub index: i32,
        pub distance: f32,
        pub position: [f32; 3],
        pub hit: i32,
    }
}
