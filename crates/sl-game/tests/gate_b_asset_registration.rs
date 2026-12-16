//! Opt-in Gate B registration check against extracted PB1 data; never opens a socket.

use std::{env, path::PathBuf};

use rand::{SeedableRng, rngs::StdRng};
use sl_game::elevators::{ElevatorData, Elevators, group};
use sl_game::map::map_objects;
use sl_mapgen::{MapGenData, MapGenerator};
use sl_net::{MirrorServer, ServerConfig, world::World};
use sl_proto::{Schema, Templates};

#[test]
#[ignore = "requires verified PB1 assets at SLRUSTED_GATE_B_TEST_DATA"]
fn pb1_gate_b_registers_both_floors_and_spawns_diagonal_cabin() {
    let root = PathBuf::from(
        env::var_os("SLRUSTED_GATE_B_TEST_DATA").expect("point at a verified PB1 data root"),
    );
    let schema = Schema::load(&root.join("schema/schema.json")).expect("PB1 schema");
    let templates =
        Templates::load(&schema, &root.join("world/identities.json")).expect("PB1 identities");
    let mapgen = MapGenData::load(&root.join("world/mapgen.json")).expect("PB1 mapgen data");
    let facility = MapGenerator::new(&mapgen).unwrap().generate(424242);
    let mut elevators =
        Elevators::new(ElevatorData::load(&root.join("world/elevators.json")).unwrap());
    let mut server = MirrorServer::new(ServerConfig::default());
    let mut world = World::new();
    let (map, _) = map_objects(&facility, &templates);
    for o in map {
        let id = world.spawn(&mut server, o.object, None, 0.0);
        elevators.add_door_with_world_scale(
            id,
            &o.template,
            o.world_position,
            o.world_rotation,
            o.world_scale,
        );
    }

    assert_eq!(elevators.level_count(group::GATE_A01), 2, "Gate A control");
    assert_eq!(elevators.level_count(group::GATE_B), 2, "Gate B floors");
    let floors = elevators.group_doors(group::GATE_B);
    assert_ne!(floors[0].0, floors[1].0, "independent floor doors");
    assert!(floors[0].1[1] < floors[1].1[1], "distinct floor heights");
    let mut rng = StdRng::seed_from_u64(7);
    let warnings =
        elevators.spawn_chambers(&schema, &templates, &mut world, &mut server, &mut rng, 0.0);
    assert!(elevators.has_chamber(group::GATE_B), "{warnings:?}");
    let index = elevators.chamber_index(group::GATE_B).unwrap();
    let id = elevators.chamber_net_id(index).unwrap();
    assert!(
        elevators
            .chamber_prefabs()
            .iter()
            .any(|(net_id, prefab)| { *net_id == id && prefab == "DiagonalCargoElevator_GateB" })
    );
}
