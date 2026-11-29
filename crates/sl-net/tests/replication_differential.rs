//! Byte-level differential tests for the optimized `TickPlan` replication path.
//!
//! The reference is a local model of the legacy send tick: serialize each observed object once
//! per `now`, then, for every ready connection, re-read the live observer set and owner and emit
//! the cached payload. Both models are fed identical operations and the complete encoded
//! `EntityState` messages are compared as bytes, not as checksums.

use std::collections::HashMap;

use mirror_proto::component::{Component, ComponentState, SyncMode, SyncVars, serialize_server};
use mirror_proto::messages::write_entity_state;
use mirror_proto::{Message, NetworkWriter};
use sl_net::world::{NetObject, World};
use sl_net::{ConnectionId, MirrorServer, ServerConfig, Transmit};

fn component(value: u8) -> Box<dyn Component> {
    Box::new(ComponentState::new(
        SyncVars::new(vec![1], vec![vec![value]]),
        0,
    ))
}

fn large_component(byte: u8, len: usize) -> Box<dyn Component> {
    Box::new(ComponentState::new(
        SyncVars::new(vec![1], vec![vec![byte; len]]),
        0,
    ))
}

fn object(value: u8) -> NetObject {
    NetObject::new(0xAA, 7, vec![component(value)])
}

fn empty_player() -> NetObject {
    NetObject::new(0, 99, vec![])
}

/// The pre-optimization `World::entity_states` algorithm, driven against its own `World`.
#[derive(Default)]
struct LegacyModel {
    payloads: HashMap<u32, (Vec<u8>, Vec<u8>)>,
    time: Option<f64>,
}

impl LegacyModel {
    fn states(&mut self, world: &mut World, conn: ConnectionId, now: f64) -> Vec<Vec<u8>> {
        if self.time != Some(now) {
            self.payloads.clear();
            let ids: Vec<u32> = world.objects().map(|(id, _)| id).collect();
            for id in ids {
                let Some(object) = world.get_mut(id) else {
                    continue;
                };
                if object.observers().next().is_none() {
                    continue;
                }
                let mut components: Vec<&mut dyn Component> = object
                    .components
                    .iter_mut()
                    .map(|c| &mut **c as &mut dyn Component)
                    .collect();
                let (owner, observers) = serialize_server(&mut components, false, now);
                if !owner.is_empty() || !observers.is_empty() {
                    self.payloads.insert(id, (owner, observers));
                }
            }
            self.time = Some(now);
        }

        let mut out = Vec::new();
        for (id, object) in world.objects() {
            if !object.observers().any(|observer| observer == conn) {
                continue;
            }
            let Some((owner, observers)) = self.payloads.get(&id) else {
                continue;
            };
            let payload = if object.owner() == Some(conn) {
                owner
            } else {
                observers
            };
            if payload.is_empty() {
                continue;
            }
            let mut writer = NetworkWriter::new();
            write_entity_state(&mut writer, id, payload);
            out.push(writer.into_bytes());
        }
        out
    }
}

fn packed(world: &mut World, conn: ConnectionId, now: f64) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    world.entity_states_packed(conn, now, &mut |bytes| out.push(bytes.to_vec()));
    out
}

/// Two independent worlds plus two identically driven servers. The reference world is only
/// read by [`LegacyModel`]; the optimized world is the one under test.
struct Pair {
    optimized: World,
    reference: World,
    optimized_server: MirrorServer,
    reference_server: MirrorServer,
    model: LegacyModel,
}

impl Pair {
    fn new() -> Self {
        Self {
            optimized: World::new(),
            reference: World::new(),
            optimized_server: MirrorServer::new(ServerConfig::default()),
            reference_server: MirrorServer::new(ServerConfig::default()),
            model: LegacyModel::default(),
        }
    }

    fn connect(&mut self, conn: ConnectionId) {
        if !self.optimized_server.connections().any(|c| c == conn) {
            self.optimized_server.on_connected(conn, 0.0);
            self.reference_server.on_connected(conn, 0.0);
        }
    }

    fn add_player(&mut self, conn: ConnectionId, now: f64) {
        self.connect(conn);
        let optimized =
            self.optimized
                .add_player(&mut self.optimized_server, conn, empty_player(), now);
        let reference =
            self.reference
                .add_player(&mut self.reference_server, conn, empty_player(), now);
        assert_eq!(optimized, reference, "identical player spawn order");
    }

    fn spawn(&mut self, value: u8, owner: Option<ConnectionId>, now: f64) -> u32 {
        self.spawn_impl(value, owner, false, now)
    }

    fn spawn_hidden(&mut self, value: u8, now: f64) -> u32 {
        self.spawn_impl(value, None, true, now)
    }

    fn spawn_impl(
        &mut self,
        value: u8,
        owner: Option<ConnectionId>,
        hidden: bool,
        now: f64,
    ) -> u32 {
        let mut optimized_object = object(value);
        let mut reference_object = object(value);
        optimized_object.force_hidden = hidden;
        reference_object.force_hidden = hidden;
        let optimized =
            self.optimized
                .spawn(&mut self.optimized_server, optimized_object, owner, now);
        let reference =
            self.reference
                .spawn(&mut self.reference_server, reference_object, owner, now);
        assert_eq!(optimized, reference, "identical spawn order");
        optimized
    }

    fn destroy(&mut self, id: u32, now: f64) {
        self.optimized.destroy(&mut self.optimized_server, id, now);
        self.reference.destroy(&mut self.reference_server, id, now);
    }

    fn disconnect(&mut self, conn: ConnectionId, now: f64) {
        self.optimized
            .on_disconnected(&mut self.optimized_server, conn, now);
        self.reference
            .on_disconnected(&mut self.reference_server, conn, now);
        self.optimized_server.on_disconnected(conn);
        self.reference_server.on_disconnected(conn);
    }

    fn clear_scene(&mut self) {
        self.optimized.clear_scene();
        self.reference.clear_scene();
    }

    fn set_value(&mut self, id: u32, value: u8) {
        for world in [&mut self.optimized, &mut self.reference] {
            world.get_mut(id).unwrap().components[0]
                .state_mut()
                .sync_vars
                .set(0, vec![value]);
        }
    }

    fn set_owner_only(&mut self, id: u32) {
        for world in [&mut self.optimized, &mut self.reference] {
            world.get_mut(id).unwrap().components[0]
                .state_mut()
                .sync_mode = SyncMode::Owner;
        }
    }

    /// A role change is a SyncVar value plus the prefab fields. Only the former reaches an
    /// entity state; the latter changes the next spawn, not the cached delta.
    fn change_role(&mut self, id: u32, scene_id: u64, asset_id: u32) {
        for world in [&mut self.optimized, &mut self.reference] {
            let object = world.get_mut(id).unwrap();
            object.scene_id = scene_id;
            object.asset_id = asset_id;
        }
    }

    fn assert_tick(&mut self, conns: &[ConnectionId], now: f64) {
        for &conn in conns {
            let expected = self.model.states(&mut self.reference, conn, now);
            let actual = packed(&mut self.optimized, conn, now);
            assert_eq!(actual, expected, "packed path, conn {conn} at now={now}");
            // The owned legacy API must agree with the packed production path too.
            let owned = self.optimized.entity_states(conn, now);
            let encoded: Vec<Vec<u8>> = owned.iter().map(Message::encode).collect();
            assert_eq!(encoded, expected, "owned API, conn {conn} at now={now}");
        }
    }
}

#[test]
fn spawn_destroy_recreate_and_owner_payloads_match_legacy() {
    let mut pair = Pair::new();
    pair.add_player(1, 0.0);
    pair.add_player(2, 0.0);

    let shared = pair.spawn(1, None, 0.0);
    let owned = pair.spawn(2, Some(1), 0.0);
    pair.set_owner_only(owned);
    pair.set_value(shared, 0x11);
    pair.set_value(owned, 0x22);
    pair.assert_tick(&[1, 2], 1.0);

    pair.destroy(shared, 1.0);
    pair.assert_tick(&[1, 2], 1.0);

    let replacement = pair.spawn(3, None, 1.0);
    assert!(replacement > owned, "net ids are never reused");
    pair.assert_tick(&[1, 2], 1.0);

    pair.set_value(replacement, 0x33);
    pair.set_value(owned, 0x44);
    pair.assert_tick(&[1, 2], 2.0);
}

#[test]
fn observers_visibility_reconnect_and_clear_scene_match_legacy() {
    let mut pair = Pair::new();
    pair.add_player(1, 0.0);

    let shared = pair.spawn(1, None, 0.0);
    let hidden = pair.spawn_hidden(2, 0.0);
    pair.set_value(shared, 0x44);
    pair.set_value(hidden, 0x55);
    pair.assert_tick(&[1], 1.0);
    assert_eq!(pair.reference.get(hidden).unwrap().observers().count(), 0);

    // A second player observes the already prepared object at the same `now`.
    pair.add_player(2, 1.0);
    pair.assert_tick(&[1, 2], 1.0);

    pair.disconnect(1, 1.0);
    pair.assert_tick(&[2], 1.0);

    // Reconnecting the same connection rebuilds its visible list from cached payloads.
    pair.add_player(1, 1.0);
    pair.assert_tick(&[1, 2], 1.0);

    pair.clear_scene();
    pair.assert_tick(&[1, 2], 1.0);
    let fresh = pair.spawn(3, None, 1.0);
    assert!(fresh > hidden);
    pair.assert_tick(&[1, 2], 1.0);
    pair.set_value(fresh, 0x66);
    pair.assert_tick(&[1, 2], 2.0);
}

#[test]
fn role_change_and_state_after_preparation_match_legacy() {
    let mut pair = Pair::new();
    pair.add_player(1, 0.0);
    pair.add_player(2, 0.0);
    let id = pair.spawn(1, Some(1), 0.0);
    pair.set_value(id, 0x01);
    pair.assert_tick(&[1, 2], 1.0);

    let before = packed(&mut pair.optimized, 1, 1.0);
    // A change after the plan has been prepared is not sent until the next tick, like legacy.
    pair.set_value(id, 0x02);
    pair.change_role(id, 0xBB, 123);
    pair.assert_tick(&[1, 2], 1.0);
    assert_eq!(packed(&mut pair.optimized, 1, 1.0), before);

    pair.assert_tick(&[1, 2], 2.0);
    assert_ne!(packed(&mut pair.optimized, 1, 2.0), before);
}

#[test]
fn repeated_preparation_and_round_restart_match_legacy() {
    let mut pair = Pair::new();
    pair.add_player(1, 0.0);
    let id = pair.spawn(1, None, 0.0);
    pair.set_value(id, 1);
    pair.assert_tick(&[1], 1.0);
    for _ in 0..3 {
        pair.assert_tick(&[1], 1.0);
    }

    pair.clear_scene();
    pair.assert_tick(&[1], 1.0);
    let fresh = pair.spawn(2, None, 1.0);
    pair.assert_tick(&[1], 1.0);
    pair.set_value(fresh, 2);
    pair.assert_tick(&[1], 2.0);
}

fn broadcast_tick(server: &mut MirrorServer, world: &mut World, packed_path: bool, now: f64) {
    if packed_path {
        server.broadcast_packed(now, |conn, emit| {
            world.entity_states_packed(conn, now, emit)
        });
    } else {
        server.broadcast(now, |conn| world.entity_states(conn, now));
    }
}

fn run_broadcast(packed_path: bool) -> Vec<Transmit> {
    // `mtu: 12` keeps the unreliable size math valid while capping the reliable channel at
    // ~393 KB, below the deliberately oversized 500 KB SyncVar.
    let mut server = MirrorServer::new(ServerConfig {
        mtu: 12,
        ..ServerConfig::default()
    });
    let mut world = World::new();
    let small = world.spawn(
        &mut server,
        NetObject::new(0, 7, vec![component(1)]),
        Some(1),
        0.0,
    );
    let oversized = world.spawn(
        &mut server,
        NetObject::new(0, 7, vec![large_component(0xAB, 500_000)]),
        None,
        0.0,
    );
    for conn in 1..=2 {
        server.on_connected(conn, 0.0);
        world.add_player(&mut server, conn, empty_player(), 0.0);
    }

    world.get_mut(small).unwrap().components[0]
        .state_mut()
        .sync_vars
        .set(0, vec![2]);
    world.get_mut(oversized).unwrap().components[0]
        .state_mut()
        .sync_vars
        .set(0, vec![0xAC; 500_000]);
    broadcast_tick(&mut server, &mut world, packed_path, 1.0);
    let mut out: Vec<Transmit> = std::iter::from_fn(|| server.poll_transmit()).collect();

    // Lifecycle churn inside the already prepared tick: destroy, respawn, then dirtied again.
    world.destroy(&mut server, small, 1.0);
    let replacement = world.spawn(
        &mut server,
        NetObject::new(0, 7, vec![component(3)]),
        Some(2),
        1.0,
    );
    world.get_mut(replacement).unwrap().components[0]
        .state_mut()
        .sync_vars
        .set(0, vec![4]);
    world.get_mut(oversized).unwrap().components[0]
        .state_mut()
        .sync_vars
        .set(0, vec![0xAD; 500_000]);
    broadcast_tick(&mut server, &mut world, packed_path, 2.0);
    out.extend(std::iter::from_fn(|| server.poll_transmit()));
    out
}

#[test]
fn broadcast_paths_match_with_churn_and_oversized_messages() {
    let legacy = run_broadcast(false);
    let packed_path = run_broadcast(true);
    assert_eq!(legacy, packed_path);
    assert!(
        legacy.iter().any(|t| t.channel == 0),
        "entity states use the reliable channel"
    );
    let bytes: usize = legacy.iter().map(|t| t.data.len()).sum();
    assert!(bytes > 0, "at least the small state must fit the MTU");
}
