//! Spawned objects and their observers: `NetworkServer.Spawn`, `AddPlayerForConnection`,
//! `SpawnObserversForConnection`, `Destroy` and the per-tick entity state broadcast.
//!
//! SCP:SL's `CustomInterestManagement` makes every ready connection observe every object that is
//! not force-hidden, which is what this implements.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use mirror_proto::component::{Component, serialize_server};
use mirror_proto::{Message, RemoteCall, Spawn};

use crate::server::{ConnectionId, MirrorServer, RELIABLE};

/// `NetworkServer.localConnection`'s id.
pub const HOST_CONNECTION: ConnectionId = 0;

/// A networked object (`NetworkIdentity`) with its components in `NetworkBehaviours` order.
pub struct NetObject {
    pub scene_id: u64,
    pub asset_id: u32,
    pub server_only: bool,
    /// `Visibility.ForceHidden`.
    pub force_hidden: bool,
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
    pub components: Vec<Box<dyn Component>>,
    owner: Option<ConnectionId>,
    observers: BTreeSet<ConnectionId>,
}

impl NetObject {
    pub fn new(scene_id: u64, asset_id: u32, components: Vec<Box<dyn Component>>) -> Self {
        Self {
            scene_id,
            asset_id,
            server_only: false,
            force_hidden: false,
            position: [0.0; 3],
            rotation: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0; 3],
            components,
            owner: None,
            observers: BTreeSet::new(),
        }
    }

    pub fn owner(&self) -> Option<ConnectionId> {
        self.owner
    }

    pub fn observers(&self) -> impl Iterator<Item = ConnectionId> + '_ {
        self.observers.iter().copied()
    }

    fn components_mut(&mut self) -> Vec<&mut dyn Component> {
        self.components
            .iter_mut()
            .map(|c| &mut **c as &mut dyn Component)
            .collect()
    }
}

/// Delta serialization of one send tick: (owner, observers) payloads per net id.
type TickSerialization = HashMap<u32, (Vec<u8>, Vec<u8>)>;

#[derive(Default)]
pub struct World {
    objects: BTreeMap<u32, NetObject>,
    next_net_id: u32,
    players: HashMap<ConnectionId, u32>,
    /// Reused serialization cache: cleared and refilled each send tick instead of allocating
    /// a fresh HashMap (and rehashing every net id) per tick.
    tick_cache: TickSerialization,
    tick_time: Option<f64>,
}

impl World {
    pub fn new() -> Self {
        Self::default()
    }

    /// The scene reload removes these identities on each client. Net IDs remain monotonic.
    pub fn clear_scene(&mut self) {
        self.objects.clear();
        self.players.clear();
        self.tick_time = None;
        self.tick_cache.clear();
    }

    pub fn get(&self, net_id: u32) -> Option<&NetObject> {
        self.objects.get(&net_id)
    }

    pub fn get_mut(&mut self, net_id: u32) -> Option<&mut NetObject> {
        self.objects.get_mut(&net_id)
    }

    pub fn objects(&self) -> impl Iterator<Item = (u32, &NetObject)> {
        self.objects.iter().map(|(id, o)| (*id, o))
    }

    /// The player object of a connection (`conn.identity`).
    pub fn player(&self, conn: ConnectionId) -> Option<u32> {
        self.players.get(&conn).copied()
    }

    /// `NetworkServer.Spawn`: assigns the next netId and shows the object to every ready
    /// connection.
    pub fn spawn(
        &mut self,
        server: &mut MirrorServer,
        object: NetObject,
        owner: Option<ConnectionId>,
        now: f64,
    ) -> u32 {
        self.next_net_id += 1;
        let net_id = self.next_net_id;
        let mut object = object;
        object.owner = owner;
        self.objects.insert(net_id, object);
        if !self.objects[&net_id].force_hidden {
            let ready: Vec<ConnectionId> = server
                .connections()
                .filter(|c| server.is_ready(*c))
                .collect();
            for conn in ready {
                self.add_observer(server, net_id, conn, now);
            }
        }
        net_id
    }

    /// `AddPlayerForConnection`: the connection becomes ready, gets every existing object, then
    /// the player object is spawned for everyone. `None` if the connection already has a player.
    pub fn add_player(
        &mut self,
        server: &mut MirrorServer,
        conn: ConnectionId,
        object: NetObject,
        now: f64,
    ) -> Option<u32> {
        if self.players.contains_key(&conn) {
            return None;
        }
        // conn.identity is set before the net id exists; reserve the id it will get.
        self.players.insert(conn, self.next_net_id + 1);
        server.set_ready(conn);
        self.spawn_observers_for_connection(server, conn, now);
        Some(self.spawn(server, object, Some(conn), now))
    }

    /// The host's own player (`StartHost`): owned by the local connection 0, which is not a
    /// network peer, so remote clients see it as any other player.
    pub fn add_host_player(
        &mut self,
        server: &mut MirrorServer,
        object: NetObject,
        now: f64,
    ) -> u32 {
        self.players.insert(HOST_CONNECTION, self.next_net_id + 1);
        self.spawn(server, object, Some(HOST_CONNECTION), now)
    }

    /// `ReadyMessage`: only a connection that already has a player gets the objects again.
    pub fn on_ready(&mut self, server: &mut MirrorServer, conn: ConnectionId, now: f64) {
        if self.players.contains_key(&conn) {
            self.spawn_observers_for_connection(server, conn, now);
        }
    }

    fn spawn_observers_for_connection(
        &mut self,
        server: &mut MirrorServer,
        conn: ConnectionId,
        now: f64,
    ) {
        if !server.is_ready(conn) {
            return;
        }
        server.send(conn, &Message::ObjectSpawnStarted, RELIABLE, now);
        let ids: Vec<u32> = self
            .objects
            .iter()
            .filter(|(_, o)| !o.force_hidden)
            .map(|(id, _)| *id)
            .collect();
        for net_id in ids {
            self.add_observer(server, net_id, conn, now);
        }
        server.send(conn, &Message::ObjectSpawnFinished, RELIABLE, now);
    }

    /// `NetworkIdentity.AddObserver` + `ShowForConnection`.
    fn add_observer(
        &mut self,
        server: &mut MirrorServer,
        net_id: u32,
        conn: ConnectionId,
        now: f64,
    ) {
        let object = self.objects.get_mut(&net_id).unwrap();
        if !object.observers.insert(conn) {
            return;
        }
        if object.observers.len() == 1 {
            // The first observer starts from a clean slate (ClearAllComponentsDirtyBits).
            for c in &mut object.components {
                c.state_mut().clear_dirty(now);
            }
        }
        self.send_spawn(server, net_id, conn, now);
    }

    /// `SendSpawnMessage`.
    fn send_spawn(&mut self, server: &mut MirrorServer, net_id: u32, conn: ConnectionId, now: f64) {
        let is_local_player = self.players.get(&conn) == Some(&net_id);
        let object = self.objects.get_mut(&net_id).unwrap();
        if object.server_only {
            return;
        }
        let is_owner = object.owner == Some(conn);
        let payload = if object.components.is_empty() {
            None
        } else {
            let (owner, observers) = serialize_server(&mut object.components_mut(), true, now);
            Some(if is_owner { owner } else { observers })
        };
        let spawn = Spawn {
            net_id,
            is_local_player,
            is_owner,
            scene_id: object.scene_id,
            asset_id: object.asset_id,
            position: object.position,
            rotation: object.rotation,
            scale: object.scale,
            payload,
        };
        server.send(conn, &Message::Spawn(spawn), RELIABLE, now);
    }

    /// `NetworkServer.Destroy`: observers get `ObjectDestroyMessage`.
    pub fn destroy(&mut self, server: &mut MirrorServer, net_id: u32, now: f64) {
        let Some(object) = self.objects.remove(&net_id) else {
            return;
        };
        for conn in object.observers {
            server.send(conn, &Message::ObjectDestroy { net_id }, RELIABLE, now);
        }
        self.players.retain(|_, id| *id != net_id);
    }

    /// `OnTransportDisconnected` → `DestroyPlayerForConnection`: owned objects are destroyed and
    /// the connection stops observing.
    pub fn on_disconnected(&mut self, server: &mut MirrorServer, conn: ConnectionId, now: f64) {
        for object in self.objects.values_mut() {
            object.observers.remove(&conn);
        }
        let owned: Vec<u32> = self
            .objects
            .iter()
            .filter(|(_, o)| o.owner == Some(conn))
            .map(|(id, _)| *id)
            .collect();
        for net_id in owned {
            self.destroy(server, net_id, now);
        }
        self.players.remove(&conn);
    }

    /// `ClientRpc` (`SendToReadyObservers`, owner included unless `include_owner` is false).
    pub fn send_rpc(
        &self,
        server: &mut MirrorServer,
        call: RemoteCall,
        include_owner: bool,
        channel: u8,
        now: f64,
    ) {
        let Some(object) = self.objects.get(&call.net_id) else {
            return;
        };
        let message = Message::Rpc(call);
        for &conn in &object.observers {
            if (include_owner || object.owner != Some(conn)) && server.is_ready(conn) {
                server.send(conn, &message, channel, now);
            }
        }
    }

    /// `TargetRpc` to one connection (the owner when `conn` is `None`).
    pub fn send_target_rpc(
        &self,
        server: &mut MirrorServer,
        call: RemoteCall,
        conn: Option<ConnectionId>,
        channel: u8,
        now: f64,
    ) {
        let Some(object) = self.objects.get(&call.net_id) else {
            return;
        };
        let Some(conn) = conn.or(object.owner) else {
            return;
        };
        server.send(conn, &Message::Rpc(call), channel, now);
    }

    /// `BroadcastToConnection`: entity states of everything `conn` observes. Each object is
    /// serialized once per send tick (identified by `now`), which also clears its dirty bits.
    pub fn entity_states(&mut self, conn: ConnectionId, now: f64) -> Vec<Message> {
        if self.tick_time != Some(now) {
            self.tick_cache.clear();
            for (net_id, object) in &mut self.objects {
                if !object.observers.is_empty() {
                    let (owner, observers) =
                        serialize_server(&mut object.components_mut(), false, now);
                    if !owner.is_empty() || !observers.is_empty() {
                        self.tick_cache.insert(*net_id, (owner, observers));
                    }
                }
            }
            self.tick_time = Some(now);
        }
        let mut messages = Vec::new();
        for (net_id, object) in &self.objects {
            if !object.observers.contains(&conn) {
                continue;
            }
            let Some((owner, observers)) = self.tick_cache.get(net_id) else {
                continue;
            };
            let payload = if object.owner == Some(conn) {
                owner
            } else {
                observers
            };
            if !payload.is_empty() {
                messages.push(Message::EntityState {
                    net_id: *net_id,
                    payload: payload.clone(),
                });
            }
        }
        messages
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::ServerConfig;
    use mirror_proto::component::{ComponentState, SyncMode, SyncVars};
    use mirror_proto::unbatch;

    fn component(value: u8) -> Box<dyn Component> {
        Box::new(ComponentState::new(
            SyncVars::new(vec![1], vec![vec![value]]),
            0,
        ))
    }

    fn sent(server: &mut MirrorServer, now: f64) -> HashMap<ConnectionId, Vec<Message>> {
        server.broadcast(now, |_| vec![]);
        let mut out: HashMap<ConnectionId, Vec<Message>> = HashMap::new();
        while let Some(t) = server.poll_transmit() {
            for m in unbatch(&t.data).unwrap().1 {
                let m = Message::decode(m).unwrap().unwrap();
                if !matches!(
                    m,
                    Message::TimeSnapshot | Message::Scene { .. } | Message::Ping { .. }
                ) {
                    out.entry(t.conn).or_default().push(m);
                }
            }
        }
        out
    }

    fn spawned(m: &Message) -> (u32, bool, bool, u64) {
        match m {
            Message::Spawn(s) => (s.net_id, s.is_local_player, s.is_owner, s.scene_id),
            other => panic!("expected a spawn, got {other:?}"),
        }
    }

    #[test]
    fn players_join_see_each_other_and_leave() {
        let mut server = MirrorServer::new(ServerConfig::default());
        let mut world = World::new();
        let door = world.spawn(
            &mut server,
            NetObject::new(0xAA, 7, vec![component(1)]),
            None,
            0.0,
        );
        let empty = world.spawn(&mut server, NetObject::new(0xBB, 7, vec![]), None, 0.0);
        assert_eq!((door, empty), (1, 2));

        server.on_connected(1, 0.0);
        world.on_ready(&mut server, 1, 0.1);
        assert!(
            sent(&mut server, 0.1).is_empty(),
            "Ready without a player spawns nothing"
        );
        let p1 = world
            .add_player(
                &mut server,
                1,
                NetObject::new(0, 99, vec![component(5)]),
                0.2,
            )
            .unwrap();
        let out = sent(&mut server, 0.2).remove(&1).unwrap();
        assert_eq!(out[0], Message::ObjectSpawnStarted);
        assert_eq!(spawned(&out[1]), (door, false, false, 0xAA));
        assert_eq!(spawned(&out[2]), (empty, false, false, 0xBB));
        assert!(matches!(&out[2], Message::Spawn(s) if s.payload.is_none()));
        assert_eq!(out[3], Message::ObjectSpawnFinished);
        assert_eq!(spawned(&out[4]), (p1, true, true, 0));
        assert_eq!(out.len(), 5);

        server.on_connected(2, 0.3);
        let p2 = world
            .add_player(
                &mut server,
                2,
                NetObject::new(0, 99, vec![component(6)]),
                0.3,
            )
            .unwrap();
        let mut out = sent(&mut server, 0.3);
        let to_2 = out.remove(&2).unwrap();
        assert_eq!(
            to_2.iter()
                .filter(|m| matches!(m, Message::Spawn(_)))
                .map(spawned)
                .collect::<Vec<_>>(),
            vec![
                (door, false, false, 0xAA),
                (empty, false, false, 0xBB),
                (p1, false, false, 0),
                (p2, true, true, 0)
            ]
        );
        assert_eq!(
            out.remove(&1)
                .unwrap()
                .iter()
                .map(spawned)
                .collect::<Vec<_>>(),
            vec![(p2, false, false, 0)]
        );

        // A SyncVar change reaches every observer once per tick.
        let state = world.get_mut(door).unwrap().components[0].state_mut();
        state.sync_vars.set(0, vec![9]);
        let s1 = world.entity_states(1, 1.0);
        let s2 = world.entity_states(2, 1.0);
        assert_eq!(s1, s2);
        assert!(matches!(&s1[..], [Message::EntityState { net_id, .. }] if *net_id == door));
        assert!(world.entity_states(1, 2.0).is_empty());

        // Owner-only components are not sent to other observers.
        let player = world.get_mut(p1).unwrap().components[0].state_mut();
        player.sync_mode = SyncMode::Owner;
        player.sync_vars.set(0, vec![8]);
        assert_eq!(world.entity_states(1, 3.0).len(), 1);
        assert!(world.entity_states(2, 3.0).is_empty());

        world.on_disconnected(&mut server, 2, 4.0);
        server.on_disconnected(2);
        assert_eq!(
            sent(&mut server, 4.0).remove(&1).unwrap(),
            vec![Message::ObjectDestroy { net_id: p2 }]
        );
        assert!(world.get(p2).is_none());
        assert_eq!(world.player(1), Some(p1));
    }
}
