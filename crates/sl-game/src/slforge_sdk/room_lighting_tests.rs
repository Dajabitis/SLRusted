//! Public room lighting against a real Session and its replicated SyncVars.

use std::sync::Arc;

use mirror_proto::component::{ComponentState, SyncVars};
use serde_json::json;
use sl_mapgen::{Facility, SpawnedRoom};
use sl_net::{MirrorServer, world::World};
use sl_proto::templates::BehaviourTemplate;
use sl_proto::{ObjectTemplate, Schema, Templates};

use super::{Error, Game, RoomNameId, RoomSnapshot, ZoneId};
use crate::objects::instantiate;
use crate::player::PlayerFactory;
use crate::players::Players;
use crate::session::Session;
use crate::spawnpoints::RoleSpawnpoints;
use crate::waypoints::Waypoints;
use crate::zones::{Rooms, zone};

const IDENTITY_ROTATION: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

fn identity(object: &str, scripts: &[&str]) -> ObjectTemplate {
    ObjectTemplate {
        scene_id: 0,
        asset_id: 1,
        server_only: false,
        object: object.into(),
        local_scale: [1.0; 3],
        local_position: [0.0; 3],
        local_rotation: IDENTITY_ROTATION,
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

fn session(schema: Arc<Schema>, facility: &Facility) -> Session {
    let mut session = Session::new(
        Default::default(),
        schema,
        RoleSpawnpoints::new(&[], &Default::default(), &mut rand::thread_rng()),
        Waypoints::from_net_ids(Vec::new()),
        None,
        20,
    );
    session.set_rooms(Rooms::new(facility));
    session
}

fn register_light(
    session: &mut Session,
    world: &mut World,
    server: &mut MirrorServer,
    template: &ObjectTemplate,
    room: usize,
) -> u32 {
    let id = world.spawn(server, instantiate(template), None, 0.0);
    session.register_facility_object(
        id,
        template,
        session.room_position(room).expect("fixture room"),
        IDENTITY_ROTATION,
        Some(room),
        world,
    );
    id
}

fn light_vars(world: &World, id: u32) -> &SyncVars {
    &world.get(id).expect("fixture light").components[0]
        .state()
        .sync_vars
}

#[test]
fn lighting_uses_live_room_scope_and_preserves_existing_light_state() {
    // Minimal PB1-shaped fixture: reflect the two actual writers the SDK mutates.
    let schema = Arc::new(
        serde_json::from_value::<Schema>(json!({
            "messages": [], "behaviours": [], "generated_writers": {},
            "writers": {
                "System.Boolean": "Mirror.NetworkWriterExtensions::WriteBool",
                "UnityEngine.Color": "Mirror.NetworkWriterExtensions::WriteColor"
            }
        }))
        .unwrap(),
    );
    let facility = Facility {
        rooms: (0..3)
            .map(|i| SpawnedRoom {
                room: format!("Fixture{i}"),
                prefab: format!("Fixture{i}"),
                name: i,
                shape: 0,
                zone: zone::LIGHT_CONTAINMENT,
                position: [15.0 * i as f32, 0.0, 0.0],
                rotation: IDENTITY_ROTATION,
                world_bounds: None,
                cullable: false,
                not_aligned_with_grid: false,
                additional_preculling_points: Vec::new(),
                duplicate_id: 0,
                coords: None,
                identities: Vec::new(),
            })
            .collect(),
        ..Default::default()
    };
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
    let players = Players::new(
        PlayerFactory::new(
            schema.clone(),
            &Templates {
                prefabs: [(player.asset_id, player)].into(),
                ..Default::default()
            },
            Default::default(),
            0,
        )
        .unwrap(),
        "lighting-fixture".into(),
    );
    let mut template = identity("RoomLights", &["RoomLightController"]);
    template.behaviours[0].sync_vars = vec![
        ("LightsEnabled".into(), "System.Boolean".into()),
        ("OverrideColor".into(), "UnityEngine.Color".into()),
    ];
    template.behaviours[0].state =
        ComponentState::new(SyncVars::new(vec![2], vec![vec![1], vec![0; 16]]), 0);

    let mut first = session(schema.clone(), &facility);
    let mut server = MirrorServer::new(Default::default());
    let mut world = World::new();
    let target = register_light(&mut first, &mut world, &mut server, &template, 0);
    let neighbor = register_light(&mut first, &mut world, &mut server, &template, 1);
    let color = [0.25, 0.5, 0.75, 1.0];
    let expected_color: Vec<u8> = color.into_iter().flat_map(f32::to_le_bytes).collect();
    let captured = {
        let mut game = Game::new(&mut first, &players, &mut world, &mut server, 0.0);
        let rooms: Vec<_> = game.rooms().collect();
        let [room, other, unlit] = rooms[..] else {
            panic!("expected exactly three fixture rooms");
        };
        assert_eq!(room.has_light(&game), Ok(true));
        assert_eq!(other.has_light(&game), Ok(true));
        assert_eq!(unlit.has_light(&game), Ok(false));
        assert_eq!(
            unlit.set_light_color(&mut game, color),
            Err(Error::Unavailable)
        );
        assert_eq!(unlit.blackout(&mut game, 1.0), Ok(0));
        assert_eq!(
            room.set_light_color(&mut game, [1.1; 4]),
            Err(Error::Invalid)
        );
        assert_eq!(
            room.set_light_color(&mut game, [f32::NAN; 4]),
            Err(Error::Invalid)
        );
        assert_eq!(room.blackout(&mut game, -1.0), Err(Error::Invalid));
        assert_eq!(room.blackout(&mut game, f32::INFINITY), Err(Error::Invalid));
        assert_eq!(light_vars(game.world, target).get(0), [1]);
        assert_eq!(light_vars(game.world, target).get(1), [0; 16]);

        room.set_light_color(&mut game, color).unwrap();
        assert_eq!(room.blackout(&mut game, 2.0), Ok(1));
        assert_eq!(light_vars(game.world, target).get(0), [0]);
        assert_eq!(
            light_vars(game.world, target).get(1),
            expected_color.as_slice()
        );
        assert_eq!(light_vars(game.world, neighbor).get(0), [1]);
        assert_eq!(light_vars(game.world, neighbor).get(1), [0; 16]);

        assert_eq!(room.blackout(&mut game, 0.0), Ok(1));
        assert_eq!(light_vars(game.world, target).get(0), [1]);
        assert_eq!(
            light_vars(game.world, target).get(1),
            expected_color.as_slice()
        );
        room
    };

    let mut second = session(schema, &facility);
    let mut new_world = World::new();
    let mut new_server = MirrorServer::new(Default::default());
    let new_light = register_light(&mut second, &mut new_world, &mut new_server, &template, 0);
    let mut game = Game::new(&mut second, &players, &mut new_world, &mut new_server, 0.0);
    let replacement = game.rooms().next().expect("replacement room");
    assert_eq!(replacement.has_light(&game), Ok(true));
    assert_ne!(replacement, captured);
    assert_eq!(captured.has_light(&game), Err(Error::Stale));
    assert_eq!(
        captured.set_light_color(&mut game, color),
        Err(Error::Stale)
    );
    assert_eq!(captured.blackout(&mut game, 1.0), Err(Error::Stale));
    assert_eq!(light_vars(game.world, new_light).get(0), [1]);
    assert_eq!(light_vars(game.world, new_light).get(1), [0; 16]);
}

#[test]
fn room_snapshot_reads_typed_live_metadata_but_is_not_a_handle_after_restart() {
    let schema = Arc::new(
        serde_json::from_value::<Schema>(json!({
            "messages": [], "behaviours": [], "generated_writers": {},
            "writers": {"System.Boolean": "Mirror.NetworkWriterExtensions::WriteBool"}
        }))
        .unwrap(),
    );
    let facility = Facility {
        rooms: [
            ([15.0, -100.0, 30.0], 18, zone::HEAVY_CONTAINMENT),
            ([-30.0, 0.0, 0.0], 91, 73),
            ([30.0, 100.0, 0.0], 36, zone::NONE),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (position, name, zone))| SpawnedRoom {
            room: format!("Fixture{i}"),
            prefab: format!("Fixture{i}"),
            name,
            shape: 0,
            zone,
            position,
            rotation: IDENTITY_ROTATION,
            world_bounds: None,
            cullable: false,
            not_aligned_with_grid: false,
            additional_preculling_points: Vec::new(),
            duplicate_id: 0,
            coords: None,
            identities: Vec::new(),
        })
        .collect(),
        ..Default::default()
    };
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
    let players = Players::new(
        PlayerFactory::new(
            schema.clone(),
            &Templates {
                prefabs: [(player.asset_id, player)].into(),
                ..Default::default()
            },
            Default::default(),
            0,
        )
        .unwrap(),
        "room-snapshot-fixture".into(),
    );
    let mut template = identity("RoomLights", &["RoomLightController"]);
    template.behaviours[0].sync_vars = vec![("LightsEnabled".into(), "System.Boolean".into())];
    template.behaviours[0].state = ComponentState::new(SyncVars::new(vec![1], vec![vec![1]]), 0);
    let mut first = session(schema.clone(), &facility);
    let world_id = first.world_id();
    let mut world = World::new();
    let mut server = MirrorServer::new(Default::default());
    let light = register_light(&mut first, &mut world, &mut server, &template, 0);
    let (old_handle, saved) = {
        let mut game = Game::new(&mut first, &players, &mut world, &mut server, 0.0);
        let rooms: Vec<_> = game.rooms().collect();
        let snapshot = rooms[0].snapshot(&game).unwrap();
        assert_eq!(
            snapshot,
            RoomSnapshot {
                world_id,
                index: 0,
                room_name_id: RoomNameId::from_id(18),
                zone_id: ZoneId::HEAVY_CONTAINMENT,
                position: [15.0, -100.0, 30.0],
                has_light: true,
            }
        );
        assert_eq!(rooms[0].position(&game), Ok(snapshot.position));
        assert_eq!(rooms[0].has_light(&game), Ok(snapshot.has_light));
        let unknown = rooms[1].snapshot(&game).unwrap();
        assert_eq!(unknown.index, 1);
        assert_eq!(unknown.room_name_id.id(), 91);
        assert_eq!(unknown.zone_id.id(), 73);
        assert!(!unknown.has_light);
        let none = rooms[2].snapshot(&game).unwrap();
        assert_eq!(none.room_name_id, RoomNameId::POCKET);
        assert_eq!(none.zone_id, ZoneId::NONE);

        // A registered controller stays present while its lamps are off.
        assert_eq!(rooms[0].blackout(&mut game, 1.0), Ok(1));
        assert_eq!(light_vars(game.world, light).get(0), [0]);
        assert_eq!(rooms[0].snapshot(&game), Ok(snapshot));
        (rooms[0], snapshot)
    };

    let mut second = session(schema, &facility);
    let mut new_world = World::new();
    let mut new_server = MirrorServer::new(Default::default());
    let game = Game::new(&mut second, &players, &mut new_world, &mut new_server, 0.0);
    let replacement = game.rooms().next().unwrap();
    let fresh = replacement.snapshot(&game).unwrap();
    assert_eq!(old_handle.snapshot(&game), Err(Error::Stale));
    assert_ne!(replacement, old_handle);
    assert_ne!(fresh.world_id, saved.world_id);
    assert_eq!(fresh.index, saved.index);
    assert_eq!(fresh.room_name_id, saved.room_name_id);
    assert_eq!(fresh.zone_id, saved.zone_id);
    assert_eq!(fresh.position, saved.position);
    assert!(saved.has_light);
    assert!(!fresh.has_light);
}
