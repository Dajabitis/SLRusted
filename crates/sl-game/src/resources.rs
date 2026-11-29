//! Typed resource ownership for a single authoritative game world.
//!
//! Nothing in this module clones game state. The owned groups (`NetworkIds`,
//! `RuntimeScratch`, `PlayerIdentityResources`, `ShieldResources`) are real
//! `Session` fields; the `*Resources` views are borrow-only projections built
//! from disjoint `&mut` field references. A system receives the declarations
//! and the prepared data it needs, never the whole `Session`.

use std::collections::{HashMap, VecDeque};

use mirror_proto::{NetworkWriter, message_id};
use sl_net::ConnectionId;
use sl_physics::PhysicsWorld;
use sl_physics::dynamics::Motion;

use crate::damage::Health;
use crate::effects::{Effect, Effects};
use crate::fpc::{FpcState, SyncData};
use crate::roles::PlayerRole;
use crate::round::Round;
use crate::scp173::Scp173;

/// The nine logical owners of authoritative state.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum ResourceGroup {
    Player,
    Inventory,
    Physics,
    Scp,
    Facility,
    Round,
    Effect,
    Network,
    Runtime,
}

impl ResourceGroup {
    pub const ALL: [Self; 9] = [
        Self::Player,
        Self::Inventory,
        Self::Physics,
        Self::Scp,
        Self::Facility,
        Self::Round,
        Self::Effect,
        Self::Network,
        Self::Runtime,
    ];

    /// Stable name for reports and the dependency graph.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Player => "player",
            Self::Inventory => "inventory",
            Self::Physics => "physics",
            Self::Scp => "scp",
            Self::Facility => "facility",
            Self::Round => "round",
            Self::Effect => "effect",
            Self::Network => "network",
            Self::Runtime => "runtime",
        }
    }
}

/// Which kind of access a system needs before it may be scheduled.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Access {
    Read,
    Write,
}

/// A single declared resource requirement.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ResourceRequest {
    pub group: ResourceGroup,
    pub access: Access,
}

impl ResourceRequest {
    pub const fn read(group: ResourceGroup) -> Self {
        Self {
            group,
            access: Access::Read,
        }
    }

    pub const fn write(group: ResourceGroup) -> Self {
        Self {
            group,
            access: Access::Write,
        }
    }

    /// Two requests conflict when they touch one group and at least one writes.
    pub fn conflicts_with(self, other: Self) -> bool {
        self.group == other.group && (self.access == Access::Write || other.access == Access::Write)
    }
}

/// Who may outlive a player, an object or a round.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ResourceOwner {
    /// One entry per connection; cleared on disconnect and role change.
    Player,
    /// One entry per connection, owned by the inventory subsystem.
    Inventory,
    /// Shared collision world; entries are keyed by net id.
    FacilityObject,
    /// One round; cleared when the next round starts.
    Round,
    /// The session itself; lives until shutdown.
    Session,
}

/// A declarative contract consumed by the dependency graph and scheduler.
#[derive(Clone, Copy, Debug)]
pub struct ResourceDeclaration {
    pub group: ResourceGroup,
    pub owner: ResourceOwner,
    /// Groups this one reads during its own update.
    pub reads: &'static [ResourceGroup],
    /// Groups this one mutates during its own update.
    pub writes: &'static [ResourceGroup],
    /// Lifecycle events that invalidate data in this group.
    pub invalidated_by: &'static [LifecycleEvent],
}

/// Static ownership and dependency map. It describes the current sequential
/// code honestly; agent 02 may refine `reads`/`writes` after auditing a system.
pub static RESOURCE_DECLARATIONS: &[ResourceDeclaration] = &[
    ResourceDeclaration {
        group: ResourceGroup::Player,
        owner: ResourceOwner::Player,
        reads: &[ResourceGroup::Round, ResourceGroup::Runtime],
        writes: &[ResourceGroup::Player],
        invalidated_by: &[
            LifecycleEvent::RoleChanged,
            LifecycleEvent::PlayerDisconnected,
            LifecycleEvent::RoundRestarted,
            LifecycleEvent::Shutdown,
        ],
    },
    ResourceDeclaration {
        group: ResourceGroup::Inventory,
        owner: ResourceOwner::Inventory,
        reads: &[ResourceGroup::Player, ResourceGroup::Facility],
        writes: &[ResourceGroup::Inventory],
        invalidated_by: &[
            LifecycleEvent::RoleChanged,
            LifecycleEvent::PlayerDisconnected,
            LifecycleEvent::RoundRestarted,
            LifecycleEvent::Shutdown,
        ],
    },
    ResourceDeclaration {
        group: ResourceGroup::Physics,
        owner: ResourceOwner::FacilityObject,
        reads: &[ResourceGroup::Facility, ResourceGroup::Player],
        writes: &[ResourceGroup::Physics],
        invalidated_by: &[
            LifecycleEvent::ObjectDestroyed,
            LifecycleEvent::RoundRestarted,
            LifecycleEvent::Shutdown,
        ],
    },
    ResourceDeclaration {
        group: ResourceGroup::Scp,
        owner: ResourceOwner::Player,
        reads: &[
            ResourceGroup::Player,
            ResourceGroup::Inventory,
            ResourceGroup::Physics,
            ResourceGroup::Facility,
            ResourceGroup::Effect,
        ],
        writes: &[ResourceGroup::Scp],
        invalidated_by: &[
            LifecycleEvent::RoleChanged,
            LifecycleEvent::PlayerDisconnected,
            LifecycleEvent::RoundEnded,
            LifecycleEvent::RoundRestarted,
            LifecycleEvent::Shutdown,
        ],
    },
    ResourceDeclaration {
        group: ResourceGroup::Facility,
        owner: ResourceOwner::FacilityObject,
        reads: &[ResourceGroup::Physics, ResourceGroup::Runtime],
        writes: &[ResourceGroup::Facility],
        invalidated_by: &[
            LifecycleEvent::ObjectDestroyed,
            LifecycleEvent::RoundRestarted,
            LifecycleEvent::Shutdown,
        ],
    },
    ResourceDeclaration {
        group: ResourceGroup::Round,
        owner: ResourceOwner::Round,
        reads: &[ResourceGroup::Player, ResourceGroup::Runtime],
        writes: &[ResourceGroup::Round],
        invalidated_by: &[
            LifecycleEvent::RoundEnded,
            LifecycleEvent::RoundRestarted,
            LifecycleEvent::Shutdown,
        ],
    },
    ResourceDeclaration {
        group: ResourceGroup::Effect,
        owner: ResourceOwner::Player,
        reads: &[ResourceGroup::Player, ResourceGroup::Scp],
        writes: &[ResourceGroup::Effect],
        invalidated_by: &[
            LifecycleEvent::RoleChanged,
            LifecycleEvent::PlayerDisconnected,
            LifecycleEvent::RoundRestarted,
            LifecycleEvent::Shutdown,
        ],
    },
    ResourceDeclaration {
        group: ResourceGroup::Network,
        owner: ResourceOwner::Session,
        reads: &[
            ResourceGroup::Player,
            ResourceGroup::Inventory,
            ResourceGroup::Facility,
            ResourceGroup::Runtime,
        ],
        writes: &[ResourceGroup::Network],
        invalidated_by: &[
            LifecycleEvent::PlayerDisconnected,
            LifecycleEvent::ObjectDestroyed,
            LifecycleEvent::RoundRestarted,
            LifecycleEvent::Shutdown,
        ],
    },
    ResourceDeclaration {
        group: ResourceGroup::Runtime,
        owner: ResourceOwner::Session,
        reads: &[],
        writes: &[ResourceGroup::Runtime],
        invalidated_by: &[LifecycleEvent::RoundRestarted, LifecycleEvent::Shutdown],
    },
];

/// Resource lifecycle points that invalidate cached or per-entity data.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum LifecycleEvent {
    SessionCreated,
    RoleChanged,
    PlayerDisconnected,
    ObjectDestroyed,
    RoundEnded,
    RoundRestarted,
    Shutdown,
}

impl LifecycleEvent {
    pub const ALL: [Self; 7] = [
        Self::SessionCreated,
        Self::RoleChanged,
        Self::PlayerDisconnected,
        Self::ObjectDestroyed,
        Self::RoundEnded,
        Self::RoundRestarted,
        Self::Shutdown,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::SessionCreated => "session_created",
            Self::RoleChanged => "role_changed",
            Self::PlayerDisconnected => "player_disconnected",
            Self::ObjectDestroyed => "object_destroyed",
            Self::RoundEnded => "round_ended",
            Self::RoundRestarted => "round_restarted",
            Self::Shutdown => "shutdown",
        }
    }

    /// Groups whose cached data must be reconsidered after this event.
    pub fn groups(self) -> Vec<ResourceGroup> {
        RESOURCE_DECLARATIONS
            .iter()
            .filter(|declaration| declaration.invalidated_by.contains(&self))
            .map(|declaration| declaration.group)
            .collect()
    }
}

const MAX_LIFECYCLE_HISTORY: usize = 64;

/// Explicit, bounded lifecycle ledger. It records *when* cleanup happened;
/// the cleanup itself stays in the existing gameplay code so behaviour does
/// not change. `generation` changes on restart/shutdown so prepared work from
/// a previous round can be rejected before it is applied.
#[derive(Debug, Default)]
pub struct ResourceLifecycle {
    generation: u32,
    active: Option<LifecycleEvent>,
    history: VecDeque<LifecycleEvent>,
    counts: [u32; LifecycleEvent::ALL.len()],
}

impl ResourceLifecycle {
    /// Marks the start of a lifecycle transition. Nested transitions are
    /// rejected: the caller must finish the current one first.
    pub fn begin(&mut self, event: LifecycleEvent) -> bool {
        if self.active.is_some() {
            return false;
        }
        self.active = Some(event);
        true
    }

    /// Completes a transition and appends it to the bounded history.
    pub fn end(&mut self, event: LifecycleEvent) -> bool {
        if self.active != Some(event) {
            return false;
        }
        self.active = None;
        self.complete(event);
        true
    }

    /// For a transition contained in one synchronous function.
    pub fn record(&mut self, event: LifecycleEvent) -> bool {
        if !self.begin(event) {
            return false;
        }
        self.end(event)
    }

    fn complete(&mut self, event: LifecycleEvent) {
        if event == LifecycleEvent::RoundRestarted || event == LifecycleEvent::Shutdown {
            self.generation = self.generation.wrapping_add(1);
        }
        if self.history.len() == MAX_LIFECYCLE_HISTORY {
            self.history.pop_front();
        }
        self.history.push_back(event);
        self.counts[event as usize] += 1;
    }

    pub fn active(&self) -> Option<LifecycleEvent> {
        self.active
    }

    pub fn generation(&self) -> u32 {
        self.generation
    }

    pub fn history(&self) -> &VecDeque<LifecycleEvent> {
        &self.history
    }

    pub fn count(&self, event: LifecycleEvent) -> u32 {
        self.counts[event as usize]
    }
}

/// Message ids are immutable for the lifetime of a session. Grouping them
/// removes 19 loose numbers from `Session` and gives the runtime one typed
/// owner to hand to message routing.
pub struct NetworkIds {
    pub(crate) role_sync_id: u16,
    pub(crate) role_pack_id: u16,
    pub(crate) stat_id: u16,
    pub(crate) reserve_ammo_id: u16,
    pub(crate) preferences_id: u16,
    pub(crate) fpc_position_id: u16,
    pub(crate) fpc_from_client_id: u16,
    pub(crate) damage_indicator_id: u16,
    pub(crate) autosync_id: u16,
    pub(crate) attachment_code_id: u16,
    pub(crate) attachment_pack_id: u16,
    pub(crate) attachment_preference_id: u16,
    pub(crate) subroutine_id: u16,
    pub(crate) hitmarker_id: u16,
    pub(crate) position_override_id: u16,
    pub(crate) rotation_override_id: u16,
    pub(crate) spectatable_visibility_id: u16,
    pub(crate) gravity_id: u16,
    pub(crate) scale_id: u16,
}

const SPAWN_PREFERENCES: &str = "PlayerRoles.RoleAssign.ScpSpawnPreferences+SpawnPreferences";
/// `InventorySystem.Items.Firearms.Ammo.ReserveAmmoSync+ReserveAmmoMessage`.
const RESERVE_AMMO_MESSAGE: &str =
    "InventorySystem.Items.Firearms.Ammo.ReserveAmmoSync+ReserveAmmoMessage";
const POSITION_OVERRIDE: &str =
    "PlayerRoles.FirstPersonControl.NetworkMessages.FpcPositionOverrideMessage";
const ROTATION_OVERRIDE: &str =
    "PlayerRoles.FirstPersonControl.NetworkMessages.FpcRotationOverrideMessage";
/// `SyncedGravityMessages.GravityMessage`.
const GRAVITY_MESSAGE: &str = "PlayerRoles.FirstPersonControl.SyncedGravityMessages+GravityMessage";
const SCALE_MESSAGE: &str = "PlayerRoles.FirstPersonControl.SyncedScaleMessages+ScaleMessage";

impl NetworkIds {
    pub(crate) fn new() -> Self {
        Self {
            role_sync_id: message_id(crate::roles::ROLE_SYNC_INFO),
            role_pack_id: message_id(crate::roles::ROLE_SYNC_INFO_PACK),
            stat_id: message_id(crate::stats::STAT_MESSAGE),
            reserve_ammo_id: message_id(RESERVE_AMMO_MESSAGE),
            preferences_id: message_id(SPAWN_PREFERENCES),
            fpc_position_id: message_id(crate::fpc::FPC_POSITION),
            fpc_from_client_id: message_id(crate::fpc::FPC_FROM_CLIENT),
            damage_indicator_id: message_id(crate::damage::DAMAGE_INDICATOR),
            autosync_id: message_id(crate::firearms::AUTOSYNC_MESSAGE),
            attachment_code_id: message_id(crate::firearms::ATTACHMENT_CODE),
            attachment_pack_id: message_id(crate::firearms::ATTACHMENT_CODE_PACK),
            attachment_preference_id: message_id(crate::firearms::ATTACHMENTS_PREFERENCE),
            subroutine_id: message_id(crate::subroutines::SUBROUTINE_MESSAGE),
            hitmarker_id: message_id(crate::damage::HITMARKER),
            position_override_id: message_id(POSITION_OVERRIDE),
            rotation_override_id: message_id(ROTATION_OVERRIDE),
            spectatable_visibility_id: message_id(
                crate::session::spectating::SPECTATABLE_VISIBILITY_MESSAGE,
            ),
            gravity_id: message_id(GRAVITY_MESSAGE),
            scale_id: message_id(SCALE_MESSAGE),
        }
    }
}

/// Scratch buffers and timing owned by the runtime. They are reused between
/// ticks, never shared with workers, and can be handed out as one borrow.
pub struct RuntimeScratch {
    pub(crate) position_entries: Vec<(i32, SyncData)>,
    pub(crate) position_writer: NetworkWriter,
    pub(crate) position_packet: NetworkWriter,
    pub(crate) firearm_context_scratch: HashMap<ConnectionId, crate::firearms::OwnerContext>,
    pub(crate) effect_ticks_scratch: Vec<(ConnectionId, Effect, u32)>,
    pub(crate) physics_updates: Vec<(u32, Motion)>,
    pub(crate) send_rate: f64,
    pub(crate) send_cooldown: f64,
}

impl Default for RuntimeScratch {
    fn default() -> Self {
        Self {
            position_entries: Vec::new(),
            position_writer: NetworkWriter::new(),
            position_packet: NetworkWriter::new(),
            firearm_context_scratch: HashMap::new(),
            effect_ticks_scratch: Vec::new(),
            physics_updates: Vec::new(),
            send_rate: 1.0 / 60.0,
            send_cooldown: 0.0,
        }
    }
}

impl RuntimeScratch {
    /// `1 / clamp(server_tickrate, 10, 60)`, matching the existing calculation.
    pub fn set_send_rate(&mut self, tickrate: u32) {
        self.send_rate = 1.0 / tickrate.clamp(10, 60) as f64;
    }

    /// Empties per-tick buffers while keeping their allocations.
    pub fn reset_for_tick(&mut self) {
        self.position_entries.clear();
        self.position_writer.clear();
        self.position_packet.clear();
        self.effect_ticks_scratch.clear();
        self.physics_updates.clear();
    }
}

const MAX_RETIRED_IDENTITIES: usize = 4096;

/// Player-owned metadata that does not belong to roles, health or movement.
#[derive(Default)]
pub struct PlayerIdentityResources {
    pub(crate) display_names: HashMap<ConnectionId, String>,
    pub(crate) custom_infos: HashMap<ConnectionId, String>,
    pub(crate) vc_privacy: HashMap<ConnectionId, u8>,
    pub(crate) player_identities: HashMap<ConnectionId, (Option<String>, String)>,
    pub(crate) retired_identities: HashMap<u32, (Option<String>, String)>,
    pub(crate) death_screens: HashMap<ConnectionId, Vec<u8>>,
}

impl PlayerIdentityResources {
    /// Disconnect cleanup: names and flags go away, the footprint is retired
    /// by net id with the same bounded table as before.
    pub(crate) fn forget(&mut self, conn: ConnectionId, net_id: Option<u32>) {
        self.display_names.remove(&conn);
        self.custom_infos.remove(&conn);
        self.vc_privacy.remove(&conn);
        self.death_screens.remove(&conn);
        if let Some(identity) = self.player_identities.remove(&conn)
            && let Some(net_id) = net_id
        {
            if self.retired_identities.len() >= MAX_RETIRED_IDENTITIES {
                self.retired_identities.clear();
            }
            self.retired_identities.insert(net_id, identity);
        }
    }
}

/// The private shield timing caches, separated from the public `Effects` and
/// `HumanHumeShield` owners.
#[derive(Default)]
pub struct ShieldResources {
    pub(crate) scp_shield_regen_at: HashMap<ConnectionId, f64>,
    pub(crate) scp_shield_sent_max: HashMap<ConnectionId, f32>,
}

impl ShieldResources {
    pub(crate) fn forget(&mut self, conn: ConnectionId) {
        self.scp_shield_regen_at.remove(&conn);
        self.scp_shield_sent_max.remove(&conn);
    }
}

/// Disjoint mutable projections of the authoritative state.
///
/// Constructed only by [`crate::session::Session::resources_mut`]. Each view
/// holds references, not copies, and no field appears in two views.
pub struct SessionViews<'a> {
    pub player: PlayerResources<'a>,
    pub inventory: InventoryResources<'a>,
    pub physics: PhysicsResources<'a>,
    pub scp: ScpResources<'a>,
    pub facility: FacilityResources<'a>,
    pub round: RoundResources<'a>,
    pub effect: EffectResources<'a>,
    pub network: NetworkResources<'a>,
    pub runtime: RuntimeResources<'a>,
}

pub struct PlayerResources<'a> {
    pub roles: &'a mut HashMap<ConnectionId, PlayerRole>,
    pub health: &'a mut HashMap<ConnectionId, Health>,
    pub identity: &'a mut PlayerIdentityResources,
}

pub struct InventoryResources<'a> {
    pub inventories: &'a mut Option<crate::inventory::Inventories>,
    pub searches: &'a mut crate::pickups::Searches,
    pub medicines: &'a mut crate::medicines::Medicines,
}

pub struct PhysicsResources<'a> {
    pub physics: &'a mut Option<PhysicsWorld>,
    pub waypoints: &'a mut crate::waypoints::Waypoints,
    pub pending_door_ops: &'a mut Vec<crate::doors::DoorOp>,
}

pub struct ScpResources<'a> {
    pub scp173: &'a mut HashMap<ConnectionId, Scp173>,
    pub scp079: &'a mut HashMap<ConnectionId, crate::scp079::Scp079>,
    // Part of the SCP group contract; the sequential path still owns this type directly.
    #[allow(dead_code)]
    pub(crate) grenades: &'a mut crate::grenades::Grenades,
}

pub struct FacilityResources<'a> {
    pub facility: &'a mut crate::facility::FacilityObjects,
    pub elevators: &'a mut crate::elevators::Elevators,
    pub rooms: &'a mut crate::zones::Rooms,
}

pub struct RoundResources<'a> {
    pub round: &'a mut Round,
    pub waves: &'a mut crate::respawn::Waves,
    pub cassie: &'a mut crate::cassie::Queue,
}

pub struct EffectResources<'a> {
    // Part of the effect group contract; the sequential path still owns this type directly.
    #[allow(dead_code)]
    pub(crate) effects: &'a mut Effects,
    pub hume_shield: &'a mut crate::hume_shield::HumanHumeShield,
    pub shields: &'a mut ShieldResources,
}

pub struct NetworkResources<'a> {
    pub ids: &'a mut NetworkIds,
    pub sent: &'a mut HashMap<(ConnectionId, ConnectionId), FpcState>,
    pub reserve_last_sent: &'a mut HashMap<ConnectionId, (i32, u16)>,
}

pub struct RuntimeResources<'a> {
    pub scratch: &'a mut RuntimeScratch,
    pub simulation_now: &'a mut f64,
    pub lifecycle: &'a mut ResourceLifecycle,
}

/// Input for a worker task. It carries the lifecycle generation so a result
/// computed across a round restart can be discarded at apply time.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PreparedWork<T> {
    pub generation: u32,
    pub sequence: u64,
    pub payload: T,
}

impl<T> PreparedWork<T> {
    pub fn new(generation: u32, sequence: u64, payload: T) -> Self {
        Self {
            generation,
            sequence,
            payload,
        }
    }

    pub fn into_payload(self) -> T {
        self.payload
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum QueueError {
    Full,
}

/// Bounded FIFO for prepared results. Push allocates at construction only;
/// an overfull queue is rejected instead of growing without limit. The owner
/// thread drains it in sequence order.
#[derive(Debug)]
pub struct BoundedWorkQueue<T> {
    capacity: usize,
    next_sequence: u64,
    items: VecDeque<PreparedWork<T>>,
}

impl<T> BoundedWorkQueue<T> {
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            capacity,
            next_sequence: 0,
            items: VecDeque::with_capacity(capacity),
        }
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Assigns the next monotonically increasing sequence number.
    pub fn push(&mut self, generation: u32, payload: T) -> Result<u64, QueueError> {
        if self.items.len() >= self.capacity {
            return Err(QueueError::Full);
        }
        let sequence = self.next_sequence;
        self.next_sequence = self.next_sequence.wrapping_add(1);
        self.items
            .push_back(PreparedWork::new(generation, sequence, payload));
        Ok(sequence)
    }

    /// Drains everything currently queued, oldest first. Callers must apply
    /// the batch on the owner thread and skip entries from an old generation.
    pub fn drain_in_order(&mut self) -> impl Iterator<Item = PreparedWork<T>> + '_ {
        self.items.drain(..)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_group_has_one_declaration_and_valid_sets() {
        for group in ResourceGroup::ALL {
            let matching: Vec<_> = RESOURCE_DECLARATIONS
                .iter()
                .filter(|declaration| declaration.group == group)
                .collect();
            assert_eq!(matching.len(), 1, "missing or duplicate declaration");
            let declaration = matching[0];
            assert!(!declaration.reads.contains(&group));
            assert!(declaration.writes.contains(&group));
            assert!(!declaration.invalidated_by.is_empty());
        }
    }

    #[test]
    fn access_requests_conflict_only_on_a_write() {
        assert!(
            ResourceRequest::write(ResourceGroup::Physics)
                .conflicts_with(ResourceRequest::read(ResourceGroup::Physics))
        );
        assert!(
            ResourceRequest::read(ResourceGroup::Scp)
                .conflicts_with(ResourceRequest::write(ResourceGroup::Scp))
        );
        assert!(
            !ResourceRequest::read(ResourceGroup::Player)
                .conflicts_with(ResourceRequest::read(ResourceGroup::Player))
        );
        assert!(
            !ResourceRequest::write(ResourceGroup::Player)
                .conflicts_with(ResourceRequest::write(ResourceGroup::Inventory))
        );
    }

    #[test]
    fn lifecycle_rejects_nesting_and_bounds_history() {
        let mut lifecycle = ResourceLifecycle::default();
        assert_eq!(lifecycle.generation(), 0);
        assert!(lifecycle.begin(LifecycleEvent::RoleChanged));
        assert!(!lifecycle.begin(LifecycleEvent::PlayerDisconnected));
        assert!(lifecycle.end(LifecycleEvent::RoleChanged));
        assert!(!lifecycle.end(LifecycleEvent::RoleChanged));
        assert_eq!(lifecycle.count(LifecycleEvent::RoleChanged), 1);
        assert_eq!(lifecycle.active(), None);

        for _ in 0..(MAX_LIFECYCLE_HISTORY + 10) {
            assert!(lifecycle.record(LifecycleEvent::PlayerDisconnected));
        }
        assert_eq!(lifecycle.history().len(), MAX_LIFECYCLE_HISTORY);
        assert_eq!(lifecycle.generation(), 0);

        assert!(lifecycle.record(LifecycleEvent::RoundRestarted));
        assert_eq!(lifecycle.generation(), 1);
        assert!(lifecycle.record(LifecycleEvent::Shutdown));
        assert_eq!(lifecycle.generation(), 2);
    }

    #[test]
    fn network_ids_are_built_once_from_schema_names() {
        let first = NetworkIds::new();
        let second = NetworkIds::new();
        assert_eq!(first.autosync_id, second.autosync_id);
        assert_eq!(first.hitmarker_id, second.hitmarker_id);
        assert_eq!(first.role_sync_id, message_id(crate::roles::ROLE_SYNC_INFO));
    }

    #[test]
    fn runtime_scratch_keeps_capacity_but_drops_stale_entries() {
        let mut scratch = RuntimeScratch::default();
        scratch.position_entries.reserve(8);
        scratch.position_entries.push((
            1,
            SyncData {
                movement_state: 0,
                position: None,
                rotation: None,
                custom: false,
            },
        ));
        scratch.effect_ticks_scratch.push((1, Effect::Bleeding, 1));
        scratch
            .physics_updates
            .push((1, Motion::at([0.0; 3], [0.0, 0.0, 0.0, 1.0])));
        scratch.send_cooldown = 0.25;
        let capacity = scratch.position_entries.capacity();
        scratch.reset_for_tick();
        assert!(scratch.position_entries.is_empty());
        assert!(scratch.effect_ticks_scratch.is_empty());
        assert!(scratch.physics_updates.is_empty());
        assert!(scratch.position_entries.capacity() >= capacity);
        assert_eq!(scratch.send_cooldown, 0.25);
        scratch.set_send_rate(300);
        assert!((scratch.send_rate - 1.0 / 60.0).abs() < f64::EPSILON);
        scratch.set_send_rate(128);
        assert!((scratch.send_rate - 1.0 / 60.0).abs() < f64::EPSILON);
        scratch.set_send_rate(5);
        assert!((scratch.send_rate - 1.0 / 10.0).abs() < f64::EPSILON);
    }

    #[test]
    fn player_identity_cleanup_retires_a_bounded_footprint() {
        let mut resources = PlayerIdentityResources::default();
        for conn in 1_i32..=4 {
            resources.player_identities.insert(
                conn,
                (Some(format!("user{conn}")), format!("127.0.0.{conn}")),
            );
            resources.display_names.insert(conn, format!("p{conn}"));
        }
        for net_id in 0..MAX_RETIRED_IDENTITIES as u32 {
            resources
                .retired_identities
                .insert(net_id, (None, String::new()));
        }
        resources.forget(4, Some(99));
        assert!(!resources.player_identities.contains_key(&4));
        assert!(!resources.display_names.contains_key(&4));
        assert_eq!(resources.retired_identities.len(), 1);
        assert!(resources.retired_identities.contains_key(&99));
    }

    #[test]
    fn shield_cache_forget_is_per_connection() {
        let mut shields = ShieldResources::default();
        shields.scp_shield_regen_at.insert(1, 10.0);
        shields.scp_shield_sent_max.insert(1, 50.0);
        shields.scp_shield_regen_at.insert(2, 20.0);
        shields.scp_shield_sent_max.insert(2, 75.0);
        shields.forget(1);
        assert!(!shields.scp_shield_regen_at.contains_key(&1));
        assert!(!shields.scp_shield_sent_max.contains_key(&1));
        assert_eq!(shields.scp_shield_regen_at.get(&2), Some(&20.0));
        assert_eq!(shields.scp_shield_sent_max.get(&2), Some(&75.0));
    }

    #[test]
    fn work_queue_is_bounded_and_applies_in_sequence() {
        let mut queue = BoundedWorkQueue::with_capacity(2);
        assert_eq!(queue.push(3, "a"), Ok(0));
        assert_eq!(queue.push(3, "b"), Ok(1));
        assert_eq!(queue.push(3, "c"), Err(QueueError::Full));
        let batch: Vec<_> = queue.drain_in_order().collect();
        assert_eq!(batch.len(), 2);
        assert_eq!(batch[0].sequence, 0);
        assert_eq!(batch[1].sequence, 1);
        assert!(batch.iter().all(|work| work.generation == 3));
        assert!(queue.is_empty());
        assert_eq!(queue.push(4, "d"), Ok(2));
    }
}
