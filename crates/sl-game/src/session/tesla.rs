//! Session bridge for Tesla gate hazards and their client RPCs.

use mirror_proto::{RemoteCall, function_hash};
use rand::Rng;
use sl_net::world::World;
use sl_net::{ConnectionId, MirrorServer, server::RELIABLE};
use sl_proto::ObjectTemplate;

use super::{Log, Session};
use crate::damage::{DamageHandler, Outcome};
use crate::players::Players;
use crate::roles::role;

const TESLA_TRANSLATION: u8 = 13; // DeathTranslations.Tesla, verified from local game source.
const RPC_DO_IDLE: &str = "System.Void TeslaGate::RpcDoIdle()";
const RPC_DONE_IDLING: &str = "System.Void TeslaGate::RpcDoneIdling()";
const RPC_PLAY_ANIMATION: &str = "System.Void TeslaGate::RpcPlayAnimation()";
const RPC_INSTANT_BURST: &str = "System.Void TeslaGate::RpcInstantBurst()";

impl Session {
    pub fn add_tesla(
        &mut self,
        id: u32,
        template: &ObjectTemplate,
        position: [f32; 3],
        _rotation: [f32; 4],
    ) -> Result<(), String> {
        self.teslas.add_from_template(id, template, position)
    }

    /// Updates all gates in insertion order and applies the single native Tesla hit per gate.
    pub fn update_tesla(
        &mut self,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
        fixed_delta: f32,
    ) -> Vec<Log> {
        let mut active = Vec::with_capacity(self.order.len());
        for &conn in &self.order {
            let Some(state) = self.roles.get(&conn) else {
                continue;
            };
            active.push(crate::tesla::Player {
                connection: conn,
                role: state.role,
                position: state.position,
                alive: state.is_alive()
                    && (players.get(conn).is_some() || conn == sl_net::world::HOST_CONNECTION),
                scp106_submerged: false,
                scp079_camera_position: None,
                scp106_stalking: false,
            });
        }
        self.teslas.set_player_role_state(&mut active);
        let events = self.teslas.update(&active, fixed_delta);
        for id in self.teslas.gate_ids().collect::<Vec<_>>() {
            self.teslas.sync_inactive_time(id, &self.schema, world);
        }
        let mut logs = Vec::new();
        for event in events {
            match event {
                crate::tesla::Event::IdleStarted { gate } => {
                    self.tesla_rpc(gate, RPC_DO_IDLE, world, server, now)
                }
                crate::tesla::Event::IdleStopped { gate } => {
                    self.tesla_rpc(gate, RPC_DONE_IDLING, world, server, now)
                }
                crate::tesla::Event::Triggered { gate, .. } => {
                    self.tesla_rpc(gate, RPC_PLAY_ANIMATION, world, server, now);
                    // `TeslaGate.TantrumsToBeDestroyed`: the burst destroys nearby tantrums.
                    let pos = self
                        .teslas
                        .gate_positions()
                        .find(|(id, _)| *id == gate)
                        .map(|(_, p)| p);
                    if let Some(pos) = pos {
                        let range = self.teslas.idle_radius(gate).unwrap_or(4.0);
                        let ids = self.tantrums_in_tesla_range(pos, range);
                        for net_id in ids {
                            self.destroy_tantrum_by_id(net_id, players, world, server, now);
                        }
                    }
                }
                crate::tesla::Event::InstantBurst { gate } => {
                    self.tesla_rpc(gate, RPC_INSTANT_BURST, world, server, now)
                }
                crate::tesla::Event::Shocked { player, .. } => {
                    let damage = rand::thread_rng().gen_range(200..300);
                    let handler = DamageHandler::universal(damage as f32, TESLA_TRANSLATION);
                    if self
                        .deal_damage(player, handler, None, players, world, server, now)
                        .0
                        == Outcome::Death
                    {
                        logs.push(format!("Player {player} killed by Tesla"));
                    }
                }
                crate::tesla::Event::BurstComplete { .. } => {}
            }
        }
        logs
    }

    pub fn set_tesla_079_camera(&mut self, conn: ConnectionId, position: Option<[f32; 3]>) {
        self.teslas.special_role_state(conn, false, false, position);
    }

    pub fn set_tesla_106_state(&mut self, conn: ConnectionId, submerged: bool, stalking: bool) {
        self.teslas
            .special_role_state(conn, submerged, stalking, None);
    }

    /// Validated counterpart of `TeslaGateController.ServerReceiveMessage`.
    pub fn on_tesla_hit_message(
        &mut self,
        conn: ConnectionId,
        gate: u32,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let Some(state) = self.roles.get(&conn) else {
            return false;
        };
        if !self.teslas.validate_hit_message(gate, state.position) {
            return false;
        }
        let damage = rand::thread_rng().gen_range(200..300);
        let handler = DamageHandler::universal(damage as f32, TESLA_TRANSLATION);
        self.deal_damage(conn, handler, None, players, world, server, now);
        true
    }

    /// `Scp2176Projectile.ServerOverloadTesla`: the gate state plus the RPCs it implies.
    pub(crate) fn overload_tesla_2176(
        &mut self,
        gate: u32,
        lockdown_duration: f32,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let events = self
            .teslas
            .overload_2176(gate, lockdown_duration, &self.schema, world);
        for event in events {
            match event {
                crate::tesla::Event::InstantBurst { gate } => {
                    self.tesla_rpc(gate, RPC_INSTANT_BURST, world, server, now)
                }
                crate::tesla::Event::IdleStopped { gate } => {
                    self.tesla_rpc(gate, RPC_DONE_IDLING, world, server, now)
                }
                _ => {}
            }
        }
    }

    /// SCP-079's public interaction hook for forcing its gate burst.
    pub fn scp079_burst_tesla(
        &mut self,
        conn: ConnectionId,
        gate: u32,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        if self
            .roles
            .get(&conn)
            .is_none_or(|p| p.role != role::SCP_079)
        {
            return false;
        }
        if self.teslas.scp079_burst(gate).is_none() {
            return false;
        }
        self.tesla_rpc(gate, RPC_INSTANT_BURST, world, server, now);
        true
    }

    fn tesla_rpc(
        &self,
        id: u32,
        signature: &str,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let Some((component, _)) = self.teslas.network_indices(id) else {
            return;
        };
        world.send_rpc(
            server,
            RemoteCall {
                net_id: id,
                component_index: component,
                function_hash: function_hash(signature),
                payload: Vec::new(),
            },
            true,
            RELIABLE,
            now,
        );
    }
}
