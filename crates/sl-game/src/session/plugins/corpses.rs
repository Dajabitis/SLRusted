//! Ragdolls, the items that leave the Pocket Dimension, and what a plugin shows where they land.

use std::collections::{HashMap, VecDeque};

use mirror_proto::{NetworkWriter, pack};
use sl_map_editor::Pose;
use sl_net::server::RELIABLE;
use sl_net::world::World;
use sl_net::{ConnectionId, MirrorServer};

use super::decisions::{Hit, hit_of};
use crate::damage::{DamageHandler, RagdollInfo, RagdollRecord, SpawnRagdoll, translation};
use crate::objects::instantiate;
use crate::players::Players;
use crate::pocket_dimension::ItemAction;
use crate::session::Session;

/// A plugin that has not asked for this long is gone, and the server moves the items itself.
const HELD_SECONDS: f64 = 1.0;

/// The handlers of ragdolls that are gone, for a plugin that puts one somewhere else.
const MOST_HANDLERS: usize = 256;

const SINKHOLE: &str = "Sinkhole";

#[derive(Default)]
pub(in crate::session) struct Corpses {
    /// Until when a plugin moves the items.
    held_until: Option<f64>,
    waiting: VecDeque<ItemAction>,
    handlers: HashMap<u32, DamageHandler>,
    handler_order: VecDeque<u32>,
}

/// Where a ragdoll goes and whose it is.
#[derive(Clone, Copy, Debug)]
pub struct RagdollPlace<'a> {
    pub role: i8,
    pub nickname: &'a str,
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    /// `[0.0; 3]` for the usual one.
    pub scale: [f32; 3],
    pub owner: Option<ConnectionId>,
}

/// What plugins read of a ragdoll besides its [`RagdollInfo`].
#[derive(Clone, Debug)]
pub struct RagdollDetails<'a> {
    pub info: &'a RagdollInfo,
    pub hit: Hit,
    pub room: Option<usize>,
    pub consumed: bool,
}

impl Session {
    /// Takes the next warning or return from a plugin's queue, and leaves both to it from now on.
    pub fn plugin_next_pocket_action(&mut self, now: f64) -> Option<ItemAction> {
        self.plugin_corpses.held_until = Some(now + HELD_SECONDS);
        self.plugin_corpses.waiting.pop_front()
    }

    /// Those that the server carries out itself.
    pub(in crate::session) fn hold_pocket_actions(
        &mut self,
        actions: Vec<ItemAction>,
        now: f64,
    ) -> Vec<ItemAction> {
        let corpses = &mut self.plugin_corpses;
        if corpses.held_until.is_none_or(|until| now > until) {
            corpses.held_until = None;
            return corpses.waiting.drain(..).chain(actions).collect();
        }
        let (own, held) = actions
            .into_iter()
            .partition(|action| matches!(action, ItemAction::Destroy { .. }));
        corpses.waiting.extend(held);
        own
    }

    /// The ragdolls that are there, those that a plugin has made included.
    pub fn plugin_ragdolls(&self, world: &World) -> Vec<u32> {
        let mut ids: Vec<_> = self
            .ragdoll_infos()
            .map(|(id, _)| id)
            .filter(|&id| world.get(id).is_some())
            .collect();
        ids.sort_unstable();
        ids
    }

    pub fn plugin_ragdoll(&mut self, net_id: u32, world: &World) -> Option<RagdollDetails<'_>> {
        world.get(net_id)?;
        let handler = self.ragdolls.info(net_id)?.handler.clone();
        let hit = hit_of(&handler);
        self.plugin_corpses.keep(net_id, handler);
        let info = self.ragdolls.info(net_id)?;
        Some(RagdollDetails {
            info,
            hit,
            room: self.rooms.room_at(info.position, self.physics.as_ref()),
            consumed: self
                .ragdoll_records
                .get(&net_id)
                .is_some_and(|record| record.consumed),
        })
    }

    /// `RagdollManager.ServerCreateRagdoll`. `cause` is a ragdoll, also one that is gone, that
    /// says how they died; without one it is nobody knows how.
    pub fn plugin_spawn_ragdoll(
        &mut self,
        place: &RagdollPlace<'_>,
        cause: u32,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Option<u32> {
        let handler = self
            .plugin_corpses
            .handlers
            .get(&cause)
            .cloned()
            .unwrap_or_else(|| DamageHandler::universal(0.0, translation::UNKNOWN));
        let owner_player_id = place
            .owner
            .and_then(|conn| players.get(conn))
            .map_or(0, |handle| handle.player_id);
        let net_id = self.ragdolls.spawn_at(
            world,
            server,
            &self.waypoints,
            SpawnRagdoll {
                role: place.role,
                nickname: place.nickname,
                handler: &handler,
                velocity: [0.0; 3],
                position: place.position,
                rotation: place.rotation,
                scale: place.scale,
                owner_player_id,
                unit_name_id: 0,
                disguise_role: None,
            },
            now,
        )?;
        self.ragdolls_alive.push((net_id, now));
        self.ragdoll_records.insert(
            net_id,
            RagdollRecord {
                net_id,
                owner: place.owner,
                owner_player_id,
                role: place.role,
                position: place.position,
                creation_time: now,
                attacker_handler: handler.attacker.is_some(),
                dead_zombie: false,
                consumed: false,
            },
        );
        Some(net_id)
    }

    /// `NetworkServer.Destroy` for a ragdoll or a sinkhole of a plugin. Nothing else.
    pub fn plugin_destroy_corpse(
        &mut self,
        net_id: u32,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        if !self.remove_plugin_sinkhole(net_id) && !self.remove_ragdoll(net_id) {
            return false;
        }
        world.destroy(server, net_id, now);
        true
    }

    /// Everything the server knows of a ragdoll but the object itself.
    pub(in crate::session) fn remove_ragdoll(&mut self, net_id: u32) -> bool {
        self.ragdolls_alive.retain(|(id, _)| *id != net_id);
        self.ragdoll_records.remove(&net_id);
        let known = self.ragdolls.forget(net_id);
        if known {
            self.pending_scp3114_ragdoll_removals.push(net_id);
        }
        known
    }

    /// The `Sinkhole` prefab. It slows those whom a plugin lets it, asked with `action::SINKHOLE`.
    #[allow(clippy::too_many_arguments)]
    pub fn plugin_spawn_sinkhole(
        &mut self,
        position: [f32; 3],
        rotation: [f32; 4],
        scale: [f32; 3],
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Option<u32> {
        let mut object = instantiate(&self.map_hazard_prefab(SINKHOLE)?);
        (object.position, object.rotation, object.scale) = (position, rotation, scale);
        let net_id = world.spawn(server, object, None, now);
        let pose = Pose {
            position,
            rotation,
            scale,
        };
        self.add_plugin_sinkhole(net_id, pose);
        Some(net_id)
    }

    /// A weapon whose `ImpactEffectsModule` shows a decal, and the index of the module.
    pub fn plugin_impact_module(&self) -> Option<(i32, u8)> {
        self.inventories
            .as_ref()?
            .firearms
            .templates
            .impact_module()
    }

    /// `AutosyncRpc` to everybody.
    pub fn plugin_send_autosync(
        &self,
        serial: u16,
        item_type: i32,
        payload: &[u8],
        server: &mut MirrorServer,
        now: f64,
    ) {
        let mut writer = NetworkWriter::new();
        crate::firearms::write_autosync(&mut writer, serial, item_type, payload);
        let packed = pack(self.network.autosync_id, writer.as_bytes());
        for conn in server.connections().collect::<Vec<_>>() {
            if server.is_ready(conn) {
                server.send_packed(conn, &packed, RELIABLE, now);
            }
        }
    }
}

impl Corpses {
    fn keep(&mut self, net_id: u32, handler: DamageHandler) {
        if self.handlers.insert(net_id, handler).is_some() {
            return;
        }
        self.handler_order.push_back(net_id);
        if self.handler_order.len() > MOST_HANDLERS
            && let Some(oldest) = self.handler_order.pop_front()
        {
            self.handlers.remove(&oldest);
        }
    }
}
