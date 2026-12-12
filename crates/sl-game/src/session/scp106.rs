//! `Session` integration for SCP-106: the attack (Corroding, the pocket capture), the stalk and
//! sinkhole, Hunter's Atlas (the door search and the emergence), the vigor stat and the speeds.

use mirror_proto::ReadError;
use sl_net::world::{HOST_CONNECTION, World};
use sl_net::{ConnectionId, MirrorServer};

use super::{Log, Session};
use crate::damage::{DamageHandler, Outcome, translation};
use crate::effects::Effect;
use crate::geometry::add;
use crate::players::Players;
use crate::roles::role;
use crate::scp106::{self, Action, AtlasDoor, Collisions, Context, Me, Target};
use crate::subroutines::SubroutineMessage;

impl Session {
    /// Scp106VisibilityController.GetActiveFlags and Scp106StalkVisibilityController.
    /// Only enemy FPC observers are subject to the sinkhole flag.
    pub(super) fn scp106_hidden_pairs(
        &self,
        now: f64,
    ) -> std::collections::HashSet<(ConnectionId, ConnectionId)> {
        let mut hidden = std::collections::HashSet::new();
        for (&owner, scp) in &self.scp106 {
            if !scp.is_hidden(now) {
                continue;
            }
            for &other in &self.order {
                let Some((damage, distance, traumatized)) = self.scp106_observer(owner, other, now)
                else {
                    continue;
                };
                if !scp.stalk_active
                    || self.effects.active(other, Effect::Invigorated, now)
                    || !damage.is_some_and(|d| traumatized || distance < f32::from(d) * 0.3 + 4.0)
                {
                    hidden.insert((other, owner));
                }
            }
        }
        hidden
    }

    fn scp106_observer(
        &self,
        owner: ConnectionId,
        other: ConnectionId,
        now: f64,
    ) -> Option<(Option<u8>, f32, bool)> {
        if other == HOST_CONNECTION || other == owner || !self.fpc.contains_key(&other) {
            return None;
        }
        let state = self.roles.get(&other)?;
        if !state.is_alive()
            || !crate::scp173::is_enemy_of_scps(self.spawnpoints.team(i32::from(state.role))?)
        {
            return None;
        }
        let distance =
            crate::geometry::sqr_distance(self.position_of(owner), state.position).sqrt();
        let traumatized = self.effects.active(other, Effect::Traumatized, now);
        let missing = self.role_max_health(other)? - self.health.get(&other)?.health;
        Some((
            scp106::Scp106::visible_damage(traumatized, missing, distance),
            distance,
            traumatized,
        ))
    }

    fn scp106_context(&self, now: f64) -> Context<'_> {
        Context {
            waypoints: &self.waypoints,
            collisions: self.physics.as_ref().map(Collisions::new),
            now,
        }
    }

    fn scp106_me(&self, conn: ConnectionId, players: &Players, now: f64) -> Me {
        let state = self.roles.get(&conn).copied().unwrap_or_default();
        let movement_detected = self
            .motors
            .get(&conn)
            .and_then(|m| m.received())
            .is_some_and(|received| {
                let target = self.waypoints.world(&received);
                crate::geometry::sqr_distance(target, state.position) > 0.0001
            });
        Me {
            conn,
            player_id: players.get(conn).map_or(0, |h| h.player_id),
            position: state.position,
            camera: self.camera(conn, &state),
            grounded: self.fpc.get(&conn).is_none_or(|f| f.grounded),
            movement_detected,
            recent: self.recent_bounds(conn, state.position, 0.1, now),
        }
    }

    /// Every other player as SCP-106's attack sees them.
    fn scp106_targets(&self, owner: ConnectionId, players: &Players, now: f64) -> Vec<Target> {
        let mut out = Vec::new();
        for &conn in &self.order {
            if conn == HOST_CONNECTION || conn == owner {
                continue;
            }
            let (Some(state), Some(handle)) = (self.roles.get(&conn), players.get(conn)) else {
                continue;
            };
            let team = if state.is_alive() {
                self.spawnpoints.team(state.role as i32).unwrap_or(6)
            } else {
                5
            };
            out.push(Target {
                conn,
                player_id: handle.player_id,
                team,
                fpc: self.fpc.contains_key(&conn),
                position: state.position,
                recent: self.recent_bounds(conn, state.position, scp106::TARGET_TRACE_TIME, now),
                corroding: self
                    .effects
                    .active(conn, Effect::Corroding, self.simulation_now),
                traumatized: self
                    .effects
                    .active(conn, Effect::Traumatized, self.simulation_now),
            });
        }
        out
    }

    /// The passable doors of every room (`SafeLocationFinder.GetLocations` over
    /// `IScp106PassableDoor`s), for the atlas destination search.
    fn scp106_atlas_doors(
        &self,
        world: &World,
        doors: Option<&crate::doors::Doors>,
    ) -> Vec<AtlasDoor> {
        let Some(doors) = doors else {
            return Vec::new();
        };
        // `DoorVariant.IsHunterAtlasPrevented`: the recontainer's gates are not valid
        // emergence doors while containment is locked, even once an overcharge opened them.
        let prevented: &[u32] = match &self.scp079_recontainer {
            Some(r) if r.prevents_hunter_atlas() => &r.gates,
            _ => &[],
        };
        let mut out = Vec::new();
        for (net_id, position, room) in doors.passable_106_doors(world) {
            if prevented.contains(&net_id) {
                continue;
            }
            out.push(AtlasDoor {
                net_id,
                position,
                room,
            });
        }
        out
    }

    /// `SubroutineMessage.ServerApplyTrigger` for SCP-106's subroutines.
    pub(crate) fn on_scp106_subroutine(
        &mut self,
        conn: ConnectionId,
        msg: &SubroutineMessage,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Result<Vec<Log>, ReadError> {
        let (Some(p), Some(mut s)) = (self.scp106_params.clone(), self.scp106.get(&conn).cloned())
        else {
            return Ok(Vec::new());
        };
        let me = self.scp106_me(conn, players, now);
        let targets = self.scp106_targets(conn, players, now);
        let spectators: Vec<ConnectionId> = self
            .order
            .iter()
            .copied()
            .filter(|&c| {
                c != HOST_CONNECTION
                    && players
                        .get(conn)
                        .is_some_and(|t| self.spectating.is_spectating(c, t.net_id))
            })
            .collect();
        let rooms = &self.rooms;
        let physics = self.physics.as_ref();
        let result = s.on_command(
            &p,
            &self.scp106_context(now),
            msg.index,
            &msg.payload,
            &me,
            &targets,
            &|pos| rooms.room_at(pos, physics),
            conn,
            &spectators,
        );
        // ServerShoot commits its cooldown and rewards only after DealDamage succeeds.
        let mut logs = Vec::new();
        for a in result? {
            let Some(events) = self.run_scp106_action(conn, a, players, world, server, now) else {
                return Ok(logs);
            };
            logs.extend(events);
        }
        if let Some(state) = self.scp106.get_mut(&conn) {
            *state = s;
        }
        Ok(logs)
    }

    /// Every SCP-106's frame update.
    pub(crate) fn update_scp106(
        &mut self,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        doors: Option<&crate::doors::Doors>,
        now: f64,
        dt: f32,
    ) -> Vec<Log> {
        let Some(p) = self.scp106_params.clone() else {
            return Vec::new();
        };
        let mut logs = Vec::new();
        let atlas_doors = self.scp106_atlas_doors(world, doors);
        let owners: Vec<ConnectionId> = self.scp106.keys().copied().collect();
        for conn in owners {
            let me = self.scp106_me(conn, players, now);
            let Some(mut s) = self.scp106.remove(&conn) else {
                continue;
            };
            // Scp106MovementModule.ProcessColliders: the slowdown from the colliders the
            // capsule touches (passable doors and glass).
            let slowdown = self.scp106_slowdown(conn, &me, doors, world);
            s.set_slowdown_target(slowdown);
            let rooms = &self.rooms;
            let physics = self.physics.as_ref();
            let mut out = Vec::new();
            s.update(
                &p,
                &self.scp106_context(now),
                &me,
                &atlas_doors,
                &|pos| rooms.room_at(pos, physics),
                dt,
                &mut out,
            );
            if s.visibility_due(now) {
                let mut entries = Vec::new();
                for &other in &self.order {
                    if let (Some((Some(value), _, _)), Some(handle)) =
                        (self.scp106_observer(conn, other, now), players.get(other))
                    {
                        entries.push((handle.player_id, value));
                    }
                }
                let mut w = mirror_proto::NetworkWriter::new();
                w.write_u8(entries.len().min(u8::MAX as usize) as u8);
                for (id, value) in entries.into_iter().take(u8::MAX as usize) {
                    crate::fpc::write_player_id(&mut w, id);
                    w.write_u8(value);
                }
                out.push(Action::Rpc {
                    index: p.visibility,
                    payload: w.into_bytes(),
                    to: crate::scp173::Recipients::Only(vec![conn]),
                });
            }
            // TeslaGate: a submerged SCP-106 never triggers, a stalking one never idles.
            self.set_tesla_106_state(conn, s.submerged, s.stalk_active);
            self.scp106.insert(conn, s);
            for a in out {
                if let Some(events) = self.run_scp106_action(conn, a, players, world, server, now) {
                    logs.extend(events);
                }
            }
        }
        logs
    }

    /// `Scp106MovementModule.GetSlowdownFromCollider` over the colliders the capsule overlaps.
    fn scp106_slowdown(
        &self,
        conn: ConnectionId,
        me: &Me,
        doors: Option<&crate::doors::Doors>,
        world: &World,
    ) -> f32 {
        let Some(physics) = self.physics.as_ref() else {
            return 0.0;
        };
        let stats = self.spawnpoints.stats(i32::from(role::SCP_106));
        let (radius, height) = stats.map_or((0.36, 1.8), |s| (s.radius, s.height));
        let mask = physics.layers().mask(&["Door", "Glass"]);
        let overlaps = physics.overlap_sphere(me.position, radius.max(height / 2.0), mask);
        let glass = physics.layers().index("Glass");
        let mut target = 0.0f32;
        for overlap in overlaps {
            if glass == Some(overlap.layer) {
                target = 1.0;
                continue;
            }
            if let Some(doors) = doors
                && let Some(exact) = doors.passable_106_exact_state(world, overlap.group)
            {
                target = target.max((1.0 - exact).clamp(0.0, 1.0));
            }
        }
        let _ = conn;
        target
    }

    #[allow(clippy::too_many_arguments)]
    fn run_scp106_action(
        &mut self,
        owner: ConnectionId,
        action: Action,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Option<Vec<Log>> {
        Some(match action {
            Action::Rpc { index, payload, to } => {
                self.send_subroutine(owner, index, payload, &to, players, server, now);
                Vec::new()
            }
            Action::Damage { target, damage } => {
                let outcome =
                    self.scp106_damage(owner, target, damage, players, world, server, now);
                if outcome == Outcome::Nothing {
                    return None;
                }
                if outcome == Outcome::Death {
                    vec![format!(
                        "connection {target} was killed by SCP-106 (connection {owner})"
                    )]
                } else {
                    Vec::new()
                }
            }
            Action::Corrode { target } => {
                if !self.roles.get(&target).is_some_and(|r| r.is_alive()) {
                    return Some(Vec::new());
                }
                // Corroding.AttackerHub = Owner; EnableEffect<Corroding>(20).
                if let Some(attacker) = self.attacker(owner, players) {
                    self.corroding_attacker.insert(target, attacker);
                }
                self.effects.enable(
                    target,
                    Effect::Corroding,
                    scp106::CORRODING_TIME,
                    self.simulation_now,
                    players,
                    world,
                );
                Vec::new()
            }
            Action::Capture { target } => {
                // LastHumanTracker only runs during a round. A successful last-human
                // kill returns before capture, vigor, hitmarker and attack cooldown.
                if self.round_started()
                    && self
                        .roles
                        .get(&target)
                        .is_some_and(|r| crate::roles::is_human(r.role))
                    && !self.roles.iter().any(|(&conn, r)| {
                        conn != target && r.is_alive() && crate::roles::is_human(r.role)
                    })
                    && self.scp106_damage(
                        owner,
                        target,
                        crate::damage::KILL,
                        players,
                        world,
                        server,
                        now,
                    ) != Outcome::Nothing
                {
                    return None;
                }
                // PocketCorroding.Enabled: the pocket room's position + 1.5.
                let pocket = self
                    .rooms_named(crate::zones::room_name::POCKET)
                    .first()
                    .and_then(|&r| self.room_position(r))?;
                let position = add(pocket, [0.0, 1.5, 0.0]);
                if self.capture_in_pocket_dimension(target, position, players, world, server, now) {
                    vec![format!(
                        "connection {target} was captured by SCP-106 (connection {owner})"
                    )]
                } else {
                    return None;
                }
            }
            Action::Hitmarker => {
                self.send_scp_hitmarker(owner, players, server, now);
                Vec::new()
            }
            Action::Vigor(value) => {
                // VigorStat.WriteValue: byte CeilToInt(v * 255).
                if let Some(target) = players.get(owner) {
                    let stat = crate::stats::vigor_stat(value);
                    self.send_current_stat(owner, target.net_id, &stat, server, now);
                }
                Vec::new()
            }
            Action::Teleport(position) => {
                self.teleport(owner, position, server, now);
                vec![format!(
                    "SCP-106 (connection {owner}) emerged from the atlas"
                )]
            }
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn scp106_damage(
        &mut self,
        owner: ConnectionId,
        target: ConnectionId,
        damage: f32,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Outcome {
        let Some(attacker) = self.attacker(owner, players) else {
            return Outcome::Nothing;
        };
        let handler = DamageHandler {
            damage,
            ..DamageHandler::scp_kill(attacker, translation::POCKET_DECAY)
        };
        self.deal_damage(target, handler, Some(owner), players, world, server, now)
            .0
    }

    /// `Scp106HumeShieldController.HsRegeneration`: only while stalking and hidden.
    pub(crate) fn scp106_shield_regenerating(&self, conn: ConnectionId, now: f64) -> bool {
        self.scp106
            .get(&conn)
            .is_some_and(|s| s.stalk_active && s.is_hidden(now))
    }
}
