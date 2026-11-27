//! `StatusEffectBase` states, timed or (duration 0) until disabled, and the ticks of
//! `TickingEffectBase`. The player's SyncList carries their intensities.

use std::collections::HashMap;

use mirror_proto::{NetworkWriter, RemoteCall, function_hash};
use sl_net::server::RELIABLE;
use sl_net::{ConnectionId, MirrorServer, world::World};

use crate::inventory::item;
use crate::motor::MobilityModifiers;
use crate::players::Players;

#[allow(dead_code)]
const PLAYER_EFFECTS_CONTROLLER: &str = "PlayerEffectsController";
#[allow(dead_code)]
const TARGET_RPC_RECEIVE_PULSE: &str = "System.Void PlayerEffectsController::TargetRpcReceivePulse(Mirror.NetworkConnection,System.Byte)";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[allow(clippy::enum_variant_names)]
pub(crate) enum Effect {
    Invigorated,
    Burned,
    Concussed,
    Deafened,
    Flashed,
    Blurred,
    Decontaminating,
    PocketCorroding,
    Disabled,
    Traumatized,
    Scp207,
    AntiScp207,
    Scp1576,
    Scp1853,
    Poisoned,
    Scp1509Resurrected,
    /// SCP-268's invisibility (read by the visibility controller's `GetActiveFlags`).
    Invisible,
    /// SCP-1344's active visor (its wearer ignores out-of-range and SCP-268 invisibility).
    Scp1344,
    /// `MovementBoost.MovementSpeedMultiplier`: `(100 + intensity) / 100`.
    MovementBoost,
    /// `Slowness.MovementSpeedMultiplier`: `1 - intensity / 100`.
    Slowness,
    /// `Lightweight.JumpStrengthMultplier`: `1 + intensity / 100`.
    Lightweight,
    /// `Vitality`, a marker read by Hypothermia and cleared by SCP-021-J.
    Vitality,
    /// `RainbowTaste`, scaling Hypothermia exposure and Bleeding damage.
    RainbowTaste,
    /// `BodyshotReduction`: less damage to the body only.
    BodyshotReduction,
    /// `DamageReduction`: less damage to every hitbox.
    DamageReduction,
    /// `Bleeding`: ticking damage that halves with every tick.
    Bleeding,
    SeveredHands,
    Blindness,
    SeveredEyes,
    Hypothermia,
    /// `CardiacArrest`: SCP-049's attack, 8 damage per tick until cured or expired.
    CardiacArrest,
    /// `Stained`: SCP-173's tantrum, x0.8 speed and no sprinting.
    Stained,
    /// `Corroding`: SCP-106's attack, 2.1 damage per tick from the stored attacker.
    Corroding,
    /// `AmnesiaVision`: SCP-939's amnestic cloud, a vision overlay (no server-side modifier).
    AmnesiaVision,
    /// `CustomPlayerEffects.Scanned`: the breach scanner's detection marker.
    Scanned,
    /// `CustomPlayerEffects.Strangled`: SCP-3114's strangle hold on the victim. Movement
    /// and interactions are locked; the SCP-3114 module deals the ticking damage.
    Strangled,
    /// `CustomPlayerEffects.BecomingFlamingo`: the alpha's transformation fog (Christmas /
    /// AprilFools). A marker effect; the visuals are client-side.
    BecomingFlamingo,
    /// `Scp956Target`: the pinata's victim. Intensity is the `EffectReason` (254 Child,
    /// 255 HasCandy); after 10 s / 2.2 s enabled (`IsAffected`) it locks movement and
    /// interactions and the server deselects the held item.
    Scp956Target,
    /// `Scp559Effect`: the cake slice (Christmas / AprilFools). Movement x1.05, stamina
    /// usage x0.5, weapon reload x0.8 / draw x0.7 / recoil x1.1; healed by SCP-500.
    Scp559Effect,
    /// `CustomPlayerEffects.AnomalousRegeneration`: fills the hume shield on enable and
    /// removes its regeneration cooldown while active (`IHumeRegenModifier`).
    AnomalousRegeneration,
    /// `CustomPlayerEffects.FocusedVision`: SCP-939's temporary focus (a marker here;
    /// the vision itself is client-side).
    FocusedVision,
    /// `CustomPlayerEffects.TraumatizedByEvil`: the evil marshmallow's cackle marker
    /// (Halloween). SCP-500 heals it.
    TraumatizedByEvil,
    /// `CustomPlayerEffects.AnomalousTarget`: marks non-SCP players for the SCPs
    /// (TargetFinder gift); the highlight is client-side.
    AnomalousTarget,
    /// `CustomPlayerEffects.SpawnProtected`: the spawn immunity a role change grants while
    /// `spawn_protect_enabled` is set. Damage is cancelled in `Session::deal_damage`.
    SpawnProtected,
    /// `Snowed`: the snowball's five-second marker (`IHolidayEffect`, Christmas/AprilFools). It
    /// has no modifiers of its own and only exists while the holiday is active.
    Snowed,
    /// `MarshmallowEffect`, the holiday disguise SCP-021-J escalates to intensity 1. Its
    /// damage, movement and sprint modifiers are active while it is enabled; friendly fire and
    /// the effect's item lifecycle are handled in the session.
    MarshmallowEffect,
}

/// `PlayerEffectsController.AllEffects`, the order `TryGetEffect` searches.
pub(crate) const ALL: [Effect; 46] = [
    Effect::Invigorated,
    Effect::Burned,
    Effect::Concussed,
    Effect::Deafened,
    Effect::Flashed,
    Effect::Blurred,
    Effect::Decontaminating,
    Effect::PocketCorroding,
    Effect::Disabled,
    Effect::Traumatized,
    Effect::Scp207,
    Effect::AntiScp207,
    Effect::Scp1576,
    Effect::Scp1853,
    Effect::Poisoned,
    Effect::Scp1509Resurrected,
    Effect::Invisible,
    Effect::Scp1344,
    Effect::MovementBoost,
    Effect::Slowness,
    Effect::Lightweight,
    Effect::Vitality,
    Effect::RainbowTaste,
    Effect::BodyshotReduction,
    Effect::DamageReduction,
    Effect::Bleeding,
    Effect::SeveredHands,
    Effect::Blindness,
    Effect::SeveredEyes,
    Effect::Hypothermia,
    Effect::CardiacArrest,
    Effect::Stained,
    Effect::Corroding,
    Effect::AmnesiaVision,
    Effect::Scanned,
    Effect::Strangled,
    Effect::BecomingFlamingo,
    Effect::Scp956Target,
    Effect::Scp559Effect,
    Effect::AnomalousRegeneration,
    Effect::FocusedVision,
    Effect::TraumatizedByEvil,
    Effect::AnomalousTarget,
    Effect::SpawnProtected,
    Effect::Snowed,
    Effect::MarshmallowEffect,
];

/// `Bleeding.maxDamage`, the `damagePerTick` a freshly enabled effect starts from.
const BLEED_MAX_DAMAGE: f32 = 20.0;
/// `Bleeding.minDamage`.
pub(crate) const BLEED_MIN_DAMAGE: f32 = 2.0;
/// `MarshmallowEffect.TurnBackIntensityCode`.
const MARSHMALLOW_TURN_BACK_INTENSITY: u8 = u8::MAX;
/// `MarshmallowEffect.TurnBackTime`: the server's `TimeLeft` threshold for the turn-back.
const MARSHMALLOW_TURN_BACK_TIME: f32 = 1.1;

impl Effect {
    /// `PlayerEffectsController.TryGetEffect` by the component's script name.
    pub(crate) fn from_script(script: &str) -> Option<Self> {
        ALL.into_iter().find(|effect| effect.script() == script)
    }

    /// The effect's GameObject name, which `TryGetEffect` matches as a prefix.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Invigorated => "Invigorated",
            Self::Burned => "Burned",
            Self::Concussed => "Concussed",
            Self::Deafened => "Deafened",
            Self::Flashed => "Flashed",
            Self::Blurred => "Blurred",
            Self::Decontaminating => "Decontaminating",
            Self::PocketCorroding => "PocketCorroding",
            Self::Disabled => "Disabled",
            Self::Traumatized => "Traumatized",
            Self::Scp207 => "Scp207",
            Self::AntiScp207 => "AntiScp207",
            Self::Scp1576 => "Scp1576",
            Self::Scp1853 => "Scp1853",
            Self::Poisoned => "Poisoned",
            Self::Scp1509Resurrected => "Scp1509Resurrected",
            Self::Invisible => "Invisible",
            Self::Scp1344 => "Scp1344",
            Self::MovementBoost => "MovementBoost",
            Self::Slowness => "Slowness",
            Self::Lightweight => "Lightweight",
            Self::Vitality => "Vitality",
            Self::RainbowTaste => "RainbowTaste",
            Self::BodyshotReduction => "BodyshotReduction",
            Self::DamageReduction => "DamageReduction",
            Self::Bleeding => "Bleeding",
            Self::SeveredHands => "SeveredHands",
            Self::Blindness => "Blindness",
            Self::SeveredEyes => "SeveredEyes",
            Self::Hypothermia => "Hypothermia",
            Self::CardiacArrest => "CardiacArrest",
            Self::Stained => "Stained",
            Self::Corroding => "Corroding",
            Self::AmnesiaVision => "AmnesiaVision",
            Self::Scanned => "Scanned",
            Self::Strangled => "Strangled",
            Self::BecomingFlamingo => "BecomingFlamingo",
            Self::Scp956Target => "Scp956Target",
            Self::Scp559Effect => "Scp559Effect",
            Self::AnomalousRegeneration => "AnomalousRegeneration",
            Self::FocusedVision => "FocusedVision",
            Self::TraumatizedByEvil => "TraumatizedByEvil",
            Self::AnomalousTarget => "AnomalousTarget",
            Self::SpawnProtected => "SpawnProtected",
            Self::Snowed => "Snowed",
            Self::MarshmallowEffect => "MarshmallowEffect",
        }
    }

    pub(crate) fn script(self) -> &'static str {
        match self {
            Self::Invigorated => "CustomPlayerEffects.Invigorated",
            Self::Burned => "CustomPlayerEffects.Burned",
            Self::Concussed => "CustomPlayerEffects.Concussed",
            Self::Deafened => "CustomPlayerEffects.Deafened",
            Self::Flashed => "CustomPlayerEffects.Flashed",
            Self::Blurred => "CustomPlayerEffects.Blurred",
            Self::Decontaminating => "CustomPlayerEffects.Decontaminating",
            Self::PocketCorroding => "CustomPlayerEffects.PocketCorroding",
            Self::Disabled => "CustomPlayerEffects.Disabled",
            Self::Traumatized => "CustomPlayerEffects.Traumatized",
            Self::Scp207 => "CustomPlayerEffects.Scp207",
            Self::AntiScp207 => "CustomPlayerEffects.AntiScp207",
            Self::Scp1576 => "CustomPlayerEffects.Scp1576",
            Self::Scp1853 => "CustomPlayerEffects.Scp1853",
            Self::Poisoned => "CustomPlayerEffects.Poisoned",
            Self::Scp1509Resurrected => "CustomPlayerEffects.Scp1509Resurrected",
            Self::Invisible => "CustomPlayerEffects.Invisible",
            Self::Scp1344 => "CustomPlayerEffects.Scp1344",
            Self::MovementBoost => "CustomPlayerEffects.MovementBoost",
            Self::Slowness => "CustomPlayerEffects.Slowness",
            Self::Lightweight => "CustomPlayerEffects.Lightweight",
            Self::Vitality => "CustomPlayerEffects.Vitality",
            Self::RainbowTaste => "CustomPlayerEffects.RainbowTaste",
            Self::BodyshotReduction => "CustomPlayerEffects.BodyshotReduction",
            Self::DamageReduction => "CustomPlayerEffects.DamageReduction",
            Self::Bleeding => "CustomPlayerEffects.Bleeding",
            Self::SeveredHands => "CustomPlayerEffects.SeveredHands",
            Self::Blindness => "CustomPlayerEffects.Blindness",
            Self::SeveredEyes => "CustomPlayerEffects.SeveredEyes",
            Self::Hypothermia => crate::scp244::HYPOTHERMIA,
            Self::CardiacArrest => "CustomPlayerEffects.CardiacArrest",
            Self::Stained => "CustomPlayerEffects.Stained",
            Self::Corroding => "CustomPlayerEffects.Corroding",
            Self::AmnesiaVision => "CustomPlayerEffects.AmnesiaVision",
            Self::Scanned => "CustomPlayerEffects.Scanned",
            Self::Strangled => "CustomPlayerEffects.Strangled",
            Self::BecomingFlamingo => "CustomPlayerEffects.BecomingFlamingo",
            Self::Scp956Target => "Scp956Target",
            Self::Scp559Effect => "Scp559Effect",
            Self::AnomalousRegeneration => "CustomPlayerEffects.AnomalousRegeneration",
            Self::FocusedVision => "CustomPlayerEffects.FocusedVision",
            Self::TraumatizedByEvil => "CustomPlayerEffects.TraumatizedByEvil",
            Self::AnomalousTarget => "CustomPlayerEffects.AnomalousTarget",
            Self::SpawnProtected => "CustomPlayerEffects.SpawnProtected",
            Self::Snowed => "Snowed",
            Self::MarshmallowEffect => "InventorySystem.Items.MarshmallowMan.MarshmallowEffect",
        }
    }

    /// The other `CokeBase` on the player, whose conflict disables this one and makes its
    /// owner explode (`CokeBase.CheckConflicts`).
    pub(crate) fn other_cola(self) -> Option<Self> {
        match self {
            Self::Scp207 => Some(Self::AntiScp207),
            Self::AntiScp207 => Some(Self::Scp207),
            _ => None,
        }
    }

    /// `IMovementSpeedModifier` and `IStaminaModifier` for an enabled status effect.
    fn mobility(self, intensity: u8, disabled_speed: f32, rainbow: f32) -> MobilityModifiers {
        let mut modifiers = MobilityModifiers::default();
        match self {
            Self::MovementBoost => {
                modifiers.movement_speed_multiplier = (100.0 + f32::from(intensity)) / 100.0;
            }
            Self::Slowness => {
                modifiers.movement_speed_multiplier = (1.0 - f32::from(intensity) * 0.01).max(0.0);
                modifiers.sprinting_disabled = intensity == 100;
            }
            Self::Disabled => {
                modifiers.movement_speed_multiplier = (disabled_speed - 1.0) * rainbow + 1.0;
            }
            Self::PocketCorroding => {
                // `PocketCorroding.MovementSpeedMultiplier` and `SprintingDisabled`.
                modifiers.movement_speed_multiplier = 0.75;
                modifiers.sprinting_disabled = true;
            }
            Self::Invigorated | Self::Scp207 => modifiers.stamina_usage_multiplier = 0.0,
            // CardiacArrest.StaminaUsageMultiplier; sprinting stays allowed.
            Self::CardiacArrest => modifiers.stamina_usage_multiplier = 3.0,
            // Corroding.StaminaRegenMultiplier = 0.
            Self::Corroding => modifiers.stamina_regen_multiplier = 0.0,
            // Stained: x0.8 speed, sprinting disabled.
            Self::Stained => {
                modifiers.movement_speed_multiplier = 0.8;
                modifiers.sprinting_disabled = true;
            }
            Self::Strangled => {
                // IMovementSpeedModifier (multiplier 1, limit set by the strangle module)
                // and IStaminaModifier.SprintingDisabled.
                modifiers.sprinting_disabled = true;
            }
            Self::Scp559Effect => {
                modifiers.movement_speed_multiplier = 1.05;
                modifiers.stamina_usage_multiplier = 0.5;
            }
            Self::MarshmallowEffect => {
                // `MarshmallowEffect.MovementSpeedMultiplier = 1.55f` and `SprintingDisabled`.
                // Its 0.5 speed limit is gated on `IsLocalPlayer`, so a dedicated server keeps
                // the default limit.
                modifiers.movement_speed_multiplier = 1.55;
                modifiers.sprinting_disabled = true;
            }
            Self::Scp956Target => {
                // `Scp956Target.IsAffected` gates the lock (2.2 s candy / 10 s child); the
                // session applies it via `scp956_target_locked` once the effect aged enough.
            }
            _ => {}
        }
        modifiers
    }

    /// `IJumpModifierEffect.JumpStrengthMultplier` at `intensity`.
    pub(crate) fn jump_multiplier(self, intensity: u8) -> f32 {
        match self {
            Self::Lightweight => 1.0 + f32::from(intensity) * 0.01,
            _ => 1.0,
        }
    }

    /// `IDamageModifierEffect.GetDamageModifier` at `intensity`. `body` is whether the
    /// handler's hitbox is `HitboxType.Body`.
    pub(crate) fn damage_multiplier(self, intensity: u8, body: bool) -> f32 {
        match self {
            Self::BodyshotReduction if body => {
                const MULTIPLIERS: [f32; 5] = [1.0, 0.95, 0.9, 0.875, 0.85];
                MULTIPLIERS[(intensity as usize).min(MULTIPLIERS.len() - 1)]
            }
            Self::DamageReduction => 1.0 - f32::from(intensity) * 0.005,
            // `MarshmallowEffect.GetDamageModifier` returns a constant 0.75 while enabled.
            Self::MarshmallowEffect => 0.75,
            _ => 1.0,
        }
    }

    /// `RainbowTaste.CurrentMultiplier`.
    pub(crate) fn rainbow_multiplier(intensity: u8) -> f32 {
        const MULTIPLIERS: [f32; 4] = [1.0, 0.6, 0.4, 0.35];
        MULTIPLIERS[(intensity as usize).min(MULTIPLIERS.len() - 1)]
    }

    fn heals_with(self, item: i32) -> bool {
        match self {
            Self::Burned => matches!(item, item::MEDKIT | item::SCP500),
            Self::Concussed => matches!(item, item::SCP500 | item::ADRENALINE | item::PAINKILLERS),
            Self::Deafened | Self::Scp1853 | Self::Poisoned => item == item::SCP500,
            // CardiacArrest.IsHealable: SCP-500 and Adrenaline.
            Self::CardiacArrest => matches!(item, item::SCP500 | item::ADRENALINE),
            // CokeBase.IsHealable: SCP-500's UseMedicalItem disables both colas.
            Self::Scp207 | Self::AntiScp207 => item == item::SCP500,
            Self::Bleeding => item == item::MEDKIT,
            // Scp559Effect.IsHealable and TraumatizedByEvil.IsHealable.
            Self::Scp559Effect | Self::TraumatizedByEvil => item == item::SCP500,
            _ => false,
        }
    }
}

/// `PlayerEffectsController.TryGetEffect(string)`: the first effect whose GameObject name
/// starts with `text`, ignoring case.
pub(crate) fn by_name(text: &str) -> Option<Effect> {
    let wanted = text.to_lowercase();
    ALL.into_iter()
        .find(|e| e.name().to_lowercase().starts_with(&wanted))
}

/// `TickingEffectBase`: the next tick and the ticks so far.
struct Ticks {
    interval: f64,
    next: f64,
    count: u32,
}

#[derive(Default)]
pub(crate) struct Effects {
    expires: HashMap<(ConnectionId, Effect), f64>,
    /// The current intensity of every enabled effect (`StatusEffectBase._intensity`).
    intensities: HashMap<(ConnectionId, Effect), u8>,
    ticks: HashMap<(ConnectionId, Effect), Ticks>,
    /// `Bleeding.damagePerTick`, reset to `maxDamage` whenever the effect is enabled.
    bleed_damage: HashMap<ConnectionId, f32>,
    /// `Scp956Target._activeTime`: when the effect was last enabled (0 when disabled).
    scp956_enabled_at: HashMap<ConnectionId, f64>,
    /// Connections whose `MarshmallowEffect` changed from a nonzero intensity to 255, drained
    /// by `Session` to call `MarshmallowItem.ServerRequestHolster` while the item is equipped.
    marshmallow_holsters: Vec<ConnectionId>,
}

impl Effects {
    pub(crate) fn is_indefinite(&self, conn: ConnectionId, effect: Effect) -> bool {
        self.expires.get(&(conn, effect)) == Some(&f64::INFINITY)
    }

    /// `Scp956Target.IsAffected` on the server (RTT term ignored): enabled longer than
    /// 2.2 s with candy (intensity 255) or 10 s as a child (any other intensity).
    pub(crate) fn scp956_target_affected(&self, conn: ConnectionId, now: f64) -> bool {
        let Some(&enabled_at) = self.scp956_enabled_at.get(&conn) else {
            return false;
        };
        let delay = if self.intensity(conn, Effect::Scp956Target) == u8::MAX {
            2.2
        } else {
            10.0
        };
        now - enabled_at > delay
    }

    /// `StatusEffectBase.ServerChangeDuration(addDuration: true)` with the requested intensity.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn extend_state(
        &mut self,
        conn: ConnectionId,
        effect: Effect,
        intensity: u8,
        duration: f32,
        now: f64,
        players: &Players,
        world: &mut World,
    ) {
        let expires = self.expires.get(&(conn, effect)).copied().unwrap_or(now);
        let duration = if expires.is_infinite() {
            0.0
        } else {
            (expires - now).max(0.0) as f32 + duration
        };
        self.set_state(conn, effect, intensity, duration, now, players, world);
    }

    pub(crate) fn enable(
        &mut self,
        conn: ConnectionId,
        effect: Effect,
        duration: f32,
        now: f64,
        players: &Players,
        world: &mut World,
    ) {
        if !duration.is_finite()
            || duration <= 0.0
            || (effect == Effect::Flashed && self.active(conn, Effect::Blindness, now))
        {
            return;
        }
        let expires = self.expires.entry((conn, effect)).or_insert(now);
        let was_off = *expires <= now;
        *expires = expires.max(now) + f64::from(duration);
        if was_off {
            // TickingEffectBase.Enabled: a fresh enable restarts the tick timer.
            self.restart_ticks(conn, effect, now, players);
        }
        if effect == Effect::Bleeding {
            self.bleed_damage.insert(conn, BLEED_MAX_DAMAGE);
        }
        if effect == Effect::Scp956Target {
            self.scp956_enabled_at.entry(conn).or_insert(now);
        }
        self.set_intensity(conn, effect, 1, players, world);
    }

    /// `EnableEffect(duration: 0)`: on until disabled. A ticking effect ticks every
    /// `TimeBetweenTicks` from now.
    pub(crate) fn enable_until_disabled(
        &mut self,
        conn: ConnectionId,
        effect: Effect,
        now: f64,
        players: &Players,
        world: &mut World,
    ) {
        if self.expires.insert((conn, effect), f64::INFINITY) == Some(f64::INFINITY) {
            return;
        }
        if let Some(interval) = players.factory.tick_interval(effect.script())
            && interval > 0.0
        {
            let interval = f64::from(interval);
            self.ticks.insert(
                (conn, effect),
                Ticks {
                    interval,
                    next: now + interval,
                    count: 0,
                },
            );
        }
        if effect == Effect::Bleeding {
            self.bleed_damage.insert(conn, BLEED_MAX_DAMAGE);
        }
        if effect == Effect::Scp956Target {
            self.scp956_enabled_at.insert(conn, now);
        }
        self.set_intensity(conn, effect, 1, players, world);
    }

    /// `PlayerEffectsController.ChangeState(intensity)` with the default duration: intensity
    /// 0 disables, anything else leaves the effect on until it is disabled. Returns the cola
    /// that the fresh one conflicted with (`CokeBase.CheckConflicts`): the effect already on
    /// stays enabled and goes on to explode, the drink is disabled.
    pub(crate) fn change_state(
        &mut self,
        conn: ConnectionId,
        effect: Effect,
        intensity: u8,
        now: f64,
        players: &Players,
        world: &mut World,
    ) -> Option<Effect> {
        if intensity == 0 {
            self.disable(conn, effect, players, world);
            return None;
        }
        let enabling = !self.expires.contains_key(&(conn, effect));
        // IConflictableEffect.OnEnabled asks the effects already on about the new one.
        if enabling
            && let Some(other) = effect.other_cola()
            && self.expires.contains_key(&(conn, other))
        {
            return Some(other);
        }
        // StatusEffectBase.Intensity: Enabled (with its tick restart) only runs when the
        // effect was off; raising the intensity keeps the ticks.
        if self.expires.insert((conn, effect), f64::INFINITY).is_none() {
            self.restart_ticks(conn, effect, now, players);
            if effect == Effect::Bleeding {
                self.bleed_damage.insert(conn, BLEED_MAX_DAMAGE);
            }
            if effect == Effect::Scp956Target {
                self.scp956_enabled_at.insert(conn, now);
            }
        }
        self.set_intensity(conn, effect, intensity, players, world);
        None
    }

    /// `StatusEffectBase.ServerSetState`: the intensity and a fresh duration (`<= 0` keeps
    /// the effect on until it is disabled), without the cola conflict check.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn set_state(
        &mut self,
        conn: ConnectionId,
        effect: Effect,
        intensity: u8,
        duration: f32,
        now: f64,
        players: &Players,
        world: &mut World,
    ) {
        if intensity == 0 {
            self.disable(conn, effect, players, world);
            return;
        }
        if effect == Effect::Flashed && self.active(conn, Effect::Blindness, now) {
            return;
        }
        let expires = if duration > 0.0 {
            now + f64::from(duration)
        } else {
            f64::INFINITY
        };
        if self.expires.insert((conn, effect), expires).is_none() {
            self.restart_ticks(conn, effect, now, players);
            if effect == Effect::Bleeding {
                self.bleed_damage.insert(conn, BLEED_MAX_DAMAGE);
            }
            if effect == Effect::Scp956Target {
                self.scp956_enabled_at.insert(conn, now);
            }
        }
        self.set_intensity(conn, effect, intensity, players, world);
    }

    /// `TickingEffectBase.Enabled` restarts the ticks.
    fn restart_ticks(&mut self, conn: ConnectionId, effect: Effect, now: f64, players: &Players) {
        if let Some(interval) = players.factory.tick_interval(effect.script())
            && interval > 0.0
        {
            let interval = f64::from(interval);
            self.ticks.insert(
                (conn, effect),
                Ticks {
                    interval,
                    next: now + interval,
                    count: 0,
                },
            );
        }
    }

    /// Every connection with the effect on, in a stable order.
    pub(crate) fn owners(&self, effect: Effect) -> Vec<ConnectionId> {
        let mut out: Vec<ConnectionId> = self
            .expires
            .keys()
            .filter_map(|&(conn, e)| (e == effect).then_some(conn))
            .collect();
        out.sort_unstable();
        out
    }

    /// `StatusEffectBase.Intensity` of an enabled effect, 0 when it is off.
    pub(crate) fn intensity(&self, conn: ConnectionId, effect: Effect) -> u8 {
        self.intensities.get(&(conn, effect)).copied().unwrap_or(0)
    }

    /// `ForceIntensity` plus `ServerSyncEffect`, recording the one `MarshmallowEffect` transition
    /// whose `IntensityChanged` requests the item's holster.
    fn set_intensity(
        &mut self,
        conn: ConnectionId,
        effect: Effect,
        intensity: u8,
        players: &Players,
        world: &mut World,
    ) {
        let previous = self.intensity(conn, effect);
        self.intensities.insert((conn, effect), intensity);
        Self::sync(conn, effect, intensity, players, world);
        if effect == Effect::MarshmallowEffect
            && previous != 0
            && previous != intensity
            && intensity == MARSHMALLOW_TURN_BACK_INTENSITY
        {
            self.marshmallow_holsters.push(conn);
        }
    }

    /// `MarshmallowEffect.OnEffectUpdate`: a timed, still-enabled effect sets intensity 255
    /// once `TimeLeft <= TurnBackTime`. The expiry itself is handled by `advance`, which runs
    /// after this update like `StatusEffectBase.Update` (`RefreshTime` before `OnEffectUpdate`).
    pub(crate) fn update_marshmallow_turnbacks(
        &mut self,
        now: f64,
        players: &Players,
        world: &mut World,
    ) {
        let conns: Vec<ConnectionId> = self
            .expires
            .keys()
            .filter_map(|&(conn, effect)| {
                (effect == Effect::MarshmallowEffect && self.active(conn, effect, now))
                    .then_some(conn)
            })
            .collect();
        for conn in conns {
            if self.intensity(conn, Effect::MarshmallowEffect) == MARSHMALLOW_TURN_BACK_INTENSITY {
                continue;
            }
            if self
                .time_left(conn, Effect::MarshmallowEffect, now)
                .is_some_and(|left| left <= MARSHMALLOW_TURN_BACK_TIME)
            {
                self.set_intensity(
                    conn,
                    Effect::MarshmallowEffect,
                    MARSHMALLOW_TURN_BACK_INTENSITY,
                    players,
                    world,
                );
            }
        }
    }

    /// The holster requests recorded by `MarshmallowEffect.IntensityChanged`.
    pub(crate) fn take_marshmallow_holsters(&mut self) -> Vec<ConnectionId> {
        std::mem::take(&mut self.marshmallow_holsters)
    }

    /// `FirstPersonMovementModule.VelocityForState` and `FpcStateProcessor` combine active effects.
    pub(crate) fn mobility(
        &self,
        conn: ConnectionId,
        now: f64,
        disabled_speed: f32,
    ) -> MobilityModifiers {
        let mut modifiers = MobilityModifiers::default();
        for effect in [
            Effect::MovementBoost,
            Effect::Slowness,
            Effect::Disabled,
            Effect::PocketCorroding,
            Effect::Invigorated,
            Effect::Scp207,
            Effect::CardiacArrest,
            Effect::Stained,
            Effect::Strangled,
            Effect::Scp559Effect,
            Effect::MarshmallowEffect,
        ] {
            if self.active(conn, effect, now) {
                let rainbow =
                    if effect == Effect::Disabled && self.active(conn, Effect::RainbowTaste, now) {
                        Effect::rainbow_multiplier(self.intensity(conn, Effect::RainbowTaste))
                    } else {
                        1.0
                    };
                modifiers.combine(effect.mobility(
                    self.intensity(conn, effect),
                    disabled_speed,
                    rainbow,
                ));
            }
        }
        // `Scp956Target.IsAffected`: the lock starts 2.2 s (HasCandy) or 10 s (Child) after
        // the effect was enabled; the server ignores the RTT compensation term.
        if self.scp956_target_affected(conn, now) {
            modifiers.movement_speed_multiplier = 0.0;
            modifiers.movement_speed_limit = 0.0;
            modifiers.sprinting_disabled = true;
        }
        modifiers
    }

    /// `Bleeding.damagePerTick` of the next tick (20 until the first tick halves it).
    pub(crate) fn bleed_damage(&self, conn: ConnectionId) -> f32 {
        self.bleed_damage
            .get(&conn)
            .copied()
            .unwrap_or(BLEED_MAX_DAMAGE)
    }

    /// The `damagePerTick` after `Bleeding.OnTick` applied it: half, clamped to
    /// `minDamage..maxDamage`.
    pub(crate) fn halve_bleed_damage(&mut self, conn: ConnectionId) {
        let damage = self.bleed_damage(conn) * 0.5;
        self.bleed_damage
            .insert(conn, damage.clamp(BLEED_MIN_DAMAGE, BLEED_MAX_DAMAGE));
    }

    /// `DisableEffect`.
    pub(crate) fn disable(
        &mut self,
        conn: ConnectionId,
        effect: Effect,
        players: &Players,
        world: &mut World,
    ) {
        self.ticks.remove(&(conn, effect));
        self.intensities.remove(&(conn, effect));
        if effect == Effect::Bleeding {
            self.bleed_damage.remove(&conn);
        }
        if effect == Effect::Scp956Target {
            self.scp956_enabled_at.remove(&conn);
        }
        if self.expires.remove(&(conn, effect)).is_some() {
            Self::sync(conn, effect, 0, players, world);
        }
    }

    /// `TickingEffectBase.OnEffectUpdate`: the ticks due by `now`, each with how many ticks came
    /// before it.
    pub(crate) fn take_ticks(&mut self, now: f64) -> Vec<(ConnectionId, Effect, u32)> {
        let mut due = Vec::new();
        for (&(conn, effect), t) in &mut self.ticks {
            while t.next <= now {
                due.push((conn, effect, t.count));
                t.count += 1;
                t.next += t.interval;
            }
        }
        due.sort_by_key(|(conn, _, count)| (*conn, *count));
        due
    }

    pub(crate) fn active(&self, conn: ConnectionId, effect: Effect, now: f64) -> bool {
        self.expires.get(&(conn, effect)).is_some_and(|t| *t > now)
    }

    /// `Scp956Target._activeTime`: seconds since the effect was enabled (0 when off).
    #[allow(dead_code)]
    pub(crate) fn scp956_active_time(&self, conn: ConnectionId, now: f64) -> f64 {
        self.scp956_enabled_at
            .get(&conn)
            .map_or(0.0, |t| (now - t).max(0.0))
    }

    /// `StatusEffectBase.TimeLeft`: what is left of a timed effect (none when it is off).
    pub(crate) fn time_left(&self, conn: ConnectionId, effect: Effect, now: f64) -> Option<f32> {
        let expires = *self.expires.get(&(conn, effect))?;
        Some((expires - now).max(0.0) as f32)
    }

    /// `Scp1576.OnEffectUpdate`: the intensity mirrors `TimeLeft`, truncated to a byte, and an
    /// intensity of 0 disables the effect (`StatusEffectBase.TimeLeft` reaching zero).
    pub(crate) fn follow_remaining_time(
        &mut self,
        effect: Effect,
        now: f64,
        players: &Players,
        world: &mut World,
    ) {
        let conns: Vec<ConnectionId> = self
            .expires
            .keys()
            .filter_map(|&(conn, e)| (e == effect).then_some(conn))
            .collect();
        for conn in conns {
            let Some(left) = self.time_left(conn, effect, now) else {
                continue;
            };
            let intensity = left.clamp(0.0, 255.0) as u8;
            if intensity == 0 {
                self.disable(conn, effect, players, world);
                continue;
            }
            if self.intensity(conn, effect) == intensity {
                continue;
            }
            self.set_intensity(conn, effect, intensity, players, world);
        }
    }

    pub(crate) fn advance(&mut self, now: f64, players: &Players, world: &mut World) {
        self.expires.retain(|&(conn, effect), expires| {
            if *expires > now {
                return true;
            }
            self.ticks.remove(&(conn, effect));
            self.intensities.remove(&(conn, effect));
            if effect == Effect::Bleeding {
                self.bleed_damage.remove(&conn);
            }
            if effect == Effect::Scp956Target {
                self.scp956_enabled_at.remove(&conn);
            }
            Self::sync(conn, effect, 0, players, world);
            false
        });
    }

    pub(crate) fn use_medicine(
        &mut self,
        conn: ConnectionId,
        item: i32,
        players: &Players,
        world: &mut World,
    ) {
        // `Bleeding.IsHealable`: SCP-500 resets the damage per tick but does not disable the
        // effect (it returns false), the medkit heals it away.
        if item == item::SCP500 && self.expires.contains_key(&(conn, Effect::Bleeding)) {
            self.bleed_damage.insert(conn, BLEED_MIN_DAMAGE);
        }
        // `Blindness.OnHeal` reduces a healable intensity to its minimum.
        if item == item::SCP500 && (16..=100).contains(&self.intensity(conn, Effect::Blindness)) {
            self.intensities.insert((conn, Effect::Blindness), 15);
            Self::sync(conn, Effect::Blindness, 15, players, world);
        }
        self.expires.retain(|&(owner, effect), _| {
            if owner != conn || !effect.heals_with(item) {
                return true;
            }
            self.ticks.remove(&(owner, effect));
            self.intensities.remove(&(owner, effect));
            if effect == Effect::Scp956Target {
                self.scp956_enabled_at.remove(&owner);
            }
            Self::sync(conn, effect, 0, players, world);
            false
        });
    }

    pub(crate) fn reset(&mut self, conn: ConnectionId, players: &Players, world: &mut World) {
        self.marshmallow_holsters.retain(|&owner| owner != conn);
        self.ticks.retain(|&(owner, _), _| owner != conn);
        self.bleed_damage.remove(&conn);
        self.scp956_enabled_at.remove(&conn);
        self.expires.retain(|&(owner, effect), _| {
            if owner != conn {
                return true;
            }
            Self::sync(conn, effect, 0, players, world);
            false
        });
        self.intensities.retain(|&(owner, _), _| owner != conn);
    }

    pub(crate) fn forget(&mut self, conn: ConnectionId) {
        self.marshmallow_holsters.retain(|&owner| owner != conn);
        self.expires.retain(|&(owner, _), _| owner != conn);
        self.intensities.retain(|&(owner, _), _| owner != conn);
        self.ticks.retain(|&(owner, _), _| owner != conn);
        self.bleed_damage.retain(|&owner, _| owner != conn);
        self.scp956_enabled_at.remove(&conn);
    }

    /// `PlayerEffectsController.ServerSendPulse<T>()`: sends `TargetRpcReceivePulse` to `target`
    /// and any spectators currently spectating `target` (`spectators`).
    #[allow(dead_code, clippy::too_many_arguments)]
    pub(crate) fn send_pulse(
        target: ConnectionId,
        spectators: &[ConnectionId],
        effect: Effect,
        players: &Players,
        world: &World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let Some(player) = players.get(target) else {
            return;
        };
        let (Some(component_index), Some(effect_index)) = (
            players.factory.component_index(PLAYER_EFFECTS_CONTROLLER),
            players.factory.effect_index(effect.script()),
        ) else {
            return;
        };
        let Ok(effect_index) = u8::try_from(effect_index) else {
            return;
        };
        let mut w = NetworkWriter::new();
        w.write_u8(effect_index);
        let call = RemoteCall {
            net_id: player.net_id,
            component_index,
            function_hash: function_hash(TARGET_RPC_RECEIVE_PULSE),
            payload: w.into_bytes(),
        };
        world.send_target_rpc(server, call.clone(), Some(target), RELIABLE, now);
        for &spec in spectators {
            if spec != target {
                world.send_target_rpc(server, call.clone(), Some(spec), RELIABLE, now);
            }
        }
    }

    fn sync(
        conn: ConnectionId,
        effect: Effect,
        intensity: u8,
        players: &Players,
        world: &mut World,
    ) {
        if let Some(player) = players.get(conn)
            && let Some(object) = world.get_mut(player.net_id)
        {
            players
                .factory
                .set_effect(object, effect.script(), intensity);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn traumatized_by_evil_is_a_distinct_effect_healed_by_scp500() {
        assert_eq!(
            by_name("TraumatizedByEvil"),
            Some(Effect::TraumatizedByEvil)
        );
        assert_eq!(by_name("Traumatized"), Some(Effect::Traumatized));
        assert_eq!(
            Effect::TraumatizedByEvil.script(),
            "CustomPlayerEffects.TraumatizedByEvil"
        );
        assert!(Effect::TraumatizedByEvil.heals_with(item::SCP500));
        assert!(!Effect::TraumatizedByEvil.heals_with(item::MEDKIT));
    }

    #[test]
    fn effect_names_match_as_prefixes() {
        assert_eq!(by_name("invig"), Some(Effect::Invigorated));
        assert_eq!(by_name("SCP207"), Some(Effect::Scp207));
        assert_eq!(by_name("Anti"), Some(Effect::AntiScp207));
        assert_eq!(by_name("deaf"), Some(Effect::Deafened));
        assert_eq!(by_name("invis"), Some(Effect::Invisible));
        assert_eq!(by_name("scp1344"), Some(Effect::Scp1344));
        assert_eq!(by_name("nope"), None);
        assert_eq!(Effect::Scp207.name(), "Scp207");
    }

    #[test]
    fn candy_effects_scale_movement_jumps_and_damage() {
        let close = |a: f32, b: f32| (a - b).abs() < 1e-6;
        let mobility = |effect: Effect, intensity| effect.mobility(intensity, 1.0, 1.0);
        assert!(close(
            mobility(Effect::MovementBoost, 25).movement_speed_multiplier,
            1.25
        ));
        assert!(close(
            mobility(Effect::Slowness, 25).movement_speed_multiplier,
            0.75
        ));
        assert_eq!(
            mobility(Effect::Slowness, 255).movement_speed_multiplier,
            0.0
        );
        assert_eq!(
            mobility(Effect::Invigorated, 10).stamina_usage_multiplier,
            0.0
        );
        assert!(close(Effect::Lightweight.jump_multiplier(60), 1.6));
        assert_eq!(Effect::MovementBoost.jump_multiplier(25), 1.0);
        // `BodyShotReduction` only covers the body, `DamageReduction` every hitbox.
        assert_eq!(Effect::BodyshotReduction.damage_multiplier(3, true), 0.875);
        assert_eq!(Effect::BodyshotReduction.damage_multiplier(3, false), 1.0);
        assert!(close(
            Effect::BodyshotReduction.damage_multiplier(9, true),
            0.85
        ));
        assert!(close(
            Effect::DamageReduction.damage_multiplier(40, false),
            0.8
        ));
        assert!(close(
            Effect::DamageReduction.damage_multiplier(40, true),
            0.8
        ));
        assert_eq!(Effect::rainbow_multiplier(0), 1.0);
        assert!(close(Effect::rainbow_multiplier(3), 0.35));
        assert!(close(Effect::rainbow_multiplier(200), 0.35));
        assert!(mobility(Effect::Slowness, 100).sprinting_disabled);
        assert!(!mobility(Effect::Slowness, 99).sprinting_disabled);
    }

    #[test]
    fn marshmallow_effect_scales_damage_and_movement_and_blocks_sprinting() {
        let marshmallow = Effect::MarshmallowEffect.mobility(1, 0.8, 1.0);
        assert!((marshmallow.movement_speed_multiplier - 1.55).abs() < 1e-6);
        // `MovementSpeedLimit = 0.5` only applies to the local player at intensity 255; a
        // dedicated server must keep the unlimited movement modifier.
        assert_eq!(marshmallow.movement_speed_limit, f32::MAX);
        assert!(marshmallow.sprinting_disabled);
        assert_eq!(marshmallow.stamina_usage_multiplier, 1.0);
        assert_eq!(marshmallow.stamina_regen_multiplier, 1.0);
        assert_eq!(Effect::MarshmallowEffect.damage_multiplier(1, true), 0.75);
        assert_eq!(
            Effect::MarshmallowEffect.damage_multiplier(255, false),
            0.75
        );
    }

    #[test]
    fn enabled_marshmallow_effect_is_included_in_the_aggregated_modifiers() {
        let mut effects = Effects::default();
        effects.expires.insert((1, Effect::MarshmallowEffect), 3.0);
        effects
            .intensities
            .insert((1, Effect::MarshmallowEffect), 1);
        let modifiers = effects.mobility(1, 2.0, 1.0);
        assert!((modifiers.movement_speed_multiplier - 1.55).abs() < 1e-6);
        assert!(modifiers.sprinting_disabled);
        assert_eq!(modifiers.movement_speed_limit, f32::MAX);
    }

    #[test]
    fn movement_effects_stack_and_expire_independently() {
        let mut effects = Effects::default();
        let conn = 1;
        for (effect, intensity, expires) in [
            (Effect::Disabled, 1, 8.0),
            (Effect::RainbowTaste, 1, 2.0),
            (Effect::PocketCorroding, 1, 4.0),
            (Effect::MovementBoost, 25, 3.0),
            (Effect::Invigorated, 1, 5.0),
            (Effect::Scp207, 1, 6.0),
        ] {
            effects.intensities.insert((conn, effect), intensity);
            effects.expires.insert((conn, effect), expires);
        }
        let mobility = |now| effects.mobility(conn, now, 0.8);
        let first = mobility(1.0);
        assert!((first.movement_speed_multiplier - 0.88 * 0.75 * 1.25).abs() < 1e-6);
        assert!(first.sprinting_disabled);
        assert_eq!(first.stamina_usage_multiplier, 0.0);
        assert!((mobility(2.0).movement_speed_multiplier - 0.8 * 0.75 * 1.25).abs() < 1e-6);
        assert!((mobility(4.0).movement_speed_multiplier - 0.8).abs() < 1e-6);
        assert!(!mobility(4.0).sprinting_disabled);
        assert_eq!(mobility(5.0).stamina_usage_multiplier, 0.0);
        assert_eq!(mobility(6.0).stamina_usage_multiplier, 1.0);
        assert_eq!(mobility(8.0), MobilityModifiers::default());
    }

    #[test]
    fn bleeding_damage_halves_and_stays_within_the_asset_limits() {
        let mut effects = Effects::default();
        effects.bleed_damage.insert(1, BLEED_MAX_DAMAGE);
        assert_eq!(effects.bleed_damage(1), 20.0);
        effects.halve_bleed_damage(1);
        assert_eq!(effects.bleed_damage(1), 10.0);
        for _ in 0..8 {
            effects.halve_bleed_damage(1);
        }
        assert_eq!(effects.bleed_damage(1), BLEED_MIN_DAMAGE);
    }

    #[test]
    fn ticking_effect_deadlines_follow_the_supplied_simulation_clock() {
        let mut effects = Effects::default();
        effects.ticks.insert(
            (1, Effect::Decontaminating),
            Ticks {
                interval: 1.0,
                next: 2.0,
                count: 0,
            },
        );
        assert!(effects.take_ticks(1.99).is_empty());
        assert_eq!(
            effects.take_ticks(2.01),
            vec![(1, Effect::Decontaminating, 0)]
        );
        assert_eq!(
            effects.take_ticks(3.01),
            vec![(1, Effect::Decontaminating, 1)]
        );
    }
}
