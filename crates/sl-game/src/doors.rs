//! Door interactions: `InteractionCoordinator.CmdServerInteract` on a door, then
//! `DoorVariant.ServerInteract` (locks, permissions, the animation cooldown) and the doors'
//! denial RPCs.
//!
//! Permissions come from the keycard the player holds; bypass mode opens everything.

use std::collections::HashMap;

use mirror_proto::{NetworkReader, NetworkWriter, RemoteCall, function_hash};
use sl_net::MirrorServer;
use sl_net::server::RELIABLE;
use sl_net::world::World;
use sl_proto::{ObjectTemplate, Schema};

pub const CMD_SERVER_INTERACT: &str = "System.Void Interactables.InteractionCoordinator::CmdServerInteract(Mirror.NetworkIdentity,System.Byte)";
const BEEP: &str = "System.Void Interactables.Interobjects.BasicDoor::RpcPlayBeepSound()";
const DENIED_ANIMS: &str = "System.Void Interactables.Interobjects.BasicDoor::PlayDeniedButtonAnims(Interactables.Interobjects.DoorUtils.DoorPermissionFlags)";
const CHECKPOINT_BEEP: &str =
    "System.Void Interactables.Interobjects.CheckpointDoor::RpcPlayDeniedBeep()";
const CHECKPOINT_DENIED_ANIMS: &str = "System.Void Interactables.Interobjects.CheckpointDoor::PlayDeniedButtonAnims(Interactables.Interobjects.DoorUtils.DoorPermissionFlags)";
const AIRLOCK_ALARM: &str = "System.Void Interactables.Interobjects.AirlockController::RpcAlarm()";
const WALLABLE_CONNECTOR: &str = "MapGeneration.RoomConnectors.WallableSmallNodeRoomConnector";

/// `DoorPermissionFlags`.
pub mod permission {
    pub const ALL: u16 = 65535;
    pub const CHECKPOINTS: u16 = 1;
    pub const EXIT_GATES: u16 = 2;
    pub const INTERCOM: u16 = 4;
    pub const ALPHA_WARHEAD: u16 = 8;
    pub const CONTAINMENT_LEVEL_ONE: u16 = 16;
    pub const CONTAINMENT_LEVEL_TWO: u16 = 32;
    pub const CONTAINMENT_LEVEL_THREE: u16 = 64;
    pub const ARMORY_LEVEL_ONE: u16 = 128;
    pub const ARMORY_LEVEL_TWO: u16 = 256;
    pub const ARMORY_LEVEL_THREE: u16 = 512;
    pub const SCP_OVERRIDE: u16 = 1024;
}

/// `DoorLockReason`.
pub mod lock {
    pub const REGULAR_079: u16 = 1;
    pub const LOCKDOWN_079: u16 = 2;
    pub const WARHEAD: u16 = 4;
    pub const ADMIN_COMMAND: u16 = 8;
    pub const DECONT_LOCKDOWN: u16 = 16;
    pub const DECONT_EVACUATE: u16 = 32;
    pub const SPECIAL_DOOR_FEATURE: u16 = 64;
    pub const NO_POWER: u16 = 128;
    pub const ISOLATION: u16 = 256;
    pub const LOCKDOWN_2176: u16 = 512;
}

/// `DoorDamageType` flag values from schema.
pub mod damage_type {
    pub const NONE: u8 = 1;
    pub const SERVER_COMMAND: u8 = 2;
    pub const GRENADE: u8 = 4;
    pub const WEAPON: u8 = 8;
    pub const SCP096: u8 = 16;
    pub const PARTICLE_DISRUPTOR: u8 = 32;
}

/// `DoorEventOpenerExtension.OpenerEventType` (the warhead events are not ported yet).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenerEvent {
    DeconEvac,
    DeconFinish,
    DeconReset,
}

/// `StandardDistanceVerification`: 2.42 m, with lag compensation.
pub(crate) const MAX_DISTANCE: f32 = 2.42 * 1.4;
/// `DoorVariant.DeniedCooldown`.
const DENIED_COOLDOWN: f32 = 1.0;

/// `DoorLockReason` bits by `DoorLockUtils.GetMode`.
const FULL_LOCK: u16 = lock::ADMIN_COMMAND
    | lock::DECONT_LOCKDOWN
    | lock::SPECIAL_DOOR_FEATURE
    | lock::NO_POWER
    | lock::LOCKDOWN_2176;
const SCP_OVERRIDE: u16 = lock::REGULAR_079 | lock::LOCKDOWN_079;
const CAN_OPEN_ONLY: u16 = lock::WARHEAD | lock::DECONT_EVACUATE;
const CAN_CLOSE_ONLY: u16 = lock::ISOLATION;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// BasicDoor and its kin (breakable, pryable, gates).
    Basic,
    Checkpoint,
    /// Doors players cannot use directly (elevator doors, dummies, airlock-driven...).
    NoInteraction,
}

struct Door {
    kind: Kind,
    permissions: u16,
    require_all: bool,
    cooldown: f32,
    anim_cooldown: f32,
    denied_cooldown: f32,
    /// Seconds since the door was last told to open, while it stays open.
    open_for: Option<f32>,
    /// Has a `DoorEventOpenerExtension`.
    event_opener: bool,
    /// `RequiredPermissions.Bypass2176`.
    bypass_2176: bool,
    /// `INonInteractableDoor.IgnoreLockdowns`.
    ignore_lockdowns: bool,
    /// World position of the door's object.
    position: [f32; 3],
    /// World position of the `DoorVariant` transform used by `RegisterRooms`.
    portal_position: [f32; 3],
    /// The object's `transform.forward`.
    forward: [f32; 3],
    max_health: Option<f32>,
    ignored_damage_sources: u32,
    damageable: bool,
}

/// A door as the Remote Admin door commands see it (`DoorVariant.AllDoors`).
#[derive(Clone, Debug, PartialEq)]
pub struct DoorInfo {
    pub net_id: u32,
    pub component: usize,
    /// `DoorNametagExtension.GetName` of the door's object.
    pub name: Option<String>,
    /// The component sits on the object itself (not a checkpoint's sub door).
    pub main: bool,
    pub open: bool,
    pub locks: u16,
    /// `RequiredPermissions.RequiredPermissions > 0`.
    pub card_required: bool,
    pub position: [f32; 3],
    pub forward: [f32; 3],
    /// `BreakableDoor.Rooms`: the room (prefab instance index) of the door.
    pub room: Option<usize>,
    /// `IDamageableDoor`: the door can be destroyed and repaired.
    pub damageable: bool,
}

/// `CheckpointDoor.SequenceState`.
const IDLE: u8 = 0;
const GRANTED: u8 = 1;
const OPEN_LOOP: u8 = 2;
const CLOSING_WARNING: u8 = 3;

/// A checkpoint's `CheckpointSequenceController`.
struct Checkpoint {
    /// Component indices of the sub doors, in the same object.
    sub_doors: Vec<usize>,
    open_loop_time: f32,
    warning_time: f32,
    remaining: f32,
    sequence: u8,
}

/// State owned by `AirlockController` for its two door leaves.
#[derive(Clone)]
struct Airlock {
    controller: (u32, usize),
    doors: [Vec<(u32, usize)>; 2],
    duration: f32,
    cooldown: f32,
    timer: f32,
    target_a: bool,
    doors_locked: bool,
    warhead_in_progress: bool,
    disabled: bool,
}

/// An interactable collider in the world.
struct Collider {
    id: u8,
    /// The door component it belongs to.
    component: usize,
    point: [f32; 3],
}

/// The player interacting: where it stands, whether it is alive and the door permissions it
/// holds (the keycard in hand).
#[derive(Clone, Copy, Debug)]
pub struct Interactor {
    pub position: [f32; 3],
    pub alive: bool,
    /// `GetCombinedPermissions`: `All` in bypass mode.
    pub permissions: u16,
    /// `ServerRoles.BypassMode`: locks do not stop the player (`TryResolveLock`).
    pub bypass: bool,
}

/// What an interaction did, for logs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Interaction {
    Opened(u32),
    Closed(u32),
    Denied(u32),
    Locked(u32),
    AirlockAlarm(u32),
    /// Ignored: no door, too far, busy, or the player cannot interact.
    Ignored,
}

pub struct Doors {
    schema: std::sync::Arc<Schema>,
    /// By (net id, component index).
    doors: HashMap<(u32, usize), Door>,
    colliders: HashMap<u32, Vec<Collider>>,
    templates: HashMap<u32, ObjectTemplate>,
    checkpoints: HashMap<(u32, usize), Checkpoint>,
    hash: u16,
    /// Door objects whose `TargetState` changed since `take_changed`.
    changed: Vec<u32>,
    /// The two leaf identities of an airlock; parent copies share the same scene components.
    airlocks: Vec<Airlock>,
    names: HashMap<u32, String>,
    /// The room (prefab instance index) of a door's object.
    rooms: HashMap<u32, usize>,
    remaining_health: HashMap<(u32, usize), f32>,
    /// Bidirectional `(parent_net_id, child_comp) <-> (child_net_id, root_comp)` links for nested
    /// child `NetworkIdentity` doors (`Checkpoint` sub-doors, `Airlock` leaves).
    mirrors: HashMap<(u32, usize), (u32, usize)>,
    /// `DoorScheduledUnlocker.Entries`: `(remaining_seconds, flags_to_unset)` per door component.
    scheduled_unlocks: HashMap<(u32, usize), (f32, u16)>,
}

/// Result of applying the game's `BreakableDoor.ServerDamage` rules.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DoorDamageResult {
    Ignored,
    Damaged { remaining: f32 },
    Destroyed,
}

/// Deferred door operation queued during `Session` gameplay updates (when `Doors` is owned by the
/// caller of `Session` and flushed immediately afterwards).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DoorOp {
    DamageByNetId {
        net_id: u32,
        damage: f32,
        damage_type: u8,
    },
    ForceOpenBreakable {
        net_id: u32,
    },
    LockdownRoom2176 {
        room: usize,
        lockdown_duration: f32,
    },
}

fn rotate(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let [x, y, z, w] = q;
    let [vx, vy, vz] = v;
    let (tx, ty, tz) = (
        2.0 * (y * vz - z * vy),
        2.0 * (z * vx - x * vz),
        2.0 * (x * vy - y * vx),
    );
    [
        vx + w * tx + (y * tz - z * ty),
        vy + w * ty + (z * tx - x * tz),
        vz + w * tz + (x * ty - y * tx),
    ]
}

fn kind_of(schema: &Schema, script: &str) -> Kind {
    let chain: Vec<&str> = schema
        .hierarchy(script)
        .iter()
        .map(|b| b.name.as_str())
        .collect();
    if chain.contains(&"Interactables.Interobjects.CheckpointDoor") {
        Kind::Checkpoint
    } else if chain.contains(&"Interactables.Interobjects.ElevatorDoor")
        || chain.contains(&"Interactables.Interobjects.DummyDoor")
    {
        Kind::NoInteraction
    } else if chain.contains(&"Interactables.Interobjects.BasicDoor") {
        Kind::Basic
    } else {
        Kind::NoInteraction
    }
}

impl Doors {
    pub fn new(schema: std::sync::Arc<Schema>) -> Self {
        Self {
            schema,
            doors: HashMap::new(),
            colliders: HashMap::new(),
            templates: HashMap::new(),
            checkpoints: HashMap::new(),
            hash: function_hash(CMD_SERVER_INTERACT),
            changed: Vec::new(),
            airlocks: Vec::new(),
            names: HashMap::new(),
            rooms: HashMap::new(),
            remaining_health: HashMap::new(),
            mirrors: HashMap::new(),
            scheduled_unlocks: HashMap::new(),
        }
    }

    /// The command this module handles.
    pub fn command_hash(&self) -> u16 {
        self.hash
    }

    pub fn set_names(&mut self, names: HashMap<u32, String>) {
        self.names = names;
    }

    /// `WallableSmallNodeRoomConnector.Network_syncBitmask`: the wall panels `ServerDetectWalls`
    /// activated. The SyncVar hook `UpdateMask` shows/hides the panels on the client.
    pub fn set_wall_bitmask(&mut self, world: &mut World, net_id: u32, bitmask: u8) {
        let Some(t) = self.templates.get(&net_id) else {
            return;
        };
        let Some(component) = t.behaviour_index(WALLABLE_CONNECTOR) else {
            return;
        };
        self.set_var(world, net_id, component, "_syncBitmask", vec![bitmask]);
    }

    /// `DoorEventOpenerExtension.Trigger`: warhead events apply throughout the facility.
    pub fn warhead_event(
        &mut self,
        world: &mut World,
        start: bool,
        isolate: bool,
        lock_gates: bool,
    ) {
        let keys: Vec<_> = self
            .doors
            .iter()
            .filter(|(_, d)| d.event_opener)
            .map(|(k, _)| *k)
            .collect();
        for key in keys {
            if self.locks_of(world, key) & lock::SPECIAL_DOOR_FEATURE != 0 {
                continue;
            }
            if !start {
                self.change_lock_of(world, key, lock::WARHEAD, false);
                self.change_lock_of(world, key, lock::ISOLATION, false);
                continue;
            }
            if isolate
                && self
                    .doors
                    .get(&key)
                    .is_some_and(|d| d.kind == Kind::Checkpoint)
            {
                self.change_lock_of(world, key, lock::ISOLATION, true);
                continue;
            }
            let pryable = self
                .templates
                .get(&key.0)
                .and_then(|t| t.behaviours.get(key.1))
                .is_some_and(|b| {
                    self.schema
                        .hierarchy(&b.script)
                        .iter()
                        .any(|c| c.name == "Interactables.Interobjects.PryableDoor")
                });
            let gate = self.names.get(&key.0).is_some_and(|s| s.contains("GATE"));
            if lock_gates || !pryable || !gate {
                self.set_target_state(world, key, true);
                self.change_lock_of(world, key, lock::WARHEAD, true);
            }
        }
        for index in 0..self.airlocks.len() {
            self.airlocks[index].warhead_in_progress = start;
            let doors = self.airlocks[index].doors.clone();
            let target_a = if start {
                self.airlocks[index].target_a
            } else {
                !self.airlocks[index].target_a
            };
            self.airlocks[index].target_a = target_a;
            for (side, keys) in doors.iter().enumerate() {
                for &key in keys {
                    self.change_lock_of(world, key, lock::WARHEAD, start);
                    if start {
                        self.set_target_state(world, key, true);
                    } else {
                        let target = if side == 0 { !target_a } else { target_a };
                        self.set_target_state(world, key, target);
                    }
                }
            }
        }
    }

    /// `AlphaWarheadController.Detonate`: lift doors retain the Warhead opening lock.
    pub fn lock_elevators_for_warhead(&mut self, world: &mut World) {
        let keys: Vec<_> = self
            .doors
            .keys()
            .copied()
            .filter(|(id, i)| {
                self.templates
                    .get(id)
                    .and_then(|t| t.behaviours.get(*i))
                    .is_some_and(|b| b.elevator.is_some())
            })
            .collect();
        for key in keys {
            self.change_lock_of(world, key, lock::WARHEAD, true);
        }
    }

    /// `AirlockController.EventTriggerred(DeconFinish)` closes and permanently locks both leaves.
    pub fn decontamination_finished(&mut self, world: &mut World) {
        for index in 0..self.airlocks.len() {
            let doors = self.airlocks[index].doors.clone();
            self.airlocks[index].doors_locked = true;
            self.airlocks[index].timer = 65535.0;
            for key in doors.iter().flatten().copied() {
                self.change_lock_of(world, key, lock::DECONT_LOCKDOWN, true);
                self.set_target_state(world, key, false);
            }
        }
    }

    /// Registers the doors and colliders of a spawned map object.
    pub fn add(
        &mut self,
        net_id: u32,
        t: &ObjectTemplate,
        world_position: [f32; 3],
        world_rotation: [f32; 4],
    ) {
        let mut any = false;
        for (i, b) in t.behaviours.iter().enumerate() {
            let Some(d) = &b.door else { continue };
            any = true;
            self.doors.insert(
                (net_id, i),
                Door {
                    kind: kind_of(&self.schema, &b.script),
                    permissions: d.permissions,
                    require_all: d.require_all,
                    cooldown: d.cooldown,
                    anim_cooldown: 0.0,
                    denied_cooldown: 0.0,
                    open_for: None,
                    event_opener: d.event_opener,
                    bypass_2176: d.bypass_2176,
                    ignore_lockdowns: d.ignore_lockdowns,
                    position: world_position,
                    portal_position: crate::geometry::add(
                        world_position,
                        rotate(world_rotation, d.local_position),
                    ),
                    forward: rotate(world_rotation, [0.0, 0.0, 1.0]),
                    max_health: d.max_health,
                    ignored_damage_sources: d.ignored_damage_sources,
                    damageable: d.damageable,
                },
            );
            if !d.sub_doors.is_empty() {
                let prefix = format!("{}/", b.path);
                let sub_doors = d
                    .sub_doors
                    .iter()
                    .filter_map(|name| {
                        t.behaviours.iter().position(|s| {
                            s.door.is_some()
                                && s.path.starts_with(&prefix)
                                && s.path.rsplit('/').next() == Some(name.as_str())
                        })
                    })
                    .collect();
                self.checkpoints.insert(
                    (net_id, i),
                    Checkpoint {
                        sub_doors,
                        open_loop_time: d.open_loop_time,
                        warning_time: d.warning_time,
                        remaining: 0.0,
                        sequence: IDLE,
                    },
                );
            }
        }
        if !any {
            return;
        }
        let colliders = t
            .colliders
            .iter()
            .filter_map(|c| {
                let target = c.target.as_ref()?;
                let component = t.behaviours.iter().position(|b| {
                    b.script == target.script
                        && b.path.rsplit('/').next() == Some(target.object.as_str())
                })?;
                let offset = rotate(world_rotation, c.point);
                Some(Collider {
                    id: c.collider_id,
                    component,
                    point: std::array::from_fn(|k| world_position[k] + offset[k]),
                })
            })
            .collect();
        self.colliders.insert(net_id, colliders);
        self.templates.insert(net_id, t.clone());
    }

    /// The room (prefab instance index) of a door object, for `RoomTPCommand`.
    pub fn set_room(&mut self, net_id: u32, room: usize) {
        self.rooms.insert(net_id, room);
    }

    /// Apply `BreakableDoor.ServerDamage` (or `CheckpointDoor.ServerDamage` forwarding to its
    /// `SubDoors`); `damage_type` is a `DoorDamageType` flag from schema.
    pub fn apply_damage(
        &mut self,
        world: &mut World,
        net_id: u32,
        component: usize,
        damage: f32,
        damage_type: u8,
    ) -> DoorDamageResult {
        let key = (net_id, component);
        if let Some(sub_doors) = self.checkpoints.get(&key).map(|c| c.sub_doors.clone()) {
            let mut any_damaged = false;
            let mut min_remaining = f32::MAX;
            for sub in sub_doors {
                match self.apply_damage_leaf(world, (net_id, sub), damage, damage_type) {
                    DoorDamageResult::Ignored => {}
                    DoorDamageResult::Damaged { remaining } => {
                        any_damaged = true;
                        min_remaining = min_remaining.min(remaining);
                    }
                    DoorDamageResult::Destroyed => {
                        any_damaged = true;
                        min_remaining = 0.0;
                    }
                }
            }
            if !any_damaged {
                return DoorDamageResult::Ignored;
            }
            let all_destroyed = self.checkpoints[&key]
                .sub_doors
                .iter()
                .all(|&sub| self.destroyed(world, (net_id, sub)));
            return if all_destroyed {
                DoorDamageResult::Destroyed
            } else {
                DoorDamageResult::Damaged {
                    remaining: if min_remaining == f32::MAX {
                        0.0
                    } else {
                        min_remaining
                    },
                }
            };
        }
        self.apply_damage_leaf(world, key, damage, damage_type)
    }

    fn apply_damage_leaf(
        &mut self,
        world: &mut World,
        key: (u32, usize),
        damage: f32,
        damage_type: u8,
    ) -> DoorDamageResult {
        let (net_id, component) = key;
        let Some(door) = self.doors.get(&key) else {
            return DoorDamageResult::Ignored;
        };
        let Some(max_health) = door.max_health.filter(|_| door.damageable) else {
            return DoorDamageResult::Ignored;
        };
        if !damage.is_finite()
            || damage <= 0.0
            || damage_type == 0
            || door.ignored_damage_sources & u32::from(damage_type) != 0
            || self
                .get_var(world, net_id, component, "_destroyed")
                .is_some_and(|v| v.first() == Some(&1))
        {
            return DoorDamageResult::Ignored;
        }
        let next_hp = {
            let hp = self
                .remaining_health
                .entry(key)
                .or_insert_with(|| max_health);
            *hp = (*hp - damage).max(0.0);
            *hp
        };
        let peer = self.mirrors.get(&key).copied();
        if let Some(peer) = peer {
            self.remaining_health.insert(peer, next_hp);
        }
        if next_hp <= 0.0 {
            self.mark_destroyed(world, key);
            if let Some(peer) = peer {
                self.mark_destroyed(world, peer);
            }
            DoorDamageResult::Destroyed
        } else {
            DoorDamageResult::Damaged { remaining: next_hp }
        }
    }

    fn mark_destroyed(&mut self, world: &mut World, key: (u32, usize)) {
        self.set_var(world, key.0, key.1, "_destroyed", vec![1]);
        if !self.changed.contains(&key.0) {
            self.changed.push(key.0);
        }
        for airlock in &mut self.airlocks {
            if airlock.doors.iter().flatten().any(|&door| door == key) {
                airlock.disabled = true;
            }
        }
    }

    /// Apply `BreakableDoor.ServerRepair` (or `CheckpointDoor.ServerRepair`); destroyed doors
    /// return to their extracted maximum health.
    pub fn repair(&mut self, world: &mut World, net_id: u32, component: usize) -> bool {
        let key = (net_id, component);
        if let Some(sub_doors) = self.checkpoints.get(&key).map(|c| c.sub_doors.clone()) {
            let mut any = false;
            for sub in sub_doors {
                any |= self.repair_leaf(world, (net_id, sub));
            }
            return any;
        }
        self.repair_leaf(world, key)
    }

    fn repair_leaf(&mut self, world: &mut World, key: (u32, usize)) -> bool {
        let (net_id, component) = key;
        let Some(door) = self.doors.get(&key) else {
            return false;
        };
        let Some(max_health) = door.max_health.filter(|_| door.damageable) else {
            return false;
        };
        if !self
            .get_var(world, net_id, component, "_destroyed")
            .is_some_and(|v| v.first() == Some(&1))
        {
            return false;
        }
        self.mark_repaired(world, key, max_health);
        if let Some(&peer) = self.mirrors.get(&key) {
            self.mark_repaired(world, peer, max_health);
        }
        let enabled: Vec<bool> = self
            .airlocks
            .iter()
            .map(|airlock| {
                !airlock.doors.iter().flatten().any(|door| {
                    self.get_var(world, door.0, door.1, "_destroyed")
                        .is_some_and(|v| v.first() == Some(&1))
                })
            })
            .collect();
        let peer = self.mirrors.get(&key).copied();
        for (airlock, enabled) in self.airlocks.iter_mut().zip(enabled) {
            if airlock
                .doors
                .iter()
                .flatten()
                .any(|&door| door == key || Some(door) == peer)
            {
                airlock.disabled = !enabled;
            }
        }
        true
    }

    fn mark_repaired(&mut self, world: &mut World, key: (u32, usize), max_health: f32) {
        self.set_var(world, key.0, key.1, "_destroyed", vec![0]);
        if !self.changed.contains(&key.0) {
            self.changed.push(key.0);
        }
        self.remaining_health.insert(key, max_health);
    }

    /// Damage the root `IDamageableDoor` component on `net_id` (used by physics collider `owner`
    /// hits from firearms, `ParticleDisruptor`, `Jailbird` and explosions).
    pub fn damage_by_net_id(
        &mut self,
        world: &mut World,
        net_id: u32,
        damage: f32,
        damage_type: u8,
    ) -> DoorDamageResult {
        let Some(component) = self.root_door_component(net_id) else {
            return DoorDamageResult::Ignored;
        };
        self.apply_damage(world, net_id, component, damage, damage_type)
    }

    /// `ChargeFireModeModule`: hitting a `BreakableDoor` forces `NetworkTargetState = true`.
    pub fn force_open_breakable(&mut self, world: &mut World, net_id: u32) -> bool {
        let Some(component) = self.root_door_component(net_id) else {
            return false;
        };
        let is_breakable = self
            .templates
            .get(&net_id)
            .and_then(|t| t.behaviours.get(component))
            .is_some_and(|b| {
                self.schema
                    .hierarchy(&b.script)
                    .iter()
                    .any(|c| c.name == "Interactables.Interobjects.BreakableDoor")
            });
        if !is_breakable || self.destroyed(world, (net_id, component)) {
            return false;
        }
        self.set_target_state(world, (net_id, component), true);
        true
    }

    fn root_door_component(&self, net_id: u32) -> Option<usize> {
        self.templates
            .get(&net_id)?
            .behaviours
            .iter()
            .position(|b| b.door.is_some() && !b.path.contains('/'))
    }

    /// `DoorScheduledUnlocker.UnlockLater(time, flagsToUnlock)`.
    pub fn unlock_later(&mut self, key: (u32, usize), time: f32, flags_to_unset: u16) {
        if self.doors.contains_key(&key) {
            let entry = (time.max(0.0), flags_to_unset);
            self.scheduled_unlocks.insert(key, entry);
            if let Some(&peer) = self.mirrors.get(&key) {
                self.scheduled_unlocks.insert(peer, entry);
            }
        }
    }

    /// `Scp2176Projectile.ServerLockdown` for all doors belonging to `room` (`DoorVariant.DoorsByRoom`
    /// probes the 4 `[±1, 1, 0]` / `[0, 1, ±1]` offsets around each root door's position).
    pub fn lockdown_room_2176(
        &mut self,
        world: &mut World,
        room: usize,
        lockdown_duration: f32,
        warhead_in_progress: bool,
        room_at: impl Fn([f32; 3]) -> Option<usize>,
    ) {
        const REGISTER_OFFSETS: [[f32; 3]; 4] = [
            [1.0, 1.0, 0.0],
            [-1.0, 1.0, 0.0],
            [0.0, 1.0, 1.0],
            [0.0, 1.0, -1.0],
        ];
        let mut keys: Vec<(u32, usize)> = self
            .doors
            .iter()
            .filter_map(|(&key, door)| {
                let main = self
                    .templates
                    .get(&key.0)
                    .and_then(|t| t.behaviours.get(key.1))
                    .is_some_and(|b| !b.path.contains('/'));
                if !main || door.ignore_lockdowns {
                    return None;
                }
                let in_room = self.rooms.get(&key.0) == Some(&room)
                    || REGISTER_OFFSETS.iter().any(|off| {
                        room_at(std::array::from_fn(|k| door.position[k] + off[k])) == Some(room)
                    });
                in_room.then_some(key)
            })
            .collect();
        keys.sort_unstable();
        for key in keys {
            let active = self.locks_of(world, key);
            let open = self.target_state(world, key);
            let bypass_2176 = self.doors[&key].bypass_2176;
            if !open && active & (lock::LOCKDOWN_079 | lock::LOCKDOWN_2176 | lock::REGULAR_079) != 0
            {
                self.unlock_later(key, 0.0, lock::LOCKDOWN_2176);
                if !bypass_2176 {
                    self.set_target_state(world, key, true);
                }
                continue;
            }
            // DoorLockUtils.GetMode: CanClose or ScpOverride (i.e. None, Isolation, Regular079, Lockdown079).
            let can_lock_2176 = active == 0
                || (active & FULL_LOCK == 0
                    && (active & SCP_OVERRIDE != 0
                        || (active & CAN_OPEN_ONLY == 0 && active & CAN_CLOSE_ONLY != 0)));
            if can_lock_2176 {
                self.change_lock_of(world, key, lock::LOCKDOWN_2176, true);
                self.unlock_later(key, lockdown_duration, lock::LOCKDOWN_2176);
                if !warhead_in_progress {
                    self.set_target_state(world, key, false);
                }
            }
        }
    }

    /// Links nested child door behaviours on parent `NetworkIdentity` objects to their spawned
    /// child `NetworkIdentity` counterparts so `TargetState`, `ActiveLocks`, `_destroyed` and
    /// `remaining_health` stay synchronized regardless of which `net_id` is targeted.
    pub fn initialize_links(&mut self, owners: &HashMap<(usize, String), u32>) {
        for ((instance, path), net_id) in owners {
            let Some(t) = self.templates.get(net_id) else {
                continue;
            };
            let prefix = format!("{}/", t.object);
            for (i, b) in t.behaviours.iter().enumerate() {
                if b.door.is_none() {
                    continue;
                }
                let Some(suffix) = b.path.strip_prefix(&prefix) else {
                    continue;
                };
                if let Some(&leaf) = owners.get(&(*instance, format!("{path}/{suffix}")))
                    && let Some(lt) = self.templates.get(&leaf)
                    && let Some(leaf_i) = lt
                        .behaviours
                        .iter()
                        .position(|lb| lb.door.is_some() && !lb.path.contains('/'))
                {
                    self.mirrors.insert((*net_id, i), (leaf, leaf_i));
                    self.mirrors.insert((leaf, leaf_i), (*net_id, i));
                }
            }
        }
    }

    /// Connect each controller to its leaf identities and initialize complementary states.
    pub fn initialize_airlocks(
        &mut self,
        world: &mut World,
        owners: &HashMap<(usize, String), u32>,
    ) {
        self.initialize_links(owners);
        for ((instance, path), net_id) in owners {
            let Some(t) = self.templates.get(net_id) else {
                continue;
            };
            for b in &t.behaviours {
                let Some(a) = &b.airlock else { continue };
                let Some((duration, cooldown)) = a.lockdown_duration.zip(a.lockdown_cooldown)
                else {
                    continue;
                };
                let Some(controller_component) = t
                    .behaviours
                    .iter()
                    .position(|candidate| candidate.script == b.script && candidate.path == b.path)
                else {
                    continue;
                };
                let mut pair: [Vec<(u32, usize)>; 2] = Default::default();
                for (side, name) in a.doors.iter().enumerate() {
                    if let Some(&leaf) = owners.get(&(*instance, format!("{path}/{name}")))
                        && let Some(lt) = self.templates.get(&leaf)
                        && let Some(i) = lt
                            .behaviours
                            .iter()
                            .position(|b| b.door.is_some() && !b.path.contains('/'))
                    {
                        pair[side].push((leaf, i));
                    }
                    if let Some(i) = t
                        .behaviours
                        .iter()
                        .position(|b| b.door.is_some() && b.path == format!("{}/{name}", t.object))
                    {
                        pair[side].push((*net_id, i));
                    }
                }
                if pair.iter().all(|side| side.len() == 2) {
                    self.airlocks.push(Airlock {
                        controller: (*net_id, controller_component),
                        doors: pair,
                        duration: duration.abs(),
                        cooldown: cooldown.abs(),
                        timer: 0.0,
                        target_a: false,
                        doors_locked: false,
                        warhead_in_progress: false,
                        disabled: false,
                    });
                }
            }
        }
        // AirlockController.Update starts with A open and B closed.
        for airlock in self.airlocks.clone() {
            for (side, keys) in airlock.doors.iter().enumerate() {
                for &key in keys {
                    self.set_target_state(world, key, side == 0);
                }
            }
        }
    }

    /// Doors with these permissions: net id, collider id, and verification point.
    pub fn interaction_points(&self, permissions: u16) -> Vec<(u32, u8, [f32; 3])> {
        let mut out = Vec::new();
        for (net_id, t) in &self.templates {
            let Some(component) = t
                .behaviours
                .iter()
                .position(|b| b.door.is_some() && !b.path.contains('/'))
            else {
                continue;
            };
            let Some(door) = self.doors.get(&(*net_id, component)) else {
                continue;
            };
            if door.permissions != permissions || door.kind == Kind::NoInteraction {
                continue;
            }
            if let Some(c) = self
                .colliders
                .get(net_id)
                .and_then(|cs| cs.iter().find(|c| c.component == component))
            {
                out.push((*net_id, c.id, c.point));
            }
        }
        out.sort_by_key(|(id, _, _)| *id);
        out
    }

    /// Alarm-button colliders for registered airlock controllers.
    pub fn airlock_interaction_points(&self) -> Vec<(u32, u8, [f32; 3])> {
        self.airlocks
            .iter()
            .filter_map(|a| {
                self.colliders
                    .get(&a.controller.0)?
                    .iter()
                    .find(|c| c.component == a.controller.1)
                    .map(|c| (a.controller.0, c.id, c.point))
            })
            .collect()
    }

    /// The sequence of the checkpoint on an object (`CheckpointDoor.CurSequence`).
    pub fn checkpoint_sequence(&self, net_id: u32) -> Option<u8> {
        self.checkpoints
            .iter()
            .find(|((n, _), _)| *n == net_id)
            .map(|(_, c)| c.sequence)
    }

    /// `TargetState` of every door component of an object.
    pub fn target_states(&self, world: &World, net_id: u32) -> Vec<bool> {
        let mut keys: Vec<(u32, usize)> = self
            .doors
            .keys()
            .copied()
            .filter(|(n, _)| *n == net_id)
            .collect();
        keys.sort();
        keys.into_iter()
            .map(|k| self.target_state(world, k))
            .collect()
    }

    /// Opens or closes every door component of an object (`NetworkTargetState`), e.g. elevator
    /// floor doors moved by their chamber.
    pub fn set_open(&mut self, world: &mut World, net_id: u32, open: bool) {
        let keys: Vec<(u32, usize)> = self
            .doors
            .keys()
            .copied()
            .filter(|(n, _)| *n == net_id)
            .collect();
        for k in keys {
            self.set_target_state(world, k, open);
        }
    }

    /// Every door component, ordered by object and component.
    pub fn ra_doors(&self, world: &World) -> Vec<DoorInfo> {
        let mut keys: Vec<(u32, usize)> = self.doors.keys().copied().collect();
        keys.sort_unstable();
        keys.into_iter()
            .map(|key| {
                let d = &self.doors[&key];
                let main = self
                    .templates
                    .get(&key.0)
                    .and_then(|t| t.behaviours.get(key.1))
                    .is_some_and(|b| !b.path.contains('/'));
                DoorInfo {
                    net_id: key.0,
                    component: key.1,
                    name: self.names.get(&key.0).cloned(),
                    main,
                    open: self.target_state(world, key),
                    locks: self.locks_of(world, key),
                    card_required: d.permissions > 0,
                    position: d.position,
                    forward: d.forward,
                    room: self.rooms.get(&key.0).copied(),
                    damageable: d.damageable && d.max_health.is_some(),
                }
            })
            .collect()
    }

    /// `DoorVariant.NetworkTargetState` of one door component.
    pub fn set_component_open(&mut self, world: &mut World, key: (u32, usize), open: bool) {
        if self.doors.contains_key(&key) {
            self.set_target_state(world, key, open);
        }
    }

    /// `DoorVariant.ServerChangeLock` of one door component.
    pub fn change_component_lock(
        &mut self,
        world: &mut World,
        key: (u32, usize),
        reason: u16,
        state: bool,
    ) {
        if self.doors.contains_key(&key) {
            self.change_lock_of(world, key, reason, state);
        }
    }

    /// `ActiveLocks` of an object's doors, combined.
    pub fn locks(&self, world: &World, net_id: u32) -> u16 {
        self.doors
            .keys()
            .filter(|(n, _)| *n == net_id)
            .map(|k| self.locks_of(world, *k))
            .fold(0, |a, b| a | b)
    }

    /// `Timed173PryableDoor`: after `TimeMark` (25 s) of the round the special lock is lifted,
    /// and with SCP-173 in the round (`SmartOpen`) the door opens. Returns the doors opened.
    pub fn unlock_timed_173(&mut self, world: &mut World, scp173_alive: bool) -> usize {
        let keys: Vec<(u32, usize)> = self
            .templates
            .iter()
            .flat_map(|(n, t)| {
                t.behaviours
                    .iter()
                    .enumerate()
                    .filter(|(_, b)| b.script == "Interactables.Interobjects.Timed173PryableDoor")
                    .map(move |(i, _)| (*n, i))
            })
            .collect();
        let mut opened = 0;
        for (net_id, component) in keys {
            let locks = self.locks_of(world, (net_id, component));
            self.set_var(
                world,
                net_id,
                component,
                "ActiveLocks",
                (locks & !lock::SPECIAL_DOOR_FEATURE).to_le_bytes().to_vec(),
            );
            if scp173_alive {
                self.set_target_state(world, (net_id, component), true);
                opened += 1;
            }
        }
        opened
    }

    /// `DoorVariant.ServerChangeLock` on every door component of an object.
    pub fn change_lock(&mut self, world: &mut World, net_id: u32, reason: u16, state: bool) {
        let keys: Vec<(u32, usize)> = self
            .doors
            .keys()
            .copied()
            .filter(|(n, _)| *n == net_id)
            .collect();
        for key in keys {
            self.change_lock_of(world, key, reason, state);
        }
    }

    fn change_lock_of(&mut self, world: &mut World, key: (u32, usize), reason: u16, state: bool) {
        self.change_lock_single(world, key, reason, state);
        if let Some(&peer) = self.mirrors.get(&key) {
            self.change_lock_single(world, peer, reason, state);
        }
    }

    fn change_lock_single(
        &mut self,
        world: &mut World,
        key: (u32, usize),
        reason: u16,
        state: bool,
    ) {
        let locks = self.locks_of(world, key);
        let new = if state {
            locks | reason
        } else {
            locks & !reason
        };
        if new != locks {
            self.set_var(
                world,
                key.0,
                key.1,
                "ActiveLocks",
                new.to_le_bytes().to_vec(),
            );
        }
    }

    /// `DoorEventOpenerExtension.TriggerAction`: every door with the extension reacts, unless
    /// a special feature locks it. `zone_of` is `Vector3.GetZone`.
    pub fn trigger_event(
        &mut self,
        world: &mut World,
        event: OpenerEvent,
        zone_of: impl Fn([f32; 3]) -> i32,
    ) {
        let mut keys: Vec<(u32, usize)> = self
            .doors
            .iter()
            .filter(|(_, d)| d.event_opener)
            .map(|(k, _)| *k)
            .collect();
        keys.sort();
        for key in keys {
            if self.locks_of(world, key) & lock::SPECIAL_DOOR_FEATURE != 0 {
                continue;
            }
            let Some(door) = self.doors.get(&key) else {
                continue;
            };
            if zone_of(door.position) != crate::zones::zone::LIGHT_CONTAINMENT {
                continue;
            }
            let checkpoint = door.kind == Kind::Checkpoint;
            match event {
                OpenerEvent::DeconEvac => {
                    self.set_target_state(world, key, true);
                    if checkpoint {
                        self.change_lock_of(world, key, lock::DECONT_EVACUATE, true);
                    }
                }
                OpenerEvent::DeconFinish => {
                    self.set_target_state(world, key, false);
                    self.change_lock_of(world, key, lock::DECONT_EVACUATE, false);
                    self.change_lock_of(world, key, lock::DECONT_LOCKDOWN, true);
                }
                OpenerEvent::DeconReset => {
                    self.change_lock_of(world, key, lock::DECONT_EVACUATE, false);
                    self.change_lock_of(world, key, lock::DECONT_LOCKDOWN, false);
                }
            }
        }
    }

    /// Door objects whose state changed since the last call, and whether they are open now.
    pub fn take_changed(&mut self, world: &World) -> Vec<(u32, bool)> {
        let changed = std::mem::take(&mut self.changed);
        changed
            .into_iter()
            .map(|n| {
                let destroyed = self
                    .doors
                    .keys()
                    .filter(|(net_id, _)| *net_id == n)
                    .any(|&key| self.destroyed(world, key));
                (
                    n,
                    destroyed || self.target_states(world, n).into_iter().any(|o| o),
                )
            })
            .collect()
    }

    /// Every door object and whether it is open (any of its door components).
    pub fn open_states(&self, world: &World) -> Vec<(u32, bool)> {
        let mut states: HashMap<u32, bool> = HashMap::new();
        for &key in self.doors.keys() {
            let open = self.destroyed(world, key) || self.target_state(world, key);
            *states.entry(key.0).or_default() |= open;
        }
        states.into_iter().collect()
    }

    pub(crate) fn fog_portals(&self) -> impl Iterator<Item = ((u32, usize), [f32; 3])> + '_ {
        self.doors.iter().filter_map(|(&key, door)| {
            // A nested network identity and its parent can both carry the same leaf.
            let duplicate = self
                .mirrors
                .get(&key)
                .is_some_and(|_| self.templates[&key.0].behaviours[key.1].path.contains('/'));
            (!duplicate).then_some((key, door.portal_position))
        })
    }

    pub(crate) fn fog_portal_open(&self, world: &World, key: (u32, usize)) -> bool {
        if let Some(checkpoint) = self.checkpoints.get(&key) {
            return checkpoint
                .sub_doors
                .iter()
                .any(|&index| self.fog_portal_open(world, (key.0, index)));
        }
        // BasicDoor reads the animated panel's displacement during transitions. The
        // simulation currently has target and destroyed states, including settled doors.
        self.destroyed(world, key) || self.target_state(world, key)
    }

    /// Damageable door components and positions for firearm/explosion collision routing.
    pub fn damageable_components(&self) -> Vec<(u32, usize, [f32; 3])> {
        self.doors
            .iter()
            .filter_map(|(&(net_id, component), door)| {
                (door.damageable && door.max_health.is_some()).then_some((
                    net_id,
                    component,
                    door.position,
                ))
            })
            .collect()
    }

    pub fn len(&self) -> usize {
        self.doors.len()
    }

    pub fn is_empty(&self) -> bool {
        self.doors.is_empty()
    }

    /// Timers (`Update`): scheduled unlocks, animation and denial cooldowns.
    pub fn update(&mut self, world: &mut World, dt: f32) {
        if !self.scheduled_unlocks.is_empty() {
            let mut due = Vec::new();
            self.scheduled_unlocks.retain(|&key, (remaining, flags)| {
                *remaining -= dt;
                if *remaining <= 0.0 {
                    due.push((key, *flags));
                    false
                } else {
                    true
                }
            });
            due.sort_by_key(|(key, _)| *key);
            for (key, flags) in due {
                self.change_lock_of(world, key, flags, false);
            }
        }
        for d in self.doors.values_mut() {
            d.anim_cooldown = (d.anim_cooldown - dt).max(0.0);
            d.denied_cooldown = (d.denied_cooldown - dt).max(0.0);
            if let Some(t) = &mut d.open_for {
                *t += dt;
            }
        }
        let keys: Vec<(u32, usize)> = self.checkpoints.keys().copied().collect();
        for key in keys {
            self.update_checkpoint(world, key, dt);
        }
        for index in 0..self.airlocks.len() {
            let keys_to_unlock = {
                let airlock = &mut self.airlocks[index];
                if airlock.timer > -airlock.cooldown {
                    airlock.timer -= dt;
                    if airlock.doors_locked && airlock.timer <= 0.0 {
                        airlock.doors_locked = false;
                        Some((airlock.doors.clone(), airlock.target_a))
                    } else {
                        None
                    }
                } else {
                    None
                }
            };
            if let Some((doors, target_a)) = keys_to_unlock {
                for (side, keys) in doors.iter().enumerate() {
                    for key in keys.iter().copied() {
                        self.change_lock_of(world, key, lock::SPECIAL_DOOR_FEATURE, false);
                        self.set_target_state(
                            world,
                            key,
                            if side == 0 { target_a } else { !target_a },
                        );
                    }
                }
            }
        }
    }

    fn target_state(&self, world: &World, (net_id, component): (u32, usize)) -> bool {
        self.get_var(world, net_id, component, "TargetState")
            .is_some_and(|b| b[0] != 0)
    }

    fn locks_of(&self, world: &World, (net_id, component): (u32, usize)) -> u16 {
        self.get_var(world, net_id, component, "ActiveLocks")
            .map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
    }

    /// `NetworkTargetState = value`; the animation then blocks interaction for its cooldown
    /// (`TryApplyNewStateAnimation`).
    fn set_target_state(&mut self, world: &mut World, key: (u32, usize), value: bool) {
        self.set_target_state_single(world, key, value);
        if let Some(&peer) = self.mirrors.get(&key) {
            self.set_target_state_single(world, peer, value);
        }
    }

    fn set_target_state_single(
        &mut self,
        world: &mut World,
        (net_id, component): (u32, usize),
        value: bool,
    ) {
        if self.target_state(world, (net_id, component)) == value {
            return;
        }
        self.set_var(world, net_id, component, "TargetState", vec![value as u8]);
        if !self.changed.contains(&net_id) {
            self.changed.push(net_id);
        }
        if let Some(d) = self.doors.get_mut(&(net_id, component)) {
            d.anim_cooldown = d.cooldown;
            d.open_for = value.then_some(0.0);
        }
    }

    /// `CheckpointSequenceController.UpdateSequence`.
    fn update_checkpoint(&mut self, world: &mut World, key: (u32, usize), dt: f32) {
        let (net_id, parent) = key;
        let c = &self.checkpoints[&key];
        let doors: Vec<(u32, usize)> = c
            .sub_doors
            .iter()
            .map(|&s| (net_id, s))
            .chain([key])
            .collect();
        let any_open = doors.iter().any(|d| self.target_state(world, *d));
        let any_closed = doors.iter().any(|d| !self.target_state(world, *d));
        let locks = doors.iter().fold(0, |l, d| l | self.locks_of(world, *d));
        let can_close = lock_allows(locks, true);
        // IsConsideredOpen: the animation has had its cooldown's worth of time to open.
        let subs_open = c.sub_doors.iter().all(|&s| {
            self.doors
                .get(&(net_id, s))
                .is_some_and(|d| d.open_for.is_some_and(|t| t >= d.cooldown))
        });
        let (sequence, mut remaining) = (c.sequence, c.remaining);
        let mut set_all = None;
        let next = if sequence == IDLE {
            if any_open {
                set_all = Some(true);
                GRANTED
            } else {
                IDLE
            }
        } else if any_closed {
            set_all = Some(false);
            IDLE
        } else {
            match sequence {
                GRANTED if subs_open => {
                    remaining = c.open_loop_time;
                    OPEN_LOOP
                }
                GRANTED => GRANTED,
                OPEN_LOOP => {
                    remaining -= dt;
                    if remaining > 0.0 || !can_close {
                        OPEN_LOOP
                    } else {
                        remaining = c.warning_time;
                        CLOSING_WARNING
                    }
                }
                _ if !can_close => OPEN_LOOP,
                _ => {
                    remaining -= dt;
                    if remaining > 0.0 {
                        CLOSING_WARNING
                    } else {
                        set_all = Some(false);
                        IDLE
                    }
                }
            }
        };
        if let Some(state) = set_all {
            for d in &doors {
                self.set_target_state(world, *d, state);
            }
        }
        let c = self.checkpoints.get_mut(&key).unwrap();
        c.remaining = remaining;
        if c.sequence != next {
            c.sequence = next;
            self.set_var(world, net_id, parent, "_curSequence", vec![next]);
        }
    }

    fn get_var(&self, world: &World, net_id: u32, component: usize, name: &str) -> Option<Vec<u8>> {
        let t = self.templates.get(&net_id)?;
        let i = t.behaviours[component].sync_var_index(name)?;
        Some(
            world.get(net_id)?.components[component]
                .state()
                .sync_vars
                .get(i)
                .to_vec(),
        )
    }

    fn destroyed(&self, world: &World, (net_id, component): (u32, usize)) -> bool {
        self.get_var(world, net_id, component, "_destroyed")
            .is_some_and(|bytes| bytes.first() == Some(&1))
    }

    fn set_var(
        &self,
        world: &mut World,
        net_id: u32,
        component: usize,
        name: &str,
        value: Vec<u8>,
    ) {
        let Some(t) = self.templates.get(&net_id) else {
            return;
        };
        let Some(i) = t.behaviours[component].sync_var_index(name) else {
            return;
        };
        if let Some(o) = world.get_mut(net_id) {
            o.components[component].state_mut().sync_vars.set(i, value);
        }
    }

    fn rpc(
        &self,
        world: &World,
        server: &mut MirrorServer,
        (net_id, component): (u32, usize),
        signature: &str,
        payload: Vec<u8>,
        now: f64,
    ) {
        let call = RemoteCall {
            net_id,
            component_index: component as u8,
            function_hash: function_hash(signature),
            payload,
        };
        world.send_rpc(server, call, true, RELIABLE, now);
    }

    /// `CmdServerInteract(target, colliderId)` from a player.
    pub fn interact(
        &mut self,
        world: &mut World,
        server: &mut MirrorServer,
        payload: &[u8],
        player: Interactor,
        now: f64,
    ) -> Interaction {
        let Interactor {
            position,
            alive,
            permissions,
            bypass,
        } = player;
        let mut r = NetworkReader::new(payload);
        let (Ok(net_id), Ok(collider_id)) = (r.read_u32(), r.read_u8()) else {
            return Interaction::Ignored;
        };
        if !alive {
            return Interaction::Ignored;
        }
        // The IServerInteractable on the identity's own GameObject.
        let Some(t) = self.templates.get(&net_id) else {
            return Interaction::Ignored;
        };
        let airlock_controller = t.behaviours.iter().position(|b| {
            b.script == "Interactables.Interobjects.AirlockController" && !b.path.contains('/')
        });
        if let Some(component) = airlock_controller {
            let Some(c) = self.colliders.get(&net_id).and_then(|cs| {
                cs.iter()
                    .find(|c| c.component == component && c.id == collider_id)
            }) else {
                return Interaction::Ignored;
            };
            let distance = (0..3)
                .map(|k| (position[k] - c.point[k]).powi(2))
                .sum::<f32>()
                .sqrt();
            if distance > MAX_DISTANCE {
                return Interaction::Ignored;
            }
            return self.trigger_airlock_lockdown(world, server, net_id, now);
        }
        let Some(component) = t
            .behaviours
            .iter()
            .position(|b| b.door.is_some() && !b.path.contains('/'))
        else {
            return Interaction::Ignored;
        };
        // InteractableCollider.TryGetCollider + StandardDistanceVerification.
        let Some(c) = self.colliders.get(&net_id).and_then(|cs| {
            cs.iter()
                .find(|c| c.component == component && c.id == collider_id)
        }) else {
            return Interaction::Ignored;
        };
        let distance = (0..3)
            .map(|k| (position[k] - c.point[k]).powi(2))
            .sum::<f32>()
            .sqrt();
        if distance > MAX_DISTANCE {
            return Interaction::Ignored;
        }
        self.server_interact(world, server, (net_id, component), permissions, bypass, now)
    }

    pub fn trigger_airlock_lockdown(
        &mut self,
        world: &mut World,
        server: &mut MirrorServer,
        controller_net_id: u32,
        now: f64,
    ) -> Interaction {
        let Some(index) = self
            .airlocks
            .iter()
            .position(|a| a.controller.0 == controller_net_id)
        else {
            return Interaction::Ignored;
        };
        let controller = self.airlocks[index].controller;
        let airlock = &self.airlocks[index];
        if airlock.disabled || airlock.timer > -airlock.cooldown {
            return Interaction::Ignored;
        }
        let doors = airlock.doors.clone();
        let duration = airlock.duration;
        self.airlocks[index].timer = duration;
        self.airlocks[index].doors_locked = true;
        for key in doors.iter().flatten().copied() {
            self.change_lock_of(world, key, lock::SPECIAL_DOOR_FEATURE, true);
            self.set_target_state(world, key, false);
        }
        self.rpc(world, server, controller, AIRLOCK_ALARM, Vec::new(), now);
        Interaction::AirlockAlarm(controller.0)
    }

    /// `DoorVariant.ServerInteract`.
    #[allow(clippy::too_many_arguments)]
    fn server_interact(
        &mut self,
        world: &mut World,
        server: &mut MirrorServer,
        (net_id, component): (u32, usize),
        held: u16,
        bypass: bool,
        now: f64,
    ) -> Interaction {
        let locks = self
            .get_var(world, net_id, component, "ActiveLocks")
            .map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
        let open = self
            .get_var(world, net_id, component, "TargetState")
            .is_some_and(|b| b[0] != 0);
        let destroyed = self
            .get_var(world, net_id, component, "_destroyed")
            .is_some_and(|b| b[0] != 0);
        let door = &self.doors[&(net_id, component)];
        let kind = door.kind;
        // RequiredPermissions.CheckPermissions with the held keycard.
        let can_open = check_permissions(door.permissions, door.require_all, held);
        let (beep, anims) = if kind == Kind::Checkpoint {
            (CHECKPOINT_BEEP, CHECKPOINT_DENIED_ANIMS)
        } else {
            (BEEP, DENIED_ANIMS)
        };

        if locks > 0 && !bypass && !lock_allows(locks, open) {
            let door = self.doors.get_mut(&(net_id, component)).unwrap();
            if door.denied_cooldown <= 0.0 {
                door.denied_cooldown = DENIED_COOLDOWN;
                // LockBypassDenied: the beep (dummy doors stay silent).
                if kind != Kind::NoInteraction {
                    self.rpc(world, server, (net_id, component), beep, Vec::new(), now);
                }
            }
            return Interaction::Locked(net_id);
        }
        // AllowInteracting.
        let free = |s: usize| {
            self.doors
                .get(&(net_id, s))
                .is_some_and(|d| d.anim_cooldown <= 0.0)
        };
        let allowed = match kind {
            Kind::Basic => free(component) && !destroyed,
            // CheckpointDoor.AllowInteracting: idle, and every sub door free to move.
            Kind::Checkpoint => {
                !destroyed
                    && self
                        .checkpoints
                        .get(&(net_id, component))
                        .is_some_and(|c| c.sequence == IDLE && c.sub_doors.iter().all(|s| free(*s)))
            }
            Kind::NoInteraction => false,
        };
        if !allowed {
            return Interaction::Ignored;
        }
        if can_open {
            if let Some((index, pair)) = self
                .airlocks
                .iter()
                .enumerate()
                .find(|(_, airlock)| {
                    airlock
                        .doors
                        .iter()
                        .flatten()
                        .any(|k| *k == (net_id, component))
                })
                .map(|(i, airlock)| (i, airlock.doors.clone()))
            {
                // The controller reacts to either leaf's action and toggles both. Validate
                // both before changing either, including animation cooldowns and locks.
                if pair.iter().flatten().any(|key| {
                    self.doors[key].anim_cooldown > 0.0 || self.locks_of(world, *key) != 0
                }) {
                    return Interaction::Ignored;
                }
                let a_open = self.target_state(world, pair[0][0]);
                let next_a = !a_open;
                for (side, keys) in pair.iter().enumerate() {
                    for &key in keys {
                        self.set_target_state(world, key, if side == 0 { next_a } else { !next_a });
                    }
                }
                self.airlocks[index].target_a = next_a;
                return if open {
                    Interaction::Closed(net_id)
                } else {
                    Interaction::Opened(net_id)
                };
            }
            self.set_target_state(world, (net_id, component), !open);
            return if open {
                Interaction::Closed(net_id)
            } else {
                Interaction::Opened(net_id)
            };
        }
        let door = self.doors.get_mut(&(net_id, component)).unwrap();
        if door.denied_cooldown <= 0.0 {
            door.denied_cooldown = DENIED_COOLDOWN;
            // PermissionsDenied: the beep, then the buttons show the player's permissions.
            self.rpc(world, server, (net_id, component), beep, Vec::new(), now);
            let mut w = NetworkWriter::new();
            w.write_u16(held);
            self.rpc(
                world,
                server,
                (net_id, component),
                anims,
                w.into_bytes(),
                now,
            );
        }
        Interaction::Denied(net_id)
    }
}

/// `DoorPermissionsPolicy.CheckPermissions(flags)`.
pub(crate) fn check_permissions(required: u16, require_all: bool, held: u16) -> bool {
    let ok = if require_all {
        held & required == required
    } else {
        held & required != 0
    };
    ok || required == 0
}

/// `TryResolveLock` without bypass mode or plugins: what the lock mode still allows.
fn lock_allows(locks: u16, open: bool) -> bool {
    let (can_open, can_close) = if locks & FULL_LOCK != 0 || locks & SCP_OVERRIDE != 0 {
        (false, false)
    } else if locks & CAN_OPEN_ONLY != 0 {
        (true, false)
    } else if locks & CAN_CLOSE_ONLY != 0 {
        (false, true)
    } else {
        (true, true)
    };
    (can_close && open) || (can_open && !open)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lock_modes() {
        assert!(lock_allows(0, false));
        assert!(!lock_allows(lock::SPECIAL_DOOR_FEATURE, false));
        assert!(lock_allows(lock::WARHEAD, false) && !lock_allows(lock::WARHEAD, true));
        assert!(!lock_allows(lock::ISOLATION, false) && lock_allows(lock::ISOLATION, true));
        assert!(!lock_allows(lock::REGULAR_079, false));
        // Decontamination: evacuation keeps doors open, the lockdown keeps them shut.
        assert!(lock_allows(lock::DECONT_EVACUATE, false));
        assert!(!lock_allows(lock::DECONT_EVACUATE, true));
        assert!(!lock_allows(lock::DECONT_LOCKDOWN, false));
    }
}
