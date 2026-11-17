//! The server's copy of every first person player's movement (`FirstPersonMovementModule`
//! updated on the server): stamina and the synced movement state, the position the server
//! accepts from the client, grounding and fall damage.

use mirror_proto::{NetworkWriter, message_id, pack};
use sl_net::server::RELIABLE;
use sl_net::world::{HOST_CONNECTION, World};
use sl_net::{ConnectionId, MirrorServer};
use sl_physics::Filter;

use super::Session;
use crate::damage::{DamageHandler, Outcome, translation};
use crate::effects::Effect as Status;
use crate::motor::{
    Capsule, Follow, OVERRIDE_COOLDOWN, Stamina, StaminaSettings, Vertical, follow, role_speed,
    state as movement, sweep,
};
use crate::players::Players;
use crate::roles::is_human;
use crate::stats::{StatValues, SyncMode};
use crate::waypoints::RelativePosition;

pub(super) const FALL_DAMAGE_MESSAGE: &str =
    "PlayerRoles.FirstPersonControl.NetworkMessages.FpcFallDamageMessage";
/// `StaminaStat`'s index among the synced stats.
const STAMINA_SYNC_ID: u8 = 2;

/// What the server keeps of a player's movement module besides its synced `FpcState`.
#[derive(Clone, Debug)]
pub(crate) struct Motor {
    /// `CurrentMovementState`: what the client asked for.
    requested: u8,
    /// `FpcMotor.ReceivedPosition`.
    received: Option<RelativePosition>,
    stamina: Stamina,
    /// The stamina last sent (`SyncedStatBase._lastSent`).
    sent_stamina: u8,
    vertical: Vertical,
    /// `_fallDamageImmunity` was started at this time.
    immunity_since: f64,
    /// `_lastOverrideTime`.
    last_override: f64,
    /// SCP-173: when it was last not observed (`Scp173MovementModule._lookStopwatch`).
    free_at: f64,
}

impl Motor {
    pub(super) fn new(role: i8, settings: &StaminaSettings, now: f64) -> Self {
        let stamina = Stamina::new(is_human(role), settings, now);
        Self {
            requested: movement::WALKING,
            received: None,
            sent_stamina: stamina.synced(),
            stamina,
            vertical: Vertical::default(),
            immunity_since: now,
            last_override: f64::NEG_INFINITY,
            free_at: now,
        }
    }

    /// The server moved the player: what the client sent before no longer applies.
    pub(super) fn on_server_moved(&mut self) {
        self.received = None;
        self.vertical.reset();
    }

    /// `FpcSyncData.TryApply` and `FpcFromClientMessage.ProcessMessage`: the requested state,
    /// the position and a jump request from `FpcFromClientMessage`.
    pub(super) fn receive(&mut self, state: u8, position: Option<RelativePosition>, jump: bool) {
        self.requested = state;
        if position.is_some() {
            self.received = position;
        }
        if jump {
            self.vertical.wants_jump = true;
        }
    }

    /// Adrenaline and the like set the stamina directly.
    pub(super) fn set_stamina(&mut self, value: f32) {
        self.stamina.value = value.clamp(0.0, 1.0);
    }
}

impl Session {
    /// `FirstPersonMovementModule.UpdateMovement` on the server for every player, once per
    /// update before positions are distributed.
    pub(super) fn update_movement(
        &mut self,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        dt: f32,
        now: f64,
    ) {
        let mut conns: Vec<ConnectionId> = self.motors.keys().copied().collect();
        conns.sort_unstable();
        for conn in conns {
            self.update_motor(conn, players, world, server, dt, now);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn update_motor(
        &mut self,
        conn: ConnectionId,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        dt: f32,
        now: f64,
    ) {
        let Some(role) = self.roles.get(&conn).map(|r| r.role) else {
            return;
        };
        let Some(stats) = self.spawnpoints.stats(role as i32) else {
            return;
        };
        let active_time = now - self.role_started_at.get(&conn).copied().unwrap_or(now);
        // Inventory.UpdateMovementModifiers: body armor, equipped item modifiers (firearms,
        // Micro-HID, Jailbird), Invigorated, Scp207 and Scp1853.
        let (armor_use, armor_speed) = self
            .inventories
            .as_ref()
            .and_then(|i| i.armor_mobility(conn))
            .map_or((1.0, 1.0), |a| a.multipliers(self.team_of(conn) as u8));
        let cam_forward = self
            .roles
            .get(&conn)
            .map_or([0.0, 0.0, 1.0], |r| self.camera(conn, r).forward());
        let scp1853_immune =
            crate::scp1853::heavy_item_immune(self.effects.intensity(conn, Status::Scp1853));
        let item_mobility = self
            .inventories
            .as_ref()
            .map_or_else(Default::default, |i| {
                i.equipped_mobility(conn, cam_forward, scp1853_immune)
            });
        let inv_stamina_mod = armor_use * item_mobility.stamina_usage_multiplier;
        let inv_speed_mult = armor_speed * item_mobility.movement_speed_multiplier;
        let inv_speed_limit = item_mobility.movement_speed_limit;
        let inv_sprint_mult = if item_mobility.sprinting_disabled {
            0.0
        } else {
            1.0
        };
        if is_human(role)
            && let Some(handle) = players.get(conn)
            && let Some(object) = world.get_mut(handle.net_id)
        {
            let _ = players.factory.set(
                object,
                "InventorySystem.Inventory",
                "_syncStaminaModifier",
                serde_json::json!(inv_stamina_mod),
            );
            let _ = players.factory.set(
                object,
                "InventorySystem.Inventory",
                "_syncMovementMultiplier",
                serde_json::json!(inv_speed_mult),
            );
            let _ = players.factory.set(
                object,
                "InventorySystem.Inventory",
                "_syncMovementLimiter",
                serde_json::json!(inv_speed_limit),
            );
            let _ = players.factory.set(
                object,
                "InventorySystem.Inventory",
                "_syncSprintMultiplier",
                serde_json::json!(inv_sprint_mult),
            );
        }
        let uses_stamina = !self
            .effects
            .active(conn, Status::Invigorated, self.simulation_now)
            && self.effects.intensity(conn, Status::Scp207) == 0;
        let usage = if uses_stamina { inv_stamina_mod } else { 0.0 };
        let cola_speed = self.cola_speed_multiplier(conn, players);
        let scp173 = self
            .scp173
            .get(&conn)
            .map(|s| (s.is_observed(), s.breakneck_active()));
        let player_mask = self.physics.as_ref().and_then(|p| {
            p.layers
                .index("Player")
                .map(|layer| p.layers.colliding_with(layer))
        });
        let (Some(motor), Some(fpc)) = (self.motors.get_mut(&conn), self.fpc.get_mut(&conn)) else {
            return;
        };
        let requested = stats.speeds.validate(motor.requested);
        fpc.movement_state = motor.stamina.update_with_regen(
            requested,
            dt,
            active_time,
            usage,
            item_mobility.stamina_regen_multiplier,
            item_mobility.sprinting_disabled,
            now,
        );
        let stamina = motor.stamina.synced();
        let stamina_changed = stamina != motor.sent_stamina;
        motor.sent_stamina = stamina;

        if scp173.is_some_and(|(observed, _)| !observed) {
            motor.free_at = now;
        }
        let (role_speed, jump_speed) = role_speed(
            role,
            &stats.speeds,
            fpc.movement_state,
            scp173.map(|(observed, breakneck)| (observed, breakneck, now - motor.free_at)),
        );
        let start = self.waypoints.world(&fpc.position);
        let mut position = start;
        let mut rejected = false;
        let mut landing = None;
        match (&self.physics, player_mask) {
            (Some(physics), Some(mask)) => {
                let solid = Filter::solid(mask);
                let capsule = Capsule {
                    radius: stats.radius,
                    height: stats.height,
                    step_offset: stats.step_offset,
                    skin_width: stats.skin_width,
                };
                let mut rise = 0.0;
                if let Some(received) = motor.received {
                    let target = self.waypoints.world(&received);
                    rise = target[1] - position[1];
                    let limit = jump_speed.max(motor.vertical.speed());
                    let step = capsule.step_offset(rise, jump_speed);
                    let max_horiz_speed =
                        (role_speed * inv_speed_mult * cola_speed).min(inv_speed_limit);
                    let result =
                        follow(position, target, max_horiz_speed, limit, dt, |from, to| {
                            sweep(from, to, &capsule, step, |o, dir, max| {
                                physics
                                    .sphere_cast(o, capsule.radius, dir, max, solid)
                                    .map(|h| (h.distance, h.normal))
                            })
                        });
                    match result {
                        Follow::Moved(p) => position = p,
                        Follow::Rejected => {
                            if now - motor.last_override >= OVERRIDE_COOLDOWN {
                                motor.last_override = now;
                                rejected = true;
                            }
                        }
                    }
                }
                // FpcMotor.UpdatePosition: gravity, jumps and the ground.
                let step = motor.vertical.step(
                    position,
                    &capsule,
                    capsule.step_offset(rise, jump_speed),
                    jump_speed,
                    dt,
                    |origin, dir, max| {
                        physics
                            .sphere_cast(origin, capsule.radius, [0.0, dir, 0.0], max, solid)
                            .map(|h| h.distance)
                    },
                );
                position[1] = step.y;
                fpc.grounded = motor.vertical.grounded;
                landing = step
                    .landed
                    .zip(stats.fall_damage)
                    .and_then(|(speed, fall)| fall.on_landing(speed, now - motor.immunity_since));
            }
            // Without a collision world the client's position is taken as is.
            _ => {
                if let Some(received) = motor.received {
                    position = self.waypoints.world(&received);
                }
            }
        }
        let moved = position != start;
        if moved {
            fpc.position = match motor.received {
                Some(r) if self.waypoints.world(&r) == position => r,
                _ => self.waypoints.relative(position),
            };
        }
        let relative = fpc.position;

        if moved {
            if let Some(r) = self.roles.get_mut(&conn) {
                r.position = position;
            }
            self.record_position(conn, position, now);
        }
        if rejected {
            self.send_position_override(conn, relative, server, now);
        }
        if stamina_changed && let Some(target) = players.get(conn) {
            let stat = StatValues {
                sync_id: STAMINA_SYNC_ID,
                mode: SyncMode::PrivateAndSpectators,
                current: vec![stamina],
                max: Vec::new(),
            };
            self.send_current_stat(conn, target.net_id, &stat, server, now);
        }
        if let Some(damage) = landing {
            self.fall_damage(conn, damage, role, relative, players, world, server, now);
        }
    }

    /// `FpcMotor.ServerProcessFall`: the damage, then `FpcFallDamageMessage` to everyone when
    /// it was dealt.
    #[allow(clippy::too_many_arguments)]
    fn fall_damage(
        &mut self,
        conn: ConnectionId,
        damage: f32,
        role: i8,
        position: RelativePosition,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let handler = DamageHandler::universal(damage, translation::FALLDOWN);
        let (outcome, _) = self.deal_damage(conn, handler, None, players, world, server, now);
        if outcome == Outcome::Nothing {
            return;
        }
        let Some(handle) = players.get(conn) else {
            return;
        };
        let alive = self.roles.get(&conn).is_some_and(|r| r.is_alive());
        let mut w = NetworkWriter::new();
        write_fall_damage(&mut w, alive.then_some(handle.player_id), position, role);
        let packet = pack(message_id(FALL_DAMAGE_MESSAGE), w.as_bytes());
        for &receiver in &self.order {
            if receiver != HOST_CONNECTION {
                server.send_packed(receiver, &packet, RELIABLE, now);
            }
        }
    }

    /// `FirstPersonMovementModule.ServerOverridePosition`.
    pub(super) fn send_position_override(
        &self,
        conn: ConnectionId,
        position: RelativePosition,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let mut w = NetworkWriter::new();
        position.write(&mut w);
        server.send_packed(
            conn,
            &pack(self.position_override_id, w.as_bytes()),
            RELIABLE,
            now,
        );
    }
}

/// `FpcFallDamageMessage.Write`: the living player, or (after a deadly fall) no player, the
/// position and the role it had.
fn write_fall_damage(
    w: &mut NetworkWriter,
    alive_player: Option<i32>,
    position: RelativePosition,
    role: i8,
) {
    match alive_player {
        Some(id) => crate::fpc::write_player_id(w, id),
        None => {
            crate::fpc::write_player_id(w, 0);
            position.write(w);
            w.write_i8(role);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fall_damage_message_names_the_living_player_or_the_place() {
        let mut w = NetworkWriter::new();
        write_fall_damage(&mut w, Some(3), RelativePosition::NONE, 1);
        assert_eq!(w.as_bytes(), &[3]);
        let mut w = NetworkWriter::new();
        let at = RelativePosition {
            waypoint: 40,
            x: 1,
            y: 2,
            z: 3,
            out_of_range: false,
        };
        write_fall_damage(&mut w, None, at, 1);
        let mut expected = NetworkWriter::new();
        expected.write_u8(0);
        at.write(&mut expected);
        expected.write_i8(1);
        assert_eq!(w.as_bytes(), expected.as_bytes());
    }

    #[test]
    fn motor_forgets_the_client_position_when_the_server_moves_it() {
        let mut m = Motor::new(
            crate::roles::role::CLASS_D,
            &StaminaSettings::default(),
            0.0,
        );
        m.receive(movement::SPRINTING, Some(RelativePosition::NONE), false);
        m.receive(movement::WALKING, None, true);
        assert_eq!(m.received, Some(RelativePosition::NONE));
        assert_eq!(m.requested, movement::WALKING);
        assert!(m.vertical.wants_jump);
        m.on_server_moved();
        assert_eq!(m.received, None);
        assert!(!m.vertical.wants_jump);
        m.set_stamina(2.0);
        assert_eq!(m.stamina.value, 1.0);
    }
}
