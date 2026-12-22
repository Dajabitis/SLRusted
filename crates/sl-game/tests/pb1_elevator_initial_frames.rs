//! Opt-in, no-socket first-frame audit of authentic PB1 elevator assets (seed 424242).

use std::{env, path::PathBuf, sync::Arc};

use rand::rngs::mock::StepRng;
use sl_game::doors::Doors;
use sl_game::elevators::{ElevatorData, Elevators, group, group_name};
use sl_game::map::map_objects;
use sl_game::waypoints::Waypoints;
use sl_mapgen::{MapGenData, MapGenerator};
use sl_net::{MirrorServer, ServerConfig, world::World};
use sl_proto::{Schema, Templates};

#[test]
#[ignore = "requires verified PB1 assets at SLRUSTED_GATE_B_TEST_DATA"]
fn pb1_initial_elevator_frames_cover_every_registered_group() {
    let root = PathBuf::from(
        env::var_os("SLRUSTED_GATE_B_TEST_DATA").expect("point at a verified PB1 data root"),
    );
    let schema = Arc::new(Schema::load(&root.join("schema/schema.json")).expect("PB1 schema"));
    let templates =
        Templates::load(&schema, &root.join("world/identities.json")).expect("PB1 identities");
    let mapgen = MapGenData::load(root.join("world/mapgen.json")).expect("PB1 mapgen data");
    let facility = MapGenerator::new(&mapgen).unwrap().generate(424242);
    let mut elevators =
        Elevators::new(ElevatorData::load(&root.join("world/elevators.json")).unwrap());
    let mut server = MirrorServer::new(ServerConfig::default());
    let mut world = World::new();
    let mut doors = Doors::new(schema.clone());
    let (map, _) = map_objects(&facility, &templates);
    for o in map {
        let id = world.spawn(&mut server, o.object, None, 0.0);
        doors.add(id, &o.template, o.world_position, o.world_rotation);
        elevators.add_door_with_world_scale(
            id,
            &o.template,
            o.world_position,
            o.world_rotation,
            o.world_scale,
        );
    }

    // Force floor 1 when selecting between two equally weighted floors. Miniwave's stock
    // startup uses configured reset floor 0 and must not consume this choice.
    let mut rng = StepRng::new(1 << 63, 0);
    let warnings =
        elevators.spawn_chambers(&schema, &templates, &mut world, &mut server, &mut rng, 0.0);
    let mut minwave_mismatches = Vec::new();
    let before = elevators
        .chamber_poses()
        .map(|(id, _, _)| (id, world.get(id).unwrap().position))
        .collect::<std::collections::BTreeMap<_, _>>();
    elevators.update(&mut world, &mut doors, &mut Waypoints::default(), 0.0);
    let mut matrix = Vec::new();
    let prefabs = elevators.chamber_prefabs();
    assert!(
        !elevators.has_chamber(group::SCP_953),
        "PB1 data must not include the PB2 chamber"
    );
    for g in 0..=group::SZ_MINIWAVE_SPAWN_05 {
        let name = group_name(g);
        let floors = elevators.group_doors(g);
        let id = elevators
            .chamber_index(g)
            .and_then(|i| elevators.chamber_net_id(i))
            .unwrap_or_else(|| panic!("{name} did not register a cabin: {warnings:?}"));
        let prefab = &prefabs.iter().find(|(net, _)| *net == id).unwrap().1;
        let pose = elevators
            .chamber_poses()
            .find_map(|(net, pos, _)| (net == id).then_some(pos))
            .unwrap();
        let initial_floor = floors.iter().position(|(_, target)| *target == pose);
        matrix.push((
            name.clone(),
            floors.len(),
            prefab,
            before[&id],
            initial_floor,
            pose,
        ));
        assert_eq!(floors.len(), 2, "{name}");
        assert_eq!(world.get(id).unwrap().position, pose, "{name}");
        if g >= group::SZ_MINIWAVE_SPAWN_01 && initial_floor != Some(0) {
            minwave_mismatches.push((name, initial_floor));
        }
    }
    for row in matrix {
        eprintln!("{row:?}");
    }
    assert!(
        minwave_mismatches.is_empty(),
        "PB1 Miniwave reset is 0: {minwave_mismatches:?}"
    );
}
