//! Session wiring for the facility `Intercom` network behaviour.

use mirror_proto::{NetworkWriter, RemoteCall, function_hash};
use serde_json::{Value, json};
use sl_net::MirrorServer;
use sl_net::server::RELIABLE;
use sl_net::world::World;
use sl_proto::{ObjectTemplate, Schema};

use crate::intercom::{Intercom, State, Transition};
use crate::objects::set_sync_var;
use crate::voice::Voice;
use sl_net::ConnectionId;

const SCRIPT: &str = "PlayerRoles.Voice.Intercom";
const DISPLAY: &str = "PlayerRoles.Voice.IntercomDisplay";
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
    pub fn new(
        net_id: u32,
        template: &ObjectTemplate,
        position: [f32; 3],
        speech_time: f32,
        cooldown_time: f32,
    ) -> Option<Self> {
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
        // Intercom.ReloadConfigs: speech/cooldown from server config (20s/120s defaults).
        machine.configure(wakeup, sustain, speech_time, cooldown_time);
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

    /// `Intercom.ReloadConfigs` on a gameplay config reload.
    pub fn apply_timings(&mut self, speech_time: f32, cooldown_time: f32) {
        self.machine.configure_timings(speech_time, cooldown_time);
    }

    /// `Intercom.CheckPerms`.
    pub fn permits(&self, conn: ConnectionId, speaker_position: [f32; 3], muted: bool) -> bool {
        let in_range = (0..3)
            .map(|i| (speaker_position[i] - self.position[i]).powi(2))
            .sum::<f32>()
            < self.range * self.range;
        self.machine.check_perms(conn, in_range, muted)
    }

    /// `Intercom.HasOverride`.
    pub fn has_override(&self, conn: ConnectionId) -> bool {
        self.machine.has_override(conn)
    }

    /// `Intercom.TrySetOverride`.
    pub fn try_set_override(&mut self, conn: ConnectionId, state: bool) -> bool {
        self.machine.try_set_override(conn, state)
    }

    pub fn remove_override(&mut self, conn: ConnectionId) {
        self.machine.remove_override(conn);
    }

    /// `IntercomDisplay.TrySetDisplay`: the admin override of the intercom label, `None` to
    /// reset it. False when the scene has no display (`_singleton == null`).
    pub fn set_display_text(&self, text: Option<&str>, schema: &Schema, world: &mut World) -> bool {
        if self.template.behaviour_index(DISPLAY).is_none() {
            return false;
        }
        let Some(object) = world.get_mut(self.net_id) else {
            return false;
        };
        set_sync_var(
            schema,
            &self.template,
            object,
            DISPLAY,
            "_overrideText",
            text.map_or(Value::Null, |text| json!(text)),
        )
        .is_ok()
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
                self.play_clip(transition == Transition::StartClip, world, server, now);
            }
            Transition::BeginUsage(_) => {}
        }
        self.sync(schema, world);
        self.initialized = true;
    }

    /// `Intercom.RpcPlayClip`: tell the clients to start or end the intercom clip.
    fn play_clip(&self, play: bool, world: &mut World, server: &mut MirrorServer, now: f64) {
        let mut payload = NetworkWriter::new();
        payload.write_bool(play);
        let call = RemoteCall {
            net_id: self.net_id,
            component_index: self.component as u8,
            function_hash: function_hash(PLAY_CLIP),
            payload: payload.into_bytes(),
        };
        world.send_rpc(server, call, true, RELIABLE, now);
    }

    /// The `_state` and `_nextTime` SyncVars.
    fn sync(&self, schema: &Schema, world: &mut World) {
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
    }

    pub fn state(&self) -> State {
        self.machine.state
    }

    /// `Intercom.State = state`: plays the end clip on a cooldown and syncs the new state.
    pub fn set_state(
        &mut self,
        state: State,
        schema: &Schema,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
        bypass: bool,
    ) {
        if state == State::Cooldown {
            self.play_clip(false, world, server, now);
        }
        self.machine.set_state(state, now, bypass);
        self.sync(schema, world);
        self.initialized = true;
    }
}

impl super::Session {
    pub fn add_intercom(&mut self, net_id: u32, template: &ObjectTemplate, position: [f32; 3]) {
        if let Some(intercom) = IntercomRuntime::new(
            net_id,
            template,
            position,
            self.config.intercom_max_speech_time,
            self.config.intercom_cooldown,
        ) {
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
                    // `VoiceChatMutes.IsMuted(hub, checkIntercom: true)`.
                    muted: self.mute_flags(conn) != 0,
                    position: role.position,
                })
            })
            .collect();
        let before = self.intercom.as_ref().map(|i| (i.state(), i.speaker()));
        if let Some(intercom) = &mut self.intercom {
            intercom.update(&self.schema, world, server, &self.voice, &candidates, now);
        }
        let after = self.intercom.as_ref().map(|i| (i.state(), i.speaker()));
        self.record_intercom_transition(before, after);
    }

    /// Usage spans the InUse state (`BeginUsage`..`EndClip` in the machine), not
    /// speaker assignment at wakeup. Administrative state forcing uses the same diff.
    fn record_intercom_transition(
        &mut self,
        before: Option<(State, Option<ConnectionId>)>,
        after: Option<(State, Option<ConnectionId>)>,
    ) {
        let was_in_use = before.is_some_and(|(state, _)| state == State::InUse);
        let is_in_use = after.is_some_and(|(state, _)| state == State::InUse);
        if was_in_use && !is_in_use {
            self.pending_world_events
                .push(crate::session::admin::PendingWorldEvent::IntercomUsageEnded);
        }
        if !was_in_use
            && is_in_use
            && let Some(conn) = after.and_then(|(_, speaker)| speaker)
            && conn >= 0
        {
            self.pending_world_events
                .push(crate::session::admin::PendingWorldEvent::IntercomUsageStarted { conn });
        }
    }

    /// `IntercomDisplay.TrySetDisplay` through the scene's singleton display.
    pub fn set_intercom_text(&mut self, text: Option<&str>, world: &mut World) -> bool {
        let Some(intercom) = &self.intercom else {
            return false;
        };
        intercom.set_display_text(text, &self.schema, world)
    }

    /// The current intercom speaker, if any.
    pub fn intercom_speaker(&self) -> Option<ConnectionId> {
        self.intercom.as_ref().and_then(|i| i.speaker())
    }

    /// `Intercom.State` (or `NotFound` when the scene has no intercom).
    pub fn intercom_state(&self) -> State {
        self.intercom
            .as_ref()
            .map_or(State::NotFound, |intercom| intercom.state())
    }

    /// `Intercom.State = state`, with the cooldown bypass of the current speaker.
    pub fn intercom_set_state(
        &mut self,
        state: State,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let bypass = self
            .intercom
            .as_ref()
            .and_then(|intercom| intercom.speaker())
            .is_some_and(|conn| {
                self.has_admin_flag(conn, crate::session::admin::admin_flag::BYPASS_MODE)
            });
        let before = self.intercom.as_ref().map(|i| (i.state(), i.speaker()));
        if let Some(intercom) = &mut self.intercom {
            intercom.set_state(state, &self.schema, world, server, now, bypass);
        }
        let after = self.intercom.as_ref().map(|i| (i.state(), i.speaker()));
        self.record_intercom_transition(before, after);
    }

    /// `Intercom.CheckPerms`.
    pub fn intercom_permits(&self, conn: ConnectionId, speaker_position: [f32; 3]) -> bool {
        let muted = self.mute_flags(conn) != 0;
        self.intercom
            .as_ref()
            .is_some_and(|intercom| intercom.permits(conn, speaker_position, muted))
    }

    /// `Intercom.HasOverride`.
    pub fn intercom_override(&self, conn: ConnectionId) -> bool {
        self.intercom
            .as_ref()
            .is_some_and(|intercom| intercom.has_override(conn))
    }

    /// `Intercom.TrySetOverride`; false without an intercom in the scene.
    pub fn set_intercom_override(&mut self, conn: ConnectionId, state: bool) -> bool {
        self.intercom
            .as_mut()
            .is_some_and(|intercom| intercom.try_set_override(conn, state))
    }

    /// `ReferenceHub.OnPlayerRemoved`: the override set only holds live players.
    pub fn remove_intercom_override(&mut self, conn: ConnectionId) {
        if let Some(intercom) = &mut self.intercom {
            intercom.remove_override(conn);
        }
    }
}
