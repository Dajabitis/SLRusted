//! `FlybyDetectorProjectile.Update`'s capsule sweep and its three `ServerProcessHit` hooks:
//! damage + `Snowed` for the snowball, a teleport to the nearest SCP for the SCP-2536 special
//! coal, and nothing for the plain coal.

use sl_net::world::World;
use sl_net::{ConnectionId, MirrorServer};

use super::Session;
use crate::damage::{DamageHandler, Hitbox, Kind, Outcome};
use crate::effects::Effect;
use crate::geometry::{Vec3, sqr_distance};
use crate::grenades::{FlybyEvent, flyby};
use crate::players::Players;
use crate::roles::{is_enemy, is_fpc, is_human, team};

impl Session {
    /// One frame of `FlybyDetectorProjectile.Update` for every player the capsule touched.
    pub(crate) fn apply_flyby_event(
        &mut self,
        event: FlybyEvent,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let Some(config) = self.grenades.flyby_config(event.item) else {
            return;
        };
        let mut contacts = Vec::new();
        for &conn in &self.order {
            let Some(state) = self
                .roles
                .get(&conn)
                .filter(|role| role.is_alive())
                .copied()
            else {
                continue;
            };
            // `targetHub == PreviousOwner.Hub && _selfDamageDelay > 0f`: the thrower is immune
            // for the first `_selfDamageDelay` seconds of flight.
            if conn == event.owner && event.event.self_damage > 0.0 {
                continue;
            }
            let Some(model) = self.spawnpoints.model(state.role as i32) else {
                continue;
            };
            let yaw = self.view_yaw(conn, state.yaw);
            let Some(index) = model.overlap_capsule(
                state.position,
                yaw,
                self.scale(conn),
                event.event.from,
                event.event.to,
                config.radius,
                self.hitbox_capsule_scale(conn, state.role),
                self.model_root_offset(conn, state.role),
            ) else {
                continue;
            };
            let hitbox = model.hitbox_kind(index);
            // `_alreadyHitPlayers.Add(targetHub)` runs before the friendly-fire interaction
            // check: a rejected player still consumes the projectile.
            if !self.grenades.flyby_contact(event.net_id, conn) {
                continue;
            }
            if !self.flyby_allows(&config, event.attacker.role, state.role) {
                continue;
            }
            contacts.push((conn, hitbox));
        }
        for (conn, hitbox) in contacts {
            match config.kind {
                flyby::Kind::Snowball => {
                    self.flyby_snowball(conn, hitbox, &event, players, world, server, now)
                }
                flyby::Kind::SpecialCoal => self.flyby_teleport_to_scp(conn, server, now),
                flyby::Kind::Coal => {}
            }
        }
    }

    /// `HitboxIdentity.IsDamageable` for the configured `_friendlyFireInteraction`.
    fn flyby_allows(&self, config: &flyby::Config, owner_role: i8, victim_role: i8) -> bool {
        let owner = self
            .spawnpoints
            .team(owner_role as i32)
            .unwrap_or(team::OTHER_ALIVE as i32);
        let victim = self
            .spawnpoints
            .team(victim_role as i32)
            .unwrap_or(team::OTHER_ALIVE as i32);
        match config.friendly_fire {
            flyby::FriendlyFire::Everyone => true,
            flyby::FriendlyFire::OnlyEnemies => is_enemy(owner, victim),
            // `HitboxIdentity.AllowFriendlyFire ? true : IsEnemy`.
            flyby::FriendlyFire::Config => self.config.friendly_fire || is_enemy(owner, victim),
        }
    }

    /// `SnowballProjectile.ServerProcessHit`: the `Snowed` marker, then a `SnowballDamageHandler`
    /// whose headshot and cooked throws double the damage.
    #[allow(clippy::too_many_arguments)]
    fn flyby_snowball(
        &mut self,
        victim: ConnectionId,
        hitbox: u8,
        event: &FlybyEvent,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let mut damage = flyby::SNOWBALL_DAMAGE;
        if Hitbox::from_type(hitbox) == Hitbox::Headshot {
            damage *= 2.0;
        }
        if event.event.cooked {
            damage *= 2.0;
        }
        // `EnableEffect<Snowed>(5f)`: the effect only exists while the holiday is active, so an
        // off-holiday server ignores the call like the original's missing component.
        if players
            .factory
            .effect_index(Effect::Snowed.script())
            .is_some()
        {
            self.effects.enable(
                victim,
                Effect::Snowed,
                flyby::SNOWED_DURATION,
                now,
                players,
                world,
            );
        }
        let handler = DamageHandler {
            attacker: Some(event.attacker.clone()),
            damage,
            kind: Kind::Snowball {
                move_direction: event.event.velocity,
            },
        };
        let (outcome, _) = self.deal_damage(
            victim,
            handler,
            Some(event.owner),
            players,
            world,
            server,
            now,
        );
        // `Hitmarker.SendHitmarkerConditionally(num / 15f, ...)` after a successful hit.
        if !matches!(outcome, Outcome::Nothing) {
            self.grenade_hitmarker(event.owner, damage / flyby::SNOWBALL_DAMAGE, server, now);
        }
    }

    /// `Scp2536Projectile.ServerProcessHit`: a hit human is moved onto the nearest
    /// `FpcStandardScp` and turned to zero look angles.
    fn flyby_teleport_to_scp(&mut self, conn: ConnectionId, server: &mut MirrorServer, now: f64) {
        if !self
            .roles
            .get(&conn)
            .is_some_and(|role| is_human(role.role))
        {
            return;
        }
        let origin = self.roles[&conn].position;
        let mut best: Option<(f32, Vec3)> = None;
        for &other in &self.order {
            let Some(role) = self.roles.get(&other).filter(|role| role.is_alive()) else {
                continue;
            };
            if !is_fpc(role.role)
                || self.spawnpoints.team(role.role as i32) != Some(team::SCPS as i32)
            {
                continue;
            }
            let position = self
                .fpc
                .get(&other)
                .map_or(role.position, |fpc| self.waypoints.world(&fpc.position));
            let distance = sqr_distance(origin, position);
            // `if (!(sqrMagnitude > num))`: an equal distance picks the later hub.
            if best.is_none_or(|(closest, _)| distance <= closest) {
                best = Some((distance, position));
            }
        }
        let Some((_, position)) = best else {
            return;
        };
        self.teleport(conn, position, server, now);
        self.rotation_override(conn, server, now);
    }
}
