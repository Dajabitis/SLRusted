//! A round on the server: the lobby, the round start and player roles, tied to the networked
//! objects that show them (`RoundStart.Timer`, the host's `CharacterClassManager.RoundStarted`,
//! `RpcRoundStarted`, `RoleSyncInfo`).

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use mirror_proto::{
    NetworkReader, NetworkWriter, ReadError, RemoteCall, function_hash, message_id, pack,
};
use rand::Rng;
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
use crate::elevators::Elevators;
use crate::firearms::{
    ATTACHMENT_CODE, ATTACHMENT_CODE_PACK, ATTACHMENTS_PREFERENCE, AUTOSYNC_MESSAGE, Effect, Shot,
    To, write_autosync,
};
use crate::fpc::{FPC_FROM_CLIENT, FPC_POSITION, FpcState, SyncData, write_positions};
use crate::geometry::{
    Bounds, Camera, Vec3, add, normalize_quaternion, normalized, ray_capsule, rotate, scale,
    spread, sqr_distance, sub,
};
use crate::inventory::Inventories;
use crate::lockers::{LockerInteraction, Lockers};
use crate::objects::set_sync_var;
use crate::players::Players;
use crate::roles::{
    PlayerRole, ROLE_SYNC_INFO, ROLE_SYNC_INFO_PACK, RoleAssigner, role, write_role_pack,
    write_role_sync,
};
use crate::roles::{is_enemy, is_scp, role_name};
use crate::round::{Round, RoundEvent};
use crate::scp_spawner::Preferences;
use crate::scp173::{
    self, Action, Collisions, Context, DEFAULT_X_SCREEN_EDGE, Me, OWNER_BACKTRACKING, Recipients,
    Scp173, Scp173Params, TARGET_BACKTRACKING, Viewer,
};
use crate::spawnpoints::RoleSpawnpoints;
use crate::stats::{STAT_MESSAGE, can_receive, class_changed, write_stat};
use crate::subroutines::{SUBROUTINE_MESSAGE, SubroutineMessage};
use crate::waypoints::Waypoints;
use crate::zones::Zones;

const SPAWN_PREFERENCES: &str = "PlayerRoles.RoleAssign.ScpSpawnPreferences+SpawnPreferences";
const RPC_ROUND_STARTED: &str = "System.Void CharacterClassManager::RpcRoundStarted()";
const ROUND_START: &str = "GameCore.RoundStart";
const CLASS_MANAGER: &str = "CharacterClassManager";
const POSITION_OVERRIDE: &str =
    "PlayerRoles.FirstPersonControl.NetworkMessages.FpcPositionOverrideMessage";
/// How long positions are kept for backtracking (`FpcBacktracker`).
const HISTORY_SECONDS: f64 = 1.0;

#[derive(Clone, Debug)]
pub struct SessionConfig {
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
}

impl Default for SessionConfig {
    fn default() -> Self {
        Self {
            team_queue: crate::roles::DEFAULT_TEAM_QUEUE.into(),
            allow_scp_overflow: false,
            lobby_waiting_time: 20,
            late_join_time: 0.0,
            friendly_fire_multiplier: 0.0,
        }
    }
}

pub struct Session {
    pub config: SessionConfig,
    pub round: Round,
    pub waypoints: Waypoints,
    schema: Arc<Schema>,
    assigner: RoleAssigner,
    spawnpoints: RoleSpawnpoints,
    /// The `RoundStart` scene object.
    round_start: Option<(u32, ObjectTemplate)>,
    roles: HashMap<ConnectionId, PlayerRole>,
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
    /// `FpcServerPositionDistributor.PreviouslySent`: (receiver, target) → what it last got.
    sent: HashMap<(ConnectionId, ConnectionId), FpcState>,
    /// Seconds per position message (`1 / clamp(server_tickrate, 10, 60)`).
    send_rate: f64,
    send_cooldown: f64,
    last_update: Option<f64>,
    /// Inventories, when item data is available.
    inventories: Option<Inventories>,
    searches: crate::pickups::Searches,
    medicines: crate::medicines::Medicines,
    /// SCP-173's prefab data, when roles.json has it; without it SCP-173 has no abilities.
    scp173_params: Option<Scp173Params>,
    scp173: HashMap<ConnectionId, Scp173>,
    /// Actions of SCP-173s waiting for the next update (a player left while observing).
    pending_actions: Vec<(ConnectionId, Action)>,
    /// Recent world positions of first person players: (time, position).
    history: HashMap<ConnectionId, VecDeque<(f64, Vec3)>>,
    /// `AspectRatioSync.XScreenEdge`.
    x_screen_edges: HashMap<ConnectionId, f32>,
    /// `NicknameSync.DisplayName`.
    nicknames: HashMap<ConnectionId, String>,
    ragdolls: Ragdolls,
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
    /// The generated facility's rooms, for zone lookups.
    zones: Zones,
    /// Whether `Timed173PryableDoor` has opened this round.
    timed_173_done: bool,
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
        Self {
            config,
            round,
            waypoints,
            schema: schema.clone(),
            assigner: RoleAssigner::default(),
            spawnpoints,
            round_start,
            roles,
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
            sent: HashMap::new(),
            send_rate: 1.0 / 60.0,
            send_cooldown: 0.0,
            last_update: None,
            inventories: None,
            searches: crate::pickups::Searches::with_schema(schema),
            medicines: Default::default(),
            scp173_params: None,
            scp173: HashMap::new(),
            pending_actions: Vec::new(),
            history: HashMap::new(),
            x_screen_edges: HashMap::new(),
            nicknames: HashMap::new(),
            ragdolls: Ragdolls::default(),
            physics: None,
            door_states: HashMap::new(),
            death_screens: HashMap::new(),
            health: HashMap::new(),
            elevators: Elevators::default(),
            lockers: Lockers::default(),
            zones: Zones::default(),
            timed_173_done: false,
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

    /// The generated facility's rooms, for zone lookups.
    pub fn set_zones(&mut self, zones: Zones) {
        self.zones = zones;
    }

    /// Whether the round has started, and when (`NetworkRoundStarted`).
    pub fn round_started_at(&self) -> Option<f64> {
        self.started_at
    }

    /// `ReferenceHub.GetCurrentZone` of a living player.
    pub fn zone_of_alive(&self, conn: ConnectionId) -> i32 {
        self.roles
            .get(&conn)
            .map(|r| self.zones.zone_of(r.position))
            .unwrap_or(crate::zones::zone::NONE)
    }

    /// `IHealthbarRole.MaxHealth` of a living player.
    pub fn max_health(&self, conn: ConnectionId) -> Option<f32> {
        let state = self.roles.get(&conn)?;
        self.spawn_health(state).map(|h| h.max_health)
    }

    /// Every tracked connection, including the host.
    pub fn connections(&self) -> impl Iterator<Item = ConnectionId> + '_ {
        self.order.iter().copied()
    }

    /// The positions of the living players.
    pub fn alive_positions(&self) -> impl Iterator<Item = [f32; 3]> + '_ {
        self.roles
            .values()
            .filter(|r| r.is_alive())
            .map(|r| r.position)
    }

    pub fn elevators(&self) -> &Elevators {
        &self.elevators
    }

    pub fn elevators_mut(&mut self) -> &mut Elevators {
        &mut self.elevators
    }

    /// Whether a door interaction targets an elevator door or chamber.
    pub fn elevator_handles(&self, net_id: u32) -> bool {
        self.elevators.handles(net_id)
    }

    /// An elevator panel used by a player: the target net id and the player's position.
    pub fn elevator_interact(
        &mut self,
        conn: ConnectionId,
        net_id: u32,
        world: &mut World,
        doors: &Doors,
    ) -> bool {
        let Some(state) = self.roles.get(&conn).copied().filter(|r| r.is_alive()) else {
            return false;
        };
        self.elevators
            .interact(&self.schema, world, doors, net_id, state.position)
    }

    /// The frame update of the map's moving parts: elevator chambers, and SCP-173's gate opening
    /// 25 s into the round (`Timed173PryableDoor`). Returns something to log.
    pub fn update_map(&mut self, world: &mut World, doors: &mut Doors, now: f64) -> Option<Log> {
        self.elevators
            .update(&self.schema, world, doors, &mut self.waypoints, now);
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
        if let Some(r) = self.roles.get_mut(&conn) {
            r.position = world_position;
        }
        self.record_position(conn, world_position, now);
        let mut w = NetworkWriter::new();
        relative.write(&mut w);
        server.send_packed(
            conn,
            &pack(self.position_override_id, w.as_bytes()),
            RELIABLE,
            now,
        );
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

    /// Enables inventories: role changes grant loadouts.
    pub fn set_inventories(&mut self, inventories: Inventories) {
        self.medicines.configs = inventories.medicine_configs();
        self.inventories = Some(inventories);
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
        let mut object =
            crate::pickups::instantiate_pickup(&self.schema, &template, pickup, serial)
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
        let role = self.roles.get(&conn).copied().unwrap_or_default();
        let player = crate::doors::Interactor {
            position: role.position,
            alive: role.is_alive(),
            permissions: self
                .inventories
                .as_ref()
                .map_or(0, |i| i.held_permissions(conn)),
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
        let Some(inv) = &mut self.inventories else {
            return true;
        };
        let Some((_, item_type)) = inv.items(conn).into_iter().find(|(s, _)| *s == serial) else {
            return true;
        };
        let Some((template, weight)) = self.searches.template(item_type).cloned() else {
            return true;
        };
        let pickup = sl_mapgen::pickups::SpawnedPickup {
            item_type,
            position: add(role.position, [0.0, 0.25, 0.0]),
            rotation: [0.0, 0.0, 0.0, 1.0],
            weight,
            locked: false,
            source: sl_mapgen::pickups::PickupSource::Spawnpoint("dropped".into()),
            deferred: None,
        };
        let Ok(mut object) =
            crate::pickups::instantiate_pickup(&self.schema, &template, &pickup, serial)
        else {
            return true;
        };
        if inv
            .apply_pickup_state(&self.schema, &template, &mut object, serial)
            .is_err()
        {
            return true;
        }
        if inv
            .release_item(conn, serial, players, world, server, now)
            .is_none()
        {
            return true;
        }
        let id = world.spawn(server, object, None, now);
        self.searches.register(world, id, &template);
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
        self.searches
            .on_message(conn, id, payload, &self.roles, inv, world, server, now)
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
    ) {
        let held = self
            .roles
            .iter()
            .filter(|(_, r)| crate::roles::is_human(r.role))
            .filter_map(|(&c, _)| Some((c, self.inventories.as_ref()?.current(c)?)))
            .collect();
        // AhpStat.Update: processes decay (or wait out their sustain) every frame.
        let dt = self.last_update.map_or(0.0, |t| (now - t).max(0.0)) as f32;
        let decaying: Vec<ConnectionId> = self
            .health
            .iter()
            .filter(|(_, h)| h.ahp.is_active())
            .map(|(&c, _)| c)
            .collect();
        for c in decaying {
            if let Some(h) = self.health.get_mut(&c) {
                h.ahp.update(dt);
                if h.ahp.synced() != h.ahp.sent {
                    self.send_health(c, players, server, now);
                }
            }
        }
        for event in self.medicines.advance(&held, now) {
            use crate::medicines::Event;
            let heal = match event {
                Event::Activated(c, s, item) => {
                    if let Some(inv) = &mut self.inventories {
                        inv.use_lock(s, Some(true));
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

    /// `FpcFromClientMessage.ProcessMessage`: the player's own movement, trusted as sent (the
    /// server-side motor and its checks are not ported).
    pub fn on_fpc_from_client(&mut self, conn: ConnectionId, payload: &[u8]) -> bool {
        let Some(state) = self.fpc.get_mut(&conn) else {
            return true;
        };
        let Ok(data) = SyncData::read(&mut NetworkReader::new(payload)) else {
            return false;
        };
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

    pub fn on_disconnected(&mut self, conn: ConnectionId) {
        self.searches.forget(conn);
        self.medicines.reset(conn);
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
        self.death_screens.remove(&conn);
        self.health.remove(&conn);
        self.pending_firearm_sync.retain(|c| *c != conn);
        self.fpc.remove(&conn);
        self.sent.retain(|(r, t), _| *r != conn && *t != conn);
        self.roles.remove(&conn);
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
        let started = self.started_at?;
        if self.roles.get(&conn).is_some_and(PlayerRole::is_alive) {
            return None;
        }
        // Late joiners within late_join_time get the next human role; nobody does by default.
        let r = if now - started <= self.config.late_join_time {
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
        Some(format!("connection {conn} joined late: role {r}"))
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
        let mut logs = Vec::new();
        for conn in std::mem::take(&mut self.pending_pack) {
            self.send_role_pack(conn, players, server, now);
        }
        for conn in std::mem::take(&mut self.pending_firearm_sync) {
            self.send_firearm_sync(conn, server, now);
            if let Some(inv) = &self.inventories {
                for message in inv.radio_snapshots(players) {
                    server.send_packed(conn, &message, RELIABLE, now);
                }
                for (_, message) in inv.armor_snapshots(players) {
                    server.send_packed(conn, &message, RELIABLE, now);
                }
            }
        }
        if let Some(inv) = &mut self.inventories {
            self.searches
                .update(&self.roles, inv, players, world, server, now);
            inv.update(now);
        }
        self.update_medicines(players, world, server, now);
        logs.extend(self.process_firearms(players, world, server, now));
        for conn in std::mem::take(&mut self.pending_stats) {
            self.send_stats(conn, players, server, now);
        }
        let tick = self.distribute_positions(players, server, ready_clients, now);
        for (owner, a) in std::mem::take(&mut self.pending_actions) {
            logs.extend(self.run_action(owner, a, players, world, server, now));
        }
        if tick {
            logs.extend(self.update_abilities(players, world, server, now));
        }
        for event in self.round.update(now, ready_clients.len()) {
            match event {
                RoundEvent::Timer(t) => self.set_timer(world, t),
                RoundEvent::Started => {
                    logs.extend(self.start_round(players, world, server, ready_clients, now))
                }
            }
        }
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
        self.searches.cancel(conn, world, server, now);
        if let Some(serial) = self.medicines.reset(conn) {
            if let Some(inv) = &mut self.inventories {
                inv.use_lock(serial, None);
            }
            self.broadcast_use(serial, false, server, now);
        }
        let mut state = PlayerRole {
            role: r,
            ..self.roles.get(&conn).copied().unwrap_or_default()
        };
        if let Some((position, yaw)) = self.spawnpoints.get(r as i32, rng) {
            state.position = position;
            state.yaw = yaw;
        }
        self.roles.insert(conn, state);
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
        } else {
            self.fpc.remove(&conn);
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
        // InventoryItemProvider.RoleChanged: the new role's loadout.
        if let Some(inventories) = &mut self.inventories {
            inventories.grant_loadout(conn, r, players, world, server, now);
        }
        // PlayerStats: ClassChanged marks every synced stat dirty; the next update sends them
        // (who may receive them is decided then, once every role of the round is set).
        if !self.pending_stats.contains(&conn) {
            self.pending_stats.push(conn);
        }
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
            let camera_height = stats.map_or(0.628, |s| s.camera_height());
            let (yaw, pitch) = fpc.map_or((state.yaw, 0.0), |f| {
                (
                    f.rot_h as f32 / 65535.0 * 360.0,
                    -88.0 + 176.0 * (f.rot_v as f32 / 65535.0),
                )
            });
            out.push(Viewer {
                conn,
                player_id: handle.player_id,
                team,
                fpc: fpc.is_some(),
                position: state.position,
                camera: Camera {
                    position: add(state.position, [0.0, camera_height, 0.0]),
                    yaw,
                    pitch,
                },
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
                        role_name(kill.attacker.role)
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
    /// inventory (dropped: cleared, pickups are not ported) and the spectator role with the death
    /// screen.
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
        self.ragdolls
            .spawn(world, server, &self.waypoints, &dead, kill, now);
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

    fn team_of(&self, conn: ConnectionId) -> i32 {
        match self.roles.get(&conn) {
            Some(r) if r.is_alive() => self.spawnpoints.team(r.role as i32).unwrap_or(6),
            _ => 5,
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
        let Some(mut stats) = self.health.get(&victim).cloned() else {
            return (Outcome::Nothing, 0.0);
        };
        let role = self.roles.get(&victim).map_or(-1, |r| r.role);
        let info = Victim {
            is_attacker: attacker == Some(victim),
            enemy: attacker.is_none_or(|a| is_enemy(self.team_of(a), self.team_of(victim))),
            role_armor: self.spawnpoints.stats(role as i32).and_then(|s| s.armor),
            body_armor: if is_scp(role) {
                None
            } else {
                self.inventories.as_ref().and_then(|i| i.body_armor(victim))
            },
        };
        let outcome = apply_damage(
            &mut handler,
            &mut stats,
            &info,
            self.config.friendly_fire_multiplier,
        );
        match outcome {
            Outcome::Nothing => {}
            Outcome::Damaged { .. } => {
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

    /// `AlphaWarheadController.Detonate`: everyone who is not on the surface and not inside an
    /// elevator chamber dies (`WarheadDamageHandler`). Returns how many died.
    pub fn warhead_detonate(
        &mut self,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> usize {
        let victims: Vec<ConnectionId> = self
            .roles
            .iter()
            .filter(|(_, r)| r.is_alive())
            .map(|(&c, r)| (c, r.position))
            .filter(|(_, position)| {
                self.zones.zone_of(*position) != crate::zones::zone::SURFACE
                    || self.waypoints.in_movable(*position)
            })
            .map(|(c, _)| c)
            .collect();
        let mut killed = 0;
        for conn in victims {
            let (outcome, _) = self.deal_damage(
                conn,
                DamageHandler::warhead(),
                None,
                players,
                world,
                server,
                now,
            );
            if outcome == Outcome::Death {
                killed += 1;
            }
        }
        killed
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
            let stat = crate::stats::StatValues {
                sync_id,
                mode: crate::stats::SyncMode::PrivateAndSpectators,
                current: ushort(value),
                max: Vec::new(),
            };
            let mut w = NetworkWriter::new();
            write_stat(&mut w, target.net_id, &stat, false);
            let packed = pack(self.stat_id, w.as_bytes());
            for &receiver in &self.order {
                let Some(receiver_role) = self.roles.get(&receiver) else {
                    continue;
                };
                if receiver != HOST_CONNECTION
                    && can_receive(stat.mode, receiver == conn, receiver_role)
                {
                    server.send_packed(receiver, &packed, RELIABLE, now);
                }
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
        let mut targets: Vec<(ConnectionId, Vec3, f32, f32)> = Vec::new();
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
            targets.push((conn, center, radius, height));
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
            let mut best: Option<(f32, ConnectionId, Vec3, f32)> = None;
            for &(conn, center, radius, height) in &targets {
                // Hitboxes reach a little past the character controller.
                if let Some(d) = ray_capsule(camera, dir, wall, center, height / 2.0, radius + 0.1)
                    && best.is_none_or(|b| d < b.0)
                {
                    best = Some((d, conn, center, height));
                }
            }
            let Some((distance, victim, center, height)) = best else {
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
            let relative = (point[1] - (center[1] - height / 2.0)) / height;
            let hitbox = if relative >= 0.85 {
                Hitbox::Headshot
            } else if relative < 0.45 {
                Hitbox::Limb
            } else {
                Hitbox::Body
            };
            // DamageAtDistance.
            let beyond = distance - template.full_damage_distance;
            let damage = if beyond <= 0.0 {
                shot.damage
            } else {
                shot.damage * (1.0 - beyond / template.falloff_distance).clamp(0.0, 1.0)
            };
            let handler = DamageHandler {
                attacker: attacker.clone(),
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
                hitbox,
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
                    hitbox,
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
                    let index = self
                        .spawnpoints
                        .stats(r.role as i32)
                        .map_or(0, |s| s.hitbox_index[hitbox as usize]);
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
        let hume_shield = self
            .spawnpoints
            .stats(state.role as i32)
            .filter(|_| state.is_alive())
            .and_then(|s| s.hume_shield);
        for stat in class_changed(health.map_or(0.0, |h| h.max_health), hume_shield, 0) {
            for &receiver in &self.order {
                let Some(receiver_role) = self.roles.get(&receiver) else {
                    continue;
                };
                if receiver == HOST_CONNECTION
                    || !can_receive(stat.mode, receiver == conn, receiver_role)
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
    /// A player's hitbox; `bleeds` when damage was dealt.
    Player {
        point: Vec3,
        victim: ConnectionId,
        hitbox: Hitbox,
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
