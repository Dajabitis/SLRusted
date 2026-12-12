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

/// One enemy observer's inputs to `Scp106StalkVisibilityController`.
struct ObserverInfo {
    player_id: i32,
    traumatized: bool,
    invigorated: bool,
    /// Accepted-position distance to SCP-106 (dictionary refresh).
    accepted_dist: f32,
    /// Received-claim distance to SCP-106 (visibility threshold).
    received_dist: f32,
    /// `HealthStat.MaxValue - CurValue`.
    missing: f32,
}

impl Session {
    /// `Scp106StalkVisibilityController.RefreshDamageDictionary` for every
    /// stalking SCP-106, run before position distribution (vanilla refreshes on
    /// position update, ahead of the distributor's LateUpdate).
    pub(super) fn refresh_scp106_sync_damage(&mut self, players: &Players, now: f64) {
        let owners: Vec<ConnectionId> = self
            .scp106
            .iter()
            .filter(|(_, s)| s.stalk_active)
            .map(|(&c, _)| c)
            .collect();
        for owner in owners {
            let mut dict = std::collections::HashMap::new();
            for &other in &self.order {
                if let Some(info) = self.scp106_observer_state(owner, other, players, now)
                    && let Some(value) = scp106::Scp106::visible_damage(
                        info.traumatized,
                        info.missing,
                        info.accepted_dist,
                    )
                {
                    dict.insert(info.player_id, value);
                }
            }
            if let Some(s) = self.scp106.get_mut(&owner) {
                s.sync_damage = dict;
            }
        }
    }

    /// Scp106VisibilityController.GetActiveFlags and Scp106StalkVisibilityController.
    /// Only enemy FPC observers are subject to the sinkhole flag.
    pub(super) fn scp106_hidden_pairs(
        &self,
        players: &Players,
        now: f64,
    ) -> std::collections::HashSet<(ConnectionId, ConnectionId)> {
        let mut hidden = std::collections::HashSet::new();
        for (&owner, scp) in &self.scp106 {
            if !scp.is_hidden(now) {
                continue;
            }
            for &other in &self.order {
                let Some(info) = self.scp106_observer_state(owner, other, players, now) else {
                    continue;
                };
                if !Self::scp106_get_visibility(scp, &info, now) {
                    hidden.insert((other, owner));
                }
            }
        }
        hidden
    }

    /// Whether this observer may see the submerged SCP-106 (voice routing shares
    /// the rule): non-enemies always can; an enemy the stale `SyncDamage`
    /// dictionary does not contain cannot.
    pub(super) fn scp106_visible_to(
        &self,
        owner: ConnectionId,
        other: ConnectionId,
        players: &Players,
        now: f64,
    ) -> bool {
        let Some(scp) = self.scp106.get(&owner) else {
            return true;
        };
        match self.scp106_observer_state(owner, other, players, now) {
            Some(info) => Self::scp106_get_visibility(scp, &info, now),
            None => {
                // Not an enemy FPC observer: visible, unless an enemy without an
                // FPC body, which vanilla CheckPlayer hides.
                let enemy = self
                    .roles
                    .get(&other)
                    .and_then(|r| self.spawnpoints.team(i32::from(r.role)))
                    .is_some_and(crate::scp173::is_enemy_of_scps);
                !enemy
            }
        }
    }

    /// `Scp106StalkVisibilityController.GetVisibilityForPlayer` over the stored
    /// dictionary: not stalking or barely submerged observers see through;
    /// Invigorated never does; Traumatized always does; otherwise the observer's
    /// received-claim distance against its dictionary byte decides.
    fn scp106_get_visibility(scp: &scp106::Scp106, info: &ObserverInfo, now: f64) -> bool {
        let Some(&value) = scp.sync_damage.get(&info.player_id) else {
            return false;
        };
        if !scp.stalk_active || scp.submerge_progress(now) < 0.8 {
            return true;
        }
        if info.invigorated {
            return false;
        }
        if info.traumatized {
            return true;
        }
        info.received_dist < f32::from(value) * 0.3 + 4.0
    }

    /// `Scp106StalkVisibilityController.RefreshDamageDictionary` inputs for one
    /// enemy FPC observer: accepted and received distances, missing HP from the
    /// live health record (admin max changes included).
    fn scp106_observer_state(
        &self,
        owner: ConnectionId,
        other: ConnectionId,
        players: &Players,
        now: f64,
    ) -> Option<ObserverInfo> {
        if other == HOST_CONNECTION || other == owner || !self.fpc.contains_key(&other) {
            return None;
        }
        let state = self.roles.get(&other)?;
        if !state.is_alive()
            || !crate::scp173::is_enemy_of_scps(self.spawnpoints.team(i32::from(state.role))?)
        {
            return None;
        }
        let owner_position = self.position_of(owner);
        let accepted = state.position;
        let received = self
            .motors
            .get(&other)
            .and_then(|m| m.received())
            .map_or(accepted, |r| self.waypoints.world(&r));
        let health = self.health.get(&other)?;
        Some(ObserverInfo {
            player_id: players.get(other)?.player_id,
            traumatized: self.effects.active(other, Effect::Traumatized, now),
            invigorated: self.effects.active(other, Effect::Invigorated, now),
            accepted_dist: crate::geometry::length(crate::geometry::sub(accepted, owner_position)),
            received_dist: crate::geometry::length(crate::geometry::sub(received, owner_position)),
            missing: health.max_health - health.health,
        })
    }

    fn scp106_context(
        &self,
        world: &World,
        doors: Option<&crate::doors::Doors>,
        now: f64,
    ) -> Context<'_> {
        let passable_doors: Vec<u32> = doors
            .map(|d| {
                d.passable_106_doors(world)
                    .into_iter()
                    .map(|(id, _, _)| id)
                    .collect()
            })
            .unwrap_or_default();
        let tesla_ids: Vec<u32> = self.teslas.gate_ids().collect();
        Context {
            waypoints: &self.waypoints,
            collisions: self
                .physics
                .as_ref()
                .map(|physics| Collisions::new(physics, passable_doors, tesla_ids)),
            now,
        }
    }

    fn scp106_me(&self, conn: ConnectionId, players: &Players, now: f64) -> Me {
        let state = self.roles.get(&conn).copied().unwrap_or_default();
        // `FpcMotor.MovementDetected`: the last client sync carried a position bit.
        let movement_detected = self
            .motors
            .get(&conn)
            .is_some_and(|m| m.movement_detected());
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

    /// `SafeLocationFinder.GetLocations` for one atlas emergence: connectors
    /// linked to the sent room first (valid two-room links containing it), then
    /// passable doors whose registered rooms contain it, deduplicated by position.
    /// Built only on the emergence tick.
    fn scp106_atlas_candidates(
        &self,
        scp: &scp106::Scp106,
        world: &World,
        doors: Option<&crate::doors::Doors>,
    ) -> Vec<AtlasDoor> {
        let physics = self.physics.as_ref();
        let Some(room) = scp
            .atlas_room()
            .or_else(|| self.rooms.room_at(scp.atlas_destination(), physics))
        else {
            return Vec::new();
        };
        let mut out: Vec<AtlasDoor> = Vec::new();
        let push = |net_id: u32, position: crate::geometry::Vec3, out: &mut Vec<AtlasDoor>| {
            if !out.iter().any(|d| d.position == position) {
                out.push(AtlasDoor {
                    net_id,
                    position,
                    room,
                });
            }
        };
        for pose in &self.connector_poses {
            let mut linked: Vec<usize> = Vec::new();
            for offset in crate::pocket_exit::CONNECTOR_OFFSETS {
                if let Some(r) = self
                    .rooms
                    .grid_room(crate::zones::coords(crate::geometry::add(
                        pose.position,
                        offset,
                    )))
                    && !linked.contains(&r)
                {
                    linked.push(r);
                }
            }
            if linked.len() >= 2 && linked.contains(&room) {
                push(0, pose.position, &mut out);
            }
        }
        if let Some(doors) = doors {
            // `DoorVariant.IsHunterAtlasPrevented`: the recontainer's gates are not
            // valid emergence doors while containment is locked.
            let prevented: &[u32] = match &self.scp079_recontainer {
                Some(r) if r.prevents_hunter_atlas() => &r.gates,
                _ => &[],
            };
            for (net_id, position) in
                doors.atlas_candidate_doors(world, room, |pos| self.rooms.room_at(pos, physics))
            {
                if prevented.contains(&net_id) {
                    continue;
                }
                push(net_id, position, &mut out);
            }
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
        let mut me = self.scp106_me(conn, players, now);
        // `FpcBacktracker` for the owner (0.1 s window + 0.15 s forecast): expand
        // the recent bounds the core's claimed-owner lookup runs against.
        if msg.index == p.attack
            && let Some(claimed_owner) = scp106_owner_claim(&msg.payload, &self.waypoints)
        {
            let eye = me.camera.position[1] - me.position[1];
            me.recent = self.backtrack_bounds(conn, me.position, eye, claimed_owner, now, 0.1);
        }
        // Only the attack reads targets/spectators; stalk/atlas commands (and spam
        // of them) must not pay the O(N) builds.
        let (targets, spectators) = if msg.index == p.attack {
            let spectators: Vec<ConnectionId> = match players.get(conn) {
                Some(owner_handle) => self
                    .order
                    .iter()
                    .copied()
                    .filter(|&c| {
                        c != HOST_CONNECTION
                            && self.spectating.is_spectating(c, owner_handle.net_id)
                    })
                    .collect(),
                None => Vec::new(),
            };
            (self.scp106_targets(conn, players, now), spectators)
        } else {
            (Vec::new(), Vec::new())
        };
        let rooms = &self.rooms;
        let physics = self.physics.as_ref();
        let result = s.on_command(
            &p,
            &self.scp106_context(world, None, now),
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
        if self.scp106.is_empty() {
            return Vec::new();
        }
        let Some(p) = self.scp106_params.clone() else {
            return Vec::new();
        };
        let mut logs = Vec::new();
        let owners: Vec<ConnectionId> = self.scp106.keys().copied().collect();
        for conn in owners {
            let me = self.scp106_me(conn, players, now);
            let Some(mut s) = self.scp106.remove(&conn) else {
                continue;
            };
            // Atlas candidates are only read on the emergence tick; building them
            // every distribute tick for every door was pure waste.
            let atlas_doors = if s.atlas_emerging(now) {
                self.scp106_atlas_candidates(&s, world, doors)
            } else {
                Vec::new()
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
                &self.scp106_context(world, doors, now),
                &me,
                &atlas_doors,
                &|pos| rooms.room_at(pos, physics),
                dt,
                &mut out,
            );
            // The damage dictionary was refreshed in `distribute_positions`
            // (before this tick's packets); it persists stale after unstalking.
            if s.visibility_due(now) {
                let mut entries = Vec::new();
                for &other in &self.order {
                    if let (Some(handle), Some(&value)) = (
                        players.get(other),
                        s.sync_damage
                            .get(&players.get(other).map_or(0, |h| h.player_id)),
                    ) {
                        entries.push((handle.player_id, value));
                    }
                }
                let mut w = mirror_proto::NetworkWriter::new();
                // `(byte)SyncDamage.Count` wraps; every entry is still written.
                w.write_u8(entries.len() as u8);
                for (id, value) in entries {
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

    /// `FpcCollisionProcessor.ProcessPair` detections for SCP-106's move from `start`
    /// toward `target`: capsule overlaps at the start pose plus the swept capsule along
    /// the frame move (sampled spheres, the codebase's capsule approximation).
    /// Returns the collider groups the move must ignore (`ProcessColliders` disables
    /// every collider with slowdown > 0), the resulting slowdown target, and the doors
    /// passed at exact state 0 (`ServerSpawnForAllDoor`).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn scp106_passage(
        physics: &sl_physics::PhysicsWorld,
        doors: Option<&crate::doors::Doors>,
        world: &World,
        start: crate::geometry::Vec3,
        target: Option<crate::geometry::Vec3>,
        radius: f32,
        height: f32,
        skin: f32,
    ) -> ([u32; 8], f32, Vec<u32>) {
        let mask = physics.layers().mask(&["Door", "Glass"]);
        let door_layer = physics.layers().index("Door");
        let glass_layer = physics.layers().index("Glass");
        let detect_radius = radius + skin;
        let end = target.unwrap_or(start);
        let move_len = crate::geometry::length(crate::geometry::sub(end, start));
        let move_steps = (move_len / (detect_radius * 0.5).max(0.02)).ceil() as usize;
        let vert_steps = ((height / detect_radius.max(0.02)) / 2.0).ceil() as usize;
        let mut seen: Vec<usize> = Vec::new();
        let mut groups = [0u32; 8];
        let mut group_count = 0usize;
        let mut slowdown = 0.0f32;
        let mut spawn_doors: Vec<u32> = Vec::new();
        let classify = |overlap: &sl_physics::Overlap,
                        groups: &mut [u32; 8],
                        group_count: &mut usize,
                        slowdown: &mut f32,
                        spawn_doors: &mut Vec<u32>| {
            if Some(overlap.layer) == glass_layer {
                // `GetSlowdownFromCollider`: only BoxCollider glass is passable, at 1.0.
                let is_box = physics
                    .instance(overlap.instance)
                    .is_some_and(|i| i.shape == sl_physics::Shape::Box);
                if is_box {
                    *slowdown = 1.0;
                    if overlap.group != 0 && !groups.contains(&overlap.group) && *group_count < 8 {
                        groups[*group_count] = overlap.group;
                        *group_count += 1;
                    }
                }
            } else if Some(overlap.layer) == door_layer
                && let Some(doors) = doors
                && let Some(exact) = doors.passable_106_exact_state(world, overlap.group)
            {
                let value = (1.0 - exact).clamp(0.0, 1.0);
                *slowdown = slowdown.max(value);
                if value > 0.0
                    && overlap.group != 0
                    && !groups.contains(&overlap.group)
                    && *group_count < 8
                {
                    groups[*group_count] = overlap.group;
                    *group_count += 1;
                }
                if exact <= 0.0 && !spawn_doors.contains(&overlap.group) {
                    spawn_doors.push(overlap.group);
                }
            }
        };
        for step in 0..=move_steps.max(1) {
            let t = step as f32 / move_steps.max(1) as f32;
            let base = crate::geometry::add(
                start,
                crate::geometry::scale(crate::geometry::sub(end, start), t),
            );
            for v in 0..=vert_steps.max(1) {
                let f = v as f32 / vert_steps.max(1) as f32;
                let point = [base[0], start[1] - height / 2.0 + height * f, base[2]];
                for overlap in physics.overlap_sphere(point, detect_radius, mask) {
                    if seen.contains(&overlap.instance) {
                        continue;
                    }
                    seen.push(overlap.instance);
                    classify(
                        &overlap,
                        &mut groups,
                        &mut group_count,
                        &mut slowdown,
                        &mut spawn_doors,
                    );
                }
            }
            if step == 0 && move_steps == 0 {
                break;
            }
        }
        (groups, slowdown, spawn_doors)
    }

    /// The slowdown target detected during this tick's motor pass; without a motor
    /// pass (no physics at move time) detections are recomputed at the current pose.
    fn scp106_slowdown(
        &self,
        conn: ConnectionId,
        me: &Me,
        doors: Option<&crate::doors::Doors>,
        world: &World,
    ) -> f32 {
        if let Some(&slowdown) = self.scp106_passage_slowdown.get(&conn) {
            return slowdown;
        }
        let Some(physics) = self.physics.as_ref() else {
            return 0.0;
        };
        let stats = self.spawnpoints.stats(i32::from(role::SCP_106));
        let (radius, height, skin) =
            stats.map_or((0.36, 1.8, 0.06), |s| (s.radius, s.height, s.skin_width));
        Self::scp106_passage(
            physics,
            doors,
            world,
            me.position,
            None,
            radius,
            height,
            skin,
        )
        .1
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn run_scp106_action(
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
                self.corroding_attacker.insert(target, owner);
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
                // `IsLastScpTarget` reads the LastHumanTracker snapshot (refreshed
                // only while a round runs). A successful last-human kill returns
                // before capture, vigor, hitmarker and attack cooldown.
                if players
                    .get(target)
                    .is_some_and(|h| self.last_human_target == Some(h.net_id))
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
                // `Scp106Attack.OnPlayerTeleported` fires before the pocket teleport
                // itself; SCP-079's TerminationRewards pays out on it with a
                // synthesized PocketDecay handler, victim still in the capture room.
                if let Some(attacker) = self.attacker(owner, players) {
                    let handler = DamageHandler {
                        damage: crate::damage::KILL,
                        ..DamageHandler::scp_kill(attacker, translation::POCKET_DECAY)
                    };
                    self.scp079_on_death(target, &handler, players, world, server, now);
                }
                // PocketCorroding.Enabled: the pocket room's position + 1.5. A missing
                // pocket room (or refused teleport) still grants the capture rewards
                // and cooldown below, exactly like the vanilla fallthrough.
                let Some(pocket) = self
                    .rooms_named(crate::zones::room_name::POCKET)
                    .first()
                    .and_then(|&r| self.room_position(r))
                else {
                    return Some(Vec::new());
                };
                let position = add(pocket, [0.0, 1.5, 0.0]);
                if self.capture_in_pocket_dimension(target, position, players, world, server, now) {
                    vec![format!(
                        "connection {target} was captured by SCP-106 (connection {owner})"
                    )]
                } else {
                    Vec::new()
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

/// The attack command's claimed owner position (world), for the backtracker
/// forecast expansion. `None` on malformed input (the core parse reports it).
fn scp106_owner_claim(
    payload: &[u8],
    waypoints: &crate::waypoints::Waypoints,
) -> Option<crate::geometry::Vec3> {
    let mut r = mirror_proto::NetworkReader::new(payload);
    crate::fpc::read_player_id(&mut r).ok()?;
    crate::waypoints::RelativePosition::read(&mut r).ok()?;
    crate::geometry::read_claim_rotation(&mut r).ok()?;
    let owner = crate::waypoints::RelativePosition::read(&mut r).ok()?;
    Some(waypoints.world(&owner))
}
