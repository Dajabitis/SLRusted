//! `StatusEffectBase` states, timed or (duration 0) until disabled, and the ticks of
//! `TickingEffectBase`. The player's SyncList carries their intensities.

use std::collections::HashMap;

use mirror_proto::{NetworkWriter, RemoteCall, function_hash};
use sl_net::server::RELIABLE;
use sl_net::{ConnectionId, MirrorServer, world::World};

use crate::inventory::item;
use crate::players::Players;

#[allow(dead_code)]
const PLAYER_EFFECTS_CONTROLLER: &str = "PlayerEffectsController";
#[allow(dead_code)]
const TARGET_RPC_RECEIVE_PULSE: &str = "System.Void PlayerEffectsController::TargetRpcReceivePulse(Mirror.NetworkConnection,System.Byte)";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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
}

/// `PlayerEffectsController.AllEffects`, the order `TryGetEffect` searches.
pub(crate) const ALL: [Effect; 18] = [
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
];

impl Effect {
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

    fn heals_with(self, item: i32) -> bool {
        match self {
            Self::Burned => matches!(item, item::MEDKIT | item::SCP500),
            Self::Concussed => matches!(item, item::SCP500 | item::ADRENALINE | item::PAINKILLERS),
            Self::Deafened | Self::Scp1853 | Self::Poisoned => item == item::SCP500,
            // CokeBase.IsHealable: SCP-500's UseMedicalItem disables both colas.
            Self::Scp207 | Self::AntiScp207 => item == item::SCP500,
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
}

impl Effects {
    pub(crate) fn enable(
        &mut self,
        conn: ConnectionId,
        effect: Effect,
        duration: f32,
        now: f64,
        players: &Players,
        world: &mut World,
    ) {
        if !duration.is_finite() || duration <= 0.0 {
            return;
        }
        let expires = self.expires.entry((conn, effect)).or_insert(now);
        *expires = expires.max(now) + f64::from(duration);
        self.intensities.insert((conn, effect), 1);
        Self::sync(conn, effect, 1, players, world);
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
        self.intensities.insert((conn, effect), 1);
        Self::sync(conn, effect, 1, players, world);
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
        }
        self.intensities.insert((conn, effect), intensity);
        Self::sync(conn, effect, intensity, players, world);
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
        let expires = if duration > 0.0 {
            now + f64::from(duration)
        } else {
            f64::INFINITY
        };
        if self.expires.insert((conn, effect), expires).is_none() {
            self.restart_ticks(conn, effect, now, players);
        }
        self.intensities.insert((conn, effect), intensity);
        Self::sync(conn, effect, intensity, players, world);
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
            self.intensities.insert((conn, effect), intensity);
            Self::sync(conn, effect, intensity, players, world);
        }
    }

    pub(crate) fn advance(&mut self, now: f64, players: &Players, world: &mut World) {
        self.expires.retain(|&(conn, effect), expires| {
            if *expires > now {
                return true;
            }
            self.ticks.remove(&(conn, effect));
            self.intensities.remove(&(conn, effect));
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
        self.expires.retain(|&(owner, effect), _| {
            if owner != conn || !effect.heals_with(item) {
                return true;
            }
            self.ticks.remove(&(owner, effect));
            self.intensities.remove(&(owner, effect));
            Self::sync(conn, effect, 0, players, world);
            false
        });
    }

    pub(crate) fn reset(&mut self, conn: ConnectionId, players: &Players, world: &mut World) {
        self.ticks.retain(|&(owner, _), _| owner != conn);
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
        self.expires.retain(|&(owner, _), _| owner != conn);
        self.intensities.retain(|&(owner, _), _| owner != conn);
        self.ticks.retain(|&(owner, _), _| owner != conn);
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
