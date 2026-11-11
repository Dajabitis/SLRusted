//! Timed `StatusEffectBase` states. The player's SyncList carries their intensities.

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

#[derive(Default)]
pub(crate) struct Effects {
    expires: HashMap<(ConnectionId, Effect), f64>,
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

    pub(crate) fn active(&self, conn: ConnectionId, effect: Effect, now: f64) -> bool {
        self.expires.get(&(conn, effect)).is_some_and(|t| *t > now)
    }

    pub(crate) fn advance(&mut self, now: f64, players: &Players, world: &mut World) {
        self.expires.retain(|&(conn, effect), expires| {
            if *expires > now {
                return true;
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
        self.expires.retain(|&(owner, effect), _| {
            if owner != conn || !effect.heals_with(item) {
                return true;
            }
            Self::sync(conn, effect, 0, players, world);
            false
        });
    }

    pub(crate) fn reset(&mut self, conn: ConnectionId, players: &Players, world: &mut World) {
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
