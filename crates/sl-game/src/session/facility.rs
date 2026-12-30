//! Shared registration and room-object interactions.

use super::Session;
use crate::doors::{Doors, lock};
use crate::players::Players;
use sl_net::server::RELIABLE;
use sl_net::{ConnectionId, MirrorServer, world::World};
use sl_proto::ObjectTemplate;

impl Session {
    #[allow(clippy::too_many_arguments)]
    pub fn register_facility_object(
        &mut self,
        id: u32,
        template: &ObjectTemplate,
        position: [f32; 3],
        rotation: [f32; 4],
        room: Option<usize>,
        world: &mut World,
    ) {
        if template.behaviour_index(super::NTF_ANIMATOR).is_some() {
            self.deployment = super::deployment::Deployment::load(id, template, position, rotation);
            if self.deployment.is_none() {
                eprintln!(
                    "NTF deployment unavailable at {id}: regenerate identities.json with rope motion"
                );
            }
            self.ntf_animator = Some((id, template.clone()));
        }
        self.facility
            .add(id, template, position, rotation, room, &self.schema, world);
        self.windows
            .add_from_template(id, template, position, rotation);
        self.add_intercom(id, template, position);
        self.add_phone(id, template, position, rotation);
        self.add_workstation(id, template, position, rotation);
        self.register_candy_bowl(id, template, position, rotation);
        if template
            .behaviour_index(crate::generators::EMERGENCY_SCRIPT)
            .is_some()
            && !self.add_generator(id, template, position, rotation, self.simulation_now)
        {
            eprintln!("Surface emergency generator {id}: missing usable template settings");
        }
        self.metal_gates.register(id, template, &self.schema);
        if template.behaviour_index("TeslaGate").is_some()
            && let Err(error) = self.add_tesla(id, template, position, rotation)
        {
            eprintln!("Tesla Gate unavailable at net id {id}: {error}");
        }
    }

    /// Registers the damageable doors (`Doors::damageable_components`) so explosions can find
    /// their net id and object position. Doors do not move, so this runs once per round.
    pub fn set_door_targets(&mut self, components: Vec<(u32, usize, [f32; 3])>) {
        self.door_targets.clear();
        for (net_id, _, position) in components {
            self.door_targets.entry(net_id).or_insert(position);
        }
    }

    pub fn audio_log_handles(&self, id: u32) -> bool {
        self.facility.audio_log_handles(id)
    }

    /// The stock FPC command reaches the AudioLog after StandardDistanceVerification.
    #[allow(clippy::too_many_arguments)]
    pub fn interact_audio_log(
        &mut self,
        conn: ConnectionId,
        id: u32,
        collider: u8,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        if !self.can_interact(conn) {
            return;
        }
        let Some(role) = self.roles.get(&conn) else {
            return;
        };
        if !self
            .facility
            .audio_log_in_reach(id, collider, role.position)
        {
            return;
        }
        self.effects
            .disable(conn, crate::effects::Effect::Invisible, players, world);
        if self.facility.play_audio_log(id, now, world, server) {
            let events = server.plugin_events();
            if events.has_handlers::<sl_plugin_api::AudioLogPlaybackStarted>() {
                events.dispatch(&mut sl_plugin_api::AudioLogPlaybackStarted {
                    audio_log_net_id: id,
                });
            }
        }
    }

    /// AudioLog subscribes to ReferenceHub.OnPlayerAdded. Run after AddPlayer
    /// queued scene and player spawns, not for repeated Mirror Ready messages.
    pub fn sync_audio_logs_on_player_added(
        &self,
        world: &World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        self.facility.sync_playing_audio_logs(now, world, server);
    }

    pub fn coffee_handles(&self, id: u32) -> bool {
        self.facility.coffee_handles(id)
    }

    pub fn interact_coffee(
        &mut self,
        conn: ConnectionId,
        target: u32,
        collider: u8,
        world: &mut World,
    ) -> bool {
        if !self.can_interact(conn) {
            return true;
        }
        let Some(role) = self.roles.get(&conn) else {
            return true;
        };
        if let Some(curve) =
            self.facility
                .drink(&self.schema, world, conn, target, collider, role.position)
        {
            // Coffee: TotalRegenerationTime=15, TotalHpToRegenerate=50.
            self.medicines
                .add_regeneration(conn, curve, 15.0, 50.0, self.simulation_now);
        }
        true
    }

    /// `ReferenceHub.TryGetCurrentRoom`: the room index of the player's position.
    pub fn current_room(&self, conn: ConnectionId) -> Option<usize> {
        let role = self.roles.get(&conn)?;
        self.rooms.room_at(role.position, self.physics.as_ref())
    }

    /// Every generated room with `RoomIdentifier.Name == name`.
    pub fn rooms_named(&self, name: i32) -> Vec<usize> {
        self.rooms.rooms_named(name)
    }

    /// The player's camera (`ReferenceHub.PlayerCameraReference` replacement): position and
    /// the yaw/pitch the FPC reports.
    pub fn camera_of(&self, conn: ConnectionId) -> Option<crate::geometry::Camera> {
        let state = self.roles.get(&conn)?;
        Some(self.camera(conn, state))
    }

    /// `RoomIdentifier.Name` of the room at `index`.
    pub fn room_name(&self, index: usize) -> Option<i32> {
        self.rooms.room_name(index)
    }

    pub fn room_position(&self, room: usize) -> Option<[f32; 3]> {
        self.rooms.room_position(room)
    }

    pub(crate) fn nested_room_tp_anchor(&self, name: i32) -> Option<[f32; 3]> {
        self.rooms.nested_room_tp_anchor(name)
    }

    /// `RoomIdentifier.Name` of every active nested prefab child, for `ridlist`.
    pub fn nested_room_names(&self) -> impl Iterator<Item = i32> + '_ {
        self.rooms.nested_room_names()
    }

    pub fn room_count(&self) -> usize {
        self.rooms.room_count()
    }

    pub fn room_has_light(&self, room: usize) -> bool {
        self.facility.has_light(room)
    }

    /// `NetworkUtils.SendToAuthenticated`: a message to everyone whose client is ready.
    pub fn send_to_authenticated(&self, server: &mut MirrorServer, payload: &[u8], now: f64) {
        for &conn in &self.order {
            if server.is_ready(conn) {
                server.send_packed(conn, payload, RELIABLE, now);
            }
        }
    }

    /// `RoomIdentifier.Zone` of a room index.
    pub fn room_zone(&self, room: usize) -> i32 {
        self.rooms.room_zone(room)
    }

    /// `LockdownCommand.Lockdown`: the admin lock on every door in `zone` (all when `None`),
    /// or its removal.
    pub fn set_lockdown(
        &mut self,
        world: &mut World,
        doors: &mut Doors,
        zone: Option<i32>,
        locked: bool,
    ) {
        for door in doors.ra_doors(world) {
            if zone.is_some_and(|z| door.room.is_none_or(|r| self.rooms.room_zone(r) != z)) {
                continue;
            }
            doors.change_component_lock(
                world,
                (door.net_id, door.component),
                lock::ADMIN_COMMAND,
                locked,
            );
        }
    }

    /// `LockdownCommand`'s `Timing.CallDelayed(duration, ...)`: a non-zero duration schedules
    /// the unlock.
    pub fn schedule_lockdown_unlock(&mut self, zone: Option<i32>, duration: f32, now: f64) {
        self.lockdown_unlock = (duration != 0.0).then(|| (zone, now + f64::from(duration)));
    }

    /// The scheduled lockdown unlock, once its time has come.
    pub fn update_lockdown(&mut self, world: &mut World, doors: &mut Doors, now: f64) {
        let Some((zone, at)) = self.lockdown_unlock else {
            return;
        };
        if now < at {
            return;
        }
        self.lockdown_unlock = None;
        self.set_lockdown(world, doors, zone, false);
    }

    pub fn blackout(&mut self, room: Option<usize>, seconds: f32, world: &mut World) -> usize {
        self.facility.blackout(&self.schema, world, room, seconds)
    }

    /// `OverchargeCommand`: flickers every room light in `zone` (all rooms when `None`).
    pub fn overcharge(&mut self, world: &mut World, zone: Option<i32>, seconds: f32) -> usize {
        self.facility
            .blackout_zone(&self.schema, world, &self.rooms, zone, seconds)
    }

    pub fn set_room_color(&mut self, room: Option<usize>, color: [f32; 4], world: &mut World) {
        self.facility.set_color(&self.schema, world, room, color);
    }

    pub fn destroy_scp244_for_warhead(
        &mut self,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> usize {
        self.searches
            .destroy_scp244_pickups(world, server, now, &self.waypoints, |id, serial| {
                Self::retire_pickup_state(
                    &mut self.inventories,
                    &mut self.lockers,
                    &mut self.pocket_dimension,
                    id,
                    serial,
                );
            })
    }

    /// Flushes any `DoorOp`s queued during firearm/throwable/Micro-HID/Jailbird/SCP-079 updates
    /// against `doors` and updates collision group states for any doors that opened or broke.
    /// The optional server/players let SCP-079's door interaction send its denial RPCs and pay
    /// its cost once the state changed.
    pub fn flush_door_ops_with(
        &mut self,
        world: &mut World,
        doors: &mut Doors,
        server: Option<&mut MirrorServer>,
        players: Option<&Players>,
        now: f64,
    ) {
        if self.pending_door_ops.is_empty() {
            return;
        }
        let warhead_in_progress = self.warhead.as_ref().is_some_and(|w| w.in_progress());
        let mut server = server;
        for op in std::mem::take(&mut self.pending_door_ops) {
            match op {
                crate::doors::DoorOp::DamageByNetId {
                    net_id,
                    damage,
                    damage_type,
                } => {
                    doors.damage_by_net_id(world, net_id, damage, damage_type);
                }
                crate::doors::DoorOp::ForceOpenBreakable { net_id } => {
                    doors.force_open_breakable(world, net_id);
                }
                crate::doors::DoorOp::LockdownRoom2176 {
                    room,
                    lockdown_duration,
                } => {
                    let rooms = &self.rooms;
                    let physics = self.physics.as_ref();
                    doors.lockdown_room_2176(
                        world,
                        room,
                        lockdown_duration,
                        warhead_in_progress,
                        |pos| rooms.room_at(pos, physics),
                    );
                }
                crate::doors::DoorOp::SetScp106Passable { door, passable } => {
                    doors.set_scp106_passable(door, passable);
                }
                crate::doors::DoorOp::ChangeLock {
                    door,
                    reason,
                    state,
                } => {
                    doors.change_lock(world, door, reason, state);
                }
                crate::doors::DoorOp::ChangeLockSingle {
                    door,
                    reason,
                    state,
                } => {
                    doors.change_lock_single_first(world, door, reason, state);
                }
                crate::doors::DoorOp::SetOpen { door, open } => {
                    doors.set_open(world, door, open);
                }
                crate::doors::DoorOp::PryGate { door, role, conn } => {
                    let Some(server) = server.as_deref_mut() else {
                        continue;
                    };
                    let target_before = doors.target_state(world, door);
                    if doors.try_pry_gate(world, server, door, now, role)
                        && let Some(conn) = conn
                    {
                        let opened = doors.target_state(world, door);
                        if target_before != opened {
                            self.pending_world_events.push(
                                crate::session::admin::PendingWorldEvent::DoorInteracted {
                                    conn,
                                    door_net_id: door.0,
                                    collider_id: -1,
                                    opened,
                                },
                            );
                        }
                    }
                }
                crate::doors::DoorOp::Scp079Interact { owner, door } => {
                    let Some(server) = server.as_deref_mut() else {
                        continue;
                    };
                    let interaction = doors.scp079_interact(world, server, door, now);
                    match interaction {
                        crate::doors::Interaction::Opened(net_id) => {
                            self.pending_world_events.push(
                                crate::session::admin::PendingWorldEvent::DoorInteracted {
                                    conn: owner,
                                    door_net_id: net_id,
                                    collider_id: -1,
                                    opened: true,
                                },
                            );
                        }
                        crate::doors::Interaction::Closed(net_id) => {
                            self.pending_world_events.push(
                                crate::session::admin::PendingWorldEvent::DoorInteracted {
                                    conn: owner,
                                    door_net_id: net_id,
                                    collider_id: -1,
                                    opened: false,
                                },
                            );
                        }
                        _ => {}
                    }
                    if let Some(players) = players {
                        self.scp079_door_interacted(
                            owner,
                            door,
                            interaction,
                            players,
                            world,
                            server,
                            now,
                        );
                    }
                }
            }
        }
    }

    /// The variant without the SCP-079 interaction feedback (tests and callers without a
    /// server handle).
    pub fn flush_door_ops(&mut self, world: &mut World, doors: &mut Doors) {
        self.flush_door_ops_with(world, doors, None, None, self.last_update.unwrap_or(0.0));
    }

    /// The map-update flush: everything except SCP-079's interactions (those need the server
    /// handle and the cost feedback, and flush after the gameplay update).
    pub(crate) fn flush_map_door_ops(&mut self, world: &mut World, doors: &mut Doors) {
        if self.pending_door_ops.is_empty() {
            return;
        }
        let warhead_in_progress = self.warhead.as_ref().is_some_and(|w| w.in_progress());
        let ops = std::mem::take(&mut self.pending_door_ops);
        for op in ops {
            match op {
                crate::doors::DoorOp::Scp079Interact { .. }
                | crate::doors::DoorOp::PryGate { .. } => {
                    self.pending_door_ops.push(op);
                }
                crate::doors::DoorOp::DamageByNetId {
                    net_id,
                    damage,
                    damage_type,
                } => {
                    doors.damage_by_net_id(world, net_id, damage, damage_type);
                }
                crate::doors::DoorOp::ForceOpenBreakable { net_id } => {
                    doors.force_open_breakable(world, net_id);
                }
                crate::doors::DoorOp::LockdownRoom2176 {
                    room,
                    lockdown_duration,
                } => {
                    let rooms = &self.rooms;
                    let physics = self.physics.as_ref();
                    doors.lockdown_room_2176(
                        world,
                        room,
                        lockdown_duration,
                        warhead_in_progress,
                        |pos| rooms.room_at(pos, physics),
                    );
                }
                crate::doors::DoorOp::SetScp106Passable { door, passable } => {
                    doors.set_scp106_passable(door, passable);
                }
                crate::doors::DoorOp::ChangeLock {
                    door,
                    reason,
                    state,
                } => {
                    doors.change_lock(world, door, reason, state);
                }
                crate::doors::DoorOp::ChangeLockSingle {
                    door,
                    reason,
                    state,
                } => {
                    doors.change_lock_single_first(world, door, reason, state);
                }
                crate::doors::DoorOp::SetOpen { door, open } => {
                    doors.set_open(world, door, open);
                }
            }
        }
    }
}

#[cfg(test)]
mod audio_log_tests {
    use std::sync::Arc;

    use mirror_proto::{Message, unbatch};
    use serde_json::json;
    use sl_net::world::NetObject;
    use sl_proto::{Schema, Templates, templates::BehaviourTemplate};

    use super::*;
    use crate::facility::AUDIO_LOG;
    use crate::objects::instantiate;
    use crate::player::PlayerFactory;
    use crate::roles::role;
    use crate::spawnpoints::RoleSpawnpoints;
    use crate::waypoints::Waypoints;

    fn identity(object: &str, scripts: &[&str]) -> ObjectTemplate {
        ObjectTemplate {
            scene_id: 0,
            asset_id: 1,
            server_only: false,
            object: object.into(),
            local_scale: [1.0; 3],
            local_position: [0.0; 3],
            local_rotation: [0.0, 0.0, 0.0, 1.0],
            net_id_waypoint: false,
            colliders: Vec::new(),
            behaviours: scripts
                .iter()
                .map(|&script| BehaviourTemplate {
                    script: script.into(),
                    path: object.into(),
                    enabled: true,
                    state: Default::default(),
                    custom_serialize: None,
                    unset: Vec::new(),
                    sync_vars: Vec::new(),
                    effects: Vec::new(),
                    settings: Default::default(),
                    door: None,
                    blast: None,
                    elevator: None,
                    airlock: None,
                    decontamination: Vec::new(),
                })
                .collect(),
        }
    }

    fn session(schema: Arc<Schema>) -> Session {
        Session::new(
            Default::default(),
            schema,
            RoleSpawnpoints::new(&[], &Default::default(), &mut rand::thread_rng()),
            Waypoints::default(),
            None,
            20,
        )
    }

    fn add_log(
        game: &mut Session,
        world: &mut World,
        server: &mut MirrorServer,
        template: &ObjectTemplate,
        now: f64,
    ) -> u32 {
        let id = world.spawn(server, instantiate(template), None, now);
        game.register_facility_object(
            id,
            template,
            [0.0; 3],
            template.local_rotation,
            Some(0),
            world,
        );
        id
    }

    fn add_hub(
        game: &mut Session,
        world: &mut World,
        server: &mut MirrorServer,
        conn: ConnectionId,
        now: f64,
    ) {
        world
            .add_player(server, conn, NetObject::new(0, 100, vec![]), now)
            .unwrap();
        game.on_player_added(conn);
        game.sync_audio_logs_on_player_added(world, server, now);
    }

    #[derive(Debug, PartialEq)]
    enum Delivery {
        Spawn,
        Play(f32),
    }

    fn receive(server: &mut MirrorServer, id: u32, now: f64) -> Vec<(ConnectionId, Delivery)> {
        server.flush(now);
        let mut deliveries = Vec::new();
        while let Some(tx) = server.poll_transmit() {
            for packet in unbatch(&tx.data).unwrap().1 {
                match Message::decode(packet).unwrap() {
                    Some(Message::Spawn(spawn)) if spawn.net_id == id => {
                        deliveries.push((tx.conn, Delivery::Spawn));
                    }
                    Some(Message::Rpc(call)) if call.net_id == id => {
                        // PB1 Weaver hash 1831593247, truncated by Mirror to u16.
                        assert_eq!(call.function_hash, 58_655);
                        assert_eq!(call.component_index, 0);
                        assert_eq!(tx.channel, RELIABLE);
                        deliveries.push((
                            tx.conn,
                            Delivery::Play(f32::from_le_bytes(call.payload.try_into().unwrap())),
                        ));
                    }
                    _ => {}
                }
            }
        }
        // Stable sort preserves spawn-before-RPC order on each connection.
        deliveries.sort_by_key(|(conn, _)| *conn);
        deliveries
    }

    #[test]
    fn pb1_audio_log_plays_and_replays_for_observers_with_round_scoped_cooldown() {
        let schema = Arc::new(
            serde_json::from_value::<Schema>(json!({
                "game_version": "15.0.0",
                "messages": [], "behaviours": [], "writers": {}, "generated_writers": {}
            }))
            .unwrap(),
        );
        let player = identity(
            "Player",
            &[
                "ReferenceHub",
                "PlayerEffectsController",
                "InventorySystem.Inventory",
                "CharacterClassManager",
                "NicknameSync",
                "CentralAuth.PlayerAuthenticationManager",
                "EncryptedChannelManager",
                "ServerTime",
            ],
        );
        let templates = Templates {
            prefabs: [(player.asset_id, player)].into(),
            ..Default::default()
        };
        let players = Players::new(
            PlayerFactory::new(schema.clone(), &templates, Default::default(), 0).unwrap(),
            "audio-log-test".into(),
        );
        let mut template = identity("Audio Log", &[AUDIO_LOG]);
        template.colliders = serde_json::from_value(json!([{
            "collider_id": 0, "point": [0.0, 0.0, 0.0],
            "target": {"script": AUDIO_LOG, "object": "Audio Log"}
        }]))
        .unwrap();
        let mut game = session(schema.clone());
        let mut world = World::new();
        let mut server = MirrorServer::new(Default::default());
        let events = Arc::new(std::sync::Mutex::new(Vec::new()));
        let received = Arc::clone(&events);
        server
            .plugin_events()
            .subscribe(move |event: &mut sl_plugin_api::AudioLogPlaybackStarted| {
                received.lock().unwrap().push(event.audio_log_net_id);
            })
            .expect("record AudioLogPlaybackStarted");
        let missing = add_log(&mut game, &mut world, &mut server, &template, 0.0);
        assert!(
            !game.audio_log_handles(missing),
            "old data has no clip timing"
        );
        template.behaviours[0].settings = [
            ("_clipSkipSeconds".into(), json!(1.5)),
            ("_audioDuration".into(), json!(10.5)),
        ]
        .into();
        let id = add_log(&mut game, &mut world, &mut server, &template, 0.0);
        assert!(game.audio_log_handles(id));
        server.on_connected(1, 0.0);
        add_hub(&mut game, &mut world, &mut server, 1, 0.0);
        server.on_connected(9, 0.0); // Connected, but has no scene/player observer.
        assert_eq!(receive(&mut server, id, 0.0), vec![(1, Delivery::Spawn)]);
        game.roles.get_mut(&1).unwrap().role = role::CLASS_D;
        game.fpc.insert(1, Default::default());
        let interact =
            |game: &mut Session, world: &mut World, server: &mut MirrorServer, id, at| {
                game.interact_audio_log(1, id, 0, &players, world, server, at);
            };

        interact(&mut game, &mut world, &mut server, id, 2.9);
        assert!(receive(&mut server, id, 2.9).is_empty());
        assert!(events.lock().unwrap().is_empty());
        interact(&mut game, &mut world, &mut server, id, 3.0);
        assert_eq!(
            receive(&mut server, id, 3.0),
            vec![(1, Delivery::Play(1.5))]
        );
        interact(&mut game, &mut world, &mut server, id, 5.0);
        assert!(receive(&mut server, id, 5.0).is_empty());
        assert_eq!(*events.lock().unwrap(), [id]);

        // Playback was triggered at 3.0. The joining hub observes a 4.0 s offset,
        // not 4.0 + the initial skip. The stock ClientRpc also reaches old observers.
        server.on_connected(2, 7.0);
        add_hub(&mut game, &mut world, &mut server, 2, 7.0);
        assert_eq!(
            receive(&mut server, id, 7.0),
            vec![
                (1, Delivery::Play(4.0)),
                (2, Delivery::Spawn),
                (2, Delivery::Play(4.0))
            ]
        );
        server.on_connected(3, 12.0);
        add_hub(&mut game, &mut world, &mut server, 3, 12.0);
        assert_eq!(receive(&mut server, id, 12.0), vec![(3, Delivery::Spawn)]);
        assert_eq!(*events.lock().unwrap(), [id], "no event on join replay");
        interact(&mut game, &mut world, &mut server, id, 14.9);
        assert!(receive(&mut server, id, 14.9).is_empty());
        interact(&mut game, &mut world, &mut server, id, 15.0);
        assert_eq!(
            receive(&mut server, id, 15.0),
            vec![
                (1, Delivery::Play(1.5)),
                (2, Delivery::Play(1.5)),
                (3, Delivery::Play(1.5))
            ]
        );

        world.begin_scene_reload(&mut server, 16.0);
        world.clear_scene();
        let mut next = session(schema);
        next.carry_resource_lifecycle(&game);
        let new_id = add_log(&mut next, &mut world, &mut server, &template, 16.0);
        assert_ne!(id, new_id);
        server.finish_scene_reload(16.0);
        add_hub(&mut next, &mut world, &mut server, 1, 16.0);
        assert_eq!(
            receive(&mut server, new_id, 16.0),
            vec![(1, Delivery::Spawn)]
        );
        next.roles.get_mut(&1).unwrap().role = role::CLASS_D;
        next.fpc.insert(1, Default::default());
        interact(&mut next, &mut world, &mut server, new_id, 16.5);
        assert_eq!(
            receive(&mut server, new_id, 16.5),
            vec![(1, Delivery::Play(1.5))]
        );
        assert_eq!(*events.lock().unwrap(), [id, id, new_id]);
    }
}
