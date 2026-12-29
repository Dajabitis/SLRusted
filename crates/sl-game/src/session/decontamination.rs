//! The LCZ decontamination in the round: the controller's events applied to doors, elevators,
//! subtitles and the `Decontaminating` effect.

use mirror_proto::{message_id, pack};
use sl_net::server::RELIABLE;
use sl_net::world::{HOST_CONNECTION, World};
use sl_net::{ConnectionId, MirrorServer};
use sl_proto::ObjectTemplate;

use super::{Log, Session};
use crate::decontamination::{AutoBroadcast, Decontamination, Event, KILL_CHECK_INTERVAL, Status};
use crate::doors::{Doors, OpenerEvent, lock};
use crate::effects::Effect;
use crate::elevators::group;
use crate::players::Players;
use crate::zones::{Rooms, zone};

/// PB1 `DecontaminationController.GroupsToLock`, including Checkpoint C.
const GROUPS_TO_LOCK: [i32; 6] = [
    group::LCZ_A01,
    group::LCZ_A02,
    group::LCZ_B01,
    group::LCZ_B02,
    group::LCZ_C01,
    group::LCZ_C02,
];
/// `DisableElevators` sends every locked chamber to this level.
const EVACUATION_LEVEL: usize = 1;

const ELAPSED_MESSAGE: &str = "LightContainmentZoneDecontamination.DecontaminationElapsedMessage";

fn elapsed_packet(elapsed: f32) -> Vec<u8> {
    pack(message_id(ELAPSED_MESSAGE), &elapsed.to_le_bytes())
}

impl Session {
    /// Enables the LCZ decontamination with the scene's controller.
    pub fn set_decontamination(&mut self, net_id: u32, template: &ObjectTemplate) -> bool {
        self.decontamination = Decontamination::new(net_id, template);
        self.decontamination.is_some()
    }

    /// The facility's rooms, for zone checks.
    pub fn set_rooms(&mut self, rooms: Rooms) {
        self.rooms = rooms;
        self.scp079_door_rooms.get_mut().clear();
    }

    pub fn decontamination(&self) -> Option<&Decontamination> {
        self.decontamination.as_ref()
    }

    /// PB1 `SendElapsedTime`: a newcomer sees the same clock as existing players.
    pub(super) fn send_decontamination_initial(
        &self,
        conn: ConnectionId,
        server: &mut MirrorServer,
        now: f64,
    ) {
        if let Some(controller) = &self.decontamination {
            let elapsed = controller.elapsed_for_sync(now);
            server.send_packed(conn, &elapsed_packet(elapsed), RELIABLE, now);
        }
    }

    fn broadcast_decontamination_elapsed(&self, elapsed: f32, server: &mut MirrorServer, now: f64) {
        let packet = elapsed_packet(elapsed);
        for &conn in &self.order {
            if conn != HOST_CONNECTION && server.is_ready(conn) {
                server.send_packed(conn, &packet, RELIABLE, now);
            }
        }
    }

    /// Supplies the game's `auto_decon_broadcast_*` setting and the `Broadcast` RPC target.
    pub fn set_decontamination_broadcast(&mut self, config: AutoBroadcast) -> bool {
        let Some(d) = &mut self.decontamination else {
            return false;
        };
        d.set_auto_broadcast(config);
        true
    }

    pub fn set_decontamination_time_offset(
        &mut self,
        value: f32,
        world: &mut World,
        now: f64,
    ) -> bool {
        let Some(d) = &mut self.decontamination else {
            return false;
        };
        d.set_time_offset(&self.schema, world, value, now);
        true
    }

    /// PB1's elapsed clock setter publishes the exact assignment immediately.
    pub(crate) fn set_decontamination_elapsed(
        &mut self,
        elapsed: f32,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        if !self
            .decontamination
            .as_mut()
            .is_some_and(|controller| controller.set_pb1_elapsed(elapsed))
        {
            return false;
        }
        self.broadcast_decontamination_elapsed(elapsed, server, now);
        true
    }

    /// `DecontaminationOverride = status` (the `decontamination` command). Returns false
    /// without a controller.
    pub fn set_decontamination_status(
        &mut self,
        status: Status,
        world: &mut World,
        doors: &mut Doors,
    ) -> bool {
        let Some(d) = &mut self.decontamination else {
            return false;
        };
        let events = d.set_status(&self.schema, world, status);
        self.apply_decontamination(events, world, doors);
        true
    }

    /// `ServersideSetup` at the start of the round.
    pub(super) fn start_decontamination(&mut self, world: &mut World, now: f64) {
        if let Some(d) = &mut self.decontamination {
            d.start(&self.schema, world, now);
        }
    }

    /// `DecontaminationController.Update` (from `update_map`): the phases due now.
    pub(super) fn update_decontamination_map(
        &mut self,
        world: &mut World,
        doors: &mut Doors,
        now: f64,
        simulation_dt: Option<f32>,
    ) {
        let round_started = self.round.started();
        let Some(d) = &mut self.decontamination else {
            return;
        };
        // `DecontaminationController.Update` calls `ServersideSetup()` before `UpdateTime()`,
        // including on frames where the override was cleared after the round began.
        d.ensure_started(&self.schema, world, now, round_started);
        let events = match simulation_dt {
            Some(dt) => d.update_with_delta(&self.schema, world, now, dt),
            None => d.update(&self.schema, world, now),
        };
        self.apply_decontamination(events, world, doors);
    }

    /// The door and elevator side of the events; the rest waits for `update`, which has the
    /// players.
    fn apply_decontamination(&mut self, events: Vec<Event>, world: &mut World, doors: &mut Doors) {
        let rooms = &self.rooms;
        let physics = self.physics.as_ref();
        for event in &events {
            match event {
                Event::Announce { .. } => {}
                Event::PhaseAdvanced { index, elapsed } => {
                    if let Ok(phase_index) = i32::try_from(*index)
                        && elapsed.is_finite()
                        && *elapsed >= 0.0
                    {
                        self.pending_world_events.push(
                            crate::session::admin::PendingWorldEvent::DecontaminationPhaseChanged {
                                phase_index,
                                elapsed: *elapsed,
                            },
                        );
                    }
                }
                Event::Broadcast { .. } | Event::ElapsedSync(_) => {}
                Event::Evacuate => doors
                    .trigger_event(world, OpenerEvent::DeconEvac, |p| rooms.zone_at(p, physics)),
                Event::Finish => {
                    doors.decontamination_finished(world);
                    doors.trigger_event(world, OpenerEvent::DeconFinish, |p| {
                        rooms.zone_at(p, physics)
                    });
                    // DisableElevators.
                    for g in GROUPS_TO_LOCK {
                        self.elevators
                            .lock_group(world, doors, g, lock::DECONT_LOCKDOWN, true);
                        if self.elevators.destination(g) != Some(EVACUATION_LEVEL) {
                            self.elevators.set_destination(
                                &self.schema,
                                world,
                                g,
                                EVACUATION_LEVEL,
                                true,
                            );
                        }
                    }
                }
                Event::Reset => {
                    // EnableElevators, then ServerDisableDecontamination.
                    for g in GROUPS_TO_LOCK {
                        self.elevators
                            .lock_group(world, doors, g, lock::DECONT_LOCKDOWN, false);
                    }
                    doors.trigger_event(world, OpenerEvent::DeconReset, |p| {
                        rooms.zone_at(p, physics)
                    });
                }
            }
        }
        self.decontamination_events.extend(events);
    }

    /// The player side: subtitles and `KillPlayers`.
    pub(super) fn update_decontamination(
        &mut self,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
        simulation_now: f64,
    ) -> Vec<Log> {
        let mut logs = Vec::new();
        // CurrentRoomPlayerCache.
        let alive: Vec<(ConnectionId, [f32; 3])> = self
            .order
            .iter()
            .filter_map(|c| {
                let r = self.roles.get(c)?;
                r.is_alive().then_some((*c, r.position))
            })
            .collect();
        let mut current = Vec::with_capacity(alive.len());
        for &(conn, position) in &alive {
            let body_zone = self.rooms.track(conn, position, self.physics.as_ref());
            // `IsAudibleForClient`: SCP-079 listens from its camera room. Gas still uses
            // `GetLastKnownZone` of the tracked body.
            let listening_zone = self
                .scp079_camera(conn)
                .map_or(body_zone, |camera| self.room_zone_of_camera(camera));
            current.push((conn, listening_zone));
        }
        for event in std::mem::take(&mut self.decontamination_events) {
            match event {
                Event::Announce { message, global } => {
                    // IsAudibleForClient: everyone for a global phase, else players in the zone
                    // and spectators currently observing one of them.
                    for &conn in &self.order {
                        let inside = current
                            .iter()
                            .any(|&(c, z)| c == conn && z == zone::LIGHT_CONTAINMENT);
                        let observes_inside =
                            self.spectating
                                .target_of(conn)
                                .is_some_and(|target_net_id| {
                                    current.iter().any(|&(target_conn, z)| {
                                        z == zone::LIGHT_CONTAINMENT
                                            && players.get(target_conn).is_some_and(|target| {
                                                target.net_id == target_net_id
                                            })
                                    })
                                });
                        if conn != HOST_CONNECTION && (global || inside || observes_inside) {
                            server.send_packed(conn, &message, RELIABLE, now);
                        }
                    }
                }
                Event::Broadcast {
                    net_id,
                    component_index,
                    text,
                    duration,
                } => {
                    crate::newbroadcast::decontamination(
                        world,
                        server,
                        net_id,
                        component_index,
                        &text,
                        duration,
                        now,
                    );
                }
                Event::PhaseAdvanced { index, .. } => {
                    // PB1 UpdateCountdown announces the phase index as i32.
                    // ElapsedSync is independently ordered around the final override.
                    let announcement = pack(
                        message_id(
                            "LightContainmentZoneDecontamination.DecontaminationAnnouncementMessage",
                        ),
                        &(index as i32).to_le_bytes(),
                    );
                    for &conn in &self.order {
                        if conn != HOST_CONNECTION && server.is_ready(conn) {
                            server.send_packed(conn, &announcement, RELIABLE, now);
                        }
                    }
                }
                Event::ElapsedSync(elapsed) => {
                    self.broadcast_decontamination_elapsed(elapsed, server, now);
                }
                Event::Evacuate => logs.push("LCZ decontamination: checkpoints open".into()),
                Event::Finish => {
                    // `KillPlayers` advances with Unity Time.deltaTime, like the effect ticks.
                    self.decontamination_check = simulation_now + KILL_CHECK_INTERVAL;
                    logs.push("LCZ decontamination started".into());
                }
                Event::Reset => {
                    for &(conn, _) in &alive {
                        if self.rooms.last_known_zone(conn) == zone::LIGHT_CONTAINMENT {
                            self.effects
                                .disable(conn, Effect::Decontaminating, players, world);
                        }
                    }
                }
            }
        }
        if self
            .decontamination
            .as_ref()
            .is_some_and(Decontamination::killing)
            && simulation_now >= self.decontamination_check
        {
            self.decontamination_check = simulation_now + KILL_CHECK_INTERVAL;
            for &(conn, _) in &alive {
                let inside = self.rooms.last_known_zone(conn) == zone::LIGHT_CONTAINMENT;
                let active = self
                    .effects
                    .active(conn, Effect::Decontaminating, simulation_now);
                if !active && inside {
                    self.effects.enable_until_disabled(
                        conn,
                        Effect::Decontaminating,
                        simulation_now,
                        players,
                        world,
                    );
                } else if active && !inside {
                    self.effects
                        .disable(conn, Effect::Decontaminating, players, world);
                }
            }
        }
        logs
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use mirror_proto::{unbatch, unpack};
    use sl_proto::templates::{BehaviourTemplate, DecontaminationPhase};
    use sl_proto::{Schema, Templates};

    use super::*;
    use crate::player::PlayerFactory;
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

    fn elapsed_deliveries(server: &mut MirrorServer, now: f64) -> Vec<(ConnectionId, f32)> {
        server.flush(now);
        let mut received = Vec::new();
        while let Some(tx) = server.poll_transmit() {
            for packet in unbatch(&tx.data).unwrap().1 {
                let (id, payload) = unpack(packet).unwrap();
                // PB1 schema: message 24416, one Single written with WriteFloat.
                if id == 24_416 {
                    assert_eq!(tx.channel, RELIABLE);
                    received.push((tx.conn, f32::from_le_bytes(payload.try_into().unwrap())));
                }
            }
        }
        received.sort_unstable_by_key(|&(conn, _)| conn);
        received
    }

    #[test]
    fn pb2_observed_decon_schedule_preserves_internal_phase_progression() {
        let schema: Schema = serde_json::from_value(serde_json::json!({
            "game_version": "15.0.0", "messages": [], "behaviours": [],
            "writers": {}, "generated_writers": {}
        }))
        .unwrap();
        let mut scene = identity("Decontamination", &[crate::decontamination::COMPONENT]);
        // Own historical test input (minutes), not an admitted PB2 authored fixture.
        scene.behaviours[0].decontamination = [0.7, 4.0, 7.3, 10.6, 11.1, 11.25, 11.75]
            .into_iter()
            .enumerate()
            .map(|(index, time_trigger)| DecontaminationPhase {
                time_trigger,
                function: match index {
                    5 => 2,
                    6 => 3,
                    _ => 0,
                },
                announcement: index != 5,
            })
            .collect();
        let mut controller = Decontamination::new(42, &scene).unwrap();
        let mut world = World::new();
        controller.start(&schema, &mut world, 10.0);

        // PB2 build 27538155, isolated operator diagnostic, independent evidence
        // 73efa3e3d21495dc567c796072f36360e9810adfcb03b9886ebc1f7e04351a12:
        // historical minute->second schedule corroborated by public Round.Duration
        // and Announced(1..6), Starting, Started ordering. Observed frame residuals
        // are evidence, not tolerances. The strict '>' boundary and zero-based
        // internal cursor below are Rust contracts, not claimed stock API indices.
        let mut previous = 0.0;
        for (index, seconds) in [42.0, 240.0, 438.0, 636.0, 666.0, 675.0, 705.0_f32]
            .into_iter()
            .enumerate()
        {
            let at = 10.0 + f64::from(seconds);
            let events = controller.update_with_delta(&schema, &mut world, at, seconds - previous);
            assert!(events.is_empty(), "internal equality boundary {index}");

            let elapsed = seconds + 0.125;
            let after = 10.0 + f64::from(elapsed);
            let events = controller.update_with_delta(&schema, &mut world, after, 0.125);
            let phases: Vec<_> = events
                .iter()
                .filter_map(|event| match event {
                    Event::PhaseAdvanced { index, elapsed } => Some((*index, *elapsed)),
                    _ => None,
                })
                .collect();
            assert_eq!(phases, [(index, elapsed)]);
            assert_eq!(
                events
                    .iter()
                    .filter(|event| **event == Event::Evacuate)
                    .count(),
                usize::from(index == 5)
            );
            assert_eq!(
                events
                    .iter()
                    .filter(|event| **event == Event::Finish)
                    .count(),
                usize::from(index == 6)
            );
            assert_eq!(controller.killing(), index == 6);
            assert!(
                controller
                    .update_with_delta(&schema, &mut world, after, 0.0)
                    .is_empty()
            );
            previous = elapsed;
        }
        assert_eq!(controller.status(), Status::Forced);
        assert!(
            controller
                .update_with_delta(&schema, &mut world, 1000.0, 1.0)
                .is_empty()
        );
    }

    #[test]
    fn pb1_decon_routes_all_six_checkpoint_elevators_to_level_one() {
        use mirror_proto::component::{ComponentState, SyncVars};
        use rand::rngs::mock::StepRng;
        use sl_proto::templates::ElevatorDoorData;

        use crate::elevators::{ElevatorData, Elevators};
        use crate::objects::instantiate;

        let schema: Arc<Schema> = Arc::new(
            serde_json::from_value(serde_json::json!({
                "game_version": "15.0.0",
                "messages": [], "behaviours": [], "writers": {}, "generated_writers": {}
            }))
            .unwrap(),
        );
        let mut controller = identity("Decontamination", &[crate::decontamination::COMPONENT]);
        controller.behaviours[0]
            .decontamination
            .push(DecontaminationPhase {
                time_trigger: 0.02,
                function: 3, // PB1 PhaseFunction.Final, as stored in the scene fixture.
                announcement: false,
            });
        let script = "Interactables.Interobjects.StandardElevatorChamber";
        let chamber = identity("Chamber", &[script]);
        let templates = Templates {
            prefabs: [(chamber.asset_id, chamber)].into(),
            ..Default::default()
        };
        let data: ElevatorData = serde_json::from_value(serde_json::json!({
            "default": {
                "asset_id": 1, "object": "Chamber", "chamber_kind": script,
                "door_panels": [], "bounds_center": [0.0, 0.0, 0.0],
                "bounds_size": 2.0, "bounds_height": 2.0, "door_open_time": 1.0,
                "door_close_time": 1.0, "animation_time": 1.0,
                "rotation_time": 0.0, "lag_compensation": 0.0
            },
            "custom": []
        }))
        .unwrap();
        let mut elevators = Elevators::new(data);
        let mut elevator_door = identity(
            "Elevator Door",
            &["Interactables.Interobjects.ElevatorDoor"],
        );
        let behaviour = &mut elevator_door.behaviours[0];
        behaviour.state = ComponentState::new(SyncVars::new(vec![1], vec![vec![0, 0]]), 0);
        behaviour.sync_vars = vec![("ActiveLocks".into(), "ushort".into())];
        behaviour.door = Some(
            serde_json::from_value(serde_json::json!({
                "permissions": 0, "require_all": false, "cooldown": 0.0
            }))
            .unwrap(),
        );

        let mut world = World::new();
        let mut server = MirrorServer::new(Default::default());
        let mut doors = Doors::new(schema.clone());
        let control = group::NUKE_01;
        let groups = [
            group::LCZ_A01,
            group::LCZ_A02,
            group::LCZ_B01,
            group::LCZ_B02,
            group::LCZ_C01,
            group::LCZ_C02,
            control,
        ];
        for (index, group) in groups.into_iter().enumerate() {
            elevator_door.behaviours[0].elevator = Some(ElevatorDoorData {
                group,
                target_position: [0.0; 3],
                top_position: [0.0; 3],
                bottom_position: [0.0; 3],
            });
            for height in [-10.0, 10.0] {
                let position = [20.0 * index as f32, height, 0.0];
                let rotation = elevator_door.local_rotation;
                let id = world.spawn(&mut server, instantiate(&elevator_door), None, 0.0);
                elevators.add_door(id, &elevator_door, position, rotation);
                doors.add(id, &elevator_door, position, rotation);
                doors.change_lock(&mut world, id, lock::ADMIN_COMMAND, true);
            }
        }
        elevators.spawn_chambers(
            &schema,
            &templates,
            &mut world,
            &mut server,
            &mut StepRng::new(0, 0),
            0.0,
        );

        let mut session = Session::new(
            Default::default(),
            schema,
            RoleSpawnpoints::new(&[], &Default::default(), &mut StepRng::new(0, 0)),
            Waypoints::default(),
            None,
            20,
        );
        session.set_elevators(elevators);
        let id = world.spawn(&mut server, instantiate(&controller), None, 0.0);
        assert!(session.set_decontamination(id, &controller));
        session.start_decontamination(&mut world, 1.0);

        let assert_groups = |session: &Session, world: &World, doors: &Doors, finished, locked| {
            for group in groups {
                let target = usize::from(finished && group != control);
                assert_eq!(
                    session.elevators().destination(group),
                    Some(target),
                    "group {group} destination"
                );
                let leaves = session.elevators().group_doors(group);
                assert_eq!(leaves.len(), 2, "group {group} door fixture");
                let expected = lock::ADMIN_COMMAND
                    | if locked && group != control {
                        lock::DECONT_LOCKDOWN
                    } else {
                        0
                    };
                for (id, _) in leaves {
                    assert_eq!(doors.locks(world, id), expected, "group {group} door {id}");
                }
            }
        };
        session.update_decontamination_map(&mut world, &mut doors, 1.5, Some(0.5));
        assert_groups(&session, &world, &doors, false, false);
        session.update_decontamination_map(&mut world, &mut doors, 2.5, Some(1.0));
        assert!(session.decontamination().unwrap().killing());
        assert_groups(&session, &world, &doors, true, true);

        // Reset clears only the decontamination lock, without retargeting the chambers.
        assert!(session.set_decontamination_status(Status::None, &mut world, &mut doors));
        assert_groups(&session, &world, &doors, true, false);
    }

    #[test]
    fn pb1_final_decon_announces_before_resetting_the_client_announcement_clock() {
        let schema: Arc<Schema> = Arc::new(
            serde_json::from_value(serde_json::json!({
                "game_version": "15.0.0",
                "messages": [], "behaviours": [], "writers": {}, "generated_writers": {}
            }))
            .unwrap(),
        );
        let mut scene = identity("Decontamination", &[crate::decontamination::COMPONENT]);
        scene.behaviours[0].decontamination = [0.7, 4.0, 7.3, 10.6, 11.1, 11.25, 11.75]
            .into_iter()
            .enumerate()
            .map(|(index, time_trigger)| DecontaminationPhase {
                time_trigger,
                function: match index {
                    5 => 2, // OpenCheckpoints.
                    6 => 3, // Final.
                    _ => 0,
                },
                announcement: index != 5,
            })
            .collect();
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
            "announcement-test".into(),
        );
        let mut session = Session::new(
            Default::default(),
            schema.clone(),
            RoleSpawnpoints::new(&[], &Default::default(), &mut rand::thread_rng()),
            Waypoints::default(),
            None,
            20,
        );
        let mut world = World::new();
        let mut doors = Doors::new(schema);
        let mut server = MirrorServer::new(Default::default());
        let observer = 1;
        server.on_connected(observer, 10.0);
        server.set_ready(observer);
        session.on_player_added(observer);
        assert!(session.set_decontamination(42, &scene));
        session.start_decontamination(&mut world, 10.0);

        let mut previous = 0.0;
        for elapsed in [43.0, 241.0, 439.0, 637.0, 667.0, 676.0, 706.0_f32] {
            let now = 10.0 + f64::from(elapsed);
            session.update_decontamination_map(
                &mut world,
                &mut doors,
                now,
                Some(elapsed - previous),
            );
            session.update_decontamination(
                &players,
                &mut world,
                &mut server,
                now,
                f64::from(elapsed),
            );
            previous = elapsed;

            if elapsed < 706.0 {
                // Earlier unrelated phases may already have sent clock updates.
                let _ = elapsed_deliveries(&mut server, now);
            }
        }
        assert!(session.decontamination().unwrap().killing());

        // PB1 UpdateCountdown sends final audio and subtitle before the status
        // setter sends an elapsed sync. The two elapsed packets are intentional;
        // the client suppresses announcements for 1 s after consuming either one.
        let mut final_packets = Vec::new();
        server.flush(716.0);
        while let Some(tx) = server.poll_transmit() {
            assert_eq!(tx.conn, observer);
            for packet in unbatch(&tx.data).unwrap().1 {
                let (id, payload) = unpack(packet).unwrap();
                if matches!(id, 8_555 | 36_805 | 24_416) {
                    assert_eq!(tx.channel, RELIABLE);
                    final_packets.push((id, payload.to_vec()));
                }
            }
        }
        assert_eq!(
            final_packets,
            [
                (8_555, 6_i32.to_le_bytes().to_vec()),
                (36_805, vec![1, 0, 23]), // DecontaminationLockdown (no arguments).
                (24_416, 706.0_f32.to_le_bytes().to_vec()),
                (24_416, 706.0_f32.to_le_bytes().to_vec()),
            ]
        );
    }

    #[test]
    fn pb1_decon_disabled_clock_is_shared_with_existing_and_late_join_clients() {
        let schema: Arc<Schema> = Arc::new(
            serde_json::from_value(serde_json::json!({
                "messages": [], "behaviours": [], "writers": {}, "generated_writers": {}
            }))
            .unwrap(),
        );
        let mut scene = identity("Decontamination", &[crate::decontamination::COMPONENT]);
        scene.behaviours[0]
            .decontamination
            .push(DecontaminationPhase {
                time_trigger: 10.0,
                function: 0,
                announcement: false,
            });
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
        let mut session = Session::new(
            Default::default(),
            schema.clone(),
            RoleSpawnpoints::new(&[], &Default::default(), &mut rand::thread_rng()),
            Waypoints::from_net_ids(Vec::new()),
            None,
            20,
        );
        let players = Players::new(
            PlayerFactory::new(schema.clone(), &templates, Default::default(), 0).unwrap(),
            "clock-test".into(),
        );
        let mut world = World::new();
        let mut doors = Doors::new(schema.clone());
        let mut server = MirrorServer::new(Default::default());
        server.on_connected(1, 10.0);
        server.set_ready(1);
        session.on_player_added(1);
        server.on_connected(3, 10.0);
        session.on_player_added(3);

        assert!(session.set_decontamination(42, &scene));
        session.start_decontamination(&mut world, 10.0);
        let tick = |session: &mut Session, world: &mut World, now, delta| {
            assert!(
                session
                    .decontamination
                    .as_mut()
                    .unwrap()
                    .update_with_delta(&schema, world, now, delta)
                    .is_empty()
            );
        };
        tick(&mut session, &mut world, 13.0, 2.0);
        assert!(session.set_decontamination_status(Status::Disabled, &mut world, &mut doors));
        session.update_decontamination(&players, &mut world, &mut server, 13.0, 2.0);
        assert_eq!(elapsed_deliveries(&mut server, 13.0), [(1, 2.0)]);
        tick(&mut session, &mut world, 15.0, 1.0);

        server.on_connected(2, 15.0);
        server.set_ready(2);
        session.on_player_added(2);
        let _ = session.on_ready_client(2, &players, &mut world, &mut server, 15.0);
        assert_eq!(elapsed_deliveries(&mut server, 15.0), [(2, 2.0)]);

        assert!(session.set_decontamination_status(Status::None, &mut world, &mut doors));
        session.update_decontamination(&players, &mut world, &mut server, 16.0, 3.0);
        assert_eq!(elapsed_deliveries(&mut server, 16.0), [(1, 2.0), (2, 2.0)]);
        tick(&mut session, &mut world, 16.5, 0.25);

        server.on_connected(4, 16.5);
        server.set_ready(4);
        session.on_player_added(4);
        let _ = session.on_ready_client(4, &players, &mut world, &mut server, 16.5);
        assert_eq!(elapsed_deliveries(&mut server, 16.5), [(4, 2.25)]);
    }
}
