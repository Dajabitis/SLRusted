//! Direct synchronous managed plugin dispatch. Game state is never passed across this ABI.
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::thread::ThreadId;

use netcorehost::{hostfxr::ManagedFunction, pdcstr};
use sl_plugin_api::{
    AbilityUsed, AdminToyInteracted, AttachmentChanged, AudioLogPlaybackStarted,
    BeforeCustomEffectApplied, BeforeDamage, BeforeRoleChange, Cancellable,
    CassieAnnouncementQueued, ConnectionClosed, ConnectionOpened, ConnectionOpening,
    CustomEffectApplied, CustomEffectRemoved, CustomEffectTicked, DecontaminationPhaseChanged,
    DoorInteracted, DryFired, EffectStateChanged, ElevatorUsed, EventBus,
    GeneratorActivationStopped, GeneratorDoorToggled, GeneratorEngaged, GeneratorStarted,
    GeneratorUnlocked, GrenadeExploded, IntercomUsageEnded, IntercomUsageStarted, ItemDropped,
    ItemPickedUp, ItemRemoved, ItemSelected, ItemUseActivated, ItemUseCancelled, ItemUseCompleted,
    ItemUseStarted, JailbirdAttacked, JailbirdExploded, LandlineUsed, LockerToggled,
    MicroHidExploded, MicroHidWindDown, MuteFlagsChanged, PlayerAdded, PlayerDied, PlayerEscaped,
    PlayerHandcuffed, PlayerHandcuffsRemoved, PlayerHealed, PlayerJoined, PlayerLeaving,
    PlayerTeleported, PluginCommandAttempt, PluginCommandListRequest, PocketDimensionCaptured,
    PocketDimensionEscaped, PocketDimensionFailed, RadioToggled, RegistrationExhausted,
    ReloadCancelled, ReloadCompleted, ReloadStarted, RoleChangeCompleted, RoundEnded,
    RoundRestartRequested, RoundRestarted, RoundStarted, Scp914Activated, Scp914CycleCompleted,
    Scp914KnobChanged, ShotFired, SpectatingTargetChanged, TeslaShocked, ThrowableThrown,
    VoiceChannelChanged, VoiceStartedTransmitting, WaitingForPlayersEntered, WarheadCancelled,
    WarheadDetonated, WarheadLeverToggled, WarheadPanelUnlocked, WarheadStarted, WaveSpawned,
};

mod damage_patch;
mod firearm_ads_event;
mod medkit_activation;
mod medkit_start_admission;
mod player_view;
mod private_point_light;
mod scp049_event;
mod scp914_event;
pub use player_view::{PlayerViewApiV1, PlayerViewPositionV1};
pub use private_point_light::{PointLightHandleV1, PointLightStateV1, PrivatePointLightApiV1};

use crate::cost::{self, CostRegistry, CostSnapshot};
use crate::{MANAGED_ABI_VERSION, Version, managed_loader};

#[repr(C)]
struct NativeDamage {
    victim: i32,
    attacker: i32,
    has_attacker: i32,
    cancelled: i32,
    damage: f64,
    kind_tag: i32,
    translation: i32,
    attacker_net_id: u32,
    attacker_player_id: i32,
    attacker_incarnation: u64,
    victim_net_id: u32,
    victim_player_id: i32,
    victim_incarnation: u64,
    victim_role: i32,
    victim_is_scp: i32,
    victim_god_mode: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct NativePlayerDied {
    connection_id: i32,
    net_id: u32,
    player_id: i32,
    incarnation: u64,
    attacker: i32,
    has_attacker: i32,
    kind_tag: i32,
    translation: i32,
    damage: f64,
    attacker_net_id: u32,
    attacker_player_id: i32,
    attacker_incarnation: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct NativePlayerHealed {
    connection_id: i32,
    net_id: u32,
    player_id: i32,
    incarnation: u64,
    amount: f32,
    health_after: f32,
}

#[repr(C)]
struct NativeEffectStateChanged {
    connection_id: i32,
    net_id: u32,
    player_id: i32,
    incarnation: u64,
    name_ptr: *const u8,
    name_len: i32,
    intensity: i32,
    enabled: i32,
}

// Managed exports use CallConvCdecl. The loader's ManagedFunction requires
// Abi::System fn pointers; on the supported x86-64 targets System is exactly
// the Cdecl/Win64 convention those exports use.
type ManagedAbiFingerprint = unsafe extern "system" fn(*mut u8, i32, *mut i32) -> i32;
#[repr(C)]
#[derive(Clone, Copy)]
struct NativeItemEvent {
    connection_id: i32,
    net_id: u32,
    player_id: i32,
    incarnation: u64,
    serial: u32,
    item_type: i32,
    pickup_net_id: u32,
    previous_serial: u32,
    previous_type: i32,
    source: i32,
    from_locker: i32,
    reason: i32,
    cause: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct NativeConsumedCustomItem {
    type_generation: u64,
    generation: u64,
    type_ptr: *const u8,
    state_ptr: *const u8,
    type_len: i32,
    state_len: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct NativeItemUse {
    connection_id: i32,
    net_id: u32,
    player_id: i32,
    incarnation: u64,
    serial: u32,
    item_type: i32,
    custom: *const NativeConsumedCustomItem,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct NativeShotFired {
    connection_id: i32,
    net_id: u32,
    player_id: i32,
    incarnation: u64,
    serial: u32,
    item_type: i32,
    ammo_type: i32,
    bullets: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct NativeAttachmentChanged {
    connection_id: i32,
    net_id: u32,
    player_id: i32,
    incarnation: u64,
    serial: u32,
    item_type: i32,
    old_code: u32,
    new_code: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct NativeReloadEvent {
    connection_id: i32,
    net_id: u32,
    player_id: i32,
    incarnation: u64,
    serial: u32,
    item_type: i32,
    unloading: i32,
}

type ManagedReloadEvent = unsafe extern "system" fn(*const NativeReloadEvent) -> i32;
#[repr(C)]
#[derive(Clone, Copy)]
struct NativeWorldEvent {
    connection_id: i32,
    net_id: u32,
    player_id: i32,
    incarnation: u64,
    target_net_id: u32,
    collider_id: i32,
    chamber: u32,
    opened: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct NativeRoundEvent {
    players_spawned: i32,
    winner: i32,
    wave: i32,
    spawned: i32,
    automatic: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct NativeAbilityUsed {
    connection_id: i32,
    net_id: u32,
    player_id: i32,
    incarnation: u64,
    role: i32,
    ability_index: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct NativeDecontaminationPhase {
    phase_index: i32,
    elapsed: f32,
}

type ManagedDecontaminationPhase =
    unsafe extern "system" fn(*const NativeDecontaminationPhase) -> i32;
#[repr(C)]
#[derive(Clone, Copy)]
struct NativePlayerEscaped {
    connection_id: i32,
    net_id: u32,
    player_id: i32,
    incarnation: u64,
    scenario: i32,
    new_role: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct NativePlayerTeleported {
    connection_id: i32,
    net_id: u32,
    player_id: i32,
    incarnation: u64,
    from_x: f32,
    from_y: f32,
    from_z: f32,
    to_x: f32,
    to_y: f32,
    to_z: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct NativePocketDimension {
    connection_id: i32,
    net_id: u32,
    player_id: i32,
    incarnation: u64,
    attacker_connection_id: i32,
    attacker_net_id: u32,
    attacker_player_id: i32,
    attacker_incarnation: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct NativeThrowableThrown {
    connection_id: i32,
    net_id: u32,
    player_id: i32,
    incarnation: u64,
    serial: u32,
    item_type: i32,
    projectile_net_id: u32,
    full: i32,
    cooked: i32,
}

type ManagedPlayerEscaped = unsafe extern "system" fn(*const NativePlayerEscaped) -> i32;
type ManagedPlayerTeleported = unsafe extern "system" fn(*const NativePlayerTeleported) -> i32;
type ManagedPocketDimension = unsafe extern "system" fn(*const NativePocketDimension) -> i32;
type ManagedThrowableThrown = unsafe extern "system" fn(*const NativeThrowableThrown) -> i32;
#[repr(C)]
struct NativeCassieQueued {
    content_ptr: *const u8,
    content_len: i32,
    background: i32,
    subtitles_mode: i32,
    priority: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct NativeSpectatingTargetChanged {
    connection_id: i32,
    net_id: u32,
    player_id: i32,
    incarnation: u64,
    previous_target_net_id: u32,
    new_target_net_id: u32,
    new_target_connection_id: i32,
    new_target_player_id: i32,
    new_target_incarnation: u64,
    previous_target_connection_id: i32,
    previous_target_player_id: i32,
    previous_target_incarnation: u64,
}

type ManagedCassieQueued = unsafe extern "system" fn(*const NativeCassieQueued) -> i32;
type ManagedSpectatingTargetChanged =
    unsafe extern "system" fn(*const NativeSpectatingTargetChanged) -> i32;
#[repr(C)]
#[derive(Clone, Copy)]
struct NativeGrenadeExploded {
    attacker_connection_id: i32,
    attacker_net_id: u32,
    attacker_player_id: i32,
    attacker_incarnation: u64,
    position_x: f32,
    position_y: f32,
    position_z: f32,
}

type ManagedGrenadeExploded = unsafe extern "system" fn(*const NativeGrenadeExploded) -> i32;
#[repr(C)]
#[derive(Clone, Copy)]
struct NativeJailbirdAttacked {
    connection_id: i32,
    net_id: u32,
    player_id: i32,
    incarnation: u64,
    serial: u32,
    charged: i32,
    hit_player: i32,
    damage: f32,
}

type ManagedJailbirdAttacked = unsafe extern "system" fn(*const NativeJailbirdAttacked) -> i32;
#[repr(C)]
struct NativeCustomEffectBefore {
    connection_id: i32,
    net_id: u32,
    player_id: i32,
    incarnation: u64,
    type_ptr: *const u8,
    type_len: i32,
    intensity: f32,
    duration: f32,
    heal_per_sec: f32,
    cancelled: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct NativeCustomEffect {
    connection_id: i32,
    net_id: u32,
    player_id: i32,
    incarnation: u64,
    type_ptr: *const u8,
    type_len: i32,
    generation: u64,
    intensity: f32,
    remaining: f32,
    cause: i32,
}

type ManagedCustomEffectBefore = unsafe extern "system" fn(*mut NativeCustomEffectBefore) -> i32;
type ManagedCustomEffect = unsafe extern "system" fn(*const NativeCustomEffect) -> i32;
type ManagedAbilityUsed = unsafe extern "system" fn(*const NativeAbilityUsed) -> i32;
type ManagedRoundEvent = unsafe extern "system" fn(*const NativeRoundEvent) -> i32;
type ManagedWaitingForPlayersEntered = unsafe extern "system" fn(scene_id: u64) -> i32;
type ManagedWorldEvent = unsafe extern "system" fn(*const NativeWorldEvent) -> i32;
type ManagedShotFired = unsafe extern "system" fn(*const NativeShotFired) -> i32;
type ManagedAttachmentChanged = unsafe extern "system" fn(*const NativeAttachmentChanged) -> i32;
type ManagedItemEvent = unsafe extern "system" fn(*const NativeItemEvent) -> i32;
type ManagedItemUse = unsafe extern "system" fn(*const NativeItemUse) -> i32;
type ManagedPlayerDied = unsafe extern "system" fn(*const NativePlayerDied) -> i32;
type ManagedPlayerHealed = unsafe extern "system" fn(*const NativePlayerHealed) -> i32;
type ManagedEffectStateChanged = unsafe extern "system" fn(*const NativeEffectStateChanged) -> i32;

#[repr(C)]
struct NativeConnectionOpening {
    connection_id: i32,
    cancelled: i32,
}

type Start = unsafe extern "C" fn() -> i32;
type ManagedStart = unsafe extern "system" fn() -> i32;
type Command = unsafe extern "C" fn(i32, *const u8, i32) -> i32;
type CommandText = unsafe extern "C" fn(i32, *const u8, i32, *mut u8, i32, *mut i32) -> i32;
type ManagedCommand = unsafe extern "system" fn(i32, *const u8, i32) -> i32;
type ManagedCommandText =
    unsafe extern "system" fn(i32, *const u8, i32, *mut u8, i32, *mut i32) -> i32;
type Player = unsafe extern "C" fn(i32, i32, u32, i32, u64) -> i32;
type ManagedPlayer = unsafe extern "system" fn(i32, i32, u32, i32, u64) -> i32;
/// Copied role-change values passed by pointer: the managed-function trait used by the
/// host loader supports at most six arguments, and a struct keeps the call borrow-scoped.
#[repr(C)]
#[derive(Clone, Copy)]
struct NativeRoleChanged {
    connection_id: i32,
    net_id: u32,
    player_id: i32,
    previous_role: i32,
    new_role: i32,
    flags: u32,
    incarnation: u64,
    reason_ptr: *const u8,
    reason_len: i32,
}

/// Borrowed strings plus caller-owned response buffer for one plugin command call.
/// The handler runs exactly once inside the call; responses longer than the buffer
/// are truncated by the managed side and reported with their actual length.
#[repr(C)]
struct NativePluginCommand {
    name_ptr: *const u8,
    name_len: i32,
    args_ptr: *const u8,
    args_len: i32,
    sender_kind: i32,
    connection_id: i32,
    incarnation: u64,
    handled: *mut i32,
    response_ptr: *mut u8,
    response_cap: i32,
    response_len: *mut i32,
    /// Sender effective permission mask (mode 0 enforcement happens host-side in
    /// phase 1; the mask travels for logging/future checks).
    permissions: u64,
    /// 0 = execute, 1 = permission query (response carries the required permission
    /// name, handled reports whether a plugin claims the name at all).
    mode: i32,
}

type ManagedPluginCommand = unsafe extern "system" fn(*const NativePluginCommand) -> i32;

/// Mutable role-change decision passed by pointer (staged copy in, verdict out).
#[repr(C)]
#[derive(Clone, Copy)]
struct NativeBeforeRoleChange {
    connection_id: i32,
    net_id: u32,
    player_id: i32,
    previous_role: i32,
    new_role: i32,
    flags: u32,
    incarnation: u64,
    reason_ptr: *const u8,
    reason_len: i32,
    cancelled: i32,
}

type ManagedBeforeRoleChange = unsafe extern "system" fn(*mut NativeBeforeRoleChange) -> i32;

type RoleChanged = unsafe extern "C" fn(*const NativeRoleChanged) -> i32;
type ManagedRoleChanged = unsafe extern "system" fn(*const NativeRoleChanged) -> i32;
type Connection = unsafe extern "C" fn(i32, i32) -> i32;
type ManagedConnection = unsafe extern "system" fn(i32, i32) -> i32;
type ConnectionOpeningFn = unsafe extern "C" fn(*mut NativeConnectionOpening) -> i32;
type ManagedConnectionOpening = unsafe extern "system" fn(*mut NativeConnectionOpening) -> i32;
type Damage = unsafe extern "C" fn(*mut NativeDamage) -> i32;
type ManagedDamage = unsafe extern "system" fn(*mut NativeDamage) -> i32;
type SetDispatch = unsafe extern "C" fn(*const (), *const (), *const ()) -> i32;
/// Base Game API table version. The managed side rejects a mismatched version or
/// table size before publishing, so a skewed host/SDK pair fails instead of
/// reading function pointers out of bounds.
pub const GAME_API_TABLE_VERSION: u32 = 1;

type SetGameApiFn = unsafe extern "C" fn(u32, u32, *const GameApi) -> i32;
type ManagedSetGameApi = unsafe extern "system" fn(u32, u32, *const GameApi) -> i32;

/// Opaque token plus a native function pointer; managed code never receives a Rust data pointer.
pub type CostSinkFn = unsafe extern "C" fn(usize, *const u8, i32, *const u8, i32, u64);
type SetCostSink = unsafe extern "C" fn(usize, CostSinkFn) -> i32;
type ManagedSetCostSink = unsafe extern "system" fn(usize, CostSinkFn) -> i32;

/// Managed interest bit: any loaded plugin overrides the damage virtual.
pub const INTEREST_DAMAGE: u64 = 1;
/// Managed interest bit: any loaded plugin handles before-role-change.
pub const INTEREST_BEFORE_ROLE: u64 = 2;
pub const INTEREST_PLAYER_DIED: u64 = 4;
pub const INTEREST_PLAYER_HEALED: u64 = 8;
pub const INTEREST_EFFECT_CHANGED: u64 = 16;
pub const INTEREST_ITEM_PICKED_UP: u64 = 32;
pub const INTEREST_ITEM_DROPPED: u64 = 64;
pub const INTEREST_ITEM_SELECTED: u64 = 128;
pub const INTEREST_ITEM_REMOVED: u64 = 256;
pub const INTEREST_ITEM_USE: u64 = 512;
pub const INTEREST_SHOT_FIRED: u64 = 1024;
pub const INTEREST_ATTACHMENT_CHANGED: u64 = 2048;
pub const INTEREST_RELOAD: u64 = 4096;
pub const INTEREST_DOOR: u64 = 8192;
pub const INTEREST_ELEVATOR: u64 = 16384;
pub const INTEREST_LOCKER: u64 = 32768;
pub const INTEREST_ROUND_STARTED: u64 = 65536;
pub const INTEREST_ROUND_ENDED: u64 = 131072;
pub const INTEREST_WAVE_SPAWNED: u64 = 262144;
pub const INTEREST_WARHEAD: u64 = 524288;
pub const INTEREST_ABILITY_USED: u64 = 1048576;
pub const INTEREST_GENERATOR_STARTED: u64 = 2097152;
pub const INTEREST_GENERATOR_ENGAGED: u64 = 4194304;
pub const INTEREST_TESLA_SHOCKED: u64 = 8388608;
pub const INTEREST_DECONTAMINATION_PHASE: u64 = 16777216;
pub const INTEREST_PLAYER_ESCAPED: u64 = 33554432;
pub const INTEREST_PLAYER_TELEPORTED: u64 = 67108864;
pub const INTEREST_ADMIN_TOY: u64 = 134217728;
pub const INTEREST_LANDLINE_USED: u64 = 268435456;
pub const INTEREST_POCKET_CAPTURED: u64 = 536870912;
pub const INTEREST_POCKET_ESCAPED: u64 = 1073741824;
pub const INTEREST_POCKET_FAILED: u64 = 2147483648;
pub const INTEREST_INTERCOM_STARTED: u64 = 4294967296;
pub const INTEREST_INTERCOM_ENDED: u64 = 8589934592;
pub const INTEREST_SCP914_ACTIVATED: u64 = 17179869184;
pub const INTEREST_THROWABLE: u64 = 34359738368;
pub const INTEREST_WARHEAD_CANCELLED: u64 = 68719476736;
pub const INTEREST_PLAYER_HANDCUFFED: u64 = 137438953472;
pub const INTEREST_PLAYER_HANDCUFFS_REMOVED: u64 = 274877906944;
pub const INTEREST_CASSIE_QUEUED: u64 = 549755813888;
pub const INTEREST_SPECTATING_CHANGED: u64 = 1099511627776;
pub const INTEREST_RADIO_TOGGLED: u64 = 2199023255552;
pub const INTEREST_WARHEAD_LEVER: u64 = 4398046511104;
pub const INTEREST_GENERATOR_UNLOCKED: u64 = 8796093022208;
pub const INTEREST_GENERATOR_DOOR: u64 = 17592186044416;
pub const INTEREST_GENERATOR_STOPPED: u64 = 35184372088832;
pub const INTEREST_VOICE_CHANNEL: u64 = 70368744177664;
pub const INTEREST_MUTE_FLAGS: u64 = 140737488355328;
pub const INTEREST_ROUND_RESTART_REQUESTED: u64 = 281474976710656;
pub const INTEREST_ROUND_RESTARTED: u64 = 562949953421312;
pub const INTEREST_SCP914_KNOB: u64 = 1125899906842624;
pub const INTEREST_GRENADE_EXPLODED: u64 = 2251799813685248;
pub const INTEREST_JAILBIRD_ATTACKED: u64 = 4503599627370496;
pub const INTEREST_JAILBIRD_EXPLODED: u64 = 9007199254740992;
pub const INTEREST_SCP914_CYCLE_COMPLETED: u64 = 18014398509481984;
pub const INTEREST_WARHEAD_PANEL_UNLOCKED: u64 = 36028797018963968;
pub const INTEREST_VOICE_STARTED: u64 = 72057594037927936;
pub const INTEREST_DRY_FIRED: u64 = 144115188075855872;
pub const INTEREST_MICROHID_EXPLODED: u64 = 288230376151711744;
pub const INTEREST_MICROHID_WIND_DOWN: u64 = 576460752303423488;
pub const INTEREST_CUSTOM_EFFECT_BEFORE: u64 = 1152921504606846976;
pub const INTEREST_CUSTOM_EFFECT_APPLIED: u64 = 2305843009213693952;
pub const INTEREST_CUSTOM_EFFECT_REMOVED: u64 = 4611686018427387904;
pub const INTEREST_CUSTOM_EFFECT_TICKED: u64 = 9223372036854775808;
/// `ItemType.MicroHID` schema value (15.0, `inventory::item::MICRO_HID`).
const MICRO_HID_ITEM_TYPE: i32 = 16;
/// `Scp079Generator` collider ids: DOOR=0, SWITCH=1, CANCEL_BUTTON=2.
const GENERATOR_SWITCH_COLLIDER: i32 = 1;
const GENERATOR_CANCEL_COLLIDER: i32 = 2;
/// `ItemType.Jailbird` schema value (15.0, `inventory::item::JAILBIRD`).
const JAILBIRD_ITEM_TYPE: i32 = 50;

fn production_jailbird_item_type() -> i32 {
    JAILBIRD_ITEM_TYPE
}
pub const INTEREST_BITS: usize = 512;
pub const INTEREST_WORDS: usize = INTEREST_BITS / 64;
static EVENT_INTEREST_512: [std::sync::atomic::AtomicU64; INTEREST_WORDS] =
    [const { std::sync::atomic::AtomicU64::new(0) }; INTEREST_WORDS];
type InterestSink512Fn = unsafe extern "C" fn(*mut (), *const u64, u32);
type SetEventInterest512 = unsafe extern "C" fn(*mut (), InterestSink512Fn) -> i32;
unsafe extern "C" fn interest_sink512(ctx: *mut (), words: *const u64, count: u32) {
    // SAFETY: ctx is the address of EVENT_INTEREST_512, registered by Host::start;
    // the caller guarantees `count` readable words (or a null/short buffer).
    unsafe {
        let arr = &*(ctx as *const [std::sync::atomic::AtomicU64; INTEREST_WORDS]);
        for (i, slot) in arr.iter().enumerate() {
            let value = if (i as u32) < count && !words.is_null() {
                *words.add(i)
            } else {
                0
            };
            slot.store(value, Ordering::Relaxed);
        }
    }
}
fn clear_interest512() {
    for slot in &EVENT_INTEREST_512 {
        slot.store(0, Ordering::Relaxed);
    }
}

unsafe extern "C" fn interest_sink(ctx: *mut (), interest: u64) {
    // SAFETY: ctx is the address of EVENT_INTEREST, registered by Host::start.
    unsafe {
        (*(ctx as *const std::sync::atomic::AtomicU64)).store(interest, Ordering::Relaxed);
    }
}

type InterestSinkFn = unsafe extern "C" fn(*mut (), u64);
type SetEventInterest = unsafe extern "C" fn(*mut (), InterestSinkFn) -> i32;

extern "C" fn no_cost_sink(
    _token: usize,
    _plugin: *const u8,
    _plugin_len: i32,
    _operation: *const u8,
    _operation_len: i32,
    _elapsed_ns: u64,
) {
}

pub type ServiceCallFn = unsafe extern "C" fn(
    *mut (),
    u64,
    *const u8,
    i32,
    u32,
    *const u8,
    i32,
    *const u8,
    i32,
    *mut u8,
    i32,
    *mut i32,
) -> i32;

pub type ServiceDrainFn = unsafe extern "C" fn(*mut (), u64, *mut u8, i32, *mut i32) -> i32;

#[repr(C)]
pub struct ManagedServiceCallArgs {
    pub service_ptr: *const u8,
    pub service_len: i32,
    pub version: u32,
    pub method_ptr: *const u8,
    pub method_len: i32,
    pub args_ptr: *const u8,
    pub args_len: i32,
    pub out_ptr: *mut u8,
    pub out_len: i32,
    pub out_written: *mut i32,
}

type ManagedManagedServiceCall = unsafe extern "system" fn(*mut ManagedServiceCallArgs) -> i32;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Handle {
    pub id: u32,
    pub generation: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct PlayerInfo {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub exists: i32,
}

pub type GamePlayerInfoFn = unsafe extern "C" fn(*mut (), Handle, *mut PlayerInfo) -> i32;
pub type GamePlayerHealthFn = unsafe extern "C" fn(*mut (), Handle, *mut f32) -> i32;
pub type GamePlayerSetHealthFn = unsafe extern "C" fn(*mut (), Handle, f32) -> i32;
pub type GameObjectExistsFn = unsafe extern "C" fn(*mut (), Handle, *mut i32) -> i32;
pub type GamePlayerHandleFn = unsafe extern "C" fn(*mut (), i32, *mut Handle) -> i32;
pub type GameObjectHandleFn = unsafe extern "C" fn(*mut (), u32, *mut Handle) -> i32;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GameApi {
    pub ctx: *mut (),
    pub player_info: GamePlayerInfoFn,
    pub player_get_health: GamePlayerHealthFn,
    pub player_set_health: GamePlayerSetHealthFn,
    pub object_exists: GameObjectExistsFn,
    pub player_handle: GamePlayerHandleFn,
    pub object_handle: GameObjectHandleFn,
}

// The base table has no append-only tail. Pin its slots independently of size.
const _: () = {
    assert!(std::mem::offset_of!(GameApi, ctx) == 0);
    assert!(std::mem::offset_of!(GameApi, player_info) == std::mem::size_of::<usize>());
    assert!(std::mem::offset_of!(GameApi, player_get_health) == 2 * std::mem::size_of::<usize>());
    assert!(std::mem::offset_of!(GameApi, player_set_health) == 3 * std::mem::size_of::<usize>());
    assert!(std::mem::offset_of!(GameApi, object_exists) == 4 * std::mem::size_of::<usize>());
    assert!(std::mem::offset_of!(GameApi, player_handle) == 5 * std::mem::size_of::<usize>());
    assert!(std::mem::offset_of!(GameApi, object_handle) == 6 * std::mem::size_of::<usize>());
};

/// Additive player API, independently versioned from the base managed ABI (2).
pub const PLAYER_API_VERSION: u32 = 1;
pub const PLAYER_API_MAX_ENTRIES: i32 = 4096;
pub const PLAYER_API_MAX_TEXT: i32 = 16384;

macro_rules! game_records {
    ($($name:ident { $(pub $field:ident: $ty:ty,)* })*) => {
        $(
            #[repr(C)]
            #[derive(Clone, Copy, Debug, Default)]
            pub struct $name { $(pub $field: $ty,)* }
        )*
    };
}

include!("abi_records.rs");

/// Buffer calls: null output + capacity 0 queries required count; status 4 means
/// insufficient capacity (no partial copy); status 0 writes the actual count.
/// The base GameApi context token is passed to every function.
macro_rules! game_tables {
    ($($name:ident { $(pub $field:ident: $ty:ty,)* })*) => {
        $(
            #[repr(C)]
            #[derive(Clone, Copy)]
            pub struct $name { $(pub $field: $ty,)* }
        )*
    };
}

include!("abi_tables.rs");

// Use the compiled table declarations, even if a stale generated file was shipped.
// Compare whole slot signatures in order, never just table sizes or a global hash.
fn matches_sdk_table(sdk: &str, table: &str, native: &[String]) -> bool {
    let prefix = format!("table {table} size=");
    let mut rows = sdk.lines().filter_map(|line| line.strip_prefix(&prefix));
    let layout = format!(" align={} functions=", std::mem::align_of::<usize>());
    let Some((size, fields)) = rows.next().and_then(|line| line.split_once(&layout)) else {
        return false;
    };
    let Some(bytes) = size.parse::<usize>().ok() else {
        return false;
    };
    let slot = std::mem::size_of::<usize>();
    rows.next().is_none()
        && bytes > 0
        && bytes.is_multiple_of(slot)
        && native
            .get(..bytes / slot)
            .is_some_and(|required| required.join(",") == fields)
}

fn accepts_sdk_contract(sdk: &str) -> bool {
    macro_rules! game_tables {
        ($($name:ident { $(pub $field:ident: $ty:ty,)* })*) => {{
            $(
                let native = [$(format!("{}:{}", stringify!($field),
                    stringify!($ty).replace(char::is_whitespace, ""))),*];
                if !matches_sdk_table(sdk, stringify!($name), &native) {
                    return false;
                }
            )*
            true
        }};
    }
    include!("abi_tables.rs")
}

type SetPlayerApiFn = unsafe extern "C" fn(u32, u32, *const PlayerApiV1) -> i32;
type ManagedSetPlayerApi = unsafe extern "system" fn(u32, u32, *const PlayerApiV1) -> i32;

type SetGameplayApiFn = unsafe extern "C" fn(u32, u32, *const GameplayApiV1) -> i32;
type ManagedSetGameplayApi = unsafe extern "system" fn(u32, u32, *const GameplayApiV1) -> i32;

type SetWorldApiFn = unsafe extern "C" fn(u32, u32, *const WorldApiV1) -> i32;
type ManagedSetWorldApi = unsafe extern "system" fn(u32, u32, *const WorldApiV1) -> i32;
type SetPlayerViewApiFn = unsafe extern "C" fn(u32, u32, *const PlayerViewApiV1) -> i32;
type ManagedSetPlayerViewApi = unsafe extern "system" fn(u32, u32, *const PlayerViewApiV1) -> i32;
type SetPrivatePointLightApiFn =
    unsafe extern "C" fn(u32, u32, *const PrivatePointLightApiV1) -> i32;
type ManagedSetPrivatePointLightApi =
    unsafe extern "system" fn(u32, u32, *const PrivatePointLightApiV1) -> i32;

/// Separately negotiated method-only extension; never part of ABI 22 tables.
pub type NegotiatedServiceFn = unsafe extern "C" fn(
    *mut (),
    u32,
    u64,
    u64,
    u64,
    *const u8,
    i32,
    *mut u8,
    i32,
    *mut i32,
) -> i32;
type SetNegotiatedServices = unsafe extern "system" fn(u32, usize, *const (), *mut ()) -> i32;
type SetNegotiatedServicesFn = unsafe extern "C" fn(u32, usize, *const (), *mut ()) -> i32;

type PendingWorkFn = unsafe extern "C" fn() -> i32;
type ManagedPendingWork = unsafe extern "system" fn() -> i32;

const MAX_CALL_DEPTH: u8 = 8;

/// Decrements the managed-callback depth even when managed code throws or Rust returns early.
struct CallbackGuard<'a>(&'a std::sync::atomic::AtomicU8);
impl Drop for CallbackGuard<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Release);
    }
}

/// Owner-thread admission is independent of the managed entry points a runtime selects.
pub struct OwnerCallbacks {
    owner: ThreadId,
    active: AtomicBool,
    depth: std::sync::atomic::AtomicU8,
    // Damage and Medkit policy callbacks may not access live game state.
    in_damage_patch: AtomicBool,
}

impl OwnerCallbacks {
    fn on_current_thread() -> Self {
        Self {
            owner: std::thread::current().id(),
            active: AtomicBool::new(true),
            depth: std::sync::atomic::AtomicU8::new(0),
            in_damage_patch: AtomicBool::new(false),
        }
    }

    pub fn check(&self) -> Result<(), String> {
        if !self.active.load(Ordering::Acquire) {
            return Err("managed host stopped".into());
        }
        if self.owner != std::thread::current().id() {
            return Err("managed host called from the wrong thread".into());
        }
        Ok(())
    }

    pub fn ensure_idle(&self) -> Result<(), String> {
        if self.owner != std::thread::current().id() {
            return Err("managed host called from the wrong thread".into());
        }
        if self.depth.load(Ordering::Acquire) != 0 {
            return Err("managed shutdown called during a callback".into());
        }
        Ok(())
    }

    fn enter(&self) -> Result<CallbackGuard<'_>, String> {
        self.check()?;
        self.depth
            .try_update(Ordering::AcqRel, Ordering::Acquire, |depth| {
                (depth < MAX_CALL_DEPTH).then_some(depth + 1)
            })
            .map_err(|_| "SLForge nested callback limit exceeded".to_string())?;
        Ok(CallbackGuard(&self.depth))
    }

    pub fn game_state_allowed(&self) -> bool {
        self.owner == std::thread::current().id()
            && self.active.load(Ordering::Acquire)
            && !self.in_damage_patch.load(Ordering::Acquire)
            && self.depth.load(Ordering::Acquire) == 1
    }

    #[cfg(feature = "greenfield-game-interop")]
    pub fn with_call<T>(&self, call: impl FnOnce() -> T) -> Result<T, String> {
        let _guard = self.enter()?;
        Ok(call())
    }

}

/// Only the creator may retire this admission. A borrowed view from a named Host cannot
/// deactivate it and skip its real managed Stop. The owner itself never leaves its thread.
#[cfg(feature = "greenfield-game-interop")]
pub struct OwnedCallbacks {
    callbacks: Arc<OwnerCallbacks>,
    thread: std::marker::PhantomData<std::rc::Rc<()>>,
}

#[cfg(feature = "greenfield-game-interop")]
impl OwnedCallbacks {
    pub fn on_current_thread() -> Self {
        Self {
            callbacks: Arc::new(OwnerCallbacks::on_current_thread()),
            thread: std::marker::PhantomData,
        }
    }

    pub fn view(&self) -> &Arc<OwnerCallbacks> {
        &self.callbacks
    }

    pub fn retire_if_idle(&self) -> Result<(), String> {
        self.callbacks.ensure_idle()?;
        self.callbacks.active.store(false, Ordering::Release);
        Ok(())
    }
}

#[cfg(all(test, feature = "greenfield-game-interop"))]
#[test]
fn callbacks_require_the_owner_and_retire_only_outside_a_call() {
    let owner = OwnedCallbacks::on_current_thread();
    let callbacks = owner.view();
    assert!(callbacks.check().is_ok());
    assert!(!callbacks.game_state_allowed());

    callbacks.with_call(|| {
        assert!(callbacks.game_state_allowed());
        let other = Arc::clone(callbacks);
        assert!(std::thread::spawn(move || {
            other.with_call(|| ()).is_err() && !other.game_state_allowed()
        }).join().unwrap());
        assert!(owner.retire_if_idle().is_err());
        callbacks.with_call(|| assert!(!callbacks.game_state_allowed())).unwrap();
        assert!(callbacks.game_state_allowed());
    }).unwrap();
    let rejected = std::panic::catch_unwind(|| callbacks.with_call(|| panic!("fixture")));
    assert!(rejected.is_err());
    assert!(!callbacks.game_state_allowed());
    owner.retire_if_idle().unwrap();
    assert!(callbacks.with_call(|| ()).is_err());
}

/// Direct managed callbacks. Calls from any thread other than the owner are rejected.
pub struct Host {
    firearm_ads_v1: Option<ManagedFunction<firearm_ads_event::Callback>>,
    scp914_outcome_v1: Option<ManagedFunction<scp914_event::Callback>>,
    scp049_resurrection_v1: Option<ManagedFunction<scp049_event::Callback>>,
    callbacks: Arc<OwnerCallbacks>,
    subscription_lifetime: Mutex<Option<Arc<()>>>,
    command: ManagedFunction<ManagedCommand>,
    command_text: ManagedFunction<ManagedCommandText>,
    player: ManagedFunction<ManagedPlayer>,
    role_changed: Option<ManagedFunction<ManagedRoleChanged>>,
    plugin_command: Option<ManagedFunction<ManagedPluginCommand>>,
    before_role_change: Option<ManagedFunction<ManagedBeforeRoleChange>>,
    player_died: Option<ManagedFunction<ManagedPlayerDied>>,
    player_healed: Option<ManagedFunction<ManagedPlayerHealed>>,
    effect_changed: Option<ManagedFunction<ManagedEffectStateChanged>>,
    item_picked_up: Option<ManagedFunction<ManagedItemEvent>>,
    item_dropped: Option<ManagedFunction<ManagedItemEvent>>,
    item_selected: Option<ManagedFunction<ManagedItemEvent>>,
    item_removed: Option<ManagedFunction<ManagedItemEvent>>,
    item_use_started: Option<ManagedFunction<ManagedItemUse>>,
    item_use_activated: Option<ManagedFunction<ManagedItemUse>>,
    item_use_completed: Option<ManagedFunction<ManagedItemUse>>,
    item_use_cancelled: Option<ManagedFunction<ManagedItemUse>>,
    shot_fired: Option<ManagedFunction<ManagedShotFired>>,
    attachment_changed: Option<ManagedFunction<ManagedAttachmentChanged>>,
    reload_started: Option<ManagedFunction<ManagedReloadEvent>>,
    reload_completed: Option<ManagedFunction<ManagedReloadEvent>>,
    reload_cancelled: Option<ManagedFunction<ManagedReloadEvent>>,
    door_interacted: Option<ManagedFunction<ManagedWorldEvent>>,
    elevator_used: Option<ManagedFunction<ManagedWorldEvent>>,
    locker_toggled: Option<ManagedFunction<ManagedWorldEvent>>,
    waiting_for_players_entered: Option<ManagedFunction<ManagedWaitingForPlayersEntered>>,
    round_started: Option<ManagedFunction<ManagedRoundEvent>>,
    round_ended: Option<ManagedFunction<ManagedRoundEvent>>,
    wave_spawned: Option<ManagedFunction<ManagedRoundEvent>>,
    warhead_started: Option<ManagedFunction<ManagedRoundEvent>>,
    warhead_detonated: Option<ManagedFunction<ManagedRoundEvent>>,
    ability_used: Option<ManagedFunction<ManagedAbilityUsed>>,
    generator_started: Option<ManagedFunction<ManagedWorldEvent>>,
    generator_engaged: Option<ManagedFunction<ManagedWorldEvent>>,
    tesla_shocked: Option<ManagedFunction<ManagedWorldEvent>>,
    decontamination_phase_changed: Option<ManagedFunction<ManagedDecontaminationPhase>>,
    player_escaped: Option<ManagedFunction<ManagedPlayerEscaped>>,
    player_teleported: Option<ManagedFunction<ManagedPlayerTeleported>>,
    admin_toy_interacted: Option<ManagedFunction<ManagedWorldEvent>>,
    landline_used: Option<ManagedFunction<ManagedWorldEvent>>,
    audio_log_playback_started: Option<ManagedFunction<ManagedWorldEvent>>,
    pocket_dimension_captured: Option<ManagedFunction<ManagedPocketDimension>>,
    pocket_dimension_escaped: Option<ManagedFunction<ManagedPocketDimension>>,
    pocket_dimension_failed: Option<ManagedFunction<ManagedPocketDimension>>,
    intercom_usage_started: Option<ManagedFunction<ManagedWorldEvent>>,
    intercom_usage_ended: Option<ManagedFunction<ManagedRoundEvent>>,
    scp914_activated: Option<ManagedFunction<ManagedWorldEvent>>,
    throwable_thrown: Option<ManagedFunction<ManagedThrowableThrown>>,
    warhead_cancelled: Option<ManagedFunction<ManagedWorldEvent>>,
    player_handcuffed: Option<ManagedFunction<ManagedPocketDimension>>,
    player_handcuffs_removed: Option<ManagedFunction<ManagedPocketDimension>>,
    cassie_announcement_queued: Option<ManagedFunction<ManagedCassieQueued>>,
    spectating_target_changed: Option<ManagedFunction<ManagedSpectatingTargetChanged>>,
    radio_toggled: Option<ManagedFunction<ManagedWorldEvent>>,
    warhead_lever_toggled: Option<ManagedFunction<ManagedWorldEvent>>,
    generator_unlocked: Option<ManagedFunction<ManagedWorldEvent>>,
    generator_door_toggled: Option<ManagedFunction<ManagedWorldEvent>>,
    generator_activation_stopped: Option<ManagedFunction<ManagedWorldEvent>>,
    voice_channel_changed: Option<ManagedFunction<ManagedWorldEvent>>,
    mute_flags_changed: Option<ManagedFunction<ManagedWorldEvent>>,
    round_restart_requested: Option<ManagedFunction<ManagedRoundEvent>>,
    round_restarted: Option<ManagedFunction<ManagedRoundEvent>>,
    scp914_knob_changed: Option<ManagedFunction<ManagedWorldEvent>>,
    grenade_exploded: Option<ManagedFunction<ManagedGrenadeExploded>>,
    jailbird_attacked: Option<ManagedFunction<ManagedJailbirdAttacked>>,
    jailbird_exploded: Option<ManagedFunction<ManagedItemUse>>,
    scp914_cycle_completed: Option<ManagedFunction<ManagedWorldEvent>>,
    warhead_panel_unlocked: Option<ManagedFunction<ManagedWorldEvent>>,
    voice_started_transmitting: Option<ManagedFunction<ManagedWorldEvent>>,
    dry_fired: Option<ManagedFunction<ManagedItemUse>>,
    microhid_exploded: Option<ManagedFunction<ManagedItemUse>>,
    microhid_wind_down: Option<ManagedFunction<ManagedJailbirdAttacked>>,
    custom_effect_before: ManagedFunction<ManagedCustomEffectBefore>,
    custom_effect_applied: Option<ManagedFunction<ManagedCustomEffect>>,
    custom_effect_removed: Option<ManagedFunction<ManagedCustomEffect>>,
    custom_effect_ticked: Option<ManagedFunction<ManagedCustomEffect>>,
    connection: ManagedFunction<ManagedConnection>,
    connection_opening: ManagedFunction<ManagedConnectionOpening>,
    damage: ManagedFunction<ManagedDamage>,
    set_damage_patches: Option<ManagedFunction<damage_patch::Setter>>,
    invoke_damage_patch: Option<ManagedFunction<damage_patch::Invoke>>,
    set_medkit_activation: Option<ManagedFunction<medkit_activation::Setter>>,
    invoke_medkit_activation: Option<ManagedFunction<medkit_activation::Invoke>>,
    medkit_start_bridge: Option<medkit_start_admission::Exports>,
    in_medkit_start: AtomicBool,
    set_game_api: ManagedFunction<ManagedSetGameApi>,
    set_player_api: Option<ManagedFunction<ManagedSetPlayerApi>>,
    set_gameplay_api: Option<ManagedFunction<ManagedSetGameplayApi>>,
    set_world_api: Option<ManagedFunction<ManagedSetWorldApi>>,
    set_player_view_api: Option<ManagedFunction<ManagedSetPlayerViewApi>>,
    set_private_point_light_api: Option<ManagedFunction<ManagedSetPrivatePointLightApi>>,
    set_negotiated_services: Option<ManagedFunction<SetNegotiatedServices>>,
    pending_work: Option<ManagedFunction<ManagedPendingWork>>,
    stop: ManagedFunction<ManagedStart>,
    managed_service_call: ManagedFunction<ManagedManagedServiceCall>,
    set_cost_sink: Option<ManagedFunction<ManagedSetCostSink>>,
    interest_gated: bool,
    cost_sink_token: usize,
    costs: Arc<CostRegistry>,
}

impl Host {
    /// Initialize the managed plugin host in the calling process.
    ///
    /// # Safety
    /// Paths must identify the genuine nethost library and this project's matching managed
    /// assembly. An incompatible or malicious binary can violate the ABI and memory safety.
    /// `service_call`, when provided, must remain valid for the host lifetime.
    pub unsafe fn start(
        nethost: &Path,
        assembly: &Path,
        config: &Path,
        service_call: Option<(ServiceCallFn, ServiceDrainFn, *mut ())>,
        game_api: Option<GameApi>,
    ) -> Result<Arc<Self>, String> {
        let loader = managed_loader(nethost, assembly, config)?;
        let name = pdcstr!("SLForge.InProcess.EntryPoint, SLForge.InProcess");
        let version = loader
            .get_function_with_unmanaged_callers_only::<Version>(name, pdcstr!("AbiVersion"))
            .map_err(|e| e.to_string())?;
        // SAFETY: guaranteed by the caller's assembly contract.
        if unsafe { version() } != MANAGED_ABI_VERSION {
            return Err("unsupported managed ABI version".into());
        }
        let contract = loader
            .get_function_with_unmanaged_callers_only::<ManagedAbiFingerprint>(
                name,
                pdcstr!("HostAbiContract"),
            )
            .map_err(|e| format!("missing managed ABI contract: {e}"))?;
        let mut bytes = vec![0u8; 65536];
        let mut written = 0;
        // SAFETY: the SDK only borrows this buffer during negotiation, before StartHost.
        let status = unsafe { contract(bytes.as_mut_ptr(), bytes.len() as i32, &mut written) };
        if status != 0
            || !bytes
                .get(..written as usize)
                .and_then(|b| std::str::from_utf8(b).ok())
                .is_some_and(accepts_sdk_contract)
        {
            return Err("incompatible managed ABI table prefix".into());
        }
        let start = loader
            .get_function_with_unmanaged_callers_only::<Start>(name, pdcstr!("StartHost"))
            .map_err(|e| e.to_string())?;
        let command = loader
            .get_function_with_unmanaged_callers_only::<Command>(name, pdcstr!("HostCommand"))
            .map_err(|e| e.to_string())?;
        let command_text = loader
            .get_function_with_unmanaged_callers_only::<CommandText>(
                name,
                pdcstr!("HostCommandText"),
            )
            .map_err(|e| e.to_string())?;
        let player = loader
            .get_function_with_unmanaged_callers_only::<Player>(name, pdcstr!("HostPlayer"))
            .map_err(|e| e.to_string())?;
        let role_changed = loader
            .get_function_with_unmanaged_callers_only::<RoleChanged>(
                name,
                pdcstr!("HostRoleChanged"),
            )
            .ok();
        let plugin_command = loader
            .get_function_with_unmanaged_callers_only::<ManagedPluginCommand>(
                name,
                pdcstr!("HostPluginCommand"),
            )
            .ok();
        let before_role_change = loader
            .get_function_with_unmanaged_callers_only::<ManagedBeforeRoleChange>(
                name,
                pdcstr!("HostBeforeRoleChange"),
            )
            .ok();
        let player_died = loader
            .get_function_with_unmanaged_callers_only::<ManagedPlayerDied>(
                name,
                pdcstr!("HostPlayerDied"),
            )
            .ok();
        let player_healed = loader
            .get_function_with_unmanaged_callers_only::<ManagedPlayerHealed>(
                name,
                pdcstr!("HostPlayerHealed"),
            )
            .ok();
        let effect_changed = loader
            .get_function_with_unmanaged_callers_only::<ManagedEffectStateChanged>(
                name,
                pdcstr!("HostEffectStateChanged"),
            )
            .ok();
        let item_picked_up = loader
            .get_function_with_unmanaged_callers_only::<ManagedItemEvent>(
                name,
                pdcstr!("HostItemPickedUp"),
            )
            .map_err(|e| e.to_string())?;
        let item_dropped = loader
            .get_function_with_unmanaged_callers_only::<ManagedItemEvent>(
                name,
                pdcstr!("HostItemDropped"),
            )
            .map_err(|e| e.to_string())?;
        let item_selected = loader
            .get_function_with_unmanaged_callers_only::<ManagedItemEvent>(
                name,
                pdcstr!("HostItemSelected"),
            )
            .map_err(|e| e.to_string())?;
        let item_removed = loader
            .get_function_with_unmanaged_callers_only::<ManagedItemEvent>(
                name,
                pdcstr!("HostItemRemoved"),
            )
            .map_err(|e| e.to_string())?;
        let item_use_started = loader
            .get_function_with_unmanaged_callers_only::<ManagedItemUse>(
                name,
                pdcstr!("HostItemUseStarted"),
            )
            .map_err(|e| e.to_string())?;
        let item_use_activated = loader
            .get_function_with_unmanaged_callers_only::<ManagedItemUse>(
                name,
                pdcstr!("HostItemUseActivated"),
            )
            .map_err(|e| e.to_string())?;
        let item_use_completed = loader
            .get_function_with_unmanaged_callers_only::<ManagedItemUse>(
                name,
                pdcstr!("HostItemUseCompleted"),
            )
            .map_err(|e| e.to_string())?;
        let item_use_cancelled = loader
            .get_function_with_unmanaged_callers_only::<ManagedItemUse>(
                name,
                pdcstr!("HostItemUseCancelled"),
            )
            .map_err(|e| e.to_string())?;
        let shot_fired = loader
            .get_function_with_unmanaged_callers_only::<ManagedShotFired>(
                name,
                pdcstr!("HostShotFired"),
            )
            .map_err(|e| e.to_string())?;
        let attachment_changed = loader
            .get_function_with_unmanaged_callers_only::<ManagedAttachmentChanged>(
                name,
                pdcstr!("HostAttachmentChanged"),
            )
            .map_err(|e| e.to_string())?;
        let reload_started = loader
            .get_function_with_unmanaged_callers_only::<ManagedReloadEvent>(
                name,
                pdcstr!("HostReloadStarted"),
            )
            .map_err(|e| e.to_string())?;
        let reload_completed = loader
            .get_function_with_unmanaged_callers_only::<ManagedReloadEvent>(
                name,
                pdcstr!("HostReloadCompleted"),
            )
            .map_err(|e| e.to_string())?;
        let reload_cancelled = loader
            .get_function_with_unmanaged_callers_only::<ManagedReloadEvent>(
                name,
                pdcstr!("HostReloadCancelled"),
            )
            .map_err(|e| e.to_string())?;
        let door_interacted = loader
            .get_function_with_unmanaged_callers_only::<ManagedWorldEvent>(
                name,
                pdcstr!("HostDoorInteracted"),
            )
            .map_err(|e| e.to_string())?;
        let elevator_used = loader
            .get_function_with_unmanaged_callers_only::<ManagedWorldEvent>(
                name,
                pdcstr!("HostElevatorUsed"),
            )
            .map_err(|e| e.to_string())?;
        let locker_toggled = loader
            .get_function_with_unmanaged_callers_only::<ManagedWorldEvent>(
                name,
                pdcstr!("HostLockerToggled"),
            )
            .map_err(|e| e.to_string())?;
        let waiting_for_players_entered = loader
            .get_function_with_unmanaged_callers_only::<ManagedWaitingForPlayersEntered>(
                name,
                pdcstr!("HostWaitingForPlayersEnteredV1"),
            )
            .ok();
        let round_started = loader
            .get_function_with_unmanaged_callers_only::<ManagedRoundEvent>(
                name,
                pdcstr!("HostRoundStarted"),
            )
            .map_err(|e| e.to_string())?;
        let round_ended = loader
            .get_function_with_unmanaged_callers_only::<ManagedRoundEvent>(
                name,
                pdcstr!("HostRoundEnded"),
            )
            .map_err(|e| e.to_string())?;
        let wave_spawned = loader
            .get_function_with_unmanaged_callers_only::<ManagedRoundEvent>(
                name,
                pdcstr!("HostWaveSpawned"),
            )
            .map_err(|e| e.to_string())?;
        let warhead_started = loader
            .get_function_with_unmanaged_callers_only::<ManagedRoundEvent>(
                name,
                pdcstr!("HostWarheadStarted"),
            )
            .map_err(|e| e.to_string())?;
        let warhead_detonated = loader
            .get_function_with_unmanaged_callers_only::<ManagedRoundEvent>(
                name,
                pdcstr!("HostWarheadDetonated"),
            )
            .map_err(|e| e.to_string())?;
        let ability_used = loader
            .get_function_with_unmanaged_callers_only::<ManagedAbilityUsed>(
                name,
                pdcstr!("HostAbilityUsed"),
            )
            .map_err(|e| e.to_string())?;
        let generator_started = loader
            .get_function_with_unmanaged_callers_only::<ManagedWorldEvent>(
                name,
                pdcstr!("HostGeneratorStarted"),
            )
            .map_err(|e| e.to_string())?;
        let generator_engaged = loader
            .get_function_with_unmanaged_callers_only::<ManagedWorldEvent>(
                name,
                pdcstr!("HostGeneratorEngaged"),
            )
            .map_err(|e| e.to_string())?;
        let tesla_shocked = loader
            .get_function_with_unmanaged_callers_only::<ManagedWorldEvent>(
                name,
                pdcstr!("HostTeslaShocked"),
            )
            .map_err(|e| e.to_string())?;
        let decontamination_phase_changed = loader
            .get_function_with_unmanaged_callers_only::<ManagedDecontaminationPhase>(
                name,
                pdcstr!("HostDecontaminationPhaseChanged"),
            )
            .map_err(|e| e.to_string())?;
        let player_escaped = loader
            .get_function_with_unmanaged_callers_only::<ManagedPlayerEscaped>(
                name,
                pdcstr!("HostPlayerEscaped"),
            )
            .map_err(|e| e.to_string())?;
        let player_teleported = loader
            .get_function_with_unmanaged_callers_only::<ManagedPlayerTeleported>(
                name,
                pdcstr!("HostPlayerTeleported"),
            )
            .map_err(|e| e.to_string())?;
        let admin_toy_interacted = loader
            .get_function_with_unmanaged_callers_only::<ManagedWorldEvent>(
                name,
                pdcstr!("HostAdminToyInteracted"),
            )
            .map_err(|e| e.to_string())?;
        let landline_used = loader
            .get_function_with_unmanaged_callers_only::<ManagedWorldEvent>(
                name,
                pdcstr!("HostLandlineUsed"),
            )
            .map_err(|e| e.to_string())?;
        let audio_log_playback_started = loader
            .get_function_with_unmanaged_callers_only::<ManagedWorldEvent>(
                name,
                pdcstr!("HostAudioLogPlaybackStartedV1"),
            )
            .ok();
        let pocket_dimension_captured = loader
            .get_function_with_unmanaged_callers_only::<ManagedPocketDimension>(
                name,
                pdcstr!("HostPocketDimensionCaptured"),
            )
            .map_err(|e| e.to_string())?;
        let pocket_dimension_escaped = loader
            .get_function_with_unmanaged_callers_only::<ManagedPocketDimension>(
                name,
                pdcstr!("HostPocketDimensionEscaped"),
            )
            .map_err(|e| e.to_string())?;
        let pocket_dimension_failed = loader
            .get_function_with_unmanaged_callers_only::<ManagedPocketDimension>(
                name,
                pdcstr!("HostPocketDimensionFailed"),
            )
            .map_err(|e| e.to_string())?;
        let intercom_usage_started = loader
            .get_function_with_unmanaged_callers_only::<ManagedWorldEvent>(
                name,
                pdcstr!("HostIntercomUsageStarted"),
            )
            .map_err(|e| e.to_string())?;
        let intercom_usage_ended = loader
            .get_function_with_unmanaged_callers_only::<ManagedRoundEvent>(
                name,
                pdcstr!("HostIntercomUsageEnded"),
            )
            .map_err(|e| e.to_string())?;
        let scp914_activated = loader
            .get_function_with_unmanaged_callers_only::<ManagedWorldEvent>(
                name,
                pdcstr!("HostScp914Activated"),
            )
            .map_err(|e| e.to_string())?;
        let throwable_thrown = loader
            .get_function_with_unmanaged_callers_only::<ManagedThrowableThrown>(
                name,
                pdcstr!("HostThrowableThrown"),
            )
            .map_err(|e| e.to_string())?;
        let warhead_cancelled = loader
            .get_function_with_unmanaged_callers_only::<ManagedWorldEvent>(
                name,
                pdcstr!("HostWarheadCancelled"),
            )
            .map_err(|e| e.to_string())?;
        let player_handcuffed = loader
            .get_function_with_unmanaged_callers_only::<ManagedPocketDimension>(
                name,
                pdcstr!("HostPlayerHandcuffed"),
            )
            .map_err(|e| e.to_string())?;
        let player_handcuffs_removed = loader
            .get_function_with_unmanaged_callers_only::<ManagedPocketDimension>(
                name,
                pdcstr!("HostPlayerHandcuffsRemoved"),
            )
            .map_err(|e| e.to_string())?;
        let cassie_announcement_queued = loader
            .get_function_with_unmanaged_callers_only::<ManagedCassieQueued>(
                name,
                pdcstr!("HostCassieAnnouncementQueued"),
            )
            .map_err(|e| e.to_string())?;
        let spectating_target_changed = loader
            .get_function_with_unmanaged_callers_only::<ManagedSpectatingTargetChanged>(
                name,
                pdcstr!("HostSpectatingTargetChanged"),
            )
            .map_err(|e| e.to_string())?;
        let radio_toggled = loader
            .get_function_with_unmanaged_callers_only::<ManagedWorldEvent>(
                name,
                pdcstr!("HostRadioToggled"),
            )
            .map_err(|e| e.to_string())?;
        let warhead_lever_toggled = loader
            .get_function_with_unmanaged_callers_only::<ManagedWorldEvent>(
                name,
                pdcstr!("HostWarheadLeverToggled"),
            )
            .map_err(|e| e.to_string())?;
        let generator_unlocked = loader
            .get_function_with_unmanaged_callers_only::<ManagedWorldEvent>(
                name,
                pdcstr!("HostGeneratorUnlocked"),
            )
            .map_err(|e| e.to_string())?;
        let generator_door_toggled = loader
            .get_function_with_unmanaged_callers_only::<ManagedWorldEvent>(
                name,
                pdcstr!("HostGeneratorDoorToggled"),
            )
            .map_err(|e| e.to_string())?;
        let generator_activation_stopped = loader
            .get_function_with_unmanaged_callers_only::<ManagedWorldEvent>(
                name,
                pdcstr!("HostGeneratorActivationStopped"),
            )
            .map_err(|e| e.to_string())?;
        let voice_channel_changed = loader
            .get_function_with_unmanaged_callers_only::<ManagedWorldEvent>(
                name,
                pdcstr!("HostVoiceChannelChanged"),
            )
            .map_err(|e| e.to_string())?;
        let mute_flags_changed = loader
            .get_function_with_unmanaged_callers_only::<ManagedWorldEvent>(
                name,
                pdcstr!("HostMuteFlagsChanged"),
            )
            .map_err(|e| e.to_string())?;
        let round_restart_requested = loader
            .get_function_with_unmanaged_callers_only::<ManagedRoundEvent>(
                name,
                pdcstr!("HostRoundRestartRequested"),
            )
            .map_err(|e| e.to_string())?;
        let round_restarted = loader
            .get_function_with_unmanaged_callers_only::<ManagedRoundEvent>(
                name,
                pdcstr!("HostRoundRestarted"),
            )
            .map_err(|e| e.to_string())?;
        let scp914_knob_changed = loader
            .get_function_with_unmanaged_callers_only::<ManagedWorldEvent>(
                name,
                pdcstr!("HostScp914KnobChanged"),
            )
            .map_err(|e| e.to_string())?;
        let grenade_exploded = loader
            .get_function_with_unmanaged_callers_only::<ManagedGrenadeExploded>(
                name,
                pdcstr!("HostGrenadeExploded"),
            )
            .map_err(|e| e.to_string())?;
        let custom_effect_before = loader
            .get_function_with_unmanaged_callers_only::<ManagedCustomEffectBefore>(
                name,
                pdcstr!("HostBeforeCustomEffectApplied"),
            )
            .map_err(|e| e.to_string())?;
        let custom_effect_applied = loader
            .get_function_with_unmanaged_callers_only::<ManagedCustomEffect>(
                name,
                pdcstr!("HostCustomEffectApplied"),
            )
            .map_err(|e| e.to_string())?;
        let custom_effect_removed = loader
            .get_function_with_unmanaged_callers_only::<ManagedCustomEffect>(
                name,
                pdcstr!("HostCustomEffectRemoved"),
            )
            .map_err(|e| e.to_string())?;
        let custom_effect_ticked = loader
            .get_function_with_unmanaged_callers_only::<ManagedCustomEffect>(
                name,
                pdcstr!("HostCustomEffectTicked"),
            )
            .map_err(|e| e.to_string())?;
        let jailbird_attacked = loader
            .get_function_with_unmanaged_callers_only::<ManagedJailbirdAttacked>(
                name,
                pdcstr!("HostJailbirdAttacked"),
            )
            .map_err(|e| e.to_string())?;
        let jailbird_exploded = loader
            .get_function_with_unmanaged_callers_only::<ManagedItemUse>(
                name,
                pdcstr!("HostJailbirdExploded"),
            )
            .map_err(|e| e.to_string())?;
        let scp914_cycle_completed = loader
            .get_function_with_unmanaged_callers_only::<ManagedWorldEvent>(
                name,
                pdcstr!("HostScp914CycleCompleted"),
            )
            .map_err(|e| e.to_string())?;
        let warhead_panel_unlocked = loader
            .get_function_with_unmanaged_callers_only::<ManagedWorldEvent>(
                name,
                pdcstr!("HostWarheadPanelUnlocked"),
            )
            .map_err(|e| e.to_string())?;
        let voice_started_transmitting = loader
            .get_function_with_unmanaged_callers_only::<ManagedWorldEvent>(
                name,
                pdcstr!("HostVoiceStartedTransmitting"),
            )
            .map_err(|e| e.to_string())?;
        let dry_fired = loader
            .get_function_with_unmanaged_callers_only::<ManagedItemUse>(
                name,
                pdcstr!("HostDryFired"),
            )
            .map_err(|e| e.to_string())?;
        let microhid_exploded = loader
            .get_function_with_unmanaged_callers_only::<ManagedItemUse>(
                name,
                pdcstr!("HostMicroHidExploded"),
            )
            .map_err(|e| e.to_string())?;
        let microhid_wind_down = loader
            .get_function_with_unmanaged_callers_only::<ManagedJailbirdAttacked>(
                name,
                pdcstr!("HostMicroHidWindDown"),
            )
            .map_err(|e| e.to_string())?;
        let connection = loader
            .get_function_with_unmanaged_callers_only::<Connection>(name, pdcstr!("HostConnection"))
            .map_err(|e| e.to_string())?;
        let connection_opening = loader
            .get_function_with_unmanaged_callers_only::<ConnectionOpeningFn>(
                name,
                pdcstr!("HostConnectionOpening"),
            )
            .map_err(|e| e.to_string())?;
        let damage = loader
            .get_function_with_unmanaged_callers_only::<Damage>(name, pdcstr!("HostDamage"))
            .map_err(|e| e.to_string())?;
        let stop = loader
            .get_function_with_unmanaged_callers_only::<Start>(name, pdcstr!("StopHost"))
            .map_err(|e| e.to_string())?;
        let set_dispatch = loader
            .get_function_with_unmanaged_callers_only::<SetDispatch>(
                name,
                pdcstr!("SetServiceDispatch"),
            )
            .map_err(|e| e.to_string())?;
        let set_game_api = loader
            .get_function_with_unmanaged_callers_only::<SetGameApiFn>(name, pdcstr!("SetGameApi"))
            .map_err(|e| e.to_string())?;
        // Old ABI-2 assemblies may omit the player extension. Never extend the old table in place.
        let abi_fingerprint = loader
            .get_function_with_unmanaged_callers_only::<ManagedAbiFingerprint>(
                name,
                pdcstr!("HostAbiFingerprint"),
            )
            .ok();
        let set_player_api = loader
            .get_function_with_unmanaged_callers_only::<SetPlayerApiFn>(
                name,
                pdcstr!("SetPlayerApiV1"),
            )
            .ok();
        let set_gameplay_api = loader
            .get_function_with_unmanaged_callers_only::<SetGameplayApiFn>(
                name,
                pdcstr!("SetGameplayApiV1"),
            )
            .ok();
        let set_world_api = loader
            .get_function_with_unmanaged_callers_only::<SetWorldApiFn>(
                name,
                pdcstr!("SetWorldApiV1"),
            )
            .ok();
        let set_player_view_api = loader
            .get_function_with_unmanaged_callers_only::<SetPlayerViewApiFn>(
                name,
                pdcstr!("SetPlayerViewApiV1"),
            )
            .ok();
        let set_private_point_light_api = loader
            .get_function_with_unmanaged_callers_only::<SetPrivatePointLightApiFn>(
                name,
                pdcstr!("SetPrivatePointLightApiV1"),
            )
            .ok();
        let set_damage_patches = loader
            .get_function_with_unmanaged_callers_only::<damage_patch::SetterFn>(
                name,
                pdcstr!("SetDamagePatchBridgeV1"),
            )
            .ok();
        let invoke_damage_patch = loader
            .get_function_with_unmanaged_callers_only::<damage_patch::InvokeFn>(
                name,
                pdcstr!("HostDamagePatchV1"),
            )
            .ok();
        let set_medkit_activation = loader
            .get_function_with_unmanaged_callers_only::<medkit_activation::SetterFn>(
                name,
                pdcstr!("SetMedkitActivationBridgeV1"),
            )
            .ok();
        let invoke_medkit_activation = loader
            .get_function_with_unmanaged_callers_only::<medkit_activation::InvokeFn>(
                name,
                pdcstr!("HostMedkitActivationV1"),
            )
            .ok();
        let medkit_start_setter = loader
            .get_function_with_unmanaged_callers_only::<medkit_start_admission::SetterFn>(
                name,
                pdcstr!("SetMedkitStartBridgeV1"),
            )
            .ok();
        let medkit_start_invoke = loader
            .get_function_with_unmanaged_callers_only::<medkit_start_admission::InvokeFn>(
                name,
                pdcstr!("HostMedkitStartV1"),
            )
            .ok();
        let medkit_start_bridge = medkit_start_setter
            .zip(medkit_start_invoke)
            .map(|(setter, invoke)| medkit_start_admission::Exports { setter, invoke });
        let set_negotiated_services = loader
            .get_function_with_unmanaged_callers_only::<SetNegotiatedServicesFn>(
                name,
                pdcstr!("SetNegotiatedServiceDispatchV1"),
            )
            .ok();
        let pending_work = loader
            .get_function_with_unmanaged_callers_only::<PendingWorkFn>(
                name,
                pdcstr!("HostHasPendingWork"),
            )
            .ok();
        let managed_service_call = loader
            .get_function_with_unmanaged_callers_only::<ManagedManagedServiceCall>(
                name,
                pdcstr!("ManagedServiceCall"),
            )
            .map_err(|e| e.to_string())?;
        // The cost sink is an optional, additive entry point: an older managed assembly with ABI
        // version 2 still starts, it simply has no per-plugin attribution.
        let set_cost_sink = loader
            .get_function_with_unmanaged_callers_only::<SetCostSink>(
                name,
                pdcstr!("SetCallCostSink"),
            )
            .ok();
        let costs = Arc::new(CostRegistry::default());
        let cost_sink_token = cost::issue_sink(Arc::clone(&costs))?;
        // SAFETY: managed code exposes the declared signature and contains exceptions.
        let status = unsafe { start() };
        if status != 0 {
            cost::release_sink(cost_sink_token);
            return Err(format!("managed host start failed: {status}"));
        }
        if let Some(setter) = &set_cost_sink {
            // SAFETY: the token resolves to an Arc owned by this Host; the managed host only
            // returns the token and short-lived UTF-8 spans in `cost::record_cost`.
            let status = unsafe { (setter)(cost_sink_token, cost::record_cost as CostSinkFn) };
            if status != 0 {
                let stop_status = unsafe { stop() };
                cost::release_sink(cost_sink_token);
                return Err(format!(
                    "managed cost sink setup failed: {status}; cleanup: {stop_status}"
                ));
            }
        }
        // Optional interest sink: lets the managed host tell us nobody overrides the
        // damage virtual, so the hottest event never crosses into the CLR. Absent on
        // legacy hosts, which keep the always-cross behaviour.
        let set_interest = loader
            .get_function_with_unmanaged_callers_only::<SetEventInterest>(
                name,
                pdcstr!("SetEventInterestSink"),
            )
            .ok();
        let firearm_ads_v1 = loader
            .get_function_with_unmanaged_callers_only::<firearm_ads_event::Callback>(
                name,
                pdcstr!("HostFirearmAdsChangedV1"),
            )
            .ok();
        let scp914_outcome_v1 = loader
            .get_function_with_unmanaged_callers_only::<scp914_event::Callback>(
                name,
                pdcstr!("HostScp914ItemOutcomeV1"),
            )
            .ok();
        let scp049_resurrection_v1 = loader
            .get_function_with_unmanaged_callers_only::<scp049_event::Callback>(
                name,
                pdcstr!("HostScp049ResurrectionCompletedV1"),
            )
            .ok();
        let set_interest512 = loader
            .get_function_with_unmanaged_callers_only::<SetEventInterest512>(
                name,
                pdcstr!("SetEventInterestSink512"),
            )
            .ok();
        let mut interest_gated = false;
        if set_interest512.is_some() || set_interest.is_some() {
            clear_interest512();
            // SAFETY: both callbacks write to static atomics. ABI 22 uses word zero.
            let status = unsafe {
                if let Some(setter) = &set_interest512 {
                    (setter)(
                        std::ptr::addr_of!(EVENT_INTEREST_512) as *mut (),
                        interest_sink512 as InterestSink512Fn,
                    )
                } else if let Some(setter) = &set_interest {
                    (setter)(
                        std::ptr::addr_of!(EVENT_INTEREST_512[0]) as *mut (),
                        interest_sink as InterestSinkFn,
                    )
                } else {
                    unreachable!()
                }
            };
            if status != 0 {
                let stop_status = unsafe { stop() };
                cost::release_sink(cost_sink_token);
                return Err(format!(
                    "managed interest sink setup failed: {status}; cleanup: {stop_status}"
                ));
            }
            interest_gated = true;
        }
        if let Some((call, drain, ctx)) = service_call {
            // SAFETY: caller guarantees the function pointer and context remain valid.
            let status =
                unsafe { (set_dispatch)(call as *const (), drain as *const (), ctx as *const ()) };
            if status != 0 {
                let stop_status = unsafe { stop() };
                cost::release_sink(cost_sink_token);
                return Err(format!(
                    "managed service dispatch setup failed: {status}; cleanup: {stop_status}"
                ));
            }
        }
        if let Some(api) = game_api {
            let status = unsafe {
                (set_game_api)(
                    GAME_API_TABLE_VERSION,
                    std::mem::size_of::<GameApi>() as u32,
                    &api as *const GameApi,
                )
            };
            if status != 0 {
                let stop_status = unsafe { stop() };
                cost::release_sink(cost_sink_token);
                return Err(format!(
                    "managed game API setup failed: {status}; cleanup: {stop_status}"
                ));
            }
        }
        // Diagnostic only: version+size gates above are the hard compatibility
        // checks; a fingerprint mismatch (e.g. append-only table growth) warns.
        if let Some(fingerprint_fn) = &abi_fingerprint {
            let mut buffer = [0u8; 64];
            let mut written: i32 = 0;
            // SAFETY: stack buffer and out-cell outlive the synchronous call;
            // the managed side bounds-checks capacity before writing.
            let status =
                unsafe { (fingerprint_fn)(buffer.as_mut_ptr(), buffer.len() as i32, &mut written) };
            if status == 0 && written > 0 {
                let count = (written as usize).min(buffer.len());
                let sdk = String::from_utf8_lossy(&buffer[..count]);
                if sdk != crate::abi_fingerprint::ABI_FINGERPRINT {
                    eprintln!(
                        "[SLForge] ABI fingerprint mismatch (diagnostic only): host={} sdk={sdk}",
                        crate::abi_fingerprint::ABI_FINGERPRINT
                    );
                }
            }
        }
        Ok(Arc::new(Self {
            callbacks: Arc::new(OwnerCallbacks::on_current_thread()),
            subscription_lifetime: Mutex::new(Some(Arc::new(()))),
            command,
            command_text,
            player,
            role_changed,
            plugin_command,
            before_role_change,
            player_died,
            player_healed,
            effect_changed,
            item_picked_up: Some(item_picked_up),
            item_dropped: Some(item_dropped),
            item_selected: Some(item_selected),
            item_removed: Some(item_removed),
            item_use_started: Some(item_use_started),
            item_use_activated: Some(item_use_activated),
            item_use_completed: Some(item_use_completed),
            item_use_cancelled: Some(item_use_cancelled),
            shot_fired: Some(shot_fired),
            attachment_changed: Some(attachment_changed),
            reload_started: Some(reload_started),
            reload_completed: Some(reload_completed),
            reload_cancelled: Some(reload_cancelled),
            door_interacted: Some(door_interacted),
            elevator_used: Some(elevator_used),
            locker_toggled: Some(locker_toggled),
            waiting_for_players_entered,
            round_started: Some(round_started),
            round_ended: Some(round_ended),
            wave_spawned: Some(wave_spawned),
            warhead_started: Some(warhead_started),
            warhead_detonated: Some(warhead_detonated),
            ability_used: Some(ability_used),
            generator_started: Some(generator_started),
            generator_engaged: Some(generator_engaged),
            tesla_shocked: Some(tesla_shocked),
            decontamination_phase_changed: Some(decontamination_phase_changed),
            player_escaped: Some(player_escaped),
            player_teleported: Some(player_teleported),
            admin_toy_interacted: Some(admin_toy_interacted),
            landline_used: Some(landline_used),
            audio_log_playback_started,
            pocket_dimension_captured: Some(pocket_dimension_captured),
            firearm_ads_v1,
            scp914_outcome_v1,
            scp049_resurrection_v1,
            pocket_dimension_escaped: Some(pocket_dimension_escaped),
            pocket_dimension_failed: Some(pocket_dimension_failed),
            intercom_usage_started: Some(intercom_usage_started),
            intercom_usage_ended: Some(intercom_usage_ended),
            scp914_activated: Some(scp914_activated),
            throwable_thrown: Some(throwable_thrown),
            warhead_cancelled: Some(warhead_cancelled),
            player_handcuffed: Some(player_handcuffed),
            player_handcuffs_removed: Some(player_handcuffs_removed),
            cassie_announcement_queued: Some(cassie_announcement_queued),
            spectating_target_changed: Some(spectating_target_changed),
            radio_toggled: Some(radio_toggled),
            warhead_lever_toggled: Some(warhead_lever_toggled),
            generator_unlocked: Some(generator_unlocked),
            generator_door_toggled: Some(generator_door_toggled),
            generator_activation_stopped: Some(generator_activation_stopped),
            voice_channel_changed: Some(voice_channel_changed),
            mute_flags_changed: Some(mute_flags_changed),
            round_restart_requested: Some(round_restart_requested),
            round_restarted: Some(round_restarted),
            scp914_knob_changed: Some(scp914_knob_changed),
            grenade_exploded: Some(grenade_exploded),
            jailbird_attacked: Some(jailbird_attacked),
            jailbird_exploded: Some(jailbird_exploded),
            scp914_cycle_completed: Some(scp914_cycle_completed),
            warhead_panel_unlocked: Some(warhead_panel_unlocked),
            voice_started_transmitting: Some(voice_started_transmitting),
            dry_fired: Some(dry_fired),
            microhid_exploded: Some(microhid_exploded),
            microhid_wind_down: Some(microhid_wind_down),
            custom_effect_before,
            custom_effect_applied: Some(custom_effect_applied),
            custom_effect_removed: Some(custom_effect_removed),
            custom_effect_ticked: Some(custom_effect_ticked),
            connection,
            connection_opening,
            damage,
            set_damage_patches,
            invoke_damage_patch,
            set_medkit_activation,
            invoke_medkit_activation,
            medkit_start_bridge,
            in_medkit_start: AtomicBool::new(false),
            set_game_api,
            set_player_api,
            pending_work,
            set_world_api,
            set_player_view_api,
            set_private_point_light_api,
            set_negotiated_services,
            set_gameplay_api,
            stop,
            managed_service_call,
            set_cost_sink,
            interest_gated,
            cost_sink_token,
            costs,
        }))
    }

    /// Whether the managed host is still accepting callbacks. Event subscriptions consult this
    /// so a stopped `Host` held by another `Arc` is skipped without entering the CLR.
    pub fn is_active(&self) -> bool {
        self.callbacks.active.load(Ordering::Acquire)
    }

    /// Lifetime token for event subscriptions. Dropping the host's strong token on shutdown
    /// expires every installed scoped handler, even while another `Arc<Host>` still exists.
    fn subscription_lifetime(&self) -> Weak<()> {
        self.subscription_lifetime
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .as_ref()
            .map(Arc::downgrade)
            .unwrap_or_default()
    }

    pub fn check(&self) -> Result<(), String> {
        self.callbacks.check()
    }

    pub fn owner_callbacks(&self) -> Arc<OwnerCallbacks> {
        Arc::clone(&self.callbacks)
    }

    fn enter_callback(&self) -> Result<CallbackGuard<'_>, String> {
        self.callbacks.enter()
    }

    /// Invoke a typed, synchronous event adapter under the existing owner and depth guard.
    ///
    /// # Safety
    /// Only call an admitted callback bound to this Host, with its provider retained for the
    /// whole call. A live guard is necessary for callback-scoped native services.
    #[cfg(feature = "greenfield-game-interop")]
    pub unsafe fn with_event_callback<T>(&self, invoke: impl FnOnce() -> T) -> Result<T, String> {
        let _guard = self.enter_callback()?;
        Ok(invoke())
    }

    /// Optional queue probe. No game state is published while polling.
    pub fn has_pending_work(&self) -> bool {
        let Some(probe) = &self.pending_work else {
            return false;
        };
        let Ok(_guard) = self.enter_callback() else {
            return false;
        };
        // SAFETY: matching trusted export, no pointers.
        unsafe { (probe)() == 1 }
    }

    /// Commands: 1 load directory, 2 unload ID, 3 reload ID, 5 scopes layout, 6 drain.
    /// (List/info/status go through `command_text`.)
    pub fn command(&self, command: i32, text: &str) -> Result<(), String> {
        let _guard = self.enter_callback()?;
        let size = i32::try_from(text.len()).map_err(|e| e.to_string())?;
        if size == 0 || size > 32768 {
            return Err("invalid command argument".into());
        }
        // SAFETY: the UTF-8 buffer remains borrowed throughout this synchronous call.
        let status = unsafe { (self.command)(command, text.as_ptr(), size) };
        if status != 0 {
            return Err(format!("managed command failed: {status}"));
        }
        Ok(())
    }

    /// Text-returning lifecycle query (4 list, 7 info, 8 status). Status 3 maps to a not-found error.
    pub fn command_text(&self, command: i32, text: &str) -> Result<String, String> {
        let _guard = self.enter_callback()?;
        let size = i32::try_from(text.len()).map_err(|e| e.to_string())?;
        if size == 0 || size > 32768 {
            return Err("invalid command argument".into());
        }
        let mut buffer = vec![0u8; 65536];
        let mut written: i32 = 0;
        // SAFETY: the argument buffer outlives the synchronous call; output is caller-owned.
        let status = unsafe {
            (self.command_text)(
                command,
                text.as_ptr(),
                size,
                buffer.as_mut_ptr(),
                buffer.len() as i32,
                &mut written,
            )
        };
        match status {
            0 => {
                let total = written.max(0) as usize;
                let take = total.min(buffer.len());
                let mut text = String::from_utf8_lossy(&buffer[..take]).into_owned();
                if total > take {
                    text.push_str(&format!("\n… (truncated, {written} bytes total)"));
                }
                Ok(text)
            }
            3 => Err("not found".into()),
            other => Err(format!("managed command text failed: {other}")),
        }
    }

    fn player(
        &self,
        kind: i32,
        connection: i32,
        net_id: u32,
        player_id: i32,
        player_incarnation: u64,
    ) -> Result<(), String> {
        let _guard = self.enter_callback()?;
        // SAFETY: all fields are plain values and the signature matches the managed entry.
        let status =
            unsafe { (self.player)(kind, connection, net_id, player_id, player_incarnation) };
        if status != 0 {
            return Err(format!("managed player event failed: {status}"));
        }
        Ok(())
    }

    fn role_changed(&self, event: &RoleChangeCompleted) -> Result<(), String> {
        let Some(callback) = &self.role_changed else {
            return Ok(());
        };
        let _guard = self.enter_callback()?;
        let value = NativeRoleChanged {
            connection_id: event.connection_id,
            net_id: event.net_id,
            player_id: event.player_id,
            previous_role: i32::from(event.previous_role),
            new_role: i32::from(event.new_role),
            flags: u32::from(event.spawn_flags),
            incarnation: event.player_incarnation,
            reason_ptr: event.change_reason.as_ptr(),
            reason_len: event.change_reason.len() as i32,
        };
        // SAFETY: borrowed reason bytes stay valid for this synchronous call;
        // all other values are copied scalars.
        let status = unsafe { (callback)(&value) };
        if status != 0 {
            return Err(format!("managed role event failed: {status}"));
        }
        Ok(())
    }

    fn plugin_command(&self, event: &mut PluginCommandAttempt) -> Result<(), String> {
        let Some(callback) = &self.plugin_command else {
            return Ok(());
        };
        // First claimant wins: never overwrite a response an earlier subscriber set.
        if event.handled {
            return Ok(());
        }
        if event.args.iter().any(|arg| arg.contains('\0')) {
            return Ok(());
        }
        let args_joined = event.args.join("\0");
        let _guard = self.enter_callback()?;
        // The caller (sl-game dispatch) runs a query attempt first and checks the
        // required permission itself; this adapter only reports (query) or runs (execute).
        let mode = if event.permission_query { 1 } else { 0 };
        let (handled, response, _) =
            self.call_plugin_command(callback, event, &args_joined, mode)?;
        if handled {
            event.handled = true;
            event.response = Some(response);
        }
        Ok(())
    }

    fn plugin_command_list(&self, event: &mut PluginCommandListRequest) -> Result<(), String> {
        let Some(callback) = &self.plugin_command else {
            return Ok(());
        };
        let empty = sl_plugin_api::PluginCommandAttempt {
            name: String::new(),
            args: Vec::new(),
            sender_kind: 0,
            connection_id: None,
            player_incarnation: 0,
            permissions: 0,
            permission_query: false,
            handled: false,
            response: None,
        };
        let _guard = self.enter_callback()?;
        let (claimed, response, truncated) = self.call_plugin_command(callback, &empty, "", 2)?;
        if claimed {
            let mut lines: Vec<&str> = response.lines().filter(|line| !line.is_empty()).collect();
            // A truncated final line is a fragment, not a command name.
            if truncated {
                lines.pop();
            }
            event.names.extend(
                lines
                    .into_iter()
                    .map(str::to_owned)
                    .filter(|name| !name.contains(',')),
            );
        }
        Ok(())
    }

    fn call_plugin_command(
        &self,
        callback: &ManagedFunction<ManagedPluginCommand>,
        event: &PluginCommandAttempt,
        args_joined: &str,
        mode: i32,
    ) -> Result<(bool, String, bool), String> {
        let mut handled = 0i32;
        let mut response_len = 0i32;
        let mut buffer = vec![0u8; 8192];
        let value = NativePluginCommand {
            name_ptr: event.name.as_ptr(),
            name_len: event.name.len() as i32,
            args_ptr: args_joined.as_ptr(),
            args_len: args_joined.len() as i32,
            sender_kind: event.sender_kind,
            connection_id: event.connection_id.unwrap_or(-1),
            incarnation: event.player_incarnation,
            handled: &mut handled,
            response_ptr: buffer.as_mut_ptr(),
            response_cap: buffer.len() as i32,
            response_len: &mut response_len,
            permissions: event.permissions,
            mode,
        };
        // SAFETY: borrowed strings and the response buffer are valid for this synchronous call.
        let status = unsafe { (callback)(&value) };
        if status != 0 {
            return Err(format!("managed plugin command failed: {status}"));
        }
        let shown = usize::try_from(response_len).unwrap_or(0).min(buffer.len());
        let truncated = usize::try_from(response_len).unwrap_or(0) > buffer.len();
        Ok((
            handled != 0,
            String::from_utf8_lossy(&buffer[..shown]).into_owned(),
            truncated,
        ))
    }

    fn before_role_change(&self, event: &mut BeforeRoleChange) -> Result<(), String> {
        let Some(callback) = &self.before_role_change else {
            return Ok(());
        };
        if self.interest_gated
            && EVENT_INTEREST_512[0].load(Ordering::Relaxed) & INTEREST_BEFORE_ROLE == 0
        {
            return Ok(());
        }
        let reason = event.change_reason();
        let mut value = NativeBeforeRoleChange {
            connection_id: event.connection_id(),
            net_id: event.net_id(),
            player_id: event.player_id(),
            previous_role: i32::from(event.previous_role()),
            new_role: i32::from(event.new_role()),
            flags: u32::from(event.spawn_flags()),
            incarnation: event.player_incarnation(),
            reason_ptr: reason.as_ptr(),
            reason_len: reason.len() as i32,
            cancelled: i32::from(event.is_cancelled()),
        };
        let _guard = self.enter_callback()?;
        // SAFETY: the struct is a stack copy borrowed for this synchronous call;
        // the reason string outlives it (owned by the event).
        let status = unsafe { (callback)(&mut value) };
        if status != 0
            || !(0..=1).contains(&value.cancelled)
            || !(-128..=127).contains(&value.new_role)
            || value.flags > u32::from(u8::MAX)
        {
            return Err("invalid managed before-role-change response".into());
        }
        event.set_new_role(value.new_role as i8);
        event.set_spawn_flags(value.flags as u8);
        if value.cancelled != 0 {
            event.cancel();
        }
        Ok(())
    }

    fn player_died(&self, event: &PlayerDied) -> Result<(), String> {
        if self.interest_gated
            && EVENT_INTEREST_512[0].load(Ordering::Relaxed) & INTEREST_PLAYER_DIED == 0
        {
            return Ok(());
        }
        let Some(callback) = &self.player_died else {
            return Ok(());
        };
        let value = NativePlayerDied {
            connection_id: event.connection_id,
            net_id: event.net_id,
            player_id: event.player_id,
            incarnation: event.player_incarnation,
            attacker: event.attacker.unwrap_or_default(),
            has_attacker: i32::from(event.attacker.is_some()),
            kind_tag: i32::from(event.kind_tag),
            translation: i32::from(event.translation),
            damage: f64::from(event.damage),
            attacker_net_id: event.attacker_net_id,
            attacker_player_id: event.attacker_player_id,
            attacker_incarnation: event.attacker_incarnation,
        };
        let _guard = self.enter_callback()?;
        // SAFETY: copied scalars only; signature matches the managed entry.
        let status = unsafe { (callback)(&value) };
        if status != 0 {
            return Err(format!("managed player-died event failed: {status}"));
        }
        Ok(())
    }

    fn player_healed(&self, event: &PlayerHealed) -> Result<(), String> {
        if self.interest_gated
            && EVENT_INTEREST_512[0].load(Ordering::Relaxed) & INTEREST_PLAYER_HEALED == 0
        {
            return Ok(());
        }
        let Some(callback) = &self.player_healed else {
            return Ok(());
        };
        let value = NativePlayerHealed {
            connection_id: event.connection_id,
            net_id: event.net_id,
            player_id: event.player_id,
            incarnation: event.player_incarnation,
            amount: event.amount,
            health_after: event.health_after,
        };
        let _guard = self.enter_callback()?;
        // SAFETY: copied scalars only; signature matches the managed entry.
        let status = unsafe { (callback)(&value) };
        if status != 0 {
            return Err(format!("managed player-healed event failed: {status}"));
        }
        Ok(())
    }

    fn effect_changed(&self, event: &EffectStateChanged) -> Result<(), String> {
        if self.interest_gated
            && EVENT_INTEREST_512[0].load(Ordering::Relaxed) & INTEREST_EFFECT_CHANGED == 0
        {
            return Ok(());
        }
        let Some(callback) = &self.effect_changed else {
            return Ok(());
        };
        let value = NativeEffectStateChanged {
            connection_id: event.connection_id,
            net_id: event.net_id,
            player_id: event.player_id,
            incarnation: event.player_incarnation,
            name_ptr: event.effect_name.as_ptr(),
            name_len: event.effect_name.len() as i32,
            intensity: i32::from(event.intensity),
            enabled: i32::from(event.enabled),
        };
        let _guard = self.enter_callback()?;
        // SAFETY: borrowed name bytes stay valid for this synchronous call.
        let status = unsafe { (callback)(&value) };
        if status != 0 {
            return Err(format!("managed effect-changed event failed: {status}"));
        }
        Ok(())
    }

    fn item_picked_up(&self, event: &ItemPickedUp) -> Result<(), String> {
        if self.interest_gated
            && EVENT_INTEREST_512[0].load(Ordering::Relaxed) & INTEREST_ITEM_PICKED_UP == 0
        {
            return Ok(());
        }
        let Some(callback) = &self.item_picked_up else {
            return Ok(());
        };
        let value = NativeItemEvent {
            connection_id: event.connection_id,
            net_id: event.net_id,
            player_id: event.player_id,
            incarnation: event.player_incarnation,
            serial: event.serial,
            item_type: event.item_type,
            pickup_net_id: event.pickup_net_id,
            previous_serial: 0,
            previous_type: 0,
            source: event.source,
            from_locker: i32::from(event.from_locker),
            reason: 0,
            cause: 0,
        };
        let _guard = self.enter_callback()?;
        // SAFETY: copied scalars only; signature matches the managed entry.
        let status = unsafe { (callback)(&value) };
        if status != 0 {
            return Err(format!("managed item-picked-up event failed: {status}"));
        }
        Ok(())
    }

    fn item_dropped(&self, event: &ItemDropped) -> Result<(), String> {
        if self.interest_gated
            && EVENT_INTEREST_512[0].load(Ordering::Relaxed) & INTEREST_ITEM_DROPPED == 0
        {
            return Ok(());
        }
        let Some(callback) = &self.item_dropped else {
            return Ok(());
        };
        let value = NativeItemEvent {
            connection_id: event.connection_id,
            net_id: event.net_id,
            player_id: event.player_id,
            incarnation: event.player_incarnation,
            serial: event.serial,
            item_type: event.item_type,
            pickup_net_id: event.pickup_net_id,
            previous_serial: 0,
            previous_type: 0,
            source: 0,
            from_locker: 0,
            reason: event.reason,
            cause: 0,
        };
        let _guard = self.enter_callback()?;
        // SAFETY: copied scalars only; signature matches the managed entry.
        let status = unsafe { (callback)(&value) };
        if status != 0 {
            return Err(format!("managed item-dropped event failed: {status}"));
        }
        Ok(())
    }

    fn item_selected(&self, event: &ItemSelected) -> Result<(), String> {
        if self.interest_gated
            && EVENT_INTEREST_512[0].load(Ordering::Relaxed) & INTEREST_ITEM_SELECTED == 0
        {
            return Ok(());
        }
        let Some(callback) = &self.item_selected else {
            return Ok(());
        };
        let value = NativeItemEvent {
            connection_id: event.connection_id,
            net_id: event.net_id,
            player_id: event.player_id,
            incarnation: event.player_incarnation,
            serial: event.serial,
            item_type: event.item_type,
            pickup_net_id: 0,
            previous_serial: event.previous_serial,
            previous_type: event.previous_type,
            source: 0,
            from_locker: 0,
            reason: 0,
            cause: 0,
        };
        let _guard = self.enter_callback()?;
        // SAFETY: copied scalars only; signature matches the managed entry.
        let status = unsafe { (callback)(&value) };
        if status != 0 {
            return Err(format!("managed item-selected event failed: {status}"));
        }
        Ok(())
    }

    fn item_removed(&self, event: &ItemRemoved) -> Result<(), String> {
        if self.interest_gated
            && EVENT_INTEREST_512[0].load(Ordering::Relaxed) & INTEREST_ITEM_REMOVED == 0
        {
            return Ok(());
        }
        let Some(callback) = &self.item_removed else {
            return Ok(());
        };
        let value = NativeItemEvent {
            connection_id: event.connection_id,
            net_id: event.net_id,
            player_id: event.player_id,
            incarnation: event.player_incarnation,
            serial: event.serial,
            item_type: event.item_type,
            pickup_net_id: 0,
            previous_serial: 0,
            previous_type: 0,
            source: 0,
            from_locker: 0,
            reason: 0,
            cause: event.cause,
        };
        let _guard = self.enter_callback()?;
        // SAFETY: copied scalars only; signature matches the managed entry.
        let status = unsafe { (callback)(&value) };
        if status != 0 {
            return Err(format!("managed item-removed event failed: {status}"));
        }
        Ok(())
    }

    fn item_use(
        &self,
        callback: &Option<ManagedFunction<ManagedItemUse>>,
        custom: Option<&sl_plugin_api::ConsumedCustomItem>,
        fields: (i32, u32, i32, u64, u32, i32),
        label: &str,
    ) -> Result<(), String> {
        if self.interest_gated
            && EVENT_INTEREST_512[0].load(Ordering::Relaxed) & INTEREST_ITEM_USE == 0
        {
            return Ok(());
        }
        let Some(callback) = callback else {
            return Ok(());
        };
        let snapshot = custom.map(|item| NativeConsumedCustomItem {
            type_generation: item.type_generation,
            generation: item.generation,
            type_ptr: item.type_id.as_ptr(),
            state_ptr: item.state.as_ptr(),
            type_len: item.type_id.len() as i32,
            state_len: item.state.len() as i32,
        });
        let value = NativeItemUse {
            custom: snapshot
                .as_ref()
                .map_or(std::ptr::null(), std::ptr::from_ref),
            connection_id: fields.0,
            net_id: fields.1,
            player_id: fields.2,
            incarnation: fields.3,
            serial: fields.4,
            item_type: fields.5,
        };
        let _guard = self.enter_callback()?;
        // SAFETY: snapshot and both borrowed UTF-8 strings live for this
        // synchronous callback; the host copies them before plugin dispatch.
        let status = unsafe { (callback)(&value) };
        if status != 0 {
            return Err(format!("managed {label} event failed: {status}"));
        }
        Ok(())
    }

    fn item_use_started(&self, event: &ItemUseStarted) -> Result<(), String> {
        self.item_use(
            &self.item_use_started,
            None,
            (
                event.connection_id,
                event.net_id,
                event.player_id,
                event.player_incarnation,
                event.serial,
                event.item_type,
            ),
            "item-use-started",
        )
    }

    fn item_use_activated(&self, event: &ItemUseActivated) -> Result<(), String> {
        self.item_use(
            &self.item_use_activated,
            None,
            (
                event.connection_id,
                event.net_id,
                event.player_id,
                event.player_incarnation,
                event.serial,
                event.item_type,
            ),
            "item-use-activated",
        )
    }

    fn item_use_completed(&self, event: &ItemUseCompleted) -> Result<(), String> {
        self.item_use(
            &self.item_use_completed,
            event.custom.as_ref(),
            (
                event.connection_id,
                event.net_id,
                event.player_id,
                event.player_incarnation,
                event.serial,
                event.item_type,
            ),
            "item-use-completed",
        )
    }

    fn item_use_cancelled(&self, event: &ItemUseCancelled) -> Result<(), String> {
        self.item_use(
            &self.item_use_cancelled,
            None,
            (
                event.connection_id,
                event.net_id,
                event.player_id,
                event.player_incarnation,
                event.serial,
                event.item_type,
            ),
            "item-use-cancelled",
        )
    }

    fn shot_fired(&self, event: &ShotFired) -> Result<(), String> {
        if self.interest_gated
            && EVENT_INTEREST_512[0].load(Ordering::Relaxed) & INTEREST_SHOT_FIRED == 0
        {
            return Ok(());
        }
        let Some(callback) = &self.shot_fired else {
            return Ok(());
        };
        let value = NativeShotFired {
            connection_id: event.connection_id,
            net_id: event.net_id,
            player_id: event.player_id,
            incarnation: event.player_incarnation,
            serial: event.serial,
            item_type: event.item_type,
            ammo_type: event.ammo_type,
            bullets: event.bullets,
        };
        let _guard = self.enter_callback()?;
        // SAFETY: copied scalars only; signature matches the managed entry.
        let status = unsafe { (callback)(&value) };
        if status != 0 {
            return Err(format!("managed shot-fired event failed: {status}"));
        }
        Ok(())
    }

    fn attachment_changed(&self, event: &AttachmentChanged) -> Result<(), String> {
        if self.interest_gated
            && EVENT_INTEREST_512[0].load(Ordering::Relaxed) & INTEREST_ATTACHMENT_CHANGED == 0
        {
            return Ok(());
        }
        let Some(callback) = &self.attachment_changed else {
            return Ok(());
        };
        let value = NativeAttachmentChanged {
            connection_id: event.connection_id,
            net_id: event.net_id,
            player_id: event.player_id,
            incarnation: event.player_incarnation,
            serial: event.serial,
            item_type: event.item_type,
            old_code: event.old_code,
            new_code: event.new_code,
        };
        let _guard = self.enter_callback()?;
        // SAFETY: copied scalars only; signature matches the managed entry.
        let status = unsafe { (callback)(&value) };
        if status != 0 {
            return Err(format!("managed attachment-changed event failed: {status}"));
        }
        Ok(())
    }

    fn reload_event(
        &self,
        callback: &Option<ManagedFunction<ManagedReloadEvent>>,
        fields: (i32, u32, i32, u64, u32, i32, bool),
        label: &str,
    ) -> Result<(), String> {
        let _ = label;
        if self.interest_gated
            && EVENT_INTEREST_512[0].load(Ordering::Relaxed) & INTEREST_RELOAD == 0
        {
            return Ok(());
        }
        let Some(callback) = callback else {
            return Ok(());
        };
        let value = NativeReloadEvent {
            connection_id: fields.0,
            net_id: fields.1,
            player_id: fields.2,
            incarnation: fields.3,
            serial: fields.4,
            item_type: fields.5,
            unloading: i32::from(fields.6),
        };
        let _guard = self.enter_callback()?;
        // SAFETY: copied scalars only; signature matches the managed entry.
        let status = unsafe { (callback)(&value) };
        if status != 0 {
            return Err(format!("managed reload event failed: {status}"));
        }
        Ok(())
    }

    fn reload_started(&self, event: &ReloadStarted) -> Result<(), String> {
        self.reload_event(
            &self.reload_started,
            (
                event.connection_id,
                event.net_id,
                event.player_id,
                event.player_incarnation,
                event.serial,
                event.item_type,
                event.unloading,
            ),
            "started",
        )
    }

    fn reload_completed(&self, event: &ReloadCompleted) -> Result<(), String> {
        self.reload_event(
            &self.reload_completed,
            (
                event.connection_id,
                event.net_id,
                event.player_id,
                event.player_incarnation,
                event.serial,
                event.item_type,
                event.unloading,
            ),
            "completed",
        )
    }

    fn reload_cancelled(&self, event: &ReloadCancelled) -> Result<(), String> {
        self.reload_event(
            &self.reload_cancelled,
            (
                event.connection_id,
                event.net_id,
                event.player_id,
                event.player_incarnation,
                event.serial,
                event.item_type,
                event.unloading,
            ),
            "cancelled",
        )
    }

    fn door_interacted(&self, event: &DoorInteracted) -> Result<(), String> {
        if self.interest_gated && EVENT_INTEREST_512[0].load(Ordering::Relaxed) & INTEREST_DOOR == 0
        {
            return Ok(());
        }
        let Some(callback) = &self.door_interacted else {
            return Ok(());
        };
        let value = NativeWorldEvent {
            connection_id: event.connection_id,
            net_id: event.net_id,
            player_id: event.player_id,
            incarnation: event.player_incarnation,
            target_net_id: event.door_net_id,
            collider_id: event.collider_id,
            chamber: 0,
            opened: i32::from(event.opened),
        };
        let _guard = self.enter_callback()?;
        // SAFETY: copied scalars only; signature matches the managed entry.
        let status = unsafe { (callback)(&value) };
        if status != 0 {
            return Err(format!("managed door-interacted event failed: {status}"));
        }
        Ok(())
    }

    fn elevator_used(&self, event: &ElevatorUsed) -> Result<(), String> {
        if self.interest_gated
            && EVENT_INTEREST_512[0].load(Ordering::Relaxed) & INTEREST_ELEVATOR == 0
        {
            return Ok(());
        }
        let Some(callback) = &self.elevator_used else {
            return Ok(());
        };
        let value = NativeWorldEvent {
            connection_id: event.connection_id,
            net_id: event.net_id,
            player_id: event.player_id,
            incarnation: event.player_incarnation,
            target_net_id: event.elevator_net_id,
            collider_id: event.collider_id,
            chamber: 0,
            opened: 0,
        };
        let _guard = self.enter_callback()?;
        // SAFETY: copied scalars only; signature matches the managed entry.
        let status = unsafe { (callback)(&value) };
        if status != 0 {
            return Err(format!("managed elevator-used event failed: {status}"));
        }
        Ok(())
    }

    fn locker_toggled(&self, event: &LockerToggled) -> Result<(), String> {
        if self.interest_gated
            && EVENT_INTEREST_512[0].load(Ordering::Relaxed) & INTEREST_LOCKER == 0
        {
            return Ok(());
        }
        let Some(callback) = &self.locker_toggled else {
            return Ok(());
        };
        let value = NativeWorldEvent {
            connection_id: event.connection_id,
            net_id: event.net_id,
            player_id: event.player_id,
            incarnation: event.player_incarnation,
            target_net_id: event.locker_net_id,
            collider_id: event.collider_id,
            chamber: event.chamber,
            opened: i32::from(event.opened),
        };
        let _guard = self.enter_callback()?;
        // SAFETY: copied scalars only; signature matches the managed entry.
        let status = unsafe { (callback)(&value) };
        if status != 0 {
            return Err(format!("managed locker-toggled event failed: {status}"));
        }
        Ok(())
    }

    fn round_event(
        &self,
        callback: &Option<ManagedFunction<ManagedRoundEvent>>,
        bit: u64,
        value: NativeRoundEvent,
        label: &str,
    ) -> Result<(), String> {
        if self.interest_gated && EVENT_INTEREST_512[0].load(Ordering::Relaxed) & bit == 0 {
            return Ok(());
        }
        let Some(callback) = callback else {
            return Ok(());
        };
        let _guard = self.enter_callback()?;
        // SAFETY: copied scalars only; signature matches the managed entry.
        let status = unsafe { (callback)(&value) };
        if status != 0 {
            return Err(format!("managed {label} event failed: {status}"));
        }
        Ok(())
    }

    fn waiting_for_players_entered(&self, event: &WaitingForPlayersEntered) -> Result<(), String> {
        let Some(callback) = &self.waiting_for_players_entered else {
            return Ok(());
        };
        let _guard = self.enter_callback()?;
        // SAFETY: the optional V1 managed entry takes exactly one copied u64.
        let status = unsafe { (callback)(event.scene_id) };
        if status != 0 {
            return Err(format!("managed lobby-entry event failed: {status}"));
        }
        Ok(())
    }

    fn round_started(&self, event: &RoundStarted) -> Result<(), String> {
        self.round_event(
            &self.round_started,
            INTEREST_ROUND_STARTED,
            NativeRoundEvent {
                players_spawned: event.players_spawned,
                winner: 0,
                wave: 0,
                spawned: 0,
                automatic: 0,
            },
            "round-started",
        )
    }

    fn round_ended(&self, event: &RoundEnded) -> Result<(), String> {
        self.round_event(
            &self.round_ended,
            INTEREST_ROUND_ENDED,
            NativeRoundEvent {
                players_spawned: 0,
                winner: event.winner,
                wave: 0,
                spawned: 0,
                automatic: 0,
            },
            "round-ended",
        )
    }

    fn wave_spawned(&self, event: &WaveSpawned) -> Result<(), String> {
        self.round_event(
            &self.wave_spawned,
            INTEREST_WAVE_SPAWNED,
            NativeRoundEvent {
                players_spawned: 0,
                winner: 0,
                wave: event.wave,
                spawned: event.spawned,
                automatic: 0,
            },
            "wave-spawned",
        )
    }

    fn warhead_started(&self, event: &WarheadStarted) -> Result<(), String> {
        self.round_event(
            &self.warhead_started,
            INTEREST_WARHEAD,
            NativeRoundEvent {
                players_spawned: 0,
                winner: 0,
                wave: 0,
                spawned: 0,
                automatic: i32::from(event.automatic),
            },
            "warhead-started",
        )
    }

    fn warhead_detonated(&self, _event: &WarheadDetonated) -> Result<(), String> {
        self.round_event(
            &self.warhead_detonated,
            INTEREST_WARHEAD,
            NativeRoundEvent {
                players_spawned: 0,
                winner: 0,
                wave: 0,
                spawned: 0,
                automatic: 0,
            },
            "warhead-detonated",
        )
    }

    fn ability_used(&self, event: &AbilityUsed) -> Result<(), String> {
        if self.interest_gated
            && EVENT_INTEREST_512[0].load(Ordering::Relaxed) & INTEREST_ABILITY_USED == 0
        {
            return Ok(());
        }
        let Some(callback) = &self.ability_used else {
            return Ok(());
        };
        let value = NativeAbilityUsed {
            connection_id: event.connection_id,
            net_id: event.net_id,
            player_id: event.player_id,
            incarnation: event.player_incarnation,
            role: event.role,
            ability_index: event.ability_index,
        };
        let _guard = self.enter_callback()?;
        // SAFETY: copied scalars only; signature matches the managed entry.
        let status = unsafe { (callback)(&value) };
        if status != 0 {
            return Err(format!("managed ability-used event failed: {status}"));
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn player_world_event(
        &self,
        callback: &Option<ManagedFunction<ManagedWorldEvent>>,
        bit: u64,
        connection_id: i32,
        net_id: u32,
        player_id: i32,
        incarnation: u64,
        target_net_id: u32,
        collider_id: i32,
        chamber: u32,
        opened: i32,
        label: &str,
    ) -> Result<(), String> {
        if self.interest_gated && EVENT_INTEREST_512[0].load(Ordering::Relaxed) & bit == 0 {
            return Ok(());
        }
        let Some(callback) = callback else {
            return Ok(());
        };
        let value = NativeWorldEvent {
            connection_id,
            net_id,
            player_id,
            incarnation,
            target_net_id,
            collider_id,
            chamber,
            opened,
        };
        let _guard = self.enter_callback()?;
        // SAFETY: copied scalars only; signature matches the managed entry.
        let status = unsafe { (callback)(&value) };
        if status != 0 {
            return Err(format!("managed {label} event failed: {status}"));
        }
        Ok(())
    }

    fn generator_started(&self, event: &GeneratorStarted) -> Result<(), String> {
        if event.connection_id < 0 {
            return Ok(());
        }
        self.player_world_event(
            &self.generator_started,
            INTEREST_GENERATOR_STARTED,
            event.connection_id,
            event.net_id,
            event.player_id,
            event.player_incarnation,
            event.generator_net_id,
            GENERATOR_SWITCH_COLLIDER,
            0,
            0,
            "generator-started",
        )
    }

    fn generator_engaged(&self, event: &GeneratorEngaged) -> Result<(), String> {
        self.player_world_event(
            &self.generator_engaged,
            INTEREST_GENERATOR_ENGAGED,
            event.connection_id,
            event.net_id,
            event.player_id,
            event.player_incarnation,
            event.generator_net_id,
            -1,
            0,
            0,
            "generator-engaged",
        )
    }

    fn tesla_shocked(&self, event: &TeslaShocked) -> Result<(), String> {
        if event.connection_id < 0 {
            return Ok(());
        }
        self.player_world_event(
            &self.tesla_shocked,
            INTEREST_TESLA_SHOCKED,
            event.connection_id,
            event.net_id,
            event.player_id,
            event.player_incarnation,
            event.tesla_gate_net_id,
            -1,
            0,
            0,
            "tesla-shocked",
        )
    }

    fn decontamination_phase_changed(
        &self,
        event: &DecontaminationPhaseChanged,
    ) -> Result<(), String> {
        if self.interest_gated
            && EVENT_INTEREST_512[0].load(Ordering::Relaxed) & INTEREST_DECONTAMINATION_PHASE == 0
        {
            return Ok(());
        }
        let Some(callback) = &self.decontamination_phase_changed else {
            return Ok(());
        };
        let value = NativeDecontaminationPhase {
            phase_index: event.phase_index,
            elapsed: event.elapsed,
        };
        let _guard = self.enter_callback()?;
        // SAFETY: copied scalars only; signature matches the managed entry.
        let status = unsafe { (callback)(&value) };
        if status != 0 {
            return Err(format!(
                "managed decontamination-phase event failed: {status}"
            ));
        }
        Ok(())
    }

    fn player_escaped(&self, event: &PlayerEscaped) -> Result<(), String> {
        if event.connection_id < 0 {
            return Ok(());
        }
        if self.interest_gated
            && EVENT_INTEREST_512[0].load(Ordering::Relaxed) & INTEREST_PLAYER_ESCAPED == 0
        {
            return Ok(());
        }
        let Some(callback) = &self.player_escaped else {
            return Ok(());
        };
        let value = NativePlayerEscaped {
            connection_id: event.connection_id,
            net_id: event.net_id,
            player_id: event.player_id,
            incarnation: event.player_incarnation,
            scenario: event.scenario,
            new_role: event.new_role,
        };
        let _guard = self.enter_callback()?;
        // SAFETY: copied scalars only; signature matches the managed entry.
        let status = unsafe { (callback)(&value) };
        if status != 0 {
            return Err(format!("managed player-escaped event failed: {status}"));
        }
        Ok(())
    }

    fn player_teleported(&self, event: &PlayerTeleported) -> Result<(), String> {
        if event.connection_id < 0 {
            return Ok(());
        }
        if self.interest_gated
            && EVENT_INTEREST_512[0].load(Ordering::Relaxed) & INTEREST_PLAYER_TELEPORTED == 0
        {
            return Ok(());
        }
        let Some(callback) = &self.player_teleported else {
            return Ok(());
        };
        let value = NativePlayerTeleported {
            connection_id: event.connection_id,
            net_id: event.net_id,
            player_id: event.player_id,
            incarnation: event.player_incarnation,
            from_x: event.from[0],
            from_y: event.from[1],
            from_z: event.from[2],
            to_x: event.to[0],
            to_y: event.to[1],
            to_z: event.to[2],
        };
        let _guard = self.enter_callback()?;
        // SAFETY: copied scalars only; signature matches the managed entry.
        let status = unsafe { (callback)(&value) };
        if status != 0 {
            return Err(format!("managed player-teleported event failed: {status}"));
        }
        Ok(())
    }

    fn admin_toy_interacted(&self, event: &AdminToyInteracted) -> Result<(), String> {
        if event.connection_id < 0 {
            return Ok(());
        }
        self.player_world_event(
            &self.admin_toy_interacted,
            INTEREST_ADMIN_TOY,
            event.connection_id,
            event.net_id,
            event.player_id,
            event.player_incarnation,
            event.toy_net_id,
            event.collider_id,
            u32::from(event.destroyed),
            i32::from(event.permitted),
            "admin-toy-interacted",
        )
    }

    fn audio_log_playback_started(&self, event: &AudioLogPlaybackStarted) -> Result<(), String> {
        let Some(callback) = &self.audio_log_playback_started else {
            return Ok(());
        };
        let value = NativeWorldEvent {
            connection_id: -1,
            net_id: 0,
            player_id: 0,
            incarnation: 0,
            target_net_id: event.audio_log_net_id,
            collider_id: -1,
            chamber: 0,
            opened: 0,
        };
        let _guard = self.enter_callback()?;
        // SAFETY: this is the existing NativeWorldEvent layout, holding copied scalars
        // for the duration of this synchronous call.
        let status = unsafe { (callback)(&value) };
        if status != 0 {
            return Err(format!("managed audio-log playback event failed: {status}"));
        }
        Ok(())
    }

    fn landline_used(&self, event: &LandlineUsed) -> Result<(), String> {
        if event.connection_id < 0 {
            return Ok(());
        }
        self.player_world_event(
            &self.landline_used,
            INTEREST_LANDLINE_USED,
            event.connection_id,
            event.net_id,
            event.player_id,
            event.player_incarnation,
            event.phone_net_id,
            -1,
            event.state as u32,
            0,
            "landline-used",
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn pocket_dimension(
        &self,
        callback: &Option<ManagedFunction<ManagedPocketDimension>>,
        bit: u64,
        connection_id: i32,
        net_id: u32,
        player_id: i32,
        incarnation: u64,
        attacker_connection_id: i32,
        attacker_net_id: u32,
        attacker_player_id: i32,
        attacker_incarnation: u64,
        label: &str,
    ) -> Result<(), String> {
        if self.interest_gated && EVENT_INTEREST_512[0].load(Ordering::Relaxed) & bit == 0 {
            return Ok(());
        }
        let Some(callback) = callback else {
            return Ok(());
        };
        let value = NativePocketDimension {
            connection_id,
            net_id,
            player_id,
            incarnation,
            attacker_connection_id,
            attacker_net_id,
            attacker_player_id,
            attacker_incarnation,
        };
        let _guard = self.enter_callback()?;
        // SAFETY: copied scalars only; signature matches the managed entry.
        let status = unsafe { (callback)(&value) };
        if status != 0 {
            return Err(format!("managed {label} event failed: {status}"));
        }
        Ok(())
    }

    fn pocket_dimension_captured(&self, event: &PocketDimensionCaptured) -> Result<(), String> {
        if event.connection_id < 0 {
            return Ok(());
        }
        self.pocket_dimension(
            &self.pocket_dimension_captured,
            INTEREST_POCKET_CAPTURED,
            event.connection_id,
            event.net_id,
            event.player_id,
            event.player_incarnation,
            event.attacker_connection_id,
            event.attacker_net_id,
            event.attacker_player_id,
            event.attacker_incarnation,
            "pocket-dimension-captured",
        )
    }

    fn pocket_dimension_escaped(&self, event: &PocketDimensionEscaped) -> Result<(), String> {
        if event.connection_id < 0 {
            return Ok(());
        }
        self.pocket_dimension(
            &self.pocket_dimension_escaped,
            INTEREST_POCKET_ESCAPED,
            event.connection_id,
            event.net_id,
            event.player_id,
            event.player_incarnation,
            -1,
            0,
            0,
            0,
            "pocket-dimension-escaped",
        )
    }

    fn pocket_dimension_failed(&self, event: &PocketDimensionFailed) -> Result<(), String> {
        if event.connection_id < 0 {
            return Ok(());
        }
        self.pocket_dimension(
            &self.pocket_dimension_failed,
            INTEREST_POCKET_FAILED,
            event.connection_id,
            event.net_id,
            event.player_id,
            event.player_incarnation,
            -1,
            0,
            0,
            0,
            "pocket-dimension-failed",
        )
    }

    fn intercom_usage_started(&self, event: &IntercomUsageStarted) -> Result<(), String> {
        if event.connection_id < 0 {
            return Ok(());
        }
        self.player_world_event(
            &self.intercom_usage_started,
            INTEREST_INTERCOM_STARTED,
            event.connection_id,
            event.net_id,
            event.player_id,
            event.player_incarnation,
            0,
            -1,
            0,
            0,
            "intercom-usage-started",
        )
    }

    fn intercom_usage_ended(&self, _event: &IntercomUsageEnded) -> Result<(), String> {
        self.round_event(
            &self.intercom_usage_ended,
            INTEREST_INTERCOM_ENDED,
            NativeRoundEvent {
                players_spawned: 0,
                winner: 0,
                wave: 0,
                spawned: 0,
                automatic: 0,
            },
            "intercom-usage-ended",
        )
    }

    fn scp914_activated(&self, event: &Scp914Activated) -> Result<(), String> {
        if event.connection_id < 0 {
            return Ok(());
        }
        self.player_world_event(
            &self.scp914_activated,
            INTEREST_SCP914_ACTIVATED,
            event.connection_id,
            event.net_id,
            event.player_id,
            event.player_incarnation,
            0,
            -1,
            event.setting as u32,
            0,
            "scp914-activated",
        )
    }

    fn throwable_thrown(&self, event: &ThrowableThrown) -> Result<(), String> {
        if event.connection_id < 0 {
            return Ok(());
        }
        if self.interest_gated
            && EVENT_INTEREST_512[0].load(Ordering::Relaxed) & INTEREST_THROWABLE == 0
        {
            return Ok(());
        }
        let Some(callback) = &self.throwable_thrown else {
            return Ok(());
        };
        let value = NativeThrowableThrown {
            connection_id: event.connection_id,
            net_id: event.net_id,
            player_id: event.player_id,
            incarnation: event.player_incarnation,
            serial: event.serial,
            item_type: event.item_type,
            projectile_net_id: event.projectile_net_id,
            full: i32::from(event.full),
            cooked: i32::from(event.cooked),
        };
        let _guard = self.enter_callback()?;
        // SAFETY: copied scalars only; signature matches the managed entry.
        let status = unsafe { (callback)(&value) };
        if status != 0 {
            return Err(format!("managed throwable-thrown event failed: {status}"));
        }
        Ok(())
    }

    fn warhead_cancelled(&self, event: &WarheadCancelled) -> Result<(), String> {
        self.player_world_event(
            &self.warhead_cancelled,
            INTEREST_WARHEAD_CANCELLED,
            event.connection_id,
            event.net_id,
            event.player_id,
            event.player_incarnation,
            0,
            -1,
            0,
            0,
            "warhead-cancelled",
        )
    }

    fn player_handcuffed(&self, event: &PlayerHandcuffed) -> Result<(), String> {
        if event.connection_id < 0 {
            return Ok(());
        }
        self.pocket_dimension(
            &self.player_handcuffed,
            INTEREST_PLAYER_HANDCUFFED,
            event.connection_id,
            event.net_id,
            event.player_id,
            event.player_incarnation,
            event.attacker_connection_id,
            event.attacker_net_id,
            event.attacker_player_id,
            event.attacker_incarnation,
            "player-handcuffed",
        )
    }

    fn player_handcuffs_removed(&self, event: &PlayerHandcuffsRemoved) -> Result<(), String> {
        if event.connection_id < 0 {
            return Ok(());
        }
        self.pocket_dimension(
            &self.player_handcuffs_removed,
            INTEREST_PLAYER_HANDCUFFS_REMOVED,
            event.connection_id,
            event.net_id,
            event.player_id,
            event.player_incarnation,
            -1,
            0,
            // The cause rides in the attacker_player_id slot (see HostPlayerHandcuffsRemoved).
            event.cause,
            0,
            "player-handcuffs-removed",
        )
    }

    fn cassie_announcement_queued(&self, event: &CassieAnnouncementQueued) -> Result<(), String> {
        if self.interest_gated
            && EVENT_INTEREST_512[0].load(Ordering::Relaxed) & INTEREST_CASSIE_QUEUED == 0
        {
            return Ok(());
        }
        let Some(callback) = &self.cassie_announcement_queued else {
            return Ok(());
        };
        if event.content.len() > 65536 {
            return Ok(());
        }
        let value = NativeCassieQueued {
            content_ptr: event.content.as_ptr(),
            content_len: event.content.len() as i32,
            background: i32::from(event.background),
            subtitles_mode: event.subtitles_mode,
            priority: event.priority,
        };
        let _guard = self.enter_callback()?;
        // SAFETY: the content bytes outlive the synchronous call; signature matches the managed entry.
        let status = unsafe { (callback)(&value) };
        if status != 0 {
            return Err(format!(
                "managed cassie-announcement-queued event failed: {status}"
            ));
        }
        Ok(())
    }

    fn spectating_target_changed(&self, event: &SpectatingTargetChanged) -> Result<(), String> {
        if event.connection_id < 0 {
            return Ok(());
        }
        if self.interest_gated
            && EVENT_INTEREST_512[0].load(Ordering::Relaxed) & INTEREST_SPECTATING_CHANGED == 0
        {
            return Ok(());
        }
        let Some(callback) = &self.spectating_target_changed else {
            return Ok(());
        };
        let value = NativeSpectatingTargetChanged {
            connection_id: event.connection_id,
            net_id: event.net_id,
            player_id: event.player_id,
            incarnation: event.player_incarnation,
            previous_target_net_id: event.previous_target_net_id,
            new_target_net_id: event.new_target_net_id,
            new_target_connection_id: event.new_target_connection_id,
            new_target_player_id: event.new_target_player_id,
            new_target_incarnation: event.new_target_incarnation,
            previous_target_connection_id: event.previous_target_connection_id,
            previous_target_player_id: event.previous_target_player_id,
            previous_target_incarnation: event.previous_target_incarnation,
        };
        let _guard = self.enter_callback()?;
        // SAFETY: copied scalars only; signature matches the managed entry.
        let status = unsafe { (callback)(&value) };
        if status != 0 {
            return Err(format!(
                "managed spectating-target-changed event failed: {status}"
            ));
        }
        Ok(())
    }

    fn radio_toggled(&self, event: &RadioToggled) -> Result<(), String> {
        if event.connection_id < 0 {
            return Ok(());
        }
        self.player_world_event(
            &self.radio_toggled,
            INTEREST_RADIO_TOGGLED,
            event.connection_id,
            event.net_id,
            event.player_id,
            event.player_incarnation,
            event.serial,
            -1,
            event.range as u32,
            i32::from(event.enabled),
            "radio-toggled",
        )
    }

    fn warhead_lever_toggled(&self, event: &WarheadLeverToggled) -> Result<(), String> {
        if event.connection_id < 0 {
            return Ok(());
        }
        self.player_world_event(
            &self.warhead_lever_toggled,
            INTEREST_WARHEAD_LEVER,
            event.connection_id,
            event.net_id,
            event.player_id,
            event.player_incarnation,
            event.panel_net_id,
            -1,
            0,
            i32::from(event.enabled),
            "warhead-lever-toggled",
        )
    }

    fn generator_unlocked(&self, event: &GeneratorUnlocked) -> Result<(), String> {
        if event.connection_id < 0 {
            return Ok(());
        }
        self.player_world_event(
            &self.generator_unlocked,
            INTEREST_GENERATOR_UNLOCKED,
            event.connection_id,
            event.net_id,
            event.player_id,
            event.player_incarnation,
            event.generator_net_id,
            0,
            0,
            0,
            "generator-unlocked",
        )
    }

    fn generator_door_toggled(&self, event: &GeneratorDoorToggled) -> Result<(), String> {
        if event.connection_id < 0 {
            return Ok(());
        }
        self.player_world_event(
            &self.generator_door_toggled,
            INTEREST_GENERATOR_DOOR,
            event.connection_id,
            event.net_id,
            event.player_id,
            event.player_incarnation,
            event.generator_net_id,
            0,
            0,
            i32::from(event.opened),
            "generator-door-toggled",
        )
    }

    fn generator_activation_stopped(
        &self,
        event: &GeneratorActivationStopped,
    ) -> Result<(), String> {
        if event.connection_id < 0 {
            return Ok(());
        }
        self.player_world_event(
            &self.generator_activation_stopped,
            INTEREST_GENERATOR_STOPPED,
            event.connection_id,
            event.net_id,
            event.player_id,
            event.player_incarnation,
            event.generator_net_id,
            if event.via_cancel_button {
                GENERATOR_CANCEL_COLLIDER
            } else {
                GENERATOR_SWITCH_COLLIDER
            },
            0,
            i32::from(event.via_cancel_button),
            "generator-activation-stopped",
        )
    }

    fn voice_channel_changed(&self, event: &VoiceChannelChanged) -> Result<(), String> {
        if event.connection_id < 0 {
            return Ok(());
        }
        self.player_world_event(
            &self.voice_channel_changed,
            INTEREST_VOICE_CHANNEL,
            event.connection_id,
            event.net_id,
            event.player_id,
            event.player_incarnation,
            0,
            -1,
            event.channel as u32,
            0,
            "voice-channel-changed",
        )
    }

    fn mute_flags_changed(&self, event: &MuteFlagsChanged) -> Result<(), String> {
        if event.connection_id < 0 {
            return Ok(());
        }
        self.player_world_event(
            &self.mute_flags_changed,
            INTEREST_MUTE_FLAGS,
            event.connection_id,
            event.net_id,
            event.player_id,
            event.player_incarnation,
            0,
            -1,
            event.flags as u32,
            0,
            "mute-flags-changed",
        )
    }

    fn round_restart_requested(&self, event: &RoundRestartRequested) -> Result<(), String> {
        self.round_event(
            &self.round_restart_requested,
            INTEREST_ROUND_RESTART_REQUESTED,
            NativeRoundEvent {
                players_spawned: 0,
                winner: 0,
                wave: 0,
                spawned: 0,
                automatic: i32::from(event.automatic),
            },
            "round-restart-requested",
        )
    }

    fn round_restarted(&self, _event: &RoundRestarted) -> Result<(), String> {
        self.round_event(
            &self.round_restarted,
            INTEREST_ROUND_RESTARTED,
            NativeRoundEvent {
                players_spawned: 0,
                winner: 0,
                wave: 0,
                spawned: 0,
                automatic: 0,
            },
            "round-restarted",
        )
    }

    fn scp914_knob_changed(&self, event: &Scp914KnobChanged) -> Result<(), String> {
        if event.connection_id < 0 {
            return Ok(());
        }
        self.player_world_event(
            &self.scp914_knob_changed,
            INTEREST_SCP914_KNOB,
            event.connection_id,
            event.net_id,
            event.player_id,
            event.player_incarnation,
            0,
            event.previous,
            event.current as u32,
            0,
            "scp914-knob-changed",
        )
    }

    fn grenade_exploded(&self, event: &GrenadeExploded) -> Result<(), String> {
        if !event.position.iter().all(|v| v.is_finite()) {
            return Ok(());
        }
        if self.interest_gated
            && EVENT_INTEREST_512[0].load(Ordering::Relaxed) & INTEREST_GRENADE_EXPLODED == 0
        {
            return Ok(());
        }
        let Some(callback) = &self.grenade_exploded else {
            return Ok(());
        };
        let value = NativeGrenadeExploded {
            attacker_connection_id: event.attacker_connection_id,
            attacker_net_id: event.attacker_net_id,
            attacker_player_id: event.attacker_player_id,
            attacker_incarnation: event.attacker_incarnation,
            position_x: event.position[0],
            position_y: event.position[1],
            position_z: event.position[2],
        };
        let _guard = self.enter_callback()?;
        // SAFETY: copied scalars only; signature matches the managed entry.
        let status = unsafe { (callback)(&value) };
        if status != 0 {
            return Err(format!("managed grenade-exploded event failed: {status}"));
        }
        Ok(())
    }

    fn jailbird_attacked(&self, event: &JailbirdAttacked) -> Result<(), String> {
        if event.connection_id < 0 || !event.damage.is_finite() || event.damage < 0.0 {
            return Ok(());
        }
        if self.interest_gated
            && EVENT_INTEREST_512[0].load(Ordering::Relaxed) & INTEREST_JAILBIRD_ATTACKED == 0
        {
            return Ok(());
        }
        let Some(callback) = &self.jailbird_attacked else {
            return Ok(());
        };
        let value = NativeJailbirdAttacked {
            connection_id: event.connection_id,
            net_id: event.net_id,
            player_id: event.player_id,
            incarnation: event.player_incarnation,
            serial: event.serial,
            charged: i32::from(event.charged),
            hit_player: i32::from(event.hit_player),
            damage: event.damage,
        };
        let _guard = self.enter_callback()?;
        // SAFETY: copied scalars only; signature matches the managed entry.
        let status = unsafe { (callback)(&value) };
        if status != 0 {
            return Err(format!("managed jailbird-attacked event failed: {status}"));
        }
        Ok(())
    }

    fn jailbird_exploded(&self, event: &JailbirdExploded) -> Result<(), String> {
        if event.connection_id < 0 {
            return Ok(());
        }
        if self.interest_gated
            && EVENT_INTEREST_512[0].load(Ordering::Relaxed) & INTEREST_JAILBIRD_EXPLODED == 0
        {
            return Ok(());
        }
        let Some(callback) = &self.jailbird_exploded else {
            return Ok(());
        };
        let value = NativeItemUse {
            custom: std::ptr::null(),
            connection_id: event.connection_id,
            net_id: event.net_id,
            player_id: event.player_id,
            incarnation: event.player_incarnation,
            serial: event.serial,
            item_type: production_jailbird_item_type(),
        };
        let _guard = self.enter_callback()?;
        // SAFETY: copied scalars only; signature matches the managed entry.
        let status = unsafe { (callback)(&value) };
        if status != 0 {
            return Err(format!("managed jailbird-exploded event failed: {status}"));
        }
        Ok(())
    }

    fn scp914_cycle_completed(&self, event: &Scp914CycleCompleted) -> Result<(), String> {
        self.player_world_event(
            &self.scp914_cycle_completed,
            INTEREST_SCP914_CYCLE_COMPLETED,
            event.connection_id,
            event.net_id,
            event.player_id,
            event.player_incarnation,
            0,
            event.mode,
            event.setting as u32,
            0,
            "scp914-cycle-completed",
        )
    }

    fn warhead_panel_unlocked(&self, event: &WarheadPanelUnlocked) -> Result<(), String> {
        if event.connection_id < 0 {
            return Ok(());
        }
        self.player_world_event(
            &self.warhead_panel_unlocked,
            INTEREST_WARHEAD_PANEL_UNLOCKED,
            event.connection_id,
            event.net_id,
            event.player_id,
            event.player_incarnation,
            event.panel_net_id,
            -1,
            0,
            0,
            "warhead-panel-unlocked",
        )
    }

    fn voice_started_transmitting(&self, event: &VoiceStartedTransmitting) -> Result<(), String> {
        if event.connection_id < 0 {
            return Ok(());
        }
        self.player_world_event(
            &self.voice_started_transmitting,
            INTEREST_VOICE_STARTED,
            event.connection_id,
            event.net_id,
            event.player_id,
            event.player_incarnation,
            0,
            -1,
            0,
            0,
            "voice-started-transmitting",
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn item_use_event(
        &self,
        callback: &Option<ManagedFunction<ManagedItemUse>>,
        bit: u64,
        connection_id: i32,
        net_id: u32,
        player_id: i32,
        incarnation: u64,
        serial: u32,
        item_type: i32,
        label: &str,
    ) -> Result<(), String> {
        if self.interest_gated && EVENT_INTEREST_512[0].load(Ordering::Relaxed) & bit == 0 {
            return Ok(());
        }
        let Some(callback) = callback else {
            return Ok(());
        };
        let value = NativeItemUse {
            custom: std::ptr::null(),
            connection_id,
            net_id,
            player_id,
            incarnation,
            serial,
            item_type,
        };
        let _guard = self.enter_callback()?;
        // SAFETY: copied scalars only; signature matches the managed entry.
        let status = unsafe { (callback)(&value) };
        if status != 0 {
            return Err(format!("managed {label} event failed: {status}"));
        }
        Ok(())
    }

    fn dry_fired(&self, event: &DryFired) -> Result<(), String> {
        if event.connection_id < 0 {
            return Ok(());
        }
        self.item_use_event(
            &self.dry_fired,
            INTEREST_DRY_FIRED,
            event.connection_id,
            event.net_id,
            event.player_id,
            event.player_incarnation,
            event.serial,
            event.item_type,
            "dry-fired",
        )
    }

    fn microhid_exploded(&self, event: &MicroHidExploded) -> Result<(), String> {
        if event.connection_id < 0 {
            return Ok(());
        }
        self.item_use_event(
            &self.microhid_exploded,
            INTEREST_MICROHID_EXPLODED,
            event.connection_id,
            event.net_id,
            event.player_id,
            event.player_incarnation,
            event.serial,
            MICRO_HID_ITEM_TYPE,
            "microhid-exploded",
        )
    }

    fn microhid_wind_down(&self, event: &MicroHidWindDown) -> Result<(), String> {
        if event.connection_id < 0
            || !event.readiness.is_finite()
            || event.readiness < 0.0
            || event.readiness > 1.0
        {
            return Ok(());
        }
        if self.interest_gated
            && EVENT_INTEREST_512[0].load(Ordering::Relaxed) & INTEREST_MICROHID_WIND_DOWN == 0
        {
            return Ok(());
        }
        let Some(callback) = &self.microhid_wind_down else {
            return Ok(());
        };
        // Readiness rides in the damage slot of NativeJailbirdAttacked (charged=0, hit_player=1 constants).
        let value = NativeJailbirdAttacked {
            connection_id: event.connection_id,
            net_id: event.net_id,
            player_id: event.player_id,
            incarnation: event.player_incarnation,
            serial: event.serial,
            charged: 0,
            hit_player: 1,
            damage: event.readiness,
        };
        let _guard = self.enter_callback()?;
        // SAFETY: copied scalars only; signature matches the managed entry.
        let status = unsafe { (callback)(&value) };
        if status != 0 {
            return Err(format!("managed microhid-wind-down event failed: {status}"));
        }
        Ok(())
    }

    fn before_custom_effect_applied(
        &self,
        event: &mut BeforeCustomEffectApplied,
    ) -> Result<(), String> {
        if event.connection_id < 0 {
            return Ok(());
        }
        if self.interest_gated
            && EVENT_INTEREST_512[0].load(Ordering::Relaxed) & INTEREST_CUSTOM_EFFECT_BEFORE == 0
        {
            return Ok(());
        }
        let mut value = NativeCustomEffectBefore {
            connection_id: event.connection_id,
            net_id: event.net_id,
            player_id: event.player_id,
            incarnation: event.player_incarnation,
            type_ptr: event.type_id.as_ptr(),
            type_len: event.type_id.len() as i32,
            intensity: event.intensity,
            duration: event.duration,
            heal_per_sec: event.heal_per_sec,
            cancelled: i32::from(event.is_cancelled()),
        };
        let _guard = self.enter_callback()?;
        // SAFETY: the type-id bytes outlive the synchronous call; the struct
        // is copied scalars plus that borrow, mutated back by the callee.
        let status = unsafe { (self.custom_effect_before)(&mut value) };
        if status != 0
            || !(0..=1).contains(&value.cancelled)
            || !value.intensity.is_finite()
            || !value.duration.is_finite()
            || !value.heal_per_sec.is_finite()
        {
            return Err("invalid managed before-custom-effect response".into());
        }
        event.intensity = value.intensity;
        event.duration = value.duration;
        event.heal_per_sec = value.heal_per_sec;
        if value.cancelled != 0 {
            event.cancel();
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn custom_effect_notification(
        &self,
        callback: &Option<ManagedFunction<ManagedCustomEffect>>,
        bit: u64,
        connection_id: i32,
        net_id: u32,
        player_id: i32,
        incarnation: u64,
        type_id: &str,
        generation: u64,
        intensity: f32,
        remaining: f32,
        cause: i32,
        label: &str,
    ) -> Result<(), String> {
        if connection_id < 0 {
            return Ok(());
        }
        if self.interest_gated && EVENT_INTEREST_512[0].load(Ordering::Relaxed) & bit == 0 {
            return Ok(());
        }
        let Some(callback) = callback else {
            return Ok(());
        };
        let value = NativeCustomEffect {
            connection_id,
            net_id,
            player_id,
            incarnation,
            type_ptr: type_id.as_ptr(),
            type_len: type_id.len() as i32,
            generation,
            intensity,
            remaining,
            cause,
        };
        let _guard = self.enter_callback()?;
        // SAFETY: the type-id bytes outlive the synchronous call.
        let status = unsafe { (callback)(&value) };
        if status != 0 {
            return Err(format!("managed {label} event failed: {status}"));
        }
        Ok(())
    }

    fn custom_effect_applied(&self, event: &CustomEffectApplied) -> Result<(), String> {
        self.custom_effect_notification(
            &self.custom_effect_applied,
            INTEREST_CUSTOM_EFFECT_APPLIED,
            event.connection_id,
            event.net_id,
            event.player_id,
            event.player_incarnation,
            &event.type_id,
            event.instance_generation,
            event.intensity,
            event.duration,
            0,
            "custom-effect-applied",
        )
    }

    fn custom_effect_removed(&self, event: &CustomEffectRemoved) -> Result<(), String> {
        self.custom_effect_notification(
            &self.custom_effect_removed,
            INTEREST_CUSTOM_EFFECT_REMOVED,
            event.connection_id,
            event.net_id,
            event.player_id,
            event.player_incarnation,
            &event.type_id,
            event.instance_generation,
            0.0,
            0.0,
            event.cause,
            "custom-effect-removed",
        )
    }

    fn custom_effect_ticked(&self, event: &CustomEffectTicked) -> Result<(), String> {
        self.custom_effect_notification(
            &self.custom_effect_ticked,
            INTEREST_CUSTOM_EFFECT_TICKED,
            event.connection_id,
            event.net_id,
            event.player_id,
            event.player_incarnation,
            &event.type_id,
            event.instance_generation,
            event.intensity,
            event.remaining,
            0,
            "custom-effect-ticked",
        )
    }

    fn connection(&self, kind: i32, connection_id: i32) -> Result<(), String> {
        let _guard = self.enter_callback()?;
        // SAFETY: plain integer arguments match the managed entry signature.
        let status = unsafe { (self.connection)(kind, connection_id) };
        if status != 0 {
            return Err(format!("managed connection event failed: {status}"));
        }
        Ok(())
    }

    fn connection_opening(&self, event: &mut ConnectionOpening) -> Result<(), String> {
        let _guard = self.enter_callback()?;
        let mut value = NativeConnectionOpening {
            connection_id: event.connection_id(),
            cancelled: i32::from(event.is_cancelled()),
        };
        // SAFETY: the stack value is borrowed for the synchronous call.
        let status = unsafe { (self.connection_opening)(&mut value) };
        if status != 0 || !(0..=1).contains(&value.cancelled) {
            return Err("invalid managed connection opening response".into());
        }
        if value.cancelled != 0 {
            event.cancel();
        }
        Ok(())
    }

    fn damage(&self, event: &mut BeforeDamage) -> Result<(), String> {
        if self.interest_gated
            && EVENT_INTEREST_512[0].load(Ordering::Relaxed) & INTEREST_DAMAGE == 0
        {
            return Ok(());
        }
        let _guard = self.enter_callback()?;
        let original = event.damage();
        let mut value = NativeDamage {
            victim: event.victim(),
            attacker: event.attacker().unwrap_or_default(),
            has_attacker: i32::from(event.attacker().is_some()),
            cancelled: i32::from(event.is_cancelled()),
            damage: f64::from(original),
            kind_tag: i32::from(event.kind_tag()),
            translation: i32::from(event.translation()),
            attacker_net_id: event.attacker_net_id(),
            attacker_player_id: event.attacker_player_id(),
            attacker_incarnation: event.attacker_incarnation(),
            victim_net_id: event.victim_net_id(),
            victim_player_id: event.victim_player_id(),
            victim_incarnation: event.victim_incarnation(),
            victim_role: i32::from(event.victim_role()),
            victim_is_scp: i32::from(event.victim_is_scp()),
            victim_god_mode: i32::from(event.victim_is_god_mode()),
        };
        // SAFETY: the value is a C-layout stack object borrowed for the synchronous call.
        let status = unsafe { (self.damage)(&mut value) };
        if status != 0 || !(0..=1).contains(&value.cancelled) || !value.damage.is_finite() {
            return Err("invalid managed damage response".into());
        }
        if value.damage as f32 != original {
            if !(0.0..=f64::from(sl_plugin_api::MAX_PLUGIN_DAMAGE)).contains(&value.damage) {
                return Err("invalid managed damage value".into());
            }
            event.set_damage(value.damage as f32);
        }
        if value.cancelled != 0 {
            event.cancel();
        }
        Ok(())
    }

    /// Game-state FFI is only available while a managed callback is on this thread's stack.
    pub fn game_state_allowed(&self) -> bool {
        self.callbacks.game_state_allowed()
    }

    /// Service dispatch uses the existing owner/active check. A managed stock
    /// Medkit admission is also read-only with respect to native services.
    pub fn service_dispatch_allowed(&self) -> bool {
        self.check().is_ok() && !self.in_medkit_start.load(Ordering::Acquire)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn call_managed_service(
        &self,
        service_ptr: *const u8,
        service_len: i32,
        version: u32,
        method_ptr: *const u8,
        method_len: i32,
        args_ptr: *const u8,
        args_len: i32,
        out_ptr: *mut u8,
        out_len: i32,
        out_written: *mut i32,
    ) -> i32 {
        let _guard = match self.enter_callback() {
            Ok(guard) => guard,
            Err(_) => return 2,
        };
        let mut args = ManagedServiceCallArgs {
            service_ptr,
            service_len,
            version,
            method_ptr,
            method_len,
            args_ptr,
            args_len,
            out_ptr,
            out_len,
            out_written,
        };
        unsafe { (self.managed_service_call)(&mut args) }
    }

    /// Install or replace the game-state API exposed to managed plugins.
    pub fn set_game_api(&self, api: GameApi) -> Result<(), String> {
        let _guard = self.enter_callback()?;
        // SAFETY: the managed host checks thread affinity and catches exceptions.
        let status = unsafe {
            (self.set_game_api)(
                GAME_API_TABLE_VERSION,
                std::mem::size_of::<GameApi>() as u32,
                &api as *const GameApi,
            )
        };
        if status != 0 {
            return Err(format!("managed game API setup failed: {status}"));
        }
        Ok(())
    }

    /// Returns false for a legacy managed host without the optional export.
    pub fn set_player_api(&self, api: PlayerApiV1) -> Result<bool, String> {
        let _guard = self.enter_callback()?;
        let Some(setter) = &self.set_player_api else {
            return Ok(false);
        };
        // SAFETY: the managed setter verifies both version and table size before copying.
        let status = unsafe {
            (setter)(
                PLAYER_API_VERSION,
                std::mem::size_of::<PlayerApiV1>() as u32,
                &api,
            )
        };
        if status != 0 {
            return Err(format!("managed player API setup failed: {status}"));
        }
        Ok(true)
    }

    /// Optional gameplay extension, independently negotiated from the player extension.
    pub fn set_gameplay_api(&self, api: GameplayApiV1) -> Result<bool, String> {
        let _guard = self.enter_callback()?;
        let Some(setter) = &self.set_gameplay_api else {
            return Ok(false);
        };
        // SAFETY: the managed setter verifies version and size before copying.
        let status = unsafe { (setter)(1, std::mem::size_of::<GameplayApiV1>() as u32, &api) };
        if status != 0 {
            return Err(format!("managed gameplay API setup failed: {status}"));
        }
        Ok(true)
    }

    pub fn set_world_api(&self, api: WorldApiV1) -> Result<bool, String> {
        let _guard = self.enter_callback()?;
        let Some(setter) = &self.set_world_api else {
            return Ok(false);
        };
        // SAFETY: matching trusted managed assembly validates version and size.
        let status = unsafe { (setter)(1, std::mem::size_of::<WorldApiV1>() as u32, &api) };
        if status != 0 {
            return Err(format!("managed world API setup failed: {status}"));
        }
        Ok(true)
    }

    /// Independently versioned optional Ready player view read.
    pub fn set_player_view_api(&self, api: PlayerViewApiV1) -> Result<bool, String> {
        let _guard = self.enter_callback()?;
        let Some(setter) = &self.set_player_view_api else {
            return Ok(false);
        };
        // SAFETY: matching trusted managed assembly validates version and exact table size.
        let status = unsafe { (setter)(1, std::mem::size_of::<PlayerViewApiV1>() as u32, &api) };
        if status != 0 {
            return Err(format!("managed player view API setup failed: {status}"));
        }
        Ok(true)
    }

    /// Independently versioned, optional light extension. ABI22 is unchanged.
    pub fn set_private_point_light_api(&self, api: PrivatePointLightApiV1) -> Result<bool, String> {
        let _guard = self.enter_callback()?;
        let Some(setter) = &self.set_private_point_light_api else {
            return Ok(false);
        };
        // SAFETY: matching trusted managed assembly validates version and exact table size.
        let status = unsafe {
            (setter)(
                1,
                std::mem::size_of::<PrivatePointLightApiV1>() as u32,
                &api,
            )
        };
        if status != 0 {
            return Err(format!(
                "managed private point light API setup failed: {status}"
            ));
        }
        Ok(true)
    }

    /// Optional method-only negotiation callback, installed before plugins activate.
    ///
    /// # Safety
    /// The callback and context must remain valid while the managed host is active.
    pub unsafe fn set_negotiated_services(
        &self,
        call: NegotiatedServiceFn,
        context: *mut (),
    ) -> Result<bool, String> {
        let _guard = self.enter_callback()?;
        let Some(setter) = &self.set_negotiated_services else {
            return Ok(false);
        };
        // SAFETY: matching trusted managed assembly validates the version, pointer size and nullable context.
        let status = unsafe {
            (setter)(
                1,
                std::mem::size_of::<NegotiatedServiceFn>(),
                call as *const (),
                context,
            )
        };
        if status != 0 {
            return Err(format!(
                "negotiated service dispatch setup failed: {status}"
            ));
        }
        Ok(true)
    }

    /// Aggregated per-plugin costs accumulated since the last take. Empty when the managed
    /// assembly predates the optional cost-sink export.
    pub fn cost_snapshot(&self) -> Vec<CostSnapshot> {
        self.costs.snapshot()
    }

    pub fn take_cost_snapshot(&self) -> Vec<CostSnapshot> {
        self.costs.take_snapshot()
    }

    pub fn shutdown(&self) -> Result<(), String> {
        self.callbacks.ensure_idle()?;
        if !self.callbacks.active.load(Ordering::Acquire) {
            return Ok(());
        }
        // SAFETY: the managed host checks thread affinity and catches exceptions. Stopping first
        // keeps the cost sink alive if the managed side refuses to shut down; the token must not
        // be retired while a failed stop may still dispatch callbacks that measure costs.
        let status = unsafe { (self.stop)() };
        if status != 0 {
            // Older hosts do not reliably distinguish refusal from partial stop.
            // Keep every native lifetime for a retry or the existing force detach.
            return Err(format!("managed shutdown failed: {status}"));
        }
        if let Some(setter) = &self.set_cost_sink {
            // SAFETY: a zero context tells the managed host to forget the sink; `no_cost_sink`
            // is a valid function pointer for the duration of this synchronous call.
            let _ = unsafe { (setter)(0, no_cost_sink as CostSinkFn) };
        }
        clear_interest512();
        damage_patch::detach(self);
        medkit_activation::detach(self);
        medkit_start_admission::detach(self);
        cost::release_sink(self.cost_sink_token);
        self.callbacks.active.store(false, Ordering::Release);
        *self
            .subscription_lifetime
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = None;
        Ok(())
    }

    /// Last-resort detach after the managed host refused StopHost: release every
    /// host-side claim (cost sink token, interest, subscriptions) so a later start
    /// is not bricked by this leaked generation. Managed callbacks are disabled
    /// via `active=false` before tokens are dropped.
    pub fn force_detach(&self) {
        clear_interest512();
        self.callbacks.active.store(false, Ordering::Release);
        if let Some(setter) = &self.set_cost_sink {
            // SAFETY: zero context forgets the sink; the managed side may already be gone.
            let _ = unsafe { (setter)(0, no_cost_sink as CostSinkFn) };
        }
        damage_patch::detach(self);
        medkit_activation::detach(self);
        medkit_start_admission::detach(self);
        cost::release_sink(self.cost_sink_token);
        *self
            .subscription_lifetime
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = None;
    }
}

/// Subscribe managed handlers to the existing synchronous event bus.
pub fn attach(bus: &mut EventBus, host: &Arc<Host>) -> Result<(), RegistrationExhausted> {
    let group = bus.new_group()?;
    macro_rules! subscribe {
        ($ty:ty, $body:expr) => {{
            let host_ref = Arc::downgrade(host);
            let lifetime = host.subscription_lifetime();
            if let Err(error) =
                bus.subscribe_scoped::<$ty>(Some(group), 0, lifetime, move |event| {
                    if let Some(host) = host_ref.upgrade()
                        && host.is_active()
                        && let Err(error) = $body(&host, event)
                    {
                        eprintln!("SLForge: {error}");
                    }
                })
            {
                bus.unsubscribe_group(group);
                return Err(error);
            }
        }};
    }
    subscribe!(ConnectionOpening, |h: &Host, e: &mut ConnectionOpening| h
        .connection_opening(e));
    subscribe!(ConnectionOpened, |h: &Host, e: &mut ConnectionOpened| h
        .connection(1, e.connection_id));
    subscribe!(ConnectionClosed, |h: &Host, e: &mut ConnectionClosed| h
        .connection(2, e.connection_id));
    subscribe!(PlayerAdded, |h: &Host, e: &mut PlayerAdded| h.player(
        1,
        e.connection_id,
        e.net_id,
        e.player_id,
        e.player_incarnation
    ));
    subscribe!(PlayerJoined, |h: &Host, e: &mut PlayerJoined| h.player(
        2,
        e.connection_id,
        e.net_id,
        e.player_id,
        e.player_incarnation
    ));
    subscribe!(PlayerLeaving, |h: &Host, e: &mut PlayerLeaving| h.player(
        3,
        e.connection_id,
        e.net_id,
        e.player_id,
        e.player_incarnation
    ));
    subscribe!(BeforeDamage, |h: &Host, e: &mut BeforeDamage| h.damage(e));
    if host.role_changed.is_some() {
        subscribe!(
            RoleChangeCompleted,
            |h: &Host, e: &mut RoleChangeCompleted| h.role_changed(e)
        );
    }
    if host.before_role_change.is_some() {
        subscribe!(BeforeRoleChange, |h: &Host, e: &mut BeforeRoleChange| h
            .before_role_change(e));
    }
    if host.player_died.is_some() {
        subscribe!(PlayerDied, |h: &Host, e: &mut PlayerDied| h.player_died(e));
    }
    if host.player_healed.is_some() {
        subscribe!(PlayerHealed, |h: &Host, e: &mut PlayerHealed| h
            .player_healed(e));
    }
    if host.effect_changed.is_some() {
        subscribe!(
            EffectStateChanged,
            |h: &Host, e: &mut EffectStateChanged| h.effect_changed(e)
        );
    }
    if host.item_picked_up.is_some() {
        subscribe!(ItemPickedUp, |h: &Host, e: &mut ItemPickedUp| h
            .item_picked_up(e));
    }
    if host.item_dropped.is_some() {
        subscribe!(ItemDropped, |h: &Host, e: &mut ItemDropped| h
            .item_dropped(e));
    }
    if host.item_selected.is_some() {
        subscribe!(ItemSelected, |h: &Host, e: &mut ItemSelected| h
            .item_selected(e));
    }
    if host.item_removed.is_some() {
        subscribe!(ItemRemoved, |h: &Host, e: &mut ItemRemoved| h
            .item_removed(e));
    }
    if host.item_use_started.is_some() {
        subscribe!(ItemUseStarted, |h: &Host, e: &mut ItemUseStarted| h
            .item_use_started(e));
    }
    if host.item_use_activated.is_some() {
        subscribe!(ItemUseActivated, |h: &Host, e: &mut ItemUseActivated| h
            .item_use_activated(e));
    }
    if host.item_use_completed.is_some() {
        subscribe!(ItemUseCompleted, |h: &Host, e: &mut ItemUseCompleted| h
            .item_use_completed(e));
    }
    if host.item_use_cancelled.is_some() {
        subscribe!(ItemUseCancelled, |h: &Host, e: &mut ItemUseCancelled| h
            .item_use_cancelled(e));
    }
    if host.shot_fired.is_some() {
        subscribe!(ShotFired, |h: &Host, e: &mut ShotFired| h.shot_fired(e));
    }
    if host.attachment_changed.is_some() {
        subscribe!(AttachmentChanged, |h: &Host, e: &mut AttachmentChanged| h
            .attachment_changed(e));
    }
    if host.reload_started.is_some() {
        subscribe!(ReloadStarted, |h: &Host, e: &mut ReloadStarted| h
            .reload_started(e));
    }
    if host.reload_completed.is_some() {
        subscribe!(ReloadCompleted, |h: &Host, e: &mut ReloadCompleted| h
            .reload_completed(e));
    }
    if host.reload_cancelled.is_some() {
        subscribe!(ReloadCancelled, |h: &Host, e: &mut ReloadCancelled| h
            .reload_cancelled(e));
    }
    if host.door_interacted.is_some() {
        subscribe!(DoorInteracted, |h: &Host, e: &mut DoorInteracted| h
            .door_interacted(e));
    }
    if host.elevator_used.is_some() {
        subscribe!(ElevatorUsed, |h: &Host, e: &mut ElevatorUsed| h
            .elevator_used(e));
    }
    if host.locker_toggled.is_some() {
        subscribe!(LockerToggled, |h: &Host, e: &mut LockerToggled| h
            .locker_toggled(e));
    }
    if host.waiting_for_players_entered.is_some() {
        subscribe!(
            WaitingForPlayersEntered,
            |h: &Host, e: &mut WaitingForPlayersEntered| h.waiting_for_players_entered(e)
        );
    }
    if host.round_started.is_some() {
        subscribe!(RoundStarted, |h: &Host, e: &mut RoundStarted| h
            .round_started(e));
    }
    if host.round_ended.is_some() {
        subscribe!(RoundEnded, |h: &Host, e: &mut RoundEnded| h.round_ended(e));
    }
    if host.wave_spawned.is_some() {
        subscribe!(WaveSpawned, |h: &Host, e: &mut WaveSpawned| h
            .wave_spawned(e));
    }
    if host.warhead_started.is_some() {
        subscribe!(WarheadStarted, |h: &Host, e: &mut WarheadStarted| h
            .warhead_started(e));
    }
    if host.warhead_detonated.is_some() {
        subscribe!(WarheadDetonated, |h: &Host, e: &mut WarheadDetonated| h
            .warhead_detonated(e));
    }
    if host.ability_used.is_some() {
        subscribe!(AbilityUsed, |h: &Host, e: &mut AbilityUsed| h
            .ability_used(e));
    }
    if host.generator_started.is_some() {
        subscribe!(GeneratorStarted, |h: &Host, e: &mut GeneratorStarted| h
            .generator_started(e));
    }
    if host.generator_engaged.is_some() {
        subscribe!(GeneratorEngaged, |h: &Host, e: &mut GeneratorEngaged| h
            .generator_engaged(e));
    }
    if host.tesla_shocked.is_some() {
        subscribe!(TeslaShocked, |h: &Host, e: &mut TeslaShocked| h
            .tesla_shocked(e));
    }
    if host.decontamination_phase_changed.is_some() {
        subscribe!(
            DecontaminationPhaseChanged,
            |h: &Host, e: &mut DecontaminationPhaseChanged| h.decontamination_phase_changed(e)
        );
    }
    if host.player_escaped.is_some() {
        subscribe!(PlayerEscaped, |h: &Host, e: &mut PlayerEscaped| h
            .player_escaped(e));
    }
    if host.player_teleported.is_some() {
        subscribe!(PlayerTeleported, |h: &Host, e: &mut PlayerTeleported| h
            .player_teleported(e));
    }
    if host.admin_toy_interacted.is_some() {
        subscribe!(
            AdminToyInteracted,
            |h: &Host, e: &mut AdminToyInteracted| h.admin_toy_interacted(e)
        );
    }
    if host.audio_log_playback_started.is_some() {
        subscribe!(
            AudioLogPlaybackStarted,
            |h: &Host, e: &mut AudioLogPlaybackStarted| h.audio_log_playback_started(e)
        );
    }
    if host.landline_used.is_some() {
        subscribe!(LandlineUsed, |h: &Host, e: &mut LandlineUsed| h
            .landline_used(e));
    }
    if host.firearm_ads_v1.is_some() {
        subscribe!(
            sl_plugin_api::FirearmAdsChanged,
            |h: &Host, e: &mut sl_plugin_api::FirearmAdsChanged| h.firearm_ads_changed(e)
        );
    }
    if host.scp914_outcome_v1.is_some() {
        subscribe!(
            sl_plugin_api::Scp914ItemOutcome,
            |h: &Host, e: &mut sl_plugin_api::Scp914ItemOutcome| h.scp914_item_outcome(e)
        );
    }
    if host.scp049_resurrection_v1.is_some() {
        subscribe!(
            sl_plugin_api::Scp049ResurrectionCompleted,
            |h: &Host, e: &mut sl_plugin_api::Scp049ResurrectionCompleted| h.scp049_resurrection(e)
        );
    }
    if host.pocket_dimension_captured.is_some() {
        subscribe!(
            PocketDimensionCaptured,
            |h: &Host, e: &mut PocketDimensionCaptured| h.pocket_dimension_captured(e)
        );
    }
    if host.pocket_dimension_escaped.is_some() {
        subscribe!(
            PocketDimensionEscaped,
            |h: &Host, e: &mut PocketDimensionEscaped| h.pocket_dimension_escaped(e)
        );
    }
    if host.pocket_dimension_failed.is_some() {
        subscribe!(
            PocketDimensionFailed,
            |h: &Host, e: &mut PocketDimensionFailed| h.pocket_dimension_failed(e)
        );
    }
    if host.intercom_usage_started.is_some() {
        subscribe!(
            IntercomUsageStarted,
            |h: &Host, e: &mut IntercomUsageStarted| h.intercom_usage_started(e)
        );
    }
    if host.intercom_usage_ended.is_some() {
        subscribe!(
            IntercomUsageEnded,
            |h: &Host, e: &mut IntercomUsageEnded| h.intercom_usage_ended(e)
        );
    }
    if host.scp914_activated.is_some() {
        subscribe!(Scp914Activated, |h: &Host, e: &mut Scp914Activated| h
            .scp914_activated(e));
    }
    if host.throwable_thrown.is_some() {
        subscribe!(ThrowableThrown, |h: &Host, e: &mut ThrowableThrown| h
            .throwable_thrown(e));
    }
    if host.warhead_cancelled.is_some() {
        subscribe!(WarheadCancelled, |h: &Host, e: &mut WarheadCancelled| h
            .warhead_cancelled(e));
    }
    if host.player_handcuffed.is_some() {
        subscribe!(PlayerHandcuffed, |h: &Host, e: &mut PlayerHandcuffed| h
            .player_handcuffed(e));
    }
    if host.player_handcuffs_removed.is_some() {
        subscribe!(
            PlayerHandcuffsRemoved,
            |h: &Host, e: &mut PlayerHandcuffsRemoved| h.player_handcuffs_removed(e)
        );
    }
    if host.cassie_announcement_queued.is_some() {
        subscribe!(
            CassieAnnouncementQueued,
            |h: &Host, e: &mut CassieAnnouncementQueued| h.cassie_announcement_queued(e)
        );
    }
    if host.spectating_target_changed.is_some() {
        subscribe!(
            SpectatingTargetChanged,
            |h: &Host, e: &mut SpectatingTargetChanged| h.spectating_target_changed(e)
        );
    }
    if host.radio_toggled.is_some() {
        subscribe!(RadioToggled, |h: &Host, e: &mut RadioToggled| h
            .radio_toggled(e));
    }
    if host.warhead_lever_toggled.is_some() {
        subscribe!(
            WarheadLeverToggled,
            |h: &Host, e: &mut WarheadLeverToggled| h.warhead_lever_toggled(e)
        );
    }
    if host.generator_unlocked.is_some() {
        subscribe!(GeneratorUnlocked, |h: &Host, e: &mut GeneratorUnlocked| h
            .generator_unlocked(e));
    }
    if host.generator_door_toggled.is_some() {
        subscribe!(
            GeneratorDoorToggled,
            |h: &Host, e: &mut GeneratorDoorToggled| h.generator_door_toggled(e)
        );
    }
    if host.generator_activation_stopped.is_some() {
        subscribe!(
            GeneratorActivationStopped,
            |h: &Host, e: &mut GeneratorActivationStopped| h.generator_activation_stopped(e)
        );
    }
    if host.voice_channel_changed.is_some() {
        subscribe!(
            VoiceChannelChanged,
            |h: &Host, e: &mut VoiceChannelChanged| h.voice_channel_changed(e)
        );
    }
    if host.mute_flags_changed.is_some() {
        subscribe!(MuteFlagsChanged, |h: &Host, e: &mut MuteFlagsChanged| h
            .mute_flags_changed(e));
    }
    if host.round_restart_requested.is_some() {
        subscribe!(
            RoundRestartRequested,
            |h: &Host, e: &mut RoundRestartRequested| h.round_restart_requested(e)
        );
    }
    if host.round_restarted.is_some() {
        subscribe!(RoundRestarted, |h: &Host, e: &mut RoundRestarted| h
            .round_restarted(e));
    }
    if host.scp914_knob_changed.is_some() {
        subscribe!(Scp914KnobChanged, |h: &Host, e: &mut Scp914KnobChanged| h
            .scp914_knob_changed(e));
    }
    if host.grenade_exploded.is_some() {
        subscribe!(GrenadeExploded, |h: &Host, e: &mut GrenadeExploded| h
            .grenade_exploded(e));
    }
    if host.jailbird_attacked.is_some() {
        subscribe!(JailbirdAttacked, |h: &Host, e: &mut JailbirdAttacked| h
            .jailbird_attacked(e));
    }
    if host.jailbird_exploded.is_some() {
        subscribe!(JailbirdExploded, |h: &Host, e: &mut JailbirdExploded| h
            .jailbird_exploded(e));
    }
    if host.scp914_cycle_completed.is_some() {
        subscribe!(
            Scp914CycleCompleted,
            |h: &Host, e: &mut Scp914CycleCompleted| h.scp914_cycle_completed(e)
        );
    }
    if host.warhead_panel_unlocked.is_some() {
        subscribe!(
            WarheadPanelUnlocked,
            |h: &Host, e: &mut WarheadPanelUnlocked| h.warhead_panel_unlocked(e)
        );
    }
    if host.voice_started_transmitting.is_some() {
        subscribe!(
            VoiceStartedTransmitting,
            |h: &Host, e: &mut VoiceStartedTransmitting| h.voice_started_transmitting(e)
        );
    }
    if host.dry_fired.is_some() {
        subscribe!(DryFired, |h: &Host, e: &mut DryFired| h.dry_fired(e));
    }
    if host.microhid_exploded.is_some() {
        subscribe!(MicroHidExploded, |h: &Host, e: &mut MicroHidExploded| h
            .microhid_exploded(e));
    }
    if host.microhid_wind_down.is_some() {
        subscribe!(MicroHidWindDown, |h: &Host, e: &mut MicroHidWindDown| h
            .microhid_wind_down(e));
    }
    if host.custom_effect_applied.is_some() {
        subscribe!(
            CustomEffectApplied,
            |h: &Host, e: &mut CustomEffectApplied| h.custom_effect_applied(e)
        );
    }
    if host.custom_effect_removed.is_some() {
        subscribe!(
            CustomEffectRemoved,
            |h: &Host, e: &mut CustomEffectRemoved| h.custom_effect_removed(e)
        );
    }
    if host.custom_effect_ticked.is_some() {
        subscribe!(
            CustomEffectTicked,
            |h: &Host, e: &mut CustomEffectTicked| h.custom_effect_ticked(e)
        );
    }
    subscribe!(
        BeforeCustomEffectApplied,
        |h: &Host, e: &mut BeforeCustomEffectApplied| h.before_custom_effect_applied(e)
    );
    if host.plugin_command.is_some() {
        subscribe!(
            PluginCommandAttempt,
            |h: &Host, e: &mut PluginCommandAttempt| h.plugin_command(e)
        );
        subscribe!(
            PluginCommandListRequest,
            |h: &Host, e: &mut PluginCommandListRequest| h.plugin_command_list(e)
        );
    }
    if let Err(error) = damage_patch::attach(host, bus) {
        eprintln!("SLForge: damage patch bridge unavailable: {error}");
    }
    if let Err(error) = medkit_activation::attach(host, bus) {
        eprintln!("SLForge: Medkit activation bridge unavailable: {error}");
    }
    if let Err(error) = medkit_start_admission::attach(host, bus) {
        eprintln!("SLForge: Medkit start admission bridge unavailable: {error}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sdk_table_prefix_is_ordered_and_append_only() {
        let sdk = crate::abi_fingerprint::ABI_MANIFEST;
        assert!(accepts_sdk_contract(sdk));
        let begin = sdk.find("functions=list:").unwrap() + "functions=".len();
        let mid = sdk.find(",state:").unwrap();
        let end = sdk.find(",nickname:").unwrap();
        let mut swapped = sdk.to_owned();
        swapped.replace_range(
            begin..end,
            &format!("{},{}", &sdk[mid + 1..end], &sdk[begin..mid]),
        );
        assert_eq!(swapped.len(), sdk.len());
        assert!(!accepts_sdk_contract(&swapped));
        let mut older = sdk.to_owned();
        older.replace_range(end..end + sdk[end..].find('\n').unwrap(), "");
        assert!(
            !accepts_sdk_contract(&older),
            "slot count and size must agree"
        );
        let older = older.replace(
            &format!("PlayerApiV1 size={}", std::mem::size_of::<PlayerApiV1>()),
            &format!("PlayerApiV1 size={}", 2 * std::mem::size_of::<usize>()),
        );
        assert!(accepts_sdk_contract(&older));
    }

    #[test]
    #[ignore = "requires the managed fixture built by slforge/tests/run-inprocess.ps1"]
    fn legacy_managed_abi_is_rejected_before_dispatch_setup() {
        let dir = std::env::var_os("SLFORGE_LEGACY_DIR").expect("set SLFORGE_LEGACY_DIR");
        let nethost = std::env::var_os("SLFORGE_NETHOST").expect("set SLFORGE_NETHOST");
        let dir = std::path::PathBuf::from(dir);
        // SAFETY: the test fixture exports only AbiVersion with the expected signature.
        let result = unsafe {
            Host::start(
                Path::new(&nethost),
                &dir.join("SLForge.InProcess.dll"),
                &dir.join("SLForge.InProcess.runtimeconfig.json"),
                None,
                None,
            )
        };
        let error = result.err().expect("ABI 1 must be rejected");
        assert_eq!(error, "unsupported managed ABI version");
    }
    #[test]
    fn callback_guard_restores_depth() {
        let depth = std::sync::atomic::AtomicU8::new(1);
        {
            let _guard = CallbackGuard(&depth);
            assert_eq!(depth.load(Ordering::Acquire), 1);
        }
        assert_eq!(depth.load(Ordering::Acquire), 0);
    }

    #[test]
    fn damage_abi_layout() {
        assert_eq!(std::mem::size_of::<NativeDamage>(), 80);
        assert_eq!(std::mem::offset_of!(NativeDamage, victim_role), 64);
        assert_eq!(std::mem::offset_of!(NativeDamage, victim_is_scp), 68);
        assert_eq!(std::mem::offset_of!(NativeDamage, victim_god_mode), 72);
        assert_eq!(std::mem::offset_of!(NativeDamage, victim), 0);
        assert_eq!(std::mem::offset_of!(NativeDamage, attacker), 4);
        assert_eq!(std::mem::offset_of!(NativeDamage, has_attacker), 8);
        assert_eq!(std::mem::offset_of!(NativeDamage, cancelled), 12);
        assert_eq!(std::mem::offset_of!(NativeDamage, damage), 16);
        assert_eq!(std::mem::offset_of!(NativeDamage, kind_tag), 24);
        assert_eq!(std::mem::offset_of!(NativeDamage, translation), 28);
        assert_eq!(std::mem::offset_of!(NativeDamage, attacker_net_id), 32);
        assert_eq!(std::mem::offset_of!(NativeDamage, attacker_player_id), 36);
        assert_eq!(std::mem::offset_of!(NativeDamage, attacker_incarnation), 40);
        assert_eq!(std::mem::offset_of!(NativeDamage, victim_net_id), 48);
        assert_eq!(std::mem::offset_of!(NativeDamage, victim_player_id), 52);
        assert_eq!(std::mem::offset_of!(NativeDamage, victim_incarnation), 56);
        assert_eq!(std::mem::size_of::<NativePlayerDied>(), 64);
        assert_eq!(std::mem::offset_of!(NativePlayerDied, connection_id), 0);
        assert_eq!(std::mem::offset_of!(NativePlayerDied, net_id), 4);
        assert_eq!(std::mem::offset_of!(NativePlayerDied, player_id), 8);
        assert_eq!(std::mem::offset_of!(NativePlayerDied, incarnation), 16);
        assert_eq!(std::mem::offset_of!(NativePlayerDied, attacker), 24);
        assert_eq!(std::mem::offset_of!(NativePlayerDied, has_attacker), 28);
        assert_eq!(std::mem::offset_of!(NativePlayerDied, kind_tag), 32);
        assert_eq!(std::mem::offset_of!(NativePlayerDied, translation), 36);
        assert_eq!(std::mem::offset_of!(NativePlayerDied, damage), 40);
        assert_eq!(std::mem::offset_of!(NativePlayerDied, attacker_net_id), 48);
        assert_eq!(
            std::mem::offset_of!(NativePlayerDied, attacker_player_id),
            52
        );
        assert_eq!(
            std::mem::offset_of!(NativePlayerDied, attacker_incarnation),
            56
        );
        assert_eq!(std::mem::size_of::<NativePlayerHealed>(), 32);
        assert_eq!(std::mem::offset_of!(NativePlayerHealed, incarnation), 16);
        assert_eq!(std::mem::offset_of!(NativePlayerHealed, amount), 24);
        assert_eq!(std::mem::offset_of!(NativePlayerHealed, health_after), 28);
        assert_eq!(std::mem::size_of::<NativeItemEvent>(), 64);
        assert_eq!(std::mem::offset_of!(NativeItemEvent, connection_id), 0);
        assert_eq!(std::mem::offset_of!(NativeItemEvent, net_id), 4);
        assert_eq!(std::mem::offset_of!(NativeItemEvent, player_id), 8);
        assert_eq!(std::mem::offset_of!(NativeItemEvent, incarnation), 16);
        assert_eq!(std::mem::offset_of!(NativeItemEvent, serial), 24);
        assert_eq!(std::mem::offset_of!(NativeItemEvent, item_type), 28);
        assert_eq!(std::mem::offset_of!(NativeItemEvent, pickup_net_id), 32);
        assert_eq!(std::mem::offset_of!(NativeItemEvent, previous_serial), 36);
        assert_eq!(std::mem::offset_of!(NativeItemEvent, previous_type), 40);
        assert_eq!(std::mem::offset_of!(NativeItemEvent, source), 44);
        assert_eq!(std::mem::offset_of!(NativeItemEvent, from_locker), 48);
        assert_eq!(std::mem::offset_of!(NativeItemEvent, reason), 52);
        assert_eq!(std::mem::offset_of!(NativeItemEvent, cause), 56);
        assert_eq!(std::mem::size_of::<NativeConsumedCustomItem>(), 40);
        assert_eq!(
            std::mem::offset_of!(NativeConsumedCustomItem, type_generation),
            0
        );
        assert_eq!(
            std::mem::offset_of!(NativeConsumedCustomItem, generation),
            8
        );
        assert_eq!(std::mem::offset_of!(NativeConsumedCustomItem, type_ptr), 16);
        assert_eq!(
            std::mem::offset_of!(NativeConsumedCustomItem, state_ptr),
            24
        );
        assert_eq!(std::mem::offset_of!(NativeConsumedCustomItem, type_len), 32);
        assert_eq!(
            std::mem::offset_of!(NativeConsumedCustomItem, state_len),
            36
        );
        assert_eq!(std::mem::size_of::<NativeItemUse>(), 40);
        assert_eq!(std::mem::offset_of!(NativeItemUse, custom), 32);
        assert_eq!(std::mem::offset_of!(NativeItemUse, connection_id), 0);
        assert_eq!(std::mem::offset_of!(NativeItemUse, incarnation), 16);
        assert_eq!(std::mem::offset_of!(NativeItemUse, serial), 24);
        assert_eq!(std::mem::offset_of!(NativeItemUse, item_type), 28);
        assert_eq!(std::mem::size_of::<NativeShotFired>(), 40);
        assert_eq!(std::mem::offset_of!(NativeShotFired, incarnation), 16);
        assert_eq!(std::mem::offset_of!(NativeShotFired, serial), 24);
        assert_eq!(std::mem::offset_of!(NativeShotFired, item_type), 28);
        assert_eq!(std::mem::offset_of!(NativeShotFired, ammo_type), 32);
        assert_eq!(std::mem::offset_of!(NativeShotFired, bullets), 36);
        assert_eq!(std::mem::size_of::<NativeAttachmentChanged>(), 40);
        assert_eq!(std::mem::offset_of!(NativeAttachmentChanged, serial), 24);
        assert_eq!(std::mem::offset_of!(NativeAttachmentChanged, old_code), 32);
        assert_eq!(std::mem::offset_of!(NativeAttachmentChanged, new_code), 36);
        assert_eq!(std::mem::size_of::<NativeReloadEvent>(), 40);
        assert_eq!(std::mem::offset_of!(NativeReloadEvent, serial), 24);
        assert_eq!(std::mem::offset_of!(NativeReloadEvent, item_type), 28);
        assert_eq!(std::mem::offset_of!(NativeReloadEvent, unloading), 32);
        assert_eq!(std::mem::size_of::<NativeWorldEvent>(), 40);
        assert_eq!(std::mem::offset_of!(NativeWorldEvent, target_net_id), 24);
        assert_eq!(std::mem::offset_of!(NativeWorldEvent, collider_id), 28);
        assert_eq!(std::mem::offset_of!(NativeWorldEvent, chamber), 32);
        assert_eq!(std::mem::offset_of!(NativeWorldEvent, opened), 36);
        assert_eq!(std::mem::size_of::<NativeRoundEvent>(), 20);
        assert_eq!(std::mem::offset_of!(NativeRoundEvent, players_spawned), 0);
        assert_eq!(std::mem::offset_of!(NativeRoundEvent, winner), 4);
        assert_eq!(std::mem::offset_of!(NativeRoundEvent, wave), 8);
        assert_eq!(std::mem::offset_of!(NativeRoundEvent, spawned), 12);
        assert_eq!(std::mem::offset_of!(NativeRoundEvent, automatic), 16);
        assert_eq!(std::mem::size_of::<NativeAbilityUsed>(), 32);
        assert_eq!(std::mem::offset_of!(NativeAbilityUsed, incarnation), 16);
        assert_eq!(std::mem::offset_of!(NativeAbilityUsed, role), 24);
        assert_eq!(std::mem::offset_of!(NativeAbilityUsed, ability_index), 28);
        assert_eq!(std::mem::size_of::<NativeDecontaminationPhase>(), 8);
        assert_eq!(
            std::mem::offset_of!(NativeDecontaminationPhase, phase_index),
            0
        );
        assert_eq!(std::mem::offset_of!(NativeDecontaminationPhase, elapsed), 4);
        assert_eq!(std::mem::size_of::<NativePlayerEscaped>(), 32);
        assert_eq!(std::mem::offset_of!(NativePlayerEscaped, connection_id), 0);
        assert_eq!(std::mem::offset_of!(NativePlayerEscaped, net_id), 4);
        assert_eq!(std::mem::offset_of!(NativePlayerEscaped, player_id), 8);
        assert_eq!(std::mem::offset_of!(NativePlayerEscaped, incarnation), 16);
        assert_eq!(std::mem::offset_of!(NativePlayerEscaped, scenario), 24);
        assert_eq!(std::mem::offset_of!(NativePlayerEscaped, new_role), 28);
        assert_eq!(std::mem::size_of::<NativePlayerTeleported>(), 48);
        assert_eq!(
            std::mem::offset_of!(NativePlayerTeleported, connection_id),
            0
        );
        assert_eq!(std::mem::offset_of!(NativePlayerTeleported, net_id), 4);
        assert_eq!(std::mem::offset_of!(NativePlayerTeleported, player_id), 8);
        assert_eq!(
            std::mem::offset_of!(NativePlayerTeleported, incarnation),
            16
        );
        assert_eq!(std::mem::offset_of!(NativePlayerTeleported, from_x), 24);
        assert_eq!(std::mem::offset_of!(NativePlayerTeleported, from_y), 28);
        assert_eq!(std::mem::offset_of!(NativePlayerTeleported, from_z), 32);
        assert_eq!(std::mem::offset_of!(NativePlayerTeleported, to_x), 36);
        assert_eq!(std::mem::offset_of!(NativePlayerTeleported, to_y), 40);
        assert_eq!(std::mem::offset_of!(NativePlayerTeleported, to_z), 44);
        assert_eq!(std::mem::size_of::<NativePocketDimension>(), 48);
        assert_eq!(
            std::mem::offset_of!(NativePocketDimension, connection_id),
            0
        );
        assert_eq!(std::mem::offset_of!(NativePocketDimension, incarnation), 16);
        assert_eq!(
            std::mem::offset_of!(NativePocketDimension, attacker_connection_id),
            24
        );
        assert_eq!(
            std::mem::offset_of!(NativePocketDimension, attacker_net_id),
            28
        );
        assert_eq!(
            std::mem::offset_of!(NativePocketDimension, attacker_player_id),
            32
        );
        assert_eq!(
            std::mem::offset_of!(NativePocketDimension, attacker_incarnation),
            40
        );
        assert_eq!(std::mem::size_of::<NativeThrowableThrown>(), 48);
        assert_eq!(
            std::mem::offset_of!(NativeThrowableThrown, connection_id),
            0
        );
        assert_eq!(std::mem::offset_of!(NativeThrowableThrown, net_id), 4);
        assert_eq!(std::mem::offset_of!(NativeThrowableThrown, player_id), 8);
        assert_eq!(std::mem::offset_of!(NativeThrowableThrown, incarnation), 16);
        assert_eq!(std::mem::offset_of!(NativeThrowableThrown, serial), 24);
        assert_eq!(std::mem::offset_of!(NativeThrowableThrown, item_type), 28);
        assert_eq!(
            std::mem::offset_of!(NativeThrowableThrown, projectile_net_id),
            32
        );
        assert_eq!(std::mem::offset_of!(NativeThrowableThrown, full), 36);
        assert_eq!(std::mem::offset_of!(NativeThrowableThrown, cooked), 40);
        assert_eq!(std::mem::size_of::<NativeCassieQueued>(), 24);
        assert_eq!(std::mem::offset_of!(NativeCassieQueued, content_ptr), 0);
        assert_eq!(std::mem::offset_of!(NativeCassieQueued, content_len), 8);
        assert_eq!(std::mem::offset_of!(NativeCassieQueued, background), 12);
        assert_eq!(std::mem::offset_of!(NativeCassieQueued, subtitles_mode), 16);
        assert_eq!(std::mem::offset_of!(NativeCassieQueued, priority), 20);
        assert_eq!(std::mem::size_of::<NativeSpectatingTargetChanged>(), 64);
        assert_eq!(
            std::mem::offset_of!(NativeSpectatingTargetChanged, net_id),
            4
        );
        assert_eq!(
            std::mem::offset_of!(NativeSpectatingTargetChanged, player_id),
            8
        );
        assert_eq!(
            std::mem::offset_of!(NativeSpectatingTargetChanged, connection_id),
            0
        );
        assert_eq!(
            std::mem::offset_of!(NativeSpectatingTargetChanged, incarnation),
            16
        );
        assert_eq!(
            std::mem::offset_of!(NativeSpectatingTargetChanged, previous_target_net_id),
            24
        );
        assert_eq!(
            std::mem::offset_of!(NativeSpectatingTargetChanged, new_target_net_id),
            28
        );
        assert_eq!(
            std::mem::offset_of!(NativeSpectatingTargetChanged, new_target_connection_id),
            32
        );
        assert_eq!(
            std::mem::offset_of!(NativeSpectatingTargetChanged, new_target_player_id),
            36
        );
        assert_eq!(
            std::mem::offset_of!(NativeSpectatingTargetChanged, new_target_incarnation),
            40
        );
        assert_eq!(
            std::mem::offset_of!(NativeSpectatingTargetChanged, previous_target_connection_id),
            48
        );
        assert_eq!(
            std::mem::offset_of!(NativeSpectatingTargetChanged, previous_target_player_id),
            52
        );
        assert_eq!(
            std::mem::offset_of!(NativeSpectatingTargetChanged, previous_target_incarnation),
            56
        );
        assert_eq!(std::mem::size_of::<NativeGrenadeExploded>(), 40);
        assert_eq!(
            std::mem::offset_of!(NativeGrenadeExploded, attacker_connection_id),
            0
        );
        assert_eq!(
            std::mem::offset_of!(NativeGrenadeExploded, attacker_net_id),
            4
        );
        assert_eq!(
            std::mem::offset_of!(NativeGrenadeExploded, attacker_player_id),
            8
        );
        assert_eq!(
            std::mem::offset_of!(NativeGrenadeExploded, attacker_incarnation),
            16
        );
        assert_eq!(std::mem::offset_of!(NativeGrenadeExploded, position_x), 24);
        assert_eq!(std::mem::offset_of!(NativeGrenadeExploded, position_y), 28);
        assert_eq!(std::mem::offset_of!(NativeGrenadeExploded, position_z), 32);
        assert_eq!(std::mem::size_of::<NativeJailbirdAttacked>(), 40);
        assert_eq!(
            std::mem::offset_of!(NativeJailbirdAttacked, connection_id),
            0
        );
        assert_eq!(std::mem::offset_of!(NativeJailbirdAttacked, net_id), 4);
        assert_eq!(std::mem::offset_of!(NativeJailbirdAttacked, player_id), 8);
        assert_eq!(
            std::mem::offset_of!(NativeJailbirdAttacked, incarnation),
            16
        );
        assert_eq!(std::mem::offset_of!(NativeJailbirdAttacked, serial), 24);
        assert_eq!(std::mem::offset_of!(NativeJailbirdAttacked, charged), 28);
        assert_eq!(std::mem::offset_of!(NativeJailbirdAttacked, hit_player), 32);
        assert_eq!(std::mem::offset_of!(NativeJailbirdAttacked, damage), 36);
        assert_eq!(std::mem::size_of::<NativeCustomEffectBefore>(), 56);
        assert_eq!(
            std::mem::offset_of!(NativeCustomEffectBefore, connection_id),
            0
        );
        assert_eq!(
            std::mem::offset_of!(NativeCustomEffectBefore, incarnation),
            16
        );
        assert_eq!(std::mem::offset_of!(NativeCustomEffectBefore, type_ptr), 24);
        assert_eq!(std::mem::offset_of!(NativeCustomEffectBefore, type_len), 32);
        assert_eq!(
            std::mem::offset_of!(NativeCustomEffectBefore, intensity),
            36
        );
        assert_eq!(std::mem::offset_of!(NativeCustomEffectBefore, duration), 40);
        assert_eq!(
            std::mem::offset_of!(NativeCustomEffectBefore, heal_per_sec),
            44
        );
        assert_eq!(
            std::mem::offset_of!(NativeCustomEffectBefore, cancelled),
            48
        );
        assert_eq!(std::mem::size_of::<NativeCustomEffect>(), 64);
        assert_eq!(std::mem::offset_of!(NativeCustomEffect, incarnation), 16);
        assert_eq!(std::mem::offset_of!(NativeCustomEffect, type_ptr), 24);
        assert_eq!(std::mem::offset_of!(NativeCustomEffect, type_len), 32);
        assert_eq!(std::mem::offset_of!(NativeCustomEffect, generation), 40);
        assert_eq!(std::mem::offset_of!(NativeCustomEffect, intensity), 48);
        assert_eq!(std::mem::offset_of!(NativeCustomEffect, remaining), 52);
        assert_eq!(std::mem::offset_of!(NativeCustomEffect, cause), 56);
        assert_eq!(std::mem::size_of::<NativeEffectStateChanged>(), 48);
        assert_eq!(
            std::mem::offset_of!(NativeEffectStateChanged, incarnation),
            16
        );
        assert_eq!(std::mem::offset_of!(NativeEffectStateChanged, name_ptr), 24);
        assert_eq!(std::mem::offset_of!(NativeEffectStateChanged, name_len), 32);
        assert_eq!(
            std::mem::offset_of!(NativeEffectStateChanged, intensity),
            36
        );
        assert_eq!(std::mem::offset_of!(NativeEffectStateChanged, enabled), 40);
        assert_eq!(std::mem::size_of::<NativeBeforeRoleChange>(), 48);
        assert_eq!(
            std::mem::offset_of!(NativeBeforeRoleChange, previous_role),
            12
        );
        assert_eq!(std::mem::offset_of!(NativeBeforeRoleChange, new_role), 16);
        assert_eq!(std::mem::offset_of!(NativeBeforeRoleChange, flags), 20);
        assert_eq!(
            std::mem::offset_of!(NativeBeforeRoleChange, incarnation),
            24
        );
        assert_eq!(std::mem::offset_of!(NativeBeforeRoleChange, reason_ptr), 32);
        assert_eq!(std::mem::offset_of!(NativeBeforeRoleChange, reason_len), 40);
        assert_eq!(std::mem::offset_of!(NativeBeforeRoleChange, cancelled), 44);
        assert_eq!(std::mem::size_of::<NativeRoleChanged>(), 48);
        assert_eq!(std::mem::offset_of!(NativeRoleChanged, previous_role), 12);
        assert_eq!(std::mem::offset_of!(NativeRoleChanged, new_role), 16);
        assert_eq!(std::mem::offset_of!(NativeRoleChanged, flags), 20);
        assert_eq!(std::mem::offset_of!(NativeRoleChanged, incarnation), 24);
        assert_eq!(std::mem::offset_of!(NativeRoleChanged, reason_ptr), 32);
        assert_eq!(std::mem::offset_of!(NativeRoleChanged, reason_len), 40);
        assert_eq!(std::mem::size_of::<NativeConnectionOpening>(), 8);
        assert_eq!(std::mem::offset_of!(NativeConnectionOpening, cancelled), 4);
    }

    #[test]
    fn interest_sink512_stores_words_and_zeroes_the_rest() {
        clear_interest512();
        let ctx = std::ptr::addr_of!(EVENT_INTEREST_512) as *mut ();
        let words = [0b101u64, 0, 0, 0, 0, 0, 0, 1u64 << 63];
        // SAFETY: ctx is the static interest array; words outlive the call.
        unsafe { interest_sink512(ctx, words.as_ptr(), words.len() as u32) };
        assert_eq!(EVENT_INTEREST_512[0].load(Ordering::Relaxed), 0b101);
        assert_eq!(
            EVENT_INTEREST_512[7].load(Ordering::Relaxed),
            1u64 << 63,
            "the last word is stored too (bit 511)"
        );
        // A short buffer zeroes the words it does not cover.
        unsafe { interest_sink512(ctx, words.as_ptr(), 1) };
        assert_eq!(EVENT_INTEREST_512[0].load(Ordering::Relaxed), 0b101);
        assert_eq!(EVENT_INTEREST_512[7].load(Ordering::Relaxed), 0);
        clear_interest512();
    }

    /// Sizes/offsets mirrored by SLForge.SDK VerifyLayout (x64 C layout).
    /// Lives here because slforge-export include!()s abi_records.rs as a
    /// single macro expression.
    #[test]
    fn record_layouts_match_managed() {
        assert_eq!(std::mem::size_of::<PlayerStateV1>(), 56);
        assert_eq!(std::mem::offset_of!(PlayerStateV1, incarnation), 48);
        assert_eq!(std::mem::size_of::<InventoryEntryV1>(), 8);
        assert_eq!(std::mem::size_of::<AmmoEntryV1>(), 8);
        assert_eq!(std::mem::size_of::<FirearmStateV1>(), 32);
        assert_eq!(std::mem::size_of::<PickupStateV1>(), 52);
        assert_eq!(std::mem::size_of::<RoomStateV1>(), 40);
        assert_eq!(std::mem::offset_of!(RoomStateV1, position), 24);
        assert_eq!(std::mem::size_of::<DoorStateV1>(), 44);
        assert_eq!(std::mem::size_of::<RoundStateV1>(), 24);
        assert_eq!(std::mem::offset_of!(RoundStateV1, length), 16);
        assert_eq!(std::mem::size_of::<WaveStateV1>(), 24);
        assert_eq!(std::mem::size_of::<ToyStateV1>(), 48);
        assert_eq!(std::mem::size_of::<WarheadStateV1>(), 32);
        assert_eq!(std::mem::offset_of!(WarheadStateV1, remaining), 16);
        assert_eq!(std::mem::size_of::<CombatStatsV1>(), 16);
        assert_eq!(std::mem::size_of::<PoseV1>(), 40);
        assert_eq!(std::mem::size_of::<PrimitiveV1>(), 64);
        assert_eq!(std::mem::offset_of!(PrimitiveV1, shape), 56);
        assert_eq!(std::mem::size_of::<PrivateVisualV1>(), 16);
        assert_eq!(std::mem::size_of::<RaycastHitV1>(), 40);
        assert_eq!(std::mem::offset_of!(RaycastHitV1, distance), 24);
        assert_eq!(std::mem::size_of::<HitboxStateV1>(), 32);
        assert_eq!(std::mem::size_of::<CenterOfMassV1>(), 16);
        assert_eq!(std::mem::size_of::<PlayerHitV1>(), 36);
        assert_eq!(std::mem::offset_of!(PlayerHitV1, position), 20);
    }

    #[test]
    fn player_extension_layout_matches_managed() {
        assert_eq!(
            std::mem::size_of::<PlayerApiV1>(),
            7 * std::mem::size_of::<usize>()
        );
        assert_eq!(std::mem::size_of::<PlayerStateV1>(), 56);
        assert_eq!(std::mem::size_of::<InventoryEntryV1>(), 8);
        assert_eq!(std::mem::size_of::<AmmoEntryV1>(), 8);
    }

    #[test]
    fn game_api_layout_matches_the_managed_struct() {
        // `SLForge.SDK.GameApiNative` is one pointer plus six function pointers.
        assert_eq!(
            std::mem::size_of::<GameApi>(),
            7 * std::mem::size_of::<usize>()
        );
        assert_eq!(
            std::mem::align_of::<GameApi>(),
            std::mem::align_of::<usize>()
        );
    }

    #[test]
    fn managed_plugin_lifecycle_and_real_event_bus() {
        let (Some(dir), Some(nethost), Some(plugin), Some(log)) = (
            std::env::var_os("SLFORGE_INPROCESS_DIR"),
            std::env::var_os("SLFORGE_NETHOST"),
            std::env::var_os("SLFORGE_INPROCESS_PLUGIN"),
            std::env::var_os("SLFORGE_TEST_LOG"),
        ) else {
            assert_ne!(
                std::env::var("SLRUSTED_STRICT_FIXTURES").as_deref(),
                Ok("1"),
                "managed fixture env missing under SLRUSTED_STRICT_FIXTURES=1"
            );
            eprintln!("skipped: configure the managed fixture");
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        let plugin = std::path::PathBuf::from(plugin);
        std::fs::write(&log, "").unwrap();
        // SAFETY: the test script builds the matching managed component and official nethost.
        let host = unsafe {
            Host::start(
                Path::new(&nethost),
                &dir.join("SLForge.InProcess.dll"),
                &dir.join("SLForge.InProcess.runtimeconfig.json"),
                None,
                None,
            )
        }
        .unwrap();
        host.command(1, plugin.to_str().unwrap()).unwrap();
        assert!(host.command(1, plugin.to_str().unwrap()).is_err());

        // The native console and the managed manifest loader share one plugin ID rule.
        let invalid_dir =
            std::env::temp_dir().join(format!("slforge-invalid-id-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&invalid_dir);
        std::fs::create_dir_all(&invalid_dir).unwrap();
        std::fs::copy(
            plugin.join("FixturePlugin.dll"),
            invalid_dir.join("FixturePlugin.dll"),
        )
        .unwrap();
        std::fs::write(
            invalid_dir.join("plugin.json"),
            r#"{"id":"a b","entryAssembly":"FixturePlugin.dll","entryType":"Fixture","apiVersion":2}"#,
        )
        .unwrap();
        assert!(host.command(1, invalid_dir.to_str().unwrap()).is_err());

        let mut bus = EventBus::default();
        attach(&mut bus, &host).unwrap();
        bus.dispatch(&mut PlayerAdded {
            connection_id: 7,
            net_id: 12,
            player_id: 3,
            player_incarnation: 0,
        });
        bus.dispatch(&mut PlayerJoined {
            connection_id: 7,
            net_id: 12,
            player_id: 3,
            player_incarnation: 0,
        });
        bus.dispatch(&mut GeneratorStarted {
            connection_id: 7,
            net_id: 12,
            player_id: 3,
            player_incarnation: 0,
            generator_net_id: 55,
        });
        bus.dispatch(&mut GeneratorEngaged {
            generator_net_id: 55,
            connection_id: 7,
            net_id: 12,
            player_id: 3,
            player_incarnation: 0,
        });
        bus.dispatch(&mut GeneratorEngaged {
            generator_net_id: 56,
            connection_id: -1,
            net_id: 0,
            player_id: 0,
            player_incarnation: 0,
        });
        bus.dispatch(&mut TeslaShocked {
            connection_id: 7,
            net_id: 12,
            player_id: 3,
            player_incarnation: 0,
            tesla_gate_net_id: 66,
        });
        bus.dispatch(&mut DecontaminationPhaseChanged {
            phase_index: 2,
            elapsed: 61.5,
        });
        bus.dispatch(&mut PlayerEscaped {
            connection_id: 7,
            net_id: 12,
            player_id: 3,
            player_incarnation: 0,
            scenario: 4,
            new_role: 5,
        });
        bus.dispatch(&mut PlayerTeleported {
            connection_id: 7,
            net_id: 12,
            player_id: 3,
            player_incarnation: 0,
            from: [1.0, 2.0, 3.0],
            to: [4.0, 5.0, 6.0],
        });
        bus.dispatch(&mut AdminToyInteracted {
            connection_id: 7,
            net_id: 12,
            player_id: 3,
            player_incarnation: 0,
            toy_net_id: 77,
            collider_id: 2,
            permitted: true,
            destroyed: false,
        });
        bus.dispatch(&mut LandlineUsed {
            connection_id: 7,
            net_id: 12,
            player_id: 3,
            player_incarnation: 0,
            phone_net_id: 88,
            state: 3,
        });
        bus.dispatch(&mut PocketDimensionCaptured {
            connection_id: 7,
            net_id: 12,
            player_id: 3,
            player_incarnation: 0,
            attacker_connection_id: 9,
            attacker_net_id: 13,
            attacker_player_id: 4,
            attacker_incarnation: 0,
        });
        bus.dispatch(&mut PocketDimensionCaptured {
            connection_id: 7,
            net_id: 12,
            player_id: 3,
            player_incarnation: 0,
            attacker_connection_id: -1,
            attacker_net_id: 0,
            attacker_player_id: 0,
            attacker_incarnation: 0,
        });
        bus.dispatch(&mut PocketDimensionEscaped {
            connection_id: 7,
            net_id: 12,
            player_id: 3,
            player_incarnation: 0,
        });
        bus.dispatch(&mut PocketDimensionFailed {
            connection_id: 7,
            net_id: 12,
            player_id: 3,
            player_incarnation: 0,
        });
        bus.dispatch(&mut IntercomUsageStarted {
            connection_id: 7,
            net_id: 12,
            player_id: 3,
            player_incarnation: 0,
        });
        bus.dispatch(&mut IntercomUsageEnded);
        bus.dispatch(&mut Scp914Activated {
            connection_id: 7,
            net_id: 12,
            player_id: 3,
            player_incarnation: 0,
            setting: 3,
        });
        bus.dispatch(&mut ThrowableThrown {
            connection_id: 7,
            net_id: 12,
            player_id: 3,
            player_incarnation: 0,
            serial: 42,
            item_type: 21,
            projectile_net_id: 99,
            full: true,
            cooked: false,
        });
        bus.dispatch(&mut WarheadCancelled {
            connection_id: 7,
            net_id: 12,
            player_id: 3,
            player_incarnation: 0,
        });
        bus.dispatch(&mut WarheadCancelled {
            connection_id: -1,
            net_id: 0,
            player_id: 0,
            player_incarnation: 0,
        });
        bus.dispatch(&mut PlayerHandcuffed {
            connection_id: 8,
            net_id: 13,
            player_id: 4,
            player_incarnation: 0,
            attacker_connection_id: 7,
            attacker_net_id: 12,
            attacker_player_id: 3,
            attacker_incarnation: 0,
        });
        bus.dispatch(&mut PlayerHandcuffsRemoved {
            connection_id: 8,
            net_id: 13,
            player_id: 4,
            player_incarnation: 0,
            cause: 1,
        });
        bus.dispatch(&mut CassieAnnouncementQueued {
            content: "HELLO WORLD".to_owned(),
            background: true,
            subtitles_mode: 1,
            priority: 0.0,
        });
        bus.dispatch(&mut SpectatingTargetChanged {
            connection_id: 7,
            net_id: 12,
            player_id: 3,
            player_incarnation: 0,
            previous_target_net_id: 0,
            new_target_net_id: 14,
            new_target_connection_id: 9,
            new_target_player_id: 5,
            new_target_incarnation: 0,
            previous_target_connection_id: -1,
            previous_target_player_id: 0,
            previous_target_incarnation: 0,
        });
        bus.dispatch(&mut RadioToggled {
            connection_id: 7,
            net_id: 12,
            player_id: 3,
            player_incarnation: 0,
            serial: 42,
            enabled: false,
            range: 1,
        });
        bus.dispatch(&mut WarheadLeverToggled {
            connection_id: 7,
            net_id: 12,
            player_id: 3,
            player_incarnation: 0,
            panel_net_id: 55,
            enabled: true,
        });
        bus.dispatch(&mut GeneratorUnlocked {
            connection_id: 7,
            net_id: 12,
            player_id: 3,
            player_incarnation: 0,
            generator_net_id: 66,
        });
        bus.dispatch(&mut GeneratorDoorToggled {
            connection_id: 7,
            net_id: 12,
            player_id: 3,
            player_incarnation: 0,
            generator_net_id: 66,
            opened: true,
        });
        bus.dispatch(&mut GeneratorActivationStopped {
            connection_id: 7,
            net_id: 12,
            player_id: 3,
            player_incarnation: 0,
            generator_net_id: 66,
            via_cancel_button: true,
        });
        bus.dispatch(&mut VoiceChannelChanged {
            connection_id: 7,
            net_id: 12,
            player_id: 3,
            player_incarnation: 0,
            channel: 6,
        });
        bus.dispatch(&mut MuteFlagsChanged {
            connection_id: 7,
            net_id: 12,
            player_id: 3,
            player_incarnation: 0,
            flags: 4,
        });
        bus.dispatch(&mut RoundRestartRequested { automatic: true });
        bus.dispatch(&mut RoundRestarted);
        bus.dispatch(&mut Scp914KnobChanged {
            connection_id: 7,
            net_id: 12,
            player_id: 3,
            player_incarnation: 0,
            previous: 1,
            current: 3,
        });
        bus.dispatch(&mut GrenadeExploded {
            attacker_connection_id: 7,
            attacker_net_id: 12,
            attacker_player_id: 3,
            attacker_incarnation: 0,
            position: [1.0, 2.0, 3.0],
        });
        bus.dispatch(&mut GrenadeExploded {
            attacker_connection_id: -1,
            attacker_net_id: 0,
            attacker_player_id: 0,
            attacker_incarnation: 0,
            position: [4.0, 5.0, 6.0],
        });
        bus.dispatch(&mut JailbirdAttacked {
            connection_id: 7,
            net_id: 12,
            player_id: 3,
            player_incarnation: 0,
            serial: 42,
            charged: true,
            hit_player: true,
            damage: 35.0,
        });
        bus.dispatch(&mut JailbirdExploded {
            connection_id: 7,
            net_id: 12,
            player_id: 3,
            player_incarnation: 0,
            serial: 43,
        });
        bus.dispatch(&mut Scp914CycleCompleted {
            connection_id: 7,
            net_id: 12,
            player_id: 3,
            player_incarnation: 0,
            setting: 3,
            mode: 2,
        });
        bus.dispatch(&mut WarheadPanelUnlocked {
            connection_id: 7,
            net_id: 12,
            player_id: 3,
            player_incarnation: 0,
            panel_net_id: 55,
        });
        bus.dispatch(&mut VoiceStartedTransmitting {
            connection_id: 7,
            net_id: 12,
            player_id: 3,
            player_incarnation: 0,
        });
        bus.dispatch(&mut DryFired {
            connection_id: 7,
            net_id: 12,
            player_id: 3,
            player_incarnation: 0,
            serial: 42,
            item_type: 21,
        });
        bus.dispatch(&mut MicroHidExploded {
            connection_id: 7,
            net_id: 12,
            player_id: 3,
            player_incarnation: 0,
            serial: 43,
        });
        bus.dispatch(&mut MicroHidWindDown {
            connection_id: 7,
            net_id: 12,
            player_id: 3,
            player_incarnation: 0,
            serial: 43,
            readiness: 0.5,
        });
        let status_text = host.command_text(8, ".").unwrap();
        assert!(status_text.contains("plugins="), "{status_text}");
        let info_text = host.command_text(7, "fixture").unwrap();
        assert!(info_text.contains("FixturePlugin.dll"), "{info_text}");
        assert!(host.command_text(7, "no-such-plugin").is_err());
        let list_text = host.command_text(4, ".").unwrap();
        assert!(list_text.contains("fixture"), "{list_text}");
        // A later plugin that writes an invalid value must not erase an earlier valid mutation.
        let corrupt_dir =
            std::env::temp_dir().join(format!("slforge-corrupt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&corrupt_dir);
        std::fs::create_dir_all(&corrupt_dir).unwrap();
        std::fs::copy(
            plugin.join("FixturePlugin.dll"),
            corrupt_dir.join("FixturePlugin.dll"),
        )
        .unwrap();
        std::fs::write(
            corrupt_dir.join("plugin.json"),
            r#"{"id":"zz-corrupt","entryAssembly":"FixturePlugin.dll","entryType":"CorruptFixture","apiVersion":2}"#,
        )
        .unwrap();
        host.command(1, corrupt_dir.to_str().unwrap()).unwrap();

        let mut hit = BeforeDamage::new(7, None, 10.0);
        bus.dispatch(&mut hit);
        assert_eq!(hit.damage(), 5.0);
        let mut cancelled = BeforeDamage::new(7, None, 20.0);
        bus.dispatch(&mut cancelled);
        assert!(cancelled.is_cancelled());
        let mut invalid = BeforeDamage::new(7, None, 40.0);
        bus.dispatch(&mut invalid);
        assert_eq!(invalid.damage(), 40.0);
        host.command(2, "zz-corrupt").unwrap();
        let _ = std::fs::remove_dir_all(&corrupt_dir);
        let _ = std::fs::remove_dir_all(&invalid_dir);
        bus.dispatch(&mut PlayerLeaving {
            connection_id: 7,
            net_id: 12,
            player_id: 3,
            player_incarnation: 0,
        });
        let lifecycle_log = std::fs::read_to_string(&log).unwrap();
        for expected in [
            "generator-started:55:1",
            "generator-engaged:55:7",
            "generator-engaged:56:none",
            "tesla-shocked:66",
            "decon-phase:2",
            "player-escaped:4",
            "player-teleported:4",
            "admin-toy:77:False",
            "landline:88:3",
            "pocket-captured:9",
            "pocket-captured:none",
            "pocket-escaped",
            "pocket-failed",
            "intercom-started",
            "intercom-ended",
            "scp914-activated:3",
            "throwable:99",
            "warhead-cancelled:7",
            "warhead-cancelled:none",
            "handcuffed:7",
            "handcuffs-removed",
            "cassie-queued:HELLO WORLD",
            "spectating:0->14",
            "radio:42:False",
            "warhead-lever:55:True",
            "generator-unlocked:66",
            "generator-door:True",
            "generator-stopped:True",
            "voice-channel:6",
            "mute-flags:4",
            "round-restart-requested:True",
            "round-restarted",
            "scp914-knob:1->3",
            "grenade-exploded:1:7",
            "grenade-exploded:4:none",
            "jailbird-attacked:42:True:35",
            "jailbird-exploded:43",
            "scp914-cycle:3:2:7",
            "warhead-unlocked:55",
            "voice-started",
            "dry-fired:42",
            "microhid-exploded:43",
            "microhid-winddown:0.5",
        ] {
            assert!(
                lifecycle_log.contains(expected),
                "fixture log missing {expected}: {lifecycle_log}"
            );
        }
        let other = Arc::clone(&host);
        assert!(
            std::thread::spawn(move || other.command(2, "fixture"))
                .join()
                .unwrap()
                .is_err()
        );
        let costs = host.cost_snapshot();
        for operation in [
            "player_added",
            "player_joined",
            "before_damage",
            "player_leaving",
            "generator_started",
            "generator_engaged",
            "tesla_shocked",
            "decontamination_phase_changed",
            "player_escaped",
            "player_teleported",
            "admin_toy_interacted",
            "landline_used",
            "pocket_dimension_captured",
            "pocket_dimension_escaped",
            "pocket_dimension_failed",
            "intercom_usage_started",
            "intercom_usage_ended",
            "scp914_activated",
            "throwable_thrown",
            "warhead_cancelled",
            "player_handcuffed",
            "player_handcuffs_removed",
            "cassie_announcement_queued",
            "spectating_target_changed",
            "radio_toggled",
            "warhead_lever_toggled",
            "generator_unlocked",
            "generator_door_toggled",
            "generator_activation_stopped",
            "voice_channel_changed",
            "mute_flags_changed",
            "round_restart_requested",
            "round_restarted",
            "scp914_knob_changed",
            "grenade_exploded",
            "jailbird_attacked",
            "jailbird_exploded",
            "scp914_cycle_completed",
            "warhead_panel_unlocked",
            "voice_started_transmitting",
            "dry_fired",
            "microhid_exploded",
            "microhid_wind_down",
        ] {
            assert!(
                costs.iter().any(|sample| sample.plugin_id == "fixture"
                    && sample.operation == operation
                    && sample.calls != 0),
                "missing cost attribution for {operation}"
            );
        }
        // A shutdown attempted from inside a callback is rejected and leaves the sink alive.
        let guard = host.enter_callback().unwrap();
        assert!(host.shutdown().is_err());
        drop(guard);
        let before_probe = host
            .cost_snapshot()
            .iter()
            .find(|sample| sample.plugin_id == "fixture" && sample.operation == "player_added")
            .map(|sample| sample.calls)
            .unwrap_or(0);
        bus.dispatch(&mut PlayerAdded {
            connection_id: 9,
            net_id: 14,
            player_id: 5,
            player_incarnation: 0,
        });
        let after_probe = host
            .cost_snapshot()
            .iter()
            .find(|sample| sample.plugin_id == "fixture" && sample.operation == "player_added")
            .map(|sample| sample.calls)
            .unwrap_or(0);
        assert!(
            after_probe > before_probe,
            "cost sink was lost by failed shutdown"
        );

        host.command(3, "fixture").unwrap();
        host.command(2, "fixture").unwrap();
        host.command(1, plugin.to_str().unwrap()).unwrap();
        host.shutdown().unwrap();
        assert!(host.command(2, "fixture").is_err());
        // A stopped host held elsewhere must not keep dispatching managed handlers.
        assert_eq!(bus.dispatch(&mut ConnectionOpened { connection_id: 7 }), 0);
        let weak_host = Arc::downgrade(&host);
        drop(host);
        assert!(weak_host.upgrade().is_none());
        assert_eq!(bus.dispatch(&mut ConnectionOpened { connection_id: 8 }), 0);
        // The CLR is process-wide, but its managed host can be stopped and started again.
        let restarted = unsafe {
            Host::start(
                Path::new(&nethost),
                &dir.join("SLForge.InProcess.dll"),
                &dir.join("SLForge.InProcess.runtimeconfig.json"),
                None,
                None,
            )
        }
        .unwrap();
        restarted.command(1, plugin.to_str().unwrap()).unwrap();
        restarted.shutdown().unwrap();
        let log = std::fs::read_to_string(log).unwrap();
        for text in ["added:7", "joined:7", "leaving:7"] {
            assert!(log.contains(text));
        }
        let added = log.find("added:7").expect("player added event");
        let joined = log.find("joined:7").expect("player joined event");
        let leaving = log.find("leaving:7").expect("player leaving event");
        assert!(added < joined && joined < leaving, "event order changed");
        assert_eq!(log.matches("enabled").count(), 4);
        assert_eq!(log.matches("disabled").count(), 4);
        if std::env::var("SLFORGE_TEST_THREAD").as_deref() == Ok("1") {
            assert!(log.contains("game-thread-rejected"));
            assert!(log.contains("service-thread-rejected"));
        }
        if std::env::var("SLFORGE_TEST_EVENT_GAME_API").as_deref() == Ok("1") {
            assert!(log.contains("event-game-api-unavailable"));
        }
    }
}

#[cfg(test)]
mod embedded_scope_fixture;
