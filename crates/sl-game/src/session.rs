//! A round on the server: the lobby, the round start and player roles, tied to the networked
//! objects that show them (`RoundStart.Timer`, the host's `CharacterClassManager.RoundStarted`,
//! `RpcRoundStarted`, `RoleSyncInfo`).

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use mirror_proto::{
    NetworkReader, NetworkWriter, ReadError, RemoteCall, function_hash, message_id, pack,
};
use rand::Rng;
use rand::seq::SliceRandom;
use serde_json::json;
use sl_net::server::RELIABLE;
use sl_net::world::{HOST_CONNECTION, World};
use sl_net::{ConnectionId, MirrorServer};
use sl_physics::PhysicsWorld;
use sl_proto::{ObjectTemplate, Schema};

use crate::damage::{
    Attacker, DAMAGE_INDICATOR, DamageHandler, DeadPlayer, HITMARKER, Health, Hitbox, Kind,
    Outcome, Ragdolls, Victim, apply_damage, translation, write_hitmarker,
};
use crate::doors::Doors;
use crate::effects::{Effect as Status, Effects};
use crate::elevators::Elevators;
use crate::escape::Scenario;
use crate::firearms::{
    ATTACHMENT_CODE, ATTACHMENT_CODE_PACK, ATTACHMENTS_PREFERENCE, AUTOSYNC_MESSAGE, Effect, Shot,
    To, write_autosync,
};
use crate::fpc::{FPC_FROM_CLIENT, FPC_POSITION, FpcState, SyncData, write_positions};
use crate::geometry::{
    Bounds, Camera, Vec3, add, normalize_quaternion, normalized, ray_capsule, rotate, scale,
    spread, sqr_distance, sub,
};
use crate::grenades::Grenades;
use crate::inventory::Inventories;
use crate::lockers::{LockerInteraction, Lockers};
use crate::objects::set_sync_var;
use crate::players::Players;
use crate::respawn::{self, UnitNames, Wave, Waves};
use crate::roles::{
    PlayerRole, ROLE_SYNC_INFO, ROLE_SYNC_INFO_PACK, RoleAssigner, role, write_role_pack,
    write_role_sync,
};
use crate::roles::{is_enemy, is_scp, role_name, team};
use crate::round::{Round, RoundEvent};
use crate::round_end::{self, ClassList, RoundEnd};
use crate::scp_spawner::Preferences;
use crate::scp173::{
    self, Action, Collisions, Context, DEFAULT_X_SCREEN_EDGE, Me, OWNER_BACKTRACKING, Recipients,
    Scp173, Scp173Params, TARGET_BACKTRACKING, Viewer,
};
use crate::spawnpoints::RoleSpawnpoints;
use crate::stats::{
    STAT_MESSAGE, StatValues, SyncMode, can_receive_for_target, class_changed, write_stat,
};
use crate::subroutines::{SUBROUTINE_MESSAGE, SubroutineMessage};
use crate::voice::{self, Voice, VoiceRole};
use crate::waypoints::Waypoints;

const SPAWN_PREFERENCES: &str = "PlayerRoles.RoleAssign.ScpSpawnPreferences+SpawnPreferences";
const RPC_ROUND_STARTED: &str = "System.Void CharacterClassManager::RpcRoundStarted()";
const ROUND_START: &str = "GameCore.RoundStart";
const CLASS_MANAGER: &str = "CharacterClassManager";
const POSITION_OVERRIDE: &str =
    "PlayerRoles.FirstPersonControl.NetworkMessages.FpcPositionOverrideMessage";
/// How long positions are kept for backtracking (`FpcBacktracker`).
const HISTORY_SECONDS: f64 = 1.0;

pub mod admin;
pub mod cola;
mod deadman;
mod decontamination;
mod disarming;
mod facility;
mod grenade_actions;
pub mod intercom;
mod movement;
mod objectives;
mod pocket_dimension;
mod scp914;
pub mod spectating;
mod tesla;
mod warhead;
pub mod workstations;

#[derive(Clone, Debug)]
pub struct SessionConfig {
    pub dms_enabled: bool,
    pub dms_activation_time: f64,
    /// `team_respawn_queue`.
    pub team_queue: String,
    /// `allow_scp_overflow`.
    pub allow_scp_overflow: bool,
    /// `lobby_waiting_time`.
    pub lobby_waiting_time: i16,
    /// `late_join_time`, seconds after the round start during which joiners still spawn.
    pub late_join_time: f64,
    /// `friendly_fire_multiplier` while friendly fire is on; 0 (the default, friendly fire
    /// off) keeps teammates unharmed.
    pub friendly_fire_multiplier: f32,
    /// `end_round_on_one_player`.
    pub end_round_on_one_player: bool,
    /// `auto_round_restart_time`.
    pub auto_round_restart_time: i32,
    /// `keep_items_after_escaping`.
    pub keep_items_after_escaping: bool,
    pub cuffed_escape_changes_team: bool,
    pub allow_disarmed_interaction: bool,
    /// `stamina_balance_*`.
    pub stamina: crate::motor::StaminaSettings,
}

impl Default for SessionConfig {
    fn default() -> Self {
        Self {
            dms_enabled: true,
            dms_activation_time: crate::deadman::DEFAULT_ACTIVATION_TIME,
            team_queue: crate::roles::DEFAULT_TEAM_QUEUE.into(),
            allow_scp_overflow: false,
            lobby_waiting_time: 20,
            late_join_time: 0.0,
            friendly_fire_multiplier: 0.0,
            end_round_on_one_player: false,
            auto_round_restart_time: 10,
            keep_items_after_escaping: true,
            cuffed_escape_changes_team: true,
            allow_disarmed_interaction: false,
            stamina: Default::default(),
        }
    }
}

pub struct Session {
    facility: crate::facility::FacilityObjects,
    teslas: crate::tesla::TeslaGates,
    scp914: Option<crate::scp914::Instance>,
    scp914_recipes: crate::scp914::Recipes,
    pocket_dimension: crate::pocket_dimension::PocketDimension,
    intercom: Option<intercom::IntercomRuntime>,
    workstations: workstations::Workstations,
    deadman: crate::deadman::DeadmanSwitch,
    pub config: SessionConfig,
    pub round: Round,
    pub waypoints: Waypoints,
    schema: Arc<Schema>,
    assigner: RoleAssigner,
    spawnpoints: RoleSpawnpoints,
    /// The `RoundStart` scene object.
    round_start: Option<(u32, ObjectTemplate)>,
    summary: Option<RoundSummary>,
    restart_requested: bool,
    waves: Waves,
    unit_names: UnitNames,
    previous_wave: HashMap<ConnectionId, Wave>,
    scp_damage_steps: HashMap<ConnectionId, i32>,
    roles: HashMap<ConnectionId, PlayerRole>,
    role_started_at: HashMap<ConnectionId, f64>,
    /// `ReferenceHub.AllHubs` order: the host, then players in join order.
    order: Vec<ConnectionId>,
    /// Players whose `Start` has not sent them the role pack yet.
    pending_pack: Vec<ConnectionId>,
    started_at: Option<f64>,
    role_sync_id: u16,
    role_pack_id: u16,
    stat_id: u16,
    /// `ScpSpawnPreferences.Preferences`, by connection.
    preferences: HashMap<ConnectionId, Preferences>,
    preferences_id: u16,
    /// `RoleAssigner.ScpsOverflowing` for this round.
    scps_overflowing: bool,
    /// Players whose stats changed role this frame (sent on the next update).
    pending_stats: Vec<ConnectionId>,
    fpc_position_id: u16,
    fpc_from_client_id: u16,
    /// The movement of every player with a first person role.
    fpc: HashMap<ConnectionId, FpcState>,
    /// The server side of each first person player's movement module.
    motors: HashMap<ConnectionId, movement::Motor>,
    /// `FpcServerPositionDistributor.PreviouslySent`: (receiver, target) → what it last got.
    sent: HashMap<(ConnectionId, ConnectionId), FpcState>,
    /// Seconds per position message (`1 / clamp(server_tickrate, 10, 60)`).
    send_rate: f64,
    send_cooldown: f64,
    last_update: Option<f64>,
    simulation_now: f64,
    /// Inventories, when item data is available.
    inventories: Option<Inventories>,
    searches: crate::pickups::Searches,
    generators: crate::generators::Generators,
    medicines: crate::medicines::Medicines,
    /// `Scp1576Item`: the headset use, its transmission and the validated receivers.
    scp1576: crate::scp1576::Scp1576,
    effects: Effects,
    grenades: Grenades,
    /// The cola state: conflict explosions on their timers and the previous tick positions.
    cola: cola::Colas,
    spectating: spectating::Spectating,
    disarming: crate::disarming::Disarming,
    voice: Voice,
    /// SCP-173's prefab data, when roles.json has it; without it SCP-173 has no abilities.
    scp173_params: Option<Scp173Params>,
    scp173: HashMap<ConnectionId, Scp173>,
    /// Actions of SCP-173s waiting for the next update (a player left while observing).
    pending_actions: Vec<(ConnectionId, Action)>,
    /// Recent world positions of first person players: (time, position).
    history: HashMap<ConnectionId, VecDeque<(f64, Vec3)>>,
    /// `AspectRatioSync.XScreenEdge`.
    x_screen_edges: HashMap<ConnectionId, f32>,
    /// `NicknameSync.MyNick`.
    nicknames: HashMap<ConnectionId, String>,
    /// `AdminFlagsStat.Flags`.
    admin_flags: HashMap<ConnectionId, u8>,
    /// `VoiceChatMutes.Flags`.
    mute_flags: HashMap<ConnectionId, u8>,
    /// `FpcNoclip.PermittedPlayers`.
    noclip_permitted: std::collections::HashSet<ConnectionId>,
    ragdolls: Ragdolls,
    /// `BasicRagdoll` objects still spawned, with their `Info.CreationTime`.
    ragdolls_alive: Vec<(u32, f64)>,
    /// The facility's collisions, when colliders.json is available.
    physics: Option<PhysicsWorld>,
    /// Door states last applied to the collision world.
    door_states: HashMap<u32, bool>,
    /// Death screens for the spectator spawn data a player gets next.
    death_screens: HashMap<ConnectionId, Vec<u8>>,
    /// Health of living players.
    health: HashMap<ConnectionId, Health>,
    elevators: Elevators,
    lockers: Lockers,
    /// The scene's `DecontaminationController`, when its phases are extracted.
    decontamination: Option<crate::decontamination::Decontamination>,
    /// Controller events waiting for the players' side of `update`.
    decontamination_events: Vec<crate::decontamination::Event>,
    /// When `KillPlayers` next checks zones.
    decontamination_check: f64,
    warhead: Option<crate::warhead::Warhead>,
    warhead_panels: crate::warhead::Panels,
    warhead_events: Vec<crate::warhead::Event>,
    /// The facility's rooms by grid cell, and each player's last known zone.
    rooms: crate::zones::Rooms,
    /// Whether `Timed173PryableDoor` has opened this round.
    timed_173_done: bool,
    /// `LockdownCommand`'s pending timed unlock: the zone filter and the time.
    lockdown_unlock: Option<(Option<i32>, f64)>,
    /// Players who still need the firearm state of everyone (`ServerOnPlayerConnected`).
    pending_firearm_sync: Vec<ConnectionId>,
    damage_indicator_id: u16,
    autosync_id: u16,
    attachment_code_id: u16,
    attachment_pack_id: u16,
    attachment_preference_id: u16,
    subroutine_id: u16,
    hitmarker_id: u16,
    position_override_id: u16,
}

struct RoundSummary {
    net_id: u32,
    template: ObjectTemplate,
    end: RoundEnd,
}

/// Something worth logging.
pub type Log = String;

impl Session {
    pub fn new(
        config: SessionConfig,
        schema: Arc<Schema>,
        spawnpoints: RoleSpawnpoints,
        waypoints: Waypoints,
        round_start: Option<(u32, ObjectTemplate)>,
        reserved_max_players: usize,
    ) -> Self {
        let round = Round::new(config.lobby_waiting_time, reserved_max_players);
        let mut roles = HashMap::new();
        roles.insert(HOST_CONNECTION, PlayerRole::default());
        let mut unit_names = UnitNames::default();
        unit_names.add(&mut rand::thread_rng());
        Self {
            facility: Default::default(),
            teslas: Default::default(),
            scp914: None,
            scp914_recipes: crate::scp914::Recipes::default(),
            pocket_dimension: Default::default(),
            intercom: None,
            workstations: workstations::Workstations::default(),
            deadman: crate::deadman::DeadmanSwitch::new(config.dms_activation_time),
            config,
            round,
            waypoints,
            schema: schema.clone(),
            assigner: RoleAssigner::default(),
            spawnpoints,
            round_start,
            summary: None,
            restart_requested: false,
            waves: Waves::default(),
            unit_names,
            previous_wave: HashMap::new(),
            scp_damage_steps: HashMap::new(),
            roles,
            role_started_at: HashMap::new(),
            order: vec![HOST_CONNECTION],
            pending_pack: Vec::new(),
            started_at: None,
            role_sync_id: message_id(ROLE_SYNC_INFO),
            role_pack_id: message_id(ROLE_SYNC_INFO_PACK),
            stat_id: message_id(STAT_MESSAGE),
            preferences: HashMap::new(),
            preferences_id: message_id(SPAWN_PREFERENCES),
            scps_overflowing: false,
            pending_stats: Vec::new(),
            fpc_position_id: message_id(FPC_POSITION),
            fpc_from_client_id: message_id(FPC_FROM_CLIENT),
            fpc: HashMap::new(),
            motors: HashMap::new(),
            sent: HashMap::new(),
            send_rate: 1.0 / 60.0,
            send_cooldown: 0.0,
            last_update: None,
            simulation_now: 0.0,
            inventories: None,
            searches: crate::pickups::Searches::with_schema(schema),
            generators: crate::generators::Generators::default(),
            medicines: Default::default(),
            scp1576: Default::default(),
            effects: Effects::default(),
            grenades: Grenades::default(),
            cola: cola::Colas::default(),
            spectating: Default::default(),
            disarming: Default::default(),
            voice: Voice::default(),
            scp173_params: None,
            scp173: HashMap::new(),
            pending_actions: Vec::new(),
            history: HashMap::new(),
            x_screen_edges: HashMap::new(),
            nicknames: HashMap::new(),
            admin_flags: HashMap::new(),
            mute_flags: HashMap::new(),
            noclip_permitted: Default::default(),
            ragdolls: Ragdolls::default(),
            ragdolls_alive: Vec::new(),
            physics: None,
            door_states: HashMap::new(),
            death_screens: HashMap::new(),
            health: HashMap::new(),
            elevators: Elevators::default(),
            decontamination: None,
            decontamination_events: Vec::new(),
            decontamination_check: 0.0,
            warhead: None,
            warhead_panels: Default::default(),
            warhead_events: Vec::new(),
            rooms: crate::zones::Rooms::default(),
            lockers: Lockers::default(),
            timed_173_done: false,
            lockdown_unlock: None,
            pending_firearm_sync: Vec::new(),
            damage_indicator_id: message_id(DAMAGE_INDICATOR),
            autosync_id: message_id(AUTOSYNC_MESSAGE),
            attachment_code_id: message_id(ATTACHMENT_CODE),
            attachment_pack_id: message_id(ATTACHMENT_CODE_PACK),
            attachment_preference_id: message_id(ATTACHMENTS_PREFERENCE),
            subroutine_id: message_id(SUBROUTINE_MESSAGE),
            hitmarker_id: message_id(HITMARKER),
            position_override_id: message_id(POSITION_OVERRIDE),
        }
    }

    /// Enables SCP-173's abilities.
    pub fn set_scp173(&mut self, params: Scp173Params) {
        self.scp173_params = Some(params);
    }

    /// Enables collision checks.
    pub fn set_physics(&mut self, physics: PhysicsWorld) {
        self.physics = Some(physics);
        self.pose_chambers();
    }

    /// The chambers' collision bodies follow the chambers.
    fn pose_chambers(&mut self) {
        let Some(physics) = &mut self.physics else {
            return;
        };
        for (net_id, position, rotation) in self.elevators.chamber_poses() {
            physics.set_body_pose(net_id, position, rotation);
        }
    }

    pub fn physics(&self) -> Option<&PhysicsWorld> {
        self.physics.as_ref()
    }

    /// Door panels block while their door is closed: (door net id, open).
    pub fn sync_doors(&mut self, states: impl IntoIterator<Item = (u32, bool)>) {
        let Some(physics) = &mut self.physics else {
            return;
        };
        for (net_id, open) in states {
            if self.door_states.insert(net_id, open) != Some(open) {
                physics.set_group_enabled(net_id, !open);
            }
        }
    }

    fn context(&self, now: f64) -> Context<'_> {
        Context {
            waypoints: &self.waypoints,
            collisions: self.physics.as_ref().map(Collisions::new),
            now,
        }
    }

    /// `Cleanup.CorpsesCommand`: destroys the `limit` newest ragdolls still spawned.
    pub fn cleanup_ragdolls(
        &mut self,
        limit: usize,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> usize {
        self.ragdolls_alive
            .retain(|(net_id, _)| world.get(*net_id).is_some());
        let mut alive = self.ragdolls_alive.clone();
        alive.sort_by(|a, b| b.1.total_cmp(&a.1));
        let targets: Vec<u32> = alive
            .into_iter()
            .take(limit)
            .map(|(net_id, _)| net_id)
            .collect();
        for &net_id in &targets {
            self.ragdolls_alive.retain(|(id, _)| *id != net_id);
            world.destroy(server, net_id, now);
        }
        targets.len()
    }

    /// `Cleanup.ItemsCommand`: destroys the spawned item pickups.
    pub fn cleanup_items(
        &mut self,
        limit: usize,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> usize {
        self.searches.cleanup_items(limit, world, server, now)
    }

    /// Enables ragdolls.
    pub fn set_ragdolls(&mut self, ragdolls: Ragdolls) {
        self.ragdolls = ragdolls;
    }

    /// `NicknameSync.DisplayName` of a player, once known.
    pub fn set_nickname(&mut self, conn: ConnectionId, nickname: String) {
        self.nicknames.insert(conn, nickname);
    }

    /// The message ids of `AutosyncMessage` and `AttachmentsSetupPreference`.
    pub fn autosync_id(&self) -> u16 {
        self.autosync_id
    }

    pub fn attachment_preference_id(&self) -> u16 {
        self.attachment_preference_id
    }

    /// An `AutosyncMessage` from a client (its items' subcomponents).
    pub fn on_autosync(&mut self, conn: ConnectionId, payload: &[u8], now: f64) -> bool {
        match &mut self.inventories {
            Some(inv) => inv.on_autosync(conn, payload, now).is_ok(),
            None => true,
        }
    }

    /// `AttachmentsSetupPreference`.
    pub fn on_attachment_preference(&mut self, conn: ConnectionId, payload: &[u8]) -> bool {
        match &mut self.inventories {
            Some(inv) => inv.on_preference(conn, payload),
            None => true,
        }
    }

    /// Enables elevators (their chambers are spawned already).
    pub fn set_elevators(&mut self, elevators: Elevators) {
        self.elevators = elevators;
    }

    pub fn elevators(&self) -> &Elevators {
        &self.elevators
    }

    /// Whether a door interaction targets an elevator door or chamber.
    pub fn elevator_handles(&self, net_id: u32) -> bool {
        self.elevators.handles(net_id)
    }

    /// An elevator panel used by a player: the target net id and the player's position.
    /// `StandardDistanceVerification`: detained players need the config override.
    pub fn can_interact(&self, conn: ConnectionId) -> bool {
        self.roles.get(&conn).is_some_and(|r| r.is_alive())
            && (self.config.allow_disarmed_interaction || !self.is_disarmed(conn))
    }

    pub fn elevator_interact(
        &mut self,
        conn: ConnectionId,
        net_id: u32,
        world: &mut World,
        doors: &Doors,
    ) -> bool {
        if !self.can_interact(conn) {
            return false;
        }
        let Some(state) = self.roles.get(&conn).copied() else {
            return false;
        };
        self.elevators
            .interact(&self.schema, world, doors, net_id, state.position)
    }

    /// The frame update of the map's moving parts: elevator chambers, and SCP-173's gate opening
    /// 25 s into the round (`Timed173PryableDoor`). Returns something to log.
    pub fn update_map(&mut self, world: &mut World, doors: &mut Doors, now: f64) -> Option<Log> {
        self.update_map_inner(world, doors, now, None)
    }

    pub fn update_map_with_simulation(
        &mut self,
        world: &mut World,
        doors: &mut Doors,
        now: f64,
        dt: f32,
    ) -> Option<Log> {
        self.update_map_inner(world, doors, now, Some(dt))
    }

    fn update_map_inner(
        &mut self,
        world: &mut World,
        doors: &mut Doors,
        now: f64,
        dt: Option<f32>,
    ) -> Option<Log> {
        self.elevators.apply_queued(&self.schema, world);
        self.elevators
            .update(world, doors, &mut self.waypoints, now);
        self.pose_chambers();
        self.update_decontamination_map(world, doors, now, dt);
        self.update_warhead_map(world, doors, now);
        self.update_lockdown(world, doors, now);
        let started = self.started_at?;
        if self.timed_173_done || now - started < 25.0 {
            return None;
        }
        self.timed_173_done = true;
        let scp173 = self.roles.values().any(|r| r.role == scp173::ROLE);
        let opened = doors.unlock_timed_173(world, scp173);
        Some(format!("SCP-173's gate unlocked ({opened} opened)"))
    }

    /// Moves a living player (`ServerOverridePosition`).
    pub fn teleport(
        &mut self,
        conn: ConnectionId,
        position: Vec3,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        if !self.roles.get(&conn).is_some_and(|r| r.is_alive()) || !self.fpc.contains_key(&conn) {
            return false;
        }
        let relative = self.waypoints.relative(position);
        let world_position = self.waypoints.world(&relative);
        if let Some(f) = self.fpc.get_mut(&conn) {
            f.position = relative;
        }
        if let Some(m) = self.motors.get_mut(&conn) {
            m.on_server_moved();
        }
        if let Some(r) = self.roles.get_mut(&conn) {
            r.position = world_position;
        }
        self.record_position(conn, world_position, now);
        self.send_position_override(conn, relative, server, now);
        true
    }

    /// A player's current health, if alive.
    pub fn health(&self, conn: ConnectionId) -> Option<Health> {
        self.health.get(&conn).cloned()
    }

    /// The message id of `SubroutineMessage`.
    pub fn subroutine_id(&self) -> u16 {
        self.subroutine_id
    }

    /// `AspectRatioSync.CmdSetAspectRatio`.
    pub fn on_aspect_ratio(&mut self, conn: ConnectionId, payload: &[u8]) -> bool {
        match NetworkReader::new(payload).read_f32() {
            Ok(ratio) => {
                self.x_screen_edges
                    .insert(conn, scp173::x_screen_edge(ratio));
                true
            }
            Err(_) => false,
        }
    }

    pub fn role(&self, conn: ConnectionId) -> Option<PlayerRole> {
        self.roles.get(&conn).copied()
    }

    pub fn on_player_added(&mut self, conn: ConnectionId) {
        self.roles.insert(conn, PlayerRole::default());
        self.order.push(conn);
        self.pending_pack.push(conn);
        self.pending_firearm_sync.push(conn);
    }

    /// `SpectatorNetworking.SpectatedNetIdSyncMessage`: apply the observer's selected target.
    pub fn on_spectated_net_id(
        &mut self,
        conn: ConnectionId,
        payload: &[u8],
        players: &Players,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        if !server.is_ready(conn) {
            return true;
        }
        let Ok(net_id) = spectating::Spectating::read_target(payload) else {
            return false;
        };
        let Some(observer_role) = self.roles.get(&conn).copied() else {
            return true;
        };
        let target_conn = self.order.iter().copied().find(|&target| {
            players
                .get(target)
                .is_some_and(|handle| handle.net_id == net_id)
        });
        // The Rust role model has no SpectatableVisibilityManager yet. Living role modules
        // implement ISpectatableRole; unknown net ids remain accepted, as in the game handler.
        let target_allowed = if net_id == 0 {
            None
        } else {
            target_conn.map(|target| {
                self.roles
                    .get(&target)
                    .is_some_and(|r| crate::roles::is_spectatable(r.role))
            })
        };
        let previous = self.spectating.target_of(conn);
        let accepted = self
            .spectating
            .set_target(conn, observer_role, net_id, target_allowed)
            .unwrap_or(false);
        if accepted
            && previous != Some(net_id)
            && let Some(target_conn) = target_conn
            && self
                .roles
                .get(&target_conn)
                .is_some_and(|r| crate::roles::is_spectatable(r.role))
        {
            self.send_stats(target_conn, players, server, now);
        }
        // A valid but disallowed selection is ignored by the native message handler.
        true
    }

    /// Enables inventories: role changes grant loadouts.
    pub fn set_inventories(&mut self, inventories: Inventories) {
        self.medicines.configs = inventories.medicine_configs();
        self.scp1576.configure(inventories.scp1576_use_time());
        self.inventories = Some(inventories);
    }

    pub fn configure_waves(&mut self, enabled: [bool; 4], size: [f32; 2]) {
        self.waves.configure(enabled, size);
    }

    pub fn inventories(&self) -> Option<&Inventories> {
        self.inventories.as_ref()
    }

    pub fn inventories_mut(&mut self) -> Option<&mut Inventories> {
        self.inventories.as_mut()
    }

    pub fn register_pickup(&mut self, world: &World, net_id: u32, template: &ObjectTemplate) {
        self.searches.register(world, net_id, template);
    }

    /// `ItemDistributor.SpawnPickup` of a distributed item: a new serial (with the item's
    /// initial state, e.g. a firearm's full magazine), its pickup model at the pose. Needs the
    /// inventories and the pickup templates.
    pub fn place_pickup(
        &mut self,
        pickup: &sl_mapgen::pickups::SpawnedPickup,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Result<u32, String> {
        let (template, _) = self
            .searches
            .template(pickup.item_type)
            .cloned()
            .ok_or_else(|| format!("no pickup template for item {}", pickup.item_type))?;
        let inv = self.inventories.as_mut().ok_or("no item data")?;
        let serial = inv.next_serial();
        inv.distribute_pickup(serial, pickup.item_type);
        let mut object = crate::pickups::instantiate_pickup(
            &self.schema,
            &template,
            pickup,
            serial,
            &self.waypoints,
        )
        .map_err(|e| e.to_string())?;
        inv.apply_pickup_state(&self.schema, &template, &mut object, serial)
            .map_err(|e| e.to_string())?;
        let net_id = world.spawn(server, object, None, now);
        self.searches.register(world, net_id, &template);
        Ok(net_id)
    }

    pub fn lockers(&self) -> &Lockers {
        &self.lockers
    }

    pub fn lockers_mut(&mut self) -> &mut Lockers {
        &mut self.lockers
    }

    /// Whether a `CmdServerInteract` targets a locker.
    pub fn locker_handles(&self, net_id: u32) -> bool {
        self.lockers.handles(net_id)
    }

    /// A player uses a locker chamber; its first opening unlocks the items inside and spawns
    /// the ones held back.
    #[allow(clippy::too_many_arguments)]
    pub fn locker_interact(
        &mut self,
        conn: ConnectionId,
        net_id: u32,
        collider_id: u8,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> LockerInteraction {
        if !self.can_interact(conn) {
            return LockerInteraction::Ignored;
        }
        let role = self.roles.get(&conn).copied().unwrap_or_default();
        let player = crate::doors::Interactor {
            position: role.position,
            alive: role.is_alive(),
            permissions: self.door_permissions(conn),
            bypass: self.has_admin_flag(conn, crate::session::admin::admin_flag::BYPASS_MODE),
        };
        let result = self
            .lockers
            .interact(world, server, net_id, collider_id, player, now);
        if let LockerInteraction::Toggled { unlock, spawn, .. } = &result {
            for &pickup in unlock {
                self.searches.set_locked(world, pickup, false);
            }
            for p in spawn {
                if let Ok(id) = self.place_pickup(p, world, server, now)
                    && let sl_mapgen::pickups::PickupSource::Locker { locker, chamber } = p.source
                {
                    self.lockers.add_content(locker, chamber, id);
                }
            }
        }
        result
    }

    /// A door opened: a Micro-HID pedestal behind it releases its Micro-HID.
    pub fn on_door_opened(&mut self, door: u32, world: &mut World) {
        for pickup in self.lockers.on_door_opened(door) {
            self.searches.set_locked(world, pickup, false);
        }
    }

    pub fn add_pickup_template(
        &mut self,
        item_type: i32,
        template: ObjectTemplate,
        weight: Option<f32>,
    ) {
        self.searches.add_template(item_type, template, weight);
    }

    pub fn on_drop(
        &mut self,
        conn: ConnectionId,
        payload: &[u8],
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let mut r = NetworkReader::new(payload);
        let (Ok(serial), Ok(_try_throw)) = (r.read_u16(), r.read_bool()) else {
            return false;
        };
        if r.remaining() != 0 {
            return false;
        }
        let Some(role) = self.roles.get(&conn).copied() else {
            return true;
        };
        if !crate::roles::is_human(role.role) || !role.position.iter().all(|v| v.is_finite()) {
            return true;
        }
        if self
            .grenades
            .held
            .get(&conn)
            .is_some_and(|h| h.serial() == serial)
        {
            if self.release_primed_grenade(conn, players, world, server, now) {
                return true;
            }
            self.reset_throw(conn, players, world, server, now);
        }
        let Some(inv) = &mut self.inventories else {
            return true;
        };
        self.searches.drop_item(
            conn,
            serial,
            add(role.position, [0.0, 0.25, 0.0]),
            inv,
            players,
            world,
            server,
            now,
            &self.waypoints,
        );
        true
    }

    pub fn on_search(
        &mut self,
        conn: ConnectionId,
        id: u16,
        payload: &[u8],
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let Some(inv) = &self.inventories else {
            return true;
        };
        self.searches.on_message_with_custody(
            conn,
            id,
            payload,
            self.is_disarmed(conn),
            &self.roles,
            inv,
            world,
            server,
            now,
        )
    }

    pub fn on_drop_ammo(
        &mut self,
        conn: ConnectionId,
        payload: &[u8],
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let mut r = NetworkReader::new(payload);
        let (Ok(t), Ok(amount)) = (r.read_u8(), r.read_u16()) else {
            return false;
        };
        if r.remaining() != 0 {
            return false;
        }
        let Some(role) = self.roles.get(&conn) else {
            return true;
        };
        if !crate::roles::is_human(role.role) || !role.position.iter().all(|v| v.is_finite()) {
            return true;
        }
        if let Some(inv) = &mut self.inventories {
            self.searches.drop_ammo(
                conn,
                t as i32,
                amount,
                add(role.position, [0.0, 0.25, 0.0]),
                inv,
                players,
                world,
                server,
                now,
                &self.waypoints,
            );
        }
        true
    }

    pub fn on_item_state_message(&mut self, conn: ConnectionId, id: u16, payload: &[u8]) -> bool {
        if !self
            .roles
            .get(&conn)
            .is_some_and(|r| crate::roles::is_human(r.role))
        {
            return true;
        }
        let Some(inv) = &mut self.inventories else {
            return true;
        };
        if id == message_id(crate::item_states::RADIO_COMMAND) {
            inv.on_radio_command(conn, payload)
        } else {
            inv.on_light(conn, payload)
        }
    }

    pub fn on_voice_preferences(&mut self, conn: ConnectionId, payload: &[u8]) -> bool {
        let [flags] = payload else { return false };
        self.voice.set_flags(conn, *flags);
        true
    }

    /// `OverwatchSettingsController.ProcessMessage`: the overwatch window's voice settings.
    pub fn on_overwatch_settings(&mut self, conn: ConnectionId, payload: &[u8]) -> bool {
        let mut r = NetworkReader::new(payload);
        let (Ok(spatial), Ok(disabled), Ok(player_info), Ok(hitreg)) =
            (r.read_bool(), r.read_u32(), r.read_bool(), r.read_bool())
        else {
            return false;
        };
        if r.remaining() != 0 {
            return false;
        }
        // The two HUD flags feed the client's info and hitreg windows only;
        // `ServerHitRegEnabled` is never read by the server.
        let _ = (player_info, hitreg);
        // `hub.roleManager.CurrentRole is OverwatchRole { VoiceModule: OverwatchVoiceModule }`.
        if !self
            .roles
            .get(&conn)
            .is_some_and(|r| r.role == role::OVERWATCH)
        {
            return true;
        }
        self.voice.set_overwatch(conn, disabled, spatial);
        true
    }

    /// `VoiceTransceiver.ServerReceiveMessage`. Treat the Opus frame as opaque bytes.
    pub fn on_voice(
        &mut self,
        conn: ConnectionId,
        payload: &[u8],
        players: &Players,
        server: &mut MirrorServer,
        now: f64,
        verified: impl Fn(ConnectionId) -> bool,
    ) -> bool {
        let Some(frame) = voice::Frame::read(payload) else {
            return false;
        };
        let Some(channel) = frame.channel else {
            return true;
        };
        let Some((handle, speaker)) = players.get(conn).zip(self.roles.get(&conn)) else {
            return true;
        };
        let Some(role) = VoiceRole::for_role(speaker.role) else {
            return true;
        };
        if !server.is_ready(conn)
            || !verified(conn)
            || handle.player_id != frame.speaker
            || frame.opus.is_empty()
        {
            return true;
        }
        // VoiceTransceiver.ServerReceiveMessage: the rate limit runs before the channel and
        // mute checks.
        if !self.voice.check_rate_limit(conn, now) || self.is_muted(conn) {
            return true;
        }
        let radio_usable = self
            .inventories
            .as_ref()
            .is_some_and(|i| i.radio_usable(conn));
        let sent = {
            let ctx = voice::SendContext {
                has_radio: radio_usable,
                scp939: speaker.role == role::SCP_939,
                scp1576_receiver: self.scp1576.is_receiver(conn),
            };
            let Some(sent) = role.validate_send(channel, &ctx) else {
                return true;
            };
            sent
        };
        self.voice.set_channel(conn, sent, now);
        let summary = self.summary.as_ref().is_some_and(|s| s.end.showing());
        let round_started = self.round_started();
        // Intercom.CheckPerms(speaker) is the same for every listener.
        let intercom = self.intercom_permits(conn, speaker.position);
        // `speaker.roleManager.CurrentRole is SpectatorRole`: overwatch derives from it too.
        let speaker_is_spectator = matches!(
            VoiceRole::for_role(speaker.role),
            Some(VoiceRole::Spectator | VoiceRole::Overwatch)
        );
        let speaker_fpc = crate::roles::is_fpc(speaker.role);
        // `observer.GetCurrentZone() == FacilityZone.Surface` picks the visibility range.
        let speaker_on_surface = self.rooms.zone_at(speaker.position, self.physics.as_ref())
            == crate::zones::zone::SURFACE;
        let mut packets: HashMap<voice::Channel, Vec<u8>> = HashMap::new();
        for &target in &self.order {
            if target == conn
                || target == HOST_CONNECTION
                || !server.is_ready(target)
                || !verified(target)
            {
                continue;
            }
            let Some(listener) = self.roles.get(&target) else {
                continue;
            };
            let Some(role) = VoiceRole::for_role(listener.role) else {
                continue;
            };
            // `StandardScpVoiceModule.CheckProximity` of SCP-079 falls back to its camera,
            // which this server does not simulate: the drone hears no proximity.
            let proximity_visible = listener.role != role::SCP_079
                && voice::proximity_visible(
                    speaker_fpc,
                    crate::roles::is_fpc(listener.role),
                    speaker.position,
                    listener.position,
                    speaker_on_surface,
                );
            let ctx = voice::ReceiveContext {
                flags: self.voice.flags(target),
                round_started,
                summary,
                intercom,
                proximity_visible,
                scp1576_receiver: self.scp1576.is_receiver(target),
                speaker_is_spectator,
                overwatch_disabled: self.voice.overwatch_disabled(target),
                overwatch_spatial: self.voice.overwatch_spatial(target),
            };
            let Some(received) = role.receive(sent, &ctx) else {
                continue;
            };
            let packet = packets
                .entry(received)
                .or_insert_with(|| frame.pack(received));
            server.send_packed(target, packet, RELIABLE, now);
        }
        true
    }

    fn send_radio_positions(
        &self,
        players: &Players,
        server: &mut MirrorServer,
        ready_clients: &[(ConnectionId, String)],
        now: f64,
    ) {
        let Some(inv) = &self.inventories else { return };
        for conn in self
            .voice
            .radio_speakers(now)
            .filter(|c| inv.radio_usable(*c))
        {
            let Some((handle, fpc)) = players.get(conn).zip(self.fpc.get(&conn)) else {
                continue;
            };
            let packet = voice::radio_position(handle.player_id, fpc.position.waypoint);
            for &(target, _) in ready_clients {
                if server.is_ready(target) {
                    server.send_packed(target, &packet, RELIABLE, now);
                }
            }
        }
    }

    pub fn on_usable(
        &mut self,
        conn: ConnectionId,
        payload: &[u8],
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        if !self
            .roles
            .get(&conn)
            .is_some_and(|r| crate::roles::is_human(r.role))
        {
            return true;
        }
        let held = self.inventories.as_ref().and_then(|i| i.current(conn));
        if held.is_some_and(|(_, item)| item == crate::inventory::item::SCP1576) {
            return match self.scp1576.request(conn, payload, held, now) {
                Ok(None) => true,
                Ok(Some(crate::scp1576::Request::Start(serial))) => {
                    self.broadcast_use(serial, true, server, now);
                    true
                }
                Ok(Some(crate::scp1576::Request::Cooldown(serial, remaining))) => {
                    server.send_packed(
                        conn,
                        &crate::scp1576::cooldown_message(serial, remaining),
                        RELIABLE,
                        now,
                    );
                    true
                }
                Err(_) => false,
            };
        }
        let transition = match self.medicines.request(conn, payload, held, now) {
            Ok(t) => t,
            Err(_) => return false,
        };
        if let Some((serial, start)) = transition {
            if let Some(inv) = &mut self.inventories {
                inv.use_lock(serial, start.then_some(false));
            }
            self.broadcast_use(serial, start, server, now);
        }
        true
    }

    fn broadcast_use(&self, serial: u16, start: bool, server: &mut MirrorServer, now: f64) {
        let message = crate::medicines::status_message(serial, start);
        for &conn in &self.order {
            if conn != HOST_CONNECTION {
                server.send_packed(conn, &message, RELIABLE, now);
            }
        }
    }

    fn update_medicines(
        &mut self,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
        simulation_now: f64,
        simulation_dt: f32,
    ) {
        let held = self
            .roles
            .iter()
            .filter(|(_, r)| crate::roles::is_human(r.role))
            .filter_map(|(&c, _)| Some((c, self.inventories.as_ref()?.current(c)?)))
            .collect();
        // AhpStat.Update: processes decay (or wait out their sustain) every frame.
        let decaying: Vec<ConnectionId> = self
            .health
            .iter()
            .filter(|(_, h)| h.ahp.is_active())
            .map(|(&c, _)| c)
            .collect();
        for c in decaying {
            if let Some(h) = self.health.get_mut(&c) {
                h.ahp.update(simulation_dt);
                if h.ahp.synced() != h.ahp.sent {
                    self.send_health(c, players, server, now);
                }
            }
        }
        for event in self
            .medicines
            .advance_with_simulation(&held, now, simulation_now)
        {
            use crate::medicines::Event;
            let heal = match event {
                Event::Activated(c, s, item) => {
                    if let Some(inv) = &mut self.inventories {
                        inv.use_lock(s, Some(true));
                    }
                    self.effects.use_medicine(c, item, players, world);
                    if Self::cola_effect(item).is_some() {
                        self.activate_cola(c, item, players, world);
                    } else if item == crate::inventory::item::ADRENALINE {
                        self.effects.enable(
                            c,
                            Status::Invigorated,
                            8.0,
                            simulation_now,
                            players,
                            world,
                        );
                        // Sent with the next movement update.
                        if let Some(m) = self.motors.get_mut(&c) {
                            m.set_stamina(1.0);
                        }
                    }
                    let (instant, ahp) = self
                        .medicines
                        .configs
                        .get(&item)
                        .map_or((0.0, 0.0), |c| (c.instant_heal, c.ahp));
                    if ahp > 0.0
                        && let Some(h) = self.health.get_mut(&c)
                    {
                        h.ahp.add(ahp);
                        self.send_health(c, players, server, now);
                    }
                    (instant > 0.0).then_some((c, instant))
                }
                Event::Heal(c, hp) => Some((c, hp)),
                Event::Consume(c, s) => {
                    if let Some(inv) = &mut self.inventories {
                        inv.consume(c, s, players, world, server, now);
                    }
                    None
                }
                Event::Cancel(_, s) => {
                    if let Some(inv) = &mut self.inventories {
                        inv.use_lock(s, None);
                    }
                    self.broadcast_use(s, false, server, now);
                    None
                }
            };
            if let Some((c, hp)) = heal
                && let Some(h) = self.health.get_mut(&c)
            {
                h.health = (h.health + hp).min(h.max_health);
                self.send_health(c, players, server, now);
            }
        }
    }

    /// One `Scp1576Item` event: the effect at the end of the use, or the stop with its
    /// cooldown message.
    #[allow(clippy::too_many_arguments)]
    fn apply_scp1576_event(
        &mut self,
        event: crate::scp1576::Event,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
        simulation_now: f64,
    ) {
        match event {
            crate::scp1576::Event::Transmitting(conn) => {
                // `ServerOnUsingCompleted`: `Effect.ServerSetState(1, 32f)`.
                self.effects.set_state(
                    conn,
                    Status::Scp1576,
                    1,
                    crate::scp1576::EFFECT_DURATION,
                    simulation_now,
                    players,
                    world,
                );
            }
            crate::scp1576::Event::Stop(conn, serial) => {
                // `Scp1576Item.ServerStopTransmitting`.
                self.effects.disable(conn, Status::Scp1576, players, world);
                self.scp1576.start_cooldown(serial, now);
                self.broadcast_use(serial, false, server, now);
                if conn != HOST_CONNECTION && server.is_ready(conn) {
                    server.send_packed(
                        conn,
                        &crate::scp1576::cooldown_message(serial, crate::scp1576::USE_COOLDOWN),
                        RELIABLE,
                        now,
                    );
                }
            }
        }
    }

    /// `Scp1576Item.OnHolstered` when the item leaves the hands for good (role change, death):
    /// the running use stops with its cooldown message.
    fn reset_scp1576(
        &mut self,
        conn: ConnectionId,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        if let Some(event) = self.scp1576.reset(conn) {
            self.apply_scp1576_event(event, players, world, server, now, self.simulation_now);
        }
    }

    /// `Scp1576Item.Update` (`UsableItemsController.Update` plus `EquipUpdate`), the effect's
    /// intensity and `Scp1576Item.RevalidateReceivers`, every frame.
    fn update_scp1576(
        &mut self,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
        simulation_now: f64,
    ) {
        let held: HashMap<ConnectionId, (u16, i32)> = self
            .order
            .iter()
            .filter_map(|&c| Some((c, self.inventories.as_ref()?.current(c)?)))
            .collect();
        for event in self.scp1576.advance(&held, now) {
            self.apply_scp1576_event(event, players, world, server, now, simulation_now);
        }
        // `Scp1576.OnEffectUpdate`: the intensity is the truncated TimeLeft.
        self.effects
            .follow_remaining_time(Status::Scp1576, simulation_now, players, world);
        let mut hubs = Vec::with_capacity(self.order.len());
        for &conn in &self.order {
            let Some(role) = self.roles.get(&conn) else {
                continue;
            };
            hubs.push(crate::scp1576::Hub {
                conn,
                alive: role.is_alive(),
                fpc: crate::roles::is_fpc(role.role),
                position: role.position,
                transmitting: self.effects.active(conn, Status::Scp1576, simulation_now),
            });
        }
        self.scp1576.revalidate(&hubs);
    }

    /// `server_tickrate`: positions go out at this rate, between 10 and 60 per second.
    pub fn set_tickrate(&mut self, tickrate: u32) {
        self.send_rate = 1.0 / tickrate.clamp(10, 60) as f64;
    }

    /// The message id of `ScpSpawnPreferences.SpawnPreferences`.
    pub fn preferences_id(&self) -> u16 {
        self.preferences_id
    }

    /// `ScpSpawnPreferences.OnMessageReceived`.
    pub fn on_preferences(&mut self, conn: ConnectionId, payload: &[u8]) -> bool {
        match Preferences::read(payload) {
            Some(p) => {
                self.preferences.insert(conn, p);
                true
            }
            None => false,
        }
    }

    /// The message id of a player's own movement.
    pub fn fpc_from_client_id(&self) -> u16 {
        self.fpc_from_client_id
    }

    /// `FpcFromClientMessage.ProcessMessage`: the player's own movement. With a motor the
    /// requested state and position wait for `update_movement`; the rotation applies now.
    pub fn on_fpc_from_client(&mut self, conn: ConnectionId, payload: &[u8]) -> bool {
        let Some(state) = self.fpc.get_mut(&conn) else {
            return true;
        };
        let Ok(data) = SyncData::read(&mut NetworkReader::new(payload)) else {
            return false;
        };
        if let Some(motor) = self.motors.get_mut(&conn) {
            motor.receive(data.movement_state, data.position, data.custom);
            if let Some((h, v)) = data.rotation {
                state.rot_h = h;
                state.rot_v = v;
            }
            return true;
        }
        data.apply(state);
        if data.position.is_some() {
            let world = self.waypoints.world(&state.position);
            if let Some(r) = self.roles.get_mut(&conn) {
                r.position = world;
            }
            self.record_position(conn, world, self.last_update.unwrap_or(0.0));
        }
        true
    }

    fn record_position(&mut self, conn: ConnectionId, position: Vec3, now: f64) {
        let h = self.history.entry(conn).or_default();
        h.push_back((now, position));
        while h.front().is_some_and(|(t, _)| *t < now - HISTORY_SECONDS) && h.len() > 2 {
            h.pop_front();
        }
    }

    /// `FpcBacktracker`: where a player has been over the last `seconds`.
    fn recent_bounds(&self, conn: ConnectionId, position: Vec3, seconds: f64, now: f64) -> Bounds {
        let mut b = Bounds::point(position);
        if let Some(h) = self.history.get(&conn) {
            for (t, p) in h {
                if *t >= now - seconds {
                    b.encapsulate(*p);
                }
            }
        }
        b
    }

    /// The velocity from the last two positions.
    fn velocity(&self, conn: ConnectionId) -> Vec3 {
        let Some(h) = self.history.get(&conn) else {
            return [0.0; 3];
        };
        let n = h.len();
        if n < 2 {
            return [0.0; 3];
        }
        let ((t0, p0), (t1, p1)) = (h[n - 2], h[n - 1]);
        let dt = (t1 - t0) as f32;
        if dt <= 0.0 || dt > 0.5 {
            return [0.0; 3];
        }
        scale(sub(p1, p0), 1.0 / dt)
    }

    pub fn on_disconnected(&mut self, conn: ConnectionId, net_id: Option<u32>) {
        self.facility.forget(conn);
        if let Some(net_id) = net_id {
            self.spectating.on_disconnected(conn, net_id);
        }
        self.disarming.forget(conn);
        self.searches.forget(conn);
        self.medicines.reset(conn);
        self.scp1576.reset(conn);
        self.effects.forget(conn);
        self.rooms.forget(conn);
        self.grenades.held.remove(&conn);
        self.voice.on_disconnected(conn);
        if let Some(inv) = &mut self.inventories {
            inv.on_disconnected(conn);
        }
        if let Some(p) = &self.scp173_params {
            let now = self.last_update.unwrap_or(0.0);
            for (owner, s) in &mut self.scp173 {
                for a in s.on_player_removed(p, conn, now) {
                    self.pending_actions.push((*owner, a));
                }
            }
        }
        self.scp173.remove(&conn);
        self.pending_actions.retain(|(c, _)| *c != conn);
        self.history.remove(&conn);
        self.x_screen_edges.remove(&conn);
        self.nicknames.remove(&conn);
        self.admin_flags.remove(&conn);
        self.mute_flags.remove(&conn);
        self.remove_intercom_override(conn);
        self.noclip_permitted.remove(&conn);
        self.death_screens.remove(&conn);
        self.health.remove(&conn);
        self.pending_firearm_sync.retain(|c| *c != conn);
        self.fpc.remove(&conn);
        self.motors.remove(&conn);
        self.sent.retain(|(r, t), _| *r != conn && *t != conn);
        self.roles.remove(&conn);
        self.role_started_at.remove(&conn);
        self.previous_wave.remove(&conn);
        self.scp_damage_steps.remove(&conn);
        self.preferences.remove(&conn);
        self.pending_stats.retain(|c| *c != conn);
        self.order.retain(|c| *c != conn);
        self.pending_pack.retain(|c| *c != conn);
    }

    /// `ForceRoundStart` (the `forcestart` command).
    pub fn force_start(&mut self, world: &mut World) -> bool {
        match self.round.force_start() {
            Some(RoundEvent::Timer(t)) => {
                self.set_timer(world, t);
                true
            }
            _ => false,
        }
    }

    fn set_timer(&mut self, world: &mut World, value: i16) {
        let Some((net_id, template)) = &self.round_start else {
            return;
        };
        if let Some(object) = world.get_mut(*net_id) {
            let _ = set_sync_var(
                &self.schema,
                template,
                object,
                ROUND_START,
                "Timer",
                json!(value),
            );
        }
    }

    /// A player became a ready client (authenticated, or joined in offline mode):
    /// `RoleAssigner.CheckLateJoin`.
    pub fn on_ready_client(
        &mut self,
        conn: ConnectionId,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Option<Log> {
        self.send_wave_state(conn, server, None, now);
        let started = self.started_at?;
        if self.roles.get(&conn).is_some_and(PlayerRole::is_alive) {
            return None;
        }
        // Late joiners within late_join_time get the next human role; nobody does by default.
        let r = if self.summary.as_ref().is_none_or(|s| s.end.playing())
            && now - started <= self.config.late_join_time
        {
            role::CLASS_D
        } else {
            role::SPECTATOR
        };
        self.set_role(
            conn,
            r,
            players,
            world,
            server,
            now,
            &mut rand::thread_rng(),
        );
        if r != role::SPECTATOR {
            self.record_round_spawn(conn);
        }
        Some(format!("connection {conn} joined late: role {r}"))
    }

    /// Attach the Facility's `RoundSummary` scene identity.
    pub fn set_round_summary(&mut self, net_id: u32, template: ObjectTemplate, now: f64) {
        self.summary = Some(RoundSummary {
            net_id,
            template,
            end: RoundEnd::new(now),
        });
    }

    /// Set the native static `RoundSummary.RoundLock` flag; it does not cancel an active ending.
    pub fn set_round_locked(&mut self, locked: bool) -> bool {
        let Some(summary) = &mut self.summary else {
            return false;
        };
        summary.end.set_locked(locked);
        true
    }

    /// `RoundSummary.CancelRoundEnding` (separate from the static `RoundLock` flag).
    pub fn cancel_round_ending(
        &mut self,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let Some(summary) = &mut self.summary else {
            return false;
        };
        if !summary.end.cancel_round_ending() {
            return false;
        }
        if let Some(component_index) = summary.template.behaviour_index(round_end::COMPONENT) {
            for signature in [round_end::HIDE, round_end::UNDIM] {
                world.send_rpc(
                    server,
                    RemoteCall {
                        net_id: summary.net_id,
                        component_index: component_index as u8,
                        function_hash: function_hash(signature),
                        payload: Vec::new(),
                    },
                    true,
                    RELIABLE,
                    now,
                );
            }
        }
        true
    }

    /// Set `RoundSummary.ExtraTargets`, the native extra living faction target count.
    pub fn set_extra_round_targets(&mut self, count: i32, world: &mut World) -> bool {
        let Some(summary) = &mut self.summary else {
            return false;
        };
        summary.end.set_extra_targets(count);
        if let Some(object) = world.get_mut(summary.net_id) {
            let _ = set_sync_var(
                &self.schema,
                &summary.template,
                object,
                round_end::COMPONENT,
                "_extraTargets",
                json!(summary.end.extra_targets()),
            );
        }
        true
    }

    pub fn take_restart_request(&mut self) -> bool {
        std::mem::take(&mut self.restart_requested)
    }

    /// Round role history and SCP tickets belong to the server, not to the Facility scene.
    pub fn carry_role_history(&mut self, previous: &mut Self) {
        self.assigner = std::mem::take(&mut previous.assigner);
    }

    fn record_round_spawn(&mut self, conn: ConnectionId) {
        let team = self.team_of(conn) as u8;
        if let Some(summary) = &mut self.summary {
            summary.end.starting.add_start_role(team);
        }
    }

    fn sync_round_target_count(&self, world: &mut World) {
        let Some(summary) = &self.summary else {
            return;
        };
        let mut class_list = ClassList::default();
        for (&conn, state) in &self.roles {
            class_list.add(state.role, self.team_of(conn) as u8);
        }
        if let Some(object) = world.get_mut(summary.net_id) {
            let _ = set_sync_var(
                &self.schema,
                &summary.template,
                object,
                round_end::COMPONENT,
                "_targetCount",
                json!(class_list.targets()),
            );
        }
    }

    fn update_escapes(
        &mut self,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        ready_clients: &[(ConnectionId, String)],
        now: f64,
    ) -> Vec<Log> {
        if self.summary.as_ref().is_some_and(|s| !s.end.playing()) {
            return Vec::new();
        }
        let mut logs = Vec::new();
        for &(conn, _) in ready_clients {
            let Some((state, started)) = self.roles.get(&conn).zip(self.role_started_at.get(&conn))
            else {
                continue;
            };
            let alive_time = now - started;
            let Some(scenario) = Scenario::for_player(state.role, state.position, alive_time)
                .and_then(|s| {
                    s.restrained(
                        self.is_disarmed(conn),
                        self.config.cuffed_escape_changes_team,
                    )
                })
            else {
                continue;
            };
            server.send_packed(conn, &scenario.message(alive_time), RELIABLE, now);
            if let Some(summary) = &mut self.summary {
                match scenario {
                    Scenario::ClassD => summary.end.escaped_class_ds += 1,
                    Scenario::Scientist => summary.end.escaped_scientists += 1,
                    Scenario::CuffedClassD | Scenario::CuffedScientist => {}
                }
            }
            let role = scenario.new_role();
            // EscapeObjective: the footprint reports negative time; the wave timer advances positively.
            let (wave, time) = match scenario {
                Scenario::ClassD => (Wave::Chaos, -20.0),
                Scenario::Scientist => (Wave::Ntf, -30.0),
                Scenario::CuffedClassD => (Wave::Ntf, -10.0),
                Scenario::CuffedScientist => (Wave::Chaos, -20.0),
            };
            self.waves.reward(wave, -time, 5.0);
            if let Some(actor) = self.objective_hub(conn) {
                self.send_objective(
                    crate::objectives::Completion::Escape {
                        actor: crate::objectives::HubFootprint::new(actor.nickname, role),
                        influence: 5.0,
                        time: time as f32,
                    },
                    server,
                    now,
                );
            }
            self.change_role(
                conn,
                role,
                players,
                world,
                server,
                now,
                &mut rand::thread_rng(),
                self.config.keep_items_after_escaping,
            );
            logs.push(format!(
                "connection {conn} escaped as {scenario:?}, now {}",
                role_name(role)
            ));
        }
        logs
    }

    /// Queue a primary wave from the server console, with the normal animation and token cost.
    pub fn force_wave(&mut self, wave: Wave) -> bool {
        self.summary.as_ref().is_none_or(|s| s.end.playing()) && self.waves.request(wave)
    }

    fn send_wave_state(
        &self,
        conn: ConnectionId,
        server: &mut MirrorServer,
        event: Option<respawn::Event>,
        now: f64,
    ) {
        for wave in Wave::ALL {
            for packet in self.waves.packets(wave, event, now) {
                server.send_packed(conn, &packet, RELIABLE, now);
            }
        }
    }

    fn update_waves(
        &mut self,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        ready_clients: &[(ConnectionId, String)],
        now: f64,
    ) -> Option<Log> {
        if self.summary.as_ref().is_some_and(|s| !s.end.playing()) {
            return None;
        }
        let spectators: Vec<_> = ready_clients
            .iter()
            .filter_map(|(c, _)| {
                self.roles
                    .get(c)
                    .is_some_and(|r| r.role == role::SPECTATOR)
                    .then_some(*c)
            })
            .collect();
        let event = self.waves.advance(now, !spectators.is_empty());
        let log = match event {
            Some(respawn::Event::Trigger(wave)) => {
                self.deadman.on_wave_spawned(wave.is_mini());
                Some(format!("{wave:?} reinforcement wave incoming"))
            }
            Some(respawn::Event::Spawn(wave)) => {
                let mut rng = rand::thread_rng();
                let mut ranked: Vec<_> = spectators
                    .into_iter()
                    .map(|c| {
                        // WaveSpawner.CalculatePriority: 15 seconds per point, 3 for prior faction.
                        let active = self.role_started_at.get(&c).map_or(0.0, |t| now - t);
                        let same_team = if self.previous_wave.get(&c) == Some(&wave.primary()) {
                            3.0
                        } else {
                            0.0
                        };
                        (c, active / 15.0 + same_team + rng.gen_range(0.0..0.25))
                    })
                    .collect();
                ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
                ranked.truncate(self.waves.capacity(wave, self.order.len()));
                ranked.shuffle(&mut rng);
                let count = ranked.len();
                if count > 0
                    && wave.primary() == Wave::Ntf
                    && let Some(packet) = self.unit_names.add(&mut rng)
                {
                    for &conn in &self.order {
                        if server.is_ready(conn) {
                            server.send_packed(conn, &packet, RELIABLE, now);
                        }
                    }
                }
                for ((conn, _), role) in ranked.into_iter().zip(wave.roles(count)) {
                    self.set_role(conn, role, players, world, server, now, &mut rng);
                }
                if count > 0 {
                    let scps = self
                        .roles
                        .values()
                        .filter(|r| {
                            self.spawnpoints.team(r.role as i32) == Some(team::SCPS as i32)
                                && r.role != role::SCP_049_2
                        })
                        .count();
                    let callsign = self.unit_names.current_name();
                    let packet =
                        crate::announcements::wave_packet(wave, callsign.as_deref(), scps, count);
                    for &(conn, _) in ready_clients {
                        server.send_packed(conn, &packet, RELIABLE, now);
                    }
                }
                self.waves.complete_spawn_with_spectators(
                    wave,
                    count,
                    ready_clients
                        .iter()
                        .filter(|(c, _)| {
                            self.roles.get(c).is_some_and(|r| r.role == role::SPECTATOR)
                        })
                        .count(),
                );
                Some(format!(
                    "{wave:?} reinforcement wave spawned {count} players"
                ))
            }
            None => None,
        };
        if self.waves.take_dirty() || event.is_some() {
            for &(c, _) in ready_clients {
                self.send_wave_state(c, server, event, now);
            }
        }
        log
    }

    fn update_round_end(
        &mut self,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Option<Log> {
        let due = self.summary.as_mut()?.end.check_due(now);
        let mut log = None;
        if due {
            let mut finish = ClassList::default();
            for (&conn, state) in &self.roles {
                finish.add(state.role, self.team_of(conn) as u8);
            }
            finish.set_warhead_kills(
                self.warhead
                    .as_ref()
                    .and_then(crate::warhead::Warhead::kills)
                    .unwrap_or(-1),
            );
            let summary = self.summary.as_mut()?;
            if let Some(object) = world.get_mut(summary.net_id) {
                for (name, value) in [
                    ("_targetCount", finish.targets()),
                    ("_extraTargets", summary.end.extra_targets()),
                ] {
                    let _ = set_sync_var(
                        &self.schema,
                        &summary.template,
                        object,
                        round_end::COMPONENT,
                        name,
                        json!(value),
                    );
                }
            }
            let connections = self.order.len() - 1; // the host is not a player
            if let Some(started_at) = self.started_at
                && (self.config.end_round_on_one_player || connections >= 2)
                && let Some(winner) = summary.end.try_finish(
                    finish,
                    started_at,
                    self.config.auto_round_restart_time,
                    now,
                )
            {
                log = Some(format!("round finished: {winner:?}"));
            }
        }
        let summary = self.summary.as_mut()?;
        let (signature, payload) = match summary.end.advance(now) {
            Some(round_end::Action::Show(summary)) => (round_end::SHOW, summary.payload()),
            Some(round_end::Action::Dim) => (round_end::DIM, Vec::new()),
            Some(round_end::Action::Restart) => {
                self.restart_requested = true;
                return log;
            }
            None => return log,
        };
        if let Some(component_index) = summary.template.behaviour_index(round_end::COMPONENT) {
            world.send_rpc(
                server,
                RemoteCall {
                    net_id: summary.net_id,
                    component_index: component_index as u8,
                    function_hash: function_hash(signature),
                    payload,
                },
                true,
                RELIABLE,
                now,
            );
        }
        log
    }

    /// `TickingEffectBase.OnEffectUpdate`: every effect whose tick is due, dispatched to the
    /// code that owns it.
    fn update_effect_ticks(
        &mut self,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
        simulation_now: f64,
    ) {
        for (conn, effect, ticks) in self.effects.take_ticks(simulation_now) {
            match effect {
                Status::Decontaminating => {
                    // Decontaminating.OnTick: a tenth of the max health, 5 more every tick.
                    let Some(max) = self.health.get(&conn).map(|h| h.max_health) else {
                        continue;
                    };
                    let damage = max / 10.0 + 5.0 * ticks as f32;
                    let handler = DamageHandler::universal(damage, translation::DECONTAMINATION);
                    self.deal_damage(conn, handler, None, players, world, server, now);
                }
                Status::Scp207 | Status::AntiScp207 => {
                    self.cola_tick(conn, effect, players, world, server, now);
                }
                _ => {}
            }
        }
    }

    /// The frame update: role packs for players who just started, and the lobby.
    /// `ready_clients` are the eligible players with their user ids, in join order.
    pub fn update(
        &mut self,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        ready_clients: &[(ConnectionId, String)],
        now: f64,
    ) -> Vec<Log> {
        let dt = self
            .last_update
            .map_or(0.0, |previous| (now - previous).max(0.0));
        self.update_with_simulation(players, world, server, ready_clients, now, now, dt)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_with_simulation(
        &mut self,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        ready_clients: &[(ConnectionId, String)],
        now: f64,
        simulation_now: f64,
        simulation_dt: f64,
    ) -> Vec<Log> {
        self.simulation_now = simulation_now;
        let wall_dt = self
            .last_update
            .map_or(0.0, |previous| (now - previous).max(0.0)) as f32;
        let mut logs = Vec::new();
        for conn in std::mem::take(&mut self.pending_pack) {
            self.sync_deadman_to(conn, server, now);
            self.send_role_pack(conn, players, server, now);
        }
        for conn in std::mem::take(&mut self.pending_firearm_sync) {
            self.send_firearm_sync(conn, server, now);
            server.send_packed(conn, &self.disarming.snapshot(players), RELIABLE, now);
            if let Some(inv) = &self.inventories {
                for message in inv.radio_snapshots(players) {
                    server.send_packed(conn, &message, RELIABLE, now);
                }
                for (_, message) in inv.armor_snapshots(players) {
                    server.send_packed(conn, &message, RELIABLE, now);
                }
            }
        }
        self.facility
            .update(&self.schema, world, simulation_dt as f32);
        self.update_intercom(world, server, now);
        self.update_workstations(world, wall_dt);
        self.update_tesla(players, world, server, now, simulation_dt as f32);
        self.update_disarming(players, world, server, now);
        self.update_generators(world, server, now, simulation_dt as f32);
        if let Some(inv) = &mut self.inventories {
            self.searches.update(
                &self.roles,
                inv,
                players,
                world,
                server,
                now,
                &self.waypoints,
            );
            inv.update_with_transmitters(now, self.voice.radio_speakers(now));
        }
        for (conn, item_type) in self.searches.take_objective_pickups() {
            self.record_scp_pickup_objective(conn, item_type, server, now);
        }
        self.effects.advance(simulation_now, players, world);
        logs.extend(self.update_decontamination(players, world, server, now, simulation_now));
        self.update_effect_ticks(players, world, server, now, simulation_now);
        logs.extend(self.update_warhead(players, world, server, now));
        self.update_medicines(
            players,
            world,
            server,
            now,
            simulation_now,
            simulation_dt as f32,
        );
        self.update_scp1576(players, world, server, now, simulation_now);
        self.update_cola(players, world, server, now, simulation_now);
        let wall_dt = self
            .last_update
            .map_or(0.0, |previous| (now - previous).max(0.0));
        let simulation_scale = if wall_dt > 0.0 {
            (simulation_dt / wall_dt).clamp(0.0, 1.0) as f32
        } else {
            1.0
        };
        self.update_grenades(players, world, server, now, simulation_scale);
        logs.extend(self.process_firearms(players, world, server, now));
        for conn in std::mem::take(&mut self.pending_stats) {
            self.send_stats(conn, players, server, now);
        }
        let dt = self.last_update.map_or(0.0, |t| (now - t).max(0.0)) as f32;
        self.update_movement(players, world, server, dt, now);
        let tick = self.distribute_positions(players, server, ready_clients, now);
        for (owner, a) in std::mem::take(&mut self.pending_actions) {
            logs.extend(self.run_action(owner, a, players, world, server, now));
        }
        if tick {
            self.send_radio_positions(players, server, ready_clients, now);
            logs.extend(self.update_abilities(players, world, server, now));
            logs.extend(self.update_escapes(players, world, server, ready_clients, now));
        }
        for event in self.round.update(now, ready_clients.len()) {
            match event {
                RoundEvent::Timer(t) => self.set_timer(world, t),
                RoundEvent::Started => {
                    logs.extend(self.start_round(players, world, server, ready_clients, now))
                }
            }
        }
        logs.extend(self.update_round_end(world, server, now));
        logs.extend(self.update_waves(players, world, server, ready_clients, now));
        logs.extend(self.update_deadman(players, world, server, now, simulation_dt));
        logs
    }

    /// `FpcServerPositionDistributor.LateUpdate`: every verified player gets the movement of
    /// every other first person player, as a delta from what it got last time.
    fn distribute_positions(
        &mut self,
        players: &Players,
        server: &mut MirrorServer,
        ready_clients: &[(ConnectionId, String)],
        now: f64,
    ) -> bool {
        let dt = self.last_update.map_or(0.0, |t| now - t);
        self.last_update = Some(now);
        self.send_cooldown += dt;
        if self.send_cooldown < self.send_rate {
            return false;
        }
        self.send_cooldown -= self.send_rate;
        for &(receiver, _) in ready_clients {
            let mut entries = Vec::new();
            for &target in &self.order {
                if target == HOST_CONNECTION || target == receiver {
                    continue;
                }
                let (Some(state), Some(handle)) = (self.fpc.get(&target), players.get(target))
                else {
                    continue;
                };
                let prev = self
                    .sent
                    .insert((receiver, target), *state)
                    .unwrap_or_default();
                entries.push((handle.player_id, SyncData::delta(&prev, state)));
            }
            let mut w = NetworkWriter::new();
            write_positions(&mut w, &entries);
            server.send_packed(
                receiver,
                &pack(self.fpc_position_id, w.as_bytes()),
                RELIABLE,
                now,
            );
        }
        true
    }

    fn start_round(
        &mut self,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        ready_clients: &[(ConnectionId, String)],
        now: f64,
    ) -> Vec<Log> {
        let mut logs = vec!["the round has started".to_owned()];
        self.started_at = Some(now);
        self.searches.reset_objectives();
        self.start_decontamination(world, now);
        self.waves.begin(now);
        // NetworkRoundStarted = true and RpcRoundStarted on the host's CharacterClassManager.
        if let Some(host) = players.host() {
            if let Some(object) = world.get_mut(host.net_id) {
                let _ = players
                    .factory
                    .set(object, CLASS_MANAGER, "RoundStarted", json!(true));
            }
            if let Some(component) = players.factory.component_index(CLASS_MANAGER) {
                let call = RemoteCall {
                    net_id: host.net_id,
                    component_index: component,
                    function_hash: function_hash(RPC_ROUND_STARTED),
                    payload: Vec::new(),
                };
                world.send_rpc(server, call, true, RELIABLE, now);
            }
        }
        // RoleAssigner.OnRoundStarted, for players without a living role.
        let eligible: Vec<&(ConnectionId, String)> = ready_clients
            .iter()
            .filter(|(c, _)| !self.roles.get(c).is_some_and(PlayerRole::is_alive))
            .collect();
        let users: Vec<(String, Option<Preferences>)> = eligible
            .iter()
            .map(|(c, u)| (u.clone(), self.preferences.get(c).cloned()))
            .collect();
        let mut rng = rand::thread_rng();
        let assignment = self.assigner.assign(
            &users,
            &self.config.team_queue,
            self.config.allow_scp_overflow,
            &mut rng,
        );
        for scp in &assignment.unserved_scps {
            logs.push(format!(
                "{} was picked but is not ported yet; its player spawns as a human",
                role_name(*scp)
            ));
        }
        self.scps_overflowing = assignment.scps_overflowing;
        for (index, r) in assignment.roles {
            let conn = eligible[index].0;
            self.set_role(conn, r, players, world, server, now, &mut rng);
            self.record_round_spawn(conn);
            logs.push(format!("connection {conn} spawned as role {r}"));
        }
        logs
    }

    /// `ServerSetRole`: the spawnpoint, then `SendNewRoleInfo` to every remote player.
    #[allow(clippy::too_many_arguments)]
    pub fn set_role(
        &mut self,
        conn: ConnectionId,
        r: i8,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
        rng: &mut impl Rng,
    ) {
        self.change_role(conn, r, players, world, server, now, rng, false);
    }

    #[allow(clippy::too_many_arguments)]
    fn change_role(
        &mut self,
        conn: ConnectionId,
        r: i8,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
        rng: &mut impl Rng,
        keep_escaped_items: bool,
    ) {
        self.facility.forget(conn);
        self.disarming.release(conn);
        self.searches.cancel(conn, world, server, now);
        self.reset_medicine(conn, players, world, server, now);
        self.reset_scp1576(conn, players, world, server, now);
        self.reset_throw(conn, players, world, server, now);
        self.effects.reset(conn, players, world);
        if r == role::SPECTATOR
            && let Some(wave) = Wave::for_team(self.team_of(conn) as u8)
        {
            self.previous_wave.insert(conn, wave);
        } else {
            self.previous_wave.remove(&conn);
        }
        self.scp_damage_steps.remove(&conn);
        let mut state = PlayerRole {
            role: r,
            unit_name_id: self.unit_names.current_id(),
            ..self.roles.get(&conn).copied().unwrap_or_default()
        };
        if let Some((position, yaw)) = self.spawnpoints.get(r as i32, rng) {
            state.position = position;
            state.yaw = yaw;
        }
        self.roles.insert(conn, state);
        self.sync_round_target_count(world);
        self.spectating
            .on_role_changed(conn, matches!(r, role::SPECTATOR | role::OVERWATCH));
        if let Some(target) = players.get(conn) {
            self.spectating
                .on_target_role_changed(target.net_id, state.is_alive());
        }
        self.voice.on_role_changed(conn);
        self.role_started_at.insert(conn, now);
        // Subroutines are reset with the old role and spawned with the new one.
        self.scp173.remove(&conn);
        if r == scp173::ROLE && self.scp173_params.is_some() {
            self.scp173.insert(conn, Scp173::spawn(now));
        }
        self.history.remove(&conn);
        if state.is_alive() {
            self.record_position(conn, state.position, now);
        }
        let death_screen = self.death_screens.remove(&conn);
        match self.spawn_health(&state) {
            Some(h) => {
                self.health.insert(conn, h);
            }
            None => {
                self.health.remove(&conn);
            }
        }
        // The movement module of the new role, at the spawnpoint; what others were sent about the
        // old one is forgotten (ResetPlayer).
        self.sent.retain(|(_, t), _| *t != conn);
        if state.is_alive() {
            let fpc = FpcState {
                position: self.waypoints.relative(state.position),
                rot_h: crate::roles::sync_horizontal(state.yaw),
                // CurrentVertical 0: InverseLerp(-88, 88, 0) * 65535, rounded.
                rot_v: 32768,
                ..Default::default()
            };
            self.fpc.insert(conn, fpc);
            self.motors
                .insert(conn, movement::Motor::new(r, &self.config.stamina, now));
        } else {
            self.fpc.remove(&conn);
            self.motors.remove(&conn);
        }
        let Some(target) = players.get(conn) else {
            return;
        };
        for &receiver in &self.order {
            if receiver == HOST_CONNECTION {
                continue;
            }
            let mut w = NetworkWriter::new();
            match &death_screen {
                // SpectatorRole.WritePrivateSpawnData with the damage handler of the death.
                Some(screen) if receiver == conn && state.role == role::SPECTATOR => {
                    w.write_u32(target.net_id)
                        .write_i8(state.role)
                        .write_bytes(screen);
                }
                _ => write_role_sync(
                    &mut w,
                    target.net_id,
                    &state,
                    receiver == conn,
                    &self.waypoints,
                ),
            }
            server.send_packed(
                receiver,
                &pack(self.role_sync_id, w.as_bytes()),
                RELIABLE,
                now,
            );
        }
        if r == role::SPECTATOR {
            self.send_wave_state(conn, server, None, now);
        }
        // InventoryItemProvider.RoleChanged: the new role's loadout.
        let dropped = if keep_escaped_items {
            self.drop_items_at(conn, state.position, players, world, server, now)
        } else {
            Vec::new()
        };
        if let Some(inventories) = &mut self.inventories {
            inventories.grant_loadout_with_reserve(
                conn,
                r,
                players,
                world,
                server,
                now,
                keep_escaped_items,
            );
            for net_id in dropped {
                self.searches.reclaim_after_escape(
                    conn,
                    net_id,
                    inventories,
                    players,
                    world,
                    server,
                    now,
                );
            }
        }
        // PlayerStats: ClassChanged marks every synced stat dirty; the next update sends them
        // (who may receive them is decided then, once every role of the round is set).
        if !self.pending_stats.contains(&conn) {
            self.pending_stats.push(conn);
        }
    }

    fn reset_medicine(
        &mut self,
        conn: ConnectionId,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        if let Some(serial) = self.medicines.reset(conn) {
            if let Some(inv) = &mut self.inventories
                && inv.take_use_lock(serial)
            {
                // Once the effects activate, Consumable.OnRemoved destroys its pickup.
                inv.consume(conn, serial, players, world, server, now);
            }
            self.broadcast_use(serial, false, server, now);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn drop_items_at(
        &mut self,
        conn: ConnectionId,
        position: Vec3,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Vec<u32> {
        self.release_primed_grenade(conn, players, world, server, now);
        self.reset_throw(conn, players, world, server, now);
        let Some(inv) = &mut self.inventories else {
            return Vec::new();
        };
        if !position.iter().all(|v| v.is_finite()) {
            return Vec::new();
        }
        inv.items(conn)
            .into_iter()
            .filter_map(|(serial, _)| {
                self.searches.drop_item(
                    conn,
                    serial,
                    add(position, [0.0, 0.25, 0.0]),
                    inv,
                    players,
                    world,
                    server,
                    now,
                    &self.waypoints,
                )
            })
            .collect()
    }

    /// `SubroutineMessage.ServerApplyTrigger`: an ability command from the role's owner. An error
    /// is a message that does not deserialize (Mirror disconnects for it).
    pub fn on_subroutine(
        &mut self,
        conn: ConnectionId,
        payload: &[u8],
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Result<Vec<Log>, ReadError> {
        let msg = SubroutineMessage::read(&mut NetworkReader::new(payload))?;
        let Some(state) = self.roles.get(&conn).copied() else {
            return Ok(Vec::new());
        };
        if msg.index == 0 || state.role != msg.role {
            return Ok(Vec::new());
        }
        let (Some(p), Some(mut s)) = (self.scp173_params.clone(), self.scp173.remove(&conn)) else {
            return Ok(Vec::new());
        };
        let me = self.me(conn, players, now);
        let viewers = self.viewers(conn, players, now);
        let result = s.on_command(
            &p,
            &self.context(now),
            msg.index,
            &msg.payload,
            &me,
            &viewers,
        );
        self.scp173.insert(conn, s);
        let mut logs = Vec::new();
        for a in result? {
            logs.extend(self.run_action(conn, a, players, world, server, now));
        }
        Ok(logs)
    }

    fn position_of(&self, conn: ConnectionId) -> Vec3 {
        self.roles.get(&conn).map_or([0.0; 3], |r| r.position)
    }

    fn me(&self, conn: ConnectionId, players: &Players, now: f64) -> Me {
        let position = self.position_of(conn);
        Me {
            player_id: players.get(conn).map_or(0, |h| h.player_id),
            position,
            recent: self.recent_bounds(conn, position, OWNER_BACKTRACKING, now),
        }
    }

    /// Every other player as abilities see them (`ReferenceHub.AllHubs` without the host).
    fn viewers(&self, except: ConnectionId, players: &Players, now: f64) -> Vec<Viewer> {
        let mut out = Vec::new();
        for &conn in &self.order {
            if conn == HOST_CONNECTION || conn == except {
                continue;
            }
            let (Some(state), Some(handle)) = (self.roles.get(&conn), players.get(conn)) else {
                continue;
            };
            let fpc = self.fpc.get(&conn);
            // Team.Dead for the non-playing roles.
            let team = if state.is_alive() {
                self.spawnpoints.team(state.role as i32).unwrap_or(6)
            } else {
                5
            };
            let stats = self.spawnpoints.stats(state.role as i32);
            let (radius, height) = stats.map_or((0.36, 1.8), |s| (s.radius, s.height));
            out.push(Viewer {
                conn,
                player_id: handle.player_id,
                team,
                fpc: fpc.is_some(),
                position: state.position,
                camera: self.camera(conn, state),
                x_screen_edge: self
                    .x_screen_edges
                    .get(&conn)
                    .copied()
                    .unwrap_or(DEFAULT_X_SCREEN_EDGE),
                recent: self.recent_bounds(conn, state.position, TARGET_BACKTRACKING, now),
                radius,
                height,
            });
        }
        out
    }

    fn camera(&self, conn: ConnectionId, state: &PlayerRole) -> Camera {
        let height = self
            .spawnpoints
            .stats(state.role as i32)
            .map_or(0.628, |s| s.camera_height());
        let (yaw, pitch) = self.fpc.get(&conn).map_or((state.yaw, 0.0), |f| {
            (
                f.rot_h as f32 / 65535.0 * 360.0,
                -88.0 + 176.0 * (f.rot_v as f32 / 65535.0),
            )
        });
        Camera {
            position: add(state.position, [0.0, height, 0.0]),
            yaw,
            pitch,
        }
    }

    /// Every SCP-173's frame update.
    fn update_abilities(
        &mut self,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Vec<Log> {
        let Some(p) = self.scp173_params.clone() else {
            return Vec::new();
        };
        let mut logs = Vec::new();
        let owners: Vec<ConnectionId> = self.scp173.keys().copied().collect();
        for conn in owners {
            let me = self.me(conn, players, now);
            let viewers = self.viewers(conn, players, now);
            let Some(mut s) = self.scp173.remove(&conn) else {
                continue;
            };
            let before = s.current_observers();
            let actions = s.update(&p, &self.context(now), &me, &viewers);
            let after = s.current_observers();
            self.scp173.insert(conn, s);
            if before != after {
                logs.push(format!("SCP-173 (connection {conn}) has {after} observers"));
            }
            for a in actions {
                logs.extend(self.run_action(conn, a, players, world, server, now));
            }
        }
        logs
    }

    #[allow(clippy::too_many_arguments)]
    fn send_subroutine(
        &self,
        owner: ConnectionId,
        index: u8,
        payload: Vec<u8>,
        to: &Recipients,
        players: &Players,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let (Some(handle), Some(state)) = (players.get(owner), self.roles.get(&owner)) else {
            return;
        };
        let msg = SubroutineMessage {
            index,
            target: handle.player_id,
            role: state.role,
            payload,
        };
        let mut w = NetworkWriter::new();
        msg.write(&mut w);
        let packed = pack(self.subroutine_id, w.as_bytes());
        for &receiver in &self.order {
            if receiver == HOST_CONNECTION {
                continue;
            }
            let send = match to {
                Recipients::All => true,
                Recipients::Only(list) => list.contains(&receiver),
                Recipients::Near { position, distance } => {
                    !self.fpc.contains_key(&receiver)
                        || sqr_distance(self.position_of(receiver), *position)
                            <= distance * distance
                }
            };
            if send {
                server.send_packed(receiver, &packed, RELIABLE, now);
            }
        }
    }

    fn run_action(
        &mut self,
        owner: ConnectionId,
        action: Action,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Vec<Log> {
        match action {
            Action::Rpc { index, payload, to } => {
                self.send_subroutine(owner, index, payload, &to, players, server, now);
                Vec::new()
            }
            Action::Teleport(position) => {
                self.teleport(owner, position, server, now);
                vec![format!("SCP-173 (connection {owner}) teleported")]
            }
            Action::Hitmarker => {
                let mut w = NetworkWriter::new();
                write_hitmarker(&mut w, 1.0);
                server.send_packed(owner, &pack(self.hitmarker_id, w.as_bytes()), RELIABLE, now);
                Vec::new()
            }
            Action::Kill(victim) => {
                let Some(attacker) = self.attacker(owner, players) else {
                    return Vec::new();
                };
                let kill = DamageHandler::scp_kill(attacker, translation::SCP173);
                if self.kill(victim, &kill, players, world, server, now) {
                    vec![format!(
                        "connection {victim} was killed by {} (connection {owner})",
                        role_name(kill.attacker_role().unwrap_or(role::NONE))
                    )]
                } else {
                    Vec::new()
                }
            }
        }
    }

    fn attacker(&self, conn: ConnectionId, players: &Players) -> Option<Attacker> {
        let handle = players.get(conn)?;
        Some(Attacker {
            net_id: handle.net_id,
            player_id: handle.player_id,
            nickname: self.nicknames.get(&conn).cloned().unwrap_or_default(),
            role: self.roles.get(&conn)?.role,
        })
    }

    /// `PlayerStats.DealDamage` with an instant kill, then `KillPlayer`: the ragdoll, the
    /// inventory dropped as pickups, and the spectator role with the death screen.
    pub fn kill(
        &mut self,
        victim: ConnectionId,
        kill: &DamageHandler,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let (Some(state), Some(handle)) = (self.roles.get(&victim).copied(), players.get(victim))
        else {
            return false;
        };
        if !state.is_alive() {
            return false;
        }
        if let Some(wave) = Wave::for_team(self.team_of(victim) as u8) {
            self.waves.on_death(wave);
        }
        self.record_kill_objective(victim, kill, world, server, now);
        if kill
            .attacker_role()
            .and_then(|r| self.spawnpoints.team(r as i32))
            == Some(team::SCPS as i32)
            && let Some(summary) = &mut self.summary
        {
            summary.end.scp_kills += 1;
        }
        let dead = DeadPlayer {
            conn: victim,
            player_id: handle.player_id,
            role: state.role,
            nickname: self.nicknames.get(&victim).cloned().unwrap_or_default(),
            position: state.position,
            yaw: self
                .fpc
                .get(&victim)
                .map_or(state.yaw, |f| f.rot_h as f32 / 65535.0 * 360.0),
            velocity: self.velocity(victim),
        };
        if let Some(net_id) = self
            .ragdolls
            .spawn(world, server, &self.waypoints, &dead, kill, now)
        {
            self.ragdolls_alive.push((net_id, now));
        }
        self.reset_medicine(victim, players, world, server, now);
        self.reset_scp1576(victim, players, world, server, now);
        if let Some(inv) = &mut self.inventories
            && state.position.iter().all(|v| v.is_finite())
        {
            let position = add(state.position, [0.0, 0.25, 0.0]);
            for (item, amount) in inv.ammo_entries(victim) {
                self.searches.drop_ammo(
                    victim,
                    item,
                    amount,
                    position,
                    inv,
                    players,
                    world,
                    server,
                    now,
                    &self.waypoints,
                );
            }
        }
        self.drop_items_at(victim, state.position, players, world, server, now);
        let mut screen = NetworkWriter::new();
        kill.write_death_screen(&mut screen, dead.velocity);
        self.death_screens.insert(victim, screen.into_bytes());
        self.set_role(
            victim,
            role::SPECTATOR,
            players,
            world,
            server,
            now,
            &mut rand::thread_rng(),
        );
        true
    }

    fn record_kill_objective(
        &mut self,
        victim: ConnectionId,
        handler: &DamageHandler,
        world: &World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let Some(attacker) = &handler.attacker else {
            return;
        };
        if world.get(attacker.net_id).and_then(|o| o.owner()).is_none() {
            return;
        }
        let Some(attacker_team) = self.spawnpoints.team(attacker.role as i32) else {
            return;
        };
        let Some(wave) = Wave::for_team(attacker_team as u8) else {
            return;
        };
        let victim_team = self.team_of(victim);
        if !is_enemy(attacker_team, victim_team) {
            return;
        }
        // HumanKillObjective.IsValidEnemy and reward constants.
        let reward = match victim_team as u8 {
            team::SCPS if self.roles[&victim].role == role::SCP_049_2 => (5.0, 0.0),
            team::SCPS => (10.0, 15.0),
            team::FOUNDATION_FORCES | team::CHAOS_INSURGENCY => (4.0, 1.0),
            team::SCIENTISTS | team::CLASS_D
                if self
                    .inventories
                    .as_ref()
                    .is_some_and(|i| i.holds_weapon(victim)) =>
            {
                (4.0, 1.0)
            }
            _ => return,
        };
        self.waves.reward(wave, reward.0, reward.1);
        let Some(victim_role) = self.roles.get(&victim).map(|r| r.role) else {
            return;
        };
        self.send_objective(
            crate::objectives::Completion::Kill {
                actor: crate::objectives::HubFootprint::new(
                    attacker.nickname.clone(),
                    attacker.role,
                ),
                victim: crate::objectives::HubFootprint::new(
                    self.nicknames
                        .get(&victim)
                        .cloned()
                        .unwrap_or_else(|| "???".into()),
                    victim_role,
                ),
                influence: reward.1,
                time: -reward.0 as f32,
            },
            server,
            now,
        );
    }

    fn record_damage_objective(
        &mut self,
        victim: ConnectionId,
        handler: &DamageHandler,
        stats: &Health,
        server: &mut MirrorServer,
        now: f64,
    ) {
        if self.team_of(victim) != team::SCPS as i32 || self.roles[&victim].role == role::SCP_049_2
        {
            return;
        }
        let Some(wave) = handler
            .attacker_role()
            .and_then(|r| self.spawnpoints.team(r as i32))
            .and_then(|t| Wave::for_team(t as u8))
        else {
            return;
        };
        // HumanDamageObjective: new 10% HP-loss thresholds grant 2 seconds and 1 influence each.
        let step = ((1.0 - stats.health / stats.max_health) * 10.0).floor() as i32;
        let recorded = self.scp_damage_steps.entry(victim).or_default();
        if step > *recorded && step < 10 {
            let gained = step - *recorded;
            *recorded = step;
            self.waves
                .reward(wave, 2.0 * f64::from(gained), gained as f32);
            if let (Some(attacker), Some(victim_role)) = (
                handler.attacker.as_ref(),
                self.roles.get(&victim).map(|r| r.role),
            ) {
                self.send_objective(
                    crate::objectives::Completion::Damage {
                        actor: crate::objectives::HubFootprint::new(
                            attacker.nickname.clone(),
                            attacker.role,
                        ),
                        victim: crate::objectives::HubFootprint::new(
                            self.nicknames
                                .get(&victim)
                                .cloned()
                                .unwrap_or_else(|| "???".into()),
                            victim_role,
                        ),
                        influence: gained as f32,
                        time: -2.0 * gained as f32,
                    },
                    server,
                    now,
                );
            }
        }
    }

    /// `IHealthbarRole.MaxHealth` (SCPs get 10% more when overflowing) and the full hume shield
    /// of a role, for living roles.
    fn spawn_health(&self, state: &PlayerRole) -> Option<Health> {
        if !state.is_alive() {
            return None;
        }
        let stats = self.spawnpoints.stats(state.role as i32)?;
        let mut max = stats.max_health;
        if is_scp(state.role) && self.scps_overflowing {
            max *= 1.1;
        }
        Some(Health {
            health: max,
            max_health: max,
            hume_shield: stats.hume_shield.unwrap_or(0.0),
            ..Default::default()
        })
    }

    /// `IHealthbarRole.MaxHealth` of the player's current role (`SetMaxHealthCommand`).
    pub fn role_max_health(&self, conn: ConnectionId) -> Option<f32> {
        self.roles
            .get(&conn)
            .and_then(|state| self.spawn_health(state))
            .map(|h| h.max_health)
    }

    /// `CharacterClassManager.RoundStarted`.
    pub fn round_started(&self) -> bool {
        self.started_at.is_some()
    }

    /// `RoundSummary.SummaryActive`.
    pub fn round_summary_active(&self) -> bool {
        self.summary.as_ref().is_some_and(|s| s.end.showing())
    }

    /// `PlayerRolesUtils.GetTeam`: the dead for players without a living role.
    pub fn team_of(&self, conn: ConnectionId) -> i32 {
        match self.roles.get(&conn) {
            Some(r) if r.is_alive() => self
                .spawnpoints
                .team(r.role as i32)
                .unwrap_or(team::OTHER_ALIVE as i32),
            _ => team::DEAD as i32,
        }
    }

    /// `PlayerStats.DealDamage`: the handler applied to the victim's health; a death runs
    /// `KillPlayer`. Returns what happened and the damage the handler ended up with.
    #[allow(clippy::too_many_arguments)]
    pub fn deal_damage(
        &mut self,
        victim: ConnectionId,
        mut handler: DamageHandler,
        attacker: Option<ConnectionId>,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> (Outcome, f32) {
        // PlayerStats.DealDamage: god mode takes nothing.
        if self.has_admin_flag(victim, admin::admin_flag::GOD_MODE) {
            return (Outcome::Nothing, 0.0);
        }
        let Some(mut stats) = self.health.get(&victim).cloned() else {
            return (Outcome::Nothing, 0.0);
        };
        let role = self.roles.get(&victim).map_or(-1, |r| r.role);
        let grenade = matches!(handler.kind, Kind::Explosion { .. });
        let info = Victim {
            is_attacker: if grenade {
                players.get(victim).is_some_and(|p| {
                    handler
                        .attacker
                        .as_ref()
                        .is_some_and(|a| a.net_id == p.net_id)
                })
            } else {
                attacker == Some(victim)
            },
            enemy: if grenade {
                handler
                    .attacker_role()
                    .and_then(|r| self.spawnpoints.team(r as i32))
                    .is_none_or(|t| is_enemy(t, self.team_of(victim)))
            } else {
                attacker.is_none_or(|a| is_enemy(self.team_of(a), self.team_of(victim)))
            },
            role_armor: self.spawnpoints.stats(role as i32).and_then(|s| s.armor),
            body_armor: if is_scp(role) {
                None
            } else {
                self.inventories.as_ref().and_then(|i| i.body_armor(victim))
            },
        };
        if handler.damage > 0.0
            && self
                .effects
                .active(victim, Status::Burned, self.simulation_now)
        {
            handler.damage *= 1.25;
        }
        let outcome = apply_damage(
            &mut handler,
            &mut stats,
            &info,
            self.config.friendly_fire_multiplier,
        );
        match outcome {
            Outcome::Nothing => {}
            Outcome::Damaged { .. } => {
                if handler.attacker.is_some() {
                    self.record_damage_objective(victim, &handler, &stats, server, now);
                }
                self.health.insert(victim, stats);
                self.send_health(victim, players, server, now);
            }
            Outcome::Death => {
                self.health.insert(victim, stats);
                self.kill(victim, &handler, players, world, server, now);
            }
        }
        (outcome, handler.damage)
    }

    /// `HealthStat`, `AhpStat` and `HumeShieldStat` current values to the owner and spectators.
    fn send_health(
        &mut self,
        conn: ConnectionId,
        players: &Players,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let Some(target) = players.get(conn) else {
            return;
        };
        let Some(h) = self.health.get_mut(&conn) else {
            return;
        };
        h.ahp.sent = h.ahp.synced();
        let h = h.clone();
        let ushort = |v: f32| (v.ceil().clamp(0.0, 65535.0) as u16).to_le_bytes().to_vec();
        for (sync_id, value) in [(0u8, h.health), (1u8, h.ahp.value()), (4u8, h.hume_shield)] {
            let stat = StatValues {
                sync_id,
                mode: SyncMode::PrivateAndSpectators,
                current: ushort(value),
                max: Vec::new(),
            };
            self.send_current_stat(conn, target.net_id, &stat, server, now);
        }
    }

    /// `HealthStat.MaxValue` (`MaxValueDirty`) for `set_max_health`.
    fn send_max_stat(
        &self,
        conn: ConnectionId,
        players: &Players,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let Some(target) = players.get(conn) else {
            return;
        };
        let Some(h) = self.health.get(&conn) else {
            return;
        };
        let stat = StatValues {
            sync_id: 0,
            mode: SyncMode::PrivateAndSpectators,
            current: Vec::new(),
            max: (h.max_health.ceil().clamp(0.0, 65535.0) as u16)
                .to_le_bytes()
                .to_vec(),
        };
        self.send_stat(conn, target.net_id, &stat, true, server, now);
    }

    fn send_current_stat(
        &self,
        owner: ConnectionId,
        net_id: u32,
        stat: &StatValues,
        server: &mut MirrorServer,
        now: f64,
    ) {
        self.send_stat(owner, net_id, stat, false, server, now);
    }

    fn send_stat(
        &self,
        owner: ConnectionId,
        net_id: u32,
        stat: &StatValues,
        max: bool,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let mut w = NetworkWriter::new();
        write_stat(&mut w, net_id, stat, max);
        let packed = pack(self.stat_id, w.as_bytes());
        for &receiver in &self.order {
            let Some(_receiver_role) = self.roles.get(&receiver) else {
                continue;
            };
            if receiver != HOST_CONNECTION
                && can_receive_for_target(
                    stat.mode,
                    receiver == owner,
                    self.spectating.is_spectating(receiver, net_id),
                )
            {
                server.send_packed(receiver, &packed, RELIABLE, now);
            }
        }
    }

    /// A new player gets every firearm's attachment code and state.
    fn send_firearm_sync(&self, conn: ConnectionId, server: &mut MirrorServer, now: f64) {
        let Some(inv) = &self.inventories else {
            return;
        };
        for message in inv.item_snapshots() {
            server.send_packed(conn, &message, RELIABLE, now);
        }
        let codes = inv.firearms.codes();
        let mut w = NetworkWriter::new();
        w.write_i32(codes.len() as i32);
        for (serial, code) in codes {
            w.write_u16(serial).write_u32(code);
        }
        server.send_packed(
            conn,
            &pack(self.attachment_pack_id, w.as_bytes()),
            RELIABLE,
            now,
        );
        for (serial, item_type, payload) in inv.firearms.new_player_sync() {
            let mut w = NetworkWriter::new();
            write_autosync(&mut w, serial, item_type, &payload);
            server.send_packed(conn, &pack(self.autosync_id, w.as_bytes()), RELIABLE, now);
        }
    }

    /// Sends what firearms asked for and fires their shots.
    fn process_firearms(
        &mut self,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Vec<Log> {
        let Some(inv) = &mut self.inventories else {
            return Vec::new();
        };
        let outbox = inv.take_outbox();
        let mut item_messages = inv.take_item_messages();
        item_messages.extend(inv.take_radio_updates(players));
        item_messages.extend(inv.take_armor_updates(players));
        for message in item_messages {
            for &receiver in self.order.iter().filter(|c| **c != HOST_CONNECTION) {
                server.send_packed(receiver, &message, RELIABLE, now);
            }
        }
        let mut logs = Vec::new();
        let mut ammo_changed: Vec<ConnectionId> = Vec::new();
        for o in outbox {
            match o.effect {
                Effect::Rpc { to, payload } => {
                    let mut w = NetworkWriter::new();
                    write_autosync(&mut w, o.serial, o.item_type, &payload);
                    let packed = pack(self.autosync_id, w.as_bytes());
                    for &receiver in &self.order {
                        let send = receiver != HOST_CONNECTION
                            && match to {
                                To::All => true,
                                To::Owner => receiver == o.owner,
                                To::AllButOwner => receiver != o.owner,
                            };
                        if send {
                            server.send_packed(receiver, &packed, RELIABLE, now);
                        }
                    }
                }
                Effect::AttachmentCode(code) => {
                    let mut w = NetworkWriter::new();
                    w.write_u16(o.serial).write_u32(code);
                    let packed = pack(self.attachment_code_id, w.as_bytes());
                    for &receiver in self.order.iter().filter(|c| **c != HOST_CONNECTION) {
                        server.send_packed(receiver, &packed, RELIABLE, now);
                    }
                }
                Effect::AmmoChanged => {
                    if !ammo_changed.contains(&o.owner) {
                        ammo_changed.push(o.owner);
                    }
                }
                Effect::Log(text) => {
                    logs.push(format!(
                        "connection {} ({} {}): {text}",
                        o.owner, o.item_type, o.serial
                    ));
                }
                Effect::Shot(shot) => {
                    logs.extend(self.fire(o.owner, &shot, players, world, server, now));
                }
            }
        }
        if let Some(inv) = &self.inventories {
            for conn in ammo_changed {
                inv.refresh(conn, players, world, server, now);
            }
        }
        logs
    }

    /// `HitscanHitregModuleBase.Fire` for each bullet of a shot: from the shooter's camera
    /// (claimed, within where the server saw it recently), spread by the inaccuracy, to the first
    /// wall or player hitbox (upright capsules) within the falloff range.
    fn fire(
        &mut self,
        owner: ConnectionId,
        shot: &Shot,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Vec<Log> {
        let Some(state) = self.roles.get(&owner).copied().filter(|r| r.is_alive()) else {
            return Vec::new();
        };
        let Some(template) = self
            .inventories
            .as_ref()
            .and_then(|i| i.firearms.templates.get(shot.item_type))
            .cloned()
        else {
            return Vec::new();
        };
        let Some(attacker) = self.attacker(owner, players) else {
            return Vec::new();
        };
        // ShotBacktrackData.ProcessShot: the shooter and the primary target where they claim to
        // be, within their recent movement.
        let claimed = self.waypoints.world(&shot.backtrack.owner_position);
        let position = self
            .recent_bounds(owner, state.position, TARGET_BACKTRACKING, now)
            .closest_point(claimed);
        let camera_height = self
            .spawnpoints
            .stats(state.role as i32)
            .map_or(0.628, |s| s.camera_height());
        let camera = add(position, [0.0, camera_height, 0.0]);
        let rotation = normalize_quaternion(shot.backtrack.owner_rotation);
        let forward = normalized(rotate(rotation, [0.0, 0.0, 1.0]));
        let primary = (shot.backtrack.target != 0)
            .then(|| {
                self.order.iter().copied().find(|c| {
                    players
                        .get(*c)
                        .is_some_and(|h| h.player_id == shot.backtrack.target)
                })
            })
            .flatten();
        let mut targets: Vec<(ConnectionId, Vec3, f32, f32, i8, f32)> = Vec::new();
        for &conn in &self.order {
            if conn == HOST_CONNECTION || conn == owner || !self.fpc.contains_key(&conn) {
                continue;
            }
            let Some(r) = self.roles.get(&conn).filter(|r| r.is_alive()) else {
                continue;
            };
            let mut center = r.position;
            if Some(conn) == primary {
                let claim = self.waypoints.world(&shot.backtrack.target_position);
                center = self
                    .recent_bounds(conn, r.position, TARGET_BACKTRACKING, now)
                    .closest_point(claim);
            }
            let stats = self.spawnpoints.stats(r.role as i32);
            let (radius, height) = stats.map_or((0.36, 1.8), |s| (s.radius, s.height));
            let yaw = self
                .fpc
                .get(&conn)
                .map_or(r.yaw, |f| f.rot_h as f32 / 65535.0 * 360.0);
            targets.push((conn, center, radius, height, r.role, yaw));
        }
        let max = template.falloff_distance + template.full_damage_distance;
        let walls = self
            .physics
            .as_ref()
            .map(|p| p.layers.mask(&["Default", "Glass", "CCTV", "Door"]));
        let direction = [
            (forward[0] * 127.0).round_ties_even() as i8,
            (forward[2] * 127.0).round_ties_even() as i8,
        ];
        let glass = self.physics.as_ref().and_then(|p| p.layers.index("Glass"));
        let mut rng = rand::thread_rng();
        let mut dealt: Vec<(ConnectionId, f32)> = Vec::new();
        let mut hitmarker = 0.0f32;
        let mut logs = Vec::new();
        let mut impacts = Vec::new();
        for _ in 0..shot.bullets.max(1) {
            let dir = spread(forward, shot.inaccuracy, &mut rng);
            let wall_hit = match (&self.physics, walls) {
                (Some(p), Some(mask)) => p.raycast(camera, dir, max, mask),
                _ => None,
            };
            let wall = wall_hit.as_ref().map_or(max, |h| h.distance);
            // The closest hitbox: (distance, victim, HitboxType, index in CharacterModel.Hitboxes).
            let mut best: Option<(f32, ConnectionId, Hitbox, u8)> = None;
            for &(conn, center, radius, height, role, yaw) in &targets {
                let hit = match self.spawnpoints.model(role as i32) {
                    // The model's hitboxes, once the ray comes near the player at all.
                    Some(model) => {
                        ray_capsule(camera, dir, wall, center, height / 2.0, radius + 1.0)
                            .and_then(|_| model.raycast(center, yaw, camera, dir, wall))
                            .map(|h| (h.distance, Hitbox::from_type(h.kind), h.index))
                    }
                    // Without extracted hitboxes: a capsule a little past the character
                    // controller, its top as the head and its lower part as limbs.
                    None => ray_capsule(camera, dir, wall, center, height / 2.0, radius + 0.1).map(
                        |d| {
                            let point = add(camera, scale(dir, d));
                            let relative = (point[1] - (center[1] - height / 2.0)) / height;
                            let hitbox = if relative >= 0.85 {
                                Hitbox::Headshot
                            } else if relative < 0.45 {
                                Hitbox::Limb
                            } else {
                                Hitbox::Body
                            };
                            let index = self
                                .spawnpoints
                                .stats(role as i32)
                                .map_or(0, |s| s.hitbox_index[hitbox as usize]);
                            (d, hitbox, index)
                        },
                    ),
                };
                if let Some((d, hitbox, index)) = hit
                    && best.is_none_or(|b| d < b.0)
                {
                    best = Some((d, conn, hitbox, index));
                }
            }
            let Some((distance, victim, hitbox, hitbox_index)) = best else {
                // ServerApplyObstacleDamage: the wall's impact effects.
                if let Some(h) = wall_hit {
                    impacts.push(Impact::Surface {
                        point: h.point,
                        glass: Some(h.layer) == glass,
                    });
                }
                continue;
            };
            // ValidateTarget: teammates are only hit as the primary target.
            if primary.is_some()
                && Some(victim) != primary
                && !is_enemy(self.team_of(owner), self.team_of(victim))
            {
                continue;
            }
            let point = add(camera, scale(dir, distance));
            // DamageAtDistance.
            let beyond = distance - template.full_damage_distance;
            let damage = if beyond <= 0.0 {
                shot.damage
            } else {
                shot.damage * (1.0 - beyond / template.falloff_distance).clamp(0.0, 1.0)
            };
            let handler = DamageHandler {
                attacker: Some(attacker.clone()),
                damage,
                kind: Kind::Firearm {
                    weapon: shot.item_type,
                    ammo: template.ammo_type,
                    hitbox,
                    direction,
                    penetration: shot.penetration,
                },
            };
            let enemy = is_enemy(self.team_of(owner), self.team_of(victim));
            let (outcome, applied) =
                self.deal_damage(victim, handler, Some(owner), players, world, server, now);
            if outcome == Outcome::Nothing {
                continue;
            }
            match dealt.iter_mut().find(|(c, _)| *c == victim) {
                Some(d) => d.1 += damage,
                None => dealt.push((victim, damage)),
            }
            impacts.push(Impact::Player {
                point,
                victim,
                hitbox_index,
                bleeds: damage > 0.0,
            });
            if enemy || self.config.friendly_fire_multiplier > 0.0 {
                hitmarker += damage;
            }
            logs.push(format!(
                "connection {owner} shot connection {victim} ({hitbox:?}, {applied:.1} damage{})",
                if outcome == Outcome::Death {
                    ", killed"
                } else {
                    ""
                }
            ));
        }
        self.send_impacts(owner, shot, camera, &impacts, players, server, now);
        // Damage indicators to the victims and the shooter's hitmarker.
        let from = self.waypoints.relative(position);
        for (victim, damage) in dealt {
            let mut w = NetworkWriter::new();
            w.write_u8(damage.round_ties_even().clamp(1.0, 255.0) as u8);
            from.write(&mut w);
            server.send_packed(
                victim,
                &pack(self.damage_indicator_id, w.as_bytes()),
                RELIABLE,
                now,
            );
        }
        if hitmarker > 0.0 && shot.damage > 0.0 {
            let mut w = NetworkWriter::new();
            write_hitmarker(&mut w, hitmarker / shot.damage);
            server.send_packed(owner, &pack(self.hitmarker_id, w.as_bytes()), RELIABLE, now);
        }
        logs
    }

    /// `ImpactEffectsModule.ServerProcessHit` for each bullet that hit something: the tracer
    /// (from above the camera), then a bullet hole on a wall (a glass crack on both sides of
    /// glass) or the hit and blood on a player. Template RPCs of the firearm, to everyone.
    #[allow(clippy::too_many_arguments)]
    fn send_impacts(
        &self,
        owner: ConnectionId,
        shot: &Shot,
        origin: Vec3,
        impacts: &[Impact],
        players: &Players,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let Some(inv) = &self.inventories else {
            return;
        };
        let Some((sync_id, override_id, settings)) = inv
            .firearms
            .templates
            .get(shot.item_type)
            .zip(inv.firearms.get(shot.serial))
            .and_then(|(t, f)| t.impact_effects(f.code))
        else {
            return;
        };
        let mut payloads = Vec::new();
        // ServerSendImpactDecal: the hit, and a point 1 m back towards where the ray came from.
        let decal = |decal: u8, point: Vec3, from: Vec3| {
            let mut w = NetworkWriter::new();
            w.write_u8(sync_id)
                .write_u8(impact_rpc::IMPACT_DECAL)
                .write_u8(decal);
            self.waypoints.relative(point).write(&mut w);
            self.waypoints
                .relative(add(point, normalized(sub(from, point))))
                .write(&mut w);
            w.into_bytes()
        };
        for impact in impacts {
            let point = match *impact {
                Impact::Surface { point, .. } | Impact::Player { point, .. } => point,
            };
            if settings.tracer {
                let mut w = NetworkWriter::new();
                w.write_u8(sync_id);
                match override_id {
                    Some(i) => w.write_u8(impact_rpc::TRACER_OVERRIDE).write_u8(i),
                    None => w.write_u8(impact_rpc::TRACER_DEFAULT),
                };
                self.waypoints.relative(point).write(&mut w);
                // TracerServerHeightOffset.
                self.waypoints
                    .relative(add(origin, [0.0, 0.6, 0.0]))
                    .write(&mut w);
                // HitscanBulletTracer.ServerWriteExtraData: the shooter's team.
                w.write_u8(self.team_of(owner) as u8);
                payloads.push(w.into_bytes());
            }
            match *impact {
                Impact::Surface { glass: true, .. } => {
                    payloads.push(decal(settings.glass_crack, point, origin));
                    let behind = sub(scale(point, 2.0), origin);
                    payloads.push(decal(settings.glass_crack, point, behind));
                }
                Impact::Surface { glass: false, .. } => {
                    payloads.push(decal(settings.bullethole, point, origin));
                }
                Impact::Player {
                    victim,
                    hitbox_index,
                    bleeds,
                    ..
                } => {
                    let (Some(handle), Some(r)) = (players.get(victim), self.roles.get(&victim))
                    else {
                        continue;
                    };
                    if !bleeds || settings.disable_bleeding {
                        continue;
                    }
                    let index = hitbox_index;
                    let mut w = NetworkWriter::new();
                    w.write_u8(sync_id).write_u8(impact_rpc::PLAYER_HIT);
                    crate::fpc::write_player_id(&mut w, handle.player_id);
                    self.waypoints.relative(point).write(&mut w);
                    self.waypoints
                        .relative(add(point, normalized(sub(origin, point))))
                        .write(&mut w);
                    w.write_u8(index).write_i8(r.role);
                    payloads.push(w.into_bytes());
                }
            }
        }
        for payload in payloads {
            let mut w = NetworkWriter::new();
            write_autosync(&mut w, shot.serial, shot.item_type, &payload);
            let packed = pack(self.autosync_id, w.as_bytes());
            for &receiver in self.order.iter().filter(|c| **c != HOST_CONNECTION) {
                server.send_packed(receiver, &packed, RELIABLE, now);
            }
        }
    }

    /// `SyncedStatBase.Update` after a role change: the stats of the new role, to the owner and
    /// whoever else may see them now.
    fn send_stats(
        &self,
        conn: ConnectionId,
        players: &Players,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let (Some(target), Some(state)) = (players.get(conn), self.roles.get(&conn).copied())
        else {
            return;
        };
        let health = self.spawn_health(&state);
        let current_health = self.health.get(&conn);
        let hume_shield = self
            .spawnpoints
            .stats(state.role as i32)
            .filter(|_| state.is_alive())
            .and_then(|s| s.hume_shield);
        for mut stat in class_changed(
            health.map_or(0.0, |h| h.max_health),
            hume_shield,
            self.admin_flags(conn),
        ) {
            if let Some(current) = current_health {
                let current_value = match stat.sync_id {
                    0 => Some(current.health),
                    1 => Some(current.ahp.value()),
                    4 => Some(current.hume_shield),
                    _ => None,
                };
                if let Some(value) = current_value {
                    stat.current = (value.ceil().clamp(0.0, 65535.0) as u16)
                        .to_le_bytes()
                        .to_vec();
                }
            }
            for &receiver in &self.order {
                let Some(_receiver_role) = self.roles.get(&receiver) else {
                    continue;
                };
                if receiver == HOST_CONNECTION
                    || !can_receive_for_target(
                        stat.mode,
                        receiver == conn,
                        self.spectating.is_spectating(receiver, target.net_id),
                    )
                {
                    continue;
                }
                for max in [false, true] {
                    let mut w = NetworkWriter::new();
                    write_stat(&mut w, target.net_id, &stat, max);
                    server.send_packed(receiver, &pack(self.stat_id, w.as_bytes()), RELIABLE, now);
                }
            }
        }
    }

    /// `PlayerRolesNetUtils.HandleSpawnedPlayer`: every player's role for a new player.
    fn send_role_pack(
        &self,
        conn: ConnectionId,
        players: &Players,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let Some(receiver) = players.get(conn) else {
            return;
        };
        for message in self.unit_names.messages() {
            server.send_packed(conn, &message, RELIABLE, now);
        }
        let list: Vec<(u32, PlayerRole)> = self
            .order
            .iter()
            .filter_map(|c| {
                Some((
                    players.get(*c)?.net_id,
                    self.roles.get(c).copied().unwrap_or_default(),
                ))
            })
            .collect();
        let mut w = NetworkWriter::new();
        write_role_pack(&mut w, &list, receiver.net_id, &self.waypoints);
        server.send_packed(conn, &pack(self.role_pack_id, w.as_bytes()), RELIABLE, now);
    }
}

/// What a bullet hit, for `ImpactEffectsModule.ServerProcessHit`.
#[derive(Clone, Copy, Debug)]
enum Impact {
    /// A wall, door or window (`glass`: the Glass layer).
    Surface { point: Vec3, glass: bool },
    /// A player's hitbox (its index in `CharacterModel.Hitboxes`); `bleeds` when damage was
    /// dealt.
    Player {
        point: Vec3,
        victim: ConnectionId,
        hitbox_index: u8,
        bleeds: bool,
    },
}

/// `ImpactEffectsModule.RpcType`.
mod impact_rpc {
    pub const IMPACT_DECAL: u8 = 0;
    pub const TRACER_DEFAULT: u8 = 1;
    pub const TRACER_OVERRIDE: u8 = 2;
    pub const PLAYER_HIT: u8 = 3;
}
