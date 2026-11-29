//! `Session` integration for `Scp018Projectile` (flyby player damage, bounce window/door damage
//! and the `ExplosionType.SCP018` detonation) and `Scp2176Projectile` (`ServerShatter`: room
//! light flicker, `HczTesla` `ServerOverloadTesla`, and `DoorVariant.DoorsByRoom`
//! `Lockdown2176`).

use mirror_proto::{NetworkWriter, message_id, pack};
use sl_net::server::RELIABLE;
use sl_net::{ConnectionId, MirrorServer, world::World};

use super::Session;
use crate::damage::{DamageHandler, Kind, explosion_type};
use crate::doors::{DoorOp, damage_type};
use crate::geometry::{Vec3, length, ray_capsule, scale, sub};
use crate::grenades::{Blast, Config, Projectile, Scp018Event, scp018, scp2176};
use crate::inventory::item;
use crate::players::Players;
use crate::roles::is_scp;

/// `MapGeneration.RoomName.HczTesla`.
const ROOM_HCZ_TESLA: i32 = 25;
/// `Scp2176Projectile.LockdownDisableValue`: a light that is already off only flickers this long.
const LOCKDOWN_DISABLE_TIME: f32 = 0.1;

impl Session {
    /// One step of an activated SCP-018: a bounce damages the windows and doors it touched, a
    /// flyby sweep damages the players it passed through.
    pub(crate) fn apply_scp018_event(
        &mut self,
        event: Scp018Event,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let Some(config) = self.grenades.configs.get(&event.item).cloned() else {
            return;
        };
        let Blast::Scp018(cfg) = &config.blast else {
            return;
        };
        match event.event {
            scp018::Event::BounceSound { vel_sqr } => {
                world.send_rpc(
                    server,
                    scp018::bounce_rpc(event.net_id, config.component, vel_sqr),
                    true,
                    RELIABLE,
                    now,
                );
            }
            scp018::Event::Bounce { position, damage } => {
                // `_damagedPlayersSinceLastBounce.Clear()`.
                self.scp018_damaged.remove(&event.net_id);
                self.scp018_bounce(cfg, position, damage, event.attacker.role, world);
            }
            scp018::Event::Flyby {
                from,
                to,
                velocity,
                damage,
                ignore_ff,
            } => {
                self.scp018_flyby(
                    cfg, &event, from, to, velocity, damage, ignore_ff, players, world, server, now,
                );
            }
        }
    }

    /// `Scp018Projectile.RegisterBounce`: `OverlapSphere(point, _bounceHitregRadius)` over
    /// `Door` and `Glass`, damaging `BreakableWindow`s and doors (`_doorDamageMultiplier`).
    fn scp018_bounce(
        &mut self,
        cfg: &scp018::Config,
        point: Vec3,
        damage: f32,
        attacker_role: i8,
        world: &mut World,
    ) {
        let groups: Vec<u32> = {
            let Some(physics) = self.physics.as_ref() else {
                return;
            };
            let mask = physics.layers().mask(&["Door", "Glass"]);
            let mut groups: Vec<u32> = physics
                .overlap_sphere(point, cfg.bounce_hitreg_radius, mask)
                .into_iter()
                .map(|overlap| overlap.group)
                .filter(|group| *group != 0)
                .collect();
            groups.sort_unstable();
            groups.dedup();
            groups
        };
        let scp = is_scp(attacker_role);
        for group in groups {
            if self.windows.handles(group) {
                self.windows.apply_damage(
                    group,
                    damage,
                    scp,
                    &self.schema,
                    world,
                    self.physics.as_mut(),
                );
                continue;
            }
            if self.door_targets.contains_key(&group) {
                self.pending_door_ops.push(DoorOp::DamageByNetId {
                    net_id: group,
                    damage: damage * cfg.door_damage_multiplier,
                    damage_type: damage_type::GRENADE,
                });
            }
        }
    }

    /// `Scp018Projectile.Update`: `OverlapCapsuleNonAlloc(_prevFlybyPos, position,
    /// _flybyHitregRadius)` on the `Hitbox` layer, once per player per bounce.
    #[allow(clippy::too_many_arguments)]
    fn scp018_flyby(
        &mut self,
        cfg: &scp018::Config,
        event: &Scp018Event,
        from: Vec3,
        to: Vec3,
        velocity: Vec3,
        damage: f32,
        ignore_ff: bool,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let delta = sub(to, from);
        let distance = length(delta);
        if distance <= f32::EPSILON {
            return;
        }
        let direction = scale(delta, 1.0 / distance);
        let mut hits = Vec::new();
        for &conn in &self.order {
            if self
                .scp018_damaged
                .get(&event.net_id)
                .is_some_and(|damaged| damaged.contains(&conn))
            {
                continue;
            }
            let Some(role) = self.roles.get(&conn).filter(|role| role.is_alive()) else {
                continue;
            };
            let stats = self.spawnpoints.stats(role.role as i32);
            let (radius, height) = stats.map_or((0.36, 1.8), |s| (s.radius, s.height));
            let scale = self.scale(conn);
            let radius = radius * scale[0].max(scale[2]);
            let height = height * scale[1];
            if ray_capsule(
                from,
                direction,
                distance,
                role.position,
                height / 2.0,
                radius + cfg.flyby_hitreg_radius,
            )
            .is_some()
            {
                hits.push(conn);
            }
        }
        if hits.is_empty() {
            return;
        }
        let attacker = players
            .get(event.owner)
            .filter(|player| player.net_id == event.attacker.net_id)
            .map(|_| event.owner);
        for conn in hits {
            self.scp018_damaged
                .entry(event.net_id)
                .or_default()
                .insert(conn);
            let victim_scp = self.roles.get(&conn).is_some_and(|role| is_scp(role.role));
            let handler = DamageHandler {
                attacker: Some(event.attacker.clone()),
                damage: if victim_scp {
                    damage * cfg.scp_damage_multiplier
                } else {
                    damage
                },
                kind: Kind::Scp018 {
                    impact_velocity: velocity,
                    ignore_ff,
                },
            };
            self.deal_damage(conn, handler, attacker, players, world, server, now);
        }
    }

    /// The final `ServerFuseEnd` of an SCP throwable.
    pub(crate) fn detonate_scp_throwable(
        &mut self,
        projectile: Projectile,
        config: &Config,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        match &config.blast {
            Blast::Scp018(_) => {
                // `ExplosionUtils.ServerExplode(position, PreviousOwner, ExplosionType.SCP018)`:
                // the HE effect message, then the HE settings with the SCP018 explosion type.
                if let Some(he) = self.grenades.configs.get(&item::GRENADE_HE).cloned()
                    && let Blast::He(settings) = &he.blast
                {
                    let mut w = NetworkWriter::new();
                    w.write_u8(item::GRENADE_HE as u8);
                    self.waypoints.relative(projectile.position).write(&mut w);
                    self.broadcast_grenade(
                        &pack(message_id(crate::grenades::EXPLOSION), w.as_bytes()),
                        server,
                        now,
                    );
                    let attacker = players
                        .get(projectile.owner)
                        .filter(|player| player.net_id == projectile.attacker.net_id)
                        .map(|_| projectile.owner);
                    self.explode_blast(
                        settings,
                        projectile.position,
                        explosion_type::SCP018,
                        attacker,
                        &projectile.attacker,
                        players,
                        world,
                        server,
                        now,
                    );
                }
            }
            Blast::Scp2176(cfg) => {
                // `EffectGrenade.ServerFuseEnd`: `ServerSpawnEffect` with the item id, then
                // `Scp2176Projectile.ServerShatter`.
                let message =
                    projectile.explosion_message(self.waypoints.relative(projectile.position));
                self.broadcast_grenade(&message, server, now);
                self.shatter_scp2176(cfg, projectile.position, world, server, now);
            }
            _ => {}
        }
        self.scp018_damaged.remove(&projectile.net_id);
        projectile.destroy(world, server, now);
    }

    /// `Scp2176Projectile.ServerShatter`: the room's lights, the `HczTesla` gate and the
    /// `Lockdown2176` door pass.
    pub(crate) fn shatter_scp2176(
        &mut self,
        cfg: &scp2176::Config,
        position: Vec3,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let Some(room) = self.rooms.room_at(position, self.physics.as_ref()) else {
            return;
        };
        let tesla = if self.rooms.room_name(room) == Some(ROOM_HCZ_TESLA) {
            self.teslas
                .gate_positions()
                .find(|(_, gate)| self.rooms.room_at(*gate, self.physics.as_ref()) == Some(room))
                .map(|(id, _)| id)
        } else {
            None
        };
        let duration = cfg.lockdown_duration;
        if let Some(gate) = tesla {
            // `ServerOverloadTesla`: the enabled lights flicker for `LockdownDuration - 1`.
            self.facility.flicker_room_lights(
                &self.schema,
                world,
                room,
                duration - 1.0,
                LOCKDOWN_DISABLE_TIME,
            );
            self.overload_tesla_2176(gate, duration, world, server, now);
        } else {
            self.facility.flicker_room_lights(
                &self.schema,
                world,
                room,
                duration,
                LOCKDOWN_DISABLE_TIME,
            );
        }
        self.pending_door_ops.push(DoorOp::LockdownRoom2176 {
            room,
            lockdown_duration: duration,
        });
        // `Scp079LostSignalHandler`: a Ghostlight shattering in a 079's camera room loses its
        // signal (god mode is immune). The RPC goes out on the next SCP-079 update.
        let owners: Vec<ConnectionId> = self
            .scp079
            .iter()
            .filter(|(_, s)| self.scp079_cameras.room_of(s.camera) == Some(room))
            .map(|(&conn, _)| conn)
            .collect();
        for conn in owners {
            if !self.has_admin_flag(conn, crate::session::admin::admin_flag::GOD_MODE) {
                self.scp079_pending_signal_loss.push((conn, now));
            }
        }
    }
}
