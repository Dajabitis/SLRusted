//! A round on the server: the lobby, the round start and player roles, tied to the networked
//! objects that show them (`RoundStart.Timer`, the host's `CharacterClassManager.RoundStarted`,
//! `RpcRoundStarted`, `RoleSyncInfo`).

use std::collections::HashMap;
use std::sync::Arc;

use mirror_proto::{NetworkReader, NetworkWriter, RemoteCall, function_hash, message_id, pack};
use rand::Rng;
use serde_json::json;
use sl_net::server::RELIABLE;
use sl_net::world::{HOST_CONNECTION, World};
use sl_net::{ConnectionId, MirrorServer};
use sl_proto::{ObjectTemplate, Schema};

use crate::fpc::{FPC_FROM_CLIENT, FPC_POSITION, FpcState, SyncData, write_positions};
use crate::inventory::Inventories;
use crate::objects::set_sync_var;
use crate::players::Players;
use crate::roles::{
    PlayerRole, ROLE_SYNC_INFO, ROLE_SYNC_INFO_PACK, RoleAssigner, role, write_role_pack,
    write_role_sync,
};
use crate::roles::{is_scp, role_name};
use crate::round::{Round, RoundEvent};
use crate::scp_spawner::Preferences;
use crate::spawnpoints::RoleSpawnpoints;
use crate::stats::{STAT_MESSAGE, can_receive, class_changed, write_stat};
use crate::waypoints::Waypoints;

const SPAWN_PREFERENCES: &str = "PlayerRoles.RoleAssign.ScpSpawnPreferences+SpawnPreferences";
const RPC_ROUND_STARTED: &str = "System.Void CharacterClassManager::RpcRoundStarted()";
const ROUND_START: &str = "GameCore.RoundStart";
const CLASS_MANAGER: &str = "CharacterClassManager";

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
}

impl Default for SessionConfig {
    fn default() -> Self {
        Self {
            team_queue: crate::roles::DEFAULT_TEAM_QUEUE.into(),
            allow_scp_overflow: false,
            lobby_waiting_time: 20,
            late_join_time: 0.0,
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
            schema,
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
        }
    }

    pub fn role(&self, conn: ConnectionId) -> Option<PlayerRole> {
        self.roles.get(&conn).copied()
    }

    pub fn on_player_added(&mut self, conn: ConnectionId) {
        self.roles.insert(conn, PlayerRole::default());
        self.order.push(conn);
        self.pending_pack.push(conn);
    }

    /// Enables inventories: role changes grant loadouts.
    pub fn set_inventories(&mut self, inventories: Inventories) {
        self.inventories = Some(inventories);
    }

    pub fn inventories(&self) -> Option<&Inventories> {
        self.inventories.as_ref()
    }

    pub fn inventories_mut(&mut self) -> Option<&mut Inventories> {
        self.inventories.as_mut()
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
        }
        true
    }

    pub fn on_disconnected(&mut self, conn: ConnectionId) {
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
        for conn in std::mem::take(&mut self.pending_stats) {
            self.send_stats(conn, players, server, now);
        }
        self.distribute_positions(players, server, ready_clients, now);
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
    ) {
        let dt = self.last_update.map_or(0.0, |t| now - t);
        self.last_update = Some(now);
        self.send_cooldown += dt;
        if self.send_cooldown < self.send_rate {
            return;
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
        let mut state = PlayerRole {
            role: r,
            ..self.roles.get(&conn).copied().unwrap_or_default()
        };
        if let Some((position, yaw)) = self.spawnpoints.get(r as i32, rng) {
            state.position = position;
            state.yaw = yaw;
        }
        self.roles.insert(conn, state);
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
            write_role_sync(
                &mut w,
                target.net_id,
                &state,
                receiver == conn,
                &self.waypoints,
            );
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
        let r = state.role;
        // IHealthbarRole.MaxHealth (SCPs get 10% more when overflowing) and the hume shield.
        let role_stats = self
            .spawnpoints
            .stats(r as i32)
            .filter(|_| state.is_alive());
        let mut health = role_stats.map_or(0.0, |s| s.max_health);
        if is_scp(r) && self.scps_overflowing {
            health *= 1.1;
        }
        for stat in class_changed(health, role_stats.and_then(|s| s.hume_shield), 0) {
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
