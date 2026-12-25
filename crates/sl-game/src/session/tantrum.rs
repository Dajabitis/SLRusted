//! `Session` integration for SCP-173's tantrum: the `TantrumEnvironmentalHazard` object, its
//! `Stained` area effect and the explosion / tesla destruction.

use sl_net::world::World;
use sl_net::{ConnectionId, MirrorServer};

use super::{Log, Session};
use crate::effects::Effect;
use crate::geometry::{Vec3, add, sqr_distance};
use crate::objects::instantiate;
use crate::players::Players;

/// `TantrumEnvironmentalHazard`'s prefab values. The source is `_correctPosition` (the
/// GroundDecal at -1.15 from the root) + `SourceOffset` (0.85): -0.3 from SynchronizedPosition.
pub(crate) const MAX_DISTANCE: f32 = 2.0;
pub(crate) const MAX_HEIGHT_DISTANCE: f32 = 0.55;
pub(crate) const SOURCE_OFFSET: Vec3 = [0.0, -0.3, 0.0];
const HAZARD_DURATION: f32 = 180.0;
/// `TantrumEnvironmentalHazard._explodeDistance` / `ExplosionHeight` / `DelayedDestroy`.
const EXPLODE_DISTANCE: f32 = 5.25;
const EXPLOSION_HEIGHT: f32 = 5.0;
const DELAYED_DESTROY: f64 = 6.0;

/// A spawned tantrum (`Hazards.TantrumEnvironmentalHazard`).
#[derive(Clone, Debug)]
pub(crate) struct Tantrum {
    pub net_id: u32,
    /// `SynchronizedPosition` (the ground point + 1.25).
    pub position: Vec3,
    /// `Elapsed` (grows by `DecaySpeed * dt`).
    pub elapsed: f32,
    /// `IsActive` / `_destroyed`.
    pub active: bool,
    /// The players inside (`AffectedPlayers`).
    pub affected: Vec<ConnectionId>,
    /// `PlaySizzle` and the delayed destroy time once destroyed.
    pub destroy_at: Option<f64>,
    pub play_sizzle: bool,
    /// `TemporaryHazard.SourceOffset` relative to the spawned root. SCP-173's prefab uses
    /// the base offset; the brown candy shifts it 1.5 m behind the player.
    pub source_offset: Vec3,
}

impl Session {
    /// The TantrumObj prefab, when the templates have it.
    pub fn set_tantrum_template(&mut self, template: sl_proto::ObjectTemplate) {
        self.tantrum_template = Some(template);
    }

    /// The spawned tantrums' net ids (for tests and the console).
    pub fn tantrum_ids(&self) -> Vec<u32> {
        self.tantrums.iter().map(|t| t.net_id).collect()
    }

    /// Whether a tantrum is still active.
    pub fn tantrum_active(&self, net_id: u32) -> Option<bool> {
        self.tantrums
            .iter()
            .find(|t| t.net_id == net_id)
            .map(|t| t.active)
    }

    /// An explosion at `pos` destroys nearby tantrums (the grenade path calls this).
    pub fn test_explode_tantrum(&mut self, pos: Vec3) {
        // The players/world/server are not needed for the destruction bookkeeping here; the
        // real path goes through explode_blast. This helper is for the integration tests.
        for tantrum in &mut self.tantrums {
            if !tantrum.active {
                continue;
            }
            if (pos[1] - tantrum.position[1]).abs() > EXPLOSION_HEIGHT {
                continue;
            }
            let dx = pos[0] - tantrum.position[0];
            let dz = pos[2] - tantrum.position[2];
            if dx * dx + dz * dz > EXPLODE_DISTANCE * EXPLODE_DISTANCE {
                continue;
            }
            tantrum.play_sizzle = true;
            tantrum.active = false;
            tantrum.destroy_at = Some(self.last_update.unwrap_or(0.0) + DELAYED_DESTROY);
            tantrum.affected.clear();
        }
    }

    /// `Scp173TantrumAbility.ServerProcessCmd`: instantiate the hazard at the position.
    pub(crate) fn spawn_tantrum(
        &mut self,
        position: Vec3,
        rotation: Option<[f32; 4]>,
        source_offset: Vec3,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let Some(template) = self.tantrum_template.clone() else {
            return;
        };
        let mut object = instantiate(&template);
        object.position = position;
        if let Some(rotation) = rotation {
            object.rotation = rotation;
        }
        // SynchronizedPosition is the first SyncVar (a RelativePosition).
        let relative = self.waypoints.relative(position);
        let mut w = mirror_proto::NetworkWriter::new();
        relative.write(&mut w);
        if let Some(component) = object.components.first_mut() {
            component.state_mut().sync_vars.set(0, w.into_bytes());
        }
        let net_id = world.spawn(server, object, None, now);
        self.tantrums.push(Tantrum {
            net_id,
            position,
            elapsed: 0.0,
            active: true,
            affected: Vec::new(),
            destroy_at: None,
            play_sizzle: false,
            source_offset,
        });
    }

    /// `TemporaryHazard.Update` + `EnvironmentalHazard.UpdateTargets`: the stain area and the
    /// duration. Called every ability tick.
    pub(crate) fn update_tantrums(
        &mut self,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
        dt: f32,
    ) -> Vec<Log> {
        let mut logs = Vec::new();
        let mut destroyed = Vec::new();
        // The positions and the inside lists are computed first (the effects borrow self).
        let sources: Vec<(usize, Vec3)> = self
            .tantrums
            .iter()
            .enumerate()
            .filter(|(_, t)| t.active && t.destroy_at.is_none())
            .map(|(i, t)| (i, add(t.position, t.source_offset)))
            .collect();
        let mut inside_by_tantrum: Vec<(usize, Vec<ConnectionId>)> = Vec::new();
        for (i, source) in sources {
            let mut inside: Vec<ConnectionId> = Vec::new();
            for &conn in &self.order {
                if conn == sl_net::world::HOST_CONNECTION {
                    continue;
                }
                let Some(state) = self.roles.get(&conn) else {
                    continue;
                };
                if !state.is_alive() || !self.fpc.contains_key(&conn) {
                    continue;
                }
                if (state.position[1] - source[1]).abs() > MAX_HEIGHT_DISTANCE {
                    continue;
                }
                let dx = state.position[0] - source[0];
                let dz = state.position[2] - source[2];
                if dx * dx + dz * dz > MAX_DISTANCE * MAX_DISTANCE {
                    continue;
                }
                inside.push(conn);
            }
            inside_by_tantrum.push((i, inside));
        }
        for (i, inside) in inside_by_tantrum {
            let tantrum = &mut self.tantrums[i];
            // OnEnter / OnStay: Stained intensity 1 (SCPs are not stained).
            for &conn in &inside {
                let is_scp = self
                    .roles
                    .get(&conn)
                    .is_some_and(|r| crate::roles::is_scp(r.role));
                if is_scp {
                    continue;
                }
                let was = tantrum.affected.contains(&conn);
                self.effects.enable(
                    conn,
                    Effect::Stained,
                    1.0,
                    self.simulation_now,
                    players,
                    world,
                );
                if !was {
                    tantrum.affected.push(conn);
                }
            }
            let leaving: Vec<ConnectionId> = tantrum
                .affected
                .iter()
                .copied()
                .filter(|c| !inside.contains(c))
                .collect();
            for conn in leaving {
                tantrum.affected.retain(|&c| c != conn);
                let is_scp = self
                    .roles
                    .get(&conn)
                    .is_some_and(|r| crate::roles::is_scp(r.role));
                if !is_scp {
                    // OnExit: Stained intensity 2.
                    self.effects.set_state(
                        conn,
                        Effect::Stained,
                        2,
                        1.0,
                        self.simulation_now,
                        players,
                        world,
                    );
                }
            }
        }
        for tantrum in &mut self.tantrums {
            if let Some(at) = tantrum.destroy_at {
                if now >= at {
                    destroyed.push(tantrum.net_id);
                }
                continue;
            }
            if !tantrum.active {
                continue;
            }
            // TemporaryHazard.Update: Elapsed grows by DecaySpeed (1 without SCP-244 fog).
            if tantrum.elapsed > HAZARD_DURATION {
                Self::destroy_tantrum(tantrum, players, world, server, now, &mut self.effects);
                continue;
            }
            tantrum.elapsed += dt;
        }
        for net_id in destroyed {
            self.tantrums.retain(|t| t.net_id != net_id);
            world.destroy(server, net_id, now);
            logs.push(format!("tantrum {net_id} faded"));
        }
        logs
    }

    /// `TantrumEnvironmentalHazard.ServerDestroy`: RpcDespawn and the 6 s delayed removal.
    fn destroy_tantrum(
        tantrum: &mut Tantrum,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
        effects: &mut crate::effects::Effects,
    ) {
        tantrum.active = false;
        tantrum.destroy_at = Some(now + DELAYED_DESTROY);
        // OnExit for everyone inside.
        for &conn in &tantrum.affected {
            effects.set_state(conn, Effect::Stained, 2, 1.0, now, players, world);
        }
        tantrum.affected.clear();
        // RpcDespawn(playSizzle) on the hazard's NetworkBehaviour.
        if world.get(tantrum.net_id).is_some() {
            let mut w = mirror_proto::NetworkWriter::new();
            w.write_bool(tantrum.play_sizzle);
            let call = mirror_proto::RemoteCall {
                net_id: tantrum.net_id,
                component_index: 0,
                function_hash: mirror_proto::function_hash(
                    "System.Void Hazards.TantrumEnvironmentalHazard::RpcDespawn(System.Boolean)",
                ),
                payload: w.into_bytes(),
            };
            world.send_rpc(server, call, true, sl_net::server::RELIABLE, now);
        }
    }

    /// `TantrumEnvironmentalHazard.CheckExplosion`: an explosion within 5.25 m horizontally
    /// and 5 m vertically destroys the tantrum (with the sizzle).
    pub(crate) fn tantrums_near_explosion(
        &mut self,
        pos: Vec3,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        for tantrum in &mut self.tantrums {
            if !tantrum.active {
                continue;
            }
            if (pos[1] - tantrum.position[1]).abs() > EXPLOSION_HEIGHT {
                continue;
            }
            let dx = pos[0] - tantrum.position[0];
            let dz = pos[2] - tantrum.position[2];
            if dx * dx + dz * dz > EXPLODE_DISTANCE * EXPLODE_DISTANCE {
                continue;
            }
            tantrum.play_sizzle = true;
            Self::destroy_tantrum(tantrum, players, world, server, now, &mut self.effects);
        }
    }

    /// The tantrums a tesla gate should destroy (`TeslaGate.TantrumsToBeDestroyed`).
    pub(crate) fn tantrums_in_tesla_range(&self, pos: Vec3, range: f32) -> Vec<u32> {
        self.tantrums
            .iter()
            .filter(|t| t.active && sqr_distance(t.position, pos) <= range * range)
            .map(|t| t.net_id)
            .collect()
    }

    /// Destroy a tantrum by net id (the tesla burst).
    pub(crate) fn destroy_tantrum_by_id(
        &mut self,
        net_id: u32,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        if let Some(tantrum) = self.tantrums.iter_mut().find(|t| t.net_id == net_id) {
            Self::destroy_tantrum(tantrum, players, world, server, now, &mut self.effects);
        }
    }
}
