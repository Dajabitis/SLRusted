//! Statically registered Rust event handlers for SLRusted.
//!
//! This is an in-process API for trusted Rust code. It does not load dynamic libraries,
//! isolate handlers, provide a stable binary ABI, or claim LabAPI event compatibility.
//! Event callbacks run synchronously and a panic propagates to the caller.
//! The separate damage_patch target orders typed stages and isolates unwinding callbacks.

#![forbid(unsafe_code)]

mod command_authorization;
pub mod damage_patch;
pub mod medkit_activation;
pub mod medkit_start_admission;
mod scp914_item_outcome;

pub use command_authorization::{
    PluginCommandQuery, StickyCommandClaim, StickyCommandError, StickyCommandOffer,
};
pub use scp914_item_outcome::{
    Scp914ItemOutcome, Scp914ItemOutput, Scp914ItemSetting, Scp914ItemSource,
};

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::fmt;
use std::sync::Weak;
use std::sync::atomic::{AtomicU64, Ordering};

/// An event whose default action can be suppressed by a handler.
pub trait Cancellable {
    fn cancel(&mut self);
    fn is_cancelled(&self) -> bool;
}

/// An opaque registration token. It is valid only for the bus that issued it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SubscriptionId {
    event_type: TypeId,
    id: u64,
}

/// An opaque lifetime group for removing all of one owner's subscriptions together.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SubscriptionGroup(u64);

/// No further listener identifiers can be assigned by this bus.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RegistrationExhausted;

impl fmt::Display for RegistrationExhausted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("event subscription identifiers exhausted")
    }
}

impl std::error::Error for RegistrationExhausted {}

type Callback = Box<dyn FnMut(&mut dyn Any) + Send + Sync>;
static NEXT_SUBSCRIPTION: AtomicU64 = AtomicU64::new(0);
static NEXT_GROUP: AtomicU64 = AtomicU64::new(0);

fn next_subscription(counter: &AtomicU64) -> Result<u64, RegistrationExhausted> {
    counter
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |value| {
            value.checked_add(1)
        })
        .map(|previous| previous + 1)
        .map_err(|_| RegistrationExhausted)
}

struct Subscription {
    id: u64,
    group: Option<SubscriptionGroup>,
    priority: i32,
    lifetime: Option<Weak<()>>,
    callback: Callback,
    sticky_command: Option<command_authorization::StickyOfferCallback>,
}

/// Type-directed event subscriptions. Removing a token preserves the order of the others.
#[derive(Default)]
pub struct EventBus {
    damage_patches: Option<std::sync::Arc<damage_patch::DamagePatches>>,
    medkit_policy: Option<std::sync::Arc<medkit_activation::MedkitPolicy>>,
    medkit_start_policy: Option<std::sync::Arc<medkit_start_admission::MedkitStartPolicy>>,
    handlers: HashMap<TypeId, Vec<Subscription>>,
}

impl fmt::Debug for EventBus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EventBus")
            .field("event_types", &self.handlers.len())
            .field(
                "subscriptions",
                &self.handlers.values().map(Vec::len).sum::<usize>(),
            )
            .finish()
    }
}

impl EventBus {
    /// Create an independent group for an owner's subscriptions.
    pub fn new_group(&self) -> Result<SubscriptionGroup, RegistrationExhausted> {
        next_subscription(&NEXT_GROUP).map(SubscriptionGroup)
    }

    /// Subscribe to an event type. A handler must be removed explicitly when no longer needed.
    pub fn subscribe<E: Any + Send>(
        &mut self,
        handler: impl FnMut(&mut E) + Send + Sync + 'static,
    ) -> Result<SubscriptionId, RegistrationExhausted> {
        self.subscribe_with_priority(None, 0, handler)
    }

    /// Higher priorities run first; registrations at the same priority keep their order.
    pub fn subscribe_with_priority<E: Any + Send>(
        &mut self,
        group: Option<SubscriptionGroup>,
        priority: i32,
        handler: impl FnMut(&mut E) + Send + Sync + 'static,
    ) -> Result<SubscriptionId, RegistrationExhausted> {
        self.subscribe_inner(group, priority, None, handler)
    }

    /// The handler expires when its owner drops the last strong lifetime token.
    pub fn subscribe_scoped<E: Any + Send>(
        &mut self,
        group: Option<SubscriptionGroup>,
        priority: i32,
        lifetime: Weak<()>,
        handler: impl FnMut(&mut E) + Send + Sync + 'static,
    ) -> Result<SubscriptionId, RegistrationExhausted> {
        self.subscribe_inner(group, priority, Some(lifetime), handler)
    }

    fn subscribe_inner<E: Any + Send>(
        &mut self,
        group: Option<SubscriptionGroup>,
        priority: i32,
        lifetime: Option<Weak<()>>,
        mut handler: impl FnMut(&mut E) + Send + Sync + 'static,
    ) -> Result<SubscriptionId, RegistrationExhausted> {
        // Repeated owner startup cannot accumulate subscriptions after previous owners stop.
        self.handlers.retain(|_, handlers| {
            handlers.retain(|handler| {
                handler
                    .lifetime
                    .as_ref()
                    .is_none_or(|life| life.strong_count() != 0)
            });
            !handlers.is_empty()
        });
        let id = next_subscription(&NEXT_SUBSCRIPTION)?;
        let event_type = TypeId::of::<E>();
        let handlers = self.handlers.entry(event_type).or_default();
        let index = handlers.partition_point(|existing| existing.priority >= priority);
        handlers.insert(
            index,
            Subscription {
                id,
                group,
                priority,
                lifetime,
                sticky_command: None,
                callback: Box::new(move |value| {
                    if let Some(event) = value.downcast_mut::<E>() {
                        handler(event);
                    }
                }),
            },
        );
        Ok(SubscriptionId { event_type, id })
    }

    /// Remove all subscriptions associated with a group, across event types.
    pub fn unsubscribe_group(&mut self, group: SubscriptionGroup) -> usize {
        let mut removed = 0;
        self.handlers.retain(|_, handlers| {
            let before = handlers.len();
            handlers.retain(|handler| handler.group != Some(group));
            removed += before - handlers.len();
            !handlers.is_empty()
        });
        removed
    }

    /// Remove a subscription previously created by this bus.
    pub fn unsubscribe(&mut self, token: SubscriptionId) -> bool {
        let Some(handlers) = self.handlers.get_mut(&token.event_type) else {
            return false;
        };
        let Some(index) = handlers.iter().position(|handler| handler.id == token.id) else {
            return false;
        };
        drop(handlers.remove(index));
        if handlers.is_empty() {
            self.handlers.remove(&token.event_type);
        }
        true
    }

    /// Whether any handler is registered for this type. Scoped handlers whose owner
    /// has died may still count until the next dispatch prunes them; callers use this
    /// only as a cheap pre-check before building event payloads.
    pub fn has_handlers<E: Any + Send>(&self) -> bool {
        self.handlers
            .get(&TypeId::of::<E>())
            .is_some_and(|handlers| !handlers.is_empty())
    }

    /// Dispatches in registration order and stops invoking further handlers as
    /// soon as `stop` returns true for the event (first-claim semantics).
    pub fn dispatch_first<E: Any + Send>(
        &mut self,
        event: &mut E,
        stop: impl Fn(&E) -> bool,
    ) -> usize {
        self.dispatch_inner(event, &stop)
    }

    /// Dispatch to all handlers for this type, even if an earlier handler cancelled the event.
    /// Returns the number of handlers actually invoked. A scoped handler whose owner disappears
    /// during this dispatch is skipped rather than called after its lifetime has ended.
    pub fn dispatch<E: Any + Send>(&mut self, event: &mut E) -> usize {
        self.dispatch_inner(event, &|_| false)
    }

    fn dispatch_inner<E: Any + Send>(
        &mut self,
        event: &mut E,
        stop: &impl Fn(&E) -> bool,
    ) -> usize {
        #[cfg(feature = "profiling")]
        let _span = sl_profiling::begin(sl_profiling::scopes::EVENT_DISPATCH);
        let Some(handlers) = self.handlers.get_mut(&TypeId::of::<E>()) else {
            return 0;
        };
        handlers.retain(|handler| {
            handler
                .lifetime
                .as_ref()
                .is_none_or(|life| life.strong_count() != 0)
        });
        let mut invoked = 0;
        for handler in handlers.iter_mut() {
            if handler
                .lifetime
                .as_ref()
                .is_some_and(|life| life.strong_count() == 0)
            {
                continue;
            }
            (handler.callback)(event);
            invoked += 1;
            if stop(event) {
                break;
            }
        }
        invoked
    }
}

/// A Mirror connection is about to be registered after transport acceptance.
///
/// This exposes a local connection identifier only; it is not a player/authentication event.
#[derive(Debug)]
pub struct ConnectionOpening {
    connection_id: i32,
    cancelled: bool,
}

impl ConnectionOpening {
    pub fn new(connection_id: i32) -> Self {
        Self {
            connection_id,
            cancelled: false,
        }
    }

    pub fn connection_id(&self) -> i32 {
        self.connection_id
    }
}

impl Cancellable for ConnectionOpening {
    fn cancel(&mut self) {
        self.cancelled = true;
    }

    fn is_cancelled(&self) -> bool {
        self.cancelled
    }
}

/// A Mirror connection was registered.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ConnectionOpened {
    pub connection_id: i32,
}

/// A previously registered Mirror connection was removed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ConnectionClosed {
    pub connection_id: i32,
}

/// A real player was added to the session (not necessarily authenticated yet).
/// `player_incarnation` distinguishes a reused connection ID from the same player.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PlayerAdded {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
}

/// A player is ready: after authentication online, or after creation in offline mode.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PlayerJoined {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
}

/// A previously added real player is about to be removed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PlayerLeaving {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
}

/// A role assignment completed on the owner thread, including same-role reassignments.
/// The identity is a copied event value, not a durable handle. Observational only.
/// `player_incarnation` is the Session player incarnation at commit time: a deferred
/// owner command must re-check it before acting, because connection IDs are reused
/// after disconnect and may then belong to a different player.
#[derive(Clone, Debug, PartialEq)]
pub struct RoleChangeCompleted {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub previous_role: i8,
    pub new_role: i8,
    pub spawn_flags: u8,
    pub player_incarnation: u64,
    /// Originating change reason (same string BeforeRoleChange carries).
    pub change_reason: String,
}

/// Copied identity for the committed SCP-049 conversion. Not a live handle.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ResurrectionPlayer {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub incarnation: u64,
}

/// A normal SCP-049 resurrection finished, after role and world changes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Scp049ResurrectionCompleted {
    pub doctor: ResurrectionPlayer,
    pub revived: ResurrectionPlayer,
}

/// Sender kinds for a plugin command attempt. Values cross to the managed host.
pub mod command_sender {
    pub const SERVER_CONSOLE: i32 = 0;
    pub const REMOTE_ADMIN: i32 = 1;
    pub const QUERY: i32 = 2;
    pub const CLIENT_CONSOLE: i32 = 3;
}

/// A built-in command miss offered to plugins on the owner thread, synchronously.
/// The first subscriber to set `handled` claims the command; `response` (bounded by
/// the host ABI buffer) is printed to the sender by the caller's normal reply path.
/// Built-in commands always win: plugins only see names the server does not have.
#[derive(Clone, Debug, Default)]
pub struct PluginCommandAttempt {
    /// Command name exactly as typed (case preserved; matching is the host's job).
    pub name: String,
    /// Arguments after the name, split by the caller's normal query splitter.
    pub args: Vec<String>,
    pub sender_kind: i32,
    pub connection_id: Option<i32>,
    /// Session player incarnation for player senders; 0 otherwise. Deferred work must
    /// re-check it before acting on a resolved player.
    pub player_incarnation: u64,
    /// Effective permission mask of the sender (console = all bits, player = group
    /// permissions masked by any ExecuteAs mask, query = handshake mask).
    pub permissions: u64,
    /// True for the preliminary permission-query dispatch: subscribers report the
    /// required permission name in `response` (handled = name claimed) and must not
    /// run the command. The execute dispatch that follows carries the final verdict.
    pub permission_query: bool,
    pub handled: bool,
    pub response: Option<String>,
}

/// A player died through the damage pipeline (after-only, death committed).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayerDied {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub attacker: Option<i32>,
    /// Attacker identity captured at death (0 fields when no attacker).
    pub attacker_net_id: u32,
    pub attacker_player_id: i32,
    pub attacker_incarnation: u64,
    pub kind_tag: u8,
    pub translation: u8,
    /// Final damage amount after BeforeDamage adjustments.
    pub damage: f32,
}

/// Health increased through the central health setter (admin/plugin heals and
/// the add-health funnels). Direct stat writes in some SCP/item handlers
/// bypass this event.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayerHealed {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    /// Actual health gained after clamping.
    pub amount: f32,
    pub health_after: f32,
}

/// An effect's intensity changed through the central effects store
/// (admin/plugin entry points, SCP/item applications, expiry, role resets).
#[derive(Clone, Debug, PartialEq)]
pub struct EffectStateChanged {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub effect_name: String,
    pub intensity: u8,
    pub enabled: bool,
}

/// A pickup transfer completed (after-only). `source`: 0 search, 1 locker,
/// 2 SCP-914 result, 3 escape reclaim. `pickup_net_id` is 0 when unknown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemPickedUp {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub serial: u32,
    pub item_type: i32,
    pub pickup_net_id: u32,
    pub from_locker: bool,
    pub source: i32,
}

/// An item left the inventory as a ground pickup (after-only).
/// `reason`: 0 voluntary, 1 thrown, 2 death, 3 disarmed, 4 admin disarm,
/// 5 role change, 6 armor swap, 7 capacity overflow, 8 SCP-914, 9 other.
/// `pickup_net_id` is 0 for release-without-spawn (SCP-914 upgrade).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemDropped {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub serial: u32,
    pub item_type: i32,
    pub pickup_net_id: u32,
    pub reason: i32,
}

/// The held item changed (after-only). Previous serial/type are 0/-1 for empty hands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemSelected {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub previous_serial: u32,
    pub previous_type: i32,
    pub serial: u32,
    pub item_type: i32,
}

/// An item was destroyed without a pickup (after-only).
/// `cause`: 0 consumed (use completed), 1 admin remove, 2 strip,
/// 3 loadout reset, 4 custom item destroy.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemRemoved {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub serial: u32,
    pub item_type: i32,
    pub cause: i32,
}

macro_rules! item_use_event {
    ($name:ident, $doc:literal) => {
        #[doc = $doc]
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub struct $name {
            pub connection_id: i32,
            pub net_id: u32,
            pub player_id: i32,
            pub player_incarnation: u64,
            pub serial: u32,
            pub item_type: i32,
        }
    };
}
item_use_event!(ItemUseStarted, "A usable item's use started (after-only).");
item_use_event!(
    ItemUseActivated,
    "A usable item activated (its effect applied; consumption may still follow)."
);
/// The authoritative custom instance at completion, before a consumable is destroyed.
/// Never infer identity from the serial after the fact: it may already be reused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConsumedCustomItem {
    pub type_id: String,
    pub type_generation: u64,
    pub generation: u64,
    pub state: String,
}

/// A usable item's use completed (consumed or finished normally).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemUseCompleted {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub serial: u32,
    pub item_type: i32,
    pub custom: Option<ConsumedCustomItem>,
}

item_use_event!(
    ItemUseCancelled,
    "A usable item's use was cancelled/interrupted before completion."
);

/// The existing held firearm ADS target changed during a committed equip update.
/// A holster, drop or role teardown is a separate lifecycle, not an ADS edge.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FirearmAdsChanged {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub serial: u16,
    pub item_type: i32,
    pub aimed: bool,
}

/// A firearm shot was committed (after-only; ammo already spent, hitreg follows).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShotFired {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub serial: u32,
    pub item_type: i32,
    pub ammo_type: i32,
    pub bullets: i32,
}

/// A firearm's attachment code changed (after-only; validated code applied).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AttachmentChanged {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub serial: u32,
    pub item_type: i32,
    pub old_code: u32,
    pub new_code: u32,
}

macro_rules! reload_event {
    ($name:ident, $doc:literal) => {
        #[doc = $doc]
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub struct $name {
            pub connection_id: i32,
            pub net_id: u32,
            pub player_id: i32,
            pub player_incarnation: u64,
            pub serial: u32,
            pub item_type: i32,
            pub unloading: bool,
        }
    };
}
reload_event!(
    ReloadStarted,
    "A firearm reload/unload started (after-only)."
);
reload_event!(
    ReloadCompleted,
    "A firearm reload/unload completed (after-only)."
);
reload_event!(
    ReloadCancelled,
    "A firearm reload/unload was cancelled (after-only)."
);

/// A door interaction actually toggled the door (after-only).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DoorInteracted {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub door_net_id: u32,
    pub collider_id: i32,
    pub opened: bool,
}

/// An elevator was used successfully (after-only).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElevatorUsed {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub elevator_net_id: u32,
    pub collider_id: i32,
}

/// A locker chamber toggled (after-only).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LockerToggled {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub locker_net_id: u32,
    pub chamber: u32,
    pub collider_id: i32,
    pub opened: bool,
}

/// One live scene entered the lobby (after-only).
/// This does not represent a player joining or the round starting.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WaitingForPlayersEntered {
    /// Process-local identity of the committed scene, not a live handle.
    pub scene_id: u64,
}

/// A plugin command as the Remote Admin suggestions show it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PluginCommandInfo {
    pub name: String,
    pub aliases: Vec<String>,
    pub description: String,
    /// `IUsageProvider.Usage`: one entry per argument.
    pub usage: Option<Vec<String>>,
}

/// The server is about to send a player the Remote Admin command list; subscribers add theirs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommandListRequested {
    pub commands: Vec<PluginCommandInfo>,
}

/// A round started and its initial roles were assigned (after-only).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoundStarted {
    pub players_spawned: i32,
}

/// A round finished with a winner (after-only). `winner` is the
/// `RoundSummary.LeadingTeam` wire value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoundEnded {
    pub winner: i32,
}

/// A respawn wave executed (after-only). `wave` is the primary wave value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaveSpawned {
    pub wave: i32,
    pub spawned: i32,
}

/// The warhead detonation countdown started (after-only).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WarheadStarted {
    pub automatic: bool,
}

/// The warhead detonated (after-only).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WarheadDetonated;

/// An SCP role ability was invoked (after-only; payload parsed, before the
/// role's handler runs). `ability_index` is the subroutine index for the role.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AbilityUsed {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub role: i32,
    pub ability_index: i32,
}

/// A generator's activation started via its switch (after-only).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GeneratorStarted {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub generator_net_id: u32,
}

/// A generator reached the engaged state (after-only). The actor fields are
/// the activating player when one is known; `connection_id` is -1 and the
/// other identity fields are zero when the engagement had no recorded actor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GeneratorEngaged {
    pub generator_net_id: u32,
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
}

/// A Tesla gate's windup completed against the target captured at trigger
/// time (after-only). The target may have left the lethal radius or died
/// during the windup; the lethal damage itself still arrives (or not)
/// through the client's hit message.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TeslaShocked {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub tesla_gate_net_id: u32,
}

/// The decontamination controller crossed a phase boundary (after-only).
/// `phase_index` is the configured phase index; `elapsed` is the controller
/// elapsed time in seconds at the boundary.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DecontaminationPhaseChanged {
    pub phase_index: i32,
    pub elapsed: f32,
}

/// A player escaped through a surface exit and the escape role change
/// committed (after-only; dispatched at update end, after the escape
/// transition's RoleChangeCompleted). `scenario` is the `Scenario` wire value
/// (1 ClassD, 2 CuffedClassD, 3 Scientist, 4 CuffedScientist); `new_role`
/// is the committed escape role id.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayerEscaped {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub scenario: i32,
    pub new_role: i32,
}

/// A player's position was overridden through the central teleport funnel
/// (after-only). Spawn placement is not a teleport. Pocket-dimension and
/// SCP-914 moves share the funnel, so they raise this event too (before
/// their specific events, in queue order).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayerTeleported {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub from: [f32; 3],
    pub to: [f32; 3],
}

/// A player interacted with an admin toy (after-only). `destroyed` is true
/// when the interaction removed the toy; `permitted` mirrors the toy's
/// interaction permission state for the player.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AdminToyInteracted {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub toy_net_id: u32,
    pub collider_id: i32,
    pub permitted: bool,
    pub destroyed: bool,
}

/// A landline phone was used (after-only). `state` is the phone state after
/// the interaction (`LandlinePhone.PhoneState` wire value).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LandlineUsed {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub phone_net_id: u32,
    pub state: i32,
}

/// A victim was captured into SCP-106's pocket dimension (after-only). The
/// attacker identity fields are the capturing SCP-106 when one is known;
/// `attacker_connection_id` is -1 and the rest zero otherwise.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PocketDimensionCaptured {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub attacker_connection_id: i32,
    pub attacker_net_id: u32,
    pub attacker_player_id: i32,
    pub attacker_incarnation: u64,
}

/// A captive escaped the pocket dimension back to the facility (after-only).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PocketDimensionEscaped {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
}

/// A captive's escape failed: pocket decay killed them (after-only; the
/// death itself also raises PlayerDied).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PocketDimensionFailed {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
}

/// A human started speaking through the intercom (after-only).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IntercomUsageStarted {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
}

/// Intercom usage ended (after-only; no single subject).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IntercomUsageEnded;

/// SCP-914's cycle began (after-only). `setting` is the knob setting the
/// cycle runs at (0 Rough .. 4 VeryFine).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scp914Activated {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub setting: i32,
}

/// A throwable projectile was spawned from a player's throw (after-only).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThrowableThrown {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub serial: u32,
    pub item_type: i32,
    pub projectile_net_id: u32,
    pub full: bool,
    pub cooked: bool,
}

/// The warhead countdown was cancelled (after-only). The actor identity
/// fields are the cancelling player when the cancel came from a panel;
/// `connection_id` is -1 and the rest zero for administrative cancels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WarheadCancelled {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
}

/// A player was handcuffed (disarmed) by another player (after-only). The
/// identity fields are the victim; the attacker fields are the cuffing
/// player when resolvable at dispatch (`attacker_connection_id` -1 when not).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayerHandcuffed {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub attacker_connection_id: i32,
    pub attacker_net_id: u32,
    pub attacker_player_id: i32,
    pub attacker_incarnation: u64,
}

/// Why handcuffs were removed (`PlayerHandcuffsRemoved.cause` wire values).
pub mod handcuffs_removed_cause {
    /// The target released by the owner/another player request.
    pub const VOLUNTARY_RELEASE: i32 = 0;
    /// Custody conditions lapsed (owner distance/weapon/faction checks).
    pub const CUSTODY_LAPSED: i32 = 1;
    /// The target's role changed (including death).
    pub const ROLE_CHANGED: i32 = 2;
    /// The cuffing owner disconnected.
    pub const OWNER_DISCONNECTED: i32 = 3;
    /// An administrative release/re-disarm command.
    pub const ADMIN_RELEASE: i32 = 4;
}

/// A player's handcuffs were removed (after-only). `cause` is a
/// `handcuffs_removed_cause` value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayerHandcuffsRemoved {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub cause: i32,
}

/// A CASSIE announcement was queued (after-only). For SCP-termination
/// announcements `content` is empty at queue time (the translated line is
/// built at playback); `subtitles_mode` is the `CassieTtsPayload` mode.
#[derive(Clone, Debug, PartialEq)]
pub struct CassieAnnouncementQueued {
    pub content: String,
    pub background: bool,
    pub subtitles_mode: i32,
    pub priority: f32,
}

/// A spectator's selected target changed (after-only; client-driven
/// selections only, automatic resets are silent). The new-target identity
/// fields are zeroed when the selection has no resolvable target player.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpectatingTargetChanged {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub previous_target_net_id: u32,
    pub new_target_net_id: u32,
    pub new_target_connection_id: i32,
    pub new_target_player_id: i32,
    pub new_target_incarnation: u64,
    /// Previous target identity when recorded (`previous_target_connection_id`
    /// -1 and the rest zero when there was no previous target or it is gone).
    pub previous_target_connection_id: i32,
    pub previous_target_player_id: i32,
    pub previous_target_incarnation: u64,
}

/// A carried radio's enabled/range state changed (after-only).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RadioToggled {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub serial: u32,
    pub enabled: bool,
    pub range: i32,
}

/// The warhead room lever was toggled (after-only).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WarheadLeverToggled {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub panel_net_id: u32,
    pub enabled: bool,
}

/// A generator's door was unlocked (after-only; locked -> unlocked transition).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GeneratorUnlocked {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub generator_net_id: u32,
}

/// A generator's door toggled open/closed (after-only).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GeneratorDoorToggled {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub generator_net_id: u32,
    pub opened: bool,
}

/// A started generator activation was stopped before engagement (after-only),
/// either by toggling the switch off or by the cancel button.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GeneratorActivationStopped {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub generator_net_id: u32,
    pub via_cancel_button: bool,
}

/// A player's transmitting voice channel changed (after-only, edge-triggered
/// per voice frame; resuming speech after an idle gap re-fires even on the
/// same channel). `channel` is the `VoiceChatChannel` wire value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VoiceChannelChanged {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub channel: i32,
}

/// A player's voice mute flags changed (after-only).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MuteFlagsChanged {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub flags: i32,
}

/// A round restart was requested (after-only; queued exactly once per
/// session — auto and administrative requests dedupe — and delivered by the
/// pending drain). `automatic` is true for end-of-round auto-restarts,
/// false for administrative requests.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoundRestartRequested {
    pub automatic: bool,
}

/// The replacement round world was built (after-only; delivered by the new
/// session's first drain, after the scene is installed).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoundRestarted;

/// SCP-914's knob setting changed (after-only).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scp914KnobChanged {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub previous: i32,
    pub current: i32,
}

/// A throwable projectile detonated (after-only). The attacker identity
/// fields are the projectile owner when resolvable at dispatch
/// (`attacker_connection_id` -1 when not).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GrenadeExploded {
    pub attacker_connection_id: i32,
    pub attacker_net_id: u32,
    pub attacker_player_id: i32,
    pub attacker_incarnation: u64,
    pub position: [f32; 3],
}

/// A Jailbird swing resolved (after-only). `damage` is the melee damage
/// dealt by this swing (0 on a miss).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JailbirdAttacked {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub serial: u32,
    pub charged: bool,
    pub hit_player: bool,
    pub damage: f32,
}

/// A Jailbird detonated from accumulated wear (after-only).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JailbirdExploded {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub serial: u32,
}

/// An SCP-914 cycle finished processing its contents (after-only). The
/// identity fields are the activating player when resolvable at dispatch
/// (`connection_id` -1 when the activator is gone or unknown); `setting` is
/// the knob setting and `mode` the processing mode wire value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scp914CycleCompleted {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub setting: i32,
    pub mode: i32,
}

/// A warhead activation panel was unlocked by a keycard swipe (after-only).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WarheadPanelUnlocked {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub panel_net_id: u32,
}

/// A player began transmitting voice after being silent (after-only,
/// edge-triggered at transmission start, including resumption after an idle gap).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VoiceStartedTransmitting {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
}

/// A firearm was triggered with no live round to fire (after-only; the
/// dry-fire click played, no shot was committed). Shotguns emit one per dry
/// barrel; on a mixed pull the DryFired events follow the aggregated
/// ShotFired for that pull.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DryFired {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub serial: u32,
    pub item_type: i32,
}

/// A Micro-HID detonated from overcharge (after-only).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MicroHidExploded {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub serial: u32,
}

/// A Micro-HID wound down from its cycle (after-only). `readiness` is the
/// wind-up progress at wind-down (0..1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MicroHidWindDown {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub serial: u32,
    pub readiness: f32,
}

/// Why a custom effect instance ended (`CustomEffectRemoved.cause` wire values).
pub mod custom_effect_removed_cause {
    /// Removed manually through the plugin API.
    pub const MANUAL: i32 = 0;
    /// Its duration elapsed.
    pub const EXPIRED: i32 = 1;
    /// The holder's role changed (including death).
    pub const ROLE_CHANGED: i32 = 2;
    /// The holder disconnected.
    pub const DISCONNECTED: i32 = 3;
    /// The owning plugin unloaded/reloaded (or its registration was removed).
    pub const OWNER_UNLOADED: i32 = 4;
    /// The server replaced the round's Session, retaining registered types.
    pub const ROUND_RESTARTED: i32 = 5;
}

/// A custom effect application was proposed (before-only, cancellable).
/// Handlers may adjust `intensity`/`duration`/`heal_per_sec` (revalidated
/// by the host after dispatch) or cancel the application.
#[derive(Clone, Debug, PartialEq)]
pub struct BeforeCustomEffectApplied {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub type_id: String,
    pub intensity: f32,
    pub duration: f32,
    pub heal_per_sec: f32,
    cancelled: bool,
}

impl BeforeCustomEffectApplied {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        connection_id: i32,
        net_id: u32,
        player_id: i32,
        player_incarnation: u64,
        type_id: String,
        intensity: f32,
        duration: f32,
        heal_per_sec: f32,
    ) -> Self {
        Self {
            connection_id,
            net_id,
            player_id,
            player_incarnation,
            type_id,
            intensity,
            duration,
            heal_per_sec,
            cancelled: false,
        }
    }
}

impl Cancellable for BeforeCustomEffectApplied {
    fn cancel(&mut self) {
        self.cancelled = true;
    }
    fn is_cancelled(&self) -> bool {
        self.cancelled
    }
}

/// A custom effect was applied to a player (after-only).
#[derive(Clone, Debug, PartialEq)]
pub struct CustomEffectApplied {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub type_id: String,
    pub instance_generation: u64,
    pub intensity: f32,
    pub duration: f32,
}

/// A custom effect instance ended (after-only). `cause` is a
/// `custom_effect_removed_cause` value.
#[derive(Clone, Debug, PartialEq)]
pub struct CustomEffectRemoved {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub type_id: String,
    pub instance_generation: u64,
    pub cause: i32,
}

/// A custom effect ticked (after-only, at the type's tick interval; only
/// dispatched while subscribers are interested).
#[derive(Clone, Debug, PartialEq)]
pub struct CustomEffectTicked {
    pub connection_id: i32,
    pub net_id: u32,
    pub player_id: i32,
    pub player_incarnation: u64,
    pub type_id: String,
    pub instance_generation: u64,
    pub intensity: f32,
    pub remaining: f32,
}

/// Stable subscription-event identifiers for tooling and future compatibility
/// layers (auto-porting between EXILED/LabAPI-style APIs and SLForge).
/// Append-only contract: never renumber or reuse a value; the C# mirror is
/// `SLForge.SDK.Events.EventKind` with identical discriminants.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EventKind {
    RoleChanged = 1,
    PlayerAdded = 2,
    PlayerJoined = 3,
    PlayerLeaving = 4,
    BeforeDamage = 5,
    BeforeRoleChange = 6,
    PlayerDied = 7,
    PlayerHealed = 8,
    EffectStateChanged = 9,
    ConnectionOpening = 10,
    ConnectionOpened = 11,
    ConnectionClosed = 12,
    ItemPickedUp = 13,
    ItemDropped = 14,
    ItemSelected = 15,
    ItemRemoved = 16,
    ItemUseStarted = 17,
    ItemUseActivated = 18,
    ItemUseCompleted = 19,
    ItemUseCancelled = 20,
    ShotFired = 21,
    AttachmentChanged = 22,
    ReloadStarted = 23,
    ReloadCompleted = 24,
    ReloadCancelled = 25,
    DoorInteracted = 26,
    ElevatorUsed = 27,
    LockerToggled = 28,
    RoundStarted = 29,
    RoundEnded = 30,
    WaveSpawned = 31,
    WarheadStarted = 32,
    WarheadDetonated = 33,
    AbilityUsed = 34,
    GeneratorStarted = 35,
    GeneratorEngaged = 36,
    TeslaShocked = 37,
    DecontaminationPhaseChanged = 38,
    PlayerEscaped = 39,
    PlayerTeleported = 40,
    AdminToyInteracted = 41,
    LandlineUsed = 42,
    PocketDimensionCaptured = 43,
    PocketDimensionEscaped = 44,
    PocketDimensionFailed = 45,
    IntercomUsageStarted = 46,
    IntercomUsageEnded = 47,
    Scp914Activated = 48,
    ThrowableThrown = 49,
    WarheadCancelled = 50,
    PlayerHandcuffed = 51,
    PlayerHandcuffsRemoved = 52,
    CassieAnnouncementQueued = 53,
    SpectatingTargetChanged = 54,
    RadioToggled = 55,
    WarheadLeverToggled = 56,
    GeneratorUnlocked = 57,
    GeneratorDoorToggled = 58,
    GeneratorActivationStopped = 59,
    VoiceChannelChanged = 60,
    MuteFlagsChanged = 61,
    RoundRestartRequested = 62,
    RoundRestarted = 63,
    Scp914KnobChanged = 64,
    GrenadeExploded = 65,
    JailbirdAttacked = 66,
    JailbirdExploded = 67,
    Scp914CycleCompleted = 68,
    WarheadPanelUnlocked = 69,
    VoiceStartedTransmitting = 70,
    DryFired = 71,
    MicroHidExploded = 72,
    MicroHidWindDown = 73,
    BeforeCustomEffectApplied = 74,
    CustomEffectApplied = 75,
    CustomEffectRemoved = 76,
    CustomEffectTicked = 77,
    AfterDamage = 78,
}

impl EventKind {
    /// Every assigned kind, in discriminant order.
    pub const ALL: [EventKind; 78] = [
        EventKind::RoleChanged,
        EventKind::PlayerAdded,
        EventKind::PlayerJoined,
        EventKind::PlayerLeaving,
        EventKind::BeforeDamage,
        EventKind::BeforeRoleChange,
        EventKind::PlayerDied,
        EventKind::PlayerHealed,
        EventKind::EffectStateChanged,
        EventKind::ConnectionOpening,
        EventKind::ConnectionOpened,
        EventKind::ConnectionClosed,
        EventKind::ItemPickedUp,
        EventKind::ItemDropped,
        EventKind::ItemSelected,
        EventKind::ItemRemoved,
        EventKind::ItemUseStarted,
        EventKind::ItemUseActivated,
        EventKind::ItemUseCompleted,
        EventKind::ItemUseCancelled,
        EventKind::ShotFired,
        EventKind::AttachmentChanged,
        EventKind::ReloadStarted,
        EventKind::ReloadCompleted,
        EventKind::ReloadCancelled,
        EventKind::DoorInteracted,
        EventKind::ElevatorUsed,
        EventKind::LockerToggled,
        EventKind::RoundStarted,
        EventKind::RoundEnded,
        EventKind::WaveSpawned,
        EventKind::WarheadStarted,
        EventKind::WarheadDetonated,
        EventKind::AbilityUsed,
        EventKind::GeneratorStarted,
        EventKind::GeneratorEngaged,
        EventKind::TeslaShocked,
        EventKind::DecontaminationPhaseChanged,
        EventKind::PlayerEscaped,
        EventKind::PlayerTeleported,
        EventKind::AdminToyInteracted,
        EventKind::LandlineUsed,
        EventKind::PocketDimensionCaptured,
        EventKind::PocketDimensionEscaped,
        EventKind::PocketDimensionFailed,
        EventKind::IntercomUsageStarted,
        EventKind::IntercomUsageEnded,
        EventKind::Scp914Activated,
        EventKind::ThrowableThrown,
        EventKind::WarheadCancelled,
        EventKind::PlayerHandcuffed,
        EventKind::PlayerHandcuffsRemoved,
        EventKind::CassieAnnouncementQueued,
        EventKind::SpectatingTargetChanged,
        EventKind::RadioToggled,
        EventKind::WarheadLeverToggled,
        EventKind::GeneratorUnlocked,
        EventKind::GeneratorDoorToggled,
        EventKind::GeneratorActivationStopped,
        EventKind::VoiceChannelChanged,
        EventKind::MuteFlagsChanged,
        EventKind::RoundRestartRequested,
        EventKind::RoundRestarted,
        EventKind::Scp914KnobChanged,
        EventKind::GrenadeExploded,
        EventKind::JailbirdAttacked,
        EventKind::JailbirdExploded,
        EventKind::Scp914CycleCompleted,
        EventKind::WarheadPanelUnlocked,
        EventKind::VoiceStartedTransmitting,
        EventKind::DryFired,
        EventKind::MicroHidExploded,
        EventKind::MicroHidWindDown,
        EventKind::BeforeCustomEffectApplied,
        EventKind::CustomEffectApplied,
        EventKind::CustomEffectRemoved,
        EventKind::CustomEffectTicked,
        EventKind::AfterDamage,
    ];

    /// The stable discriminant.
    pub const fn id(self) -> u32 {
        self as u32
    }

    /// The canonical SLForge subscription name (matches `IPluginEvents`).
    pub const fn name(self) -> &'static str {
        match self {
            EventKind::RoleChanged => "RoleChanged",
            EventKind::PlayerAdded => "PlayerAdded",
            EventKind::PlayerJoined => "PlayerJoined",
            EventKind::PlayerLeaving => "PlayerLeaving",
            EventKind::BeforeDamage => "BeforeDamage",
            EventKind::BeforeRoleChange => "BeforeRoleChange",
            EventKind::PlayerDied => "PlayerDied",
            EventKind::PlayerHealed => "PlayerHealed",
            EventKind::EffectStateChanged => "EffectStateChanged",
            EventKind::ConnectionOpening => "ConnectionOpening",
            EventKind::ConnectionOpened => "ConnectionOpened",
            EventKind::ConnectionClosed => "ConnectionClosed",
            EventKind::ItemPickedUp => "ItemPickedUp",
            EventKind::ItemDropped => "ItemDropped",
            EventKind::ItemSelected => "ItemSelected",
            EventKind::ItemRemoved => "ItemRemoved",
            EventKind::ItemUseStarted => "ItemUseStarted",
            EventKind::ItemUseActivated => "ItemUseActivated",
            EventKind::ItemUseCompleted => "ItemUseCompleted",
            EventKind::ItemUseCancelled => "ItemUseCancelled",
            EventKind::ShotFired => "ShotFired",
            EventKind::AttachmentChanged => "AttachmentChanged",
            EventKind::ReloadStarted => "ReloadStarted",
            EventKind::ReloadCompleted => "ReloadCompleted",
            EventKind::ReloadCancelled => "ReloadCancelled",
            EventKind::DoorInteracted => "DoorInteracted",
            EventKind::ElevatorUsed => "ElevatorUsed",
            EventKind::LockerToggled => "LockerToggled",
            EventKind::RoundStarted => "RoundStarted",
            EventKind::RoundEnded => "RoundEnded",
            EventKind::WaveSpawned => "WaveSpawned",
            EventKind::WarheadStarted => "WarheadStarted",
            EventKind::WarheadDetonated => "WarheadDetonated",
            EventKind::AbilityUsed => "AbilityUsed",
            EventKind::GeneratorStarted => "GeneratorStarted",
            EventKind::GeneratorEngaged => "GeneratorEngaged",
            EventKind::TeslaShocked => "TeslaShocked",
            EventKind::DecontaminationPhaseChanged => "DecontaminationPhaseChanged",
            EventKind::PlayerEscaped => "PlayerEscaped",
            EventKind::PlayerTeleported => "PlayerTeleported",
            EventKind::AdminToyInteracted => "AdminToyInteracted",
            EventKind::LandlineUsed => "LandlineUsed",
            EventKind::PocketDimensionCaptured => "PocketDimensionCaptured",
            EventKind::PocketDimensionEscaped => "PocketDimensionEscaped",
            EventKind::PocketDimensionFailed => "PocketDimensionFailed",
            EventKind::IntercomUsageStarted => "IntercomUsageStarted",
            EventKind::IntercomUsageEnded => "IntercomUsageEnded",
            EventKind::Scp914Activated => "Scp914Activated",
            EventKind::ThrowableThrown => "ThrowableThrown",
            EventKind::WarheadCancelled => "WarheadCancelled",
            EventKind::PlayerHandcuffed => "PlayerHandcuffed",
            EventKind::PlayerHandcuffsRemoved => "PlayerHandcuffsRemoved",
            EventKind::CassieAnnouncementQueued => "CassieAnnouncementQueued",
            EventKind::SpectatingTargetChanged => "SpectatingTargetChanged",
            EventKind::RadioToggled => "RadioToggled",
            EventKind::WarheadLeverToggled => "WarheadLeverToggled",
            EventKind::GeneratorUnlocked => "GeneratorUnlocked",
            EventKind::GeneratorDoorToggled => "GeneratorDoorToggled",
            EventKind::GeneratorActivationStopped => "GeneratorActivationStopped",
            EventKind::VoiceChannelChanged => "VoiceChannelChanged",
            EventKind::MuteFlagsChanged => "MuteFlagsChanged",
            EventKind::RoundRestartRequested => "RoundRestartRequested",
            EventKind::RoundRestarted => "RoundRestarted",
            EventKind::Scp914KnobChanged => "Scp914KnobChanged",
            EventKind::GrenadeExploded => "GrenadeExploded",
            EventKind::JailbirdAttacked => "JailbirdAttacked",
            EventKind::JailbirdExploded => "JailbirdExploded",
            EventKind::Scp914CycleCompleted => "Scp914CycleCompleted",
            EventKind::WarheadPanelUnlocked => "WarheadPanelUnlocked",
            EventKind::VoiceStartedTransmitting => "VoiceStartedTransmitting",
            EventKind::DryFired => "DryFired",
            EventKind::MicroHidExploded => "MicroHidExploded",
            EventKind::MicroHidWindDown => "MicroHidWindDown",
            EventKind::BeforeCustomEffectApplied => "BeforeCustomEffectApplied",
            EventKind::CustomEffectApplied => "CustomEffectApplied",
            EventKind::CustomEffectRemoved => "CustomEffectRemoved",
            EventKind::CustomEffectTicked => "CustomEffectTicked",
            EventKind::AfterDamage => "AfterDamage",
        }
    }
}

/// A stock facility audio log began a new playback (after-only).
/// This does not fire for late-join playback synchronization.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioLogPlaybackStarted {
    /// The audio log's network ID is scoped to the current facility.
    pub audio_log_net_id: u32,
}

/// Lists plugin command names for help rendering. Subscribers fill `names`.
#[derive(Clone, Debug, Default)]
pub struct PluginCommandListRequest {
    pub names: Vec<String>,
}

/// Maximum replacement accepted from a plugin. This is an API safety bound, not a game constant.
pub const MAX_PLUGIN_DAMAGE: f32 = 1_000_000.0;

/// A damage attempt after server-side protection and initial modifiers, before application.
/// Connection IDs are local identifiers and must not be retained as player handles.
#[derive(Debug)]
pub struct BeforeDamage {
    victim: i32,
    attacker: Option<i32>,
    damage: f32,
    cancelled: bool,
    damage_id: u64,
    kind_tag: u8,
    translation: u8,
    attacker_net_id: u32,
    attacker_player_id: i32,
    attacker_incarnation: u64,
    victim_net_id: u32,
    victim_player_id: i32,
    victim_incarnation: u64,
    victim_role: i8,
    victim_is_scp: bool,
    victim_god_mode: bool,
}

impl BeforeDamage {
    pub fn new(victim: i32, attacker: Option<i32>, damage: f32) -> Self {
        Self {
            victim,
            attacker,
            damage,
            cancelled: false,
            damage_id: 0,
            kind_tag: 0,
            translation: 0,
            attacker_net_id: 0,
            attacker_player_id: 0,
            attacker_incarnation: 0,
            victim_net_id: 0,
            victim_player_id: 0,
            victim_incarnation: 0,
            victim_role: -1,
            victim_is_scp: false,
            victim_god_mode: false,
        }
    }

    /// Immutable context for synchronous decisions; handlers must not re-enter the world.
    pub fn with_victim_state(mut self, role: i8, is_scp: bool, god_mode: bool) -> Self {
        self.victim_role = role;
        self.victim_is_scp = is_scp;
        self.victim_god_mode = god_mode;
        self
    }

    #[inline(always)]
    pub fn victim_role(&self) -> i8 {
        self.victim_role
    }
    #[inline(always)]
    pub fn victim_is_scp(&self) -> bool {
        self.victim_is_scp
    }
    #[inline(always)]
    pub fn victim_is_god_mode(&self) -> bool {
        self.victim_god_mode
    }

    /// Attaches the unique, non-zero admission id used to correlate this attempt with
    /// its native post-commit <see cref="AfterDamage"/> event. Zero means "not issued"
    /// (direct test construction); a real session issues a fresh id at admission.
    pub fn with_damage_id(mut self, damage_id: u64) -> Self {
        self.damage_id = damage_id;
        self
    }

    /// Unique admission id for this damage attempt; preserved across cancel/commit.
    pub fn damage_id(&self) -> u64 {
        self.damage_id
    }

    /// Sets the victim identity captured at dispatch (0 fields = not captured).
    pub fn with_victim_identity(mut self, net_id: u32, player_id: i32, incarnation: u64) -> Self {
        self.victim_net_id = net_id;
        self.victim_player_id = player_id;
        self.victim_incarnation = incarnation;
        self
    }

    #[inline(always)]
    pub fn victim_net_id(&self) -> u32 {
        self.victim_net_id
    }

    #[inline(always)]
    pub fn victim_player_id(&self) -> i32 {
        self.victim_player_id
    }

    #[inline(always)]
    pub fn victim_incarnation(&self) -> u64 {
        self.victim_incarnation
    }

    /// Sets the attacker identity captured at dispatch (0 fields = not captured).
    pub fn with_attacker_identity(mut self, net_id: u32, player_id: i32, incarnation: u64) -> Self {
        self.attacker_net_id = net_id;
        self.attacker_player_id = player_id;
        self.attacker_incarnation = incarnation;
        self
    }

    pub fn attacker_net_id(&self) -> u32 {
        self.attacker_net_id
    }

    pub fn attacker_player_id(&self) -> i32 {
        self.attacker_player_id
    }

    pub fn attacker_incarnation(&self) -> u64 {
        self.attacker_incarnation
    }

    /// Sets the plugin-facing damage kind tag and translation (see DamageHandler::plugin_tag).
    pub fn with_kind(mut self, kind_tag: u8, translation: u8) -> Self {
        self.kind_tag = kind_tag;
        self.translation = translation;
        self
    }

    pub fn kind_tag(&self) -> u8 {
        self.kind_tag
    }

    pub fn translation(&self) -> u8 {
        self.translation
    }

    #[inline(always)]
    pub fn victim(&self) -> i32 {
        self.victim
    }

    pub fn attacker(&self) -> Option<i32> {
        self.attacker
    }

    /// The incoming amount may be a special server sentinel; only ordinary finite,
    /// nonnegative damage can be substituted by handlers.
    #[inline(always)]
    pub fn damage(&self) -> f32 {
        self.damage
    }

    /// Reject invalid replacements without changing the current amount.
    pub fn set_damage(&mut self, damage: f32) -> bool {
        if !damage.is_finite() || !(0.0..=MAX_PLUGIN_DAMAGE).contains(&damage) {
            return false;
        }
        self.damage = damage;
        true
    }
}

impl Cancellable for BeforeDamage {
    fn cancel(&mut self) {
        self.cancelled = true;
    }
    #[inline(always)]
    fn is_cancelled(&self) -> bool {
        self.cancelled
    }
}

/// Authoritative post-commit damage snapshot (after-only). Dispatched exactly once
/// after the real native health commit (including a fatal commit), never on a
/// cancelled, saved, rejected or no-op attempt. Handlers cannot change the outcome.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AfterDamage {
    /// Unique non-zero admission id issued for the matching BeforeDamage attempt and
    /// preserved across cancel/commit. Correlates the pre and post events.
    pub damage_id: u64,
    pub victim: i32,
    pub victim_net_id: u32,
    pub victim_player_id: i32,
    pub victim_incarnation: u64,
    pub attacker: Option<i32>,
    /// Attacker identity captured at admission (0 fields when no attacker).
    pub attacker_net_id: u32,
    pub attacker_player_id: i32,
    pub attacker_incarnation: u64,
    pub kind_tag: u8,
    pub translation: u8,
    /// Damage value at native admission: after native pre-processing, before any
    /// plugin <see cref="BeforeDamage"/> adjustment. This is the input to the attempt;
    /// the committed result is <see cref="applied_amount"/>.
    pub original_amount: f32,
    /// Authoritative amount actually removed from health + hume shield by the commit.
    pub applied_amount: f32,
    /// Per-victim count of accepted damage commits, incremented exactly at commit.
    pub victim_revision: u64,
    /// True when the accepted commit killed the victim (the Death outcome).
    pub killed: bool,
}

/// A role assignment about to commit, before any teardown of the old role.
/// Handlers may cancel it or replace the new role / spawn flags; the caller
/// re-validates the replacement (supported role, availability gates) and
/// treats an invalid replacement as a cancellation. Fires for every
/// cancellable role change path (round start, respawn, escape, admin/plugin)
/// when subscribed — cancelling during round-start assignment is the plugin's
/// explicit choice, exactly as in EXILED's ChangingRole. The death ->
/// Spectator transition never fires it (ragdoll/drops are already committed).
#[derive(Debug)]
pub struct BeforeRoleChange {
    connection_id: i32,
    net_id: u32,
    player_id: i32,
    player_incarnation: u64,
    previous_role: i8,
    new_role: i8,
    spawn_flags: u8,
    change_reason: String,
    cancelled: bool,
}

impl BeforeRoleChange {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        connection_id: i32,
        net_id: u32,
        player_id: i32,
        player_incarnation: u64,
        previous_role: i8,
        new_role: i8,
        spawn_flags: u8,
        change_reason: String,
    ) -> Self {
        Self {
            connection_id,
            net_id,
            player_id,
            player_incarnation,
            previous_role,
            new_role,
            spawn_flags,
            change_reason,
            cancelled: false,
        }
    }

    pub fn connection_id(&self) -> i32 {
        self.connection_id
    }
    pub fn net_id(&self) -> u32 {
        self.net_id
    }
    pub fn player_id(&self) -> i32 {
        self.player_id
    }
    pub fn player_incarnation(&self) -> u64 {
        self.player_incarnation
    }
    pub fn previous_role(&self) -> i8 {
        self.previous_role
    }
    pub fn new_role(&self) -> i8 {
        self.new_role
    }
    pub fn set_new_role(&mut self, role: i8) {
        self.new_role = role;
    }
    pub fn spawn_flags(&self) -> u8 {
        self.spawn_flags
    }
    pub fn set_spawn_flags(&mut self, flags: u8) {
        self.spawn_flags = flags;
    }
    pub fn change_reason(&self) -> &str {
        &self.change_reason
    }
}

impl Cancellable for BeforeRoleChange {
    fn cancel(&mut self) {
        self.cancelled = true;
    }
    fn is_cancelled(&self) -> bool {
        self.cancelled
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn scoped_subscriptions_expire_and_do_not_accumulate_on_restarts() {
        let mut bus = EventBus::default();
        for _ in 0..128 {
            let owner = Arc::new(());
            bus.subscribe_scoped::<ConnectionOpened>(None, 0, Arc::downgrade(&owner), |_| {})
                .unwrap();
            assert_eq!(bus.dispatch(&mut ConnectionOpened { connection_id: 1 }), 1);
            drop(owner);
        }
        assert_eq!(bus.handlers.values().map(Vec::len).sum::<usize>(), 1);
        assert_eq!(bus.dispatch(&mut ConnectionOpened { connection_id: 1 }), 0);
    }
    #[test]
    fn scoped_handler_expiring_during_dispatch_is_not_invoked() {
        let mut bus = EventBus::default();
        let owner = Arc::new(());
        let weak = Arc::downgrade(&owner);
        let mut owner_slot = Some(owner);
        bus.subscribe_with_priority::<ConnectionOpened>(None, 10, move |_| {
            owner_slot.take();
        })
        .unwrap();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let scoped_calls = Arc::clone(&calls);
        bus.subscribe_scoped::<ConnectionOpened>(None, 0, weak, move |_| {
            scoped_calls.lock().unwrap().push(2);
        })
        .unwrap();
        assert_eq!(bus.dispatch(&mut ConnectionOpened { connection_id: 1 }), 1);
        assert!(calls.lock().unwrap().is_empty());
    }

    #[test]
    fn handlers_run_in_order_and_cancellation_is_visible_to_later_handlers() {
        let mut bus = EventBus::default();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let first = Arc::clone(&calls);
        bus.subscribe::<ConnectionOpening>(move |event| {
            first.lock().unwrap().push(1);
            event.cancel();
        })
        .unwrap();
        let second = Arc::clone(&calls);
        bus.subscribe::<ConnectionOpening>(move |event| {
            assert!(event.is_cancelled());
            second.lock().unwrap().push(2);
        })
        .unwrap();
        let mut event = ConnectionOpening::new(4);
        assert_eq!(bus.dispatch(&mut event), 2);
        assert!(event.is_cancelled());
        assert_eq!(*calls.lock().unwrap(), [1, 2]);
    }

    #[test]
    fn removing_a_listener_leaves_other_types_and_handlers_intact() {
        let mut bus = EventBus::default();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let called = Arc::clone(&calls);
        let removed = bus
            .subscribe::<ConnectionOpened>(move |_| called.lock().unwrap().push(1))
            .unwrap();
        let called = Arc::clone(&calls);
        bus.subscribe::<ConnectionOpened>(move |_| called.lock().unwrap().push(2))
            .unwrap();
        let called = Arc::clone(&calls);
        bus.subscribe::<ConnectionClosed>(move |_| called.lock().unwrap().push(3))
            .unwrap();
        assert!(bus.unsubscribe(removed));
        assert!(!bus.unsubscribe(removed));
        assert_eq!(bus.dispatch(&mut ConnectionOpened { connection_id: 8 }), 1);
        assert_eq!(bus.dispatch(&mut ConnectionClosed { connection_id: 8 }), 1);
        assert_eq!(*calls.lock().unwrap(), [2, 3]);
    }

    #[test]
    fn exhausted_identifiers_do_not_overwrite_existing_subscriptions() {
        let counter = AtomicU64::new(u64::MAX);
        assert_eq!(next_subscription(&counter), Err(RegistrationExhausted));
    }

    #[test]
    fn token_from_another_bus_cannot_remove_a_handler() {
        let mut first = EventBus::default();
        let mut second = EventBus::default();
        let foreign = first.subscribe::<ConnectionOpened>(|_| {}).unwrap();
        second.subscribe::<ConnectionOpened>(|_| {}).unwrap();
        assert!(!second.unsubscribe(foreign));
        assert_eq!(
            second.dispatch(&mut ConnectionOpened { connection_id: 1 }),
            1
        );
    }

    #[test]
    fn priorities_are_stable_and_group_cleanup_spans_event_types() {
        let mut bus = EventBus::default();
        let group = bus.new_group().unwrap();
        let other = bus.new_group().unwrap();
        let calls = Arc::new(Mutex::new(Vec::new()));
        for (priority, value, owner) in
            [(0, 1, group), (5, 2, other), (5, 3, group), (-1, 4, other)]
        {
            let calls = Arc::clone(&calls);
            bus.subscribe_with_priority::<ConnectionOpened>(Some(owner), priority, move |_| {
                calls.lock().unwrap().push(value);
            })
            .unwrap();
        }
        bus.subscribe_with_priority::<ConnectionClosed>(Some(group), 0, |_| {})
            .unwrap();
        assert_eq!(bus.dispatch(&mut ConnectionOpened { connection_id: 1 }), 4);
        assert_eq!(*calls.lock().unwrap(), [2, 3, 1, 4]);
        assert_eq!(bus.unsubscribe_group(group), 3);
        assert_eq!(bus.unsubscribe_group(group), 0);
        calls.lock().unwrap().clear();
        assert_eq!(bus.dispatch(&mut ConnectionOpened { connection_id: 1 }), 2);
        assert_eq!(*calls.lock().unwrap(), [2, 4]);
        assert_eq!(bus.dispatch(&mut ConnectionClosed { connection_id: 1 }), 0);
    }

    #[test]
    fn damage_id_correlates_pre_and_post_commit_events() {
        let mut bus = EventBus::default();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let captured = Arc::clone(&seen);
        bus.subscribe::<AfterDamage>(move |event| {
            captured.lock().unwrap().push((
                event.damage_id,
                event.victim,
                event.applied_amount,
                event.victim_revision,
                event.killed,
            ));
        })
        .unwrap();
        let mut pre = BeforeDamage::new(1, Some(2), 10.0);
        assert_eq!(pre.damage_id(), 0, "direct construction has no issued id");
        let pre = pre.with_damage_id(41);
        assert_eq!(pre.damage_id(), 41);
        let mut post = AfterDamage {
            damage_id: pre.damage_id(),
            victim: 1,
            victim_net_id: 11,
            victim_player_id: 101,
            victim_incarnation: 1001,
            attacker: Some(2),
            attacker_net_id: 12,
            attacker_player_id: 102,
            attacker_incarnation: 1002,
            kind_tag: 2,
            translation: 3,
            original_amount: 10.0,
            applied_amount: 7.5,
            victim_revision: 4,
            killed: false,
        };
        assert_eq!(bus.dispatch(&mut post), 1);
        assert_eq!(
            *seen.lock().unwrap(),
            [(41, 1, 7.5, 4, false)],
            "the post carries the authoritative committed amount/revision"
        );
    }
}

#[cfg(test)]
mod event_kind_tests {
    use super::EventKind;

    #[test]
    fn registry_is_sequential_and_named() {
        assert_eq!(EventKind::ALL.len(), 78);
        for (index, kind) in EventKind::ALL.iter().enumerate() {
            assert_eq!(kind.id(), index as u32 + 1);
            assert_eq!(format!("{kind:?}"), kind.name());
        }
    }
}
