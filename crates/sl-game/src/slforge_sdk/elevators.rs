//! Typed owner-thread commands for authored facility elevators.

use super::{Error, Game, Result};
use crate::elevators::group;

/// A vanilla elevator group identifier, resolved against the current map on each call.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
#[non_exhaustive]
#[repr(i32)]
pub enum ElevatorGroup {
    GateA01 = group::GATE_A01,
    GateB = group::GATE_B,
    LczA01 = group::LCZ_A01,
    LczA02 = group::LCZ_A02,
    LczB01 = group::LCZ_B01,
    LczB02 = group::LCZ_B02,
    Nuke01 = group::NUKE_01,
    Scp049 = group::SCP_049,
    Nuke02 = group::NUKE_02,
    ServerRoom = group::SERVER_ROOM,
    GateA02 = group::GATE_A02,
    Scp914 = group::SCP_914,
    LczC01 = group::LCZ_C01,
    LczC02 = group::LCZ_C02,
    SzMiniwaveSpawn01 = group::SZ_MINIWAVE_SPAWN_01,
    SzMiniwaveSpawn02 = group::SZ_MINIWAVE_SPAWN_02,
    SzMiniwaveSpawn03 = group::SZ_MINIWAVE_SPAWN_03,
    SzMiniwaveSpawn04 = group::SZ_MINIWAVE_SPAWN_04,
    SzMiniwaveSpawn05 = group::SZ_MINIWAVE_SPAWN_05,
}

impl Game<'_> {
    /// Set a zero-based destination, or queue it if the chamber is busy.
    ///
    /// Like C# `Elevator.TrySend`, this is an administrative send, not a player button
    /// press: it does not change door locks or raise `ElevatorUsed`. Success means the
    /// request was accepted, not that the cabin has arrived. An absent chamber returns
    /// [Error::Unavailable]; an out-of-range floor returns [Error::Invalid].
    pub fn send_elevator(&mut self, group: ElevatorGroup, level: usize) -> Result {
        let group = group as i32;
        let elevators = self.session.elevators();
        if !elevators.has_chamber(group) {
            return Err(Error::Unavailable);
        }
        if level >= elevators.level_count(group) {
            return Err(Error::Invalid);
        }
        self.session
            .set_elevator_destination(group, level, true, self.world);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use mirror_proto::component::{ComponentState, SyncVars};
    use rand::rngs::mock::StepRng;
    use serde_json::json;
    use sl_net::MirrorServer;
    use sl_net::world::{NetObject, World};
    use sl_proto::templates::{BehaviourTemplate, ElevatorDoorData};
    use sl_proto::{ObjectTemplate, Schema, Templates};

    use super::*;
    use crate::doors::Doors;
    use crate::elevators::{ElevatorData, Elevators, Sequence};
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

    #[test]
    fn typed_elevator_send_validates_and_preserves_a_queued_destination() {
        let schema: Arc<Schema> = Arc::new(
            serde_json::from_value(json!({
                "messages": [], "behaviours": [],
                "writers": {"byte": "Mirror.NetworkWriterExtensions::WriteByte"},
                "generated_writers": {}
            }))
            .unwrap(),
        );
        let chamber_script = "Interactables.Interobjects.StandardElevatorChamber";
        let mut chamber = identity(1, "Chamber", &[chamber_script]);
        chamber.behaviours[0].state =
            ComponentState::new(SyncVars::new(vec![3], vec![vec![0]; 3]), 0);
        chamber.behaviours[0].sync_vars = ["AssignedGroup", "_waypointId", "_syncDestinationLevel"]
            .map(|name| (name.into(), "byte".into()))
            .to_vec();
        let player = identity(
            2,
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
            prefabs: [(chamber.asset_id, chamber), (player.asset_id, player)].into(),
            ..Default::default()
        };
        let players = Players::new(
            PlayerFactory::new(schema.clone(), &templates, Default::default(), 0).unwrap(),
            "elevator-sdk-test".into(),
        );
        let data: ElevatorData = serde_json::from_value(json!({
            "default": {
                "asset_id": 1, "object": "Chamber", "chamber_kind": chamber_script,
                "door_panels": [], "bounds_center": [0.0, 0.0, 0.0],
                "bounds_size": 2.0, "bounds_height": 2.0, "door_open_time": 1.0,
                "door_close_time": 1.0, "animation_time": 1.0,
                "rotation_time": 0.0, "lag_compensation": 0.0
            },
            "custom": []
        }))
        .unwrap();
        let mut elevators = Elevators::new(data);
        let mut door = identity(3, "Door", &["Interactables.Interobjects.ElevatorDoor"]);
        let mut world = World::new();
        let mut server = MirrorServer::new(Default::default());
        let target = ElevatorGroup::GateA01;
        door.behaviours[0].elevator = Some(ElevatorDoorData {
            group: group::GATE_A01,
            target_position: [0.0; 3],
            top_position: [0.0; 3],
            bottom_position: [0.0; 3],
        });
        for height in [-10.0, 10.0] {
            let id = world.spawn(&mut server, NetObject::new(0, 3, vec![]), None, 0.0);
            elevators.add_door(id, &door, [0.0, height, 0.0], door.local_rotation);
        }
        elevators.spawn_chambers(
            &schema,
            &templates,
            &mut world,
            &mut server,
            &mut StepRng::new(0, 0),
            0.0,
        );
        let mut doors = Doors::new(schema.clone());
        let mut session = Session::new(
            Default::default(),
            schema,
            RoleSpawnpoints::new(&[], &Default::default(), &mut StepRng::new(0, 0)),
            Waypoints::default(),
            None,
            20,
        );
        session.set_elevators(elevators);
        let _ = session.update_map(&mut world, &mut doors, 1.0);
        assert_eq!(session.elevators().destination(group::GATE_A01), Some(0));

        {
            let mut game = Game::new(&mut session, &players, &mut world, &mut server, 1.0);
            assert_eq!(
                game.send_elevator(ElevatorGroup::GateB, 0),
                Err(Error::Unavailable)
            );
            assert_eq!(game.send_elevator(target, 2), Err(Error::Invalid));
            assert_eq!(
                game.session.elevators().destination(group::GATE_A01),
                Some(0)
            );
            assert_eq!(game.send_elevator(target, 1), Ok(()));
        }
        let _ = session.update_map(&mut world, &mut doors, 2.0);
        assert!(!session.elevators().chamber_ready(group::GATE_A01));
        {
            let mut game = Game::new(&mut session, &players, &mut world, &mut server, 2.0);
            assert_eq!(game.send_elevator(target, 0), Ok(()));
            assert_eq!(game.send_elevator(target, 2), Err(Error::Invalid));
        }
        assert_eq!(session.elevators().destination(group::GATE_A01), Some(1));
        for time in 3..=6 {
            let _ = session.update_map(&mut world, &mut doors, f64::from(time));
        }
        // Physically arrived/open, but user input is blocked while the next destination
        // is queued. The following owner tick consumes it, not the current ride.
        let arrived = session.elevators().chamber_frames().next().unwrap();
        assert_eq!(arrived.sequence, Sequence::Ready);
        assert_eq!(arrived.position, [0.0, 10.0, 0.0]);
        assert!(!session.elevators().chamber_ready(group::GATE_A01));
        assert_eq!(session.elevators().destination(group::GATE_A01), Some(1));
        let _ = session.update_map(&mut world, &mut doors, 7.0);
        assert_eq!(session.elevators().destination(group::GATE_A01), Some(0));
    }
}
