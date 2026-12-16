//! Public, safe SLForge API for statically linked Rust plugins.
//!
//! The host owns [Plugins] and creates a short-lived [Game] at an exclusive
//! owner-thread boundary. Before handlers operate on staged values only.
//! After handlers run at the next explicit [Plugins::drain], never recursively
//! inside the simulation. All live objects resolve against the real Session;
//! this module owns no duplicate game, item or effect registry.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::marker::PhantomData;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{Arc, Weak};

use sl_net::{MirrorServer, world::World};
use sl_plugin_api::{self as raw, Cancellable, EventBus, SubscriptionGroup};

use crate::admin_toys::{PhysicsColliderHandle, PluginPrimitive};
use crate::custom_items::{RegisterError, is_valid_custom_item_id};
use crate::doors::Doors;
use crate::environment::{ZoneBounds, ZoneHandle};
use crate::inventory::item;
use crate::players::Players;
use crate::roles;
use crate::session::Session;

pub use sl_plugin_api::{
    FirearmAdsChanged, ResurrectionPlayer, Scp049ResurrectionCompleted, Scp914ItemOutcome,
    Scp914ItemOutput, Scp914ItemSetting, Scp914ItemSource, WaitingForPlayersEntered,
};

pub use sl_plugin_api::damage_patch::{
    DamageArguments, DamagePatch, DamagePatchError, DamagePrefix,
};
pub use sl_plugin_api::medkit_activation::{MedkitActivation, MedkitDecision, MedkitPolicyError};
pub use sl_plugin_api::medkit_start_admission::{
    MedkitStartAdmission, MedkitStartDecision, MedkitStartPolicyError,
};

mod door_animation;
pub use door_animation::DoorAnimationSnapshot;
mod elevators;
pub use elevators::ElevatorGroup;
mod physics;
pub use physics::RaycastHit;
mod private_point_light;
pub use private_point_light::{PointLightSpec, PrivatePointLight};
#[cfg(test)]
mod departure_tests;
#[cfg(test)]
mod lobby_state_tests;
#[cfg(test)]
mod lobby_tests;
mod scp_abilities;
pub use scp_abilities::{
    Scp079AuxPower, Scp096AbilityPhase, Scp096RagePhase, Scp096RagePhaseChanged, Scp096State,
    Scp106Vigor,
};

pub type Result<T = ()> = std::result::Result<T, Error>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    #[error("invalid argument")]
    Invalid,
    #[error("object or player is no longer current")]
    Stale,
    #[error("operation was refused by the game or cancelled")]
    Rejected,
    #[error("the requested resource is not available")]
    Unavailable,
    #[error("already registered")]
    Conflict,
    #[error("owner queue is full")]
    QueueFull,
    #[error("plugin callback panicked")]
    Panicked,
}

impl From<RegisterError> for Error {
    fn from(error: RegisterError) -> Self {
        match error {
            RegisterError::Invalid => Self::Invalid,
            RegisterError::Conflict => Self::Conflict,
        }
    }
}

fn accepted(ok: bool) -> Result {
    ok.then_some(()).ok_or(Error::Rejected)
}

#[inline]
fn guarded<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(result) => result,
        Err(_) => Err(Error::Panicked),
    }
}

/// One object a plugin spawned through this SDK, destroyed when its plugin unloads.
/// Colliders and zones carry the session scene stamp: their id spaces reset with a
/// new session, so an entry from an older scene must never destroy a same-id object
/// in the current one. (Toy/private net ids are monotonic for the process `World`.)
enum TrackedObject {
    PhysicsCollider {
        scene: u64,
        handle: PhysicsColliderHandle,
    },
    Zone {
        scene: u64,
        handle: ZoneHandle,
    },
    PrimitiveToy(u32),
    PrivateVisual {
        net: u32,
        recipient: sl_net::ConnectionId,
    },
    PrivatePointLight {
        scene: u64,
        net: u32,
        recipient: Player,
    },
}

struct ActiveScope {
    group: SubscriptionGroup,
    spawned: Rc<RefCell<Vec<TrackedObject>>>,
}

/// Short-lived exclusive access, deliberately neither Send nor Sync.
pub struct Game<'a> {
    session: &'a mut Session,
    players: &'a Players,
    world: &'a mut World,
    server: &'a mut MirrorServer,
    now: f64,
    doors: Option<&'a mut Doors>,
    /// Set by `Plugins` around callbacks, never attached to an unscoped host call.
    active_scope: Option<ActiveScope>,
    owner: PhantomData<Rc<()>>,
}

impl<'a> Game<'a> {
    pub fn new(
        session: &'a mut Session,
        players: &'a Players,
        world: &'a mut World,
        server: &'a mut MirrorServer,
        now: f64,
    ) -> Self {
        Self {
            session,
            players,
            world,
            server,
            now,
            doors: None,
            active_scope: None,
            owner: PhantomData,
        }
    }

    fn track(&self, object: TrackedObject) {
        if let Some(scope) = &self.active_scope {
            scope.spawned.borrow_mut().push(object);
        }
    }

    pub fn with_doors(mut self, doors: &'a mut Doors) -> Self {
        self.doors = Some(doors);
        self
    }

    /// Stable hub order, excluding the dedicated host. No intermediate list.
    pub fn players(&self) -> impl Iterator<Item = Player> + '_ {
        self.session.player_order().iter().filter_map(|&conn| {
            let h = self.players.get(conn)?;
            let incarnation = self.session.plugin_player_incarnation(conn);
            (incarnation != 0).then_some(Player {
                conn,
                net: h.net_id,
                id: h.player_id,
                incarnation,
            })
        })
    }

    pub fn player(&self, id: i32) -> Option<Player> {
        self.players().find(|p| p.id == id)
    }

    /// Do not silently select one of several players with the same name.
    pub fn player_named(&self, name: &str) -> Option<Player> {
        let mut matches = self.players().filter(|p| {
            self.session
                .nickname(p.conn)
                .is_some_and(|s| s.eq_ignore_ascii_case(name))
        });
        let first = matches.next()?;
        matches.next().is_none().then_some(first)
    }

    pub fn broadcast(&mut self, message: &str, seconds: u16) -> Result {
        accepted(self.session.plugin_broadcast(
            message,
            seconds,
            0,
            self.players,
            self.world,
            self.server,
            self.now,
        ))
    }

    pub fn round(&self) -> Round {
        Round {
            started: self.session.round_started(),
            locked: self.session.round_locked(),
            ending: self.session.round_summary_active(),
        }
    }

    /// Read the owner-side lobby phase and lock at this instant. The countdown
    /// is the value last set by the round state machine, not a wall-clock
    /// estimate or an acknowledgement from any client.
    pub fn lobby_state(&self) -> LobbyState {
        let round = &self.session.round;
        let phase = if round.started() {
            LobbyPhase::Started
        } else {
            match round.timer() {
                -2 => LobbyPhase::Waiting,
                -1 => LobbyPhase::StartPending,
                timer => u16::try_from(timer).map_or(LobbyPhase::Unavailable, |seconds| {
                    LobbyPhase::Countdown { seconds }
                }),
            }
        };
        LobbyState {
            phase,
            locked: round.lobby_lock,
        }
    }

    /// Resolve any vanilla item from the active schema, not a copied item list.
    pub fn item_type(&self, name: &str) -> Option<ItemType> {
        let value = self.session.schema.enum_value("ItemType", name)?;
        i32::try_from(value).ok().filter(|v| *v >= 0).map(ItemType)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Round {
    pub started: bool,
    pub locked: bool,
    pub ending: bool,
}

/// A snapshot of the lobby, independent of the in-round summary lock.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LobbyState {
    pub phase: LobbyPhase,
    /// Current lobby lock; the last committed countdown may not have reset yet.
    pub locked: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum LobbyPhase {
    /// Countdown is idle, whether locked or awaiting enough ready players.
    Waiting,
    /// Last value committed by the owner, including zero.
    Countdown { seconds: u16 },
    /// Starting was requested; the round has not started yet.
    StartPending,
    /// The owner has set the round-started flag.
    Started,
    /// The owner reported an unrecognized timer value.
    Unavailable,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Role {
    kind: i8,
    is_scp: bool,
}

impl Role {
    pub const SCIENTIST: Self = Self {
        kind: roles::role::SCIENTIST,
        is_scp: false,
    };

    pub fn type_id(self) -> RoleTypeId {
        RoleTypeId::from_id(self.kind)
    }

    pub fn is_scp(self) -> bool {
        self.is_scp
    }

    pub fn name(self) -> &'static str {
        roles::role_name(self.kind)
    }
}

/// Vanilla role identifier; runtime availability is checked by Session.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RoleTypeId(i8);

impl RoleTypeId {
    pub const CLASS_D: Self = Self(roles::role::CLASS_D);
    pub const SCIENTIST: Self = Self(roles::role::SCIENTIST);
    pub const SPECTATOR: Self = Self(roles::role::SPECTATOR);

    pub const fn from_id(id: i8) -> Self {
        Self(id)
    }

    pub const fn id(self) -> i8 {
        self.0
    }
}

/// Named PB1 spawn behaviors on the existing single-byte protocol.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RoleSpawnFlags(u8);

impl RoleSpawnFlags {
    pub const NONE: Self = Self(roles::spawn_flags::NONE);
    pub const ASSIGN_INVENTORY: Self = Self(roles::spawn_flags::ASSIGN_INVENTORY);
    pub const USE_SPAWNPOINT: Self = Self(roles::spawn_flags::USE_SPAWNPOINT);
    pub const SHOW_INTRO_SCREEN: Self = Self(roles::spawn_flags::SHOW_INTRO_SCREEN);
    pub const ALL: Self = Self(roles::spawn_flags::ALL);
}

impl std::ops::BitOr for RoleSpawnFlags {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

/// An opaque, process-local key for one tracked player life, not an account or
/// connection identity. Role and identity transitions can replace this key.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct PlayerIncarnation(u64);

/// A player is bound to the exact life in which the handle was obtained.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Player {
    conn: i32,
    net: u32,
    id: i32,
    incarnation: u64,
}

impl Player {
    pub fn id(self) -> i32 {
        self.id
    }

    /// Key for state owned by this particular life, even after this handle goes stale.
    pub fn incarnation_key(self) -> PlayerIncarnation {
        PlayerIncarnation(self.incarnation)
    }

    pub fn is_current(self, game: &Game<'_>) -> bool {
        self.incarnation != 0
            && game.session.plugin_player_incarnation(self.conn) == self.incarnation
            && game
                .players
                .get(self.conn)
                .is_some_and(|h| h.net_id == self.net && h.player_id == self.id)
    }

    fn check(self, game: &Game<'_>) -> Result {
        self.is_current(game).then_some(()).ok_or(Error::Stale)
    }

    pub fn is_alive(self, game: &Game<'_>) -> bool {
        self.is_current(game) && game.session.role(self.conn).is_some_and(|r| r.is_alive())
    }

    pub fn role(self, game: &Game<'_>) -> Result<Role> {
        self.check(game)?;
        game.session
            .role(self.conn)
            .map(|p| Role {
                kind: p.role,
                is_scp: game.session.team_of(self.conn) == i32::from(roles::team::SCPS),
            })
            .ok_or(Error::Unavailable)
    }

    /// Request a role through the native lifecycle used by the managed SDK.
    /// Returns success only if the requested role was committed. A native role
    /// policy may refuse or replace it. Reacquire the player after any committed
    /// transition: the old life-scoped handle is stale.
    pub fn set_role(self, game: &mut Game<'_>, role: RoleTypeId, flags: RoleSpawnFlags) -> Result {
        self.check(game)?;
        accepted(game.session.plugin_set_role(
            self.conn,
            role.id(),
            flags.0,
            game.players,
            game.world,
            game.server,
            game.now,
        ))
    }

    pub fn health(self, game: &Game<'_>) -> Result<f32> {
        self.check(game)?;
        game.session
            .health
            .get(&self.conn)
            .map(|h| h.health)
            .ok_or(Error::Unavailable)
    }

    pub fn set_health(self, game: &mut Game<'_>, value: f32) -> Result {
        self.check(game)?;
        if !value.is_finite() || value < 0.0 {
            return Err(Error::Invalid);
        }
        accepted(
            game.session
                .set_health(self.conn, value, game.players, game.server, game.now),
        )
    }

    pub fn heal(self, game: &mut Game<'_>, amount: f32) -> Result {
        if !amount.is_finite() || amount < 0.0 {
            return Err(Error::Invalid);
        }
        let hp = self.health(game)?;
        if hp <= 0.0 {
            return Err(Error::Rejected);
        }
        if amount > 0.0
            && game
                .session
                .max_health(self.conn)
                .is_some_and(|max| hp < max)
        {
            self.set_health(game, hp + amount)?;
        }
        Ok(())
    }

    /// Run normal damage, including protection and cancellation. The return
    /// value reports death, not a promise that damage bypassed any protection.
    pub fn damage(self, game: &mut Game<'_>, amount: f32) -> Result<bool> {
        self.check(game)?;
        if !(0.0..=raw::MAX_PLUGIN_DAMAGE).contains(&amount) {
            return Err(Error::Invalid);
        }
        game.session
            .plugin_damage(
                self.conn,
                amount,
                None,
                crate::damage::translation::UNKNOWN,
                game.players,
                game.world,
                game.server,
                game.now,
            )
            .ok_or(Error::Unavailable)
    }

    pub fn broadcast(self, game: &mut Game<'_>, message: &str, seconds: u16) -> Result {
        self.check(game)?;
        accepted(game.session.plugin_target_broadcast(
            self.conn,
            message,
            seconds,
            0,
            game.players,
            game.world,
            game.server,
            game.now,
        ))
    }

    pub fn teleport(self, game: &mut Game<'_>, position: [f32; 3]) -> Result {
        self.check(game)?;
        accepted(
            game.session
                .teleport(self.conn, position, game.server, game.now),
        )
    }

    /// Query the player's current room by authoritative position, using the
    /// same native lookup as the managed SDK. A current player outside all
    /// resolvable rooms returns `Ok(None)`; a retired life returns `Error::Stale`.
    pub fn current_room(self, game: &Game<'_>) -> Result<Option<Room>> {
        self.check(game)?;
        let scene = game.session.world_id();
        Ok(game
            .session
            .current_room(self.conn)
            .filter(|&index| index < game.session.room_count())
            .map(|index| Room { scene, index }))
    }

    pub fn inventory(self) -> Inventory {
        Inventory(self)
    }

    pub fn effects(self) -> Effects {
        Effects(self)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ItemType(i32);

impl ItemType {
    pub const MEDKIT: Self = Self(item::MEDKIT);
    pub const FLASHLIGHT: Self = Self(item::FLASHLIGHT);
    pub const RADIO: Self = Self(item::RADIO);

    pub fn name<'a>(self, game: &'a Game<'_>) -> Option<&'a str> {
        game.session.schema.enum_name("ItemType", i64::from(self.0))
    }
}

/// Vanilla items are observations, not durable handles to reusable serials.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Item {
    pub kind: ItemType,
    pub equipped: bool,
    pub firearm: Option<Firearm>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Firearm {
    pub magazine: i32,
    pub chambered: i32,
    pub busy: bool,
}

pub struct Inventory(Player);

impl Inventory {
    fn snapshot(&self, game: &Game<'_>, serial: u16, kind: ItemType) -> Item {
        let firearm = game
            .session
            .inventories()
            .and_then(|i| i.firearms.get(serial))
            .map(|gun| Firearm {
                magazine: gun.magazine_ammo(),
                chambered: gun.chambered(),
                busy: gun.busy(),
            });
        Item {
            kind,
            equipped: game.session.inventory_current(self.0.conn) == serial,
            firearm,
        }
    }

    pub fn items(&self, game: &Game<'_>) -> Result<Vec<Item>> {
        self.0.check(game)?;
        Ok(game
            .session
            .inventory_items(self.0.conn)
            .into_iter()
            .map(|(serial, kind)| self.snapshot(game, serial, ItemType(kind)))
            .collect())
    }

    /// Captures item snapshots with their current owner-scoped serial numbers.
    /// Serials can be reused; refresh before acting in a later callback.
    pub fn items_with_serials(&self, game: &Game<'_>) -> Result<Vec<(u16, Item)>> {
        self.0.check(game)?;
        Ok(game
            .session
            .inventory_items(self.0.conn)
            .into_iter()
            .map(|(serial, kind)| (serial, self.snapshot(game, serial, ItemType(kind))))
            .collect())
    }

    /// Drops exactly this carried serial through the normal gameplay drop path.
    /// This is not deletion. The host can reject dropping the item.
    pub fn drop_by_serial(&self, game: &mut Game<'_>, serial: u16) -> Result<()> {
        self.0.check(game)?;
        if game.session.plugin_drop_item(
            self.0.conn,
            serial,
            game.players,
            game.world,
            game.server,
            game.now,
        ) {
            Ok(())
        } else {
            Err(Error::Rejected)
        }
    }

    pub fn add(&self, game: &mut Game<'_>, kind: ItemType) -> Result<Item> {
        self.0.check(game)?;
        let serial = game
            .session
            .plugin_give_item(
                self.0.conn,
                kind.0,
                0,
                game.players,
                game.world,
                game.server,
                game.now,
            )
            .ok_or(Error::Rejected)?;
        Ok(self.snapshot(game, serial, kind))
    }

    pub fn add_custom<T: CustomItem>(&self, game: &mut Game<'_>) -> Result<ItemInstance> {
        self.0.check(game)?;
        let (serial, generation) = game
            .session
            .spawn_custom_item_to_player(
                self.0.conn,
                T::ID,
                game.players,
                game.world,
                game.server,
                game.now,
            )
            .ok_or(Error::Rejected)?;
        Ok(ItemInstance { serial, generation })
    }
}

/// The custom item remains identifiable across drops and pickups, up to consumption.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ItemInstance {
    serial: u16,
    generation: u64,
}

impl ItemInstance {
    /// Retires this exact custom instance from inventory or the world without
    /// dropping it. Consumption, unload, or prior retirement makes it stale.
    pub fn destroy(self, game: &mut Game<'_>) -> Result {
        self.state(game)?;
        accepted(game.session.destroy_custom_item(
            self.serial,
            self.generation,
            game.players,
            game.world,
            game.server,
            game.now,
        ))
    }

    pub fn state<'a>(self, game: &'a Game<'_>) -> Result<&'a str> {
        game.session
            .inventories()
            .and_then(|i| i.custom_items.lookup(self.serial, self.generation))
            .map(|instance| instance.state.as_str())
            .ok_or(Error::Stale)
    }

    pub fn set_state(self, game: &mut Game<'_>, state: &str) -> Result {
        self.state(game)?;
        accepted(
            game.session
                .set_custom_item_state(self.serial, self.generation, state),
        )
    }
}

pub struct ItemUsed {
    pub player: Player,
    /// Snapshot at consumption: the inventory record may already be gone.
    pub state: String,
}

pub trait CustomItem: 'static {
    const ID: &'static str;
    const APPEARANCE: ItemType;
    fn on_used(game: &mut Game<'_>, event: ItemUsed) -> Result;
}

pub trait CustomEffect: 'static {
    const ID: &'static str;
    const TICK_SECONDS: f32;

    fn on_applied(_game: &mut Game<'_>, _event: EffectEvent) -> Result {
        Ok(())
    }
    fn on_tick(game: &mut Game<'_>, event: EffectEvent) -> Result;
    fn on_removed(_game: &mut Game<'_>, _event: EffectRemoved) -> Result {
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EffectEvent {
    pub player: Player,
    pub effect: Effect,
    pub intensity: f32,
    pub remaining: f32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EffectRemoved {
    /// Captured owner, not a fresh lookup. After a role change or disconnect
    /// the ID is still readable, but live player operations return Error::Stale.
    pub player: Player,
    pub effect: Effect,
    pub cause: Removal,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Removal {
    Manual,
    Expired,
    RoleChanged,
    Disconnected,
    OwnerUnloaded,
    RoundRestarted,
    Unknown,
}

impl From<i32> for Removal {
    fn from(value: i32) -> Self {
        use raw::custom_effect_removed_cause as cause;
        match value {
            cause::MANUAL => Self::Manual,
            cause::EXPIRED => Self::Expired,
            cause::ROLE_CHANGED => Self::RoleChanged,
            cause::DISCONNECTED => Self::Disconnected,
            cause::OWNER_UNLOADED => Self::OwnerUnloaded,
            cause::ROUND_RESTARTED => Self::RoundRestarted,
            _ => Self::Unknown,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Effect {
    player: Player,
    generation: u64,
}

impl Effect {
    pub fn state<'a>(self, game: &'a Game<'_>) -> Result<&'a str> {
        self.player.check(game)?;
        game.session
            .custom_effects
            .lookup(self.player.conn, self.player.incarnation, self.generation)
            .map(|i| i.state.as_str())
            .ok_or(Error::Stale)
    }

    pub fn set_state(self, game: &mut Game<'_>, state: &str) -> Result {
        self.state(game)?;
        accepted(game.session.set_custom_effect_state(
            self.player.conn,
            self.player.incarnation,
            self.generation,
            state,
        ))
    }

    pub fn refresh(self, game: &mut Game<'_>, duration: f32, intensity: f32) -> Result {
        self.player.check(game)?;
        let rate = game
            .session
            .custom_effects
            .lookup(self.player.conn, self.player.incarnation, self.generation)
            .ok_or(Error::Stale)?
            .heal_per_sec;
        self.update_params(game, intensity, duration, rate)
    }

    /// Extend just this live stack by simulation seconds. Its intensity, healing
    /// rate, state and original periodic tick cadence do not change.
    ///
    /// Non-finite or non-positive additions are invalid. An expired or retired
    /// handle cannot revive a stack; the usual maximum remaining duration applies.
    pub fn extend(self, game: &mut Game<'_>, seconds: f32) -> Result {
        if !seconds.is_finite() || seconds <= 0.0 {
            return Err(Error::Invalid);
        }
        self.player.check(game)?;
        let instance = game
            .session
            .custom_effects
            .lookup(self.player.conn, self.player.incarnation, self.generation)
            .ok_or(Error::Stale)?;
        let remaining = instance.expires_at - game.session.simulation_now;
        if remaining <= 0.0 {
            return Err(Error::Stale);
        }
        let duration = (remaining + f64::from(seconds)) as f32;
        let (intensity, rate) = (instance.intensity, instance.heal_per_sec);
        self.update_params(game, intensity, duration, rate)
    }

    fn update_params(
        self,
        game: &mut Game<'_>,
        intensity: f32,
        duration: f32,
        heal_per_sec: f32,
    ) -> Result {
        accepted(game.session.update_custom_effect_params(
            self.player.conn,
            self.player.incarnation,
            self.generation,
            intensity,
            duration,
            heal_per_sec,
        ))
    }

    pub fn remove(self, game: &mut Game<'_>) -> Result {
        self.player.check(game)?;
        game.session
            .remove_custom_effect(
                self.player.conn,
                self.player.incarnation,
                self.generation,
                game.server,
            )
            .then_some(())
            .ok_or(Error::Stale)
    }
}

pub struct Effects(Player);

impl Effects {
    pub fn apply<T: CustomEffect>(
        &self,
        game: &mut Game<'_>,
        duration: f32,
        intensity: f32,
    ) -> Result<Effect> {
        self.apply_with_state::<T>(game, duration, intensity, "")
    }

    pub fn apply_with_state<T: CustomEffect>(
        &self,
        game: &mut Game<'_>,
        duration: f32,
        intensity: f32,
        state: &str,
    ) -> Result<Effect> {
        self.0.check(game)?;
        let generation = game
            .session
            .apply_custom_effect(
                self.0.conn,
                T::ID,
                intensity,
                duration,
                0.0,
                state,
                game.players,
                game.server,
            )
            .ok_or(Error::Rejected)?;
        Ok(Effect {
            player: self.0,
            generation,
        })
    }

    pub fn has<T: CustomEffect>(&self, game: &Game<'_>) -> Result<bool> {
        self.0.check(game)?;
        let store = &game.session.custom_effects;
        Ok(store.by_conn.get(&self.0.conn).is_some_and(|ids| {
            ids.iter().any(|id| {
                store
                    .lookup(self.0.conn, self.0.incarnation, *id)
                    .is_some_and(|i| i.type_id == T::ID)
            })
        }))
    }

    /// Remove every stack of this type. Use Effect::remove for one stack.
    pub fn remove<T: CustomEffect>(&self, game: &mut Game<'_>) -> Result<usize> {
        self.0.check(game)?;
        let ids = game
            .session
            .custom_effect_generations(self.0.conn, self.0.incarnation, T::ID);
        for &generation in &ids {
            Effect {
                player: self.0,
                generation,
            }
            .remove(game)?;
        }
        Ok(ids.len())
    }
}

#[cfg(test)]
mod pickup_pose_tests;
#[cfg(test)]
mod room_lighting_tests;

/// Raw MapGeneration.RoomName identifier, kept distinct from a room instance index.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct RoomNameId(i32);

impl RoomNameId {
    pub const POCKET: Self = Self(crate::zones::room_name::POCKET);

    /// Wrap a schema ID without changing it, including values not known to this SDK.
    pub const fn from_id(id: i32) -> Self {
        Self(id)
    }

    pub const fn id(self) -> i32 {
        self.0
    }
}

/// Raw MapGeneration.FacilityZone identifier.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct ZoneId(i32);

impl ZoneId {
    pub const NONE: Self = Self(crate::zones::zone::NONE);
    pub const LIGHT_CONTAINMENT: Self = Self(crate::zones::zone::LIGHT_CONTAINMENT);
    pub const HEAVY_CONTAINMENT: Self = Self(crate::zones::zone::HEAVY_CONTAINMENT);
    pub const ENTRANCE: Self = Self(crate::zones::zone::ENTRANCE);
    pub const SURFACE: Self = Self(crate::zones::zone::SURFACE);
    pub const OTHER: Self = Self(crate::zones::zone::OTHER);

    /// Wrap a schema ID without changing it, including values not known to this SDK.
    pub const fn from_id(id: i32) -> Self {
        Self(id)
    }

    pub const fn id(self) -> i32 {
        self.0
    }
}

/// Captured facility data. It stays readable after a scene change, but is not
/// a live handle. The pair (world_id, index) identifies a room only in that scene.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoomSnapshot {
    pub world_id: u64,
    pub index: u32,
    pub room_name_id: RoomNameId,
    pub zone_id: ZoneId,
    pub position: [f32; 3],
    /// Whether a light controller was registered, not whether its lamps were on.
    pub has_light: bool,
}

/// Scene-bound world value. No net id is exposed as a durable identity.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Room {
    scene: u64,
    index: usize,
}

impl Room {
    /// Read the same facility metadata as C# World.RoomSnapshot.
    ///
    /// An expired scene/index returns [Error::Stale]; missing metadata returns
    /// [Error::Unavailable]. In particular, a zone ID of NONE is a real
    /// recorded zone, not a stand-in for an invalid index.
    pub fn snapshot(self, game: &Game<'_>) -> Result<RoomSnapshot> {
        self.check(game)?;
        let session = &game.session;
        let index = u32::try_from(self.index).map_err(|_| Error::Unavailable)?;
        let position = session
            .room_position(self.index)
            .ok_or(Error::Unavailable)?;
        let name = session.room_name(self.index).ok_or(Error::Unavailable)?;
        // room_position and room_zone read the same in-range room entry.
        Ok(RoomSnapshot {
            world_id: self.scene,
            index,
            room_name_id: RoomNameId::from_id(name),
            zone_id: ZoneId::from_id(session.room_zone(self.index)),
            position,
            has_light: session.room_has_light(self.index),
        })
    }

    pub fn position(self, game: &Game<'_>) -> Result<[f32; 3]> {
        self.check(game)?;
        game.session
            .room_position(self.index)
            .ok_or(Error::Unavailable)
    }

    fn check(self, game: &Game<'_>) -> Result {
        (self.scene == game.session.world_id() && self.index < game.session.room_count())
            .then_some(())
            .ok_or(Error::Stale)
    }

    /// Whether this live room has a registered light controller.
    pub fn has_light(self, game: &Game<'_>) -> Result<bool> {
        self.check(game)?;
        Ok(game.session.room_has_light(self.index))
    }

    /// Set the shared room lighting color, as normalized RGBA.
    /// This changes the facility, not a plugin-owned light. A room with no
    /// light controller returns [Error::Unavailable].
    pub fn set_light_color(self, game: &mut Game<'_>, color: [f32; 4]) -> Result {
        if !color.iter().all(|v| (0.0..=1.0).contains(v)) {
            return Err(Error::Invalid);
        }
        if !self.has_light(game)? {
            return Err(Error::Unavailable);
        }
        game.session
            .set_room_color(Some(self.index), color, game.world);
        Ok(())
    }

    /// Darken this room for finite, non-negative seconds. Zero restores its
    /// lights immediately. Returns the number of affected controllers, which
    /// can be zero. Uses each controller's existing shared timer.
    pub fn blackout(self, game: &mut Game<'_>, seconds: f32) -> Result<usize> {
        if !seconds.is_finite() || seconds < 0.0 {
            return Err(Error::Invalid);
        }
        self.check(game)?;
        Ok(game.session.blackout(Some(self.index), seconds, game.world))
    }

    pub fn doors(self, game: &Game<'_>) -> Result<Vec<Door>> {
        self.check(game)?;
        let mut doors = game.doors()?;
        doors.retain(|d| d.room == Some(self));
        Ok(doors)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Door {
    scene: u64,
    net: u32,
    component: usize,
    room: Option<Room>,
    pub open: bool,
    pub position: [f32; 3],
}

impl Door {
    pub fn room(self, game: &Game<'_>) -> Option<Room> {
        if game.session.world_id() != self.scene {
            return None;
        }
        game.world.get(self.net)?.components.get(self.component)?;
        let doors = game.doors.as_ref()?;
        let index = doors.room(self.net)?;
        (doors.has_door(self.net) && index < game.session.room_count()).then_some(Room {
            scene: self.scene,
            index,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pickup {
    scene: u64,
    net: u32,
    serial: u16,
    pub kind: ItemType,
    pub position: [f32; 3],
}

impl Pickup {
    pub fn refresh(self, game: &Game<'_>) -> Option<Self> {
        if game.session.world_id() != self.scene || game.world.get(self.net).is_none() {
            return None;
        }
        game.pickups()
            .into_iter()
            .find(|p| p.net == self.net && p.serial == self.serial)
    }

    pub fn destroy(self, game: &mut Game<'_>) -> Result {
        self.refresh(game).ok_or(Error::Stale)?;
        accepted(
            game.session
                .plugin_destroy_pickup(self.net, game.world, game.server, game.now),
        )
    }
}

impl Game<'_> {
    pub fn rooms(&self) -> impl ExactSizeIterator<Item = Room> {
        let scene = self.session.world_id();
        (0..self.session.room_count()).map(move |index| Room { scene, index })
    }

    pub fn doors(&self) -> Result<Vec<Door>> {
        let scene = self.session.world_id();
        let doors = self.doors.as_ref().ok_or(Error::Unavailable)?;
        Ok(doors
            .ra_doors(self.world)
            .into_iter()
            .filter(|d| self.world.get(d.net_id).is_some())
            .map(|d| Door {
                scene,
                net: d.net_id,
                component: d.component,
                room: d
                    .room
                    .filter(|i| *i < self.session.room_count())
                    .map(|index| Room { scene, index }),
                open: d.open,
                position: d.position,
            })
            .collect())
    }

    pub fn pickups(&self) -> Vec<Pickup> {
        let mut views = self.session.pickup_views(self.world);
        views.sort_unstable_by_key(|p| p.net_id);
        views
            .into_iter()
            .map(|p| Pickup {
                scene: self.session.world_id(),
                net: p.net_id,
                serial: p.serial,
                kind: ItemType(p.item_type),
                position: p.position,
            })
            .collect()
    }

    /// Spawn an unlocked, upright world pickup.
    pub fn spawn_pickup(&mut self, kind: ItemType, position: [f32; 3]) -> Result<Pickup> {
        if !position.into_iter().all(f32::is_finite) {
            return Err(Error::Invalid);
        }
        self.spawn_pickup_at(kind, position, [0.0, 0.0, 0.0, 1.0])
    }

    /// Spawn an unlocked world pickup with a world-space quaternion ([x, y, z, w]).
    ///
    /// Like C# Map.SpawnPickup with an explicit rotation: coordinates must be finite
    /// and in +/-100,000 metres, and the quaternion's squared length must be within
    /// 0.001 of one. No normalization is performed. This sets the initial pose, not
    /// a static display state; the normal pickup lifecycle and physics still apply.
    pub fn spawn_pickup_with_rotation(
        &mut self,
        kind: ItemType,
        position: [f32; 3],
        rotation: [f32; 4],
    ) -> Result<Pickup> {
        if kind.0 < 0
            || !position
                .iter()
                .all(|v| v.is_finite() && v.abs() <= 100_000.0)
            || !rotation.iter().all(|v| v.is_finite())
            || (rotation.iter().map(|v| v * v).sum::<f32>() - 1.0).abs() > 0.001
        {
            return Err(Error::Invalid);
        }
        self.spawn_pickup_at(kind, position, rotation)
    }

    fn spawn_pickup_at(
        &mut self,
        kind: ItemType,
        position: [f32; 3],
        rotation: [f32; 4],
    ) -> Result<Pickup> {
        let net = self
            .session
            .plugin_spawn_pickup(
                kind.0,
                position,
                rotation,
                self.world,
                self.server,
                self.now,
            )
            .ok_or(Error::Rejected)?;
        if let Some(pickup) = self.pickups().into_iter().find(|p| p.net == net) {
            return Ok(pickup);
        }
        self.session
            .plugin_destroy_pickup(net, self.world, self.server, self.now);
        Err(Error::Unavailable)
    }

    /// Spawns a physics-only box collider: server-side collision with no replicated
    /// object. `size` is the full extents in metres; the box is posed at `position`
    /// with quaternion `rotation` (xyzw).
    pub fn spawn_physics_box(&mut self, spec: PhysicsBoxSpec) -> Result<PhysicsCollider> {
        if !spec.position.iter().all(|v| v.is_finite())
            || !spec.rotation.iter().all(|v| v.is_finite())
            || !spec.size.iter().all(|v| v.is_finite() && *v > 0.0)
        {
            return Err(Error::Invalid);
        }
        let placements = vec![sl_physics::ColliderPlacement::new((
            sl_physics::Shape::Box,
            sl_physics::math::Affine::IDENTITY,
            spec.layer,
            spec.trigger,
            0,
            0,
        ))];
        self.spawn_physics_collider(placements, spec.position, spec.rotation, Some(spec.size))
    }

    /// Spawns a physics-only collider from explicit body-local placements. No NetObject
    /// is created; the handle's id becomes every placement's group and owner.
    pub fn spawn_physics_collider(
        &mut self,
        placements: Vec<sl_physics::ColliderPlacement>,
        position: [f32; 3],
        rotation: [f32; 4],
        scale: Option<[f32; 3]>,
    ) -> Result<PhysicsCollider> {
        if placements.is_empty()
            || !position.iter().all(|v| v.is_finite())
            || !rotation.iter().all(|v| v.is_finite())
            || scale.is_some_and(|s| !s.iter().all(|v| v.is_finite()))
        {
            return Err(Error::Invalid);
        }
        let handle = self
            .session
            .spawn_physics_collider(placements, position, rotation, scale)
            .ok_or(Error::Rejected)?;
        self.track(TrackedObject::PhysicsCollider {
            scene: self.session.world_id(),
            handle,
        });
        Ok(PhysicsCollider {
            scene: self.session.world_id(),
            handle,
        })
    }

    /// Spawns one public primitive toy (visual-only, physics-only or combined by
    /// `spec.flags`); returns its net id. Destroy with `destroy_admin_toy`.
    pub fn spawn_primitive(&mut self, spec: PluginPrimitive) -> Result<u32> {
        if !spec.valid() {
            return Err(Error::Invalid);
        }
        let net = self
            .session
            .plugin_spawn_primitive(spec, None, self.world, self.server, self.now)
            .ok_or(Error::Rejected)?;
        self.track(TrackedObject::PrimitiveToy(net));
        Ok(net)
    }

    /// Spawns one private primitive visible only to `recipient` (visual-only, flags
    /// must be `Visible` only). Returns its net id.
    pub fn spawn_private_primitive(
        &mut self,
        spec: PluginPrimitive,
        recipient: Player,
    ) -> Result<u32> {
        recipient.check(self)?;
        if !spec.valid() || spec.flags != 2 {
            return Err(Error::Invalid);
        }
        let net = self
            .session
            .plugin_spawn_primitive(
                spec,
                Some(recipient.conn),
                self.world,
                self.server,
                self.now,
            )
            .ok_or(Error::Rejected)?;
        self.track(TrackedObject::PrivateVisual {
            net,
            recipient: recipient.conn,
        });
        Ok(net)
    }

    /// Updates one of the recipient's private visuals (pose/color; shape is immutable
    /// on the private path). Fails when the visual is not that player's.
    pub fn update_private_primitive(
        &mut self,
        net_id: u32,
        spec: PluginPrimitive,
        recipient: Player,
    ) -> Result {
        recipient.check(self)?;
        if !spec.valid() {
            return Err(Error::Invalid);
        }
        if self.world.private_visual_recipient(net_id) != Some(recipient.conn) {
            return Err(Error::Rejected);
        }
        accepted(
            self.session
                .plugin_update_private_primitive(net_id, spec, self.world),
        )
    }

    /// Destroys one of the recipient's private visuals.
    pub fn destroy_private_primitive(&mut self, net_id: u32, recipient: Player) -> Result {
        recipient.check(self)?;
        accepted(self.session.plugin_destroy_private_primitive(
            net_id,
            recipient.conn,
            self.world,
            self.server,
            self.now,
        ))
    }

    /// Destroys one public admin toy by net id.
    pub fn destroy_admin_toy(&mut self, net_id: u32) -> Result {
        accepted(
            self.session
                .destroy_admin_toy(net_id, self.world, self.server, self.now)
                .is_some(),
        )
    }

    /// Creates a custom zone; `fog` is a `environment::fog_type` value forced on
    /// players inside the zone.
    pub fn create_zone(&mut self, bounds: ZoneBounds, fog: Option<u8>) -> Result<Zone> {
        let handle = self
            .session
            .create_zone(bounds, fog)
            .ok_or(Error::Invalid)?;
        self.track(TrackedObject::Zone {
            scene: self.session.world_id(),
            handle,
        });
        Ok(Zone {
            scene: self.session.world_id(),
            handle,
        })
    }

    /// Forces (or with `None`, clears) one player's fog. Zone fog reapplies next tick
    /// for players inside a fog zone.
    pub fn set_player_fog(&mut self, player: Player, fog: Option<u8>) -> Result {
        player.check(self)?;
        accepted(
            self.session
                .set_player_fog(player.conn, fog, self.now, self.players, self.world),
        )
    }
}

/// A physics-only box to spawn: full extents `size`, posed by `position`/`rotation`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhysicsBoxSpec {
    pub position: [f32; 3],
    /// Quaternion in xyzw order.
    pub rotation: [f32; 4],
    pub size: [f32; 3],
    pub layer: u8,
    pub trigger: bool,
}

/// A physics-only collider (no replicated object). Invalid after a round restart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PhysicsCollider {
    scene: u64,
    handle: PhysicsColliderHandle,
}

impl PhysicsCollider {
    pub fn exists(self, game: &Game<'_>) -> bool {
        self.scene == game.session.world_id() && game.session.has_physics_collider(self.handle)
    }

    pub fn destroy(self, game: &mut Game<'_>) -> Result {
        if !self.exists(game) {
            return Err(Error::Stale);
        }
        accepted(game.session.destroy_physics_collider(self.handle))
    }

    pub fn set_transform(
        self,
        game: &mut Game<'_>,
        position: [f32; 3],
        rotation: [f32; 4],
        scale: Option<[f32; 3]>,
    ) -> Result {
        if !self.exists(game) {
            return Err(Error::Stale);
        }
        accepted(game.session.set_physics_collider_transform(
            self.handle,
            position,
            rotation,
            scale,
        ))
    }
}

/// A custom zone handle. Invalid after a round restart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Zone {
    scene: u64,
    handle: ZoneHandle,
}

impl Zone {
    pub fn exists(self, game: &Game<'_>) -> bool {
        self.scene == game.session.world_id() && game.session.zone(self.handle).is_some()
    }

    pub fn destroy(self, game: &mut Game<'_>) -> Result {
        if !self.exists(game) {
            return Err(Error::Stale);
        }
        accepted(
            game.session
                .destroy_zone(self.handle, game.now, game.players, game.world),
        )
    }

    pub fn set_fog(self, game: &mut Game<'_>, fog: Option<u8>) -> Result {
        if !self.exists(game) {
            return Err(Error::Stale);
        }
        accepted(
            game.session
                .set_zone_fog(self.handle, fog, game.now, game.players, game.world),
        )
    }

    pub fn contains(self, game: &Game<'_>, position: [f32; 3]) -> Result<bool> {
        if !self.exists(game) {
            return Err(Error::Stale);
        }
        Ok(game.session.zone_contains(self.handle, position))
    }
}

/// No mutable Game is reachable from a Before callback: a failed handler
/// discards only its own edits, and cancellation can never be undone.
pub struct Hurting {
    pub player: Player,
    pub role: Role,
    pub is_god_mode: bool,
    damage: f32,
    cancelled: bool,
}

impl Hurting {
    #[inline(always)]
    pub fn damage(&self) -> f32 {
        self.damage
    }

    // This small checked setter is called from a generic, downstream
    // callback. Keep it visible to the optimizer so a damage-only handler
    // need not materialize the full Player/Role snapshot or escape &mut self.
    #[inline(always)]
    pub fn set_damage(&mut self, amount: f32) -> Result {
        if !(0.0..=raw::MAX_PLUGIN_DAMAGE).contains(&amount) {
            return Err(Error::Invalid);
        }
        self.damage = amount;
        Ok(())
    }

    pub fn cancel(&mut self) {
        self.cancelled = true;
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled
    }
}

type Action = Box<dyn FnOnce(&mut Game<'_>) -> Result + Send>;
type Joined = Arc<dyn Fn(&mut Game<'_>, Player) -> Result + Send + Sync>;

/// Command parsing and permission checks happen synchronously. A command
/// that needs the game explicitly stages one action for the next owner drain.
pub struct Command<'a> {
    pub args: &'a [String],
    pub is_server_console: bool,
    sender: Option<(i32, u64)>,
    action: Option<Action>,
}

impl Command<'_> {
    /// Stage one private action for the player who issued this command.
    /// No game access occurs during command dispatch. A missing player identity
    /// (including console/query) returns [Error::Unavailable]. An old life,
    /// reused slot, or unloaded plugin silently drops the queued callback.
    /// A successful command reply indicates queue admission, not execution.
    pub fn defer_for_sender(
        &mut self,
        action: impl FnOnce(&mut Game<'_>, Player) -> Result + Send + 'static,
    ) -> Result {
        let (conn, incarnation) = self.sender.ok_or(Error::Unavailable)?;
        self.defer(move |game| {
            let Some(h) = game.players.get(conn) else {
                return Ok(());
            };
            let player = Player {
                conn,
                net: h.net_id,
                id: h.player_id,
                incarnation,
            };
            if player.is_current(game) {
                action(game, player)?;
            }
            Ok(())
        })
    }

    pub fn defer(
        &mut self,
        action: impl FnOnce(&mut Game<'_>) -> Result + Send + 'static,
    ) -> Result {
        if self.action.is_some() {
            return Err(Error::Conflict);
        }
        self.action = Some(Box::new(action));
        Ok(())
    }
}

pub trait Plugin: 'static {
    const ID: &'static str;
    fn register(&self, cx: &mut Registration<'_>) -> Result;

    /// Optional startup work, outside dispatch, after registration succeeds.
    fn on_ready(&self, _game: &mut Game<'_>) -> Result {
        Ok(())
    }
}

// Use a fixed-size inbox per opt-in host. Event dispatch enqueues only the
// interested callback and a value snapshot, never a borrow into the game.
const QUEUE_LIMIT: usize = 1024;
enum Callback {
    Joined(Joined, Player),
    Used(fn(&mut Game<'_>, ItemUsed) -> Result, ItemUsed),
    Applied(fn(&mut Game<'_>, EffectEvent) -> Result, EffectEvent),
    Tick(fn(&mut Game<'_>, EffectEvent) -> Result, EffectEvent),
    Removed(fn(&mut Game<'_>, EffectRemoved) -> Result, EffectRemoved),
    Command(Action),
}

impl Callback {
    fn run(self, game: &mut Game<'_>, plugins: &mut Plugins, lease: &Weak<()>) -> Result {
        // Route this callback's tracked spawns to its owning plugin's scope.
        let scope = plugins
            .scopes
            .values()
            .find(|scope| {
                lease
                    .upgrade()
                    .is_some_and(|live| Arc::ptr_eq(&live, &scope.lease))
            })
            .map(Scope::active);
        game.active_scope = scope;
        // A panicking handler must not leave another plugin's sink attached to the
        // reused Game: clear first, then resume the unwind for the caller's guard.
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.dispatch(game, plugins, lease)
        }));
        game.active_scope = None;
        match result {
            Ok(result) => result,
            Err(unwind) => std::panic::resume_unwind(unwind),
        }
    }

    fn dispatch(self, game: &mut Game<'_>, plugins: &mut Plugins, lease: &Weak<()>) -> Result {
        match self {
            Self::Joined(f, p) if p.is_current(game) => f(game, p),
            Self::Used(f, ev) if ev.player.is_alive(game) => f(game, ev),
            Self::Applied(f, ev) if ev.effect.state(game).is_ok() => {
                // A failed (or unwinding) startup must not authorize any
                // callbacks on a partially initialized stack.
                f(game, ev)?;
                if lease.strong_count() != 0 {
                    plugins.started.insert(ev.effect.generation, lease.clone());
                }
                Ok(())
            }
            // Same as the managed behavior: expiry preserves ticks already
            // emitted after startup; manual removal invalidates queued ticks.
            Self::Tick(f, ev)
                if plugins.started.contains_key(&ev.effect.generation)
                    && ev.player.is_current(game)
                    && (ev.effect.state(game).is_ok() || plugins.expiry_queued(ev.effect)) =>
            {
                f(game, ev)
            }
            // A removal can describe an expired life. The handle still rejects
            // all live operations against any replacement player.
            Self::Removed(f, ev) if plugins.started.remove(&ev.effect.generation).is_some() => {
                f(game, ev)
            }
            Self::Command(f) => f(game),
            _ => Ok(()),
        }
    }
}

struct Pending {
    lifetime: Weak<()>,
    callback: Callback,
}

#[derive(Clone)]
struct Outbox {
    sender: SyncSender<Pending>,
    failures: Arc<AtomicUsize>,
    queued: Arc<AtomicUsize>,
}

impl Outbox {
    fn send(&self, lifetime: &Weak<()>, callback: Callback) -> Result {
        if self.queued.fetch_add(1, Ordering::Relaxed) >= QUEUE_LIMIT
            || self
                .sender
                .try_send(Pending {
                    lifetime: lifetime.clone(),
                    callback,
                })
                .is_err()
        {
            self.queued.fetch_sub(1, Ordering::Relaxed);
            return Err(Error::QueueFull);
        }
        Ok(())
    }
}

struct Scope {
    lease: Arc<()>,
    group: SubscriptionGroup,
    items: Vec<(&'static str, u64)>,
    effects: Vec<(&'static str, u64)>,
    commands: Vec<&'static str>,
    /// Objects this plugin spawned through `Game` (physics colliders, zones, toys,
    /// private visuals), destroyed on retire while the world is still alive.
    spawned: Rc<RefCell<Vec<TrackedObject>>>,
}

impl Scope {
    fn active(&self) -> ActiveScope {
        ActiveScope {
            group: self.group,
            spawned: self.spawned.clone(),
        }
    }

    fn retire(self, game: &mut Game<'_>, owner: &str) {
        if let Some(policy) = game.server.plugin_events().active_medkit_start_policy() {
            let _ = policy.retire(&self.lease);
        }
        if let Some(policy) = game.server.plugin_events().active_medkit_policy() {
            let _ = policy.retire(&self.lease);
        }
        if let Some(patches) = game.server.plugin_events().active_damage_patches() {
            let _ = patches.retire(&self.lease);
        }
        for object in self.spawned.borrow_mut().drain(..) {
            match object {
                TrackedObject::PhysicsCollider { scene, handle } => {
                    if scene == game.session.world_id() {
                        game.session.destroy_physics_collider(handle);
                    }
                }
                TrackedObject::Zone { scene, handle } => {
                    if scene == game.session.world_id() {
                        game.session
                            .destroy_zone(handle, game.now, game.players, game.world);
                    }
                }
                TrackedObject::PrimitiveToy(net) => {
                    game.session
                        .destroy_admin_toy(net, game.world, game.server, game.now);
                }
                TrackedObject::PrivateVisual { net, recipient } => {
                    game.world
                        .destroy_private_visual(game.server, net, recipient, game.now);
                }
                TrackedObject::PrivatePointLight {
                    scene,
                    net,
                    recipient,
                } => {
                    if scene == game.session.world_id()
                        && game.world.player(recipient.conn) == Some(recipient.net)
                    {
                        game.world.destroy_private_visual(
                            game.server,
                            net,
                            recipient.conn,
                            game.now,
                        );
                    }
                }
            }
        }
        drop(self.lease);
        game.server.plugin_events().unsubscribe_group(self.group);
        for (id, generation) in self.effects {
            game.session
                .unregister_custom_effect_type(id, generation, game.server);
        }
        for (id, generation) in self.items {
            if game
                .session
                .inventories()
                .and_then(|i| i.custom_items.type_def(id))
                .is_some_and(|d| d.owner == owner && d.generation == generation)
            {
                game.session.unregister_custom_item_type(
                    id,
                    game.players,
                    game.world,
                    game.server,
                    game.now,
                );
            }
        }
    }
}

/// Host-side opt-in runtime. Keep it alongside one EventBus. No global
/// registrations, mutable statics, worker threads or mandatory tick hook.
pub struct Plugins {
    scopes: BTreeMap<&'static str, Scope>,
    outbox: Outbox,
    inbox: Receiver<Pending>,
    // Callback lifetimes only, not copies of effective state or timers.
    started: BTreeMap<u64, Weak<()>>,
    pending: VecDeque<Pending>,
    checked_failures: usize,
    owner: PhantomData<Rc<()>>,
}

impl Default for Plugins {
    fn default() -> Self {
        let (sender, inbox) = mpsc::sync_channel(QUEUE_LIMIT);
        Self {
            scopes: BTreeMap::new(),
            outbox: Outbox {
                sender,
                failures: Arc::default(),
                queued: Arc::default(),
            },
            inbox,
            started: BTreeMap::new(),
            pending: VecDeque::new(),
            checked_failures: 0,
            owner: PhantomData,
        }
    }
}

impl Plugins {
    pub fn load<P: Plugin>(&mut self, game: &mut Game<'_>, plugin: P) -> Result {
        if !is_valid_custom_item_id(P::ID) {
            return Err(Error::Invalid);
        }
        if self.scopes.contains_key(P::ID) {
            return Err(Error::Conflict);
        }
        let mut scope = Scope {
            lease: Arc::new(()),
            group: game
                .server
                .plugin_events()
                .new_group()
                .map_err(|_| Error::Unavailable)?,
            items: Vec::new(),
            effects: Vec::new(),
            commands: Vec::new(),
            spawned: Rc::default(),
        };
        game.active_scope = Some(scope.active());
        let result = guarded(|| {
            plugin.register(&mut Registration {
                id: P::ID,
                session: game.session,
                bus: game.server.plugin_events(),
                scope: &mut scope,
                others: &self.scopes,
                outbox: &self.outbox,
            })?;
            plugin.on_ready(game)
        });
        game.active_scope = None;
        if let Err(error) = result {
            scope.retire(game, P::ID);
            return Err(error);
        }
        self.scopes.insert(P::ID, scope);
        Ok(())
    }

    pub fn unload<P: Plugin>(&mut self, game: &mut Game<'_>) -> Result {
        self.scopes
            .remove(P::ID)
            .ok_or(Error::Unavailable)?
            .retire(game, P::ID);
        self.started.retain(|_, lease| lease.strong_count() != 0);
        Ok(())
    }

    /// Retire native registrations while the Session is still available.
    pub fn shutdown(&mut self, game: &mut Game<'_>) {
        for (owner, scope) in std::mem::take(&mut self.scopes) {
            scope.retire(game, owner);
        }
        while self.inbox.try_recv().is_ok() {}
        self.started.clear();
        self.pending.clear();
        self.outbox.queued.store(0, Ordering::Relaxed);
    }

    pub fn has_pending(&self) -> bool {
        self.outbox.queued.load(Ordering::Relaxed) != 0
    }

    /// Only a tick whose native instance is already gone needs to look ahead
    /// for the removal reason. Preserve FIFO and the same bounded work budget.
    fn expiry_queued(&mut self, effect: Effect) -> bool {
        self.pending
            .extend(self.inbox.try_iter().take(QUEUE_LIMIT - self.pending.len()));
        self.pending.iter().any(|entry| {
            matches!(&entry.callback,
                Callback::Removed(_, ev) if ev.effect == effect && ev.cause == Removal::Expired
            )
        })
    }

    /// Synchronous Before/command failures and dropped queue submissions.
    pub fn callback_failures(&self) -> usize {
        self.outbox.failures.load(Ordering::Relaxed)
    }

    /// Process FIFO after-events, including follow-ups, with a hard work
    /// budget. An error in one handler never prevents the other handlers.
    pub fn drain(&mut self, game: &mut Game<'_>) -> Result<usize> {
        let mut count = 0;
        let mut failure = None;
        for _ in 0..QUEUE_LIMIT {
            let Some(job) = self
                .pending
                .pop_front()
                .or_else(|| self.inbox.try_recv().ok())
            else {
                break;
            };
            self.outbox.queued.fetch_sub(1, Ordering::Relaxed);
            if job.lifetime.strong_count() == 0 {
                continue;
            }
            if let Err(error) = guarded(|| job.callback.run(game, self, &job.lifetime)) {
                failure.get_or_insert(error);
            }
            count += 1;
        }
        // A queue overflow may have dropped a removal notification.
        if !self.has_pending() && self.callback_failures() != self.checked_failures {
            self.started
                .retain(|id, _| game.session.custom_effects.instances.contains_key(id));
            self.checked_failures = self.callback_failures();
        }
        failure.map_or(Ok(count), Err)
    }
}

pub struct Registration<'a> {
    id: &'static str,
    session: &'a mut Session,
    bus: &'a mut EventBus,
    scope: &'a mut Scope,
    others: &'a BTreeMap<&'static str, Scope>,
    outbox: &'a Outbox,
}

impl Registration<'_> {
    /// Register one generation-scoped decision for a stock Medkit's activation.
    /// The decision can suppress its vanilla payload but cannot cancel the use.
    pub fn medkit_activation(
        &mut self,
        decide: impl Fn(MedkitActivation) -> std::result::Result<MedkitDecision, MedkitPolicyError>
        + Send
        + Sync
        + 'static,
    ) -> Result {
        self.bus
            .medkit_policy()
            .register(
                raw::medkit_activation::SCHEMA,
                Arc::downgrade(&self.scope.lease),
                decide,
            )
            .map_err(|error| match error {
                MedkitPolicyError::InvalidSchema => Error::Invalid,
                MedkitPolicyError::Conflict => Error::Conflict,
                MedkitPolicyError::Stale => Error::Stale,
                _ => Error::Unavailable,
            })
    }

    /// Register one optional, exclusive decision before a stock Medkit starts.
    /// The callback receives copied values only and cannot force a native start.
    pub fn medkit_start_admission(
        &mut self,
        decide: impl Fn(
            MedkitStartAdmission,
        ) -> std::result::Result<MedkitStartDecision, MedkitStartPolicyError>
        + Send
        + Sync
        + 'static,
    ) -> Result {
        self.bus
            .medkit_start_policy()
            .register(
                raw::medkit_start_admission::SCHEMA,
                Arc::downgrade(&self.scope.lease),
                decide,
            )
            .map_err(|error| match error {
                MedkitStartPolicyError::InvalidSchema => Error::Invalid,
                MedkitStartPolicyError::Conflict => Error::Conflict,
                MedkitStartPolicyError::Stale => Error::Stale,
                _ => Error::Unavailable,
            })
    }

    /// Register a globally named, generation-scoped hook for Combat.StandardDamageScale.
    pub fn patch_damage(&mut self, id: &str, order: i32, patch: DamagePatch) -> Result {
        self.bus
            .damage_patches()
            .register(
                id,
                raw::damage_patch::SCHEMA,
                order,
                Arc::downgrade(&self.scope.lease),
                patch,
            )
            .map_err(|error| match error {
                DamagePatchError::Invalid => Error::Invalid,
                DamagePatchError::Conflict => Error::Conflict,
                DamagePatchError::Stale => Error::Stale,
                _ => Error::Unavailable,
            })
    }

    fn subscribe<E: Send + 'static>(
        &mut self,
        f: impl FnMut(&mut E) + Send + Sync + 'static,
    ) -> Result {
        self.bus
            .subscribe_scoped(
                Some(self.scope.group),
                0,
                Arc::downgrade(&self.scope.lease),
                f,
            )
            .map(|_| ())
            .map_err(|_| Error::Unavailable)
    }

    fn after<E: Send + 'static>(
        &mut self,
        event: impl Fn(&E) -> Option<Callback> + Send + Sync + 'static,
    ) -> Result {
        let outbox = self.outbox.clone();
        let lifetime = Arc::downgrade(&self.scope.lease);
        self.subscribe(move |e: &mut E| {
            if let Some(job) = event(e)
                && outbox.send(&lifetime, job).is_err()
            {
                outbox.failures.fetch_add(1, Ordering::Relaxed);
            }
        })
    }

    /// Observe the lobby entering a live scene, once on its first owner gameplay tick.
    ///
    /// The host has completed startup and installed world collisions. This is not a
    /// player readiness or round start event. No replay for late subscribers, and
    /// delayed callbacks cannot run against a replacement scene. Use the usual
    /// [Plugins::drain] owner queue to run observers, not a synchronous handler.
    pub fn on_waiting_for_players_entered(
        &mut self,
        handler: impl Fn(&mut Game<'_>, WaitingForPlayersEntered) -> Result + Send + Sync + 'static,
    ) -> Result {
        let handler = Arc::new(handler);
        self.after(move |event: &WaitingForPlayersEntered| {
            let event = *event;
            let handler = handler.clone();
            Some(Callback::Command(Box::new(move |game| {
                if game.session.world_id() == event.scene_id {
                    handler(game, event)?;
                }
                Ok(())
            })))
        })
    }

    pub fn on_joined(
        &mut self,
        handler: impl Fn(&mut Game<'_>, Player) -> Result + Send + Sync + 'static,
    ) -> Result {
        let handler: Joined = Arc::new(handler);
        self.after(move |e: &raw::PlayerJoined| {
            Some(Callback::Joined(
                handler.clone(),
                Player {
                    conn: e.connection_id,
                    net: e.net_id,
                    id: e.player_id,
                    incarnation: e.player_incarnation,
                },
            ))
        })
    }

    /// Observe a tracked player's departure on the owner queue, including scene
    /// teardown. Use the copied key to clean up only the departed incarnation.
    /// The callback may run after the connection has been reused; it has no live
    /// player or game access. This does not fire on role changes, replay old
    /// notices, or promise a final callback at plugin or process shutdown.
    pub fn on_leaving(
        &mut self,
        handler: impl Fn(PlayerIncarnation) -> Result + Send + Sync + 'static,
    ) -> Result {
        let handler = Arc::new(handler);
        self.after(move |event: &raw::PlayerLeaving| {
            if event.player_incarnation == 0 {
                return None;
            }
            let key = PlayerIncarnation(event.player_incarnation);
            let handler = handler.clone();
            Some(Callback::Command(Box::new(move |_| handler(key))))
        })
    }

    /// Observe a completed conversion on the owner queue. The copied
    /// identity pair does not guarantee either player is still in that life.
    pub fn on_scp049_resurrection_completed(
        &mut self,
        handler: impl Fn(&mut Game<'_>, Scp049ResurrectionCompleted) -> Result + Send + Sync + 'static,
    ) -> Result {
        let handler = Arc::new(handler);
        self.after(move |event: &Scp049ResurrectionCompleted| {
            let copied = *event;
            let handler = handler.clone();
            Some(Callback::Command(Box::new(move |game| {
                handler(game, copied)
            })))
        })
    }

    /// Observe committed native aim-in and aim-out edges for a held firearm.
    /// Queued on the owner thread; the event carries copied life and item identifiers,
    /// not a live weapon. Holsters and life teardown have independent lifecycles.
    pub fn on_firearm_ads_changed(
        &mut self,
        handler: impl Fn(&mut Game<'_>, FirearmAdsChanged) -> Result + Send + Sync + 'static,
    ) -> Result {
        let handler = Arc::new(handler);
        self.after(move |event: &FirearmAdsChanged| {
            let copied = *event;
            let handler = handler.clone();
            Some(Callback::Command(Box::new(move |game| {
                handler(game, copied)
            })))
        })
    }

    /// Observe one committed SCP-914 input and its actual ordered outputs.
    /// The callback receives owned data on the plugin's owner queue, never
    /// control of the recipe or handles to an inventory or pickup.
    pub fn on_scp914_item_outcome(
        &mut self,
        handler: impl Fn(&mut Game<'_>, Scp914ItemOutcome) -> Result + Send + Sync + 'static,
    ) -> Result {
        let handler = Arc::new(handler);
        self.after(move |event: &Scp914ItemOutcome| {
            let handler = handler.clone();
            let copied = event.clone();
            Some(Callback::Command(Box::new(move |game| {
                handler(game, copied)
            })))
        })
    }

    pub fn on_hurting(
        &mut self,
        handler: impl FnMut(&mut Hurting) -> Result + Send + Sync + 'static,
    ) -> Result {
        let mut handler = handler;
        let failures = self.outbox.failures.clone();
        self.subscribe(move |e: &mut raw::BeforeDamage| {
            let original = e.damage();
            let cancelled = e.is_cancelled();
            let mut staged = Hurting {
                player: Player {
                    conn: e.victim(),
                    net: e.victim_net_id(),
                    id: e.victim_player_id(),
                    incarnation: e.victim_incarnation(),
                },
                role: Role {
                    kind: e.victim_role(),
                    is_scp: e.victim_is_scp(),
                },
                is_god_mode: e.victim_is_god_mode(),
                damage: original,
                cancelled,
            };
            if guarded(|| handler(&mut staged)).is_err() {
                failures.fetch_add(1, Ordering::Relaxed);
                return;
            }
            if staged.damage != original {
                e.set_damage(staged.damage);
            }
            if !cancelled && staged.cancelled {
                e.cancel();
            }
        })
    }

    pub fn custom_item<T: CustomItem>(&mut self) -> Result {
        let generation = self
            .session
            .register_custom_item_type(T::ID, T::APPEARANCE.0, self.id)?;
        self.scope.items.push((T::ID, generation));
        self.observe_item::<T>(Some(generation), T::on_used)
    }

    /// Observe another plugin's item by stable definition, without owning it.
    pub fn on_item_used<T: CustomItem>(
        &mut self,
        handler: fn(&mut Game<'_>, ItemUsed) -> Result,
    ) -> Result {
        self.observe_item::<T>(None, handler)
    }

    fn observe_item<T: CustomItem>(
        &mut self,
        generation: Option<u64>,
        handler: fn(&mut Game<'_>, ItemUsed) -> Result,
    ) -> Result {
        self.after(move |e: &raw::ItemUseCompleted| {
            let item = e.custom.as_ref()?;
            (item.type_id == T::ID
                && e.item_type == T::APPEARANCE.0
                && item.generation != 0
                && item.type_generation != 0
                && generation.is_none_or(|g| item.type_generation == g))
            .then(|| {
                Callback::Used(
                    handler,
                    ItemUsed {
                        player: Player {
                            conn: e.connection_id,
                            net: e.net_id,
                            id: e.player_id,
                            incarnation: e.player_incarnation,
                        },
                        state: item.state.clone(),
                    },
                )
            })
        })
    }

    pub fn custom_effect<T: CustomEffect>(&mut self) -> Result {
        let generation =
            self.session
                .register_custom_effect_type(T::ID, self.id, T::TICK_SECONDS)?;
        self.scope.effects.push((T::ID, generation));
        self.after(|e: &raw::CustomEffectApplied| {
            if e.type_id != T::ID {
                return None;
            }
            let player = Player {
                conn: e.connection_id,
                net: e.net_id,
                id: e.player_id,
                incarnation: e.player_incarnation,
            };
            Some(Callback::Applied(
                T::on_applied,
                EffectEvent {
                    player,
                    effect: Effect {
                        player,
                        generation: e.instance_generation,
                    },
                    intensity: e.intensity,
                    remaining: e.duration,
                },
            ))
        })?;
        self.after(|e: &raw::CustomEffectTicked| {
            if e.type_id != T::ID {
                return None;
            }
            let player = Player {
                conn: e.connection_id,
                net: e.net_id,
                id: e.player_id,
                incarnation: e.player_incarnation,
            };
            Some(Callback::Tick(
                T::on_tick,
                EffectEvent {
                    player,
                    effect: Effect {
                        player,
                        generation: e.instance_generation,
                    },
                    intensity: e.intensity,
                    remaining: e.remaining,
                },
            ))
        })?;
        self.after(|e: &raw::CustomEffectRemoved| {
            if e.type_id != T::ID {
                return None;
            }
            let player = Player {
                conn: e.connection_id,
                net: e.net_id,
                id: e.player_id,
                incarnation: e.player_incarnation,
            };
            Some(Callback::Removed(
                T::on_removed,
                EffectRemoved {
                    player,
                    effect: Effect {
                        player,
                        generation: e.instance_generation,
                    },
                    cause: e.cause.into(),
                },
            ))
        })
    }

    /// Names, aliases and permission checks share the actual RA dispatcher.
    /// No plugin code runs during the permission-query pass.
    pub fn command(
        &mut self,
        name: &'static str,
        aliases: &'static [&'static str],
        permission: &'static str,
        handler: impl Fn(&mut Command<'_>) -> Result<String> + Send + Sync + 'static,
    ) -> Result {
        let names = std::iter::once(name).chain(aliases.iter().copied());
        if !permission.is_empty() && (!is_valid_custom_item_id(permission) || permission.len() > 64)
        {
            return Err(Error::Invalid);
        }
        let mut keys = Vec::with_capacity(aliases.len() + 1);
        for key in names {
            if !is_valid_custom_item_id(key) || key.len() > 64 || key.starts_with(['!', '@', '$']) {
                return Err(Error::Invalid);
            }
            if self
                .scope
                .commands
                .iter()
                .chain(&keys)
                .chain(self.others.values().flat_map(|s| &s.commands))
                .any(|old| old.eq_ignore_ascii_case(key))
            {
                return Err(Error::Conflict);
            }
            keys.push(key);
        }
        self.scope.commands.extend(keys);
        let outbox = self.outbox.clone();
        let lifetime = Arc::downgrade(&self.scope.lease);
        self.subscribe(move |e: &mut raw::PluginCommandListRequest| e.names.push(name.to_owned()))?;
        self.subscribe(move |e: &mut raw::PluginCommandAttempt| {
            if e.handled
                || !(e.name.eq_ignore_ascii_case(name)
                    || aliases.iter().any(|a| a.eq_ignore_ascii_case(&e.name)))
            {
                return;
            }
            e.handled = true;
            if e.permission_query {
                e.response = Some(permission.to_owned());
                return;
            }
            let mut command = Command {
                args: &e.args,
                is_server_console: e.sender_kind == raw::command_sender::SERVER_CONSOLE,
                sender: match (e.sender_kind, e.connection_id, e.player_incarnation) {
                    (
                        raw::command_sender::REMOTE_ADMIN | raw::command_sender::CLIENT_CONSOLE,
                        Some(conn),
                        incarnation,
                    ) if conn >= 0 && incarnation != 0 => Some((conn, incarnation)),
                    _ => None,
                },
                action: None,
            };
            let result = guarded(|| handler(&mut command)).and_then(|reply| {
                if let Some(action) = command.action {
                    outbox.send(&lifetime, Callback::Command(action))?;
                }
                Ok(reply)
            });
            e.response = Some(result.unwrap_or_else(|error| {
                outbox.failures.fetch_add(1, Ordering::Relaxed);
                error.to_string()
            }));
        })
    }
}
