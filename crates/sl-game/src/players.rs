//! Player lifecycle: the host player, players joining (`OnServerAddPlayer`) and leaving, and the
//! per-frame steps that follow (`Start` on the next frame, `ServerTime` ticking).

use std::collections::HashMap;

use mirror_proto::{RemoteCall, function_hash};
use sl_net::server::RELIABLE;
use sl_net::world::{HOST_CONNECTION, World};
use sl_net::{ConnectionId, MirrorServer};

use crate::player::{PlayerError, PlayerFactory, PlayerIds};

pub(crate) mod ambient;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayerHandle {
    pub net_id: u32,
    pub player_id: i32,
}

/// The connection that events name when there is no player.
pub const NO_CONNECTION: ConnectionId = -1;
const FIRST_DUMMY_CONNECTION: ConnectionId = NO_CONNECTION - 1;

pub struct Players {
    pub factory: PlayerFactory,
    ids: PlayerIds,
    by_connection: HashMap<ConnectionId, PlayerHandle>,
    /// Virtual connections have no transport peer; real connections are positive and the host is 0.
    dummies: Vec<ConnectionId>,
    next_dummy_connection: ConnectionId,
    /// Players instantiated this frame; their `Start` runs on the next one.
    pending_start: Vec<ConnectionId>,
    /// `EncryptedChannelManager.ServerRandom`, generated once for the host.
    server_random: String,
    /// When the host player started (`InvokeRepeating("IncreaseTime", 1f, 1f)`).
    host_started: Option<f64>,
    ambient_sound: Option<ambient::AmbientSound>,
    server_time: i32,
    /// `PermissionsHandler.OverrideEnabled`, synced by every player's `QueryProcessor` when it
    /// starts.
    pub override_password_enabled: bool,
}

impl Players {
    pub fn new(factory: PlayerFactory, server_random: String) -> Self {
        Self {
            factory,
            ids: PlayerIds::default(),
            by_connection: HashMap::new(),
            dummies: Vec::new(),
            next_dummy_connection: FIRST_DUMMY_CONNECTION,
            pending_start: Vec::new(),
            server_random,
            host_started: None,
            ambient_sound: None,
            server_time: 0,
            override_password_enabled: false,
        }
    }

    /// A roster without world objects, for tests that only resolve connection identities.
    #[cfg(test)]
    pub(crate) fn test_roster(entries: &[(ConnectionId, u32)]) -> Self {
        let mut players = Self::new(PlayerFactory::test_stub(), String::new());
        for (index, &(conn, net_id)) in entries.iter().enumerate() {
            players.by_connection.insert(
                conn,
                PlayerHandle {
                    net_id,
                    player_id: index as i32 + 1,
                },
            );
        }
        players
    }

    pub fn get(&self, conn: ConnectionId) -> Option<PlayerHandle> {
        self.by_connection.get(&conn).copied()
    }

    /// Every connected player's connection, in a stable order (`ReferenceHub.AllHubs`).
    pub fn connections(&self) -> Vec<ConnectionId> {
        let mut out: Vec<ConnectionId> = self.by_connection.keys().copied().collect();
        out.sort_unstable();
        out
    }

    /// `EncryptedChannelManager.ServerRandom` of the host.
    pub fn server_random(&self) -> &str {
        &self.server_random
    }

    pub fn host(&self) -> Option<PlayerHandle> {
        self.get(HOST_CONNECTION)
    }

    /// The local host completed its component Start phase in this scene.
    pub(crate) fn has_started_host(&self, world: &World) -> bool {
        self.host_started.is_some()
            && self
                .host()
                .is_some_and(|host| world.get(host.net_id).is_some())
    }

    pub fn is_dummy(&self, conn: ConnectionId) -> bool {
        self.dummies.contains(&conn)
    }

    pub fn dummies(&self) -> &[ConnectionId] {
        &self.dummies
    }

    /// `DummyUtils.SpawnDummy`: instantiate the real player prefab without a transport peer.
    pub fn spawn_dummy(
        &mut self,
        world: &mut World,
        server: &mut MirrorServer,
        nickname: &str,
        now: f64,
    ) -> Result<(ConnectionId, PlayerHandle), PlayerError> {
        let conn = self.next_dummy_connection;
        let next = conn
            .checked_sub(1)
            .ok_or(PlayerError::DummyConnectionExhausted)?;
        let player_id = self.ids.allocate();
        let object = self.factory.instantiate(player_id).and_then(|mut object| {
            self.factory.set_dummy_nickname(&mut object, nickname)?;
            Ok(object)
        });
        let object = match object {
            Ok(object) => object,
            Err(error) => {
                self.ids.release(player_id);
                return Err(error);
            }
        };
        let Some(net_id) = world.add_player(server, conn, object, now) else {
            self.ids.release(player_id);
            return Err(PlayerError::DummyIdentityUnavailable);
        };
        self.next_dummy_connection = next;
        let handle = PlayerHandle { net_id, player_id };
        self.by_connection.insert(conn, handle);
        self.dummies.push(conn);
        self.pending_start.push(conn);
        Ok((conn, handle))
    }

    /// `StartHost`: the dedicated server's own player.
    pub fn spawn_host(
        &mut self,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Result<PlayerHandle, PlayerError> {
        let player_id = self.ids.allocate();
        let object = self.factory.instantiate(player_id)?;
        let net_id = world.add_host_player(server, object, now);
        let handle = PlayerHandle { net_id, player_id };
        self.by_connection.insert(HOST_CONNECTION, handle);
        self.pending_start.push(HOST_CONNECTION);
        self.ambient_sound = self.factory.ambient_sound();
        Ok(handle)
    }

    /// `AddPlayerMessage` → `OnServerAddPlayer`: instantiate the prefab and
    /// `AddPlayerForConnection`. `None` when the connection already has a player.
    pub fn on_add_player(
        &mut self,
        world: &mut World,
        server: &mut MirrorServer,
        conn: ConnectionId,
        now: f64,
    ) -> Result<Option<PlayerHandle>, PlayerError> {
        if self.by_connection.contains_key(&conn) {
            return Ok(None);
        }
        let player_id = self.ids.allocate();
        let object = self.factory.instantiate(player_id)?;
        let Some(net_id) = world.add_player(server, conn, object, now) else {
            self.ids.release(player_id);
            return Ok(None);
        };
        let handle = PlayerHandle { net_id, player_id };
        self.by_connection.insert(conn, handle);
        self.pending_start.push(conn);
        Ok(Some(handle))
    }

    /// The connection is gone: its objects are destroyed and the player id is freed
    /// (`ReferenceHub.OnDestroy`).
    pub fn on_disconnected(
        &mut self,
        world: &mut World,
        server: &mut MirrorServer,
        conn: ConnectionId,
        now: f64,
    ) {
        world.on_disconnected(server, conn, now);
        self.pending_start.retain(|c| *c != conn);
        self.dummies.retain(|c| *c != conn);
        if let Some(handle) = self.by_connection.remove(&conn) {
            self.ids.release(handle.player_id);
        }
    }

    /// Advance the stock host's ambient cue timer in gameplay time.
    pub fn update_ambient(
        &mut self,
        world: &World,
        server: &mut MirrorServer,
        now: f64,
        simulation_now: f64,
    ) {
        let Some(host) = self.host().filter(|_| self.host_started.is_some()) else {
            return;
        };
        let Some(ambient) = &mut self.ambient_sound else {
            return;
        };
        if let Some(cue) = ambient.tick(simulation_now) {
            world.send_rpc(
                server,
                RemoteCall {
                    net_id: host.net_id,
                    component_index: ambient.component,
                    function_hash: function_hash(ambient::PLAY_SOUND),
                    payload: cue.to_le_bytes().to_vec(),
                },
                true,
                RELIABLE,
                now,
            );
        }
    }

    /// One server frame, before the send tick.
    pub fn update(&mut self, world: &mut World, now: f64) -> Result<(), PlayerError> {
        for conn in std::mem::take(&mut self.pending_start) {
            let Some(handle) = self.by_connection.get(&conn) else {
                continue;
            };
            let Some(object) = world.get_mut(handle.net_id) else {
                continue;
            };
            let is_host = conn == HOST_CONNECTION;
            self.factory.start(
                object,
                is_host,
                &self.server_random,
                self.override_password_enabled,
            )?;
            if self.is_dummy(conn) {
                self.factory.start_dummy(object)?;
            }
            if is_host {
                self.host_started = Some(now);
            }
        }
        if let (Some(started), Some(host)) = (self.host_started, self.host()) {
            let seconds = (now - started).floor() as i32;
            if seconds > self.server_time
                && let Some(object) = world.get_mut(host.net_id)
            {
                self.server_time = seconds;
                self.factory.set_server_time(object, seconds)?;
            }
        }
        Ok(())
    }
}
