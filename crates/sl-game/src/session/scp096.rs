//! `Session` integration for SCP-096: the face detection, the rage cycle, the slap and charge
//! damage (hitbox models, windows, doors), Try Not To Cry and the rage speeds.

use mirror_proto::ReadError;
use sl_net::world::{HOST_CONNECTION, World};
use sl_net::{ConnectionId, MirrorServer};

use super::{Log, Session};
use crate::damage::{DamageHandler, Outcome};
use crate::effects::Effect;
use crate::geometry::{Vec3, add, normalized, rotate, scale, sqr_distance};
use crate::players::Players;
use crate::scp096::{
    self, Action, Collisions, Context, Destructible, Gate, Me, PRY_DOOR_KILL_HEIGHT,
    PRY_DOOR_KILL_RADIUS, Target,
};
use crate::scp173::{DEFAULT_X_SCREEN_EDGE, TARGET_BACKTRACKING};
use crate::subroutines::SubroutineMessage;
use crate::waypoints::RelativePosition;

#[derive(Clone, Copy)]
struct HitVolume {
    center: Vec3,
    radius: f32,
    oriented: Option<(Vec3, [f32; 4])>,
}

impl HitVolume {
    fn sphere((center, radius): (Vec3, f32)) -> Self {
        Self {
            center,
            radius,
            oriented: None,
        }
    }
}

impl Session {
    fn scp096_context(&self, now: f64) -> Context<'_> {
        Context {
            waypoints: &self.waypoints,
            collisions: self.physics.as_ref().map(Collisions::new),
            now,
        }
    }

    fn scp096_me(&self, conn: ConnectionId, now: f64) -> Me {
        let state = self.roles.get(&conn).copied().unwrap_or_default();
        let camera = self.camera(conn, &state);
        Me {
            position: state.position,
            camera,
            x_screen_edge: self
                .x_screen_edges
                .get(&conn)
                .copied()
                .unwrap_or(DEFAULT_X_SCREEN_EDGE),
            grounded: self.fpc.get(&conn).is_none_or(|f| f.grounded),
            recent: self.recent_bounds(conn, state.position, 0.1, now),
        }
    }

    /// Every other player as SCP-096's abilities see them. `claims` are the slap
    /// command's per-victim claimed positions (player id, world), backtracked like
    /// `FpcBacktracker` for the volume test; `head` is 096's face point for the
    /// SCP-244 fog and darkness gates of the face check.
    #[allow(clippy::too_many_arguments)]
    fn scp096_targets(
        &self,
        owner: ConnectionId,
        players: &Players,
        world: &World,
        now: f64,
        volume: Option<HitVolume>,
        head: Vec3,
        claims: &[(i32, Vec3)],
    ) -> Vec<Target> {
        // `VisionInformation.CheckIsInDarkness` room half: any light controller of
        // the head's room within 50 m in Y is disabled.
        let head_dark = self
            .rooms
            .room_at(head, self.physics.as_ref())
            .is_some_and(|room| self.facility.room_darkened(world, room, head[1]));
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
            let fpc = self.fpc.contains_key(&conn);
            let yaw = self.view_yaw(conn, state.yaw);
            let recent = self.tracer_bounds(conn, state.position, TARGET_BACKTRACKING);
            // Slap claims move the victim's hitboxes to the backtracked pose
            // (`FpcBacktracker` for the target, current rotation kept).
            let pose = claims
                .iter()
                .rev()
                .find(|(id, _)| *id == handle.player_id)
                .map_or(state.position, |(_, claimed)| {
                    recent.closest_point(*claimed)
                });
            let capsule_scale = self.hitbox_capsule_scale(conn, state.role);
            let root_offset = self.model_root_offset(conn, state.role);
            let hit_centers = match (volume, self.spawnpoints.model(state.role as i32)) {
                (
                    Some(HitVolume {
                        center,
                        radius: reach,
                        oriented: Some((half, rotation)),
                    }),
                    Some(model),
                ) if sqr_distance(center, pose) <= (reach + 2.5) * (reach + 2.5) => {
                    match self.current_pose(conn, state.role, now) {
                        Some(matrices) => model.box_hit_centers_in_pose(
                            pose,
                            yaw,
                            self.scale(conn),
                            matrices,
                            center,
                            half,
                            rotation,
                            capsule_scale,
                            root_offset,
                        ),
                        None => model.box_hit_centers(
                            pose,
                            yaw,
                            self.scale(conn),
                            center,
                            half,
                            rotation,
                            capsule_scale,
                            root_offset,
                        ),
                    }
                }
                (Some(HitVolume { center, radius, .. }), Some(model))
                    if sqr_distance(center, pose) <= (radius + 2.5) * (radius + 2.5) =>
                {
                    match self.current_pose(conn, state.role, now) {
                        Some(matrices) => model.sphere_hit_centers_in_pose(
                            pose,
                            yaw,
                            self.scale(conn),
                            matrices,
                            center,
                            radius,
                            capsule_scale,
                            root_offset,
                        ),
                        None => model.sphere_hit_centers(
                            pose,
                            yaw,
                            self.scale(conn),
                            center,
                            radius,
                            capsule_scale,
                            root_offset,
                        ),
                    }
                }
                _ => Vec::new(),
            };
            let camera = self.camera(conn, state);
            // `CheckAttachments`: the held item emits light — a switched-on
            // flashlight/lantern, or anything `ILightEmittingItem` on a firearm
            // (flashlight attachment, night-vision scope past ADS 0.6, disruptor ADS).
            let viewer_light = self.inventories.as_ref().is_some_and(|inv| {
                inv.current(conn).is_some_and(|(serial, item)| {
                    (matches!(
                        item,
                        crate::inventory::item::FLASHLIGHT | crate::inventory::item::LANTERN
                    ) && inv.light_enabled(serial))
                        || inv.firearms.is_emitting_light(serial)
                })
            });
            out.push(Target {
                conn,
                player_id: handle.player_id,
                team,
                fpc,
                spawn_protected: self.effects.active(conn, Effect::SpawnProtected, now),
                position: state.position,
                camera,
                x_screen_edge: self
                    .x_screen_edges
                    .get(&conn)
                    .copied()
                    .unwrap_or(DEFAULT_X_SCREEN_EDGE),
                hit_centers,
                fog_blocked: self.searches.fog_blocks_sight(camera.position, head, world),
                darkness_blocked: head_dark
                    && !viewer_light
                    && !self.effects.active(conn, Effect::NightVision, now),
            });
        }
        out
    }

    /// The windows and damageable doors near a point.
    fn scp096_destructibles(&self, volume: HitVolume) -> Vec<Destructible> {
        let HitVolume {
            center,
            radius,
            oriented,
        } = volume;
        let mut out = Vec::new();
        let mut add_hit = |net_id, point, is_window: bool| {
            // `Scp096HitHandler.CheckDoorHit`: a breakable door at exact state 1 is
            // consumed without damage (its exact state reaches 1 before the
            // animation progress does, and destroyed doors read exact 1).
            if !is_window
                && self
                    .door_states
                    .get(&net_id)
                    .is_some_and(|d| !d.enabled || d.exact == 1.0)
            {
                return;
            }
            out.push(Destructible {
                net_id,
                center: point,
                is_window,
            });
        };
        if let Some(world) = &self.physics {
            let mask = world.layers().mask(&["Door", "Glass"]);
            for hit in world.overlap_sphere(center, radius, mask) {
                let net_id = hit.group;
                let window = self.windows.windows.get(&net_id);
                let is_window = window.is_some_and(|w| !w.broken);
                let is_door = window.is_none() && self.door_targets.contains_key(&net_id);
                if !is_window && !is_door {
                    continue;
                }
                // Group membership first: scenery mesh colliders (DummyDoor LODs)
                // never reach the oriented-box narrow phase.
                if let Some((half, rotation)) = oriented
                    && !world.instance_intersects_box(hit.instance, center, half, rotation)
                {
                    continue;
                }
                let Some(instance) = world.instance(hit.instance) else {
                    continue;
                };
                // `BreakableGlass.CenterOfMass` is the window object's position, the same
                // point `WindowInstance.position` stores; every child collider shares it.
                if is_window {
                    add_hit(net_id, window.unwrap().position, true);
                } else {
                    add_hit(net_id, instance.bounds.center(), false);
                }
            }
        } else {
            let inside = |point| {
                oriented.map_or_else(
                    || sqr_distance(center, point) <= radius * radius,
                    |(half, rotation)| scp096::box_contains(center, half, rotation, point),
                )
            };
            for w in self.windows.windows.values() {
                if !w.broken && inside(w.position) {
                    add_hit(w.net_id, w.position, true);
                }
            }
            for (&net_id, &position) in &self.door_targets {
                if inside(position) {
                    add_hit(net_id, position, false);
                }
            }
        }
        out
    }

    /// The `PryableDoor` named by a pry-gate command, resolved through this frame's door snapshot.
    fn scp096_gate(&self, payload: &[u8]) -> Option<Gate> {
        let key = crate::doors::Doors::pry_gate_ref(payload)?;
        self.pry_gates.get(&key).map(|g| Gate {
            net_id: g.net_id,
            component: g.component,
            position: g.position,
            target_state: g.target_state,
            exact_state: g.exact_state,
            pry_positions: g.pry_positions,
        })
    }

    /// `SubroutineMessage.ServerApplyTrigger` for SCP-096's subroutines.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn on_scp096_subroutine(
        &mut self,
        conn: ConnectionId,
        msg: &SubroutineMessage,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
        mut doors: Option<&mut crate::doors::Doors>,
    ) -> Result<Vec<Log>, ReadError> {
        let (Some(p), Some(mut s)) = (self.scp096_params.clone(), self.scp096.remove(&conn)) else {
            return Ok(Vec::new());
        };
        let mut me = self.scp096_me(conn, now);
        // The attack's sphere / the charge's box from the claimed position.
        // `FpcBacktracker` for the owner (0.1 s + 0.15 s forecast) expands the
        // recent bounds both the sphere centre and the core's LOS camera derive from.
        // `Scp096TryNotToCryAbility.ServerValidate` backtracks with the default
        // owner backtracker (0.1 s + forecast), like the slap's owner claim.
        if msg.index == p.try_not_to_cry && !msg.payload.is_empty() {
            let mut r = mirror_proto::NetworkReader::new(&msg.payload);
            if let Ok(claim) = RelativePosition::read(&mut r) {
                let eye = me.camera.position[1] - me.position[1];
                let claimed = self.waypoints.world(&claim);
                me.recent = self.backtrack_bounds(conn, me.position, eye, claimed, now, 0.1);
            }
        }
        let claims = if msg.index == p.attack {
            match attack_claims(&msg.payload, &self.waypoints) {
                Some((claimed_owner, claims)) => {
                    let eye = me.camera.position[1] - me.position[1];
                    me.recent =
                        self.backtrack_bounds(conn, me.position, eye, claimed_owner, now, 0.1);
                    claims
                }
                None => Vec::new(),
            }
        } else {
            Vec::new()
        };
        let volume = if msg.index == p.attack {
            attack_sphere(&msg.payload, &self.waypoints, &me, &p).map(HitVolume::sphere)
        } else {
            None
        };
        let head = me.head_position(&p);
        // Only the slap reads the viewer list on the command path; the per-frame
        // update builds its own.
        let targets = if msg.index == p.attack {
            self.scp096_targets(conn, players, world, now, volume, head, &claims)
        } else {
            Vec::new()
        };
        let destructibles = volume.map_or_else(Vec::new, |v| self.scp096_destructibles(v));
        let gate = if msg.index == p.prygate {
            // With the live registry at hand, resolve the gate now (vanilla reads
            // TargetState/GetExactState live in ServerProcessCmd); the snapshot is
            // only the fallback when no registry was threaded through.
            match doors.as_deref() {
                Some(doors) => doors.pryable_gate(world, &msg.payload).map(|g| Gate {
                    net_id: g.net_id,
                    component: g.component,
                    position: g.position,
                    target_state: g.target_state,
                    exact_state: g.exact_state,
                    pry_positions: g.pry_positions,
                }),
                None => self.scp096_gate(&msg.payload),
            }
        } else {
            None
        };
        let previous_rage = s.rage();
        let trace_zoom =
            super::scp_trace() && (msg.index == p.charge || msg.index == p.try_not_to_cry);
        let charge_refusal = if trace_zoom && msg.index == p.charge {
            s.charge_refusal(now)
        } else {
            None
        };
        let result = s.on_command(
            &p,
            &self.scp096_context(now),
            msg.index,
            &msg.payload,
            gate,
            &me,
            &targets,
            &destructibles,
        );
        if trace_zoom {
            let path = if msg.index == p.charge {
                "charge"
            } else {
                "try-not-to-cry"
            };
            let decision = if result.is_err() {
                "decode-error"
            } else if msg.index == p.charge {
                charge_refusal.unwrap_or("accepted")
            } else if msg.payload.is_empty() {
                "released"
            } else if s.is_trying_not_to_cry() {
                "accepted"
            } else if s.rage() != scp096::rage_state::DOCILE {
                "not-docile"
            } else {
                "invalid-cry-pose"
            };
            eprintln!(
                "SCP-096 Zoom conn={conn} now={now:.3} path={path} result={decision} rage={} ability={}",
                s.rage_name(),
                s.ability_name(),
            );
        }
        let rage_changed =
            (previous_rage != s.rage()).then(|| self.plugin_player_incarnation(conn));
        self.scp096.insert(conn, s);
        let mut logs = Vec::new();
        for a in result? {
            logs.extend(self.run_scp096_action(
                conn,
                a,
                players,
                world,
                server,
                now,
                doors.as_deref_mut(),
            ));
        }
        if let Some(incarnation) = rage_changed {
            self.notify_scp096_rage_phase_changed(
                conn,
                previous_rage,
                incarnation,
                players,
                server.plugin_events(),
            );
        }
        Ok(logs)
    }

    /// Every SCP-096's frame update.
    pub(crate) fn update_scp096(
        &mut self,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
        dt: f32,
    ) -> Vec<Log> {
        let Some(p) = self.scp096_params.clone() else {
            return Vec::new();
        };
        let mut logs = Vec::new();
        let owners: Vec<ConnectionId> = self.scp096.keys().copied().collect();
        for conn in owners {
            let mut me = self.scp096_me(conn, now);
            // Vanilla Scp096TryNotToCryAbility.Update calls the very same
            // ServerValidate / FpcBacktracker as ServerProcessCmd. Rechecking
            // with history alone rejects a freshly confirmed, valid wall
            // claim before the server catches up with ordinary in-flight FPC.
            if let Some(claim) = self.scp096.get(&conn).and_then(|s| s.active_cry_claim())
                && self.waypoints.has(claim.waypoint)
            {
                let eye = me.camera.position[1] - me.position[1];
                let claimed = self.waypoints.world(&claim);
                me.recent = self.backtrack_bounds(conn, me.position, eye, claimed, now, 0.1);
            }
            // The charge's box: the hub's position + offset, the box's reach as the radius.
            let charging = self.scp096.get(&conn).is_some_and(|s| s.is_charging());
            let pry_sphere = self
                .scp096
                .get(&conn)
                .and_then(|s| s.pry_gate())
                .map(|gate| {
                    (
                        add(gate.position, [0.0, PRY_DOOR_KILL_HEIGHT, 0.0]),
                        PRY_DOOR_KILL_RADIUS,
                    )
                });
            let volume = if charging {
                let yaw_rot = crate::geometry::yaw_rotation(me.camera.yaw);
                let center = add(me.position, rotate(yaw_rot, p.charge_offset));
                let reach = crate::geometry::length(p.charge_extents);
                Some(HitVolume {
                    center,
                    radius: reach,
                    oriented: Some((p.charge_extents, yaw_rot)),
                })
            } else {
                pry_sphere.map(HitVolume::sphere)
            };
            let head = me.head_position(&p);
            let targets = self.scp096_targets(conn, players, world, now, volume, head, &[]);
            let destructibles = volume.map_or_else(Vec::new, |v| self.scp096_destructibles(v));
            let Some(mut s) = self.scp096.remove(&conn) else {
                continue;
            };
            // `ServerCheckTargets` iterates every hub including 096 itself:
            // a self-attacker target (own grenade) is removed by the enemy gate.
            s.on_player_removed(conn);
            let previous_rage = s.rage();
            let actions = s.update(
                &p,
                &self.scp096_context(now),
                &me,
                &targets,
                &destructibles,
                dt,
            );
            let rage_changed =
                (previous_rage != s.rage()).then(|| self.plugin_player_incarnation(conn));
            self.scp096.insert(conn, s);
            for a in actions {
                logs.extend(self.run_scp096_action(conn, a, players, world, server, now, None));
            }
            if let Some(incarnation) = rage_changed {
                self.notify_scp096_rage_phase_changed(
                    conn,
                    previous_rage,
                    incarnation,
                    players,
                    server.plugin_events(),
                );
            }
        }
        logs
    }

    /// `StareCommand.ShyStare`: `Scp096RageCycleAbility.ServerTryEnableInput`.
    pub fn scp096_try_enable_input(
        &mut self,
        conn: ConnectionId,
        duration: f64,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let Some(p) = self.scp096_params.clone() else {
            return false;
        };
        let Some(state) = self.scp096.get_mut(&conn) else {
            return false;
        };
        let actions = state.server_try_enable_input(&p, duration, now);
        for a in actions {
            self.run_scp096_action(conn, a, players, world, server, now, None);
        }
        true
    }

    /// `AbilityCooldownReset` for SCP-096: clear the charge cooldown and send its
    /// confirmation (`UpdateCooldown`).
    pub fn scp096_charge_cooldown_reset(
        &mut self,
        conn: ConnectionId,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let Some(p) = self.scp096_params.clone() else {
            return false;
        };
        let Some(state) = self.scp096.get_mut(&conn) else {
            return false;
        };
        let actions = state.charge_cooldown_reset_actions(&p, now);
        for a in actions {
            self.run_scp096_action(conn, a, players, world, server, now, None);
        }
        true
    }

    /// Only the two live phase fields, not target sets or the movement state.
    pub(crate) fn scp096_phase_bytes(&self, conn: ConnectionId) -> Option<(u8, u8)> {
        let role = self.roles.get(&conn)?;
        if role.role != crate::roles::role::SCP_096 || !role.is_alive() {
            return None;
        }
        let state = self.scp096.get(&conn)?;
        Some((state.rage(), state.ability()))
    }

    /// `StateCommand` (`096state`): `RageState` and `AbilityState` by name.
    pub fn scp096_state(&self, conn: ConnectionId) -> Option<(&'static str, &'static str)> {
        self.scp096
            .get(&conn)
            .map(|s| (s.rage_name(), s.ability_name()))
    }

    #[allow(clippy::too_many_arguments)]
    fn run_scp096_action(
        &mut self,
        owner: ConnectionId,
        action: Action,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
        doors: Option<&mut crate::doors::Doors>,
    ) -> Vec<Log> {
        match action {
            Action::Rpc { index, payload, to } => {
                if super::scp_trace()
                    && let Some(p) = self.scp096_params.as_ref()
                {
                    if index == p.state
                        && let [rage, ability] = payload.as_slice()
                    {
                        eprintln!(
                            "SCP-096 Zoom conn={owner} now={now:.3} rpc=state rage={rage} ability={ability}"
                        );
                    } else if index == p.charge {
                        let mut r = mirror_proto::NetworkReader::new(&payload);
                        if let (Ok(cooldown_end), Ok(_), Ok(charge_end)) =
                            (r.read_f64(), r.read_f64(), r.read_f64())
                        {
                            eprintln!(
                                "SCP-096 Zoom conn={owner} now={now:.3} rpc=charge cooldown_end={cooldown_end:.3} charge_end={charge_end:.3}"
                            );
                        }
                    } else if index == p.prygate {
                        eprintln!("SCP-096 Zoom conn={owner} now={now:.3} rpc=pry-gate");
                    }
                }
                self.send_subroutine(owner, index, payload, &to, players, server, now);
                Vec::new()
            }
            Action::Damage {
                target,
                damage,
                attack_type,
                concussion,
            } => {
                let Some(attacker) = self.attacker(owner, players) else {
                    return Vec::new();
                };
                let handler = DamageHandler::scp096(attacker, damage, attack_type);
                let (outcome, _) =
                    self.deal_damage(target, handler, Some(owner), players, world, server, now);
                if outcome == Outcome::Nothing {
                    return Vec::new();
                }
                if let Some(s) = self.scp096.get_mut(&owner) {
                    s.record_hit(if outcome == Outcome::Death {
                        scp096::hit_result::LETHAL
                    } else {
                        scp096::hit_result::HUMAN
                    });
                }
                // `OnPlayerHit` fires after a successful `DealDamage` even when the
                // victim died, so the concussion applies to the new spectator too.
                if concussion > 0.0 {
                    self.effects.enable(
                        target,
                        Effect::Concussed,
                        concussion,
                        self.simulation_now,
                        players,
                        world,
                    );
                }
                if outcome == Outcome::Death {
                    vec![format!(
                        "connection {target} was killed by SCP-096 (connection {owner})"
                    )]
                } else {
                    Vec::new()
                }
            }
            Action::DamageDestructible {
                net_id,
                damage,
                is_window,
            } => {
                if is_window {
                    if !self.windows.apply_damage(
                        net_id,
                        damage,
                        true,
                        &self.schema,
                        world,
                        self.physics.as_mut(),
                    ) {
                        return Vec::new();
                    }
                    if let Some(s) = self.scp096.get_mut(&owner) {
                        s.record_hit(scp096::hit_result::WINDOW);
                    }
                } else {
                    // CheckDoorHit updates the cumulative handler, not ProcessHits' return byte.
                    self.pending_door_ops
                        .push(crate::doors::DoorOp::DamageByNetId {
                            net_id,
                            damage,
                            damage_type: crate::doors::damage_type::SCP096,
                        });
                }
                Vec::new()
            }
            Action::PryGate { gate } => {
                let key = (gate.net_id, usize::from(gate.component));
                // The door's own acceptance is checked against this frame's snapshot, and the
                // snapshot is consumed so two 096s cannot pry one door on the same frame.
                // With a live registry the synchronous `try_pry_gate` below is the
                // atomic gate (its cooldown rejects diabolic second attempts), so
                // the snapshot only consumes without gating.
                let live = doors.is_some();
                match self.pry_gates.get_mut(&key) {
                    Some(cached) => {
                        if !live && !cached.can_pry {
                            return Vec::new();
                        }
                        cached.can_pry = false;
                    }
                    None if !live => return Vec::new(),
                    None => {}
                }
                // `PryableDoor.TryPryGate` runs synchronously inside the vanilla
                // `ServerProcessCmd`: with the live registry at hand, 096 confirms
                // only when the door accepts right now (its RpcPryGate goes out
                // inside the call, ahead of the pry and state RPCs). Without it
                // (tests) the deferred door op keeps the previous behavior.
                let player_role = self
                    .roles
                    .get(&owner)
                    .map_or(crate::roles::role::NONE, |r| r.role);
                if let Some(doors) = doors {
                    let target_before = doors.target_state(world, key);
                    if !doors.try_pry_gate(world, server, key, now, player_role) {
                        return Vec::new();
                    }
                    let opened = doors.target_state(world, key);
                    if target_before != opened {
                        self.pending_world_events.push(
                            crate::session::admin::PendingWorldEvent::DoorInteracted {
                                conn: owner,
                                door_net_id: key.0,
                                collider_id: -1,
                                opened,
                            },
                        );
                    }
                } else {
                    self.pending_door_ops.push(crate::doors::DoorOp::PryGate {
                        door: key,
                        role: player_role,
                        conn: Some(owner),
                    });
                    // Deferred path: a prevented role must not confirm into
                    // PryingGate either (the flush will refuse the door op).
                    if self
                        .pry_gates
                        .get(&key)
                        .is_some_and(|g| g.prevented_roles.contains(&player_role))
                    {
                        return Vec::new();
                    }
                }
                let Some(p) = self.scp096_params.clone() else {
                    return Vec::new();
                };
                let mut follow_up = Vec::new();
                if let Some(s) = self.scp096.get_mut(&owner) {
                    s.confirm_pry_gate(&p, gate, now, &mut follow_up);
                }
                let mut logs = vec![format!("connection {owner} pried gate {}", gate.net_id)];
                for a in follow_up {
                    logs.extend(
                        self.run_scp096_action(owner, a, players, world, server, now, None),
                    );
                }
                logs
            }
            Action::FinishSlap | Action::Hitmarker => {
                let (Some(s), Some(p)) = (self.scp096.get(&owner), self.scp096_params.as_ref())
                else {
                    return Vec::new();
                };
                let slap = matches!(action, Action::FinishSlap);
                let result = s.hit_result();
                if !slap && result == scp096::hit_result::NONE {
                    return Vec::new();
                }
                // Charge sends the marker before audio, pry sends it afterwards.
                if s.is_charging() {
                    self.send_scp_hitmarker(owner, players, server, now);
                }
                // Scp096AudioPlayer.ServerPlayAttack precedes the slap animation RPC.
                self.send_subroutine(
                    owner,
                    p.audio,
                    vec![result],
                    &crate::scp173::Recipients::All,
                    players,
                    server,
                    now,
                );
                if slap {
                    let rpc = s.attack_rpc(p);
                    return self.run_scp096_action(owner, rpc, players, world, server, now, doors);
                }
                if !s.is_charging() {
                    self.send_scp_hitmarker(owner, players, server, now);
                }
                Vec::new()
            }
            Action::BlockShield(blocked) => {
                if blocked {
                    self.scp096_shield_blocked.insert(owner);
                } else {
                    self.scp096_shield_blocked.remove(&owner);
                }
                Vec::new()
            }
        }
    }

    /// `Scp096TargetsTracker.AddTargetOnDamage`: an attacker becomes a target.
    pub(crate) fn on_scp096_damaged(
        &mut self,
        victim: ConnectionId,
        attacker: Option<ConnectionId>,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        // Vanilla adds even a self-attacker (own grenade) as a target until the
        // next target sweep removes the non-enemy.
        let Some(attacker) = attacker else {
            return;
        };
        let Some(p) = self.scp096_params.clone() else {
            return;
        };
        let Some(mut s) = self.scp096.remove(&victim) else {
            return;
        };
        let mut out = Vec::new();
        s.on_damaged_by(&p, &self.scp096_context(now), attacker, &mut out);
        self.scp096.insert(victim, s);
        for a in out {
            self.run_scp096_action(victim, a, players, world, server, now, None);
        }
    }
}

/// The slap command's claims: the owner's claimed position (world) and each
/// backtracked victim's claimed position by player id. `None` on malformed input
/// (the core command parse reports the error).
fn attack_claims(
    payload: &[u8],
    waypoints: &crate::waypoints::Waypoints,
) -> Option<(Vec3, Vec<(i32, Vec3)>)> {
    let mut r = mirror_proto::NetworkReader::new(payload);
    let owner = RelativePosition::read(&mut r).ok()?;
    crate::geometry::read_claim_rotation(&mut r).ok()?;
    let mut claims = Vec::new();
    while r.remaining() > 0 {
        let id = crate::fpc::read_player_id(&mut r).ok()?;
        let rel = RelativePosition::read(&mut r).ok()?;
        claims.push((id, waypoints.world(&rel)));
    }
    Some((waypoints.world(&owner), claims))
}

/// The attack's detection sphere from the command's claimed position and camera rotation.
fn attack_sphere(
    payload: &[u8],
    waypoints: &crate::waypoints::Waypoints,
    me: &Me,
    p: &scp096::Scp096Params,
) -> Option<(Vec3, f32)> {
    let mut r = mirror_proto::NetworkReader::new(payload);
    let position = RelativePosition::read(&mut r).ok()?;
    let rotation = crate::geometry::read_claim_rotation(&mut r).ok()?;
    let forward = normalized(rotate(rotation, [0.0, 0.0, 1.0]));
    let claimed = waypoints.world(&position);
    let owner_position = me.recent.closest_point(claimed);
    let camera = add(
        owner_position,
        [0.0, me.camera.position[1] - me.position[1], 0.0],
    );
    Some((
        add(camera, scale(forward, p.sphere_offset)),
        p.sphere_radius,
    ))
}
