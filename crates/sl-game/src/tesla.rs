//! The Tesla gates: `TeslaGate` and `TeslaGateController.FixedUpdate` (the idle and trigger
//! ranges, the windup and cooldown), and the `TeslaHitMsg` the shocked clients send back.

use std::path::Path;

use mirror_proto::{RemoteCall, function_hash};
use rand::Rng;
use serde::Deserialize;
use sl_net::server::RELIABLE;
use sl_net::world::World;
use sl_net::{ConnectionId, MirrorServer};
use sl_proto::ObjectTemplate;

use crate::damage::{self, DamageHandler};
use crate::players::Players;
use crate::session::Session;

/// `TeslaGate`.
pub const GATE: &str = "TeslaGate";
/// `TeslaGateController`.
pub const CONTROLLER: &str = "TeslaGateController";
/// The `TeslaHitMsg` game message.
pub const TESLA_HIT_MSG: &str = "TeslaHitMsg";

const RPC_DO_IDLE: &str = "System.Void TeslaGate::RpcDoIdle()";
const RPC_DONE_IDLING: &str = "System.Void TeslaGate::RpcDoneIdling()";
const RPC_PLAY_ANIMATION: &str = "System.Void TeslaGate::RpcPlayAnimation()";

/// `TeslaGateController.ServerReceiveMessage`: the shock only reaches this far.
const HIT_DISTANCE_FACTOR: f32 = 2.2;
/// `TeslaGateController.ServerReceiveMessage`: `Random.Range(200, 300)`.
const DAMAGE_RANGE: std::ops::Range<i32> = 200..300;

/// The `TeslaGate` parameters (the behaviour's settings in `identities.json`).
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub struct GateData {
    #[serde(rename = "sizeOfTrigger", default = "default_size_of_trigger")]
    pub size_of_trigger: f32,
    #[serde(rename = "distanceToIdle", default = "default_distance_to_idle")]
    pub distance_to_idle: f32,
    #[serde(rename = "windupTime", default)]
    pub windup_time: f32,
    #[serde(rename = "cooldownTime", default)]
    pub cooldown_time: f32,
}

fn default_size_of_trigger() -> f32 {
    5.1
}

fn default_distance_to_idle() -> f32 {
    6.55
}

impl Default for GateData {
    fn default() -> Self {
        Self {
            size_of_trigger: default_size_of_trigger(),
            distance_to_idle: default_distance_to_idle(),
            windup_time: 0.75,
            cooldown_time: 1.0,
        }
    }
}

/// The gates' data from `identities.json` (the first `TeslaGate` behaviour's settings).
#[derive(Clone, Debug, Default)]
pub struct TeslaData {
    pub gate: Option<GateData>,
}

impl TeslaData {
    /// From `data/world/identities.json`.
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let json: serde_json::Value =
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        for group in ["scene", "prefabs", "nested"] {
            let Some(entries) = json.get(group).and_then(|g| g.as_array()) else {
                continue;
            };
            for entry in entries {
                for b in entry
                    .get("behaviours")
                    .and_then(|b| b.as_array())
                    .map(Vec::as_slice)
                    .unwrap_or(&[])
                {
                    if b.get("script").and_then(|s| s.as_str()) == Some(GATE)
                        && let Some(gate) = b
                            .get("settings")
                            .and_then(|s| serde_json::from_value::<GateData>(s.clone()).ok())
                    {
                        return Ok(Self { gate: Some(gate) });
                    }
                }
            }
        }
        Ok(Self::default())
    }
}

/// A gate instance.
struct Gate {
    net_id: u32,
    /// The gate behaviour's component index.
    component: u8,
    position: [f32; 3],
    data: GateData,
    /// `TeslaGate.InProgress`.
    in_progress: bool,
    /// `TeslaGate.isIdling`.
    is_idling: bool,
    /// The windup and cooldown left while in progress.
    progress: f32,
}

/// The server state of every gate.
#[derive(Default)]
pub struct Teslas {
    gates: Vec<Gate>,
    do_idle: u16,
    done_idling: u16,
    play_animation: u16,
}

impl Teslas {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Self {
            gates: Vec::new(),
            do_idle: function_hash(RPC_DO_IDLE),
            done_idling: function_hash(RPC_DONE_IDLING),
            play_animation: function_hash(RPC_PLAY_ANIMATION),
        }
    }

    /// Registers a spawned map object that is a gate.
    pub fn add(
        &mut self,
        net_id: u32,
        t: &ObjectTemplate,
        world_position: [f32; 3],
        gate: GateData,
    ) {
        let Some(component) = t.behaviour_index(GATE) else {
            return;
        };
        self.gates.push(Gate {
            net_id,
            component: component as u8,
            position: world_position,
            data: gate,
            in_progress: false,
            is_idling: false,
            progress: 0.0,
        });
    }

    /// The gate a `TeslaHitMsg` targets.
    fn gate_for(&self, net_id: u32) -> Option<usize> {
        self.gates.iter().position(|g| g.net_id == net_id)
    }

    /// `TeslaGateController.FixedUpdate`: the idle loop and the trigger of every gate. The
    /// positions are of the living players.
    pub fn update(
        &mut self,
        world: &mut World,
        server: &mut MirrorServer,
        positions: impl IntoIterator<Item = [f32; 3]>,
        dt: f32,
        now: f64,
    ) {
        let positions: Vec<[f32; 3]> = positions.into_iter().collect();
        for gate in &mut self.gates {
            if gate.in_progress {
                // ServerSideWaitForAnimation: windup, then cooldown, then InProgress = false.
                gate.progress -= dt;
                if gate.progress <= 0.0 {
                    gate.in_progress = false;
                }
                continue;
            }
            // The idle and trigger ranges over the living players.
            let mut idling = false;
            let mut triggering = false;
            for p in &positions {
                let d = distance(gate.position, *p);
                idling |= d < gate.data.distance_to_idle;
                triggering |= d < gate.data.size_of_trigger;
            }
            if triggering {
                // ServerSideCode: InProgress = true and the animation RPC.
                gate.in_progress = true;
                gate.progress = gate.data.windup_time + gate.data.cooldown_time;
                let call = RemoteCall {
                    net_id: gate.net_id,
                    component_index: gate.component,
                    function_hash: self.play_animation,
                    payload: Vec::new(),
                };
                world.send_rpc(server, call, true, RELIABLE, now);
            }
            if idling != gate.is_idling {
                gate.is_idling = idling;
                let hash = if idling {
                    self.do_idle
                } else {
                    self.done_idling
                };
                let call = RemoteCall {
                    net_id: gate.net_id,
                    component_index: gate.component,
                    function_hash: hash,
                    payload: Vec::new(),
                };
                world.send_rpc(server, call, true, RELIABLE, now);
            }
        }
    }

    /// `TeslaGateController.ServerReceiveMessage`: the client reports being shocked. The
    /// distance is validated, then the damage of `Random.Range(200, 300)` is dealt. The CASSIE
    /// termination announcement is only played for SCP victims (not ported).
    #[allow(clippy::too_many_arguments)]
    pub fn on_hit(
        &mut self,
        conn: ConnectionId,
        payload: &[u8],
        session: &mut Session,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        // WriteNetworkBehaviour: the net id, then the component index.
        let Some((net_id, component)) = decode_hit(payload) else {
            return false;
        };
        let Some(index) = self.gate_for(net_id) else {
            // "Received non-existing tesla gate!".
            return true;
        };
        let gate = &self.gates[index];
        if gate.component != component {
            return false;
        }
        let Some(role) = session.role(conn) else {
            return true;
        };
        if !in_shock_range(gate.data, gate.position, role.position) {
            // "You are too far from a tesla gate!".
            return true;
        }
        let damage = rand::thread_rng().gen_range(DAMAGE_RANGE) as f32;
        let handler = DamageHandler::universal(damage::translation::TESLA, damage);
        let _ = session.deal_damage(conn, handler, None, players, world, server, now);
        true
    }

    /// `(net id, InProgress, isIdling)` of every gate, for tests and logs.
    pub fn states(&self) -> Vec<(u32, bool, bool)> {
        self.gates
            .iter()
            .map(|g| (g.net_id, g.in_progress, g.is_idling))
            .collect()
    }

    /// The position of a gate, for tests and logs.
    pub fn position(&self, net_id: u32) -> Option<[f32; 3]> {
        self.gates
            .iter()
            .find(|g| g.net_id == net_id)
            .map(|g| g.position)
    }
}

/// The `TeslaHitMsg` payload (`WriteNetworkBehaviour`): the net id, then the component index.
pub fn decode_hit(payload: &[u8]) -> Option<(u32, u8)> {
    let bytes = payload.first_chunk::<4>()?;
    Some((u32::from_le_bytes(*bytes), *payload.get(4)?))
}

/// `TeslaGateController.ServerReceiveMessage`: the shock only reaches `sizeOfTrigger * 2.2`.
pub fn in_shock_range(data: GateData, gate: [f32; 3], player: [f32; 3]) -> bool {
    distance(gate, player) <= data.size_of_trigger * HIT_DISTANCE_FACTOR
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>().sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gate_data_parses_the_extracted_settings() {
        let g: GateData = serde_json::from_str(
            r#"{
                "sizeOfTrigger": 5.099999904632568,
                "distanceToIdle": 6.550000190734863,
                "windupTime": 0.75,
                "cooldownTime": 1.0,
                "InactiveTime": 0.0,
                "sizeOfKiller": {"x": 1.2366634607315063, "y": 4.728419303894043, "z": 1.2366634607315063}
            }"#,
        )
        .unwrap();
        assert!((g.size_of_trigger - 5.1).abs() < 1e-3);
        assert!((g.distance_to_idle - 6.55).abs() < 1e-3);
        assert!((g.windup_time - 0.75).abs() < 1e-3);
        assert!((g.cooldown_time - 1.0).abs() < 1e-3);
        // The extra serialized fields are ignored.
        assert!(TeslaData::load(Path::new("no/such/file")).is_err());
    }
}
