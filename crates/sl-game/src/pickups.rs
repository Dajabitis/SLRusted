//! Network objects for floor pickups selected by the map distributor.

use serde_json::json;
use sl_mapgen::pickups::SpawnedPickup;
use sl_net::world::NetObject;
use sl_proto::{ObjectTemplate, Schema};

use crate::objects::{ObjectError, instantiate, set_sync_var};

use crate::inventory::Inventories;
use crate::players::Players;
use crate::roles::PlayerRole;
use crate::waypoints::Waypoints;
use mirror_proto::{NetworkReader, NetworkWriter, message_id, pack};
use sl_net::server::RELIABLE;
use sl_net::world::World;
use sl_net::{ConnectionId, MirrorServer};
use std::collections::HashMap;

pub const SEARCH_REQUEST: &str = "InventorySystem.Searching.SearchRequest";
pub const SEARCH_SESSION: &str = "InventorySystem.Searching.SearchSession";
pub const SEARCH_INVALIDATION: &str = "InventorySystem.Searching.SearchInvalidation";

struct Pickup {
    item: i32,
    serial: u16,
    weight: f32,
    component: usize,
    info_index: usize,
    flags: u8,
    from_locker: bool,
    radio_fields: Option<(usize, usize)>,
    ammo_index: Option<usize>,
}

#[derive(Clone, Copy, Debug)]
pub struct PickupView {
    pub net_id: u32,
    pub item_type: i32,
    pub serial: u16,
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    pub locked: bool,
    pub saved_ammo: Option<u16>,
}

#[derive(Clone, Copy)]
struct Search {
    id: u8,
    target: u32,
    finish: f64,
}

#[derive(Default)]
pub struct Searches {
    schema: Option<std::sync::Arc<Schema>>,
    catalog: HashMap<i32, (ObjectTemplate, Option<f32>)>,
    pickups: HashMap<u32, Pickup>,
    active: HashMap<ConnectionId, Search>,
    last_request: HashMap<ConnectionId, f64>,
    objective_blacklisted_serials: std::collections::HashSet<u16>,
    objective_pickups: Vec<(ConnectionId, i32)>,
    collected_pickups: Vec<u32>,
}

impl Searches {
    pub fn with_schema(schema: std::sync::Arc<Schema>) -> Self {
        Self {
            schema: Some(schema),
            ..Default::default()
        }
    }

    /// Completed ordinary pickups eligible for `ScpItemPickupObjective`.
    pub fn take_objective_pickups(&mut self) -> Vec<(ConnectionId, i32)> {
        std::mem::take(&mut self.objective_pickups)
    }

    /// Pickup `net_id`s removed from the world by collection since the last call (used to notify
    /// `Lockers` / `MicroHIDPedestal`).
    pub fn take_collected_pickups(&mut self) -> Vec<u32> {
        std::mem::take(&mut self.collected_pickups)
    }

    pub fn reset_objectives(&mut self) {
        self.objective_blacklisted_serials.clear();
        self.objective_pickups.clear();
    }

    #[allow(clippy::too_many_arguments)]
    pub fn drop_item(
        &mut self,
        conn: ConnectionId,
        serial: u16,
        position: [f32; 3],
        inventories: &mut Inventories,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
        waypoints: &Waypoints,
    ) -> Option<u32> {
        let schema = self.schema.as_ref()?;
        let (_, item_type) = inventories
            .items(conn)
            .into_iter()
            .find(|(s, _)| *s == serial)?;
        if inventories.on_before_drop(serial, item_type) == crate::firearms::DropAction::Destroy {
            if !inventories.allow_holster(serial) {
                return None;
            }
            inventories.consume(conn, serial, players, world, server, now);
            return None;
        }
        let (template, default_weight) = self.catalog.get(&item_type)?.clone();
        let weight = inventories.pickup_weight(serial, default_weight);
        let pickup = SpawnedPickup {
            item_type,
            position,
            rotation: [0.0, 0.0, 0.0, 1.0],
            weight,
            locked: false,
            source: sl_mapgen::pickups::PickupSource::Spawnpoint("dropped".into()),
            deferred: None,
        };
        let mut object = instantiate_pickup(schema, &template, &pickup, serial, waypoints).ok()?;
        inventories
            .apply_pickup_state(schema, &template, &mut object, serial)
            .ok()?;
        inventories.release_item(conn, serial, players, world, server, now)?;
        let id = world.spawn(server, object, None, now);
        self.register(world, id, &template);
        Some(id)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn drop_ammo(
        &mut self,
        conn: ConnectionId,
        item_type: i32,
        amount: u16,
        position: [f32; 3],
        inventories: &mut Inventories,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
        waypoints: &Waypoints,
    ) -> Option<u32> {
        if amount == 0
            || !inventories.is_ammo(item_type)
            || inventories.reserve_ammo(conn, item_type) < amount
        {
            return None;
        }
        let schema = self.schema.as_ref()?;
        let (template, _) = self.catalog.get(&item_type)?.clone();
        let pickup = SpawnedPickup {
            item_type,
            position,
            rotation: [0.0, 0.0, 0.0, 1.0],
            weight: Some((0.25f32 as f64 + amount as f64 * 0.01f32 as f64) as f32),
            locked: false,
            source: sl_mapgen::pickups::PickupSource::Spawnpoint("dropped ammo".into()),
            deferred: None,
        };
        let mut object = instantiate_pickup(
            schema,
            &template,
            &pickup,
            inventories.next_serial(),
            waypoints,
        )
        .ok()?;
        let b = template
            .behaviours
            .iter()
            .find(|b| b.sync_var_index("SavedAmmo").is_some())?;
        set_sync_var(
            schema,
            &template,
            &mut object,
            &b.script,
            "SavedAmmo",
            json!(amount),
        )
        .ok()?;
        if !inventories.remove_ammo(conn, item_type, amount, players, world, server, now) {
            return None;
        }
        let id = world.spawn(server, object, None, now);
        self.register(world, id, &template);
        Some(id)
    }
    pub fn add_template(&mut self, item_type: i32, template: ObjectTemplate, weight: Option<f32>) {
        self.catalog.insert(item_type, (template, weight));
    }

    /// `InventoryItemProvider.SpawnPreviousInventoryPickups`: armor stays on the ground.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn reclaim_after_escape(
        &mut self,
        conn: ConnectionId,
        net_id: u32,
        inventories: &mut Inventories,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let Some(pickup) = self.pickups.get(&net_id) else {
            return;
        };
        if !inventories.is_armor(pickup.item)
            && inventories.collect(
                conn,
                pickup.serial,
                pickup.item,
                players,
                world,
                server,
                now,
            )
        {
            self.pickups.remove(&net_id);
            world.destroy(server, net_id, now);
        }
    }

    pub fn template(&self, item_type: i32) -> Option<&(ObjectTemplate, Option<f32>)> {
        self.catalog.get(&item_type)
    }

    pub fn pickup_views(&self, world: &World) -> Vec<PickupView> {
        self.pickups
            .iter()
            .filter_map(|(&id, p)| {
                let object = world.get(id)?;
                let saved_ammo = p.ammo_index.and_then(|i| {
                    NetworkReader::new(object.components[p.component].state().sync_vars.get(i))
                        .read_u16()
                        .ok()
                });
                Some(PickupView {
                    net_id: id,
                    item_type: p.item,
                    serial: p.serial,
                    position: object.position,
                    rotation: object.rotation,
                    locked: p.flags & 1 != 0,
                    saved_ammo,
                })
            })
            .collect()
    }

    pub fn forget_pickup(&mut self, id: u32) {
        self.pickups.remove(&id);
        self.active.retain(|_, s| s.target != id);
    }
    pub fn register(&mut self, world: &World, net_id: u32, template: &ObjectTemplate) {
        let Some(object) = world.get(net_id) else {
            return;
        };
        let Some((component, info_index)) = template
            .behaviours
            .iter()
            .enumerate()
            .find_map(|(c, b)| b.sync_var_index("Info").map(|i| (c, i)))
        else {
            return;
        };
        let mut r = NetworkReader::new(
            object.components[component]
                .state()
                .sync_vars
                .get(info_index),
        );
        let (Ok(item), Ok(serial), Ok(weight), Ok(flags)) =
            (r.read_i8(), r.read_u16(), r.read_f32(), r.read_u8())
        else {
            return;
        };
        self.pickups.insert(
            net_id,
            Pickup {
                item: item as i32,
                serial,
                weight,
                component,
                info_index,
                flags,
                from_locker: false,
                radio_fields: template.behaviours[component]
                    .sync_var_index("SavedEnabled")
                    .zip(template.behaviours[component].sync_var_index("SavedRange")),
                ammo_index: template.behaviours[component].sync_var_index("SavedAmmo"),
            },
        );
    }

    pub fn mark_from_locker(&mut self, net_id: u32) {
        if let Some(p) = self.pickups.get_mut(&net_id) {
            p.from_locker = true;
        }
    }

    /// Destroy spawned pickups whose item type is affected by a world event.
    pub fn destroy_item_pickups(
        &mut self,
        item_types: &[i32],
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> usize {
        let targets: std::collections::HashSet<u32> = self
            .pickups
            .iter()
            .filter_map(|(&net_id, pickup)| item_types.contains(&pickup.item).then_some(net_id))
            .collect();
        if targets.is_empty() {
            return 0;
        }
        let searching: Vec<_> = self
            .active
            .iter()
            .filter_map(|(&conn, search)| targets.contains(&search.target).then_some(conn))
            .collect();
        for conn in searching {
            self.cancel(conn, world, server, now);
        }
        for &net_id in &targets {
            self.pickups.remove(&net_id);
            world.destroy(server, net_id, now);
        }
        targets.len()
    }

    /// `Cleanup.ItemsCommand`: destroys up to `limit` spawned pickups (all with `usize::MAX`).
    pub fn cleanup_items(
        &mut self,
        limit: usize,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> usize {
        let count = limit.min(self.pickups.len());
        let targets: Vec<u32> = self.pickups.keys().copied().take(count).collect();
        let searching: Vec<ConnectionId> = self
            .active
            .iter()
            .filter_map(|(&conn, search)| targets.contains(&search.target).then_some(conn))
            .collect();
        for conn in searching {
            self.cancel(conn, world, server, now);
        }
        for &net_id in &targets {
            self.pickups.remove(&net_id);
            world.destroy(server, net_id, now);
        }
        targets.len()
    }

    /// `Warhead.Detonate`: deployed SCP-244a and SCP-244b pickups are destroyed.
    pub fn destroy_scp244_pickups(
        &mut self,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> usize {
        self.destroy_item_pickups(
            &[
                crate::inventory::item::SCP244A,
                crate::inventory::item::SCP244B,
            ],
            world,
            server,
            now,
        )
    }

    /// `PickupSyncInfo.Locked`: locked pickups cannot be searched (locker contents until their
    /// chamber first opens).
    pub fn set_locked(&mut self, world: &mut World, target: u32, locked: bool) {
        let Some(p) = self.pickups.get_mut(&target) else {
            return;
        };
        p.flags = (p.flags & !1) | locked as u8;
        if let Some(object) = world.get_mut(target) {
            let vars = &mut object.components[p.component].state_mut().sync_vars;
            let mut info = vars.get(p.info_index).to_vec();
            info[7] = (info[7] & !1) | locked as u8;
            vars.set(p.info_index, info);
        }
    }

    fn busy(&mut self, world: &mut World, target: u32, busy: bool) {
        let Some(p) = self.pickups.get(&target) else {
            return;
        };
        if let Some(object) = world.get_mut(target) {
            let vars = &mut object.components[p.component].state_mut().sync_vars;
            let mut info = vars.get(p.info_index).to_vec();
            info[7] = p.flags | if busy { 2 } else { 0 };
            vars.set(p.info_index, info);
        }
    }

    fn invalidate(server: &mut MirrorServer, conn: ConnectionId, id: u8, now: f64) {
        server.send_packed(
            conn,
            &pack(message_id(SEARCH_INVALIDATION), &[id]),
            RELIABLE,
            now,
        );
    }

    pub fn cancel(
        &mut self,
        conn: ConnectionId,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        if let Some(s) = self.active.remove(&conn) {
            self.busy(world, s.target, false);
            Self::invalidate(server, conn, s.id, now);
        }
    }

    pub fn forget(&mut self, conn: ConnectionId) {
        self.last_request.remove(&conn);
        // The next update cancels the active search and unlocks its target once the role is gone.
    }

    fn valid(
        &self,
        conn: ConnectionId,
        target: u32,
        roles: &HashMap<ConnectionId, PlayerRole>,
        inventories: &Inventories,
        world: &World,
    ) -> bool {
        let Some(role) = roles.get(&conn) else {
            return false;
        };
        // HumanRole implements IInventoryRole; SCP roles cannot grab ordinary items.
        if !crate::roles::is_human(role.role) {
            return false;
        }
        let (Some(p), Some(object)) = (self.pickups.get(&target), world.get(target)) else {
            return false;
        };
        p.flags & 1 == 0
            && !inventories.contains_serial(p.serial)
            && p.weight.is_finite()
            && p.weight >= 0.0
            && inventories.can_collect(conn, p.item)
            && role.position.iter().all(|v| v.is_finite())
            && object.position.iter().all(|v| v.is_finite())
            && crate::geometry::sqr_distance(role.position, object.position) <= 3.0 * 3.0 * 1.2
    }

    #[allow(clippy::too_many_arguments)]
    pub fn on_message(
        &mut self,
        conn: ConnectionId,
        id: u16,
        payload: &[u8],
        roles: &HashMap<ConnectionId, PlayerRole>,
        inventories: &Inventories,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        self.on_message_with_custody(
            conn,
            id,
            payload,
            false,
            roles,
            inventories,
            world,
            server,
            now,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn on_message_with_custody(
        &mut self,
        conn: ConnectionId,
        id: u16,
        payload: &[u8],
        disarmed: bool,
        roles: &HashMap<ConnectionId, PlayerRole>,
        inventories: &Inventories,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        self.on_message_with_modifiers(
            conn,
            id,
            payload,
            disarmed,
            1.0,
            roles,
            inventories,
            world,
            server,
            now,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn on_message_with_modifiers(
        &mut self,
        conn: ConnectionId,
        id: u16,
        payload: &[u8],
        disarmed: bool,
        search_multiplier: f32,
        roles: &HashMap<ConnectionId, PlayerRole>,
        inventories: &Inventories,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let mut r = NetworkReader::new(payload);
        let Ok(request_id) = r.read_u8() else {
            return false;
        };
        if id == message_id(SEARCH_INVALIDATION) {
            if r.remaining() != 0 {
                return false;
            }
            if self.active.get(&conn).is_some_and(|s| s.id == request_id) {
                self.cancel(conn, world, server, now);
            }
            return true;
        }
        let (Ok(target), Ok(initial), Ok(finish)) = (r.read_u32(), r.read_f64(), r.read_f64())
        else {
            return false;
        };
        if r.remaining() != 0 || !initial.is_finite() || !finish.is_finite() {
            return false;
        }
        if disarmed {
            self.cancel(conn, world, server, now);
            Self::invalidate(server, conn, request_id, now);
            return true;
        }
        if self
            .last_request
            .get(&conn)
            .is_some_and(|last| now - last < 0.1)
        {
            Self::invalidate(server, conn, request_id, now);
            return true;
        }
        self.last_request.insert(conn, now);
        self.cancel(conn, world, server, now);
        if !self.valid(conn, target, roles, inventories, world)
            || self.active.values().any(|s| s.target == target)
        {
            Self::invalidate(server, conn, request_id, now);
            return true;
        }
        // Use the server's clock and duration; client timestamps cannot complete a search early.
        let duration =
            (0.245_f32 + 0.175_f32 * self.pickups[&target].weight) * search_multiplier.max(0.0);
        let finish = now + f64::from(duration);
        self.active.insert(
            conn,
            Search {
                id: request_id,
                target,
                finish,
            },
        );
        self.busy(world, target, true);
        let mut w = NetworkWriter::new();
        w.write_u32(target).write_f64(now).write_f64(finish);
        server.send_packed(
            conn,
            &pack(message_id(SEARCH_SESSION), w.as_bytes()),
            RELIABLE,
            now,
        );
        true
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        roles: &HashMap<ConnectionId, PlayerRole>,
        inventories: &mut Inventories,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
        waypoints: &Waypoints,
    ) {
        for (target, p) in &self.pickups {
            if let (Some((enabled, range)), Some(state), Some(object)) = (
                p.radio_fields,
                inventories.radio_state(p.serial),
                world.get_mut(*target),
            ) {
                let vars = &mut object.components[p.component].state_mut().sync_vars;
                vars.set(enabled, vec![state.enabled as u8]);
                vars.set(range, vec![state.range]);
            }
        }
        let pending: Vec<_> = self.active.iter().map(|(&c, &s)| (c, s)).collect();
        for (conn, s) in pending {
            if !self.valid(conn, s.target, roles, inventories, world) {
                self.cancel(conn, world, server, now);
                continue;
            }
            if now < s.finish {
                continue;
            }
            let p = &self.pickups[&s.target];
            if let Some(index) = p.ammo_index {
                let component = p.component;
                let item = p.item;
                let amount = NetworkReader::new(
                    world.get(s.target).unwrap().components[component]
                        .state()
                        .sync_vars
                        .get(index),
                )
                .read_u16()
                .unwrap_or(0);
                let take =
                    inventories.collect_ammo(conn, item, amount, players, world, server, now);
                if take == 0 {
                    self.cancel(conn, world, server, now);
                    continue;
                }
                self.active.remove(&conn);
                if take == amount {
                    self.pickups.remove(&s.target);
                    world.destroy(server, s.target, now);
                } else {
                    world.get_mut(s.target).unwrap().components[component]
                        .state_mut()
                        .sync_vars
                        .set(index, (amount - take).to_le_bytes().to_vec());
                    self.busy(world, s.target, false);
                }
                continue;
            }
            if inventories.is_armor(p.item)
                && let Some((old, _)) = inventories.worn_armor(conn)
            {
                let position = crate::geometry::add(roles[&conn].position, [0.0, 0.25, 0.0]);
                if self
                    .drop_item(
                        conn,
                        old,
                        position,
                        inventories,
                        players,
                        world,
                        server,
                        now,
                        waypoints,
                    )
                    .is_none()
                {
                    self.cancel(conn, world, server, now);
                    continue;
                }
            }
            let p = &self.pickups[&s.target];
            let (serial, item, from_locker) = (p.serial, p.item, p.from_locker);
            if inventories.collect(conn, serial, item, players, world, server, now) {
                if inventories.is_scp_objective_item(item)
                    && self.objective_blacklisted_serials.insert(serial)
                {
                    self.objective_pickups.push((conn, item));
                }
                self.active.remove(&conn);
                self.pickups.remove(&s.target);
                self.collected_pickups.push(s.target);
                world.destroy(server, s.target, now);
                if from_locker
                    && matches!(
                        item,
                        crate::inventory::item::PARTICLE_DISRUPTOR
                            | crate::inventory::item::GUN_SCP127
                            | crate::inventory::item::JAILBIRD
                    )
                {
                    inventories.select_serial(conn, serial, players, world);
                }
            } else {
                self.cancel(conn, world, server, now);
            }
        }
        for (conn, items, ammo) in inventories.take_capacity_overflow() {
            let Some(role) = roles.get(&conn) else {
                continue;
            };
            let pos = crate::geometry::add(role.position, [0.0, 0.25, 0.0]);
            for serial in items {
                self.drop_item(
                    conn,
                    serial,
                    pos,
                    inventories,
                    players,
                    world,
                    server,
                    now,
                    waypoints,
                );
            }
            for (item, amount) in ammo {
                self.drop_ammo(
                    conn,
                    item,
                    amount,
                    pos,
                    inventories,
                    players,
                    world,
                    server,
                    now,
                    waypoints,
                );
            }
        }
    }
}

pub fn instantiate_pickup(
    schema: &Schema,
    template: &ObjectTemplate,
    pickup: &SpawnedPickup,
    serial: u16,
    waypoints: &Waypoints,
) -> Result<NetObject, ObjectError> {
    let mut object = instantiate(template);
    object.position = pickup.position;
    object.rotation = pickup.rotation;
    let physics = template
        .behaviours
        .iter()
        .position(|b| b.sync_var_index("Info").is_some())
        .ok_or_else(|| {
            ObjectError::MissingComponent(template.object.clone(), "ItemPickupBase".into())
        })?;
    set_sync_var(
        schema,
        template,
        &mut object,
        &template.behaviours[physics].script,
        "Info",
        json!({
            "ItemId": pickup.item_type,
            "Serial": serial,
            "WeightKg": pickup.weight.unwrap_or(0.0),
            "SyncedFlags": if pickup.locked { 1 } else { 0 },
        }),
    )?;
    // `PickupStandardPhysics` initializes this list in its server-side constructor. The client
    // applies every item from the initial SyncList during deserialization.
    let relative = waypoints.relative(pickup.position);
    let relative_rotation = waypoints.relative_rotation(relative.waypoint, pickup.rotation);
    let mut w = NetworkWriter::new();
    w.write_u8(0);
    relative.write(&mut w);
    for component in relative_rotation {
        w.write_i8((component * 127.0) as i8);
    }
    w.write_vector3([0.0; 3]).write_vector3([0.0; 3]);
    let Some(physics_list) = object.components[physics].state_mut().lists.first_mut() else {
        return Err(ObjectError::MissingComponent(
            template.object.clone(),
            "ItemPickupBase.PhysicsModuleSyncData".into(),
        ));
    };
    physics_list.reset(w.into_bytes().into_iter().map(|byte| vec![byte]).collect());
    Ok(object)
}

#[cfg(test)]
mod pocket_tests {
    use super::*;
    use mirror_proto::component::{ComponentState, SyncVars};

    #[test]
    fn warhead_destroys_only_scp244_pickups_cancels_search_and_is_idempotent() {
        let mut server = MirrorServer::new(sl_net::ServerConfig::default());
        let mut world = World::new();
        let object = || {
            NetObject::new(
                0,
                0,
                vec![Box::new(ComponentState::new(
                    SyncVars::new(vec![8], vec![vec![0; 8]; 8]),
                    0,
                ))],
            )
        };
        let scp244 = world.spawn(&mut server, object(), None, 0.0);
        let regular = world.spawn(&mut server, object(), None, 0.0);
        let mut searches = Searches::default();
        for (id, item) in [
            (scp244, crate::inventory::item::SCP244A),
            (regular, crate::inventory::item::SCP500),
        ] {
            searches.pickups.insert(
                id,
                Pickup {
                    item,
                    serial: id as u16,
                    weight: 1.0,
                    component: 0,
                    info_index: 0,
                    flags: 0,
                    from_locker: false,
                    radio_fields: None,
                    ammo_index: None,
                },
            );
        }
        searches.active.insert(
            7,
            Search {
                id: 3,
                target: scp244,
                finish: 20.0,
            },
        );
        assert_eq!(
            searches.destroy_scp244_pickups(&mut world, &mut server, 1.0),
            1
        );
        assert!(world.get(scp244).is_none());
        assert!(world.get(regular).is_some());
        assert!(!searches.pickups.contains_key(&scp244));
        assert!(searches.pickups.contains_key(&regular));
        assert!(!searches.active.contains_key(&7));
        assert_eq!(
            searches.destroy_scp244_pickups(&mut world, &mut server, 2.0),
            0
        );
        assert!(world.get(regular).is_some());
    }

    #[test]
    fn cleanup_items_destroys_up_to_the_limit_and_cancels_searches() {
        let mut server = MirrorServer::new(sl_net::ServerConfig::default());
        let mut world = World::new();
        let object = || {
            NetObject::new(
                0,
                0,
                vec![Box::new(ComponentState::new(
                    SyncVars::new(vec![8], vec![vec![0; 8]; 8]),
                    0,
                ))],
            )
        };
        let first = world.spawn(&mut server, object(), None, 0.0);
        let second = world.spawn(&mut server, object(), None, 0.0);
        let mut searches = Searches::default();
        for (id, item) in [
            (first, crate::inventory::item::SCP500),
            (second, crate::inventory::item::KEYCARD_SCIENTIST),
        ] {
            searches.pickups.insert(
                id,
                Pickup {
                    item,
                    serial: id as u16,
                    weight: 1.0,
                    component: 0,
                    info_index: 0,
                    flags: 0,
                    from_locker: false,
                    radio_fields: None,
                    ammo_index: None,
                },
            );
        }
        searches.active.insert(
            7,
            Search {
                id: 3,
                target: first,
                finish: 20.0,
            },
        );
        assert_eq!(searches.cleanup_items(1, &mut world, &mut server, 1.0), 1);
        assert_eq!(searches.pickups.len(), 1);
        assert_eq!(
            searches.cleanup_items(usize::MAX, &mut world, &mut server, 2.0),
            1
        );
        assert!(searches.pickups.is_empty());
        assert!(searches.active.is_empty());
        assert_eq!(
            searches.cleanup_items(usize::MAX, &mut world, &mut server, 3.0),
            0
        );
    }
}
