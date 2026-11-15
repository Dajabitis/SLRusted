//! The Alpha Warhead: `AlphaWarheadController` (the countdown state and its `Info` and
//! `CooldownEndTime` SyncVars), the activation and nukesite panels (`IServerInteractable`
//! through the doors' `CmdServerInteract`), the blast doors and the CASSIE subtitles of the
//! countdown.
//!
//! The scenario announcer is client-side: it runs from the synced `Info.StartTime`.

use std::path::Path;

use mirror_proto::{NetworkWriter, RemoteCall, function_hash};
use serde::Deserialize;
use serde_json::json;
use sl_net::server::RELIABLE;
use sl_net::world::World;
use sl_net::{ConnectionId, MirrorServer};
use sl_proto::{ObjectTemplate, Schema};

use crate::doors::{
    Doors, Interactor, MAX_DISTANCE, OpenerEvent, check_permissions, lock, permission,
};
use crate::elevators::Elevators;
use crate::objects::set_sync_var;
use crate::subtitles::{self, ty as subtitle};
use crate::zones::Zones;

/// `AlphaWarheadController`.
pub const CONTROLLER: &str = "AlphaWarheadController";
/// `AlphaWarheadNukesitePanel`.
pub const NUKESITE_PANEL: &str = "AlphaWarheadNukesitePanel";
/// `AlphaWarheadActivationPanel`.
pub const ACTIVATION_PANEL: &str = "AlphaWarheadActivationPanel";
/// `BlastDoor`.
pub const BLAST_DOOR: &str = "BlastDoor";

const RPC_SHAKE: &str = "System.Void AlphaWarheadController::RpcShake(System.Boolean)";
const RPC_LEVER_SOUND: &str = "System.Void AlphaWarheadNukesitePanel::RpcLeverSound()";
const RPC_GRANTED: &str = "System.Void AlphaWarheadActivationPanel::RpcGranted()";
const RPC_DENIED: &str = "System.Void AlphaWarheadActivationPanel::RpcDenied(Interactables.Interobjects.DoorUtils.DoorPermissionFlags)";
const RPC_RESET: &str = "System.Void AlphaWarheadActivationPanel::RpcReset()";

/// `AlphaWarheadController.InevitableTime`: no cancellations this close to the detonation.
const INEVITABLE_TIME: f32 = 10.0;
/// The blast doors shut this long before the detonation.
const BLAST_DOOR_SHUT_TIME: f32 = 2.0;
/// `AlphaWarheadNukesitePanel.Update`: the lever animation's progress per frame.
const LEVER_STEP: f32 = 0.04;

/// `AlphaWarheadNukesitePanel.PanelColliderId`.
pub mod panel_collider {
    /// `AlphaWarheadNukesitePanel`: cancels the countdown.
    pub const CANCEL: u8 = 1;
    /// `AlphaWarheadNukesitePanel`: toggles the warhead on and off.
    pub const LEVER: u8 = 2;
}

/// `AlphaWarheadScenarioType` of the synced `Info`.
pub mod scenario_type {
    pub const START: u8 = 0;
    pub const RESUME: u8 = 1;
    pub const DEADMAN_SWITCH: u8 = 2;
}

/// An `AlphaWarheadController.DetonationScenario`.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub struct Scenario {
    /// `TimeToDetonate`.
    pub time: i32,
    /// `AdditionalTime` (the post-detonation screen time).
    pub additional: f32,
}

impl Scenario {
    /// `DetonationScenario.TotalTime`.
    fn total_time(&self) -> f64 {
        self.time as f64 + self.additional as f64
    }
}

/// The controller's serialized scenarios (the `settings` of the `AlphaWarheadController`
/// behaviour in `identities.json`).
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Scenarios {
    #[serde(rename = "DefaultScenarioId", default)]
    pub default_scenario_id: u8,
    #[serde(rename = "StartScenarios", default)]
    pub start: Vec<Scenario>,
    #[serde(rename = "ResumeScenarios", default)]
    pub resume: Vec<Scenario>,
    #[serde(rename = "DeadmanSwitchScenario", default)]
    pub deadman: Option<Scenario>,
}

/// The serialized fields of the `AlphaWarheadActivationPanel` behaviour (its `settings` in
/// `identities.json`).
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub struct PanelSettings {
    #[serde(rename = "_activatorColliderId", default)]
    pub activator_collider: u8,
    #[serde(rename = "_keycardColliderId", default)]
    pub keycard_collider: u8,
    #[serde(
        rename = "_deniedCooldownDuration",
        default = "default_denied_cooldown"
    )]
    pub denied_cooldown: f32,
}

fn default_denied_cooldown() -> f32 {
    1.0
}

/// The warhead's data from `identities.json`: the controller's scenarios and the activation
/// panel's colliders.
#[derive(Clone, Debug, Default)]
pub struct WarheadData {
    pub scenarios: Option<Scenarios>,
    pub panel: Option<PanelSettings>,
}

impl WarheadData {
    /// From `data/world/identities.json`.
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let json: serde_json::Value =
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut data = Self::default();
        for group in ["scene", "prefabs", "nested"] {
            let Some(entries) = json.get(group).and_then(|g| g.as_array()) else {
                continue;
            };
            for entry in entries {
                let Some(behaviours) = entry.get("behaviours").and_then(|b| b.as_array()) else {
                    continue;
                };
                for b in behaviours {
                    let script = b.get("script").and_then(|s| s.as_str()).unwrap_or("");
                    if script == CONTROLLER && data.scenarios.is_none() {
                        data.scenarios = b
                            .get("settings")
                            .cloned()
                            .and_then(|s| serde_json::from_value(s).ok());
                    }
                    if script == ACTIVATION_PANEL && data.panel.is_none() {
                        data.panel = b
                            .get("settings")
                            .cloned()
                            .and_then(|s| serde_json::from_value(s).ok());
                    }
                }
            }
        }
        Ok(data)
    }
}

/// The server configuration of the warhead (`GameCore.ConfigFile` keys, `sl-config`).
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// `warhead_cooldown`.
    pub cooldown: f64,
    /// `warhead_tminus_start_duration`.
    pub tminus_start_duration: i32,
    /// `auto_warhead_start_minutes` (0 disables the automatic start).
    pub auto_start_minutes: f32,
    /// `auto_warhead_lock`.
    pub auto_lock: bool,
    /// `open_doors_on_countdown`.
    pub open_doors: bool,
    /// `isolate_zones_on_countdown`.
    pub isolate_checkpoints: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            cooldown: 40.0,
            tminus_start_duration: 90,
            auto_start_minutes: 0.0,
            auto_lock: false,
            open_doors: true,
            isolate_checkpoints: false,
        }
    }
}

/// An activation or nukesite panel instance.
struct Panel {
    net_id: u32,
    template: ObjectTemplate,
    /// The panel behaviour's component index.
    component: usize,
    /// The collider positions in the world, by collider id.
    colliders: Vec<(u8, [f32; 3])>,
    /// The activation panel's denial cooldown, seconds left (`_deniedCooldownSw`).
    denied_cooldown: f32,
}

/// What an update did, for the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// `Detonate`: `Session::warhead_detonate` kills the players on the facility.
    Detonate,
    /// The detonation disabled the LCZ decontamination (`DecontaminationStatus.Disabled`).
    DisableDecontamination,
}

/// An interaction with a warhead panel, for logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelInteraction {
    /// The countdown started or was cancelled.
    Started,
    Cancelled,
    /// The lever switched the warhead on or off.
    Lever(bool),
    /// The keycard reader unlocked the activator button.
    Unlocked,
    Denied,
    /// Ignored: unknown panel or collider, too far, or the action is not allowed.
    Ignored,
}

/// The warhead's server state.
pub struct Warhead {
    /// The controller object: net id, template, component index of the behaviour.
    controller: Option<(u32, ObjectTemplate, usize)>,
    scenarios: Scenarios,
    settings: Settings,
    panel: PanelSettings,
    shake: u16,
    /// The `AlphaWarheadNukesitePanel.Singleton` and the activation panels, as indexes of
    /// `panels`.
    nukesite: Option<usize>,
    activation: Vec<usize>,
    panels: Vec<Panel>,
    /// The `BlastDoor` objects, by net id.
    blast_doors: Vec<(u32, ObjectTemplate)>,
    // The controller state.
    /// `Info.ScenarioId`.
    scenario_id: u8,
    /// `Info.ScenarioType`.
    scenario_type: u8,
    /// `Info.StartTime`; 0 while the countdown is not running.
    start_time: f64,
    /// `CooldownEndTime`.
    cooldown_end: f64,
    /// `IsLocked`: remote admin locks; the lever does not.
    is_locked: bool,
    already_detonated: bool,
    doors_already_open: bool,
    blast_doors_shut: bool,
    /// `_autoDetonate`: set false once an automatic start has run.
    auto_detonate: bool,
    /// `AlphaWarheadNukesitePanel.enabled`.
    nukesite_enabled: bool,
    /// `AlphaWarheadNukesitePanel._leverStatus`, 0..1.
    lever_status: f32,
    /// `AlphaWarheadActivationPanel._unlocked` (the static `IsUnlocked` of the singleton).
    unlocked: bool,
}

impl Warhead {
    /// The controller of the spawned scene objects: the Warhead Controller's template.
    pub fn new(
        controller: Option<(u32, ObjectTemplate)>,
        data: WarheadData,
        settings: Settings,
    ) -> Self {
        let scenarios = data.scenarios.unwrap_or(Scenarios {
            default_scenario_id: 0,
            start: Vec::new(),
            resume: Vec::new(),
            deadman: None,
        });
        let panel = data.panel.unwrap_or(PanelSettings {
            activator_collider: 0,
            keycard_collider: 1,
            denied_cooldown: 1.0,
        });
        let controller = controller.map(|(net_id, t)| {
            let component = t
                .behaviours
                .iter()
                .position(|b| b.script == CONTROLLER)
                .unwrap_or_default();
            (net_id, t, component)
        });
        // Start: the scenario of `warhead_tminus_start_duration`, the default otherwise.
        let mut scenario_id = scenarios.default_scenario_id;
        for (b, s) in scenarios.start.iter().enumerate() {
            if s.time == settings.tminus_start_duration {
                scenario_id = b as u8;
            }
        }
        let auto_detonate = settings.auto_start_minutes > 0.0;
        let warhead = Self {
            controller,
            scenarios,
            settings,
            panel,
            shake: function_hash(RPC_SHAKE),
            nukesite: None,
            activation: Vec::new(),
            panels: Vec::new(),
            blast_doors: Vec::new(),
            scenario_id,
            scenario_type: scenario_type::START,
            start_time: 0.0,
            cooldown_end: 0.0,
            is_locked: false,
            already_detonated: false,
            doors_already_open: false,
            blast_doors_shut: false,
            auto_detonate,
            nukesite_enabled: false,
            lever_status: 0.0,
            unlocked: false,
        };
        // Start: CooldownEndTime = 0; `spawn_scene_objects` resets the template's 3.0 already.
        warhead
    }

    /// Registers a spawned map object's panels and blast doors.
    pub fn add(
        &mut self,
        net_id: u32,
        t: &ObjectTemplate,
        world_position: [f32; 3],
        world_rotation: [f32; 4],
    ) {
        if t.behaviour_index(BLAST_DOOR).is_some() {
            self.blast_doors.push((net_id, t.clone()));
            return;
        }
        let nukesite = t.behaviour_index(NUKESITE_PANEL);
        let activation = t.behaviour_index(ACTIVATION_PANEL);
        let Some(component) = activation.or(nukesite) else {
            return;
        };
        let script = t.behaviours[component].script.clone();
        let colliders = t
            .colliders
            .iter()
            .filter(|c| c.target.as_ref().is_some_and(|tg| tg.script == script))
            .map(|c| {
                let offset = crate::geometry::rotate(world_rotation, c.point);
                (
                    c.collider_id,
                    std::array::from_fn(|k| world_position[k] + offset[k]),
                )
            })
            .collect();
        self.panels.push(Panel {
            net_id,
            template: t.clone(),
            component,
            colliders,
            denied_cooldown: 0.0,
        });
        if nukesite.is_some() {
            self.nukesite = Some(self.panels.len() - 1);
        } else {
            self.activation.push(self.panels.len() - 1);
        }
    }

    /// Whether a door interaction command targets a warhead panel.
    pub fn handles(&self, net_id: u32) -> bool {
        self.panels.iter().any(|p| p.net_id == net_id)
    }

    /// Whether the countdown is running (`AlphaWarheadController.InProgress`).
    pub fn in_progress(&self) -> bool {
        self.start_time != 0.0
    }

    /// `CurScenario.TimeToDetonate`, for status displays.
    pub fn time_to_detonate(&self) -> i32 {
        self.scenario().time
    }

    /// `TimeUntilDetonation`.
    pub fn time_until_detonation(&self, now: f64) -> f32 {
        if !self.in_progress() {
            return 0.0;
        }
        (self.start_time + self.scenario().total_time() - now).max(0.0) as f32
    }

    /// `CurScenario` (a zero-time placeholder when the identities data is missing).
    fn scenario(&self) -> Scenario {
        match self.scenario_type {
            scenario_type::START => self.scenarios.start.get(self.scenario_id as usize).copied(),
            scenario_type::RESUME => self
                .scenarios
                .resume
                .get(self.scenario_id as usize)
                .copied(),
            _ => self.scenarios.deadman,
        }
        .unwrap_or(Scenario {
            time: 0,
            additional: 0.0,
        })
    }

    /// `Info` of the controller, as the SyncVar carries it: `StartTime`, then (when in
    /// progress) the scenario id and type.
    fn sync_info(&mut self, schema: &Schema, world: &mut World) {
        let Some((net_id, template, _)) = &self.controller else {
            return;
        };
        let value = if self.start_time != 0.0 {
            json!({
                "StartTime": self.start_time,
                "ScenarioId": self.scenario_id,
                "ScenarioType": self.scenario_type,
            })
        } else {
            json!({"StartTime": 0.0})
        };
        let Some(object) = world.get_mut(*net_id) else {
            return;
        };
        let _ = set_sync_var(schema, template, object, CONTROLLER, "Info", value);
    }

    /// `StartDetonation`: the countdown with the current scenario. `automatic` is the timed
    /// start (`isAutomatic`). Returns whether it started. The caller syncs `Info`.
    fn begin_start(&mut self, automatic: bool, now: f64) -> bool {
        if self.in_progress()
            || self.cooldown_end > now
            || self.is_locked
            // Without scenario data the countdown cannot run.
            || self.scenarios.start.get(self.scenario_id as usize).is_none()
        {
            return false;
        }
        self.start_time = now;
        self.scenario_type = scenario_type::START;
        self.already_detonated = false;
        self.doors_already_open = false;
        if automatic {
            // IsLocked |= _autoDetonateLock; _autoDetonate = false.
            self.is_locked |= self.settings.auto_lock;
            self.auto_detonate = false;
        }
        true
    }

    /// `StartDetonation` with the `Info` SyncVar.
    pub fn start_detonation(
        &mut self,
        schema: &Schema,
        world: &mut World,
        automatic: bool,
        now: f64,
    ) -> bool {
        if !self.begin_start(automatic, now) {
            return false;
        }
        self.sync_info(schema, world);
        true
    }

    /// The state part of `CancelDetonation`: the countdown stops and becomes resumable.
    /// Returns whether it cancelled.
    fn choose_resume(&mut self, now: f64) -> bool {
        if !self.in_progress()
            || self.time_until_detonation(now) <= INEVITABLE_TIME
            || self.is_locked
        {
            return false;
        }
        // The resume scenario with the smallest TimeToDetonate that still fits the remaining
        // time; `num3 <= num2` keeps the last of equals, as the game does.
        let num = self
            .time_until_detonation(now)
            .min(self.scenario().time as f32) as i32;
        let mut best = i32::MAX;
        let mut scenario_id = self.scenario_id;
        for (b, s) in self.scenarios.resume.iter().enumerate() {
            let diff = s.time - num;
            if diff >= 0 && diff <= best {
                best = diff;
                scenario_id = b as u8;
            }
        }
        self.start_time = 0.0;
        self.scenario_type = scenario_type::RESUME;
        self.scenario_id = scenario_id;
        self.cooldown_end = now + self.settings.cooldown;
        true
    }

    /// `CancelDetonation`: the door locks lift and the subtitle goes out. Returns whether it
    /// cancelled.
    #[allow(clippy::too_many_arguments)]
    pub fn cancel_detonation(
        &mut self,
        schema: &Schema,
        world: &mut World,
        doors: &mut Doors,
        zones: &Zones,
        subscribers: &[ConnectionId],
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        if !self.choose_resume(now) {
            return false;
        }
        self.sync_info(schema, world);
        self.sync_cooldown_end(schema, world);
        doors.trigger_action(
            world,
            OpenerEvent::WarheadCancel,
            |p| zones.zone_of(p),
            self.settings.isolate_checkpoints,
        );
        subtitles::send(
            server,
            subscribers.iter().copied(),
            &[(subtitle::ALPHA_WARHEAD_CANCELLED, &[])],
            now,
        );
        true
    }

    /// `RpcShake(true)` on the controller.
    fn rpc_shake(&self, world: &mut World, server: &mut MirrorServer, now: f64) {
        let Some((net_id, _, component)) = &self.controller else {
            return;
        };
        let call = RemoteCall {
            net_id: *net_id,
            component_index: *component as u8,
            function_hash: self.shake,
            payload: vec![1],
        };
        world.send_rpc(server, call, true, RELIABLE, now);
    }

    /// `Detonate` after the caller killed the players: the elevator doors lock and the shock
    /// wave RPC goes out.
    fn detonate(
        &mut self,
        world: &mut World,
        server: &mut MirrorServer,
        doors: &mut Doors,
        elevators: &Elevators,
        now: f64,
    ) {
        self.already_detonated = true;
        // Every elevator door locks with the Warhead reason.
        elevators.lock_all_floor_doors(world, doors, lock::WARHEAD, true);
        self.rpc_shake(world, server, now);
    }

    /// `ServerUpdateDetonationTime` and `Update`: the automatic start, the blast doors, the
    /// door triggers, the detonation, the panel cooldowns and the lever animation.
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        schema: &Schema,
        world: &mut World,
        server: &mut MirrorServer,
        doors: &mut Doors,
        elevators: &Elevators,
        zones: &Zones,
        round_started: bool,
        round_started_at: Option<f64>,
        dt: f32,
        now: f64,
    ) -> Vec<Event> {
        let mut events = Vec::new();
        self.update_autonuke(schema, world, round_started, round_started_at, now);
        if self.in_progress() {
            let until = self.time_until_detonation(now);
            let scenario_time = self.scenario().time as f32;
            if !self.blast_doors_shut && until < BLAST_DOOR_SHUT_TIME {
                self.blast_doors_shut = true;
                self.set_blast_doors(schema, world, false);
            }
            if self.settings.open_doors && !self.doors_already_open && until < scenario_time {
                self.doors_already_open = true;
                doors.trigger_action(
                    world,
                    OpenerEvent::WarheadStart,
                    |p| zones.zone_of(p),
                    self.settings.isolate_checkpoints,
                );
            }
            if !self.already_detonated && until <= 0.0 {
                self.detonate(world, server, doors, elevators, now);
                events.push(Event::Detonate);
                events.push(Event::DisableDecontamination);
            }
        }
        // Panel cooldowns and the lever animation.
        for p in &mut self.panels {
            p.denied_cooldown = (p.denied_cooldown - dt).max(0.0);
        }
        if self.nukesite_enabled {
            self.lever_status = (self.lever_status + LEVER_STEP).min(1.0);
        } else {
            self.lever_status = (self.lever_status - LEVER_STEP).max(0.0);
        }
        events
    }

    /// `ServerUpdateAutonuke`: the automatic start when the round has run long enough.
    fn update_autonuke(
        &mut self,
        schema: &Schema,
        world: &mut World,
        round_started: bool,
        round_started_at: Option<f64>,
        now: f64,
    ) {
        if !round_started || !self.auto_detonate || self.already_detonated || self.in_progress() {
            return;
        }
        let Some(started) = round_started_at else {
            return;
        };
        if now - started < self.settings.auto_start_minutes as f64 * 60.0 {
            return;
        }
        self.start_detonation(schema, world, true, now);
    }

    /// `BlastDoor.ServerSetTargetState` of every blast door.
    fn set_blast_doors(&mut self, schema: &Schema, world: &mut World, open: bool) {
        for (net_id, template) in self.blast_doors.clone() {
            let Some(object) = world.get_mut(net_id) else {
                continue;
            };
            let _ = set_sync_var(
                schema,
                &template,
                object,
                BLAST_DOOR,
                "_isOpen",
                json!(open),
            );
        }
    }

    /// The `_unlocked` SyncVar and the granted/reset RPCs of the activation panels.
    fn set_unlocked(
        &mut self,
        schema: &Schema,
        world: &mut World,
        server: &mut MirrorServer,
        unlocked: bool,
        now: f64,
    ) {
        self.unlocked = unlocked;
        let index = self.activation.clone();
        for i in index {
            let Some(p) = self.panels.get(i) else {
                continue;
            };
            let (net_id, component, template) = (p.net_id, p.component, &p.template);
            let Some(object) = world.get_mut(net_id) else {
                continue;
            };
            let _ = set_sync_var(
                schema,
                template,
                object,
                ACTIVATION_PANEL,
                "_unlocked",
                json!(unlocked),
            );
            let signature = if unlocked { RPC_GRANTED } else { RPC_RESET };
            let call = RemoteCall {
                net_id,
                component_index: component as u8,
                function_hash: function_hash(signature),
                payload: Vec::new(),
            };
            world.send_rpc(server, call, true, RELIABLE, now);
        }
    }

    /// The `enabled` SyncVar of the nukesite panel and the lever sound.
    fn set_nukesite_enabled(
        &mut self,
        schema: &Schema,
        world: &mut World,
        server: &mut MirrorServer,
        enabled: bool,
        now: f64,
    ) {
        self.nukesite_enabled = enabled;
        let Some(i) = self.nukesite else {
            return;
        };
        let Some(p) = self.panels.get(i) else {
            return;
        };
        let (net_id, component, template) = (p.net_id, p.component, &p.template);
        let Some(object) = world.get_mut(net_id) else {
            return;
        };
        let _ = set_sync_var(
            schema,
            template,
            object,
            NUKESITE_PANEL,
            "enabled",
            json!(enabled),
        );
        let call = RemoteCall {
            net_id,
            component_index: component as u8,
            function_hash: function_hash(RPC_LEVER_SOUND),
            payload: Vec::new(),
        };
        world.send_rpc(server, call, true, RELIABLE, now);
    }

    /// `AlphaWarheadNukesitePanel.ServerInteract` and
    /// `AlphaWarheadActivationPanel.ServerInteract` of the panel a player used.
    #[allow(clippy::too_many_arguments)]
    pub fn interact(
        &mut self,
        schema: &Schema,
        world: &mut World,
        server: &mut MirrorServer,
        doors: &mut Doors,
        zones: &Zones,
        net_id: u32,
        collider_id: u8,
        player: &Interactor,
        subscribers: &[ConnectionId],
        now: f64,
    ) -> PanelInteraction {
        let Some(index) = self.panels.iter().position(|p| p.net_id == net_id) else {
            return PanelInteraction::Ignored;
        };
        if !player.alive {
            return PanelInteraction::Ignored;
        }
        let Some(collider) = self.panels[index]
            .colliders
            .iter()
            .find(|(id, _)| *id == collider_id)
            .map(|(_, point)| *point)
        else {
            return PanelInteraction::Ignored;
        };
        // StandardDistanceVerification.Default.
        let distance = (0..3)
            .map(|k| (player.position[k] - collider[k]).powi(2))
            .sum::<f32>()
            .sqrt();
        if distance > MAX_DISTANCE {
            return PanelInteraction::Ignored;
        }
        let is_nukesite = self.nukesite == Some(index);
        if is_nukesite {
            return match collider_id {
                panel_collider::CANCEL => {
                    if self.cancel_detonation(schema, world, doors, zones, subscribers, server, now)
                    {
                        PanelInteraction::Cancelled
                    } else {
                        PanelInteraction::Ignored
                    }
                }
                panel_collider::LEVER => {
                    // The lever only switches at the ends of its animation.
                    if self.lever_status > 0.0 && self.lever_status < 1.0 {
                        return PanelInteraction::Ignored;
                    }
                    let enabled = !self.nukesite_enabled;
                    self.set_nukesite_enabled(schema, world, server, enabled, now);
                    PanelInteraction::Lever(enabled)
                }
                _ => PanelInteraction::Ignored,
            };
        }
        match collider_id {
            id if id == self.panel.activator_collider => {
                // ServerInteractActivator: unlocked, not locked and the lever is on.
                if self.unlocked && !self.is_locked && self.nukesite_enabled {
                    return if self.start_detonation(schema, world, false, now) {
                        PanelInteraction::Started
                    } else {
                        PanelInteraction::Ignored
                    };
                }
                PanelInteraction::Ignored
            }
            id if id == self.panel.keycard_collider => {
                // ServerInteractKeycard.
                if self.unlocked {
                    return PanelInteraction::Ignored;
                }
                if check_permissions(permission::ALPHA_WARHEAD, false, player.permissions) {
                    self.set_unlocked(schema, world, server, true, now);
                    return PanelInteraction::Unlocked;
                }
                let Some(p) = self.panels.get_mut(index) else {
                    return PanelInteraction::Ignored;
                };
                if p.denied_cooldown > 0.0 {
                    return PanelInteraction::Ignored;
                }
                p.denied_cooldown = self.panel.denied_cooldown;
                let mut w = NetworkWriter::new();
                w.write_u16(player.permissions);
                let call = RemoteCall {
                    net_id,
                    component_index: p.component as u8,
                    function_hash: function_hash(RPC_DENIED),
                    payload: w.into_bytes(),
                };
                world.send_rpc(server, call, true, RELIABLE, now);
                PanelInteraction::Denied
            }
            _ => PanelInteraction::Ignored,
        }
    }

    /// The lever of the console's `warhead enable|disable` (`EnableCommand`/`DisableCommand`).
    pub fn set_enabled(
        &mut self,
        schema: &Schema,
        world: &mut World,
        server: &mut MirrorServer,
        enabled: bool,
        now: f64,
    ) -> bool {
        if self.nukesite.is_none() || self.nukesite_enabled == enabled {
            return false;
        }
        self.set_nukesite_enabled(schema, world, server, enabled, now);
        true
    }

    /// Remote admin lock of the warhead (`AlphaWarheadController.IsLocked`).
    pub fn set_locked(&mut self, locked: bool) -> bool {
        if self.is_locked == locked {
            return false;
        }
        self.is_locked = locked;
        true
    }

    /// The console's `warhead status` (`StatusCommand`).
    pub fn status(&self, now: f64) -> String {
        if self.in_progress() {
            format!(
                "in progress, {}s until detonation (scenario {} {})",
                self.time_until_detonation(now) as i32,
                self.scenario_id,
                match self.scenario_type {
                    scenario_type::START => "start",
                    scenario_type::RESUME => "resume",
                    _ => "deadman switch",
                },
            )
        } else if !self.nukesite_enabled {
            "off (the site's lever)".into()
        } else if self.cooldown_end > now {
            format!("cooling down, {}s left", (self.cooldown_end - now) as i32)
        } else if self.already_detonated {
            "detonated".into()
        } else {
            "ready (the site's lever is on)".into()
        }
    }

    /// `NetworkCooldownEndTime`.
    fn sync_cooldown_end(&mut self, schema: &Schema, world: &mut World) {
        let Some((net_id, template, _)) = &self.controller else {
            return;
        };
        let value = json!(self.cooldown_end);
        let Some(object) = world.get_mut(*net_id) else {
            return;
        };
        let _ = set_sync_var(
            schema,
            template,
            object,
            CONTROLLER,
            "CooldownEndTime",
            value,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scenarios() -> Scenarios {
        serde_json::from_str(
            r#"{
                "DefaultScenarioId": 0,
                "StartScenarios": [
                    {"time": 120, "additional": 11.6},
                    {"time": 110, "additional": 11.6},
                    {"time": 100, "additional": 11.6},
                    {"time": 90, "additional": 11.6},
                    {"time": 80, "additional": 11.6},
                    {"time": 70, "additional": 11.6}
                ],
                "ResumeScenarios": [
                    {"time": 100, "additional": 7.2},
                    {"time": 90, "additional": 7.2},
                    {"time": 80, "additional": 7.2},
                    {"time": 70, "additional": 7.2},
                    {"time": 60, "additional": 7.2},
                    {"time": 50, "additional": 7.2},
                    {"time": 40, "additional": 7.2},
                    {"time": 30, "additional": 7.2}
                ],
                "DeadmanSwitchScenario": {"time": 90, "additional": 14.0}
            }"#,
        )
        .unwrap()
    }

    fn warhead(settings: Settings) -> Warhead {
        Warhead::new(
            None,
            WarheadData {
                scenarios: Some(scenarios()),
                panel: Some(PanelSettings {
                    activator_collider: 0,
                    keycard_collider: 1,
                    denied_cooldown: 1.0,
                }),
            },
            settings,
        )
    }

    #[test]
    fn start_scenario_by_config() {
        // The scenario with TimeToDetonate == warhead_tminus_start_duration.
        let w = warhead(Settings {
            tminus_start_duration: 90,
            ..Default::default()
        });
        assert_eq!(w.scenario_id, 3);
        assert_eq!(w.scenario().time, 90);
        let w = warhead(Settings {
            tminus_start_duration: 55, // none matches: the default scenario stays
            ..Default::default()
        });
        assert_eq!(w.scenario_id, 0);
        assert_eq!(w.scenario().time, 120);
    }

    #[test]
    fn countdown_and_cancel() {
        let mut w = warhead(Settings::default());
        assert!(!w.in_progress());
        assert_eq!(w.time_until_detonation(100.0), 0.0);
        // The 90 s start scenario: 90 + 11.6 total.
        assert!(w.begin_start(false, 100.0));
        assert_eq!(w.time_until_detonation(100.0), 101.6);
        assert!(!w.begin_start(false, 105.0), "already in progress");
        // No cancellations in the last 10 s.
        assert!(!w.choose_resume(100.0 + 101.6 - 9.0));
        assert!(w.choose_resume(130.0));
        assert!(!w.in_progress());
        // The remaining 71.6 s round down to 71: the 80 s resume scenario (diff 9) fits, the
        // 70 s one (diff -1) does not.
        assert_eq!(w.scenario_type, scenario_type::RESUME);
        assert_eq!(w.scenario().time, 80);
        // The cooldown blocks a restart right away.
        assert!(!w.begin_start(false, 140.0));
        assert!(w.begin_start(false, 140.0 + 40.0));
    }

    #[test]
    fn total_time_of_scenarios() {
        let s = Scenario {
            time: 90,
            additional: 11.6,
        };
        assert!((s.total_time() - 101.6).abs() < 1e-4);
    }
}
