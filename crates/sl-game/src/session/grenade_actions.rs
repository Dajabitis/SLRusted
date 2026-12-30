use mirror_proto::{NetworkWriter, message_id, pack};
use sl_net::{ConnectionId, MirrorServer, server::RELIABLE, world::World};
use sl_proto::Templates;

use super::plugins::decisions::{Subject, listen};
use super::{GameplayPreparation, Session};
use crate::damage::{
    Attacker, DamageHandler, Kind, Outcome, armored, explosion_type, write_hitmarker,
};
use crate::effects::Effect;
use crate::geometry::{Vec3, add, dot, euler, length, normalized, scale, sqr_distance, sub};
use crate::grenades::{Blast, Held, Projectile, Request};
use crate::players::Players;
use crate::roles::{is_enemy, is_human, is_scp};
use sl_physics::query_batch::{IndexedQuery, Query, QueryOwner, QueryResult, QueryView};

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
        let Some(state) = self.roles.get(&conn).copied() else {
            return true;
        };
        // ThrowableNetworkHandler authenticates the equipped serial, rather than
        // excluding SCP-953's inventory-enabled human disguise by its real role.
        if !is_human(state.role)
            && (state.role != crate::roles::role::SCP_953 || self.scp953_inventory_blocked(conn))
        {
            return true;
        }
        if !server.is_ready(conn) || self.has_severed_hands(conn) {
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
            // PB2 inspection is a serial-only notification, not a throw transition.
            (_, Request::Inspect) => return true,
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
                let subject = Subject {
                    serial,
                    item,
                    detail: i32::from(matches!(request, Request::Full(_))),
                    ..Subject::default()
                };
                let at = state.position;
                if !self.plugin_allows(listen::THROW, Some(conn), subject, at, players) {
                    self.grenades.held.remove(&conn);
                    let packet = crate::grenades::cancellation(serial);
                    server.send_packed(conn, &packet, RELIABLE, now);
                    return true;
                }
                let Some(attacker) = self.attacker(conn, players) else {
                    return true;
                };
                let camera = self.camera(conn, &state);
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
                // `SnowballItem.ProcessRequest`/`IsCooked`: a snowball primed for longer than
                // four seconds doubles its damage.
                let cooked = item == crate::inventory::item::SNOWBALL
                    && now - since > crate::grenades::flyby::COOKING_TIME;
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
                    cooked,
                    self.physics.as_mut(),
                ) {
                    return true;
                }
                if let Some(id) = self
                    .grenades
                    .active
                    .last()
                    .filter(|projectile| projectile.serial == serial)
                    .map(|projectile| projectile.net_id)
                {
                    if conn >= 0 {
                        self.pending_world_events.push(
                            crate::session::admin::PendingWorldEvent::ThrowableThrown {
                                conn,
                                serial: u32::from(serial),
                                item_type: item,
                                projectile_net_id: id,
                                full: matches!(request, Request::Full(_)),
                                cooked,
                            },
                        );
                    }
                    self.trace_spawn(
                        conn,
                        id,
                        "throwable",
                        sl_physics::dynamics::Motion {
                            position,
                            rotation: pose.rotation,
                            velocity,
                            angular_velocity: angular,
                            sleeping: false,
                        },
                        now,
                        &state,
                    );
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
        let Some((attacker, state)) = self
            .attacker(conn, players)
            .zip(self.roles.get(&conn).copied())
        else {
            return false;
        };
        let camera = self.camera(conn, &state);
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
            false,
            self.physics.as_mut(),
        ) {
            return false;
        }
        self.grenades.held.remove(&conn);
        if let Some(id) = self
            .grenades
            .active
            .last()
            .filter(|projectile| projectile.serial == serial)
            .map(|projectile| projectile.net_id)
        {
            if conn >= 0 {
                self.pending_world_events.push(
                    crate::session::admin::PendingWorldEvent::ThrowableThrown {
                        conn,
                        serial: u32::from(serial),
                        item_type: item,
                        projectile_net_id: id,
                        full: false,
                        cooked: false,
                    },
                );
            }
            self.trace_spawn(
                conn,
                id,
                "primed-drop",
                sl_physics::dynamics::Motion {
                    position: camera.position,
                    rotation,
                    velocity: self.velocity(conn),
                    angular_velocity: [0.0; 3],
                    sleeping: false,
                },
                now,
                &state,
            );
        }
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

    #[allow(clippy::too_many_arguments)]
    pub(super) fn update_grenades_prepared(
        &mut self,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
        simulation_scale: f32,
        mut preparation: Option<&mut dyn GameplayPreparation>,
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
        let (explosions, scp_events, flyby_events) = self.grenades.update(
            self.physics.as_mut(),
            &self.schema,
            &self.waypoints,
            world,
            server,
            now,
            simulation_scale,
        );
        for event in scp_events {
            self.apply_scp018_event(event, players, world, server, now);
        }
        for event in flyby_events {
            self.apply_flyby_event(event, players, world, server, now);
        }
        // `scp018_damaged` keys are SCP-018 net ids; prune those no longer active. Reuse one
        // `HashSet` (cleared + refilled + put back) instead of allocating a new one every update.
        // `retain` membership is order-independent, so the result matches the previous filter.
        let mut active_scp018 = std::mem::take(&mut self.grenades.scp018_active_scratch);
        active_scp018.clear();
        active_scp018.extend(
            self.grenades
                .active
                .iter()
                .filter(|p| p.scp018.is_some())
                .map(|p| p.net_id),
        );
        self.scp018_damaged
            .retain(|net_id, _| active_scp018.contains(net_id));
        self.grenades.scp018_active_scratch = active_scp018;
        for (projectile, relative) in explosions {
            if !self.may_projectile_explode(&projectile, players) {
                // The game leaves a dud lying there; here it goes away.
                projectile.destroy(world, server, now);
                continue;
            }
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
            self.broadcast_grenade(&projectile.explosion_message(relative), server, now);
            if sl_physics::dynamics::traced_item() == Some(projectile.net_id) {
                let recipients = self
                    .order
                    .iter()
                    .filter(|&&conn| server.is_ready(conn))
                    .count();
                eprintln!(
                    "grenade trace explosion_message id={} time={now:.6} recipients={recipients} relative={relative:?}",
                    projectile.net_id
                );
            }
            projectile.destroy(world, server, now);
            self.explode_grenade(
                projectile,
                players,
                world,
                server,
                now,
                preparation
                    .as_mut()
                    .map(|p| &mut **p as &mut dyn GameplayPreparation),
            );
        }
    }

    /// `ServerEvents.ProjectileExploding`.
    fn may_projectile_explode(&self, projectile: &Projectile, players: &Players) -> bool {
        let asker = self.plugin_asker();
        if !asker.asks(listen::EXPLODE) {
            return true;
        }
        let owner = players
            .get(projectile.owner)
            .map_or(0, |player| player.net_id);
        let subject = Subject {
            net_id: projectile.net_id,
            serial: projectile.serial,
            item: projectile.item,
            ..Subject::default()
        };
        // Someone else may have got the connection since.
        let owner = if owner == projectile.attacker.net_id {
            owner
        } else {
            0
        };
        asker.allows(listen::EXPLODE, owner, subject, projectile.position)
    }

    pub(crate) fn broadcast_grenade(&self, message: &[u8], server: &mut MirrorServer, now: f64) {
        for &conn in &self.order {
            if server.is_ready(conn) {
                server.send_packed(conn, message, RELIABLE, now);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn explode_grenade(
        &mut self,
        projectile: Projectile,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
        preparation: Option<&mut dyn GameplayPreparation>,
    ) {
        let config = self.grenades.configs[&projectile.item].clone();
        let attacker = players
            .get(projectile.owner)
            .filter(|p| p.net_id == projectile.attacker.net_id)
            .map(|_| projectile.owner);
        if matches!(config.blast, Blast::He(_) | Blast::Flash(_)) {
            self.pending_world_events.push(
                crate::session::admin::PendingWorldEvent::GrenadeExploded {
                    attacker: attacker.filter(|c| *c >= 0),
                    position: projectile.position,
                },
            );
        }
        if let Blast::He(he) = &config.blast {
            self.explode_blast_prepared(
                he,
                projectile.position,
                explosion_type::GRENADE,
                attacker,
                &projectile.attacker,
                players,
                world,
                server,
                now,
                preparation,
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
                    // Scp106Role.FlashbangImmunity is StalkActive, not sinkhole visibility.
                    || self.scp106.get(&conn).is_some_and(|scp| scp.stalk_active)
                    || (!self.config.friendly_fire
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
                    if effect == Effect::Flashed {
                        // PB1 only enables and counts a new flash, even when deafness and
                        // blurring from the same grenade are still allowed to stack.
                        if seconds <= 0.0 || self.effects.intensity(conn, Effect::Flashed) > 0 {
                            continue;
                        }
                        flash_hits += 1.0;
                    }
                    // `FlashbangGrenade`/`ExplosionGrenade` enable these with addDuration: true.
                    self.effects.extend_state(
                        conn,
                        effect,
                        1,
                        seconds,
                        self.simulation_now,
                        players,
                        world,
                    );
                }
            }
        }
        if flash_hits > 0.0
            && let Some(conn) = attacker
        {
            self.grenade_hitmarker(conn, flash_hits, server, now);
        }
    }

    /// `ExplosionGrenade.Explode`'s chain reaction: every `TimedGrenadePickup` the blast reaches
    /// (`OnExplosionDetected` accepts within 40 % of the radius and with line of sight) turns
    /// into its activated projectile with the explosion's attacker as `PreviousOwner`, and the
    /// pickup itself is destroyed.
    #[allow(clippy::too_many_arguments)]
    fn explode_triggers(
        &mut self,
        he: &crate::grenades::He,
        center: Vec3,
        attacker: Option<ConnectionId>,
        attacker_role: &Attacker,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let Some(physics) = self.physics.as_ref() else {
            return;
        };
        let blocker = hit_blocker_mask(physics);
        let items: Vec<i32> = self.grenades.configs.keys().copied().collect();
        let triggers = self.searches.explosion_triggers(
            center,
            he.radius,
            |item| items.contains(&item),
            blocker,
            self.physics.as_ref(),
            world,
        );
        if triggers.is_empty() {
            return;
        }
        let searching: Vec<ConnectionId> = self
            .searches
            .active_searches()
            .filter(|(_, target)| triggers.iter().any(|t| t.net_id == *target))
            .map(|(conn, _)| conn)
            .collect();
        for conn in searching {
            self.searches.cancel(conn, world, server, now);
        }
        for trigger in triggers {
            let weight = self.searches.template(trigger.item).and_then(|(_, w)| *w);
            // ExplodeRigidbody has already applied this blast to the pickup. The
            // activated projectile inherits the pickup's post-blast pose and motion,
            // as TimedGrenadePickup.Update copies the Rigidbody into its replacement.
            let motion = self
                .physics
                .as_ref()
                .and_then(sl_physics::PhysicsWorld::dynamics)
                .and_then(|dynamics| dynamics.motion(trigger.net_id))
                .map(|motion| self.waypoints.project_physics(motion).0)
                .unwrap_or_else(|| {
                    sl_physics::dynamics::Motion::at(trigger.position, trigger.rotation)
                });
            self.searches.remove_tracked(trigger.net_id);
            if let Some(dynamics) = self
                .physics
                .as_mut()
                .and_then(sl_physics::PhysicsWorld::dynamics_mut)
            {
                self.searches.remove_bodies(dynamics);
            }
            world.destroy(server, trigger.net_id, now);
            // The pickup instance ends here (consumed into the projectile):
            // clear per-serial item state like every other destroy funnel.
            if let Some(inv) = &mut self.inventories {
                inv.destroy_item_state(trigger.serial);
            }
            self.grenades.spawn(
                // `Footprint` without a hub: no player owns the triggered projectile.
                attacker.unwrap_or(-1),
                attacker_role.clone(),
                trigger.item,
                trigger.serial,
                weight,
                motion.position,
                motion.rotation,
                motion.velocity,
                motion.angular_velocity,
                &self.schema,
                &self.waypoints,
                world,
                server,
                now,
                false,
                self.physics.as_mut(),
            );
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
        self.explode_blast_prepared(
            he,
            center,
            explosion_kind,
            attacker,
            attacker_role,
            players,
            world,
            server,
            now,
            None,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn explode_blast_prepared(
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
        preparation: Option<&mut dyn GameplayPreparation>,
    ) {
        self.explode_rigidbodies(he, center, preparation);
        let destroyed_jars =
            self.searches
                .explode_jars(he, center, world, server, self.physics.as_ref(), now);
        if let Some(inv) = &mut self.inventories {
            for serial in destroyed_jars {
                inv.destroy_item_state(serial);
            }
        }
        self.explode_destructibles(
            he,
            is_scp(attacker_role.role),
            attacker,
            center,
            world,
            server,
            now,
        );
        self.explode_triggers(he, center, attacker, attacker_role, world, server, now);
        // `TantrumEnvironmentalHazard.CheckExplosion`.
        self.tantrums_near_explosion(center, players, world, server, now);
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
                    // `FlashbangGrenade`/`ExplosionGrenade` enable these with addDuration: true.
                    self.effects.extend_state(
                        conn,
                        effect,
                        1,
                        seconds,
                        self.simulation_now,
                        players,
                        world,
                    );
                }
            }
            if outcome != Outcome::Nothing
                && let Some(c) = attacker.filter(|&c| c != conn)
            {
                self.grenade_hitmarker(c, 1.0, server, now);
            }
        }
        // ExplosionGrenade.OnExploded follows its blast work. Flash and unrelated local
        // FX do not raise it; callers of ExplosionUtils.ServerExplode use this path too.
        self.facility
            .on_explosion_grenade(center, &self.rooms, self.physics.as_ref());
    }

    /// `ExplosionGrenade.ExplodeRigidbody`: one force application per overlapping collider,
    /// gated by the same linecast and mass curve as the official server.
    fn explode_rigidbodies(
        &mut self,
        he: &crate::grenades::He,
        center: Vec3,
        mut preparation: Option<&mut dyn GameplayPreparation>,
    ) {
        let Some(physics) = self.physics.as_mut() else {
            return;
        };
        let Some(dynamics) = physics.dynamics() else {
            return;
        };
        let mask = hit_blocker_mask(physics);
        let mut impulses = Vec::new();
        let solver_center = self
            .waypoints
            .spawn_motion(sl_physics::dynamics::Motion::at(
                center,
                [0.0, 0.0, 0.0, 1.0],
            ))
            .position;
        let mut candidates = Vec::with_capacity(EXPLOSION_QUERY_CHUNK);
        dynamics.overlap_sphere(
            solver_center,
            he.radius,
            he.detection_mask,
            |id, position, closest, mass| {
                let (motion, _) = self
                    .waypoints
                    .project_physics(sl_physics::dynamics::Motion::at(
                        position,
                        [0.0, 0.0, 0.0, 1.0],
                    ));
                candidates.push((id, motion.position, closest, mass));
                if candidates.len() == EXPLOSION_QUERY_CHUNK {
                    explosion_chunk(
                        physics,
                        he,
                        center,
                        solver_center,
                        mask,
                        &candidates,
                        &mut impulses,
                        preparation
                            .as_mut()
                            .map(|p| &mut **p as &mut dyn GameplayPreparation),
                    );
                    candidates.clear();
                }
            },
        );
        explosion_chunk(
            physics,
            he,
            center,
            solver_center,
            mask,
            &candidates,
            &mut impulses,
            preparation,
        );
        if let Some(dynamics) = physics.dynamics_mut() {
            for (id, change, at) in impulses {
                dynamics.apply_velocity_change_at_point(id, change, at);
            }
        }
    }

    /// `ExplosionUtils.ServerExplode(position, footprint, ExplosionType.Cola)`: the HE
    /// grenade's settings explode at `position` with the drinker as the attacker.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn explode_consumable(
        &mut self,
        position: Vec3,
        explosion_type: u8,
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
            explosion_type,
            Some(owner),
            attacker,
            players,
            world,
            server,
            now,
        );
    }

    pub(super) fn grenade_hitmarker(
        &self,
        conn: ConnectionId,
        count: f32,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let mut w = NetworkWriter::new();
        write_hitmarker(&mut w, count);
        server.send_packed(
            conn,
            &pack(self.network.hitmarker_id, w.as_bytes()),
            RELIABLE,
            now,
        );
    }
}

// Bounded independently of the number of colliders returned by the physics engine.
const EXPLOSION_QUERY_CHUNK: usize = 128;
type ExplosionCandidate = (u32, Vec3, Vec3, f32);
type ExplosionImpulse = (u32, Vec3, Vec3);

fn explosion_blocked(
    physics: &sl_physics::PhysicsWorld,
    center: Vec3,
    mask: u32,
    candidates: &[ExplosionCandidate],
    preparation: Option<&mut dyn GameplayPreparation>,
) -> Vec<bool> {
    let sequential = || {
        candidates
            .iter()
            .map(|(_, position, _, _)| physics.linecast(*position, center, mask))
            .collect()
    };
    let Some(executor) = preparation.filter(|p| p.parallel_physics_queries(candidates.len()))
    else {
        return sequential();
    };
    let queries: Vec<_> = candidates
        .iter()
        .enumerate()
        .map(|(index, (_, position, _, _))| IndexedQuery {
            owner: QueryOwner::from_id(index as u32),
            query: Query::Line {
                from: *position,
                to: center,
                filter: mask.into(),
            },
        })
        .collect();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        executor.run_for(
            super::PhysicsQueryPhase::ExplosionOcclusion,
            QueryView::new(physics),
            &queries,
        )
    }))
    .ok()
    .and_then(Result::ok)
    .and_then(|batch| batch.commit(physics, |results| results).ok())
    .filter(|results| results.len() == queries.len())
    .and_then(|results| {
        results
            .into_iter()
            .zip(&queries)
            .map(|(result, query)| {
                if result.owner != query.owner {
                    return None;
                }
                match result.result {
                    QueryResult::Flag(blocked) => Some(blocked),
                    _ => None,
                }
            })
            .collect()
    });
    result.unwrap_or_else(sequential)
}

#[allow(clippy::too_many_arguments)]
fn explosion_chunk(
    physics: &sl_physics::PhysicsWorld,
    he: &crate::grenades::He,
    center: Vec3,
    solver_center: Vec3,
    mask: u32,
    candidates: &[ExplosionCandidate],
    impulses: &mut Vec<ExplosionImpulse>,
    preparation: Option<&mut dyn GameplayPreparation>,
) {
    for (&(id, _, closest, mass), blocked) in candidates.iter().zip(explosion_blocked(
        physics,
        center,
        mask,
        candidates,
        preparation,
    )) {
        if !blocked {
            let change = explosion_velocity_change(
                solver_center,
                closest,
                mass,
                he.radius,
                he.force,
                he.lift,
            );
            if change != [0.0; 3] {
                impulses.push((id, change, closest));
            }
        }
    }
}

fn hit_blocker_mask(world: &sl_physics::PhysicsWorld) -> u32 {
    world.layers().mask(&["Default", "Glass", "CCTV", "Door"])
}

fn explosion_velocity_change(
    center: Vec3,
    closest: Vec3,
    mass: f32,
    radius: f32,
    force: f32,
    lift: f32,
) -> Vec3 {
    // `ExplosionGrenade.MinimalMass`, `MaxMass`, and `MassFactor`.
    const MIN_MASS: f32 = 0.5;
    const MAX_MASS: f32 = 10.0;
    const MASS_FACTOR: f32 = 3.0;
    let mass_factor =
        1.0 + MASS_FACTOR * ((mass - MIN_MASS) / (MAX_MASS - MIN_MASS)).clamp(0.0, 1.0);
    let delta = sub(closest, center);
    let falloff = (1.0 - length(delta) / radius).clamp(0.0, 1.0);
    let direction = normalized(add(delta, [0.0, lift / mass_factor, 0.0]));
    scale(direction, force / mass_factor * falloff)
}

#[cfg(test)]
mod explosion_alarm_tests;

#[cfg(test)]
mod explosion_query_tests {
    use super::*;
    use sl_physics::math::Affine;
    use sl_physics::query_batch::{
        Batch, IndexedResult, QueryBatch, QueryBatchError, SequentialExecutor,
    };
    use sl_physics::{Layers, PhysicsWorld, Shape};

    struct Executor {
        bad: bool,
        calls: usize,
    }
    impl GameplayPreparation for Executor {
        fn run(
            &mut self,
            view: QueryView<'_>,
            queries: &[IndexedQuery],
        ) -> Result<Batch<Vec<IndexedResult>>, QueryBatchError> {
            self.calls += 1;
            let mut results = QueryBatch::new(view, &SequentialExecutor)
                .run_indexed(queries)?
                .commit(view.world(), |results| results)?;
            if self.bad {
                results.reverse();
            }
            Ok(Batch::new(view.stamp(), results))
        }
    }
    #[test]
    fn batches_match_direct_and_reject_reordered_results() {
        let physics = PhysicsWorld::new(
            Layers {
                names: vec!["Default".into()],
                collision_matrix: vec![1],
            },
            Vec::new(),
            vec![(
                Shape::Box,
                Affine::from_pose([0.0, 0.0, 3.0], [0.0, 0.0, 0.0, 1.0])
                    .then(&Affine::scaling([1.0, 2.0, 1.0])),
                0,
                true,
                0,
                0,
            )],
        );
        let candidates = vec![
            (7, [0.0, 0.0, 6.0], [0.0; 3], 1.0),
            (7, [4.0, 0.0, 6.0], [1.0; 3], 2.0),
            (9, [0.0, 0.0, -6.0], [2.0; 3], 3.0),
        ];
        let expected = explosion_blocked(&physics, [0.0; 3], 1, &candidates, None);
        assert_eq!(expected, vec![true, false, false]);
        for bad in [false, true] {
            let mut executor = Executor { bad, calls: 0 };
            assert_eq!(
                explosion_blocked(&physics, [0.0; 3], 1, &candidates, Some(&mut executor)),
                expected
            );
            assert_eq!(executor.calls, 1);
        }
        let mut executor = Executor {
            bad: false,
            calls: 0,
        };
        assert_eq!(
            explosion_blocked(&physics, [0.0; 3], 0, &candidates, Some(&mut executor)),
            vec![false; 3]
        );
    }
}

#[cfg(test)]
pub(super) mod flash_tests {
    use std::{path::PathBuf, sync::Arc};

    use mirror_proto::{unbatch, unpack};
    use sl_mapgen::{MapGenData, MapGenerator};

    use super::*;
    use crate::inventory::{Inventories, ItemData, item};
    use crate::player::{PlayerConfig, PlayerFactory};
    use crate::roles::role;
    use crate::session::SessionConfig;
    use crate::spawnpoints::{HumanRoleData, RoleSpawnpoints};
    use crate::waypoints::Waypoints;
    use sl_net::ServerConfig;

    pub(in crate::session) fn fixture()
    -> (Arc<sl_proto::Schema>, Session, Players, World, MirrorServer) {
        let data =
            PathBuf::from(std::env::var_os("SLRUSTED_TEST_DATA").expect("required PB1 data"));
        let schema = Arc::new(sl_proto::Schema::load(&data.join("schema/schema.json")).unwrap());
        assert_eq!(schema.game_version.as_deref(), Some("15.0.0"));
        let templates = Templates::load(&schema, &data.join("world/identities.json")).unwrap();
        let facility =
            MapGenerator::new(&MapGenData::load(data.join("world/mapgen.json")).unwrap())
                .unwrap()
                .generate(424242);
        let roles: Vec<HumanRoleData> =
            serde_json::from_slice(&std::fs::read(data.join("world/roles.json")).unwrap()).unwrap();
        let mut rng = rand::thread_rng();
        let mut session = Session::new(
            SessionConfig::default(),
            schema.clone(),
            RoleSpawnpoints::new(&roles, &facility, &mut rng),
            Waypoints::from_net_ids(vec![(100, [0.0; 3])]),
            None,
            20,
        );
        let items =
            ItemData::parse(&std::fs::read_to_string(data.join("world/items.json")).unwrap())
                .unwrap();
        session.set_inventories(Inventories::new(items));
        assert!(session.set_grenade_templates(&templates) >= 2);

        let factory =
            PlayerFactory::new(schema.clone(), &templates, PlayerConfig::default(), 0).unwrap();
        let mut players = Players::new(factory, "salt".into());
        let mut world = World::new();
        let mut server = MirrorServer::new(ServerConfig::default());
        players.spawn_host(&mut world, &mut server, 0.0).unwrap();
        for (conn, role) in [(1, role::CLASS_D), (2, role::SCIENTIST)] {
            server.on_connected(conn, 0.0);
            players
                .on_add_player(&mut world, &mut server, conn, 0.0)
                .unwrap()
                .unwrap();
            session.on_player_added(conn);
            session.set_role(conn, role, &players, &mut world, &mut server, 0.5, &mut rng);
            assert!(session.teleport(conn, [conn as f32 * 2.0, 1.0, 0.0], &mut server, 0.5));
        }
        (schema, session, players, world, server)
    }

    #[test]
    #[ignore = "requires extracted PB1 datapack via SLRUSTED_TEST_DATA"]
    fn pb1_second_flash_does_not_refresh_blindness_or_count_another_hit() {
        let (schema, mut session, players, mut world, mut server) = fixture();
        let camera = session.camera(2, &session.roles[&2]);
        let center = add(camera.position, camera.forward());
        let attacker = session.attacker(1, &players).unwrap();
        for (serial, now) in [(10, 1.0), (11, 1.1)] {
            assert!(session.grenades.spawn(
                1,
                attacker.clone(),
                item::GRENADE_FLASH,
                serial,
                None,
                center,
                [0.0, 0.0, 0.0, 1.0],
                [0.0; 3],
                [0.0; 3],
                &schema,
                &session.waypoints,
                &mut world,
                &mut server,
                now,
                false,
                None,
            ));
        }
        assert_eq!(session.grenades.active.len(), 2);
        let first = session.grenades.active[0].end + 0.01;
        let second = session.grenades.active[1].end + 0.01;
        let take_hitmarkers = |server: &mut MirrorServer, now| {
            server.broadcast(now, |_| Vec::new());
            let mut hits = 0;
            while let Some(tx) = server.poll_transmit() {
                if tx.conn == 1 {
                    hits += unbatch(&tx.data)
                        .unwrap()
                        .1
                        .iter()
                        .filter(|message| {
                            unpack(message).unwrap().0 == message_id(crate::damage::HITMARKER)
                        })
                        .count();
                }
            }
            hits
        };
        let observed = [Effect::Flashed, Effect::Deafened, Effect::Blurred];
        session.simulation_now = first;
        session.update_grenades_prepared(&players, &mut world, &mut server, first, 0.0, None);
        assert_eq!(session.grenades.active.len(), 1);
        assert_eq!(take_hitmarkers(&mut server, first), 1);
        let initial = observed.map(|effect| session.effects.time_left(2, effect, first).unwrap());
        assert!(
            initial
                .iter()
                .all(|duration| duration.is_finite() && *duration > 0.1)
        );

        let remaining_before_second =
            observed.map(|effect| session.effects.time_left(2, effect, second).unwrap());
        session.simulation_now = second;
        session.update_grenades_prepared(&players, &mut world, &mut server, second, 0.0, None);
        assert!(session.grenades.active.is_empty());
        assert_eq!(take_hitmarkers(&mut server, second), 0);
        let remaining_after_second =
            observed.map(|effect| session.effects.time_left(2, effect, second).unwrap());
        assert_eq!(remaining_after_second[0], remaining_before_second[0]);
        for i in [1, 2] {
            assert!((remaining_after_second[i] - initial[i] * 2.0).abs() < 1e-4);
        }
        println!("PB1_SECOND_FLASH_NO_REFRESH_VERIFIED=1");
    }

    #[test]
    #[ignore = "requires extracted PB1 datapack via SLRUSTED_TEST_DATA"]
    fn pb1_flash_omits_effects_outside_their_own_guards() {
        let (schema, mut session, players, mut world, mut server) = fixture();
        let Blast::Flash(flash) = &session.grenades.configs[&item::GRENADE_FLASH].blast else {
            panic!("real PB1 flash prefab");
        };
        // At the inclusive blur boundary facing away, PB1 explicitly calls
        // EnableEffect with the actual zero produced by that curve. That is
        // different from an omitted effect outside the boundary.
        assert_eq!(
            flash.effects_at(10.0, false, false).collect::<Vec<_>>(),
            vec![(Effect::Blurred, 0.0)]
        );

        let camera = session.camera(2, &session.roles[&2]);
        let center = add(camera.position, scale(camera.forward(), 25.0));
        assert!(length(sub(center, camera.position)) < flash.radius);
        let attacker = session.attacker(1, &players).unwrap();
        assert!(session.grenades.spawn(
            1,
            attacker,
            item::GRENADE_FLASH,
            10,
            None,
            center,
            [0.0, 0.0, 0.0, 1.0],
            [0.0; 3],
            [0.0; 3],
            &schema,
            &session.waypoints,
            &mut world,
            &mut server,
            1.0,
            false,
            None,
        ));
        let now = session.grenades.active[0].end + 0.01;
        session.simulation_now = now;
        session.update_grenades_prepared(&players, &mut world, &mut server, now, 0.0, None);
        assert!(session.grenades.active.is_empty());
        assert!(
            session
                .effects
                .time_left(2, Effect::Flashed, now)
                .is_some_and(|remaining| remaining.is_finite() && remaining > 0.0),
            "facing recipient inside the flash radius still receives a finite flash",
        );
        for effect in [Effect::Deafened, Effect::Blurred] {
            assert_eq!(
                session.effects.time_left(2, effect, now),
                None,
                "{effect:?}"
            );
            assert_eq!(session.effects.intensity(2, effect), 0);
        }
        println!("PB1_FLASH_EFFECT_GUARDS_VERIFIED=1");
    }
}
