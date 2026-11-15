//! Session wiring for the facility `Intercom` network behaviour.

use mirror_proto::{NetworkWriter, RemoteCall, function_hash};
use serde_json::json;
use sl_net::MirrorServer;
use sl_net::server::RELIABLE;
use sl_net::world::World;
use sl_proto::{ObjectTemplate, Schema};

use crate::intercom::{Intercom, State, Transition};
use crate::objects::set_sync_var;
use crate::voice::Voice;
use sl_net::ConnectionId;

const SCRIPT: &str = "PlayerRoles.Voice.Intercom";
const PLAY_CLIP: &str = "System.Void PlayerRoles.Voice.Intercom::RpcPlayClip(System.Boolean)";

#[derive(Clone, Copy)]
pub struct Candidate {
    pub conn: ConnectionId,
    pub human: bool,
    pub muted: bool,
    pub position: [f32; 3],
}

pub struct IntercomRuntime {
    net_id: u32,
    component: usize,
    template: ObjectTemplate,
    position: [f32; 3],
    range: f32,
    machine: Intercom,
    initialized: bool,
}

impl IntercomRuntime {
    pub fn new(net_id: u32, template: &ObjectTemplate, position: [f32; 3]) -> Option<Self> {
        let component = template.behaviour_index(SCRIPT)?;
        let behavior = &template.behaviours[component];
        let setting = |name: &str| {
            behavior
                .settings
                .get(name)
                .and_then(serde_json::Value::as_f64)
                .map(|v| v as f32)
        };
        let (range, wakeup, sustain) = (
            setting("range")?,
            setting("wakeup_time")?,
            setting("sustain_time")?,
        );
        let mut machine = Intercom::default();
        // Intercom.ReloadConfigs defaults: max speech 20s, cooldown 120s.
        machine.configure(wakeup, sustain, 20.0, 120.0);
        Some(Self {
            net_id,
            component,
            template: template.clone(),
            position,
            range,
            machine,
            initialized: false,
        })
    }

    pub fn speaker(&self) -> Option<ConnectionId> {
        self.machine.speaker
    }

    pub fn permits(&self, conn: ConnectionId, speaker_position: [f32; 3]) -> bool {
        self.machine.permits(conn, false)
            && (0..3)
                .map(|i| (speaker_position[i] - self.position[i]).powi(2))
                .sum::<f32>()
                < self.range * self.range
    }

    pub fn update(
        &mut self,
        schema: &Schema,
        world: &mut World,
        server: &mut MirrorServer,
        voices: &Voice,
        candidates: &[Candidate],
        now: f64,
    ) {
        let eligible: Vec<_> = candidates
            .iter()
            .filter(|p| {
                let d2: f32 = (0..3)
                    .map(|i| (p.position[i] - self.position[i]).powi(2))
                    .sum();
                p.human
                    && !p.muted
                    && d2 < self.range * self.range
                    && voices.is_sending(p.conn, now)
            })
            .map(|p| p.conn)
            .collect();
        let transition = self.machine.update(now, &eligible, false);
        match transition {
            Transition::None if self.initialized => return,
            Transition::None => {}
            Transition::StartClip | Transition::EndClip => {
                let mut payload = NetworkWriter::new();
                payload.write_bool(transition == Transition::StartClip);
                let call = RemoteCall {
                    net_id: self.net_id,
                    component_index: self.component as u8,
                    function_hash: function_hash(PLAY_CLIP),
                    payload: payload.into_bytes(),
                };
                world.send_rpc(server, call, true, RELIABLE, now);
            }
            Transition::BeginUsage(_) => {}
        }
        if let Some(object) = world.get_mut(self.net_id) {
            let _ = set_sync_var(
                schema,
                &self.template,
                object,
                SCRIPT,
                "_state",
                json!(self.machine.state as u8),
            );
            let _ = set_sync_var(
                schema,
                &self.template,
                object,
                SCRIPT,
                "_nextTime",
                json!(self.machine.next_time),
            );
        }
        self.initialized = true;
    }

    pub fn state(&self) -> State {
        self.machine.state
    }
}

impl super::Session {
    pub fn add_intercom(&mut self, net_id: u32, template: &ObjectTemplate, position: [f32; 3]) {
        if let Some(intercom) = IntercomRuntime::new(net_id, template, position) {
            self.intercom = Some(intercom);
        }
    }

    pub fn update_intercom(&mut self, world: &mut World, server: &mut MirrorServer, now: f64) {
        let candidates: Vec<_> = self
            .order
            .iter()
            .filter_map(|&conn| {
                let role = self.roles.get(&conn)?;
                Some(Candidate {
                    conn,
                    human: crate::roles::is_human(role.role) && role.is_alive(),
                    muted: false,
                    position: role.position,
                })
            })
            .collect();
        if let Some(intercom) = &mut self.intercom {
            intercom.update(&self.schema, world, server, &self.voice, &candidates, now);
        }
    }

    pub fn intercom_permits(&self, conn: ConnectionId, speaker_position: [f32; 3]) -> bool {
        self.intercom
            .as_ref()
            .is_some_and(|intercom| intercom.permits(conn, speaker_position))
    }
}
