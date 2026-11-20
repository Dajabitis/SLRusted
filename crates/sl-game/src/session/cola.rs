//! The two cola effects (`Scp207`/`AntiScp207`, `CokeBase` with stacks): the drinks'
//! activation (`Scp207.OnEffectsActivated`/`AntiScp207.OnEffectsActivated`), the
//! `TickingEffectBase.OnTick` damage and healing over the extracted stack values, and the
//! `CokeBase.CheckConflicts` explosion after mixing them.

use std::collections::HashMap;

use sl_net::{ConnectionId, MirrorServer, world::World};
use sl_proto::CokeStack;

use super::Session;
use crate::damage::{DamageHandler, translation};
use crate::effects::Effect as Status;
use crate::geometry::Vec3;
use crate::inventory::item;
use crate::motor::state;
use crate::players::Players;

/// `Scp207.MaxColas`: the item stops raising the intensity here.
pub(crate) const MAX_COLAS: u8 = 4;

/// `CokeBase.ConflictExplosionDelay`: seconds between mixing the colas and the explosion.
const CONFLICT_EXPLOSION_DELAY: f64 = 1.05;

/// `Scp207`'s `StateMultipliers` (`CokeBase.GetMovementStateMultiplier`: walking with no
/// velocity counts as crouching).
fn scp207_multiplier(movement_state: u8, moving: bool) -> f32 {
    match movement_state {
        state::SPRINTING => 1.0,
        state::SNEAKING => 0.15,
        state::WALKING if moving => 0.6,
        state::WALKING | state::CROUCHING => 0.1,
        _ => 1.0,
    }
}

/// `AntiScp207`'s `StateMultipliers` (walking with no velocity counts as crouching).
fn anti_scp207_multiplier(movement_state: u8, moving: bool) -> f32 {
    match movement_state {
        state::CROUCHING => 1.0,
        state::SNEAKING => 0.7,
        state::WALKING if moving => 0.6,
        state::WALKING => 1.0,
        state::SPRINTING => 0.1,
        _ => 1.0,
    }
}

/// The cola state of the session: the conflict explosions on their timers and the previous
/// tick's positions, for the stationary check of `GetMovementStateMultiplier`.
#[derive(Default)]
pub(crate) struct Colas {
    explosions: Vec<(ConnectionId, Status, f64)>,
    last_positions: HashMap<ConnectionId, Vec3>,
}

/// `CokeBase.IntensityChanged`: the stack for an intensity, clamped to the array as the game
/// does (`Mathf.Clamp(newState, 0, StackMultipliers.Length - 1)`).
fn stack(stacks: &[CokeStack], intensity: u8) -> Option<&CokeStack> {
    if stacks.is_empty() {
        return None;
    }
    let index = (intensity as usize).min(stacks.len() - 1);
    stacks.get(index)
}

impl Session {
    /// The effect of a cola item.
    pub(crate) fn cola_effect(item: i32) -> Option<Status> {
        match item {
            item::SCP207 => Some(Status::Scp207),
            item::ANTI_SCP207 => Some(Status::AntiScp207),
            _ => None,
        }
    }

    /// The tick amount of a cola effect (its damage for `Scp207`, its heal for `AntiScp207`).
    fn cola_amount(&self, conn: ConnectionId, effect: Status, players: &Players) -> Option<f32> {
        let stacks = players.factory.cola_stacks(effect.script())?;
        Some(if effect == Status::Scp207 {
            stack(stacks, self.effects.intensity(conn, effect))?.damage_amount
        } else {
            stack(stacks, self.effects.intensity(conn, effect))?.heal_amount
        })
    }

    /// `CokeBase.MovementSpeedMultiplier`: the current stack's speed multiplier of the cola
    /// that is on (1 without one; `Vitality` overriding it is not ported).
    pub(crate) fn cola_speed_multiplier(&self, conn: ConnectionId, players: &Players) -> f32 {
        for effect in [Status::Scp207, Status::AntiScp207] {
            if self.effects.intensity(conn, effect) == 0 {
                continue;
            }
            let Some(stacks) = players.factory.cola_stacks(effect.script()) else {
                continue;
            };
            if let Some(stack) = stack(stacks, self.effects.intensity(conn, effect)) {
                return stack.speed_multiplier;
            }
        }
        1.0
    }

    /// `Scp207.OnEffectsActivated`/`AntiScp207.OnEffectsActivated` for a drink that finished
    /// its use: the cola effect's intensity goes up (`Scp207` also refills the stamina), and
    /// mixing the colas schedules the conflict explosion.
    pub(crate) fn activate_cola(
        &mut self,
        conn: ConnectionId,
        item_type: i32,
        players: &Players,
        world: &mut World,
    ) {
        let Some(effect) = Self::cola_effect(item_type) else {
            return;
        };
        // Scp207.OnEffectsActivated refills the stamina before it raises the intensity, so
        // this happens even at the maximum and when the colas conflict.
        if effect == Status::Scp207 {
            if let Some(m) = self.motors.get_mut(&conn) {
                m.set_stamina(1.0);
            }
            if self.effects.intensity(conn, Status::Scp1853) > 0 {
                self.on_scp1853_cola_conflict(conn, self.simulation_now, players, world);
            }
        }
        let current = self.effects.intensity(conn, effect);
        if current >= MAX_COLAS {
            return;
        }
        if let Some(exploding) = self.effects.change_state(
            conn,
            effect,
            current + 1,
            self.simulation_now,
            players,
            world,
        ) {
            self.cola.explosions.push((
                conn,
                exploding,
                self.simulation_now + CONFLICT_EXPLOSION_DELAY,
            ));
        }
    }

    /// The due conflict explosions and the cola's own cleanup once its effect is gone.
    pub(crate) fn update_cola(
        &mut self,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
        simulation_now: f64,
    ) {
        let due: Vec<(ConnectionId, Status)> = self
            .cola
            .explosions
            .iter()
            .filter(|(.., at)| *at <= simulation_now)
            .map(|(conn, effect, _)| (*conn, *effect))
            .collect();
        self.cola.explosions.retain(|(.., at)| *at > simulation_now);
        for (conn, effect) in due {
            // CokeBase.Disabled clears the timer, so the effect must still be on; the owner
            // must still be a living human with a position to explode at.
            if !self.effects.active(conn, effect, simulation_now) {
                continue;
            }
            let Some(role) = self.roles.get(&conn).filter(|r| r.is_alive()) else {
                continue;
            };
            let position = role.position;
            let Some(attacker) = self.attacker(conn, players) else {
                continue;
            };
            self.explode_consumable(
                position,
                crate::damage::explosion_type::COLA,
                conn,
                &attacker,
                players,
                world,
                server,
                now,
            );
        }
        // AntiScp207.Disabled: its growing AHP process decays at 1 per second again. The
        // effect must simply be gone; `stop_cola` finds the process by its marker.
        let stopped: Vec<ConnectionId> = self
            .health
            .keys()
            .copied()
            .filter(|&conn| {
                !self
                    .effects
                    .active(conn, Status::AntiScp207, simulation_now)
            })
            .collect();
        for conn in stopped {
            if let Some(h) = self.health.get_mut(&conn) {
                h.ahp.stop_cola();
            }
        }
        self.cola.last_positions.retain(|&conn, _| {
            self.effects.active(conn, Status::Scp207, simulation_now)
                || self
                    .effects
                    .active(conn, Status::AntiScp207, simulation_now)
        });
    }

    /// One `TickingEffectBase.OnTick` of a cola effect, dispatched from the tick loop of
    /// `update_decontamination`.
    pub(crate) fn cola_tick(
        &mut self,
        conn: ConnectionId,
        effect: Status,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let Some(role) = self.roles.get(&conn).filter(|r| r.is_alive()) else {
            return;
        };
        if !self.health.contains_key(&conn) {
            return;
        }
        let Some(amount) = self.cola_amount(conn, effect, players) else {
            return;
        };
        let (movement, position) = match self.fpc.get(&conn) {
            Some(f) => (f.movement_state, Some(self.waypoints.world(&f.position))),
            None => (state::WALKING, Some(role.position)),
        };
        // GetMovementStateMultiplier: walking counts as crouching at no velocity, so a
        // position unchanged since the previous tick means standing still.
        let moving = self
            .cola
            .last_positions
            .get(&conn)
            .is_some_and(|previous| Some(*previous) != position);
        if let Some(position) = position {
            self.cola.last_positions.insert(conn, position);
        }
        let multiplier = if effect == Status::Scp207 {
            scp207_multiplier(movement, moving)
        } else {
            anti_scp207_multiplier(movement, moving)
        };
        match effect {
            Status::Scp207 => {
                let handler = DamageHandler::universal(amount * multiplier, translation::SCP207);
                self.deal_damage(conn, handler, None, players, world, server, now);
            }
            Status::AntiScp207 => {
                if let Some(h) = self.health.get_mut(&conn) {
                    let grow = h.health >= h.max_health;
                    if !grow {
                        h.health = (h.health + amount * multiplier).min(h.max_health);
                    }
                    h.ahp.update_cola(amount * multiplier, grow);
                    self.send_health(conn, players, server, now);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cola_multipliers_follow_the_state_tables() {
        // Scp207: sprint 1.0, walk 0.6, sneak 0.15, crouch 0.1; a still walk is a crouch.
        assert_eq!(scp207_multiplier(state::SPRINTING, true), 1.0);
        assert_eq!(scp207_multiplier(state::WALKING, true), 0.6);
        assert_eq!(scp207_multiplier(state::WALKING, false), 0.1);
        assert_eq!(scp207_multiplier(state::SNEAKING, true), 0.15);
        assert_eq!(scp207_multiplier(state::CROUCHING, true), 0.1);
        // AntiScp207: crouch 1.0, sneak 0.7, walk 0.6, sprint 0.1.
        assert_eq!(anti_scp207_multiplier(state::SPRINTING, true), 0.1);
        assert_eq!(anti_scp207_multiplier(state::WALKING, true), 0.6);
        assert_eq!(anti_scp207_multiplier(state::WALKING, false), 1.0);
        assert_eq!(anti_scp207_multiplier(state::SNEAKING, true), 0.7);
        assert_eq!(anti_scp207_multiplier(state::CROUCHING, true), 1.0);
    }

    #[test]
    fn cola_stacks_clamp_to_the_array() {
        let stacks = [
            CokeStack {
                speed_multiplier: 1.0,
                damage_amount: 1.0,
                heal_amount: 0.0,
            },
            CokeStack {
                speed_multiplier: 1.15,
                damage_amount: 1.5,
                heal_amount: 0.0,
            },
            CokeStack {
                speed_multiplier: 1.3,
                damage_amount: 2.5,
                heal_amount: 0.0,
            },
            CokeStack {
                speed_multiplier: 1.45,
                damage_amount: 4.0,
                heal_amount: 0.0,
            },
        ];
        assert_eq!(stack(&stacks, 0).unwrap().damage_amount, 1.0);
        assert_eq!(stack(&stacks, 1).unwrap().damage_amount, 1.5);
        assert_eq!(stack(&stacks, 4).unwrap().damage_amount, 4.0);
        assert_eq!(stack(&stacks, 200).unwrap().damage_amount, 4.0);
        assert!(stack(&[], 1).is_none());
    }
}
