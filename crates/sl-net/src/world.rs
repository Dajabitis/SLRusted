//! Spawned objects and their observers: `NetworkServer.Spawn`, `AddPlayerForConnection`,
//! `SpawnObserversForConnection`, `Destroy` and the per-tick entity state broadcast.
//!
//! SCP:SL's `CustomInterestManagement` makes every ready connection observe every object that is
//! not force-hidden, which is what this implements.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use mirror_proto::component::{Component, serialize_server};
use mirror_proto::messages::write_entity_state;
use mirror_proto::{Message, NetworkWriter, RemoteCall, Spawn};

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

/// Delta serialization of one send tick: (owner, observers) payloads per net id. `BTreeMap`
/// keeps emission in net-id order, exactly like the legacy `World::entity_states` walk over
/// `objects`.
type TickSerialization = BTreeMap<u32, (Vec<u8>, Vec<u8>)>;

/// One object visible to one connection in the current send tick. The owner flag is cached in
/// the plan; every owner mutation goes through [`World::set_owner`], which invalidates `visible`
/// so the next emit uses the live value without another object lookup or serialization.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct VisibleState {
    net_id: u32,
    owner: bool,
}

type VisibleIds = Vec<VisibleState>;

/// Reused per-tick replication plan. `payloads` keeps the raw Mirror payloads for the legacy
/// [`World::entity_states`] API, `packed` keeps the same states as complete Mirror messages so
/// identical bytes are encoded only once per tick, and `visible` indexes the objects each
/// connection observes. Payloads and packed bytes are rebuilt when the send-tick time changes;
/// `visible` is also rebuilt when the observer set changes within the same tick.
#[derive(Default)]
struct TickPlan {
    payloads: TickSerialization,
    packed: TickSerialization,
    visible: HashMap<ConnectionId, VisibleIds>,
    visible_revision: u64,
    packed_time: Option<f64>,
}

#[derive(Default)]
pub struct World {
    objects: BTreeMap<u32, NetObject>,
    next_net_id: u32,
    players: HashMap<ConnectionId, u32>,
    plan: TickPlan,
    tick_time: Option<f64>,
    /// Bumped whenever identities are removed, so stale plugin handles can be rejected
    /// without an intervening lookup.
    lifecycle_epoch: u64,
    /// Bumped whenever an observer set or the object set changes. Used to rebuild only `visible`
    /// when a late observer would otherwise miss an already prepared tick.
    revision: u64,
}

impl World {
    pub fn new() -> Self {
        Self::default()
    }

    /// Bumped on identity removal; external handle caches compare this value.
    pub fn lifecycle_epoch(&self) -> u64 {
        self.lifecycle_epoch
    }

    /// The scene reload removes these identities on each client. Net IDs remain monotonic.
    pub fn clear_scene(&mut self) {
        self.lifecycle_epoch = self.lifecycle_epoch.wrapping_add(1);
        self.objects.clear();
        self.players.clear();
        self.tick_time = None;
        self.plan.payloads.clear();
        self.plan.packed.clear();
        self.plan.visible.clear();
        self.plan.packed_time = None;
        self.bump_revision();
        self.plan.visible_revision = self.revision;
    }

    fn bump_revision(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn get(&self, net_id: u32) -> Option<&NetObject> {
        self.objects.get(&net_id)
    }

    pub fn get_mut(&mut self, net_id: u32) -> Option<&mut NetObject> {
        self.objects.get_mut(&net_id)
    }

    /// Ownership changes are rare and always invalidate the per-connection owner flags. The
    /// payloads stay cached: like the legacy path, the owner receives the owner superset and
    /// every other observer receives the observer payload.
    fn set_owner(&mut self, net_id: u32, owner: Option<ConnectionId>) {
        let changed = match self.objects.get_mut(&net_id) {
            Some(object) if object.owner != owner => {
                object.owner = owner;
                true
            }
            _ => false,
        };
        if changed {
            self.bump_revision();
        }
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
        self.next_net_id = self
            .next_net_id
            .checked_add(1)
            .expect("net id space exhausted (u32 overflow)");
        let net_id = self.next_net_id;
        self.objects.insert(net_id, object);
        self.set_owner(net_id, owner);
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
        let reserved = self
            .next_net_id
            .checked_add(1)
            .expect("net id space exhausted (u32 overflow)");
        self.players.insert(conn, reserved);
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
        let reserved = self
            .next_net_id
            .checked_add(1)
            .expect("net id space exhausted (u32 overflow)");
        self.players.insert(HOST_CONNECTION, reserved);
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
        let first_observer = {
            let object = self.objects.get_mut(&net_id).unwrap();
            if !object.observers.insert(conn) {
                return;
            }
            object.observers.len() == 1
        };
        self.bump_revision();
        if first_observer {
            // The first observer starts from a clean slate (ClearAllComponentsDirtyBits).
            for c in &mut self.objects.get_mut(&net_id).unwrap().components {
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
        self.lifecycle_epoch = self.lifecycle_epoch.wrapping_add(1);
        // An in-flight send tick must not emit a state for an object that no longer exists.
        // Drop the cached bytes too so a later `ensure_packed` cannot resurrect a destroyed id.
        for states in self.plan.visible.values_mut() {
            states.retain(|state| state.net_id != net_id);
        }
        self.plan.payloads.remove(&net_id);
        self.plan.packed.remove(&net_id);
        self.bump_revision();
        for conn in object.observers {
            server.send(conn, &Message::ObjectDestroy { net_id }, RELIABLE, now);
        }
        self.players.retain(|_, id| *id != net_id);
    }

    /// `OnTransportDisconnected` → `DestroyPlayerForConnection`: owned objects are destroyed and
    /// the connection stops observing.
    pub fn on_disconnected(&mut self, server: &mut MirrorServer, conn: ConnectionId, now: f64) {
        let mut observer_changed = false;
        for object in self.objects.values_mut() {
            observer_changed |= object.observers.remove(&conn);
        }
        if observer_changed {
            self.bump_revision();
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
        // Discard both cached states and retained capacity for a departing connection.
        self.plan.visible.remove(&conn);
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

    /// Builds one replication plan for the whole send tick. Serialization (and the dirty-bit
    /// clear it performs) happens exactly as before: once per observed object, on the first
    /// entity-state request for this `now`. A clean object is skipped entirely: `serialize_server`
    /// would neither produce bytes nor clear any bits for it.
    fn prepare_tick(&mut self, now: f64) {
        #[cfg(feature = "profiling")]
        let _span = sl_profiling::begin(sl_profiling::scopes::REPLICATION);
        if self.tick_time == Some(now) {
            if self.plan.visible_revision != self.revision {
                self.rebuild_visible();
            }
            return;
        }
        self.plan.payloads.clear();
        // Reuse the reference vector across objects: `serialize_server` needs a slice of trait
        // objects, but object component storage should not be reallocated 950 times per tick.
        let mut components: Vec<&mut dyn Component> = Vec::new();
        for (net_id, object) in &mut self.objects {
            if object.observers.is_empty()
                || !object.components.iter().any(|c| c.state().is_dirty(now))
            {
                continue;
            }
            components.clear();
            components.extend(
                object
                    .components
                    .iter_mut()
                    .map(|c| &mut **c as &mut dyn Component),
            );
            let (owner, observers) = serialize_server(&mut components, false, now);
            if !owner.is_empty() || !observers.is_empty() {
                self.plan.payloads.insert(*net_id, (owner, observers));
            }
        }
        self.tick_time = Some(now);
        self.rebuild_visible();
    }

    /// Rebuilds only the per-connection index from cached payloads and live observer sets.
    /// Needed when an observer is added after `prepare_tick`: no component is serialized again
    /// and no dirty bit is cleared twice.
    fn rebuild_visible(&mut self) {
        for states in self.plan.visible.values_mut() {
            states.clear();
        }
        for &net_id in self.plan.payloads.keys() {
            let Some(object) = self.objects.get(&net_id) else {
                continue;
            };
            for conn in object.observers.iter().copied() {
                self.plan
                    .visible
                    .entry(conn)
                    .or_default()
                    .push(VisibleState {
                        net_id,
                        owner: object.owner == Some(conn),
                    });
            }
        }
        self.plan.visible_revision = self.revision;
    }

    /// Encodes each distinct payload once per send tick. The bytes are identical to
    /// `Message::EntityState { net_id, payload }.encode()`, including the Mirror message id.
    fn ensure_packed(&mut self, now: f64) {
        if self.plan.packed_time == Some(now) {
            return;
        }
        self.plan.packed.clear();
        let payloads = &self.plan.payloads;
        let packed = &mut self.plan.packed;
        for (&net_id, (owner, observers)) in payloads {
            let pack = |payload: &[u8]| {
                let mut w = NetworkWriter::new();
                write_entity_state(&mut w, net_id, payload);
                w.into_bytes()
            };
            let owner_packed = if owner.is_empty() {
                Vec::new()
            } else {
                pack(owner)
            };
            let observers_packed = if observers.is_empty() {
                Vec::new()
            } else {
                pack(observers)
            };
            packed.insert(net_id, (owner_packed, observers_packed));
        }
        self.plan.packed_time = Some(now);
    }

    /// `BroadcastToConnection`: entity states of everything `conn` observes, as owned
    /// `Message`s. Kept for callers that inspect messages instead of sending them.
    pub fn entity_states(&mut self, conn: ConnectionId, now: f64) -> Vec<Message> {
        self.prepare_tick(now);
        let mut messages = Vec::new();
        let Some(visible) = self.plan.visible.get(&conn) else {
            return messages;
        };
        messages.reserve(visible.len());
        for &state in visible {
            let Some((owner, observers)) = self.plan.payloads.get(&state.net_id) else {
                continue;
            };
            let payload = if state.owner { owner } else { observers };
            if payload.is_empty() {
                continue;
            }
            messages.push(Message::EntityState {
                net_id: state.net_id,
                payload: payload.clone(),
            });
        }
        messages
    }

    /// The wire-identical fast path: emits already packed `EntityState` messages for `conn`
    /// without cloning a payload or encoding the same state for every recipient.
    pub fn entity_states_packed(
        &mut self,
        conn: ConnectionId,
        now: f64,
        emit: &mut dyn FnMut(&[u8]),
    ) {
        self.prepare_tick(now);
        self.ensure_packed(now);
        let Some(visible) = self.plan.visible.get(&conn) else {
            return;
        };
        for &state in visible {
            let Some((owner, observers)) = self.plan.packed.get(&state.net_id) else {
                continue;
            };
            let packed = if state.owner { owner } else { observers };
            if !packed.is_empty() {
                emit(packed);
            }
        }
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

    fn packed_states(world: &mut World, conn: ConnectionId, now: f64) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        world.entity_states_packed(conn, now, &mut |bytes| out.push(bytes.to_vec()));
        out
    }

    fn encode_all(messages: &[Message]) -> Vec<Vec<u8>> {
        messages.iter().map(Message::encode).collect()
    }

    fn ready_observers(server: &mut MirrorServer, world: &mut World, count: ConnectionId) {
        for conn in 1..=count {
            server.on_connected(conn, 0.0);
            world.add_player(server, conn, NetObject::new(0, 99, vec![]), 0.0);
        }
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
    fn identity_removal_bumps_lifecycle_epoch() {
        let mut server = MirrorServer::new(ServerConfig::default());
        let mut world = World::new();
        let net_id = world.spawn(&mut server, NetObject::new(0, 7, vec![]), None, 0.0);
        let epoch = world.lifecycle_epoch();
        world.destroy(&mut server, net_id, 0.0);
        assert_eq!(world.lifecycle_epoch(), epoch + 1);
        let epoch = world.lifecycle_epoch();
        world.clear_scene();
        assert_eq!(world.lifecycle_epoch(), epoch + 1);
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

    #[test]
    fn packed_states_are_wire_identical_to_owned_messages() {
        let mut server = MirrorServer::new(ServerConfig::default());
        let mut world = World::new();
        let shared = world.spawn(
            &mut server,
            NetObject::new(0xAA, 7, vec![component(1)]),
            None,
            0.0,
        );
        let owned = world.spawn(
            &mut server,
            NetObject::new(0, 9, vec![component(2)]),
            Some(1),
            0.0,
        );
        world.get_mut(owned).unwrap().components[0]
            .state_mut()
            .sync_mode = SyncMode::Owner;
        ready_observers(&mut server, &mut world, 2);

        for id in [shared, owned] {
            world.get_mut(id).unwrap().components[0]
                .state_mut()
                .sync_vars
                .set(0, vec![0x42]);
        }

        let owned_to_1 = world.entity_states(1, 5.0);
        let owned_to_2 = world.entity_states(2, 5.0);
        assert_eq!(encode_all(&owned_to_1), packed_states(&mut world, 1, 5.0));
        assert_eq!(encode_all(&owned_to_2), packed_states(&mut world, 2, 5.0));

        // The owner receives owner-only and observer components; other clients only the latter.
        assert_eq!(owned_to_1.len(), 2);
        assert_eq!(owned_to_2.len(), 1);
        assert!(matches!(&owned_to_1[..], [a, b]
            if matches!(a, Message::EntityState { net_id, .. } if *net_id == shared)
                && matches!(b, Message::EntityState { net_id, .. } if *net_id == owned)));
        assert!(
            matches!(&owned_to_2[..], [Message::EntityState { net_id, .. }] if *net_id == shared)
        );

        // A repeated request inside the same tick does not reserialize or re-encode.
        assert_eq!(encode_all(&owned_to_1), packed_states(&mut world, 1, 5.0));
        assert!(packed_states(&mut world, 1, 6.0).is_empty());
    }

    #[test]
    fn packed_states_follow_dirty_ticks_and_lifecycle_changes() {
        let mut server = MirrorServer::new(ServerConfig::default());
        let mut world = World::new();
        let door = world.spawn(
            &mut server,
            NetObject::new(0xAA, 7, vec![component(1)]),
            Some(1),
            0.0,
        );
        ready_observers(&mut server, &mut world, 2);

        world.get_mut(door).unwrap().components[0]
            .state_mut()
            .sync_vars
            .set(0, vec![7]);
        let first = packed_states(&mut world, 1, 1.0);
        assert_eq!(first, packed_states(&mut world, 2, 1.0));
        assert_eq!(first.len(), 1);
        assert_eq!(packed_states(&mut world, 1, 1.0), first);

        // A change inside an already prepared tick stays cached, exactly like entity_states.
        world.get_mut(door).unwrap().components[0]
            .state_mut()
            .sync_vars
            .set(0, vec![8]);
        assert_eq!(packed_states(&mut world, 1, 1.0), first);
        assert_eq!(packed_states(&mut world, 1, 2.0).len(), 1);

        // Destroying an object removes it from the prepared plan even in the same tick.
        world.destroy(&mut server, door, 2.0);
        assert!(packed_states(&mut world, 1, 2.0).is_empty());
        assert!(packed_states(&mut world, 2, 2.0).is_empty());

        // A late-spawned object reaches the next send tick.
        let late = world.spawn(
            &mut server,
            NetObject::new(0xBB, 7, vec![component(3)]),
            Some(2),
            2.0,
        );
        assert!(packed_states(&mut world, 2, 2.0).is_empty());
        world.get_mut(late).unwrap().components[0]
            .state_mut()
            .sync_vars
            .set(0, vec![9]);
        assert_eq!(packed_states(&mut world, 2, 3.0).len(), 1);

        // A shared object survives a disconnect; only the departing observer loses its state.
        let shared = world.spawn(
            &mut server,
            NetObject::new(0xCC, 7, vec![component(4)]),
            None,
            3.0,
        );
        world.get_mut(shared).unwrap().components[0]
            .state_mut()
            .sync_vars
            .set(0, vec![10]);
        assert_eq!(packed_states(&mut world, 2, 4.0).len(), 1);
        assert_eq!(packed_states(&mut world, 1, 4.0).len(), 1);
        assert!(world.plan.visible.contains_key(&2));
        world.on_disconnected(&mut server, 2, 4.0);
        assert!(!world.plan.visible.contains_key(&2));
        assert!(packed_states(&mut world, 2, 4.0).is_empty());
        assert_eq!(packed_states(&mut world, 1, 4.0).len(), 1);

        world.clear_scene();
        assert!(packed_states(&mut world, 1, 4.0).is_empty());
    }

    #[test]
    fn clean_tick_does_not_build_visible_lists_for_empty_payloads() {
        let mut server = MirrorServer::new(ServerConfig::default());
        let mut world = World::new();
        let ids: Vec<u32> = (0..32)
            .map(|value| {
                world.spawn(
                    &mut server,
                    NetObject::new(0, 7, vec![component(value)]),
                    None,
                    0.0,
                )
            })
            .collect();
        ready_observers(&mut server, &mut world, 8);

        assert!(packed_states(&mut world, 1, 1.0).is_empty());
        assert!(
            world.plan.visible.is_empty(),
            "no object-observer pairs exist while every payload is empty"
        );

        for &id in &ids {
            world.get_mut(id).unwrap().components[0]
                .state_mut()
                .sync_vars
                .set(0, vec![0x42]);
        }
        assert_eq!(packed_states(&mut world, 1, 2.0).len(), ids.len());
        let retained: usize = world.plan.visible.values().map(Vec::capacity).sum();
        assert!(retained >= ids.len() * 8);

        assert!(packed_states(&mut world, 1, 3.0).is_empty());
        assert!(
            world.plan.visible.values().all(|states| states.is_empty()),
            "the next clean tick clears lists but keeps their capacity"
        );
        let still_retained: usize = world.plan.visible.values().map(Vec::capacity).sum();
        assert!(still_retained >= retained);
    }

    #[test]
    fn ownership_change_after_preparation_uses_the_live_owner_payload() {
        let mut server = MirrorServer::new(ServerConfig::default());
        let mut world = World::new();
        let id = world.spawn(
            &mut server,
            NetObject::new(0xAA, 7, vec![component(1)]),
            Some(1),
            0.0,
        );
        ready_observers(&mut server, &mut world, 2);
        world.get_mut(id).unwrap().components[0]
            .state_mut()
            .sync_mode = SyncMode::Owner;
        world.get_mut(id).unwrap().components[0]
            .state_mut()
            .sync_vars
            .set(0, vec![0x77]);

        assert_eq!(packed_states(&mut world, 1, 1.0).len(), 1);
        assert!(packed_states(&mut world, 2, 1.0).is_empty());

        // No public ownership-transfer API exists yet; the private setter models a future one.
        world.set_owner(id, Some(2));
        assert!(packed_states(&mut world, 1, 1.0).is_empty());
        assert_eq!(packed_states(&mut world, 2, 1.0).len(), 1);
    }

    #[test]
    fn shrink_disconnect_and_scene_reload_leave_no_stale_plan_entries() {
        let mut server = MirrorServer::new(ServerConfig::default());
        let mut world = World::new();
        let ids: Vec<u32> = (0..64)
            .map(|value| {
                world.spawn(
                    &mut server,
                    NetObject::new(0, 7, vec![component(value)]),
                    None,
                    0.0,
                )
            })
            .collect();
        ready_observers(&mut server, &mut world, 4);
        for &id in &ids {
            world.get_mut(id).unwrap().components[0]
                .state_mut()
                .sync_vars
                .set(0, vec![0xFF]);
        }
        assert_eq!(packed_states(&mut world, 1, 1.0).len(), ids.len());

        for &id in &ids[..32] {
            world.destroy(&mut server, id, 1.0);
            assert!(!world.plan.payloads.contains_key(&id));
            assert!(!world.plan.packed.contains_key(&id));
        }
        for &id in &ids[32..] {
            world.get_mut(id).unwrap().components[0]
                .state_mut()
                .sync_vars
                .set(0, vec![0xFE]);
        }
        assert_eq!(packed_states(&mut world, 1, 2.0).len(), 32);

        world.on_disconnected(&mut server, 3, 2.0);
        server.on_disconnected(3);
        assert!(!world.plan.visible.contains_key(&3));
        world.clear_scene();
        assert!(world.plan.payloads.is_empty());
        assert!(world.plan.packed.is_empty());
        assert!(world.plan.visible.values().all(Vec::is_empty));

        world
            .add_player(&mut server, 1, NetObject::new(0, 99, vec![]), 3.0)
            .unwrap();
        world
            .add_player(&mut server, 2, NetObject::new(0, 99, vec![]), 3.0)
            .unwrap();
        let fresh = world.spawn(
            &mut server,
            NetObject::new(0, 7, vec![component(9)]),
            None,
            3.0,
        );
        assert!(fresh > *ids.last().unwrap());
        world.get_mut(fresh).unwrap().components[0]
            .state_mut()
            .sync_vars
            .set(0, vec![3]);
        let to_first = packed_states(&mut world, 1, 4.0);
        let to_second = packed_states(&mut world, 2, 4.0);
        assert_eq!(to_first, to_second);
        assert_eq!(to_first.len(), 1);
    }

    #[test]
    fn net_ids_remain_monotonic_after_destroy_and_scene_reload() {
        let mut server = MirrorServer::new(ServerConfig::default());
        let mut world = World::new();
        let first = world.spawn(&mut server, NetObject::new(0, 7, vec![]), None, 0.0);
        world.destroy(&mut server, first, 0.0);
        let second = world.spawn(&mut server, NetObject::new(0, 7, vec![]), None, 0.0);
        assert!(second > first);
        world.clear_scene();
        let third = world.spawn(&mut server, NetObject::new(0, 7, vec![]), None, 0.0);
        assert!(third > second);
    }
}
