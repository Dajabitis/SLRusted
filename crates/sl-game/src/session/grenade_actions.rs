use mirror_proto::{NetworkWriter, message_id, pack};
use sl_net::{ConnectionId, MirrorServer, server::RELIABLE, world::World};
use sl_proto::Templates;

use super::Session;
use crate::damage::{
    Attacker, DamageHandler, Kind, Outcome, armored, explosion_type, write_hitmarker,
};
use crate::effects::Effect;
use crate::geometry::{Vec3, add, dot, euler, length, normalized, scale, sqr_distance, sub};
use crate::grenades::{Blast, Held, Projectile, Request};
use crate::players::Players;
use crate::roles::{is_enemy, is_human, is_scp};

impl Session {
    /// Resolve the registered projectile identities against the extracted throw and fuse data.
    pub fn set_grenade_templates(&mut self, templates: &Templates) -> usize {
        let Some(inv) = &mut self.inventories else {
            return 0;
        };
        self.grenades.load(inv.take_grenade_configs(), templates)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn on_throwable(
        &mut self,
        conn: ConnectionId,
        payload: &[u8],
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let Some((serial, request)) = Request::read(payload) else {
            return false;
        };
        let Some(state) = self.roles.get(&conn).filter(|r| is_human(r.role)) else {
            return true;
        };
        if !server.is_ready(conn) {
            return true;
        }
        let Some((_, item)) = self
            .inventories
            .as_ref()
            .and_then(|inv| inv.current(conn))
            .filter(|(held, _)| *held == serial)
        else {
            return true;
        };
        let Some(config) = self.grenades.configs.get(&item) else {
            return true;
        };
        let speed_mult = crate::scp1853::usable_speed_multiplier(
            self.effects.intensity(conn, Effect::Scp1853),
            item,
        );
        let held = self.grenades.held.get(&conn).copied();
        let next = match (held, &request) {
            (None, Request::Begin) => Held::Priming {
                serial,
                item,
                since: now,
                speed_mult,
            },
            (
                Some(Held::Priming {
                    serial: primed,
                    since,
                    speed_mult: primed_speed,
                    ..
                }),
                Request::Cancel,
            ) if primed == serial
                && now >= config.ready_at(since, primed_speed)
                && config.cancel_at(now, primed_speed) > now =>
            {
                Held::Cancelling {
                    serial,
                    until: config.cancel_at(now, primed_speed),
                }
            }
            (
                Some(Held::Priming {
                    serial: primed,
                    since,
                    speed_mult: primed_speed,
                    ..
                }),
                Request::Full(pose) | Request::Weak(pose),
            ) if primed == serial && now >= config.ready_at(since, primed_speed) => {
                let Some(attacker) = self.attacker(conn, players) else {
                    return true;
                };
                let camera = self.camera(conn, state);
                let camera_offset = sub(camera.position, state.position);
                let mut bounds = self.recent_bounds(conn, state.position, 0.1, now);
                bounds.min = add(bounds.min, camera_offset);
                bounds.max = add(bounds.max, camera_offset);
                bounds.encapsulate(add(camera.position, scale(self.velocity(conn), 0.2)));
                let mut position = bounds.closest_point(self.waypoints.world(&pose.position));
                if self
                    .physics
                    .as_ref()
                    .is_some_and(|p| p.linecast(camera.position, position, hit_blocker_mask(p)))
                {
                    position = camera.position;
                }
                let (velocity, angular) = config
                    .settings(matches!(request, Request::Full(_)))
                    .impulse(*pose);
                let remove = config.remove_at(now);
                let weight = self.searches.template(item).and_then(|(_, w)| *w);
                if !self.grenades.spawn(
                    conn,
                    attacker,
                    item,
                    serial,
                    weight,
                    position,
                    pose.rotation,
                    velocity,
                    angular,
                    &self.schema,
                    &self.waypoints,
                    world,
                    server,
                    now,
                ) {
                    return true;
                }
                Held::Thrown { serial, remove }
            }
            _ => return true,
        };
        self.grenades.held.insert(conn, next);
        if let Some(inv) = &mut self.inventories {
            inv.use_lock(serial, Some(false));
        }
        self.broadcast_grenade(&request.audio(serial), server, now);
        true
    }

    /// A grenade removed as a pickup after the pin has been pulled becomes a live projectile.
    pub(super) fn release_primed_grenade(
        &mut self,
        conn: ConnectionId,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let Some(Held::Priming {
            serial,
            item,
            since,
            speed_mult,
        }) = self.grenades.held.get(&conn).copied()
        else {
            return false;
        };
        let Some(config) = self.grenades.configs.get(&item) else {
            return false;
        };
        if now < config.pin_at(since, speed_mult)
            || self.inventories.as_ref().and_then(|inv| inv.current(conn)) != Some((serial, item))
        {
            return false;
        }
        let Some((attacker, state)) = self.attacker(conn, players).zip(self.roles.get(&conn))
        else {
            return false;
        };
        let camera = self.camera(conn, state);
        let rotation = euler(-camera.pitch, camera.yaw, 0.0);
        let weight = self.searches.template(item).and_then(|(_, w)| *w);
        if !self.grenades.spawn(
            conn,
            attacker,
            item,
            serial,
            weight,
            camera.position,
            rotation,
            [0.0; 3],
            self.velocity(conn),
            &self.schema,
            &self.waypoints,
            world,
            server,
            now,
        ) {
            return false;
        }
        self.grenades.held.remove(&conn);
        if let Some(inv) = &mut self.inventories {
            inv.consume(conn, serial, players, world, server, now);
        }
        true
    }

    pub(super) fn reset_throw(
        &mut self,
        conn: ConnectionId,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        if let Some(held) = self.grenades.held.remove(&conn)
            && let Some(inv) = &mut self.inventories
        {
            match held {
                Held::Thrown { serial, .. } => {
                    inv.consume(conn, serial, players, world, server, now)
                }
                _ => inv.use_lock(held.serial(), None),
            }
        }
    }

    pub(super) fn update_grenades(
        &mut self,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
        simulation_scale: f32,
    ) {
        let finished: Vec<_> = self
            .grenades
            .held
            .iter()
            .filter_map(|(&conn, held)| {
                let end = match held {
                    Held::Priming { .. } => return None,
                    Held::Cancelling { until, .. } => *until,
                    Held::Thrown { remove, .. } => *remove,
                };
                (now >= end).then_some(conn)
            })
            .collect();
        for conn in finished {
            self.reset_throw(conn, players, world, server, now);
        }
        self.update_scp_throwables(players, world, server, now, simulation_scale);
        for projectile in self.grenades.update(
            self.physics.as_ref(),
            &self.schema,
            &self.waypoints,
            world,
            server,
            now,
            simulation_scale,
        ) {
            let is_scp_throwable = self
                .grenades
                .configs
                .get(&projectile.item)
                .is_some_and(|c| matches!(c.blast, Blast::Scp018(_) | Blast::Scp2176(_)));
            if is_scp_throwable {
                let config = self.grenades.configs[&projectile.item].clone();
                self.detonate_scp_throwable(projectile, &config, players, world, server, now);
                continue;
            }
            self.broadcast_grenade(&projectile.explosion_message(&self.waypoints), server, now);
            projectile.destroy(world, server, now);
            self.explode_grenade(projectile, players, world, server, now);
        }
    }

    pub(crate) fn broadcast_grenade(&self, message: &[u8], server: &mut MirrorServer, now: f64) {
        for &conn in &self.order {
            if server.is_ready(conn) {
                server.send_packed(conn, message, RELIABLE, now);
            }
        }
    }

    fn explode_grenade(
        &mut self,
        projectile: Projectile,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let config = self.grenades.configs[&projectile.item].clone();
        let attacker = players
            .get(projectile.owner)
            .filter(|p| p.net_id == projectile.attacker.net_id)
            .map(|_| projectile.owner);
        if let Blast::He(he) = &config.blast {
            self.explode_blast(
                he,
                projectile.position,
                explosion_type::GRENADE,
                attacker,
                &projectile.attacker,
                players,
                world,
                server,
                now,
            );
            return;
        }
        let Blast::Flash(flash) = &config.blast else {
            return;
        };
        let attacker_team = self.spawnpoints.team(projectile.attacker.role as i32);
        let range = flash.radius;
        let center = projectile.position;
        let candidates: Vec<_> = self
            .order
            .iter()
            .filter_map(|&conn| {
                let role = *self.roles.get(&conn)?;
                (self.health.contains_key(&conn)
                    && sqr_distance(role.position, center) <= range * range)
                    .then_some((conn, role))
            })
            .collect();
        let mut flash_hits = 0.0;
        for (conn, role) in candidates {
            let body = role.position;
            {
                if attacker == Some(conn)
                    || (self.config.friendly_fire_multiplier <= 0.0
                        && attacker_team.is_some_and(|t| !is_enemy(t, self.team_of(conn))))
                {
                    continue;
                }
                let camera = self.camera(conn, &role);
                if self
                    .physics
                    .as_ref()
                    .is_some_and(|p| p.linecast(center, camera.position, flash.mask))
                {
                    continue;
                }
                let delta = sub(center, camera.position);
                let facing = dot(camera.forward(), normalized(delta)) >= 0.5;
                // The Surface room is on its own 100 m floor in the generated Facility.
                let surface = (body[1] / 100.0).round_ties_even() == 3.0;
                for (effect, seconds) in flash.effects_at(length(delta), facing, surface) {
                    if effect == Effect::Flashed && seconds > 0.0 {
                        flash_hits += 1.0;
                    }
                    self.effects
                        .enable(conn, effect, seconds, self.simulation_now, players, world);
                }
            }
        }
        if flash_hits > 0.0
            && let Some(conn) = attacker
        {
            self.grenade_hitmarker(conn, flash_hits, server, now);
        }
    }

    /// `ExplosionGrenade.Explode` with HE settings: the damage, the throw force, destructible
    /// door/window damage and the timed effects for everyone near `center` with line of sight.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn explode_blast(
        &mut self,
        he: &crate::grenades::He,
        center: Vec3,
        explosion_kind: u8,
        attacker: Option<ConnectionId>,
        attacker_role: &Attacker,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        self.explode_destructibles(he, is_scp(attacker_role.role), center, world, server, now);
        let vest = attacker
            .and_then(|c| self.inventories.as_ref()?.body_armor(c))
            .map_or(0, |(_, vest)| vest);
        let candidates: Vec<_> = self
            .order
            .iter()
            .filter_map(|&conn| {
                let role = *self.roles.get(&conn)?;
                (self.health.contains_key(&conn)
                    && sqr_distance(role.position, center) <= he.radius * he.radius)
                    .then_some((conn, role))
            })
            .collect();
        for (conn, role) in candidates {
            let body = role.position;
            if self
                .physics
                .as_ref()
                .is_some_and(|p| p.linecast(body, center, hit_blocker_mask(p)))
            {
                continue;
            }
            let delta = sub(body, center);
            let distance = length(delta);
            let mut damage = he.damage_at(distance);
            if is_scp(role.role) {
                damage *= he.scp_multiplier;
                let shield = self.health[&conn].hume_shield;
                damage = if damage * he.shield_multiplier < shield {
                    damage * he.shield_multiplier
                } else {
                    damage + shield / he.shield_multiplier
                };
            }
            if damage <= 0.0 {
                continue;
            }
            let force = add(
                scale(normalized(delta), he.force * (1.0 - distance / he.radius)),
                [0.0, he.lift, 0.0],
            );
            let handler = DamageHandler {
                attacker: Some(attacker_role.clone()),
                damage: armored(vest, damage, 50),
                kind: Kind::Explosion {
                    force,
                    explosion_type: explosion_kind,
                },
            };
            let (outcome, _) =
                self.deal_damage(conn, handler, attacker, players, world, server, now);
            if matches!(outcome, Outcome::Damaged { .. }) {
                for (effect, seconds) in he.effects_at(distance) {
                    self.effects
                        .enable(conn, effect, seconds, self.simulation_now, players, world);
                }
            }
            if outcome != Outcome::Nothing
                && let Some(c) = attacker.filter(|&c| c != conn)
            {
                self.grenade_hitmarker(c, 1.0, server, now);
            }
        }
    }

    /// `ExplosionUtils.ServerExplode(position, footprint, ExplosionType.Cola)`: the HE
    /// grenade's settings explode at `position` with the drinker as the attacker.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn explode_cola(
        &mut self,
        position: Vec3,
        owner: ConnectionId,
        attacker: &Attacker,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let Some(config) = self
            .grenades
            .configs
            .get(&crate::inventory::item::GRENADE_HE)
            .cloned()
        else {
            return;
        };
        let Blast::He(he) = &config.blast else {
            return;
        };
        // ExplosionUtils.ServerSpawnEffect: the clients play the explosion effects.
        let mut w = NetworkWriter::new();
        w.write_u8(crate::inventory::item::GRENADE_HE as u8);
        self.waypoints.relative(position).write(&mut w);
        let message = pack(message_id(crate::grenades::EXPLOSION), w.as_bytes());
        self.broadcast_grenade(&message, server, now);
        self.explode_blast(
            he,
            position,
            explosion_type::COLA,
            Some(owner),
            attacker,
            players,
            world,
            server,
            now,
        );
    }

    fn grenade_hitmarker(
        &self,
        conn: ConnectionId,
        count: f32,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let mut w = NetworkWriter::new();
        write_hitmarker(&mut w, count);
        server.send_packed(conn, &pack(self.hitmarker_id, w.as_bytes()), RELIABLE, now);
    }
}

fn hit_blocker_mask(world: &sl_physics::PhysicsWorld) -> u32 {
    world.layers.mask(&["Default", "Glass", "CCTV", "Door"])
}
