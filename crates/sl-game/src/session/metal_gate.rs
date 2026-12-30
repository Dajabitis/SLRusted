//! Player entries into the two PB2 Surface metal detector triggers.

use std::collections::{HashMap, HashSet};

use mirror_proto::RemoteCall;
use sl_net::{ConnectionId, MirrorServer, server::RELIABLE, world::World};
use sl_physics::{PhysicsWorld, Shape};
use sl_proto::{ObjectTemplate, Schema};

use super::Session;
use crate::roles::{role, team, team_of};

const SCRIPT: &str = "Hazards.MetalGateHazard";
const ALARM: &str = "System.Void Hazards.MetalGateHazard::RpcTriggerAlarm()";
const TRIGGER_PATHS: [&str; 2] = [
    "SurfaceZone_ArtPass/SZ_Offset/SZ_GATE_A/GateA_UpstairsHall/Gameplay/MetalGateNextToScanner",
    "SurfaceZone_ArtPass/SZ_Offset/SZ_GATE_A/GateA_UpstairsHall/Gameplay/MetalGateNextToWall",
];
// PB2 ItemFlags.Metal, shared by both authored detectors' inventory check.
const METAL: u32 = 1 << 15;

#[derive(Clone, Copy)]
struct Alarm {
    component_index: u8,
    function_hash: u16,
    path: &'static str,
}

#[derive(Default)]
pub(super) struct MetalGates {
    alarms: HashMap<u32, Alarm>,
    triggers: Vec<(usize, u32, u32)>,
    contacts: HashSet<(u32, ConnectionId)>,
    next_contacts: HashSet<(u32, ConnectionId)>,
}

impl MetalGates {
    pub(super) fn register(&mut self, id: u32, template: &ObjectTemplate, schema: &Schema) {
        let Some(path) = TRIGGER_PATHS
            .iter()
            .copied()
            .find(|path| path.rsplit('/').next() == Some(template.object.as_str()))
        else {
            return;
        };
        let mut components = template
            .behaviours
            .iter()
            .enumerate()
            .filter(|(_, b)| b.script == SCRIPT);
        let Some((index, component)) = components.next() else {
            return;
        };
        if components.next().is_some() || !component.enabled || component.path != template.object {
            return;
        }
        let call = schema.behaviour(SCRIPT).and_then(|behaviour| {
            let mut matching = behaviour
                .remote_calls
                .iter()
                .filter(|call| call.kind == "ClientRpc" && call.signature == ALARM);
            let first = matching.next()?;
            matching.next().is_none().then_some(first)
        });
        let (Ok(component_index), Some(call)) = (u8::try_from(index), call) else {
            eprintln!("Metal gate alarm unavailable at net id {id}: missing usable schema entry");
            return;
        };
        self.alarms.insert(
            id,
            Alarm {
                component_index,
                function_hash: call.hash,
                path,
            },
        );
    }

    pub(super) fn bind_physics(&mut self, physics: &PhysicsWorld) {
        // The global Player mask excludes this layer. Only the two authored trigger boxes
        // include Player via their individual layer override.
        let Some((layer, mask)) = physics
            .layers()
            .index("OnlyWorldCollision")
            .and_then(|layer| 1u32.checked_shl(u32::from(layer)).map(|mask| (layer, mask)))
        else {
            self.triggers.clear();
            self.contacts.clear();
            self.next_contacts.clear();
            return;
        };
        let mut seen = HashSet::new();
        let mut duplicates = HashSet::new();
        self.triggers = physics
            .instances()
            .iter()
            .enumerate()
            .filter(|(_, collider)| {
                collider.trigger
                    && collider.layer == layer
                    && matches!(collider.shape, Shape::Box)
                    && self
                        .alarms
                        .get(&collider.owner)
                        .is_some_and(|alarm| collider.path == alarm.path)
            })
            .map(|(index, collider)| {
                if !seen.insert(collider.owner) {
                    duplicates.insert(collider.owner);
                }
                (index, collider.owner, mask)
            })
            .collect();
        self.triggers
            .retain(|&(_, owner, _)| !duplicates.contains(&owner));
        self.contacts
            .retain(|&(owner, _)| seen.contains(&owner) && !duplicates.contains(&owner));
        self.next_contacts.clear();
    }

    pub(super) fn forget_player(&mut self, conn: ConnectionId) {
        self.contacts.retain(|&(_, player)| player != conn);
        self.next_contacts.retain(|&(_, player)| player != conn);
    }
}

fn role_triggers_alarm(actual_role: i8, actual_team: i32, disguise: Option<i8>) -> bool {
    // Both authored detectors enable disguised roles. The disguise replaces both fields.
    let (role, team) = disguise.map_or((actual_role, actual_team), |role| {
        (role, i32::from(team_of(role)))
    });
    team == i32::from(team::FOUNDATION_FORCES)
        || team == i32::from(team::CHAOS_INSURGENCY)
        || role == role::SCP_173
}

impl Session {
    fn metal_gate_disguise(&self, conn: ConnectionId, role: i8, now: f64) -> Option<i8> {
        match role {
            role::SCP_3114 => self.scp3114_stolen_role(conn),
            role::SCP_953 => {
                let state = self.scp953.get(&conn)?;
                let params = self.scp953_params.as_ref()?;
                let disguise = params.disguise(state.disguise)?;
                if state.fully_disguised(params, now) && disguise.is_role_disguise() {
                    i8::try_from(disguise.target_role).ok()
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    fn metal_gate_player_alarm(&self, conn: ConnectionId, role: i8, now: f64) -> bool {
        role_triggers_alarm(
            role,
            self.team_of(conn),
            self.metal_gate_disguise(conn, role, now),
        ) || self.inventories.as_ref().is_some_and(|inventory| {
            inventory
                .carried_items(conn)
                .any(|(_, item, _)| inventory.tier_flags(item) & METAL != 0)
                || inventory
                    .carried_ammo(conn)
                    .iter()
                    .any(|&(_, count)| count > 0)
        })
    }

    pub(super) fn refresh_metal_gates(
        &mut self,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        self.detect_metal_gate_entries(world, now, |call| {
            world.send_rpc(server, call, true, RELIABLE, now);
        });
    }

    fn detect_metal_gate_entries(
        &mut self,
        world: &World,
        now: f64,
        mut emit_alarm: impl FnMut(RemoteCall),
    ) {
        if self.metal_gates.triggers.is_empty() {
            return;
        }
        let Some(physics) = &self.physics else {
            return;
        };
        let mut next_contacts = std::mem::take(&mut self.metal_gates.next_contacts);
        for &conn in &self.order {
            let Some(role) = self.roles.get(&conn).filter(|role| role.is_alive()) else {
                continue;
            };
            let Some((position, radius, height)) = self.player_hazard_capsule(conn, role) else {
                continue;
            };
            for &(index, id, layers) in &self.metal_gates.triggers {
                if world.get(id).is_none()
                    || !physics.capsule_touches_trigger(index, position, radius, height, layers)
                {
                    continue;
                }
                let contact = (id, conn);
                next_contacts.insert(contact);
                if !self.metal_gates.contacts.contains(&contact)
                    && self.metal_gate_player_alarm(conn, role.role, now)
                {
                    let alarm = self.metal_gates.alarms[&id];
                    emit_alarm(RemoteCall {
                        net_id: id,
                        component_index: alarm.component_index,
                        function_hash: alarm.function_hash,
                        payload: Vec::new(),
                    });
                }
            }
        }
        self.metal_gates.contacts.clear();
        self.metal_gates.next_contacts =
            std::mem::replace(&mut self.metal_gates.contacts, next_contacts);
    }
}

#[cfg(test)]
#[path = "metal_gate_session_tests.rs"]
mod session_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use sl_physics::data::{ColliderFile, WorldBuilder};

    #[test]
    fn pb2_metal_gate_binds_only_owned_trigger_paths_and_respects_the_local_layer_override() {
        let prefab = |path, trigger| {
            serde_json::json!([{
                "shape": "box", "center": [0, 0, 0], "size": [1, 1, 1],
                "matrix": [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0],
                "layer": 1, "trigger": trigger, "path": path,
            }])
        };
        let colliders: ColliderFile = serde_json::from_value(serde_json::json!({
            "layers": ["Player", "OnlyWorldCollision"],
            "collision_matrix": [1, 2],
            "meshes": [], "terrains": [],
            "prefabs": {
                "scanner": prefab(TRIGGER_PATHS[0], true), "wall": prefab(TRIGGER_PATHS[1], true),
                "solid": prefab(TRIGGER_PATHS[0], false), "unrelated": prefab("Other/Box", true),
            }
        }))
        .unwrap();
        let mut builder = WorldBuilder::new(&colliders);
        let rotation = [0.0, 0.0, 0.0, 1.0];
        for (name, x, owner) in [
            ("scanner", 0.0, 1),
            ("wall", 8.0, 2),
            ("solid", 16.0, 1),
            ("unrelated", 24.0, 1),
            ("scanner", 32.0, 0),
        ] {
            assert!(
                builder
                    .add_prefab(name, [x, 0.0, 0.0], rotation, owner, |_| 0)
                    .unwrap()
            );
        }
        let physics = builder.build();
        let alarm = Alarm {
            component_index: 0,
            function_hash: 1,
            path: TRIGGER_PATHS[0],
        };
        let mut gates = MetalGates::default();
        gates.alarms.extend([
            (1, alarm),
            (
                2,
                Alarm {
                    path: TRIGGER_PATHS[1],
                    ..alarm
                },
            ),
        ]);
        gates.bind_physics(&physics);
        assert_eq!(gates.triggers.len(), 2);
        let global = physics.layers().colliding_with(0);
        for (index, owner, layers) in gates.triggers {
            let x = if owner == 1 { 0.0 } else { 8.0 };
            assert!(!physics.capsule_touches_trigger(index, [x, 0.0, 0.0], 0.25, 1.5, global));
            assert!(physics.capsule_touches_trigger(index, [x, 0.0, 0.0], 0.25, 1.5, layers));
            assert!(!physics.capsule_touches_trigger(
                index,
                [x + 2.0, 0.0, 0.0],
                0.25,
                1.5,
                layers
            ));
        }
    }

    #[test]
    fn pb2_metal_gate_qa_rebind_preserves_only_exact_owner_contacts_and_forgets_departed_players() {
        let prefab = |path| {
            serde_json::json!([{
                "shape": "box", "center": [0, 0, 0], "size": [1, 1, 1],
                "matrix": [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0],
                "layer": 1, "trigger": true, "path": path,
            }])
        };
        let data: ColliderFile = serde_json::from_value(serde_json::json!({
            "layers": ["Player", "OnlyWorldCollision"], "collision_matrix": [1, 2],
            "meshes": [], "terrains": [], "prefabs": {
                "scanner": prefab(TRIGGER_PATHS[0]), "wall": prefab(TRIGGER_PATHS[1]),
            }
        }))
        .unwrap();
        let make_physics = |placements: &[(&str, u32)]| {
            let mut builder = WorldBuilder::new(&data);
            for &(name, owner) in placements {
                assert!(
                    builder
                        .add_prefab(name, [0.0; 3], [0.0, 0.0, 0.0, 1.0], owner, |_| 0)
                        .unwrap()
                );
            }
            builder.build()
        };
        let alarm = Alarm {
            component_index: 0,
            function_hash: 1,
            path: TRIGGER_PATHS[0],
        };
        let mut gates = MetalGates::default();
        gates.alarms.extend([
            (11, alarm),
            (
                12,
                Alarm {
                    path: TRIGGER_PATHS[1],
                    ..alarm
                },
            ),
        ]);
        gates.bind_physics(&make_physics(&[("scanner", 11), ("wall", 12)]));
        gates.contacts.extend([(11, 1), (12, 1), (11, 2)]);

        // A re-indexed collider is still the same detector; a wrong-owner path is ignored.
        gates.bind_physics(&make_physics(&[
            ("wall", 11),
            ("wall", 12),
            ("scanner", 11),
        ]));
        assert_eq!(gates.triggers, [(1, 12, 2), (2, 11, 2)]);
        assert_eq!(gates.contacts, HashSet::from([(11, 1), (12, 1), (11, 2)]));

        gates.forget_player(1);
        assert_eq!(gates.contacts, HashSet::from([(11, 2)]));
        gates.bind_physics(&make_physics(&[
            ("scanner", 11),
            ("scanner", 11),
            ("wall", 12),
        ]));
        assert_eq!(gates.triggers, [(2, 12, 2)]);
        assert!(gates.contacts.is_empty());
    }

    #[test]
    fn pb2_metal_gate_role_and_team_are_alternative_matches() {
        for role in [
            role::FACILITY_GUARD,
            role::NTF_PRIVATE,
            role::CHAOS_CONSCRIPT,
            role::SCP_173,
        ] {
            assert!(role_triggers_alarm(role, i32::from(team_of(role)), None));
        }
        for role in [
            role::CLASS_D,
            role::SCIENTIST,
            role::SCP_939,
            role::SCP_3114,
            role::SCP_953,
        ] {
            assert!(!role_triggers_alarm(role, i32::from(team_of(role)), None));
        }
    }

    #[test]
    fn pb2_metal_gate_uses_both_fields_of_the_effective_disguise() {
        let scps = i32::from(team::SCPS);
        for actual in [role::SCP_3114, role::SCP_953] {
            for disguise in [role::CHAOS_MARAUDER, role::NTF_CAPTAIN, role::SCP_173] {
                assert!(role_triggers_alarm(actual, scps, Some(disguise)));
            }
            assert!(!role_triggers_alarm(actual, scps, Some(role::SCIENTIST)));
            assert!(!role_triggers_alarm(actual, scps, None));
        }
    }
}
