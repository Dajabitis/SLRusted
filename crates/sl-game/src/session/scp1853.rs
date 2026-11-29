//! `Session` integration for `Scp1853` and `Poisoned`: activation from `ItemType::SCP1853`, the
//! `Scp207` <-> `Scp1853` `Poisoned` conflict, the danger stacks and their `IsInView` checks,
//! the `Poisoned` tick curve with `TargetRpcReceivePulse`, and the RemoteAdmin `danger` report.

use sl_net::world::HOST_CONNECTION;
use sl_net::{ConnectionId, MirrorServer, world::World};

use super::{LineOfSightBatch, Session};
use crate::damage::{DamageHandler, Kind, translation};
use crate::effects::Effect;
use crate::geometry::{Camera, Vec3, angle_2d, dot, length, move_towards, normalized, sub};
use crate::inventory::item;
use crate::players::Players;
use crate::roles::{is_enemy, is_fpc, is_human, role};
use crate::scp1853::{self, PlayerDanger};
use crate::zones::zone;
use sl_physics::query_batch::{IndexedQuery, Query, QueryOwner, QueryResult, QueryView};

/// `VisionInformation.TargetOnTheSameFloor`'s threshold.
const SAME_FLOOR: f32 = 50.0;
/// `VisionInformation.IsInView`'s vision trigger distance, in and outside the Surface.
const INTERIOR_VISION: f32 = 30.0;
const SURFACE_VISION: f32 = 60.0;

/// One player as `VisionInformation.IsInView` sees them.
struct VisionTarget {
    conn: ConnectionId,
    role: i8,
    team: i32,
    position: Vec3,
    radius: f32,
    on_surface: bool,
}

/// `VisionInformation.IsInView(originHub, fpcRole)`: the target's capsule, the origin's camera,
/// `GetVisionInformation` and the line of sight on the vision mask. Darkness is not simulated;
/// `fog_hidden` carries `Scp244Utils.CheckVisibility` from the caller.
#[allow(clippy::too_many_arguments)]
fn is_in_view(
    camera: &Camera,
    x_screen_edge: f32,
    target: Vec3,
    radius: f32,
    on_surface: bool,
    physics: Option<&sl_physics::PhysicsWorld>,
    vision_mask: u32,
    fog_hidden: bool,
) -> bool {
    if fog_hidden {
        return false;
    }
    if (camera.position[1] - target[1]).abs() >= SAME_FLOOR {
        return false;
    }
    let direction = sub(target, camera.position);
    let distance = length(direction);
    let trigger = if on_surface {
        SURFACE_VISION
    } else {
        INTERIOR_VISION
    };
    if distance > trigger {
        return false;
    }
    let in_view = if distance < radius {
        // Inside the capsule's own radius only the hub's forward direction matters.
        dot(
            camera.body_forward(),
            normalized(sub(target, camera.position)),
        ) > 0.0
    } else {
        // `TargetInCustomViewDirection`.
        let mut local = camera.inverse_transform_point(target);
        local[0] = move_towards(local[0], 0.0, radius);
        local[1] = move_towards(local[1], 0.0, radius);
        angle_2d([0.0, 1.0], [local[0], local[2]]) < x_screen_edge
            && angle_2d([0.0, 1.0], [local[1], local[2]]) < crate::scp173::Y_SCREEN_EDGE
    };
    if !in_view {
        return false;
    }
    match physics {
        // `TargetVisibilityUnobstructed`.
        Some(physics) => !physics.linecast(camera.position, target, vision_mask),
        None => true,
    }
}

impl Session {
    /// `Scp1853Item.OnEffectsActivated`: `EnableEffect<Scp1853>()` is `ServerSetState(1, 0)`;
    /// `Scp1853.Enabled` starts the danger trackers over.
    pub(crate) fn on_scp1853_used(
        &mut self,
        conn: ConnectionId,
        now: f64,
        players: &Players,
        world: &mut World,
    ) {
        let was_off = self.effects.intensity(conn, Effect::Scp1853) == 0;
        self.effects
            .set_state(conn, Effect::Scp1853, 1, 0.0, now, players, world);
        if !was_off {
            return;
        }
        self.scp1853.enable(conn);
        // `IConflictableEffect.Init`: an enabled cola poisons instead of staying clean.
        if self.effects.intensity(conn, Effect::Scp207) > 0
            || self.effects.intensity(conn, Effect::AntiScp207) > 0
        {
            self.on_scp1853_cola_conflict(conn, now, players, world);
        }
    }

    /// `Scp1853.CheckConflicts` / `CokeBase.CheckConflicts`: a cola and the performance
    /// enhancer together force `Poisoned` to intensity 1 unless it is already on.
    pub(crate) fn on_scp1853_cola_conflict(
        &mut self,
        conn: ConnectionId,
        now: f64,
        players: &Players,
        world: &mut World,
    ) {
        if self.effects.intensity(conn, Effect::Poisoned) > 0 {
            return;
        }
        self.effects
            .change_state(conn, Effect::Poisoned, 1, now, players, world);
    }

    /// `PlayerDamagedDanger.UpdateState`: health damage in steps of 10 adds expiring stacks,
    /// except the damage SCP-049 deals and the pocket dimension's decay.
    pub(crate) fn on_scp1853_damaged(
        &mut self,
        victim: ConnectionId,
        _attacker: Option<ConnectionId>,
        handler: &DamageHandler,
        health_dealt: f32,
        now: f64,
    ) {
        if self.effects.intensity(victim, Effect::Scp1853) == 0 {
            return;
        }
        // `damageHandler is Scp049DamageHandler`.
        if matches!(handler.kind, Kind::Scp049 { .. }) {
            return;
        }
        if let Kind::Universal { translation, .. } = &handler.kind
            && *translation == translation::POCKET_DECAY
        {
            return;
        }
        if handler.attacker.is_some() && handler.attacker_role() == Some(role::SCP_106) {
            return;
        }
        self.scp1853
            .get_mut(victim)
            .damaged
            .on_damaged(health_dealt, now);
    }

    /// `Poisoned.OnTick`: 2 health that doubles every tick until it is clamped to `[2, 20]`,
    /// then `ServerSendPulse<Poisoned>` to the owner and its spectators.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn on_poisoned_tick(
        &mut self,
        conn: ConnectionId,
        tick_count: u32,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        // `damagePerTick *= 2` happens after the hit and is clamped, so the first hits are
        // 2, 4, 8, 16 and 20 from there on.
        let damage = (2.0 * 2f32.powi(tick_count.min(5) as i32)).clamp(2.0, 20.0);
        let handler = DamageHandler::universal(damage, translation::POISONED);
        self.deal_damage(conn, handler, None, players, world, server, now);
        let spectators = players.get(conn).map_or_else(Vec::new, |player| {
            self.spectating.observers_of(player.net_id)
        });
        crate::effects::Effects::send_pulse(
            conn,
            &spectators,
            Effect::Poisoned,
            players,
            world,
            server,
            now,
        );
    }

    /// Every player with a first person role, as `VisionInformation.IsInView` needs them.
    fn vision_targets(&self) -> Vec<VisionTarget> {
        let mut out = Vec::new();
        for &conn in &self.order {
            if conn == HOST_CONNECTION {
                continue;
            }
            let Some(state) = self.roles.get(&conn).filter(|r| r.is_alive()) else {
                continue;
            };
            if !is_fpc(state.role) {
                continue;
            }
            let Some(stats) = self.spawnpoints.stats(state.role as i32) else {
                continue;
            };
            out.push(VisionTarget {
                conn,
                role: state.role,
                team: self.spawnpoints.team(state.role as i32).unwrap_or(6),
                position: state.position,
                radius: stats.radius,
                on_surface: self.rooms.zone_at(state.position, self.physics.as_ref())
                    == zone::SURFACE,
            });
        }
        out
    }

    /// `ArmedEnemyDanger.IsArmed`: whether the inventory holds a firearm or the jailbird.
    fn is_armed(&self, conn: ConnectionId) -> bool {
        let Some(inv) = &self.inventories else {
            return false;
        };
        inv.items(conn).iter().any(|&(_, item_type)| {
            item_type == item::JAILBIRD || inv.firearms.is_firearm(item_type)
        })
    }

    /// `Scp1853.Update` on the server for every player with the effect on, once per tick.
    pub(crate) fn update_scp1853(
        &mut self,
        players: &Players,
        world: &mut World,
        now: f64,
        _dt: f32,
        mut los: Option<&mut dyn LineOfSightBatch>,
    ) {
        let enabled = self.effects.owners(Effect::Scp1853, now);
        self.scp1853.retain_enabled(&enabled);
        if enabled.is_empty() {
            return;
        }
        // `WarheadDanger`: in progress and not detonated yet.
        let warhead = self
            .warhead
            .as_ref()
            .is_some_and(|warhead| warhead.in_progress() && !warhead.detonated());
        let vision_mask = self
            .physics
            .as_ref()
            .map_or(0, |physics| physics.layers().mask(&["Door", "Default"]));
        let targets = self.vision_targets();
        let mut updates = Vec::with_capacity(enabled.len());
        for &conn in &enabled {
            let Some(state) = self.roles.get(&conn).filter(|r| r.is_alive()) else {
                continue;
            };
            let camera = self.camera(conn, state);
            let x_screen_edge = self
                .x_screen_edges
                .get(&conn)
                .copied()
                .unwrap_or(crate::scp173::DEFAULT_X_SCREEN_EDGE);
            let team = self.spawnpoints.team(state.role as i32).unwrap_or(6);
            let mut scp_encounters = Vec::new();
            let mut zombies = Vec::new();
            let mut armed = Vec::new();
            // Keep the original order and all inexpensive vision/fog gates on the owner thread.
            let candidates: Vec<&VisionTarget> = targets
                .iter()
                .filter(|target| {
                    target.conn != conn
                        && is_in_view(
                            &camera,
                            x_screen_edge,
                            target.position,
                            target.radius,
                            target.on_surface,
                            None,
                            vision_mask,
                            self.searches
                                .fog_blocks_sight(camera.position, target.position, world),
                        )
                })
                .collect();
            // Limit each submitted batch independently of the number of connected players.
            for chunk in candidates.chunks(128) {
                let direct = || {
                    chunk
                        .iter()
                        .map(|target| {
                            self.physics.as_ref().is_none_or(|physics| {
                                !physics.linecast(camera.position, target.position, vision_mask)
                            })
                        })
                        .collect::<Vec<_>>()
                };
                let visible = if let (Some(physics), Some(executor), Some(actor)) =
                    (self.physics.as_ref(), los.as_deref_mut(), players.get(conn))
                {
                    let snapshots: Option<Vec<_>> = chunk
                        .iter()
                        .map(|target| players.get(target.conn).map(|player| (target.conn, player)))
                        .collect();
                    if let Some(snapshots) = snapshots {
                        let queries: Vec<_> = chunk
                            .iter()
                            .zip(&snapshots)
                            .map(|(target, (_, player))| IndexedQuery {
                                owner: QueryOwner::new(player.net_id, player.player_id as u32),
                                query: Query::Line {
                                    from: camera.position,
                                    to: target.position,
                                    filter: vision_mask.into(),
                                },
                            })
                            .collect();
                        executor
                            .run(QueryView::new(physics), &queries)
                            .ok()
                            .and_then(|batch| {
                                batch
                                    .commit_indexed(
                                        physics,
                                        |owner| {
                                            players
                                                .get(conn)
                                                .is_some_and(|current| current == actor)
                                                && snapshots.iter().any(|(target, snapshot)| {
                                                    owner
                                                        == QueryOwner::new(
                                                            snapshot.net_id,
                                                            snapshot.player_id as u32,
                                                        )
                                                        && players.get(*target).is_some_and(
                                                            |current| current == *snapshot,
                                                        )
                                                })
                                        },
                                        |results| results,
                                    )
                                    .ok()
                            })
                            .and_then(|results| {
                                if results.len() != queries.len() {
                                    return None;
                                }
                                results
                                    .into_iter()
                                    .zip(&queries)
                                    .map(|(result, query)| {
                                        if result.owner != query.owner {
                                            return None;
                                        }
                                        match result.result {
                                            QueryResult::Flag(blocked) => Some(!blocked),
                                            _ => None,
                                        }
                                    })
                                    .collect::<Option<Vec<_>>>()
                            })
                            .unwrap_or_else(direct)
                    } else {
                        direct()
                    }
                } else {
                    direct()
                };
                for (target, visible) in chunk.iter().zip(visible) {
                    if !visible {
                        continue;
                    }
                    if target.role == role::SCP_049_2 {
                        zombies.push(target.conn);
                    } else if target.team == 0 {
                        // `Team.SCPs` without the zombies.
                        scp_encounters.push(target.conn);
                    } else if is_human(target.role)
                        && is_enemy(team, target.team)
                        && self.is_armed(target.conn)
                    {
                        armed.push(target.conn);
                    }
                }
            }
            // `CorrodingDanger` watches `Corroding` and `PocketCorroding`; only the pocket
            // dimension's effect is ported.
            let corroding = self.effects.active(conn, Effect::PocketCorroding, now);
            // `CardiacArrestDanger` follows the effect; `RageTargetDanger` follows any living
            // SCP-096's `Scp096TargetsTracker`.
            let cardiac_arrest = self.effects.active(conn, Effect::CardiacArrest, now);
            let rage_target = self.scp096.values().any(|scp| scp.targets.contains(&conn));
            updates.push((
                conn,
                warhead,
                corroding,
                cardiac_arrest,
                rage_target,
                scp_encounters,
                zombies,
                armed,
            ));
        }
        let mut intensities = Vec::with_capacity(updates.len());
        for (
            conn,
            warhead,
            corroding,
            cardiac_arrest,
            rage_target,
            scp_encounters,
            zombies,
            armed,
        ) in updates
        {
            let state: &mut PlayerDanger = self.scp1853.get_mut(conn);
            state.warhead.update(warhead, now);
            state.cardiac_arrest.update(cardiac_arrest, now);
            state.rage_target.update(rage_target, now);
            state.corroding.update(corroding, now);
            state.damaged.prune(now);
            state.scp_encounter.update(&scp_encounters, now);
            state.zombie_encounter.update(&zombies, now);
            state.armed_enemy.update(&armed, now);
            intensities.push((conn, state.intensity(now)));
        }
        for (conn, intensity) in intensities {
            if intensity > 0 && self.effects.intensity(conn, Effect::Scp1853) != intensity {
                self.effects
                    .set_state(conn, Effect::Scp1853, intensity, 0.0, now, players, world);
            }
        }
    }

    /// RemoteAdmin `danger` command report (`None` when `Scp1853` is not active on `target`).
    pub fn danger_info(
        &self,
        target: ConnectionId,
        display_name: &str,
        now: f64,
    ) -> Option<String> {
        let intensity = self.effects.intensity(target, Effect::Scp1853);
        if intensity == 0 {
            return None;
        }
        let mut text = format!(
            "{display_name} has <color=#65dbeb>{}</color> danger stacks. \
             <color=#80eb65>x{}</color> stat boost.",
            scp1853::current_danger(intensity),
            scp1853::stat_multiplier(intensity),
        );
        if let Some(state) = self.scp1853.get(target) {
            for (kind, value, remaining) in state.active(now) {
                text.push_str(&format!(
                    "\n- <color=#f59e42>{}:</color> {value} danger stacks \
                     <color=#65aeeb>({remaining}s left)</color>",
                    kind.name()
                ));
            }
        }
        Some(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sl_physics::math::Affine;
    use sl_physics::query_batch::{QueryBatch, SequentialExecutor};
    use sl_physics::{Layers, PhysicsWorld, Shape};

    #[test]
    fn visibility_gates_and_batched_linecasts_match_direct_checks() {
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
        let camera = Camera {
            position: [0.0, 0.0, 0.0],
            yaw: 0.0,
            pitch: 0.0,
        };
        let cases = [
            ([0.0, 0.0, 6.0], false),
            ([3.0, 0.0, 6.0], false),
            ([0.0, 0.0, -6.0], false),
            ([0.0, 50.0, 6.0], false),
            ([0.0, 0.0, 6.0], true),
        ];
        assert!(physics.linecast(camera.position, cases[0].0, 1u32));
        assert!(!physics.linecast(camera.position, cases[1].0, 1u32));
        let queries: Vec<_> = cases
            .iter()
            .enumerate()
            .map(|(index, (target, _))| IndexedQuery {
                owner: QueryOwner::new(index as u32, 1),
                query: Query::Line {
                    from: camera.position,
                    to: *target,
                    filter: 1u32.into(),
                },
            })
            .collect();
        let results = QueryBatch::new(QueryView::new(&physics), &SequentialExecutor)
            .run_indexed(&queries)
            .unwrap()
            .commit_indexed(&physics, |_| true, |results| results)
            .unwrap();
        for ((target, fog), result) in cases.into_iter().zip(results) {
            let direct = is_in_view(&camera, 60.0, target, 0.3, false, Some(&physics), 1, fog);
            let gate = is_in_view(&camera, 60.0, target, 0.3, false, None, 1, fog);
            let QueryResult::Flag(blocked) = result.result else {
                panic!("expected line result")
            };
            assert_eq!(direct, gate && !blocked);
        }
    }
}
