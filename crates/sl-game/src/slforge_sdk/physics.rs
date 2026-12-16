//! Typed queries against the live, owner-thread world geometry.

use super::{Error, Game, Result};

/// One solid geometry hit, with the same classification as C# World.RaycastHit.
/// The group classifies the collider; it is not an entity handle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RaycastHit {
    /// World-space hit point, in metres.
    pub point: [f32; 3],
    /// World-space unit normal facing the query.
    pub normal: [f32; 3],
    /// Distance in metres along the unit direction of the ray.
    pub distance: f32,
    pub layer: u8,
    pub group: u32,
}

impl Game<'_> {
    /// Cast a ray against the same solid collision world as C# Physics.TryRaycast.
    ///
    /// The direction need not be normalized. The mask is a set of layer bits:
    /// use u32::MAX for all layers, or 0 to select none. Includes solid
    /// plugin physics colliders, but not triggers, player hitboxes, or client-only visuals.
    /// Returns Ok(None) on a miss, [Error::Unavailable] before physics is attached,
    /// or [Error::Invalid] for non-finite inputs, a zero/overflowing squared direction,
    /// or a distance outside 0..=4096 metres.
    pub fn raycast(
        &self,
        origin: [f32; 3],
        direction: [f32; 3],
        max_distance: f32,
        mask: u32,
    ) -> Result<Option<RaycastHit>> {
        let [dx, dy, dz] = direction;
        let length_squared = dx * dx + dy * dy + dz * dz;
        if !origin.into_iter().all(f32::is_finite)
            || !length_squared.is_finite()
            || length_squared == 0.0
            || !(0.0..=4096.0).contains(&max_distance)
        {
            return Err(Error::Invalid);
        }
        if self.session.physics().is_none() {
            return Err(Error::Unavailable);
        }
        Ok(self
            .session
            .plugin_raycast(origin, direction, max_distance, mask)
            .map(|hit| RaycastHit {
                point: hit.point,
                normal: hit.normal,
                distance: hit.distance,
                layer: hit.layer,
                group: hit.group,
            }))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use serde_json::json;
    use sl_net::MirrorServer;
    use sl_net::world::World;
    use sl_physics::{Layers, PhysicsWorld};
    use sl_proto::{Schema, Templates, templates::BehaviourTemplate};

    use super::*;
    use crate::player::PlayerFactory;
    use crate::players::Players;
    use crate::session::Session;
    use crate::slforge_sdk::PhysicsBoxSpec;
    use crate::spawnpoints::RoleSpawnpoints;
    use crate::waypoints::Waypoints;

    fn fixture() -> (Session, Players) {
        let schema = Arc::new(
            serde_json::from_value::<Schema>(json!({
                "messages": [], "behaviours": [], "writers": {}, "generated_writers": {}
            }))
            .unwrap(),
        );
        let player = sl_proto::ObjectTemplate {
            scene_id: 0,
            asset_id: 1,
            server_only: false,
            object: "Player".into(),
            local_scale: [1.0; 3],
            local_position: [0.0; 3],
            local_rotation: [0.0, 0.0, 0.0, 1.0],
            net_id_waypoint: false,
            colliders: Vec::new(),
            behaviours: [
                "ReferenceHub",
                "PlayerEffectsController",
                "InventorySystem.Inventory",
                "CharacterClassManager",
                "NicknameSync",
                "CentralAuth.PlayerAuthenticationManager",
                "EncryptedChannelManager",
                "ServerTime",
            ]
            .into_iter()
            .map(|script| BehaviourTemplate {
                script: script.into(),
                path: "Player".into(),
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
        };
        let templates = Templates {
            prefabs: [(player.asset_id, player)].into(),
            ..Default::default()
        };
        let players = Players::new(
            PlayerFactory::new(schema.clone(), &templates, Default::default(), 0).unwrap(),
            "sdk-raycast-test".into(),
        );
        let session = Session::new(
            Default::default(),
            schema,
            RoleSpawnpoints::new(&[], &Default::default(), &mut rand::thread_rng()),
            Waypoints::default(),
            None,
            20,
        );
        (session, players)
    }

    #[test]
    fn typed_world_raycast_uses_real_solids_layers_and_collider_lifecycle() {
        let (mut session, players) = fixture();
        let mut world = World::new();
        let mut server = MirrorServer::new(Default::default());
        let origin = [-5.0, 0.0, 0.0];
        let direction = [4.0, 0.0, 0.0];
        {
            let game = Game::new(&mut session, &players, &mut world, &mut server, 0.0);
            assert_eq!(
                game.raycast(origin, direction, 10.0, u32::MAX),
                Err(Error::Unavailable)
            );
        }
        session.set_physics(
            PhysicsWorld::new(
                Layers {
                    names: vec!["Default".into(), "TestLayer".into()],
                    collision_matrix: vec![3; 2],
                },
                vec![],
                vec![],
            ),
            &world,
        );
        let mut game = Game::new(&mut session, &players, &mut world, &mut server, 0.0);
        let box_spec = PhysicsBoxSpec {
            position: [0.0; 3],
            rotation: [0.0, 0.0, 0.0, 1.0],
            size: [2.0; 3],
            layer: 1,
            trigger: false,
        };
        let solid = game.spawn_physics_box(box_spec).unwrap();
        let trigger = game
            .spawn_physics_box(PhysicsBoxSpec {
                position: [-2.5, 0.0, 0.0],
                trigger: true,
                ..box_spec
            })
            .unwrap();
        let hit = game
            .raycast(origin, direction, 10.0, 1 << 1)
            .unwrap()
            .unwrap();
        assert!((hit.distance - 4.0).abs() < 1e-4);
        assert!(
            hit.point
                .into_iter()
                .zip([-1.0, 0.0, 0.0])
                .all(|(a, b)| (a - b).abs() < 1e-4)
        );
        assert_eq!(hit.normal, [-1.0, 0.0, 0.0]);
        assert_eq!((hit.layer, hit.group), (1, solid.handle.id()));
        assert_eq!(game.raycast(origin, direction, 10.0, 1), Ok(None));
        assert_eq!(game.raycast(origin, direction, 10.0, 0), Ok(None));
        assert_eq!(game.raycast(origin, direction, 3.9, u32::MAX), Ok(None));
        assert_eq!(
            game.raycast(origin, direction, 4097.0, u32::MAX),
            Err(Error::Invalid)
        );
        assert_eq!(
            game.raycast(origin, [0.0; 3], 10.0, u32::MAX),
            Err(Error::Invalid)
        );
        assert_eq!(
            game.raycast([f32::NAN; 3], direction, 10.0, u32::MAX),
            Err(Error::Invalid)
        );

        solid.destroy(&mut game).unwrap();
        assert!(trigger.exists(&game));
        assert_eq!(game.raycast(origin, direction, 10.0, u32::MAX), Ok(None));
    }
}
