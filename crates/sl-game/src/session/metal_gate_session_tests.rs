use super::*;
use crate::inventory::{Inventories, ItemData, category, item};
use crate::players::Players;
use crate::roles::{PlayerRole, spawn_flags};
use crate::spawnpoints::RoleSpawnpoints;
use crate::waypoints::Waypoints;
use sl_net::{ServerConfig, world::NetObject};
use sl_physics::data::{ColliderFile, WorldBuilder};
use std::sync::Arc;

const PLAYER: ConnectionId = 1;

fn physics(owner: u32, layers: &[&str], placements: &[serde_json::Value]) -> PhysicsWorld {
    let data: ColliderFile = serde_json::from_value(serde_json::json!({
        "layers": layers, "collision_matrix": vec![0u32; layers.len()],
        "meshes": [], "terrains": [], "prefabs": {"scanner": placements},
    }))
    .unwrap();
    let mut builder = WorldBuilder::new(&data);
    assert!(
        builder
            .add_prefab("scanner", [0.0; 3], [0.0, 0.0, 0.0, 1.0], owner, |_| 0)
            .unwrap()
    );
    builder.build()
}

fn box_data(layer: u8) -> serde_json::Value {
    serde_json::json!({
        "shape": "box", "center": [0, 0, 0], "size": [2, 2, 2],
        "matrix": [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0],
        "layer": layer, "trigger": true, "path": TRIGGER_PATHS[0],
    })
}

#[test]
fn pb2_metal_gate_final_binding_requires_box_and_named_in_range_layer() {
    let mut gates = MetalGates::default();
    gates.alarms.insert(
        7,
        Alarm {
            component_index: 0,
            function_hash: 1,
            path: TRIGGER_PATHS[0],
        },
    );
    let mut sphere = box_data(1);
    sphere["shape"] = "sphere".into();
    sphere["radius"] = 1.into();
    let layers = ["Player", "OnlyWorldCollision"];
    gates.bind_physics(&physics(7, &layers, &[sphere, box_data(0), box_data(1)]));
    assert_eq!(gates.triggers, [(2, 7, 2)]);
    gates.contacts.insert((7, PLAYER));
    gates.bind_physics(&physics(7, &["Player", "Other"], &[box_data(1)]));
    assert!(gates.triggers.is_empty());
    assert!(gates.contacts.is_empty());

    let mut out_of_range = vec!["Unused"; 32];
    out_of_range.push("OnlyWorldCollision");
    gates.bind_physics(&physics(7, &out_of_range, &[]));
    assert!(gates.triggers.is_empty());
}

struct Fixture {
    session: Session,
    players: Players,
    world: World,
    server: MirrorServer,
    gate: u32,
}

impl Fixture {
    fn new(role: i8) -> Self {
        let schema = Arc::new(
            serde_json::from_value(serde_json::json!({
                "messages": [], "behaviours": [], "writers": {}, "generated_writers": {}
            }))
            .unwrap(),
        );
        let roles = [role::CLASS_D, role::FACILITY_GUARD, role::SCP_953].map(|role| {
            serde_json::from_value(serde_json::json!({
                "role": role, "team": team_of(role), "object": "FixtureRole", "active": true,
                "movement": {"script": "FixtureMovement", "radius": 0.25, "height": 1.5, "walk_speed": 4.0, "sprint_speed": 6.0},
            }))
            .unwrap()
        });
        let spawnpoints =
            RoleSpawnpoints::new(&roles, &Default::default(), &mut rand::thread_rng());
        let mut session = Session::new(
            Default::default(),
            schema,
            spawnpoints,
            Waypoints::from_net_ids(Vec::new()),
            None,
            20,
        );
        let mut world = World::new();
        let mut server = MirrorServer::new(ServerConfig::default());
        let gate = world.spawn(&mut server, NetObject::new(0, 0, vec![]), None, 0.0);
        session.metal_gates.alarms.insert(
            gate,
            Alarm {
                component_index: 0,
                function_hash: 1,
                path: TRIGGER_PATHS[0],
            },
        );
        session.set_physics(
            physics(gate, &["Player", "OnlyWorldCollision"], &[box_data(1)]),
            &world,
        );
        let mut fixture = Self {
            session,
            players: Players::test_roster(&[(PLAYER, 101)]),
            world,
            server,
            gate,
        };
        fixture.add_player(role);
        fixture
    }

    fn add_player(&mut self, role: i8) {
        self.session.on_player_added(PLAYER);
        self.session.roles.insert(
            PLAYER,
            PlayerRole {
                role,
                ..Default::default()
            },
        );
        self.session.motors.insert(
            PLAYER,
            super::super::movement::Motor::new(role, &Default::default(), 0.0),
        );
    }

    fn at(&mut self, x: f32, now: f64) -> usize {
        self.session.roles.get_mut(&PLAYER).unwrap().position = [x, 0.0, 0.0];
        let mut count = 0;
        self.session
            .detect_metal_gate_entries(&self.world, now, |call| {
                assert_eq!(call.net_id, self.gate);
                count += 1;
            });
        count
    }

    fn give(&mut self, item_type: i32) {
        assert!(
            self.session
                .inventories
                .as_mut()
                .unwrap()
                .give(
                    PLAYER,
                    item_type,
                    1,
                    &self.players,
                    &mut self.world,
                    &mut self.server,
                    0.0,
                )
                .is_some()
        );
    }
}

#[test]
fn pb2_metal_gate_final_session_entry_stay_exit_and_reentry() {
    let mut f = Fixture::new(role::FACILITY_GUARD);
    assert_eq!(f.at(5.0, 0.0), 0);
    assert_eq!(f.at(0.0, 1.0), 1);
    assert_eq!(f.at(0.0, 2.0), 0);
    assert_eq!(f.at(5.0, 3.0), 0);
    assert_eq!(f.at(0.0, 4.0), 1);
}

#[test]
fn pb2_metal_gate_final_session_reused_connection_gets_a_new_entry() {
    let mut f = Fixture::new(role::FACILITY_GUARD);
    assert_eq!(f.at(0.0, 1.0), 1);
    f.session.on_disconnected(PLAYER, Some(101));
    assert!(!f.session.metal_gates.contacts.contains(&(f.gate, PLAYER)));
    f.players = Players::test_roster(&[(PLAYER, 102)]);
    f.add_player(role::FACILITY_GUARD);
    assert_eq!(f.at(0.0, 2.0), 1);
    assert_eq!(f.at(0.0, 3.0), 0);
}

#[test]
fn pb2_metal_gate_final_session_committed_role_change_retires_old_contact() {
    let mut f = Fixture::new(role::CLASS_D);
    assert_eq!(f.at(0.0, 1.0), 0);
    assert!(f.session.metal_gates.contacts.contains(&(f.gate, PLAYER)));
    assert!(f.session.set_role_with_flags(
        PLAYER,
        role::FACILITY_GUARD,
        spawn_flags::NONE,
        &f.players,
        &mut f.world,
        &mut f.server,
        2.0,
        &mut rand::thread_rng()
    ));
    assert!(!f.session.metal_gates.contacts.contains(&(f.gate, PLAYER)));
    assert_eq!(f.at(0.0, 2.0), 1);
    assert_eq!(f.at(0.0, 3.0), 0);
}

#[test]
fn pb2_metal_gate_final_session_completed_disguise_applies_only_on_entry() {
    let mut f = Fixture::new(role::SCP_953);
    let mut params = crate::scp953::test_params();
    params.disguises[0].script =
        "PlayerRoles.PlayableScps.Scp953.Disguises.Scp953MilitaryDisguise".into();
    params.disguises[0].target_role = i32::from(role::FACILITY_GUARD);
    f.session.scp953_params = Some(params);
    f.session
        .scp953
        .insert(PLAYER, crate::scp953::Scp953::spawn(2.0, 0));
    assert_eq!(f.at(0.0, 1.0), 0);
    assert_eq!(f.at(0.0, 2.0), 0);
    assert_eq!(f.at(5.0, 3.0), 0);
    assert_eq!(f.at(0.0, 4.0), 1);
}

#[test]
fn pb2_metal_gate_final_session_metal_and_reserve_ammo_are_independent_entry_conditions() {
    let data = || {
        ItemData::parse(&serde_json::json!({"items": [
        {"item_type": item::COIN, "script": "FixtureMetal", "category": 0, "tier_flags": METAL},
        {"item_type": item::AMMO_9, "script": "FixtureAmmo", "category": category::AMMO},
    ]}).to_string()).unwrap()
    };
    let mut f = Fixture::new(role::CLASS_D);
    f.session.set_inventories(Inventories::new(data()));
    assert_eq!(f.at(0.0, 0.0), 0);
    f.give(item::COIN);
    assert_eq!(f.at(0.0, 1.0), 0);
    assert_eq!(f.at(5.0, 2.0), 0);
    assert_eq!(f.at(0.0, 3.0), 1);

    f.session.set_inventories(Inventories::new(data()));
    f.give(item::AMMO_9);
    assert!(
        f.session
            .inventories
            .as_ref()
            .unwrap()
            .carried_items(PLAYER)
            .next()
            .is_none()
    );
    assert_eq!(f.at(5.0, 4.0), 0);
    assert_eq!(f.at(0.0, 5.0), 1);
}
