//! Compare the native gameplay capture with the authoritative projectile path.

use std::{collections::HashMap, path::Path};

use super::*;

#[test]
fn replay_native_scp018_through_the_physics_switch() -> Result<(), Box<dyn std::error::Error>> {
    use crate::collision::build_collisions;
    use crate::damage::Attacker;
    use crate::inventory::{Inventories, ItemData, item};
    use crate::map::map_objects;
    use crate::roles::role;
    use serde::Deserialize;
    use sl_mapgen::{MapGenData, MapGenerator};
    use sl_physics::data::ColliderFile;

    #[derive(Deserialize)]
    struct Trace {
        game_version: String,
        seed: i32,
        cases: Vec<Case>,
    }
    #[derive(Deserialize)]
    struct Case {
        item_type: i32,
        samples: Vec<Sample>,
    }
    #[derive(Deserialize)]
    struct Sample {
        network_time: f64,
        position: Vec3,
        rotation: [f32; 4],
        velocity: Vec3,
        angular_velocity: Vec3,
        mass: f32,
        physics_module: String,
    }

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let paths = [
        "research/round55-reference/gameplay-pickups-v1.json",
        "schema/schema.json",
        "world/identities.json",
        "world/mapgen.json",
        "world/items.json",
        "world/colliders.json",
    ]
    .map(|path| data.join(path));
    if paths.iter().any(|path| !path.exists()) {
        return Ok(());
    }
    let trace: Trace = serde_json::from_slice(&std::fs::read(&paths[0])?)?;
    assert_eq!(trace.game_version, "14.2.9");
    let trace_case = trace
        .cases
        .iter()
        .find(|case| case.item_type == item::SCP018)
        .ok_or("native trace lacks SCP-018")?;
    let first = trace_case.samples.first().ok_or("empty SCP-018 trace")?;
    let schema = sl_proto::Schema::load(&paths[1])?;
    let templates = sl_proto::Templates::load(&schema, &paths[2])?;
    let facility = MapGenerator::new(&MapGenData::load(&paths[3])?)?.generate(trace.seed);
    let items = ItemData::parse(&std::fs::read_to_string(&paths[4])?)?;
    let (map, _) = map_objects(&facility, &templates);
    let mut owners = HashMap::new();
    let mut anchors = Vec::new();
    for (index, object) in map.iter().enumerate() {
        let id = index as u32 + 2;
        owners.insert((object.instance, object.path.clone()), id);
        if object.template.net_id_waypoint {
            anchors.push((id, object.world_position));
        }
    }
    let colliders = ColliderFile::load(&paths[5])?;
    let (mut physics, _) = build_collisions(&colliders, &facility, &owners, Default::default())?;
    let waypoints = Waypoints::from_net_ids(anchors);
    let mut world = World::new();
    let mut server = MirrorServer::new(sl_net::ServerConfig::default());
    let mut grenades = super::super::Grenades::default();
    grenades.load(Inventories::new(items).take_grenade_configs(), &templates);
    assert!(grenades.spawn(
        sl_net::world::HOST_CONNECTION,
        Attacker {
            net_id: 0,
            player_id: 0,
            nickname: String::new(),
            role: role::CLASS_D
        },
        item::SCP018,
        1,
        Some(first.mass),
        first.position,
        first.rotation,
        first.velocity,
        first.angular_velocity,
        &schema,
        &waypoints,
        &mut world,
        &mut server,
        first.network_time,
        false,
        Some(&mut physics),
    ));

    let mut native_active = None;
    let mut rust_active = None;
    let mut solver_end = None;
    let mut compared = 0;
    let mut max_error = 0.0f32;
    for sample in &trace_case.samples {
        grenades.update(
            Some(&mut physics),
            &schema,
            &waypoints,
            &mut world,
            &mut server,
            sample.network_time,
            1.0,
        );
        let ball = grenades
            .active
            .first()
            .ok_or("SCP-018 left the Rust fixture before the trace ended")?;
        if sample.physics_module == "Scp018Physics" {
            native_active.get_or_insert(sample.network_time);
        }
        if ball
            .scp018
            .as_ref()
            .is_some_and(|state| state.prediction.is_some())
        {
            rust_active.get_or_insert(sample.network_time);
            assert_eq!(ball.simulated, *solver_end.get_or_insert(ball.simulated));
            if native_active.is_some() {
                compared += 1;
                max_error = max_error.max(length(sub(ball.position, sample.position)));
            }
        }
    }
    let difference = rust_active.ok_or("Rust SCP-018 never activated")?
        - native_active.ok_or("native SCP-018 never activated")?;
    assert!(
        compared > 100,
        "the comparison must reach the custom module"
    );
    eprintln!(
        "SCP-018 seed {}: {compared} active samples, activation delay {difference:.4} s, max position error {max_error:.4} m",
        trace.seed
    );
    Ok(())
}
