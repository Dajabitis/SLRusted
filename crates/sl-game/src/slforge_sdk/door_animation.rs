//! Typed observation of one live facility door component.

use super::{Door, Error, Game, Result};

/// One server-side animation/collision snapshot, like C# World.DoorAnimationSnapshot.
///
/// This is a captured value, not a handle or a statement about what the player
/// can see in the client. A door's commanded open target can differ from its
/// pose while its leaves move.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DoorAnimationSnapshot {
    /// Modeled progress: zero is the closed pose and one is the open pose.
    pub progress: f32,
    /// The existing server model's DoorVariant.GetExactState result.
    pub exact_state: f32,
    /// Whether this component's panel colliders are currently marked triggers.
    pub colliders_trigger: bool,
}

impl Door {
    /// Read the same component-specific animation state as C# Door.ReadAnimation.
    ///
    /// The door registry must be attached to this owner callback. Reads never
    /// advance animation, change the target pose, or grant access to the door.
    /// Returns [Error::Unavailable] without a door context and [Error::Stale]
    /// if the scene, entity or exact component is no longer live.
    pub fn animation(self, game: &Game<'_>) -> Result<DoorAnimationSnapshot> {
        if self.scene != game.session.world_id()
            || game.world.private_visual_recipient(self.net).is_some()
            || game
                .world
                .get(self.net)
                .and_then(|object| object.components.get(self.component))
                .is_none()
        {
            return Err(Error::Stale);
        }
        let doors = game.doors.as_deref().ok_or(Error::Unavailable)?;
        let (progress, exact_state, colliders_trigger) = doors
            .animation_state(game.world, (self.net, self.component))
            .ok_or(Error::Stale)?;
        Ok(DoorAnimationSnapshot {
            progress,
            exact_state,
            colliders_trigger,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use mirror_proto::component::{ComponentState, SyncVars};
    use serde_json::json;
    use sl_net::MirrorServer;
    use sl_net::world::World;
    use sl_proto::{ObjectTemplate, Schema, Templates, templates::BehaviourTemplate};

    use super::*;
    use crate::doors::Doors;
    use crate::objects::instantiate;
    use crate::player::PlayerFactory;
    use crate::players::Players;
    use crate::session::Session;
    use crate::spawnpoints::RoleSpawnpoints;
    use crate::waypoints::Waypoints;

    fn identity(asset_id: u32, object: &str, scripts: &[&str]) -> ObjectTemplate {
        ObjectTemplate {
            scene_id: 0,
            asset_id,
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

    fn scene(
        schema: Arc<Schema>,
        template: &ObjectTemplate,
    ) -> (Session, World, MirrorServer, Doors, u32) {
        let session = Session::new(
            Default::default(),
            schema.clone(),
            RoleSpawnpoints::new(&[], &Default::default(), &mut rand::thread_rng()),
            Waypoints::default(),
            None,
            20,
        );
        let mut world = World::new();
        let mut server = MirrorServer::new(Default::default());
        let id = world.spawn(&mut server, instantiate(template), None, 0.0);
        let mut doors = Doors::new(schema);
        doors.add(id, template, [0.0; 3], template.local_rotation);
        (session, world, server, doors, id)
    }

    #[test]
    fn door_animation_observes_each_component_and_rejects_retired_scene() {
        let schema = Arc::new(
            serde_json::from_value::<Schema>(json!({
                "messages": [], "behaviours": [], "writers": {}, "generated_writers": {}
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
            "sdk-door-animation-fixture".into(),
        );
        let script = "Interactables.Interobjects.BasicDoor";
        let mut template = identity(2, "FixtureDoor", &[script, script]);
        template.behaviours[1].path = "FixtureDoor/Second".into();
        for b in &mut template.behaviours {
            b.sync_vars = vec![("TargetState".into(), "System.Boolean".into())];
            b.state = ComponentState::new(SyncVars::new(vec![1], vec![vec![0]]), 0);
            b.door = Some(
                serde_json::from_value(json!({
                    "permissions": 0, "require_all": false, "cooldown": 0,
                    "animation": {
                        "open_time": 2, "close_time": 2,
                        "panels": [],
                        "state": {
                            "moveable": "Panel", "stator": "Frame",
                            "moveable_rest": [0,0,0], "stator_rest": [0,0,0],
                            "min_dis": 0.5, "max_dis": 2,
                            "drive_delta": [2,0,0]
                        }
                    }
                }))
                .unwrap(),
            );
        }
        let (mut session, mut world, mut server, mut doors, net) = scene(schema.clone(), &template);
        let (first, second) = {
            let game = Game::new(&mut session, &players, &mut world, &mut server, 0.0)
                .with_doors(&mut doors);
            let ds = game.doors().unwrap();
            let [first, second] = ds[..] else {
                panic!("both door components must exist")
            };
            (first, second)
        };
        let closed = DoorAnimationSnapshot {
            progress: 0.0,
            exact_state: 0.0,
            colliders_trigger: false,
        };
        {
            let game = Game::new(&mut session, &players, &mut world, &mut server, 0.0);
            assert_eq!(first.animation(&game), Err(Error::Unavailable));
        }
        // The same ordinary owner-thread mechanism used by C# Door.SetOpen.
        doors.set_component_open(&mut world, (net, 1), true);
        doors.update(&mut world, 1.0);
        let opening = {
            let game = Game::new(&mut session, &players, &mut world, &mut server, 1.0)
                .with_doors(&mut doors);
            assert_eq!(first.animation(&game), Ok(closed));
            let reading = second.animation(&game).unwrap();
            assert_eq!(reading.progress, 0.5);
            assert!((reading.exact_state - 1.0 / 3.0).abs() < 1e-6);
            assert!(!reading.colliders_trigger);
            reading
        };
        doors.update(&mut world, 1.0);
        doors.set_component_open(&mut world, (net, 1), false);
        doors.update(&mut world, 0.25);
        {
            let game = Game::new(&mut session, &players, &mut world, &mut server, 2.25)
                .with_doors(&mut doors);
            let closing = second.animation(&game).unwrap();
            assert_eq!(closing.progress, 0.875);
            assert!(closing.colliders_trigger);
            assert!(closing.exact_state > opening.exact_state);
        }
        doors.update(&mut world, 2.0);
        {
            let game = Game::new(&mut session, &players, &mut world, &mut server, 4.25)
                .with_doors(&mut doors);
            assert_eq!(second.animation(&game), Ok(closed));
        }

        // Old registry entries do not make a despawned door readable.
        world.destroy(&mut server, net, 5.0);
        {
            let game = Game::new(&mut session, &players, &mut world, &mut server, 5.0)
                .with_doors(&mut doors);
            assert_eq!(second.animation(&game), Err(Error::Stale));
        }
        let (mut new_session, mut new_world, mut new_server, mut new_doors, new_net) =
            scene(schema, &template);
        let game = Game::new(
            &mut new_session,
            &players,
            &mut new_world,
            &mut new_server,
            0.0,
        )
        .with_doors(&mut new_doors);
        assert_eq!(new_net, net); // Even a reused net ID in a replacement scene is not this door.
        assert_eq!(second.animation(&game), Err(Error::Stale));
        assert_eq!(game.doors().unwrap()[1].animation(&game), Ok(closed));
        assert_eq!(opening.progress, 0.5); // The captured value itself remains readable.
    }
}
