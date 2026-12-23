// Derived from wire.json; edit the contract, not this file.
use core::ffi::c_void;

pub(crate) const MAJOR: u32 = 1;

pub(crate) const SEALED_EMPTY_ROSTER_PROOF: i32 = 0x53454D50;

#[repr(i32)]
pub(crate) enum DecisionStatus {
    Ok = 0,
    InvalidInput = 1,
    HostError = 2,
}

#[repr(i32)]
pub(crate) enum InterestStatus {
    Ok = 0,
    UnknownOwner = 1,
    InvalidArgument = 3,
}

#[repr(i32)]
pub(crate) enum NotificationStatus {
    Ok = 0,
    InvalidInput = 1,
    HostError = 2,
}

#[repr(i32)]
pub(crate) enum ReadStatus {
    Ok = 0,
    ContextRejected = 1,
    Unavailable = 2,
    InvalidArgument = 3,
    BufferTooSmall = 4,
    HostError = 5,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct AdminToyInteractedPostV1 {
    pub(crate) actor: PlayerIdentityV1,
    pub(crate) toy_net_id: u32,
    pub(crate) collider_id: i32,
    pub(crate) permitted: i32,
    pub(crate) destroyed: i32,
}
const _: () = {
    assert!(core::mem::size_of::<AdminToyInteractedPostV1>() == 40);
    assert!(core::mem::align_of::<AdminToyInteractedPostV1>() == 8);
    assert!(core::mem::offset_of!(AdminToyInteractedPostV1, actor) == 0);
    assert!(core::mem::offset_of!(AdminToyInteractedPostV1, toy_net_id) == 24);
    assert!(core::mem::offset_of!(AdminToyInteractedPostV1, collider_id) == 28);
    assert!(core::mem::offset_of!(AdminToyInteractedPostV1, permitted) == 32);
    assert!(core::mem::offset_of!(AdminToyInteractedPostV1, destroyed) == 36);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct AfterDamagePostV1 {
    pub(crate) damage_id: u64,
    pub(crate) victim_incarnation: u64,
    pub(crate) attacker_incarnation: u64,
    pub(crate) victim: i32,
    pub(crate) victim_net_id: u32,
    pub(crate) victim_player_id: i32,
    pub(crate) attacker: i32,
    pub(crate) attacker_net_id: u32,
    pub(crate) attacker_player_id: i32,
    pub(crate) has_attacker: i32,
    pub(crate) kind_tag: i32,
    pub(crate) translation: i32,
    pub(crate) killed: i32,
    pub(crate) reserved: i32,
    pub(crate) original_amount: f64,
    pub(crate) applied_amount: f64,
    pub(crate) victim_revision: u64,
}
const _: () = {
    assert!(core::mem::size_of::<AfterDamagePostV1>() == 96);
    assert!(core::mem::align_of::<AfterDamagePostV1>() == 8);
    assert!(core::mem::offset_of!(AfterDamagePostV1, damage_id) == 0);
    assert!(core::mem::offset_of!(AfterDamagePostV1, victim_incarnation) == 8);
    assert!(core::mem::offset_of!(AfterDamagePostV1, attacker_incarnation) == 16);
    assert!(core::mem::offset_of!(AfterDamagePostV1, victim) == 24);
    assert!(core::mem::offset_of!(AfterDamagePostV1, victim_net_id) == 28);
    assert!(core::mem::offset_of!(AfterDamagePostV1, victim_player_id) == 32);
    assert!(core::mem::offset_of!(AfterDamagePostV1, attacker) == 36);
    assert!(core::mem::offset_of!(AfterDamagePostV1, attacker_net_id) == 40);
    assert!(core::mem::offset_of!(AfterDamagePostV1, attacker_player_id) == 44);
    assert!(core::mem::offset_of!(AfterDamagePostV1, has_attacker) == 48);
    assert!(core::mem::offset_of!(AfterDamagePostV1, kind_tag) == 52);
    assert!(core::mem::offset_of!(AfterDamagePostV1, translation) == 56);
    assert!(core::mem::offset_of!(AfterDamagePostV1, killed) == 60);
    assert!(core::mem::offset_of!(AfterDamagePostV1, reserved) == 64);
    assert!(core::mem::offset_of!(AfterDamagePostV1, original_amount) == 72);
    assert!(core::mem::offset_of!(AfterDamagePostV1, applied_amount) == 80);
    assert!(core::mem::offset_of!(AfterDamagePostV1, victim_revision) == 88);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct AttachmentChangedPostV1 {
    pub(crate) connection_id: i32,
    pub(crate) net_id: u32,
    pub(crate) player_id: i32,
    pub(crate) reserved: u32,
    pub(crate) incarnation: u64,
    pub(crate) serial: u32,
    pub(crate) item_type: i32,
    pub(crate) old_code: u32,
    pub(crate) new_code: u32,
}
const _: () = {
    assert!(core::mem::size_of::<AttachmentChangedPostV1>() == 40);
    assert!(core::mem::align_of::<AttachmentChangedPostV1>() == 8);
    assert!(core::mem::offset_of!(AttachmentChangedPostV1, connection_id) == 0);
    assert!(core::mem::offset_of!(AttachmentChangedPostV1, net_id) == 4);
    assert!(core::mem::offset_of!(AttachmentChangedPostV1, player_id) == 8);
    assert!(core::mem::offset_of!(AttachmentChangedPostV1, reserved) == 12);
    assert!(core::mem::offset_of!(AttachmentChangedPostV1, incarnation) == 16);
    assert!(core::mem::offset_of!(AttachmentChangedPostV1, serial) == 24);
    assert!(core::mem::offset_of!(AttachmentChangedPostV1, item_type) == 28);
    assert!(core::mem::offset_of!(AttachmentChangedPostV1, old_code) == 32);
    assert!(core::mem::offset_of!(AttachmentChangedPostV1, new_code) == 36);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct AudioLogPlaybackStartedPostV1 {
    pub(crate) audio_log_net_id: u32,
}
const _: () = {
    assert!(core::mem::size_of::<AudioLogPlaybackStartedPostV1>() == 4);
    assert!(core::mem::align_of::<AudioLogPlaybackStartedPostV1>() == 4);
    assert!(core::mem::offset_of!(AudioLogPlaybackStartedPostV1, audio_log_net_id) == 0);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct BeforeDamageInput {
    pub(crate) victim_incarnation: u64,
    pub(crate) attacker_incarnation: u64,
    pub(crate) victim: i32,
    pub(crate) victim_net_id: u32,
    pub(crate) victim_player_id: i32,
    pub(crate) attacker: i32,
    pub(crate) attacker_net_id: u32,
    pub(crate) attacker_player_id: i32,
    pub(crate) has_attacker: i32,
    pub(crate) kind_tag: i32,
    pub(crate) translation: i32,
    pub(crate) victim_role: i32,
    pub(crate) victim_is_scp: i32,
    pub(crate) victim_god_mode: i32,
}
const _: () = {
    assert!(core::mem::size_of::<BeforeDamageInput>() == 64);
    assert!(core::mem::align_of::<BeforeDamageInput>() == 8);
    assert!(core::mem::offset_of!(BeforeDamageInput, victim_incarnation) == 0);
    assert!(core::mem::offset_of!(BeforeDamageInput, attacker_incarnation) == 8);
    assert!(core::mem::offset_of!(BeforeDamageInput, victim) == 16);
    assert!(core::mem::offset_of!(BeforeDamageInput, victim_net_id) == 20);
    assert!(core::mem::offset_of!(BeforeDamageInput, victim_player_id) == 24);
    assert!(core::mem::offset_of!(BeforeDamageInput, attacker) == 28);
    assert!(core::mem::offset_of!(BeforeDamageInput, attacker_net_id) == 32);
    assert!(core::mem::offset_of!(BeforeDamageInput, attacker_player_id) == 36);
    assert!(core::mem::offset_of!(BeforeDamageInput, has_attacker) == 40);
    assert!(core::mem::offset_of!(BeforeDamageInput, kind_tag) == 44);
    assert!(core::mem::offset_of!(BeforeDamageInput, translation) == 48);
    assert!(core::mem::offset_of!(BeforeDamageInput, victim_role) == 52);
    assert!(core::mem::offset_of!(BeforeDamageInput, victim_is_scp) == 56);
    assert!(core::mem::offset_of!(BeforeDamageInput, victim_god_mode) == 60);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct BeforeDamageInputV2 {
    pub(crate) victim_incarnation: u64,
    pub(crate) attacker_incarnation: u64,
    pub(crate) victim: i32,
    pub(crate) victim_net_id: u32,
    pub(crate) victim_player_id: i32,
    pub(crate) attacker: i32,
    pub(crate) attacker_net_id: u32,
    pub(crate) attacker_player_id: i32,
    pub(crate) has_attacker: i32,
    pub(crate) kind_tag: i32,
    pub(crate) translation: i32,
    pub(crate) victim_role: i32,
    pub(crate) victim_is_scp: i32,
    pub(crate) victim_god_mode: i32,
    pub(crate) damage_id: u64,
}
const _: () = {
    assert!(core::mem::size_of::<BeforeDamageInputV2>() == 72);
    assert!(core::mem::align_of::<BeforeDamageInputV2>() == 8);
    assert!(core::mem::offset_of!(BeforeDamageInputV2, victim_incarnation) == 0);
    assert!(core::mem::offset_of!(BeforeDamageInputV2, attacker_incarnation) == 8);
    assert!(core::mem::offset_of!(BeforeDamageInputV2, victim) == 16);
    assert!(core::mem::offset_of!(BeforeDamageInputV2, victim_net_id) == 20);
    assert!(core::mem::offset_of!(BeforeDamageInputV2, victim_player_id) == 24);
    assert!(core::mem::offset_of!(BeforeDamageInputV2, attacker) == 28);
    assert!(core::mem::offset_of!(BeforeDamageInputV2, attacker_net_id) == 32);
    assert!(core::mem::offset_of!(BeforeDamageInputV2, attacker_player_id) == 36);
    assert!(core::mem::offset_of!(BeforeDamageInputV2, has_attacker) == 40);
    assert!(core::mem::offset_of!(BeforeDamageInputV2, kind_tag) == 44);
    assert!(core::mem::offset_of!(BeforeDamageInputV2, translation) == 48);
    assert!(core::mem::offset_of!(BeforeDamageInputV2, victim_role) == 52);
    assert!(core::mem::offset_of!(BeforeDamageInputV2, victim_is_scp) == 56);
    assert!(core::mem::offset_of!(BeforeDamageInputV2, victim_god_mode) == 60);
    assert!(core::mem::offset_of!(BeforeDamageInputV2, damage_id) == 64);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct BeforeDamageProposal {
    pub(crate) damage: f64,
    pub(crate) cancelled: i32,
}
const _: () = {
    assert!(core::mem::size_of::<BeforeDamageProposal>() == 16);
    assert!(core::mem::align_of::<BeforeDamageProposal>() == 8);
    assert!(core::mem::offset_of!(BeforeDamageProposal, damage) == 0);
    assert!(core::mem::offset_of!(BeforeDamageProposal, cancelled) == 8);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct BeforeRoleChangeProposal {
    pub(crate) new_role: i32,
    pub(crate) spawn_flags: u32,
    pub(crate) cancelled: i32,
}
const _: () = {
    assert!(core::mem::size_of::<BeforeRoleChangeProposal>() == 12);
    assert!(core::mem::align_of::<BeforeRoleChangeProposal>() == 4);
    assert!(core::mem::offset_of!(BeforeRoleChangeProposal, new_role) == 0);
    assert!(core::mem::offset_of!(BeforeRoleChangeProposal, spawn_flags) == 4);
    assert!(core::mem::offset_of!(BeforeRoleChangeProposal, cancelled) == 8);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct CassieAnnouncementQueuedPostV1 {
    pub(crate) content_bytes: u32,
    pub(crate) background: i32,
    pub(crate) subtitles_mode: i32,
    pub(crate) priority: f32,
}
const _: () = {
    assert!(core::mem::size_of::<CassieAnnouncementQueuedPostV1>() == 16);
    assert!(core::mem::align_of::<CassieAnnouncementQueuedPostV1>() == 4);
    assert!(core::mem::offset_of!(CassieAnnouncementQueuedPostV1, content_bytes) == 0);
    assert!(core::mem::offset_of!(CassieAnnouncementQueuedPostV1, background) == 4);
    assert!(core::mem::offset_of!(CassieAnnouncementQueuedPostV1, subtitles_mode) == 8);
    assert!(core::mem::offset_of!(CassieAnnouncementQueuedPostV1, priority) == 12);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct CommandSenderRow {
    pub(crate) handle: EntityHandle,
    pub(crate) net_id: u32,
    pub(crate) player_id: i32,
    pub(crate) incarnation: u64,
}
const _: () = {
    assert!(core::mem::size_of::<CommandSenderRow>() == 24);
    assert!(core::mem::align_of::<CommandSenderRow>() == 8);
    assert!(core::mem::offset_of!(CommandSenderRow, handle) == 0);
    assert!(core::mem::offset_of!(CommandSenderRow, net_id) == 8);
    assert!(core::mem::offset_of!(CommandSenderRow, player_id) == 12);
    assert!(core::mem::offset_of!(CommandSenderRow, incarnation) == 16);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct ConnectionOpeningInput {
    pub(crate) connection_id: i32,
}
const _: () = {
    assert!(core::mem::size_of::<ConnectionOpeningInput>() == 4);
    assert!(core::mem::align_of::<ConnectionOpeningInput>() == 4);
    assert!(core::mem::offset_of!(ConnectionOpeningInput, connection_id) == 0);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct ConnectionOpeningProposal {
    pub(crate) cancelled: i32,
}
const _: () = {
    assert!(core::mem::size_of::<ConnectionOpeningProposal>() == 4);
    assert!(core::mem::align_of::<ConnectionOpeningProposal>() == 4);
    assert!(core::mem::offset_of!(ConnectionOpeningProposal, cancelled) == 0);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct ConnectionStateV1 {
    pub(crate) connection_id: i32,
    pub(crate) reserved: u32,
}
const _: () = {
    assert!(core::mem::size_of::<ConnectionStateV1>() == 8);
    assert!(core::mem::align_of::<ConnectionStateV1>() == 4);
    assert!(core::mem::offset_of!(ConnectionStateV1, connection_id) == 0);
    assert!(core::mem::offset_of!(ConnectionStateV1, reserved) == 4);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct CustomEffectPostV1 {
    pub(crate) connection_id: i32,
    pub(crate) net_id: u32,
    pub(crate) player_id: i32,
    pub(crate) reserved: u32,
    pub(crate) incarnation: u64,
    pub(crate) instance_generation: u64,
    pub(crate) intensity: f32,
    pub(crate) remaining: f32,
    pub(crate) cause: i32,
    pub(crate) type_bytes: u32,
}
const _: () = {
    assert!(core::mem::size_of::<CustomEffectPostV1>() == 48);
    assert!(core::mem::align_of::<CustomEffectPostV1>() == 8);
    assert!(core::mem::offset_of!(CustomEffectPostV1, connection_id) == 0);
    assert!(core::mem::offset_of!(CustomEffectPostV1, net_id) == 4);
    assert!(core::mem::offset_of!(CustomEffectPostV1, player_id) == 8);
    assert!(core::mem::offset_of!(CustomEffectPostV1, reserved) == 12);
    assert!(core::mem::offset_of!(CustomEffectPostV1, incarnation) == 16);
    assert!(core::mem::offset_of!(CustomEffectPostV1, instance_generation) == 24);
    assert!(core::mem::offset_of!(CustomEffectPostV1, intensity) == 32);
    assert!(core::mem::offset_of!(CustomEffectPostV1, remaining) == 36);
    assert!(core::mem::offset_of!(CustomEffectPostV1, cause) == 40);
    assert!(core::mem::offset_of!(CustomEffectPostV1, type_bytes) == 44);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct CustomEffectProposal {
    pub(crate) intensity: f32,
    pub(crate) duration: f32,
    pub(crate) heal_per_sec: f32,
    pub(crate) cancelled: i32,
}
const _: () = {
    assert!(core::mem::size_of::<CustomEffectProposal>() == 16);
    assert!(core::mem::align_of::<CustomEffectProposal>() == 4);
    assert!(core::mem::offset_of!(CustomEffectProposal, intensity) == 0);
    assert!(core::mem::offset_of!(CustomEffectProposal, duration) == 4);
    assert!(core::mem::offset_of!(CustomEffectProposal, heal_per_sec) == 8);
    assert!(core::mem::offset_of!(CustomEffectProposal, cancelled) == 12);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct DoorInteracted {
    pub(crate) connection_id: i32,
    pub(crate) net_id: u32,
    pub(crate) player_id: i32,
    pub(crate) incarnation: u64,
    pub(crate) door_net_id: u32,
    pub(crate) collider_id: i32,
    pub(crate) opened: i32,
}
const _: () = {
    assert!(core::mem::size_of::<DoorInteracted>() == 40);
    assert!(core::mem::align_of::<DoorInteracted>() == 8);
    assert!(core::mem::offset_of!(DoorInteracted, connection_id) == 0);
    assert!(core::mem::offset_of!(DoorInteracted, net_id) == 4);
    assert!(core::mem::offset_of!(DoorInteracted, player_id) == 8);
    assert!(core::mem::offset_of!(DoorInteracted, incarnation) == 16);
    assert!(core::mem::offset_of!(DoorInteracted, door_net_id) == 24);
    assert!(core::mem::offset_of!(DoorInteracted, collider_id) == 28);
    assert!(core::mem::offset_of!(DoorInteracted, opened) == 32);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct DoorRow {
    pub(crate) handle: EntityHandle,
    pub(crate) component: u32,
    pub(crate) room: i32,
    pub(crate) target_open: i32,
    pub(crate) locks: u32,
    pub(crate) card_required: i32,
    pub(crate) damageable: i32,
    pub(crate) position: Vec3f,
}
const _: () = {
    assert!(core::mem::size_of::<DoorRow>() == 44);
    assert!(core::mem::align_of::<DoorRow>() == 4);
    assert!(core::mem::offset_of!(DoorRow, handle) == 0);
    assert!(core::mem::offset_of!(DoorRow, component) == 8);
    assert!(core::mem::offset_of!(DoorRow, room) == 12);
    assert!(core::mem::offset_of!(DoorRow, target_open) == 16);
    assert!(core::mem::offset_of!(DoorRow, locks) == 20);
    assert!(core::mem::offset_of!(DoorRow, card_required) == 24);
    assert!(core::mem::offset_of!(DoorRow, damageable) == 28);
    assert!(core::mem::offset_of!(DoorRow, position) == 32);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct DryFiredPostV1 {
    pub(crate) actor: PlayerIdentityV1,
    pub(crate) serial: u32,
    pub(crate) item_type: i32,
    pub(crate) reserved_tail: u32,
}
const _: () = {
    assert!(core::mem::size_of::<DryFiredPostV1>() == 40);
    assert!(core::mem::align_of::<DryFiredPostV1>() == 8);
    assert!(core::mem::offset_of!(DryFiredPostV1, actor) == 0);
    assert!(core::mem::offset_of!(DryFiredPostV1, serial) == 24);
    assert!(core::mem::offset_of!(DryFiredPostV1, item_type) == 28);
    assert!(core::mem::offset_of!(DryFiredPostV1, reserved_tail) == 32);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct ElevatorUsed {
    pub(crate) connection_id: i32,
    pub(crate) net_id: u32,
    pub(crate) player_id: i32,
    pub(crate) incarnation: u64,
    pub(crate) elevator_net_id: u32,
    pub(crate) collider_id: i32,
}
const _: () = {
    assert!(core::mem::size_of::<ElevatorUsed>() == 32);
    assert!(core::mem::align_of::<ElevatorUsed>() == 8);
    assert!(core::mem::offset_of!(ElevatorUsed, connection_id) == 0);
    assert!(core::mem::offset_of!(ElevatorUsed, net_id) == 4);
    assert!(core::mem::offset_of!(ElevatorUsed, player_id) == 8);
    assert!(core::mem::offset_of!(ElevatorUsed, incarnation) == 16);
    assert!(core::mem::offset_of!(ElevatorUsed, elevator_net_id) == 24);
    assert!(core::mem::offset_of!(ElevatorUsed, collider_id) == 28);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct EntityHandle {
    pub(crate) id: u32,
    pub(crate) generation: u32,
}
const _: () = {
    assert!(core::mem::size_of::<EntityHandle>() == 8);
    assert!(core::mem::align_of::<EntityHandle>() == 4);
    assert!(core::mem::offset_of!(EntityHandle, id) == 0);
    assert!(core::mem::offset_of!(EntityHandle, generation) == 4);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct FirearmAdsChanged {
    pub(crate) incarnation: u64,
    pub(crate) connection: i32,
    pub(crate) net: u32,
    pub(crate) player: i32,
    pub(crate) item_type: i32,
    pub(crate) serial: u16,
    pub(crate) aimed: u8,
    pub(crate) reserved: u8,
}
const _: () = {
    assert!(core::mem::size_of::<FirearmAdsChanged>() == 32);
    assert!(core::mem::align_of::<FirearmAdsChanged>() == 8);
    assert!(core::mem::offset_of!(FirearmAdsChanged, incarnation) == 0);
    assert!(core::mem::offset_of!(FirearmAdsChanged, connection) == 8);
    assert!(core::mem::offset_of!(FirearmAdsChanged, net) == 12);
    assert!(core::mem::offset_of!(FirearmAdsChanged, player) == 16);
    assert!(core::mem::offset_of!(FirearmAdsChanged, item_type) == 20);
    assert!(core::mem::offset_of!(FirearmAdsChanged, serial) == 24);
    assert!(core::mem::offset_of!(FirearmAdsChanged, aimed) == 26);
    assert!(core::mem::offset_of!(FirearmAdsChanged, reserved) == 27);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct GeneratorActivationStopped {
    pub(crate) connection_id: i32,
    pub(crate) net_id: u32,
    pub(crate) player_id: i32,
    pub(crate) incarnation: u64,
    pub(crate) generator_net_id: u32,
    pub(crate) via_cancel_button: i32,
}
const _: () = {
    assert!(core::mem::size_of::<GeneratorActivationStopped>() == 32);
    assert!(core::mem::align_of::<GeneratorActivationStopped>() == 8);
    assert!(core::mem::offset_of!(GeneratorActivationStopped, connection_id) == 0);
    assert!(core::mem::offset_of!(GeneratorActivationStopped, net_id) == 4);
    assert!(core::mem::offset_of!(GeneratorActivationStopped, player_id) == 8);
    assert!(core::mem::offset_of!(GeneratorActivationStopped, incarnation) == 16);
    assert!(core::mem::offset_of!(GeneratorActivationStopped, generator_net_id) == 24);
    assert!(core::mem::offset_of!(GeneratorActivationStopped, via_cancel_button) == 28);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct GeneratorDoorToggled {
    pub(crate) connection_id: i32,
    pub(crate) net_id: u32,
    pub(crate) player_id: i32,
    pub(crate) incarnation: u64,
    pub(crate) generator_net_id: u32,
    pub(crate) opened: i32,
}
const _: () = {
    assert!(core::mem::size_of::<GeneratorDoorToggled>() == 32);
    assert!(core::mem::align_of::<GeneratorDoorToggled>() == 8);
    assert!(core::mem::offset_of!(GeneratorDoorToggled, connection_id) == 0);
    assert!(core::mem::offset_of!(GeneratorDoorToggled, net_id) == 4);
    assert!(core::mem::offset_of!(GeneratorDoorToggled, player_id) == 8);
    assert!(core::mem::offset_of!(GeneratorDoorToggled, incarnation) == 16);
    assert!(core::mem::offset_of!(GeneratorDoorToggled, generator_net_id) == 24);
    assert!(core::mem::offset_of!(GeneratorDoorToggled, opened) == 28);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct GeneratorEngaged {
    pub(crate) connection_id: i32,
    pub(crate) net_id: u32,
    pub(crate) player_id: i32,
    pub(crate) incarnation: u64,
    pub(crate) generator_net_id: u32,
}
const _: () = {
    assert!(core::mem::size_of::<GeneratorEngaged>() == 32);
    assert!(core::mem::align_of::<GeneratorEngaged>() == 8);
    assert!(core::mem::offset_of!(GeneratorEngaged, connection_id) == 0);
    assert!(core::mem::offset_of!(GeneratorEngaged, net_id) == 4);
    assert!(core::mem::offset_of!(GeneratorEngaged, player_id) == 8);
    assert!(core::mem::offset_of!(GeneratorEngaged, incarnation) == 16);
    assert!(core::mem::offset_of!(GeneratorEngaged, generator_net_id) == 24);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct GeneratorStarted {
    pub(crate) connection_id: i32,
    pub(crate) net_id: u32,
    pub(crate) player_id: i32,
    pub(crate) incarnation: u64,
    pub(crate) generator_net_id: u32,
}
const _: () = {
    assert!(core::mem::size_of::<GeneratorStarted>() == 32);
    assert!(core::mem::align_of::<GeneratorStarted>() == 8);
    assert!(core::mem::offset_of!(GeneratorStarted, connection_id) == 0);
    assert!(core::mem::offset_of!(GeneratorStarted, net_id) == 4);
    assert!(core::mem::offset_of!(GeneratorStarted, player_id) == 8);
    assert!(core::mem::offset_of!(GeneratorStarted, incarnation) == 16);
    assert!(core::mem::offset_of!(GeneratorStarted, generator_net_id) == 24);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct GeneratorUnlocked {
    pub(crate) connection_id: i32,
    pub(crate) net_id: u32,
    pub(crate) player_id: i32,
    pub(crate) incarnation: u64,
    pub(crate) generator_net_id: u32,
}
const _: () = {
    assert!(core::mem::size_of::<GeneratorUnlocked>() == 32);
    assert!(core::mem::align_of::<GeneratorUnlocked>() == 8);
    assert!(core::mem::offset_of!(GeneratorUnlocked, connection_id) == 0);
    assert!(core::mem::offset_of!(GeneratorUnlocked, net_id) == 4);
    assert!(core::mem::offset_of!(GeneratorUnlocked, player_id) == 8);
    assert!(core::mem::offset_of!(GeneratorUnlocked, incarnation) == 16);
    assert!(core::mem::offset_of!(GeneratorUnlocked, generator_net_id) == 24);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct GrenadeExplodedPostV1 {
    pub(crate) attacker: PlayerIdentityV1,
    pub(crate) position_x: f32,
    pub(crate) position_y: f32,
    pub(crate) position_z: f32,
    pub(crate) reserved_tail: u32,
}
const _: () = {
    assert!(core::mem::size_of::<GrenadeExplodedPostV1>() == 40);
    assert!(core::mem::align_of::<GrenadeExplodedPostV1>() == 8);
    assert!(core::mem::offset_of!(GrenadeExplodedPostV1, attacker) == 0);
    assert!(core::mem::offset_of!(GrenadeExplodedPostV1, position_x) == 24);
    assert!(core::mem::offset_of!(GrenadeExplodedPostV1, position_y) == 28);
    assert!(core::mem::offset_of!(GrenadeExplodedPostV1, position_z) == 32);
    assert!(core::mem::offset_of!(GrenadeExplodedPostV1, reserved_tail) == 36);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct HandcuffedPostV1 {
    pub(crate) victim: PlayerIdentityV1,
    pub(crate) attacker: PlayerIdentityV1,
}
const _: () = {
    assert!(core::mem::size_of::<HandcuffedPostV1>() == 48);
    assert!(core::mem::align_of::<HandcuffedPostV1>() == 8);
    assert!(core::mem::offset_of!(HandcuffedPostV1, victim) == 0);
    assert!(core::mem::offset_of!(HandcuffedPostV1, attacker) == 24);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct HandcuffsRemovedPostV1 {
    pub(crate) victim: PlayerIdentityV1,
    pub(crate) cause: i32,
    pub(crate) reserved_tail: u32,
}
const _: () = {
    assert!(core::mem::size_of::<HandcuffsRemovedPostV1>() == 32);
    assert!(core::mem::align_of::<HandcuffsRemovedPostV1>() == 8);
    assert!(core::mem::offset_of!(HandcuffsRemovedPostV1, victim) == 0);
    assert!(core::mem::offset_of!(HandcuffsRemovedPostV1, cause) == 24);
    assert!(core::mem::offset_of!(HandcuffsRemovedPostV1, reserved_tail) == 28);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct ItemDropped {
    pub(crate) connection_id: i32,
    pub(crate) net_id: u32,
    pub(crate) player_id: i32,
    pub(crate) incarnation: u64,
    pub(crate) serial: u32,
    pub(crate) item_type: i32,
    pub(crate) pickup_net_id: u32,
    pub(crate) reason: i32,
}
const _: () = {
    assert!(core::mem::size_of::<ItemDropped>() == 40);
    assert!(core::mem::align_of::<ItemDropped>() == 8);
    assert!(core::mem::offset_of!(ItemDropped, connection_id) == 0);
    assert!(core::mem::offset_of!(ItemDropped, net_id) == 4);
    assert!(core::mem::offset_of!(ItemDropped, player_id) == 8);
    assert!(core::mem::offset_of!(ItemDropped, incarnation) == 16);
    assert!(core::mem::offset_of!(ItemDropped, serial) == 24);
    assert!(core::mem::offset_of!(ItemDropped, item_type) == 28);
    assert!(core::mem::offset_of!(ItemDropped, pickup_net_id) == 32);
    assert!(core::mem::offset_of!(ItemDropped, reason) == 36);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct ItemPickedUp {
    pub(crate) connection_id: i32,
    pub(crate) net_id: u32,
    pub(crate) player_id: i32,
    pub(crate) incarnation: u64,
    pub(crate) serial: u32,
    pub(crate) item_type: i32,
    pub(crate) pickup_net_id: u32,
    pub(crate) previous_serial: u32,
    pub(crate) previous_type: i32,
    pub(crate) source: i32,
    pub(crate) from_locker: i32,
    pub(crate) reason: i32,
    pub(crate) cause: i32,
}
const _: () = {
    assert!(core::mem::size_of::<ItemPickedUp>() == 64);
    assert!(core::mem::align_of::<ItemPickedUp>() == 8);
    assert!(core::mem::offset_of!(ItemPickedUp, connection_id) == 0);
    assert!(core::mem::offset_of!(ItemPickedUp, net_id) == 4);
    assert!(core::mem::offset_of!(ItemPickedUp, player_id) == 8);
    assert!(core::mem::offset_of!(ItemPickedUp, incarnation) == 16);
    assert!(core::mem::offset_of!(ItemPickedUp, serial) == 24);
    assert!(core::mem::offset_of!(ItemPickedUp, item_type) == 28);
    assert!(core::mem::offset_of!(ItemPickedUp, pickup_net_id) == 32);
    assert!(core::mem::offset_of!(ItemPickedUp, previous_serial) == 36);
    assert!(core::mem::offset_of!(ItemPickedUp, previous_type) == 40);
    assert!(core::mem::offset_of!(ItemPickedUp, source) == 44);
    assert!(core::mem::offset_of!(ItemPickedUp, from_locker) == 48);
    assert!(core::mem::offset_of!(ItemPickedUp, reason) == 52);
    assert!(core::mem::offset_of!(ItemPickedUp, cause) == 56);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct ItemRemovedPostV1 {
    pub(crate) connection_id: i32,
    pub(crate) net_id: u32,
    pub(crate) player_id: i32,
    pub(crate) reserved: u32,
    pub(crate) incarnation: u64,
    pub(crate) serial: u32,
    pub(crate) item_type: i32,
    pub(crate) cause: i32,
    pub(crate) reserved_tail: u32,
}
const _: () = {
    assert!(core::mem::size_of::<ItemRemovedPostV1>() == 40);
    assert!(core::mem::align_of::<ItemRemovedPostV1>() == 8);
    assert!(core::mem::offset_of!(ItemRemovedPostV1, connection_id) == 0);
    assert!(core::mem::offset_of!(ItemRemovedPostV1, net_id) == 4);
    assert!(core::mem::offset_of!(ItemRemovedPostV1, player_id) == 8);
    assert!(core::mem::offset_of!(ItemRemovedPostV1, reserved) == 12);
    assert!(core::mem::offset_of!(ItemRemovedPostV1, incarnation) == 16);
    assert!(core::mem::offset_of!(ItemRemovedPostV1, serial) == 24);
    assert!(core::mem::offset_of!(ItemRemovedPostV1, item_type) == 28);
    assert!(core::mem::offset_of!(ItemRemovedPostV1, cause) == 32);
    assert!(core::mem::offset_of!(ItemRemovedPostV1, reserved_tail) == 36);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct ItemSelectedPostV1 {
    pub(crate) connection_id: i32,
    pub(crate) net_id: u32,
    pub(crate) player_id: i32,
    pub(crate) reserved: u32,
    pub(crate) incarnation: u64,
    pub(crate) serial: u32,
    pub(crate) item_type: i32,
    pub(crate) previous_serial: u32,
    pub(crate) previous_type: i32,
}
const _: () = {
    assert!(core::mem::size_of::<ItemSelectedPostV1>() == 40);
    assert!(core::mem::align_of::<ItemSelectedPostV1>() == 8);
    assert!(core::mem::offset_of!(ItemSelectedPostV1, connection_id) == 0);
    assert!(core::mem::offset_of!(ItemSelectedPostV1, net_id) == 4);
    assert!(core::mem::offset_of!(ItemSelectedPostV1, player_id) == 8);
    assert!(core::mem::offset_of!(ItemSelectedPostV1, reserved) == 12);
    assert!(core::mem::offset_of!(ItemSelectedPostV1, incarnation) == 16);
    assert!(core::mem::offset_of!(ItemSelectedPostV1, serial) == 24);
    assert!(core::mem::offset_of!(ItemSelectedPostV1, item_type) == 28);
    assert!(core::mem::offset_of!(ItemSelectedPostV1, previous_serial) == 32);
    assert!(core::mem::offset_of!(ItemSelectedPostV1, previous_type) == 36);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct ItemUseCompletedV1 {
    pub(crate) connection_id: i32,
    pub(crate) net_id: u32,
    pub(crate) player_id: i32,
    pub(crate) reserved: u32,
    pub(crate) incarnation: u64,
    pub(crate) serial: u32,
    pub(crate) item_type: i32,
    pub(crate) instance_generation: u64,
    pub(crate) type_generation: u64,
    pub(crate) type_bytes: u32,
    pub(crate) state_bytes: u32,
}
const _: () = {
    assert!(core::mem::size_of::<ItemUseCompletedV1>() == 56);
    assert!(core::mem::align_of::<ItemUseCompletedV1>() == 8);
    assert!(core::mem::offset_of!(ItemUseCompletedV1, connection_id) == 0);
    assert!(core::mem::offset_of!(ItemUseCompletedV1, net_id) == 4);
    assert!(core::mem::offset_of!(ItemUseCompletedV1, player_id) == 8);
    assert!(core::mem::offset_of!(ItemUseCompletedV1, reserved) == 12);
    assert!(core::mem::offset_of!(ItemUseCompletedV1, incarnation) == 16);
    assert!(core::mem::offset_of!(ItemUseCompletedV1, serial) == 24);
    assert!(core::mem::offset_of!(ItemUseCompletedV1, item_type) == 28);
    assert!(core::mem::offset_of!(ItemUseCompletedV1, instance_generation) == 32);
    assert!(core::mem::offset_of!(ItemUseCompletedV1, type_generation) == 40);
    assert!(core::mem::offset_of!(ItemUseCompletedV1, type_bytes) == 48);
    assert!(core::mem::offset_of!(ItemUseCompletedV1, state_bytes) == 52);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct ItemUsePostV1 {
    pub(crate) connection_id: i32,
    pub(crate) net_id: u32,
    pub(crate) player_id: i32,
    pub(crate) reserved: u32,
    pub(crate) incarnation: u64,
    pub(crate) serial: u32,
    pub(crate) item_type: i32,
}
const _: () = {
    assert!(core::mem::size_of::<ItemUsePostV1>() == 32);
    assert!(core::mem::align_of::<ItemUsePostV1>() == 8);
    assert!(core::mem::offset_of!(ItemUsePostV1, connection_id) == 0);
    assert!(core::mem::offset_of!(ItemUsePostV1, net_id) == 4);
    assert!(core::mem::offset_of!(ItemUsePostV1, player_id) == 8);
    assert!(core::mem::offset_of!(ItemUsePostV1, reserved) == 12);
    assert!(core::mem::offset_of!(ItemUsePostV1, incarnation) == 16);
    assert!(core::mem::offset_of!(ItemUsePostV1, serial) == 24);
    assert!(core::mem::offset_of!(ItemUsePostV1, item_type) == 28);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct JailbirdAttackedPostV1 {
    pub(crate) actor: PlayerIdentityV1,
    pub(crate) serial: u32,
    pub(crate) charged: i32,
    pub(crate) hit_player: i32,
    pub(crate) damage: f32,
}
const _: () = {
    assert!(core::mem::size_of::<JailbirdAttackedPostV1>() == 40);
    assert!(core::mem::align_of::<JailbirdAttackedPostV1>() == 8);
    assert!(core::mem::offset_of!(JailbirdAttackedPostV1, actor) == 0);
    assert!(core::mem::offset_of!(JailbirdAttackedPostV1, serial) == 24);
    assert!(core::mem::offset_of!(JailbirdAttackedPostV1, charged) == 28);
    assert!(core::mem::offset_of!(JailbirdAttackedPostV1, hit_player) == 32);
    assert!(core::mem::offset_of!(JailbirdAttackedPostV1, damage) == 36);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct JailbirdExplodedPostV1 {
    pub(crate) actor: PlayerIdentityV1,
    pub(crate) serial: u32,
    pub(crate) reserved_tail: u32,
}
const _: () = {
    assert!(core::mem::size_of::<JailbirdExplodedPostV1>() == 32);
    assert!(core::mem::align_of::<JailbirdExplodedPostV1>() == 8);
    assert!(core::mem::offset_of!(JailbirdExplodedPostV1, actor) == 0);
    assert!(core::mem::offset_of!(JailbirdExplodedPostV1, serial) == 24);
    assert!(core::mem::offset_of!(JailbirdExplodedPostV1, reserved_tail) == 28);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct LandlineUsedPostV1 {
    pub(crate) actor: PlayerIdentityV1,
    pub(crate) phone_net_id: u32,
    pub(crate) state: i32,
}
const _: () = {
    assert!(core::mem::size_of::<LandlineUsedPostV1>() == 32);
    assert!(core::mem::align_of::<LandlineUsedPostV1>() == 8);
    assert!(core::mem::offset_of!(LandlineUsedPostV1, actor) == 0);
    assert!(core::mem::offset_of!(LandlineUsedPostV1, phone_net_id) == 24);
    assert!(core::mem::offset_of!(LandlineUsedPostV1, state) == 28);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct LockerToggled {
    pub(crate) connection_id: i32,
    pub(crate) net_id: u32,
    pub(crate) player_id: i32,
    pub(crate) incarnation: u64,
    pub(crate) locker_net_id: u32,
    pub(crate) chamber: u32,
    pub(crate) collider_id: i32,
    pub(crate) opened: i32,
}
const _: () = {
    assert!(core::mem::size_of::<LockerToggled>() == 40);
    assert!(core::mem::align_of::<LockerToggled>() == 8);
    assert!(core::mem::offset_of!(LockerToggled, connection_id) == 0);
    assert!(core::mem::offset_of!(LockerToggled, net_id) == 4);
    assert!(core::mem::offset_of!(LockerToggled, player_id) == 8);
    assert!(core::mem::offset_of!(LockerToggled, incarnation) == 16);
    assert!(core::mem::offset_of!(LockerToggled, locker_net_id) == 24);
    assert!(core::mem::offset_of!(LockerToggled, chamber) == 28);
    assert!(core::mem::offset_of!(LockerToggled, collider_id) == 32);
    assert!(core::mem::offset_of!(LockerToggled, opened) == 36);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct MicroHidExplodedPostV1 {
    pub(crate) actor: PlayerIdentityV1,
    pub(crate) serial: u32,
    pub(crate) reserved_tail: u32,
}
const _: () = {
    assert!(core::mem::size_of::<MicroHidExplodedPostV1>() == 32);
    assert!(core::mem::align_of::<MicroHidExplodedPostV1>() == 8);
    assert!(core::mem::offset_of!(MicroHidExplodedPostV1, actor) == 0);
    assert!(core::mem::offset_of!(MicroHidExplodedPostV1, serial) == 24);
    assert!(core::mem::offset_of!(MicroHidExplodedPostV1, reserved_tail) == 28);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct MicroHidWindDownPostV1 {
    pub(crate) actor: PlayerIdentityV1,
    pub(crate) serial: u32,
    pub(crate) readiness: f32,
}
const _: () = {
    assert!(core::mem::size_of::<MicroHidWindDownPostV1>() == 32);
    assert!(core::mem::align_of::<MicroHidWindDownPostV1>() == 8);
    assert!(core::mem::offset_of!(MicroHidWindDownPostV1, actor) == 0);
    assert!(core::mem::offset_of!(MicroHidWindDownPostV1, serial) == 24);
    assert!(core::mem::offset_of!(MicroHidWindDownPostV1, readiness) == 28);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct MuteFlagsChangedPostV1 {
    pub(crate) actor: PlayerIdentityV1,
    pub(crate) flags: i32,
    pub(crate) reserved_tail: u32,
}
const _: () = {
    assert!(core::mem::size_of::<MuteFlagsChangedPostV1>() == 32);
    assert!(core::mem::align_of::<MuteFlagsChangedPostV1>() == 8);
    assert!(core::mem::offset_of!(MuteFlagsChangedPostV1, actor) == 0);
    assert!(core::mem::offset_of!(MuteFlagsChangedPostV1, flags) == 24);
    assert!(core::mem::offset_of!(MuteFlagsChangedPostV1, reserved_tail) == 28);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct PickupRow {
    pub(crate) handle: EntityHandle,
    pub(crate) item_type: i32,
    pub(crate) serial: u32,
    pub(crate) position: Vec3f,
    pub(crate) rotation: Vec4f,
    pub(crate) locked: i32,
    pub(crate) saved_ammo: i32,
}
const _: () = {
    assert!(core::mem::size_of::<PickupRow>() == 52);
    assert!(core::mem::align_of::<PickupRow>() == 4);
    assert!(core::mem::offset_of!(PickupRow, handle) == 0);
    assert!(core::mem::offset_of!(PickupRow, item_type) == 8);
    assert!(core::mem::offset_of!(PickupRow, serial) == 12);
    assert!(core::mem::offset_of!(PickupRow, position) == 16);
    assert!(core::mem::offset_of!(PickupRow, rotation) == 28);
    assert!(core::mem::offset_of!(PickupRow, locked) == 44);
    assert!(core::mem::offset_of!(PickupRow, saved_ammo) == 48);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct PlayerDiedV1 {
    pub(crate) victim: PlayerIdentityV1,
    pub(crate) attacker: PlayerIdentityV1,
    pub(crate) has_attacker: i32,
    pub(crate) kind: i32,
    pub(crate) translation: i32,
    pub(crate) reserved: u32,
    pub(crate) damage: f64,
}
const _: () = {
    assert!(core::mem::size_of::<PlayerDiedV1>() == 72);
    assert!(core::mem::align_of::<PlayerDiedV1>() == 8);
    assert!(core::mem::offset_of!(PlayerDiedV1, victim) == 0);
    assert!(core::mem::offset_of!(PlayerDiedV1, attacker) == 24);
    assert!(core::mem::offset_of!(PlayerDiedV1, has_attacker) == 48);
    assert!(core::mem::offset_of!(PlayerDiedV1, kind) == 52);
    assert!(core::mem::offset_of!(PlayerDiedV1, translation) == 56);
    assert!(core::mem::offset_of!(PlayerDiedV1, reserved) == 60);
    assert!(core::mem::offset_of!(PlayerDiedV1, damage) == 64);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct PlayerEscapedPostV1 {
    pub(crate) actor: PlayerIdentityV1,
    pub(crate) scenario: i32,
    pub(crate) new_role: i32,
}
const _: () = {
    assert!(core::mem::size_of::<PlayerEscapedPostV1>() == 32);
    assert!(core::mem::align_of::<PlayerEscapedPostV1>() == 8);
    assert!(core::mem::offset_of!(PlayerEscapedPostV1, actor) == 0);
    assert!(core::mem::offset_of!(PlayerEscapedPostV1, scenario) == 24);
    assert!(core::mem::offset_of!(PlayerEscapedPostV1, new_role) == 28);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct PlayerHealed {
    pub(crate) connection_id: i32,
    pub(crate) net_id: u32,
    pub(crate) player_id: i32,
    pub(crate) incarnation: u64,
    pub(crate) amount: f32,
    pub(crate) health_after: f32,
}
const _: () = {
    assert!(core::mem::size_of::<PlayerHealed>() == 32);
    assert!(core::mem::align_of::<PlayerHealed>() == 8);
    assert!(core::mem::offset_of!(PlayerHealed, connection_id) == 0);
    assert!(core::mem::offset_of!(PlayerHealed, net_id) == 4);
    assert!(core::mem::offset_of!(PlayerHealed, player_id) == 8);
    assert!(core::mem::offset_of!(PlayerHealed, incarnation) == 16);
    assert!(core::mem::offset_of!(PlayerHealed, amount) == 24);
    assert!(core::mem::offset_of!(PlayerHealed, health_after) == 28);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct PlayerIdentityV1 {
    pub(crate) connection_id: i32,
    pub(crate) net_id: u32,
    pub(crate) player_id: i32,
    pub(crate) reserved: u32,
    pub(crate) incarnation: u64,
}
const _: () = {
    assert!(core::mem::size_of::<PlayerIdentityV1>() == 24);
    assert!(core::mem::align_of::<PlayerIdentityV1>() == 8);
    assert!(core::mem::offset_of!(PlayerIdentityV1, connection_id) == 0);
    assert!(core::mem::offset_of!(PlayerIdentityV1, net_id) == 4);
    assert!(core::mem::offset_of!(PlayerIdentityV1, player_id) == 8);
    assert!(core::mem::offset_of!(PlayerIdentityV1, reserved) == 12);
    assert!(core::mem::offset_of!(PlayerIdentityV1, incarnation) == 16);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct PlayerTeleportedPostV1 {
    pub(crate) actor: PlayerIdentityV1,
    pub(crate) from_x: f32,
    pub(crate) from_y: f32,
    pub(crate) from_z: f32,
    pub(crate) to_x: f32,
    pub(crate) to_y: f32,
    pub(crate) to_z: f32,
}
const _: () = {
    assert!(core::mem::size_of::<PlayerTeleportedPostV1>() == 48);
    assert!(core::mem::align_of::<PlayerTeleportedPostV1>() == 8);
    assert!(core::mem::offset_of!(PlayerTeleportedPostV1, actor) == 0);
    assert!(core::mem::offset_of!(PlayerTeleportedPostV1, from_x) == 24);
    assert!(core::mem::offset_of!(PlayerTeleportedPostV1, from_y) == 28);
    assert!(core::mem::offset_of!(PlayerTeleportedPostV1, from_z) == 32);
    assert!(core::mem::offset_of!(PlayerTeleportedPostV1, to_x) == 36);
    assert!(core::mem::offset_of!(PlayerTeleportedPostV1, to_y) == 40);
    assert!(core::mem::offset_of!(PlayerTeleportedPostV1, to_z) == 44);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct PocketCapturePostV1 {
    pub(crate) victim: PlayerIdentityV1,
    pub(crate) attacker: PlayerIdentityV1,
}
const _: () = {
    assert!(core::mem::size_of::<PocketCapturePostV1>() == 48);
    assert!(core::mem::align_of::<PocketCapturePostV1>() == 8);
    assert!(core::mem::offset_of!(PocketCapturePostV1, victim) == 0);
    assert!(core::mem::offset_of!(PocketCapturePostV1, attacker) == 24);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct RadioToggledPostV1 {
    pub(crate) actor: PlayerIdentityV1,
    pub(crate) serial: u16,
    pub(crate) enabled: u8,
    pub(crate) range: u8,
    pub(crate) reserved_tail: u32,
}
const _: () = {
    assert!(core::mem::size_of::<RadioToggledPostV1>() == 32);
    assert!(core::mem::align_of::<RadioToggledPostV1>() == 8);
    assert!(core::mem::offset_of!(RadioToggledPostV1, actor) == 0);
    assert!(core::mem::offset_of!(RadioToggledPostV1, serial) == 24);
    assert!(core::mem::offset_of!(RadioToggledPostV1, enabled) == 26);
    assert!(core::mem::offset_of!(RadioToggledPostV1, range) == 27);
    assert!(core::mem::offset_of!(RadioToggledPostV1, reserved_tail) == 28);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct ReloadPostV1 {
    pub(crate) connection_id: i32,
    pub(crate) net_id: u32,
    pub(crate) player_id: i32,
    pub(crate) reserved: u32,
    pub(crate) incarnation: u64,
    pub(crate) serial: u32,
    pub(crate) item_type: i32,
    pub(crate) unloading: i32,
    pub(crate) reserved_tail: u32,
}
const _: () = {
    assert!(core::mem::size_of::<ReloadPostV1>() == 40);
    assert!(core::mem::align_of::<ReloadPostV1>() == 8);
    assert!(core::mem::offset_of!(ReloadPostV1, connection_id) == 0);
    assert!(core::mem::offset_of!(ReloadPostV1, net_id) == 4);
    assert!(core::mem::offset_of!(ReloadPostV1, player_id) == 8);
    assert!(core::mem::offset_of!(ReloadPostV1, reserved) == 12);
    assert!(core::mem::offset_of!(ReloadPostV1, incarnation) == 16);
    assert!(core::mem::offset_of!(ReloadPostV1, serial) == 24);
    assert!(core::mem::offset_of!(ReloadPostV1, item_type) == 28);
    assert!(core::mem::offset_of!(ReloadPostV1, unloading) == 32);
    assert!(core::mem::offset_of!(ReloadPostV1, reserved_tail) == 36);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct RoleChangedV1 {
    pub(crate) actor: PlayerIdentityV1,
    pub(crate) previous_role: i32,
    pub(crate) new_role: i32,
    pub(crate) flags: u32,
    pub(crate) reason_bytes: i32,
}
const _: () = {
    assert!(core::mem::size_of::<RoleChangedV1>() == 40);
    assert!(core::mem::align_of::<RoleChangedV1>() == 8);
    assert!(core::mem::offset_of!(RoleChangedV1, actor) == 0);
    assert!(core::mem::offset_of!(RoleChangedV1, previous_role) == 24);
    assert!(core::mem::offset_of!(RoleChangedV1, new_role) == 28);
    assert!(core::mem::offset_of!(RoleChangedV1, flags) == 32);
    assert!(core::mem::offset_of!(RoleChangedV1, reason_bytes) == 36);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct RoomRow {
    pub(crate) world_id: u64,
    pub(crate) index: u32,
    pub(crate) name: i32,
    pub(crate) zone: i32,
    pub(crate) has_light: i32,
    pub(crate) position: Vec3f,
    pub(crate) reserved: u32,
}
const _: () = {
    assert!(core::mem::size_of::<RoomRow>() == 40);
    assert!(core::mem::align_of::<RoomRow>() == 8);
    assert!(core::mem::offset_of!(RoomRow, world_id) == 0);
    assert!(core::mem::offset_of!(RoomRow, index) == 8);
    assert!(core::mem::offset_of!(RoomRow, name) == 12);
    assert!(core::mem::offset_of!(RoomRow, zone) == 16);
    assert!(core::mem::offset_of!(RoomRow, has_light) == 20);
    assert!(core::mem::offset_of!(RoomRow, position) == 24);
    assert!(core::mem::offset_of!(RoomRow, reserved) == 36);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct RosterRow {
    pub(crate) handle: EntityHandle,
    pub(crate) net_id: u32,
    pub(crate) player_id: i32,
}
const _: () = {
    assert!(core::mem::size_of::<RosterRow>() == 16);
    assert!(core::mem::align_of::<RosterRow>() == 4);
    assert!(core::mem::offset_of!(RosterRow, handle) == 0);
    assert!(core::mem::offset_of!(RosterRow, net_id) == 8);
    assert!(core::mem::offset_of!(RosterRow, player_id) == 12);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct RoundEnded {
    pub(crate) winner: i32,
}
const _: () = {
    assert!(core::mem::size_of::<RoundEnded>() == 4);
    assert!(core::mem::align_of::<RoundEnded>() == 4);
    assert!(core::mem::offset_of!(RoundEnded, winner) == 0);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct RoundRestartRequestedPostV1 {
    pub(crate) automatic: i32,
    pub(crate) reserved: u32,
}
const _: () = {
    assert!(core::mem::size_of::<RoundRestartRequestedPostV1>() == 8);
    assert!(core::mem::align_of::<RoundRestartRequestedPostV1>() == 4);
    assert!(core::mem::offset_of!(RoundRestartRequestedPostV1, automatic) == 0);
    assert!(core::mem::offset_of!(RoundRestartRequestedPostV1, reserved) == 4);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct RoundStarted {
    pub(crate) players_spawned: i32,
}
const _: () = {
    assert!(core::mem::size_of::<RoundStarted>() == 4);
    assert!(core::mem::align_of::<RoundStarted>() == 4);
    assert!(core::mem::offset_of!(RoundStarted, players_spawned) == 0);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Scp049ResurrectionPostV1 {
    pub(crate) doctor: PlayerIdentityV1,
    pub(crate) revived: PlayerIdentityV1,
}
const _: () = {
    assert!(core::mem::size_of::<Scp049ResurrectionPostV1>() == 48);
    assert!(core::mem::align_of::<Scp049ResurrectionPostV1>() == 8);
    assert!(core::mem::offset_of!(Scp049ResurrectionPostV1, doctor) == 0);
    assert!(core::mem::offset_of!(Scp049ResurrectionPostV1, revived) == 24);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Scp914Activated {
    pub(crate) connection_id: i32,
    pub(crate) net_id: u32,
    pub(crate) player_id: i32,
    pub(crate) reserved: u32,
    pub(crate) incarnation: u64,
    pub(crate) setting: i32,
}
const _: () = {
    assert!(core::mem::size_of::<Scp914Activated>() == 32);
    assert!(core::mem::align_of::<Scp914Activated>() == 8);
    assert!(core::mem::offset_of!(Scp914Activated, connection_id) == 0);
    assert!(core::mem::offset_of!(Scp914Activated, net_id) == 4);
    assert!(core::mem::offset_of!(Scp914Activated, player_id) == 8);
    assert!(core::mem::offset_of!(Scp914Activated, reserved) == 12);
    assert!(core::mem::offset_of!(Scp914Activated, incarnation) == 16);
    assert!(core::mem::offset_of!(Scp914Activated, setting) == 24);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Scp914CycleCompleted {
    pub(crate) connection_id: i32,
    pub(crate) net_id: u32,
    pub(crate) player_id: i32,
    pub(crate) reserved: u32,
    pub(crate) incarnation: u64,
    pub(crate) setting: i32,
    pub(crate) mode: i32,
}
const _: () = {
    assert!(core::mem::size_of::<Scp914CycleCompleted>() == 32);
    assert!(core::mem::align_of::<Scp914CycleCompleted>() == 8);
    assert!(core::mem::offset_of!(Scp914CycleCompleted, connection_id) == 0);
    assert!(core::mem::offset_of!(Scp914CycleCompleted, net_id) == 4);
    assert!(core::mem::offset_of!(Scp914CycleCompleted, player_id) == 8);
    assert!(core::mem::offset_of!(Scp914CycleCompleted, reserved) == 12);
    assert!(core::mem::offset_of!(Scp914CycleCompleted, incarnation) == 16);
    assert!(core::mem::offset_of!(Scp914CycleCompleted, setting) == 24);
    assert!(core::mem::offset_of!(Scp914CycleCompleted, mode) == 28);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Scp914ItemOutcomePostV1 {
    pub(crate) scene: u64,
    pub(crate) count: u32,
    pub(crate) row_size: u32,
    pub(crate) source_item_type: i32,
    pub(crate) source_net_id: u32,
    pub(crate) source_serial: u16,
    pub(crate) source_kind: u8,
    pub(crate) source_was_held: u8,
    pub(crate) setting: u8,
    pub(crate) reserved0: u8,
    pub(crate) reserved1: u8,
    pub(crate) reserved2: u8,
}
const _: () = {
    assert!(core::mem::size_of::<Scp914ItemOutcomePostV1>() == 32);
    assert!(core::mem::align_of::<Scp914ItemOutcomePostV1>() == 8);
    assert!(core::mem::offset_of!(Scp914ItemOutcomePostV1, scene) == 0);
    assert!(core::mem::offset_of!(Scp914ItemOutcomePostV1, count) == 8);
    assert!(core::mem::offset_of!(Scp914ItemOutcomePostV1, row_size) == 12);
    assert!(core::mem::offset_of!(Scp914ItemOutcomePostV1, source_item_type) == 16);
    assert!(core::mem::offset_of!(Scp914ItemOutcomePostV1, source_net_id) == 20);
    assert!(core::mem::offset_of!(Scp914ItemOutcomePostV1, source_serial) == 24);
    assert!(core::mem::offset_of!(Scp914ItemOutcomePostV1, source_kind) == 26);
    assert!(core::mem::offset_of!(Scp914ItemOutcomePostV1, source_was_held) == 27);
    assert!(core::mem::offset_of!(Scp914ItemOutcomePostV1, setting) == 28);
    assert!(core::mem::offset_of!(Scp914ItemOutcomePostV1, reserved0) == 29);
    assert!(core::mem::offset_of!(Scp914ItemOutcomePostV1, reserved1) == 30);
    assert!(core::mem::offset_of!(Scp914ItemOutcomePostV1, reserved2) == 31);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Scp914ItemOutcomeRowV1 {
    pub(crate) kind: u8,
    pub(crate) flags: u8,
    pub(crate) serial: u16,
    pub(crate) item_type: i32,
    pub(crate) net_id: u32,
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) z: f32,
    pub(crate) rounds: u16,
    pub(crate) reserved: u16,
}
const _: () = {
    assert!(core::mem::size_of::<Scp914ItemOutcomeRowV1>() == 28);
    assert!(core::mem::align_of::<Scp914ItemOutcomeRowV1>() == 4);
    assert!(core::mem::offset_of!(Scp914ItemOutcomeRowV1, kind) == 0);
    assert!(core::mem::offset_of!(Scp914ItemOutcomeRowV1, flags) == 1);
    assert!(core::mem::offset_of!(Scp914ItemOutcomeRowV1, serial) == 2);
    assert!(core::mem::offset_of!(Scp914ItemOutcomeRowV1, item_type) == 4);
    assert!(core::mem::offset_of!(Scp914ItemOutcomeRowV1, net_id) == 8);
    assert!(core::mem::offset_of!(Scp914ItemOutcomeRowV1, x) == 12);
    assert!(core::mem::offset_of!(Scp914ItemOutcomeRowV1, y) == 16);
    assert!(core::mem::offset_of!(Scp914ItemOutcomeRowV1, z) == 20);
    assert!(core::mem::offset_of!(Scp914ItemOutcomeRowV1, rounds) == 24);
    assert!(core::mem::offset_of!(Scp914ItemOutcomeRowV1, reserved) == 26);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Scp914KnobChanged {
    pub(crate) connection_id: i32,
    pub(crate) net_id: u32,
    pub(crate) player_id: i32,
    pub(crate) reserved: u32,
    pub(crate) incarnation: u64,
    pub(crate) previous: i32,
    pub(crate) current: i32,
}
const _: () = {
    assert!(core::mem::size_of::<Scp914KnobChanged>() == 32);
    assert!(core::mem::align_of::<Scp914KnobChanged>() == 8);
    assert!(core::mem::offset_of!(Scp914KnobChanged, connection_id) == 0);
    assert!(core::mem::offset_of!(Scp914KnobChanged, net_id) == 4);
    assert!(core::mem::offset_of!(Scp914KnobChanged, player_id) == 8);
    assert!(core::mem::offset_of!(Scp914KnobChanged, reserved) == 12);
    assert!(core::mem::offset_of!(Scp914KnobChanged, incarnation) == 16);
    assert!(core::mem::offset_of!(Scp914KnobChanged, previous) == 24);
    assert!(core::mem::offset_of!(Scp914KnobChanged, current) == 28);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct SessionAbilityUsedV1 {
    pub(crate) actor: PlayerIdentityV1,
    pub(crate) role: i32,
    pub(crate) ability_index: i32,
}
const _: () = {
    assert!(core::mem::size_of::<SessionAbilityUsedV1>() == 32);
    assert!(core::mem::align_of::<SessionAbilityUsedV1>() == 8);
    assert!(core::mem::offset_of!(SessionAbilityUsedV1, actor) == 0);
    assert!(core::mem::offset_of!(SessionAbilityUsedV1, role) == 24);
    assert!(core::mem::offset_of!(SessionAbilityUsedV1, ability_index) == 28);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct SessionDecontaminationPhaseV1 {
    pub(crate) phase_index: i32,
    pub(crate) elapsed: f32,
}
const _: () = {
    assert!(core::mem::size_of::<SessionDecontaminationPhaseV1>() == 8);
    assert!(core::mem::align_of::<SessionDecontaminationPhaseV1>() == 4);
    assert!(core::mem::offset_of!(SessionDecontaminationPhaseV1, phase_index) == 0);
    assert!(core::mem::offset_of!(SessionDecontaminationPhaseV1, elapsed) == 4);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct SessionTeslaShockedV1 {
    pub(crate) actor: PlayerIdentityV1,
    pub(crate) gate_net_id: u32,
    pub(crate) reserved: u32,
}
const _: () = {
    assert!(core::mem::size_of::<SessionTeslaShockedV1>() == 32);
    assert!(core::mem::align_of::<SessionTeslaShockedV1>() == 8);
    assert!(core::mem::offset_of!(SessionTeslaShockedV1, actor) == 0);
    assert!(core::mem::offset_of!(SessionTeslaShockedV1, gate_net_id) == 24);
    assert!(core::mem::offset_of!(SessionTeslaShockedV1, reserved) == 28);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct ShotFiredPostV1 {
    pub(crate) actor: PlayerIdentityV1,
    pub(crate) serial: u32,
    pub(crate) item_type: i32,
    pub(crate) ammo_type: i32,
    pub(crate) bullets: i32,
}
const _: () = {
    assert!(core::mem::size_of::<ShotFiredPostV1>() == 40);
    assert!(core::mem::align_of::<ShotFiredPostV1>() == 8);
    assert!(core::mem::offset_of!(ShotFiredPostV1, actor) == 0);
    assert!(core::mem::offset_of!(ShotFiredPostV1, serial) == 24);
    assert!(core::mem::offset_of!(ShotFiredPostV1, item_type) == 28);
    assert!(core::mem::offset_of!(ShotFiredPostV1, ammo_type) == 32);
    assert!(core::mem::offset_of!(ShotFiredPostV1, bullets) == 36);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct SpectatingTargetChangedPostV1 {
    pub(crate) observer: PlayerIdentityV1,
    pub(crate) previous_target_net_id: u32,
    pub(crate) new_target_net_id: u32,
    pub(crate) new_target_connection_id: i32,
    pub(crate) new_target_player_id: i32,
    pub(crate) new_target_incarnation: u64,
    pub(crate) previous_target_connection_id: i32,
    pub(crate) previous_target_player_id: i32,
    pub(crate) previous_target_incarnation: u64,
}
const _: () = {
    assert!(core::mem::size_of::<SpectatingTargetChangedPostV1>() == 64);
    assert!(core::mem::align_of::<SpectatingTargetChangedPostV1>() == 8);
    assert!(core::mem::offset_of!(SpectatingTargetChangedPostV1, observer) == 0);
    assert!(core::mem::offset_of!(SpectatingTargetChangedPostV1, previous_target_net_id) == 24);
    assert!(core::mem::offset_of!(SpectatingTargetChangedPostV1, new_target_net_id) == 28);
    assert!(core::mem::offset_of!(SpectatingTargetChangedPostV1, new_target_connection_id) == 32);
    assert!(core::mem::offset_of!(SpectatingTargetChangedPostV1, new_target_player_id) == 36);
    assert!(core::mem::offset_of!(SpectatingTargetChangedPostV1, new_target_incarnation) == 40);
    assert!(core::mem::offset_of!(SpectatingTargetChangedPostV1, previous_target_connection_id) == 48);
    assert!(core::mem::offset_of!(SpectatingTargetChangedPostV1, previous_target_player_id) == 52);
    assert!(core::mem::offset_of!(SpectatingTargetChangedPostV1, previous_target_incarnation) == 56);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct StockEffectStateV1 {
    pub(crate) actor: PlayerIdentityV1,
    pub(crate) intensity: i32,
    pub(crate) enabled: i32,
    pub(crate) name_bytes: i32,
    pub(crate) reserved: u32,
}
const _: () = {
    assert!(core::mem::size_of::<StockEffectStateV1>() == 40);
    assert!(core::mem::align_of::<StockEffectStateV1>() == 8);
    assert!(core::mem::offset_of!(StockEffectStateV1, actor) == 0);
    assert!(core::mem::offset_of!(StockEffectStateV1, intensity) == 24);
    assert!(core::mem::offset_of!(StockEffectStateV1, enabled) == 28);
    assert!(core::mem::offset_of!(StockEffectStateV1, name_bytes) == 32);
    assert!(core::mem::offset_of!(StockEffectStateV1, reserved) == 36);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct ThrowableThrownPostV1 {
    pub(crate) actor: PlayerIdentityV1,
    pub(crate) serial: u32,
    pub(crate) item_type: i32,
    pub(crate) projectile_net_id: u32,
    pub(crate) full: i32,
    pub(crate) cooked: i32,
    pub(crate) reserved_tail: u32,
}
const _: () = {
    assert!(core::mem::size_of::<ThrowableThrownPostV1>() == 48);
    assert!(core::mem::align_of::<ThrowableThrownPostV1>() == 8);
    assert!(core::mem::offset_of!(ThrowableThrownPostV1, actor) == 0);
    assert!(core::mem::offset_of!(ThrowableThrownPostV1, serial) == 24);
    assert!(core::mem::offset_of!(ThrowableThrownPostV1, item_type) == 28);
    assert!(core::mem::offset_of!(ThrowableThrownPostV1, projectile_net_id) == 32);
    assert!(core::mem::offset_of!(ThrowableThrownPostV1, full) == 36);
    assert!(core::mem::offset_of!(ThrowableThrownPostV1, cooked) == 40);
    assert!(core::mem::offset_of!(ThrowableThrownPostV1, reserved_tail) == 44);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Vec3f {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) z: f32,
}
const _: () = {
    assert!(core::mem::size_of::<Vec3f>() == 12);
    assert!(core::mem::align_of::<Vec3f>() == 4);
    assert!(core::mem::offset_of!(Vec3f, x) == 0);
    assert!(core::mem::offset_of!(Vec3f, y) == 4);
    assert!(core::mem::offset_of!(Vec3f, z) == 8);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Vec4f {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) z: f32,
    pub(crate) w: f32,
}
const _: () = {
    assert!(core::mem::size_of::<Vec4f>() == 16);
    assert!(core::mem::align_of::<Vec4f>() == 4);
    assert!(core::mem::offset_of!(Vec4f, x) == 0);
    assert!(core::mem::offset_of!(Vec4f, y) == 4);
    assert!(core::mem::offset_of!(Vec4f, z) == 8);
    assert!(core::mem::offset_of!(Vec4f, w) == 12);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct VoiceChannelChangedPostV1 {
    pub(crate) actor: PlayerIdentityV1,
    pub(crate) channel: i32,
    pub(crate) reserved_tail: u32,
}
const _: () = {
    assert!(core::mem::size_of::<VoiceChannelChangedPostV1>() == 32);
    assert!(core::mem::align_of::<VoiceChannelChangedPostV1>() == 8);
    assert!(core::mem::offset_of!(VoiceChannelChangedPostV1, actor) == 0);
    assert!(core::mem::offset_of!(VoiceChannelChangedPostV1, channel) == 24);
    assert!(core::mem::offset_of!(VoiceChannelChangedPostV1, reserved_tail) == 28);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct WaitingForPlayersEnteredV1 {
    pub(crate) scene_id: u64,
}
const _: () = {
    assert!(core::mem::size_of::<WaitingForPlayersEnteredV1>() == 8);
    assert!(core::mem::align_of::<WaitingForPlayersEnteredV1>() == 8);
    assert!(core::mem::offset_of!(WaitingForPlayersEnteredV1, scene_id) == 0);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct WarheadLeverPostV1 {
    pub(crate) actor: PlayerIdentityV1,
    pub(crate) panel: u32,
    pub(crate) enabled: i32,
}
const _: () = {
    assert!(core::mem::size_of::<WarheadLeverPostV1>() == 32);
    assert!(core::mem::align_of::<WarheadLeverPostV1>() == 8);
    assert!(core::mem::offset_of!(WarheadLeverPostV1, actor) == 0);
    assert!(core::mem::offset_of!(WarheadLeverPostV1, panel) == 24);
    assert!(core::mem::offset_of!(WarheadLeverPostV1, enabled) == 28);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct WarheadStartedPostV1 {
    pub(crate) automatic: i32,
}
const _: () = {
    assert!(core::mem::size_of::<WarheadStartedPostV1>() == 4);
    assert!(core::mem::align_of::<WarheadStartedPostV1>() == 4);
    assert!(core::mem::offset_of!(WarheadStartedPostV1, automatic) == 0);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct WarheadUnlockPostV1 {
    pub(crate) actor: PlayerIdentityV1,
    pub(crate) panel: u32,
    pub(crate) reserved_tail: u32,
}
const _: () = {
    assert!(core::mem::size_of::<WarheadUnlockPostV1>() == 32);
    assert!(core::mem::align_of::<WarheadUnlockPostV1>() == 8);
    assert!(core::mem::offset_of!(WarheadUnlockPostV1, actor) == 0);
    assert!(core::mem::offset_of!(WarheadUnlockPostV1, panel) == 24);
    assert!(core::mem::offset_of!(WarheadUnlockPostV1, reserved_tail) == 28);
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct WaveSpawnedPostV1 {
    pub(crate) wave: i32,
    pub(crate) spawned: i32,
}
const _: () = {
    assert!(core::mem::size_of::<WaveSpawnedPostV1>() == 8);
    assert!(core::mem::align_of::<WaveSpawnedPostV1>() == 4);
    assert!(core::mem::offset_of!(WaveSpawnedPostV1, wave) == 0);
    assert!(core::mem::offset_of!(WaveSpawnedPostV1, spawned) == 4);
};

#[repr(u32)]
pub(crate) enum EventSlot {
    ItemPickedUp = 0,
    FirearmAdsChanged = 1,
    PlayerHealed = 2,
    ItemDropped = 5,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct Events {
    pub(crate) bytes: u32,
    pub(crate) major: u32,
    pub(crate) item_picked_up: Option<unsafe extern "C" fn(*mut c_void, *const ItemPickedUp) -> i32>,
    pub(crate) firearm_ads_changed: Option<unsafe extern "C" fn(*mut c_void, *const FirearmAdsChanged) -> i32>,
    pub(crate) player_healed: Option<unsafe extern "C" fn(*mut c_void, *const PlayerHealed) -> i32>,
    pub(crate) try_seal_empty_roster: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    pub(crate) before_damage: Option<unsafe extern "C" fn(*mut c_void, *const BeforeDamageInput, *mut BeforeDamageProposal) -> i32>,
    pub(crate) item_dropped: Option<unsafe extern "C" fn(*mut c_void, *const ItemDropped) -> i32>,
    pub(crate) generator_started: Option<unsafe extern "C" fn(*mut c_void, *const GeneratorStarted) -> i32>,
    pub(crate) generator_engaged: Option<unsafe extern "C" fn(*mut c_void, *const GeneratorEngaged) -> i32>,
    pub(crate) generator_unlocked: Option<unsafe extern "C" fn(*mut c_void, *const GeneratorUnlocked) -> i32>,
    pub(crate) generator_door_toggled: Option<unsafe extern "C" fn(*mut c_void, *const GeneratorDoorToggled) -> i32>,
    pub(crate) generator_activation_stopped: Option<unsafe extern "C" fn(*mut c_void, *const GeneratorActivationStopped) -> i32>,
    pub(crate) door_interacted: Option<unsafe extern "C" fn(*mut c_void, *const DoorInteracted) -> i32>,
    pub(crate) elevator_used: Option<unsafe extern "C" fn(*mut c_void, *const ElevatorUsed) -> i32>,
    pub(crate) locker_toggled: Option<unsafe extern "C" fn(*mut c_void, *const LockerToggled) -> i32>,
    pub(crate) round_started: Option<unsafe extern "C" fn(*mut c_void, *const RoundStarted) -> i32>,
    pub(crate) round_ended: Option<unsafe extern "C" fn(*mut c_void, *const RoundEnded) -> i32>,
    pub(crate) round_restarted: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    pub(crate) player_added: Option<unsafe extern "C" fn(*mut c_void, *const PlayerIdentityV1) -> i32>,
    pub(crate) player_joined: Option<unsafe extern "C" fn(*mut c_void, *const PlayerIdentityV1) -> i32>,
    pub(crate) scp914_activated: Option<unsafe extern "C" fn(*mut c_void, *const Scp914Activated) -> i32>,
    pub(crate) scp914_knob_changed: Option<unsafe extern "C" fn(*mut c_void, *const Scp914KnobChanged) -> i32>,
    pub(crate) scp914_cycle_completed: Option<unsafe extern "C" fn(*mut c_void, *const Scp914CycleCompleted) -> i32>,
    pub(crate) item_use_started: Option<unsafe extern "C" fn(*mut c_void, *const ItemUsePostV1) -> i32>,
    pub(crate) item_use_activated: Option<unsafe extern "C" fn(*mut c_void, *const ItemUsePostV1) -> i32>,
    pub(crate) item_use_cancelled: Option<unsafe extern "C" fn(*mut c_void, *const ItemUsePostV1) -> i32>,
    pub(crate) reload_started: Option<unsafe extern "C" fn(*mut c_void, *const ReloadPostV1) -> i32>,
    pub(crate) reload_completed: Option<unsafe extern "C" fn(*mut c_void, *const ReloadPostV1) -> i32>,
    pub(crate) reload_cancelled: Option<unsafe extern "C" fn(*mut c_void, *const ReloadPostV1) -> i32>,
    pub(crate) pocket_dimension_captured: Option<unsafe extern "C" fn(*mut c_void, *const PocketCapturePostV1) -> i32>,
    pub(crate) pocket_dimension_escaped: Option<unsafe extern "C" fn(*mut c_void, *const PlayerIdentityV1) -> i32>,
    pub(crate) pocket_dimension_failed: Option<unsafe extern "C" fn(*mut c_void, *const PlayerIdentityV1) -> i32>,
    pub(crate) connection_opening: Option<unsafe extern "C" fn(*mut c_void, *const ConnectionOpeningInput, *mut ConnectionOpeningProposal) -> i32>,
    pub(crate) item_selected: Option<unsafe extern "C" fn(*mut c_void, *const ItemSelectedPostV1) -> i32>,
    pub(crate) item_removed: Option<unsafe extern "C" fn(*mut c_void, *const ItemRemovedPostV1) -> i32>,
    pub(crate) attachment_changed: Option<unsafe extern "C" fn(*mut c_void, *const AttachmentChangedPostV1) -> i32>,
    pub(crate) item_use_completed: Option<unsafe extern "C" fn(*mut c_void, *const ItemUseCompletedV1, *const u8, *const u8) -> i32>,
    pub(crate) before_custom_effect_applied: Option<unsafe extern "C" fn(*mut c_void, *const PlayerIdentityV1, *const u8, i32, *mut CustomEffectProposal) -> i32>,
    pub(crate) warhead_started: Option<unsafe extern "C" fn(*mut c_void, *const WarheadStartedPostV1) -> i32>,
    pub(crate) warhead_detonated: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    pub(crate) warhead_cancelled: Option<unsafe extern "C" fn(*mut c_void, *const PlayerIdentityV1) -> i32>,
    pub(crate) warhead_lever_toggled: Option<unsafe extern "C" fn(*mut c_void, *const WarheadLeverPostV1) -> i32>,
    pub(crate) warhead_panel_unlocked: Option<unsafe extern "C" fn(*mut c_void, *const WarheadUnlockPostV1) -> i32>,
    pub(crate) intercom_usage_started: Option<unsafe extern "C" fn(*mut c_void, *const PlayerIdentityV1) -> i32>,
    pub(crate) intercom_usage_ended: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    pub(crate) custom_effect_applied: Option<unsafe extern "C" fn(*mut c_void, *const CustomEffectPostV1, *const u8) -> i32>,
    pub(crate) custom_effect_removed: Option<unsafe extern "C" fn(*mut c_void, *const CustomEffectPostV1, *const u8) -> i32>,
    pub(crate) role_change_completed: Option<unsafe extern "C" fn(*mut c_void, *const RoleChangedV1, *const u8) -> i32>,
    pub(crate) player_died: Option<unsafe extern "C" fn(*mut c_void, *const PlayerDiedV1) -> i32>,
    pub(crate) player_handcuffed: Option<unsafe extern "C" fn(*mut c_void, *const HandcuffedPostV1) -> i32>,
    pub(crate) player_handcuffs_removed: Option<unsafe extern "C" fn(*mut c_void, *const HandcuffsRemovedPostV1) -> i32>,
    pub(crate) effect_state_changed: Option<unsafe extern "C" fn(*mut c_void, *const StockEffectStateV1, *const u8) -> i32>,
    pub(crate) connection_opened: Option<unsafe extern "C" fn(*mut c_void, *const ConnectionStateV1) -> i32>,
    pub(crate) connection_closed: Option<unsafe extern "C" fn(*mut c_void, *const ConnectionStateV1) -> i32>,
    pub(crate) player_leaving: Option<unsafe extern "C" fn(*mut c_void, *const PlayerIdentityV1) -> i32>,
    pub(crate) ability_used: Option<unsafe extern "C" fn(*mut c_void, *const SessionAbilityUsedV1) -> i32>,
    pub(crate) tesla_shocked: Option<unsafe extern "C" fn(*mut c_void, *const SessionTeslaShockedV1) -> i32>,
    pub(crate) decontamination_phase_changed: Option<unsafe extern "C" fn(*mut c_void, *const SessionDecontaminationPhaseV1) -> i32>,
    pub(crate) player_escaped: Option<unsafe extern "C" fn(*mut c_void, *const PlayerEscapedPostV1) -> i32>,
    pub(crate) player_teleported: Option<unsafe extern "C" fn(*mut c_void, *const PlayerTeleportedPostV1) -> i32>,
    pub(crate) wave_spawned: Option<unsafe extern "C" fn(*mut c_void, *const WaveSpawnedPostV1) -> i32>,
    pub(crate) round_restart_requested: Option<unsafe extern "C" fn(*mut c_void, *const RoundRestartRequestedPostV1) -> i32>,
    pub(crate) waiting_for_players_entered: Option<unsafe extern "C" fn(*mut c_void, *const WaitingForPlayersEnteredV1) -> i32>,
    pub(crate) voice_channel_changed: Option<unsafe extern "C" fn(*mut c_void, *const VoiceChannelChangedPostV1) -> i32>,
    pub(crate) mute_flags_changed: Option<unsafe extern "C" fn(*mut c_void, *const MuteFlagsChangedPostV1) -> i32>,
    pub(crate) voice_started_transmitting: Option<unsafe extern "C" fn(*mut c_void, *const PlayerIdentityV1) -> i32>,
    pub(crate) shot_fired: Option<unsafe extern "C" fn(*mut c_void, *const ShotFiredPostV1) -> i32>,
    pub(crate) dry_fired: Option<unsafe extern "C" fn(*mut c_void, *const DryFiredPostV1) -> i32>,
    pub(crate) throwable_thrown: Option<unsafe extern "C" fn(*mut c_void, *const ThrowableThrownPostV1) -> i32>,
    pub(crate) grenade_exploded: Option<unsafe extern "C" fn(*mut c_void, *const GrenadeExplodedPostV1) -> i32>,
    pub(crate) landline_used: Option<unsafe extern "C" fn(*mut c_void, *const LandlineUsedPostV1) -> i32>,
    pub(crate) spectating_target_changed: Option<unsafe extern "C" fn(*mut c_void, *const SpectatingTargetChangedPostV1) -> i32>,
    pub(crate) before_role_change: Option<unsafe extern "C" fn(*mut c_void, *const PlayerIdentityV1, i32, *const u8, i32, *mut BeforeRoleChangeProposal) -> i32>,
    pub(crate) jailbird_attacked: Option<unsafe extern "C" fn(*mut c_void, *const JailbirdAttackedPostV1) -> i32>,
    pub(crate) jailbird_exploded: Option<unsafe extern "C" fn(*mut c_void, *const JailbirdExplodedPostV1) -> i32>,
    pub(crate) micro_hid_exploded: Option<unsafe extern "C" fn(*mut c_void, *const MicroHidExplodedPostV1) -> i32>,
    pub(crate) micro_hid_wind_down: Option<unsafe extern "C" fn(*mut c_void, *const MicroHidWindDownPostV1) -> i32>,
    pub(crate) cassie_announcement_queued: Option<unsafe extern "C" fn(*mut c_void, *const CassieAnnouncementQueuedPostV1, *const u8) -> i32>,
    pub(crate) radio_toggled: Option<unsafe extern "C" fn(*mut c_void, *const RadioToggledPostV1) -> i32>,
    pub(crate) scp049_resurrection_completed: Option<unsafe extern "C" fn(*mut c_void, *const Scp049ResurrectionPostV1) -> i32>,
    pub(crate) scp914_item_outcome: Option<unsafe extern "C" fn(*mut c_void, *const Scp914ItemOutcomePostV1, *const Scp914ItemOutcomeRowV1) -> i32>,
    pub(crate) admin_toy_interacted: Option<unsafe extern "C" fn(*mut c_void, *const AdminToyInteractedPostV1) -> i32>,
    pub(crate) audio_log_playback_started: Option<unsafe extern "C" fn(*mut c_void, *const AudioLogPlaybackStartedPostV1) -> i32>,
    pub(crate) custom_effect_ticked: Option<unsafe extern "C" fn(*mut c_void, *const CustomEffectPostV1, *const u8) -> i32>,
    pub(crate) before_damage_with_id: Option<unsafe extern "C" fn(*mut c_void, *const BeforeDamageInputV2, *mut BeforeDamageProposal) -> i32>,
    pub(crate) after_damage: Option<unsafe extern "C" fn(*mut c_void, *const AfterDamagePostV1) -> i32>,
}
const _: () = {
    assert!(core::mem::size_of::<Events>() == 688);
    assert!(core::mem::offset_of!(Events, item_picked_up) == 8);
    assert!(core::mem::offset_of!(Events, firearm_ads_changed) == 16);
    assert!(core::mem::offset_of!(Events, player_healed) == 24);
    assert!(core::mem::offset_of!(Events, try_seal_empty_roster) == 32);
    assert!(core::mem::offset_of!(Events, before_damage) == 40);
    assert!(core::mem::offset_of!(Events, item_dropped) == 48);
    assert!(core::mem::offset_of!(Events, generator_started) == 56);
    assert!(core::mem::offset_of!(Events, generator_engaged) == 64);
    assert!(core::mem::offset_of!(Events, generator_unlocked) == 72);
    assert!(core::mem::offset_of!(Events, generator_door_toggled) == 80);
    assert!(core::mem::offset_of!(Events, generator_activation_stopped) == 88);
    assert!(core::mem::offset_of!(Events, door_interacted) == 96);
    assert!(core::mem::offset_of!(Events, elevator_used) == 104);
    assert!(core::mem::offset_of!(Events, locker_toggled) == 112);
    assert!(core::mem::offset_of!(Events, round_started) == 120);
    assert!(core::mem::offset_of!(Events, round_ended) == 128);
    assert!(core::mem::offset_of!(Events, round_restarted) == 136);
    assert!(core::mem::offset_of!(Events, player_added) == 144);
    assert!(core::mem::offset_of!(Events, player_joined) == 152);
    assert!(core::mem::offset_of!(Events, scp914_activated) == 160);
    assert!(core::mem::offset_of!(Events, scp914_knob_changed) == 168);
    assert!(core::mem::offset_of!(Events, scp914_cycle_completed) == 176);
    assert!(core::mem::offset_of!(Events, item_use_started) == 184);
    assert!(core::mem::offset_of!(Events, item_use_activated) == 192);
    assert!(core::mem::offset_of!(Events, item_use_cancelled) == 200);
    assert!(core::mem::offset_of!(Events, reload_started) == 208);
    assert!(core::mem::offset_of!(Events, reload_completed) == 216);
    assert!(core::mem::offset_of!(Events, reload_cancelled) == 224);
    assert!(core::mem::offset_of!(Events, pocket_dimension_captured) == 232);
    assert!(core::mem::offset_of!(Events, pocket_dimension_escaped) == 240);
    assert!(core::mem::offset_of!(Events, pocket_dimension_failed) == 248);
    assert!(core::mem::offset_of!(Events, connection_opening) == 256);
    assert!(core::mem::offset_of!(Events, item_selected) == 264);
    assert!(core::mem::offset_of!(Events, item_removed) == 272);
    assert!(core::mem::offset_of!(Events, attachment_changed) == 280);
    assert!(core::mem::offset_of!(Events, item_use_completed) == 288);
    assert!(core::mem::offset_of!(Events, before_custom_effect_applied) == 296);
    assert!(core::mem::offset_of!(Events, warhead_started) == 304);
    assert!(core::mem::offset_of!(Events, warhead_detonated) == 312);
    assert!(core::mem::offset_of!(Events, warhead_cancelled) == 320);
    assert!(core::mem::offset_of!(Events, warhead_lever_toggled) == 328);
    assert!(core::mem::offset_of!(Events, warhead_panel_unlocked) == 336);
    assert!(core::mem::offset_of!(Events, intercom_usage_started) == 344);
    assert!(core::mem::offset_of!(Events, intercom_usage_ended) == 352);
    assert!(core::mem::offset_of!(Events, custom_effect_applied) == 360);
    assert!(core::mem::offset_of!(Events, custom_effect_removed) == 368);
    assert!(core::mem::offset_of!(Events, role_change_completed) == 376);
    assert!(core::mem::offset_of!(Events, player_died) == 384);
    assert!(core::mem::offset_of!(Events, player_handcuffed) == 392);
    assert!(core::mem::offset_of!(Events, player_handcuffs_removed) == 400);
    assert!(core::mem::offset_of!(Events, effect_state_changed) == 408);
    assert!(core::mem::offset_of!(Events, connection_opened) == 416);
    assert!(core::mem::offset_of!(Events, connection_closed) == 424);
    assert!(core::mem::offset_of!(Events, player_leaving) == 432);
    assert!(core::mem::offset_of!(Events, ability_used) == 440);
    assert!(core::mem::offset_of!(Events, tesla_shocked) == 448);
    assert!(core::mem::offset_of!(Events, decontamination_phase_changed) == 456);
    assert!(core::mem::offset_of!(Events, player_escaped) == 464);
    assert!(core::mem::offset_of!(Events, player_teleported) == 472);
    assert!(core::mem::offset_of!(Events, wave_spawned) == 480);
    assert!(core::mem::offset_of!(Events, round_restart_requested) == 488);
    assert!(core::mem::offset_of!(Events, waiting_for_players_entered) == 496);
    assert!(core::mem::offset_of!(Events, voice_channel_changed) == 504);
    assert!(core::mem::offset_of!(Events, mute_flags_changed) == 512);
    assert!(core::mem::offset_of!(Events, voice_started_transmitting) == 520);
    assert!(core::mem::offset_of!(Events, shot_fired) == 528);
    assert!(core::mem::offset_of!(Events, dry_fired) == 536);
    assert!(core::mem::offset_of!(Events, throwable_thrown) == 544);
    assert!(core::mem::offset_of!(Events, grenade_exploded) == 552);
    assert!(core::mem::offset_of!(Events, landline_used) == 560);
    assert!(core::mem::offset_of!(Events, spectating_target_changed) == 568);
    assert!(core::mem::offset_of!(Events, before_role_change) == 576);
    assert!(core::mem::offset_of!(Events, jailbird_attacked) == 584);
    assert!(core::mem::offset_of!(Events, jailbird_exploded) == 592);
    assert!(core::mem::offset_of!(Events, micro_hid_exploded) == 600);
    assert!(core::mem::offset_of!(Events, micro_hid_wind_down) == 608);
    assert!(core::mem::offset_of!(Events, cassie_announcement_queued) == 616);
    assert!(core::mem::offset_of!(Events, radio_toggled) == 624);
    assert!(core::mem::offset_of!(Events, scp049_resurrection_completed) == 632);
    assert!(core::mem::offset_of!(Events, scp914_item_outcome) == 640);
    assert!(core::mem::offset_of!(Events, admin_toy_interacted) == 648);
    assert!(core::mem::offset_of!(Events, audio_log_playback_started) == 656);
    assert!(core::mem::offset_of!(Events, custom_effect_ticked) == 664);
    assert!(core::mem::offset_of!(Events, before_damage_with_id) == 672);
    assert!(core::mem::offset_of!(Events, after_damage) == 680);
};
impl Events {
    pub(crate) fn has_required(&self) -> bool {
        self.item_picked_up.is_some()
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct Services {
    pub(crate) bytes: u32,
    pub(crate) major: u32,
    pub(crate) try_get_effective_view_position: Option<unsafe extern "C" fn(*mut c_void, EntityHandle, *mut Vec3f) -> i32>,
    pub(crate) set_event_interest_word: Option<unsafe extern "C" fn(*mut c_void, u32, u64) -> i32>,
    pub(crate) list_player_roster: Option<unsafe extern "C" fn(*mut c_void, *mut RosterRow, i32, *mut i32) -> i32>,
    pub(crate) list_rooms: Option<unsafe extern "C" fn(*mut c_void, *mut RoomRow, i32, *mut i32) -> i32>,
    pub(crate) list_doors: Option<unsafe extern "C" fn(*mut c_void, *mut DoorRow, i32, *mut i32) -> i32>,
    pub(crate) list_pickups: Option<unsafe extern "C" fn(*mut c_void, *mut PickupRow, i32, *mut i32) -> i32>,
    pub(crate) resolve_command_sender: Option<unsafe extern "C" fn(*mut c_void, i32, u64, *mut CommandSenderRow) -> i32>,
}
const _: () = {
    assert!(core::mem::size_of::<Services>() == 64);
    assert!(core::mem::offset_of!(Services, try_get_effective_view_position) == 8);
    assert!(core::mem::offset_of!(Services, set_event_interest_word) == 16);
    assert!(core::mem::offset_of!(Services, list_player_roster) == 24);
    assert!(core::mem::offset_of!(Services, list_rooms) == 32);
    assert!(core::mem::offset_of!(Services, list_doors) == 40);
    assert!(core::mem::offset_of!(Services, list_pickups) == 48);
    assert!(core::mem::offset_of!(Services, resolve_command_sender) == 56);
};
impl Services {
    pub(crate) fn has_required(&self) -> bool {
        true
    }
}

impl Events {
    pub(crate) fn has_custom_effect_tick_offer(&self) -> bool {
        self.bytes >= 672
            && self.custom_effect_ticked.is_some()
    }
    pub(crate) fn has_facility_props_post_offer(&self) -> bool {
        self.bytes >= 664
            && self.admin_toy_interacted.is_some()
            && self.audio_log_playback_started.is_some()
    }
    pub(crate) fn has_scp049_resurrection_post_offer(&self) -> bool {
        self.bytes >= 640
            && self.scp049_resurrection_completed.is_some()
    }
    pub(crate) fn has_scp914_item_outcome_offer(&self) -> bool {
        self.bytes >= 648
            && self.scp914_item_outcome.is_some()
    }
    pub(crate) fn has_cassie_radio_post_offer(&self) -> bool {
        self.bytes >= 632
            && self.cassie_announcement_queued.is_some()
            && self.radio_toggled.is_some()
    }
    pub(crate) fn has_stock_item_post_offer(&self) -> bool {
        self.bytes >= 616
            && self.jailbird_attacked.is_some()
            && self.jailbird_exploded.is_some()
            && self.micro_hid_exploded.is_some()
            && self.micro_hid_wind_down.is_some()
    }
    pub(crate) fn has_firearm_fire_post_offer(&self) -> bool {
        self.bytes >= 544
            && self.shot_fired.is_some()
            && self.dry_fired.is_some()
    }
    pub(crate) fn has_thrown_grenade_post_offer(&self) -> bool {
        self.bytes >= 560
            && self.throwable_thrown.is_some()
            && self.grenade_exploded.is_some()
    }
    pub(crate) fn has_local_observations_post_offer(&self) -> bool {
        self.bytes >= 576
            && self.landline_used.is_some()
            && self.spectating_target_changed.is_some()
    }
    pub(crate) fn has_voice_observations_offer(&self) -> bool {
        self.bytes >= 528
            && self.voice_channel_changed.is_some()
            && self.mute_flags_changed.is_some()
            && self.voice_started_transmitting.is_some()
    }
    pub(crate) fn has_round_observations_offer(&self) -> bool {
        self.bytes >= 504
            && self.wave_spawned.is_some()
            && self.round_restart_requested.is_some()
            && self.waiting_for_players_entered.is_some()
    }
    pub(crate) fn has_player_transitions_offer(&self) -> bool {
        self.bytes >= 480
            && self.player_escaped.is_some()
            && self.player_teleported.is_some()
    }
    pub(crate) fn has_session_observations_offer(&self) -> bool {
        self.bytes >= 464
            && self.ability_used.is_some()
            && self.tesla_shocked.is_some()
            && self.decontamination_phase_changed.is_some()
    }
    pub(crate) fn has_player_leaving_offer(&self) -> bool {
        self.bytes >= 440
            && self.player_leaving.is_some()
    }
    pub(crate) fn has_connection_state_post_offer(&self) -> bool {
        self.bytes >= 432
            && self.connection_opened.is_some()
            && self.connection_closed.is_some()
    }
    pub(crate) fn has_stock_effect_state_offer(&self) -> bool {
        self.bytes >= 416
            && self.effect_state_changed.is_some()
    }
    pub(crate) fn has_handcuff_post_offer(&self) -> bool {
        self.bytes >= 408
            && self.player_handcuffed.is_some()
            && self.player_handcuffs_removed.is_some()
    }
    pub(crate) fn has_player_outcome_post_offer(&self) -> bool {
        self.bytes >= 392
            && self.role_change_completed.is_some()
            && self.player_died.is_some()
    }
    pub(crate) fn has_custom_effect_post_offer(&self) -> bool {
        self.bytes >= 376
            && self.custom_effect_applied.is_some()
            && self.custom_effect_removed.is_some()
    }
    pub(crate) fn has_generator_offer(&self) -> bool {
        self.bytes >= 96
            && self.generator_started.is_some()
            && self.generator_engaged.is_some()
            && self.generator_unlocked.is_some()
            && self.generator_door_toggled.is_some()
            && self.generator_activation_stopped.is_some()
    }
    pub(crate) fn has_facility_offer(&self) -> bool {
        self.bytes >= 120
            && self.door_interacted.is_some()
            && self.elevator_used.is_some()
            && self.locker_toggled.is_some()
    }
    pub(crate) fn has_round_offer(&self) -> bool {
        self.bytes >= 144
            && self.round_started.is_some()
            && self.round_ended.is_some()
            && self.round_restarted.is_some()
    }
    pub(crate) fn has_arrival_offer(&self) -> bool {
        self.bytes >= 160
            && self.player_added.is_some()
            && self.player_joined.is_some()
    }
    pub(crate) fn has_intercom_post_offer(&self) -> bool {
        self.bytes >= 360
            && self.intercom_usage_started.is_some()
            && self.intercom_usage_ended.is_some()
    }
    pub(crate) fn has_warhead_post_offer(&self) -> bool {
        self.bytes >= 344
            && self.warhead_started.is_some()
            && self.warhead_detonated.is_some()
            && self.warhead_cancelled.is_some()
            && self.warhead_lever_toggled.is_some()
            && self.warhead_panel_unlocked.is_some()
    }
    pub(crate) fn has_item_use_completed_offer(&self) -> bool {
        self.bytes >= 296
            && self.item_use_completed.is_some()
    }
    pub(crate) fn has_inventory_state_post_offer(&self) -> bool {
        self.bytes >= 288
            && self.item_selected.is_some()
            && self.item_removed.is_some()
            && self.attachment_changed.is_some()
    }
    pub(crate) fn has_pocket_post_offer(&self) -> bool {
        self.bytes >= 256
            && self.pocket_dimension_captured.is_some()
            && self.pocket_dimension_escaped.is_some()
            && self.pocket_dimension_failed.is_some()
    }
    pub(crate) fn has_item_lifecycle_post_offer(&self) -> bool {
        self.bytes >= 232
            && self.item_use_started.is_some()
            && self.item_use_activated.is_some()
            && self.item_use_cancelled.is_some()
            && self.reload_started.is_some()
            && self.reload_completed.is_some()
            && self.reload_cancelled.is_some()
    }
    pub(crate) fn has_scp914_post_offer(&self) -> bool {
        self.bytes >= 184
            && self.scp914_activated.is_some()
            && self.scp914_knob_changed.is_some()
            && self.scp914_cycle_completed.is_some()
    }
}
