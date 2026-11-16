//! The Tesla gates of a generated facility: every gate map object registers with the extracted
//! parameters, a player inside the trigger range fires the animation and the idle RPCs follow the
//! player in and out, and the hit message payload decodes. Needs the extracted data (skipped
//! otherwise).

use std::path::Path;
use std::sync::Arc;

use sl_game::map::{apply_spawn_state, map_objects};
use sl_game::tesla::{TeslaData, Teslas};
use sl_mapgen::{MapGenData, MapGenerator};
use sl_net::world::World;
use sl_net::{MirrorServer, ServerConfig};

#[test]
fn gates_idle_trigger_and_validate_hits() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let paths = [
        root.join("schema/schema.json"),
        root.join("world/identities.json"),
        root.join("world/mapgen.json"),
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
    let gate_data = TeslaData::load(&paths[1]).unwrap().gate.unwrap();
    // The official server's serialized parameters.
    assert!((gate_data.size_of_trigger - 5.1).abs() < 1e-3);
    assert!((gate_data.distance_to_idle - 6.55).abs() < 1e-3);

    let mut server = MirrorServer::new(ServerConfig::default());
    let mut world = World::new();
    let (mut map, _) = map_objects(&facility, &templates);
    let mut clock = 0;
    apply_spawn_state(&schema, &mut map, &mut clock).unwrap();
    let mut teslas = Teslas::new();
    let mut gates = 0;
    for o in map {
        let (t, p) = (o.template.clone(), o.world_position);
        let net_id = world.spawn(&mut server, o.object, None, 0.0);
        let before = teslas.states().len();
        teslas.add(net_id, &t, p, gate_data);
        gates += (teslas.states().len() - before).min(1);
    }
    // The map generator places at least one gate; the others sit inside structures that spawn
    // when their doors open.
    assert!(gates >= 1, "{gates} gates");

    // Nothing runs without players: no idle, no trigger.
    teslas.update(&mut world, &mut server, [], 0.05, 0.0);
    assert!(teslas.states().iter().all(|&(_, p, i)| !p && !i));

    // A player walking into the first gate: the idle loop starts outside the trigger but inside
    // the idle range, and the gate fires inside the trigger range.
    let net_id = teslas.states()[0].0;
    let gate_pos = teslas.position(net_id).unwrap();
    let outside = [gate_pos[0] + 6.0, gate_pos[1], gate_pos[2]];
    teslas.update(&mut world, &mut server, [outside], 0.05, 0.0);
    let (_, _, idling) = teslas
        .states()
        .iter()
        .find(|(id, _, _)| *id == net_id)
        .copied()
        .unwrap();
    assert!(idling, "the gate does not idle at {outside:?}");
    // Inside the trigger: InProgress and the windup + cooldown run out.
    teslas.update(&mut world, &mut server, [gate_pos], 0.05, 0.0);
    let (_, in_progress, _) = teslas
        .states()
        .iter()
        .find(|(id, _, _)| *id == net_id)
        .copied()
        .unwrap();
    assert!(in_progress, "the gate does not fire at {gate_pos:?}");
    // While in progress the gate cannot retrigger; once windup + cooldown have run out it
    // resets (the frame after that, a player still inside would re-fire it). A small margin
    // absorbs the f32 rounding of the tick; the player stands outside the trigger for it.
    let total = (gate_data.windup_time + gate_data.cooldown_time) as f64;
    let mut now = 0.0f64;
    while now < total + 0.2 {
        now += 0.05;
        let pos = if now <= total { gate_pos } else { outside };
        teslas.update(&mut world, &mut server, [pos], 0.05, now);
    }
    let (_, in_progress, _) = teslas
        .states()
        .iter()
        .find(|(id, _, _)| *id == net_id)
        .copied()
        .unwrap();
    assert!(!in_progress, "the gate did not leave the progress");

    // The hit message: fewer than the net id and the component, or an unknown gate.
    assert_eq!(sl_game::tesla::decode_hit(&[1, 2, 3]), None);
    assert_eq!(sl_game::tesla::decode_hit(&[7, 0, 0, 0, 2]), Some((7, 2)));
    // The shock range: the trigger radius times 2.2, inclusive.
    assert!(sl_game::tesla::in_shock_range(
        gate_data, gate_pos, gate_pos
    ));
    let far = [
        gate_pos[0] + gate_data.size_of_trigger * 2.2 + 1.0,
        gate_pos[1],
        gate_pos[2],
    ];
    assert!(!sl_game::tesla::in_shock_range(gate_data, gate_pos, far));
}
