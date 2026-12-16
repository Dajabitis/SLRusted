//! Public pickup pose against a real Session and its initial physics SyncList.

use std::sync::Arc;

use mirror_proto::NetworkReader;
use mirror_proto::component::{ComponentState, SyncVars};
use rand::rngs::mock::StepRng;
use serde_json::json;
use sl_net::{MirrorServer, world::World};
use sl_proto::templates::BehaviourTemplate;
use sl_proto::{ObjectTemplate, Schema, Templates};

use super::{Error, Game, ItemType, Pickup};
use crate::inventory::Inventories;
use crate::player::PlayerFactory;
use crate::players::Players;
use crate::session::Session;
use crate::spawnpoints::RoleSpawnpoints;
use crate::waypoints::{RelativePosition, Waypoints};

const INFO: &str = "InventorySystem.Items.Pickups.PickupSyncInfo";
const UPRIGHT: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

fn identity(asset_id: u32, name: &str, scripts: &[&str]) -> ObjectTemplate {
    ObjectTemplate {
        scene_id: 0,
        asset_id,
        server_only: false,
        object: name.into(),
        local_scale: [1.0; 3],
        local_position: [0.0; 3],
        local_rotation: UPRIGHT,
        net_id_waypoint: false,
        colliders: Vec::new(),
        behaviours: scripts
            .iter()
            .map(|&script| BehaviourTemplate {
                script: script.into(),
                path: name.into(),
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

fn initial_rotation(game: &Game<'_>, pickup: Pickup) -> [i8; 4] {
    let object = game.world.get(pickup.net).unwrap();
    let state = object.components[0].state();
    let bytes: Vec<_> = state.lists[0].items().iter().map(|item| item[0]).collect();
    let mut r = NetworkReader::new(&bytes);
    assert_eq!(r.read_u8().unwrap(), 0, "initial motion sequence");
    assert_ne!(RelativePosition::read(&mut r).unwrap().waypoint, 0);
    std::array::from_fn(|_| r.read_i8().unwrap())
}

#[test]
fn explicit_rotation_reaches_initial_pickup_motion_and_default_stays_upright() {
    let schema: Arc<Schema> = Arc::new(
        serde_json::from_value(json!({
            "messages": [], "behaviours": [], "generated_writers": {},
            "writers": {
                (INFO): "InventorySystem.Items.Pickups.PickupSyncInfoSerializer::WritePickupSyncInfo"
            }
        }))
        .unwrap(),
    );
    let player = identity(
        1,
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
        "pickup-pose-fixture".into(),
    );
    let mut session = Session::new(
        Default::default(),
        schema,
        RoleSpawnpoints::new(&[], &Default::default(), &mut StepRng::new(0, 0)),
        Waypoints::from_net_ids(vec![(1, [0.0; 3])]),
        None,
        20,
    );
    session.set_inventories(Inventories::new(Default::default()));
    let mut template = identity(
        2,
        "Medkit",
        &["InventorySystem.Items.Pickups.ItemPickupBase"],
    );
    template.behaviours[0].state = ComponentState::new(SyncVars::new(vec![1], vec![vec![0; 8]]), 1);
    template.behaviours[0].sync_vars = vec![("Info".into(), INFO.into())];
    session.add_pickup_template(crate::inventory::item::MEDKIT, template, Some(0.5));

    let mut world = World::new();
    let mut server = MirrorServer::new(Default::default());
    let mut game = Game::new(&mut session, &players, &mut world, &mut server, 0.0);
    let at = [1.0, 2.0, 3.0];
    assert_eq!(
        game.spawn_pickup_with_rotation(ItemType::MEDKIT, at, [0.0; 4]),
        Err(Error::Invalid)
    );
    assert!(game.pickups().is_empty());
    let turn = [0.0, 1.0, 0.0, 0.0];
    let turned = game
        .spawn_pickup_with_rotation(ItemType::MEDKIT, at, turn)
        .unwrap();
    assert_eq!(turned.position, at);
    assert_eq!(game.world.get(turned.net).unwrap().rotation, turn);
    assert_eq!(initial_rotation(&game, turned), [0, 127, 0, 0]);

    let upright = game.spawn_pickup(ItemType::MEDKIT, at).unwrap();
    assert_eq!(upright.position, at);
    assert_eq!(game.world.get(upright.net).unwrap().rotation, UPRIGHT);
    assert_eq!(initial_rotation(&game, upright), [0, 0, 0, 127]);
}
