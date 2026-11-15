//! Elevators of a generated facility: a chamber per group with floor doors, one floor door open
//! where it stands; a call from the floor it is at sends it to the next floor (doors close, it
//! travels, the next door opens), and positions inside it are relative to its waypoint. Needs the
//! extracted data (skipped otherwise).

use std::path::Path;
use std::sync::Arc;

use sl_game::doors::Doors;
use sl_game::elevators::{ElevatorData, Elevators, Sequence};
use sl_game::map::{apply_spawn_state, map_objects};
use sl_game::waypoints::Waypoints;
use sl_mapgen::{MapGenData, MapGenerator};
use sl_net::world::World;
use sl_net::{MirrorServer, ServerConfig};

#[test]
fn chambers_travel_between_floors() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let paths = [
        root.join("schema/schema.json"),
        root.join("world/identities.json"),
        root.join("world/mapgen.json"),
        root.join("world/elevators.json"),
    ];
    if paths.iter().any(|p| !p.exists()) {
        eprintln!("skipped: extracted data missing");
        return;
    }
    let schema = Arc::new(sl_proto::Schema::load(&paths[0]).unwrap());
    let templates = sl_proto::Templates::load(&schema, &paths[1]).unwrap();
    let facility = MapGenerator::new(&MapGenData::load(&paths[2]).unwrap())
        .unwrap()
        .generate(12345);
    let mut server = MirrorServer::new(ServerConfig::default());
    let mut world = World::new();
    let (mut map, _) = map_objects(&facility, &templates);
    let mut clock = 0;
    apply_spawn_state(&schema, &mut map, &mut clock).unwrap();
    let mut doors = Doors::new(schema.clone());
    let mut elevators = Elevators::new(ElevatorData::load(&paths[3]).unwrap());
    let mut anchors = Vec::new();
    for o in map {
        let (t, p, r) = (o.template.clone(), o.world_position, o.world_rotation);
        let net_id = world.spawn(&mut server, o.object, None, 0.0);
        doors.add(net_id, &t, p, r);
        elevators.add_door(net_id, &t, p, r);
        if t.net_id_waypoint {
            anchors.push((net_id, p));
        }
    }
    let mut waypoints = Waypoints::from_net_ids(anchors);
    let warnings = elevators.spawn_chambers(
        &schema,
        &templates,
        &mut world,
        &mut server,
        &mut rand::thread_rng(),
        0.0,
    );
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(
        elevators.chamber_count() >= 4,
        "{} chambers",
        elevators.chamber_count()
    );
    elevators.update(&schema, &mut world, &mut doors, &mut waypoints, 0.0);
    doors.take_changed(&world);

    // Every chamber stands at one open floor door.
    let open_doors = doors
        .open_states(&world)
        .into_iter()
        .filter(|(n, open)| *open && elevators.handles(*n))
        .count();
    assert_eq!(open_doors, elevators.chamber_count());

    // The first chamber stands at its door; a position inside it is relative to its waypoint.
    let (_, seq, start) = elevators.states()[0];
    assert_eq!(seq, Sequence::Ready);
    let (door, position) = elevators.chamber(0).unwrap();
    assert!(doors.target_states(&world, door).contains(&true));
    let inside = [position[0], position[1] + 1.0, position[2]];
    let rel = waypoints.relative(inside);
    assert_eq!(rel.waypoint, 1);
    let back = waypoints.world(&rel);
    assert!((0..3).all(|i| (back[i] - inside[i]).abs() < 0.01));
    // Too far away: nothing; from the floor door: it sets off.
    let far = [position[0] + 30.0, position[1], position[2]];
    assert!(!elevators.interact(&schema, &mut world, &doors, door, far));
    assert!(elevators.interact(&schema, &mut world, &doors, door, inside));
    let (_, _, dest) = elevators.states()[0];
    assert_ne!(dest, start);
    let mut t = 0.0;
    let mut seen = Vec::new();
    while t < 15.0 {
        t += 0.05;
        elevators.update(&schema, &mut world, &mut doors, &mut waypoints, t);
        let s = elevators.states()[0].1;
        if seen.last() != Some(&s) {
            seen.push(s);
        }
    }
    assert_eq!(
        seen,
        // StartingSequence lasts the lag compensation, 0 here: it passes within the call's frame.
        vec![
            Sequence::DoorClosing,
            Sequence::MovingAway,
            Sequence::Arriving,
            Sequence::DoorOpening,
            Sequence::Ready
        ]
    );
    let open_now = doors
        .open_states(&world)
        .into_iter()
        .filter(|(n, open)| *open && elevators.handles(*n))
        .count();
    assert_eq!(
        open_now,
        elevators.chamber_count(),
        "one door per chamber again"
    );
}
