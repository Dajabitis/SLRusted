//! `StatusEffectBase` states, timed or (duration 0) until disabled, and the ticks of
//! `TickingEffectBase`. The player's SyncList carries their intensities.

use std::collections::HashMap;

use sl_net::{ConnectionId, world::World};

use crate::inventory::item;
use crate::players::Players;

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
}

impl Effect {
    fn script(self) -> &'static str {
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
        }
    }

    fn heals_with(self, item: i32) -> bool {
        match self {
            Self::Burned => matches!(item, item::MEDKIT | item::SCP500),
            Self::Concussed => matches!(item, item::SCP500 | item::ADRENALINE | item::PAINKILLERS),
            Self::Deafened => item == item::SCP500,
            _ => false,
        }
    }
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
        Self::sync(conn, effect, 1, players, world);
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

    pub(crate) fn advance(&mut self, now: f64, players: &Players, world: &mut World) {
        self.expires.retain(|&(conn, effect), expires| {
            if *expires > now {
                return true;
            }
            self.ticks.remove(&(conn, effect));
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
    }

    pub(crate) fn forget(&mut self, conn: ConnectionId) {
        self.expires.retain(|&(owner, _), _| owner != conn);
        self.ticks.retain(|&(owner, _), _| owner != conn);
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
