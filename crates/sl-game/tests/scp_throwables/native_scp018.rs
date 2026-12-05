//! Compare the native gameplay capture with the authoritative projectile path.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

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
        #[serde(default)]
        breakable_doors: Vec<DoorSample>,
    }
    #[derive(Deserialize)]
    struct DoorSample {
        position: Vec3,
        destroyed: bool,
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
        previous_bounce: Option<BounceSample>,
        next_bounce: Option<BounceSample>,
        interval_start: Option<BounceSample>,
        interval_end: Option<BounceSample>,
    }
    #[derive(Deserialize)]
    struct BounceSample {
        network_time: f64,
        position: Vec3,
        vertical_speed: f32,
    }

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let trace_override = std::env::var_os("SLRUSTED_NATIVE_PICKUP_TRACE");
    let explicit_trace = trace_override.is_some();
    let trace_path = trace_override
        .map(PathBuf::from)
        .unwrap_or_else(|| data.join("research/round55-reference/gameplay-pickups-v1.json"));
    let paths = [
        "schema/schema.json",
        "world/identities.json",
        "world/mapgen.json",
        "world/items.json",
        "world/colliders.json",
    ]
    .map(|path| data.join(path));
    if !explicit_trace && (!trace_path.exists() || paths.iter().any(|path| !path.exists())) {
        return Ok(());
    }
    let trace: Trace = serde_json::from_slice(&std::fs::read(&trace_path)?)?;
    assert_eq!(trace.game_version, "14.2.9");
    let trace_case = trace
        .cases
        .iter()
        .find(|case| case.item_type == item::SCP018)
        .ok_or("native trace lacks SCP-018")?;
    let first = trace_case.samples.first().ok_or("empty SCP-018 trace")?;
    let has_intervals = trace_case
        .samples
        .iter()
        .any(|sample| sample.interval_end.is_some());
    let schema = sl_proto::Schema::load(&paths[0])?;
    let templates = sl_proto::Templates::load(&schema, &paths[1])?;
    let facility = MapGenerator::new(&MapGenData::load(&paths[2])?)?.generate(trace.seed);
    let items = ItemData::parse(&std::fs::read_to_string(&paths[3])?)?;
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
    let colliders = ColliderFile::load(&paths[4])?;
    let (mut physics, _) = build_collisions(&colliders, &facility, &owners, Default::default())?;
    for door in trace_case
        .breakable_doors
        .iter()
        .filter(|door| door.destroyed)
    {
        let mut matches = map.iter().enumerate().filter(|(_, object)| {
            object
                .template
                .behaviours
                .iter()
                .any(|behaviour| behaviour.door.is_some())
                && length(sub(object.world_position, door.position)) < 0.05
        });
        let (index, _) = matches
            .next()
            .ok_or_else(|| format!("missing captured door at {:?}", door.position))?;
        assert!(
            matches.next().is_none(),
            "ambiguous captured door at {:?}",
            door.position
        );
        let group = index as u32 + 2;
        physics.set_group_enabled(group, false);
    }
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
            role: role::CLASS_D,
            unit_name_id: 0,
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
    let mut before_switch_error = 0.0f32;
    let mut handoff_error = None;
    let mut first_flight_error = 0.0f32;
    let mut max_error = 0.0f32;
    let mut interpolation_samples = 0;
    let mut interpolation_error = 0.0f32;
    let mut previous_segment = None;
    let trace_frames = std::env::var_os("SLRUSTED_TRACE_NATIVE_018").is_some();
    for (index, sample) in trace_case.samples.iter().enumerate() {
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
        let error = length(sub(ball.position, sample.position));
        let elapsed = sample.network_time - first.network_time;
        let prediction = ball
            .scp018
            .as_ref()
            .and_then(|state| state.prediction.as_ref());
        if let Some(prediction) = prediction {
            rust_active.get_or_insert(sample.network_time);
            assert_eq!(ball.simulated, *solver_end.get_or_insert(ball.simulated));
            if let Some(native) = &sample.previous_bounce {
                let position_error = length(sub(
                    waypoints.world(&prediction.prev.relative),
                    native.position,
                ));
                let time_error = prediction.prev.time - native.network_time;
                assert!(time_error.is_finite() && position_error.is_finite());
                handoff_error.get_or_insert(position_error);
                if has_intervals {
                    // Bound the starting pose without requiring late contacts to stay matched
                    // after native and Rust touch different triangle features.
                    assert!(
                        position_error < 0.025,
                        "handoff position error {position_error:.6} m"
                    );
                    // Across the reference throws, the wall contact preserves vertical
                    // velocity through the handoff. Compare it before any prediction casts.
                    assert!((prediction.prev.vertical_speed - native.vertical_speed).abs() < 0.01);
                    if let Some(native_contact) = &sample.next_bounce {
                        assert!((prediction.next.time - native_contact.network_time).abs() < 0.001);
                    }
                }
                if !has_intervals {
                    assert!(time_error.abs() < 0.001);
                    assert!(
                        position_error < 0.015,
                        "wrong handoff position ({position_error:.4} m)"
                    );
                }
            }
            if native_active.is_some() {
                compared += 1;
                max_error = max_error.max(error);
                if elapsed <= 0.76 {
                    first_flight_error = first_flight_error.max(error);
                }
            }
            if trace_frames
                && let (Some(start), Some(end)) = (&sample.interval_start, &sample.interval_end)
                && previous_segment != Some(end.network_time)
            {
                previous_segment = Some(end.network_time);
                eprintln!(
                    "segment native {:.6} {:?} yv={:.6} -> {:.6} {:?} yv={:.6} rust {:.6} {:?} yv={:.6} -> {:.6} {:?} yv={:.6}",
                    start.network_time - first.network_time,
                    start.position,
                    start.vertical_speed,
                    end.network_time - first.network_time,
                    end.position,
                    end.vertical_speed,
                    prediction.prev.time - first.network_time,
                    waypoints.world(&prediction.prev.relative),
                    prediction.prev.vertical_speed,
                    prediction.next.time - first.network_time,
                    waypoints.world(&prediction.next.relative),
                    prediction.next.vertical_speed,
                );
            }
        } else if native_active.is_none() {
            before_switch_error = before_switch_error.max(error);
        }
        if let (Some(start), Some(end)) = (&sample.interval_start, &sample.interval_end) {
            let [x, _, z] = sub(end.position, start.position);
            let horizontal_squared = x * x + z * z;
            if horizontal_squared > 1e-4 {
                // The rigidbody snapshot may have been produced on an earlier Update than the
                // capture's FixedUpdate timestamp. Recover its phase from horizontal progress.
                let [from_x, _, from_z] = sub(sample.position, start.position);
                let progress = (from_x * x + from_z * z) / horizontal_squared;
                if (0.01..0.99).contains(&progress) {
                    let duration = (end.network_time - start.network_time) as f32;
                    let isolated = interpolate_segment(
                        start.position,
                        end.position,
                        start.vertical_speed,
                        duration,
                        duration * progress,
                    );
                    interpolation_samples += 1;
                    interpolation_error =
                        interpolation_error.max(length(sub(isolated, sample.position)));
                }
            }
        }
        if trace_frames {
            eprintln!(
                "sample {index} t={:.6} native {:?} v={:?} rust {:?} v={:?} w={:?} distance={:.6} next={:?}",
                elapsed,
                sample.position,
                sample.velocity,
                ball.position,
                ball.velocity,
                ball.angular,
                error,
                prediction.map(|p| (
                    p.next.time - first.network_time,
                    waypoints.world(&p.next.relative)
                )),
            );
            for (name, bounce) in [
                ("previous", sample.previous_bounce.as_ref()),
                ("next", sample.next_bounce.as_ref()),
            ] {
                if let Some(bounce) = bounce {
                    eprintln!(
                        "native {name} bounce t={:.6} position={:?} vertical_speed={:.6}",
                        bounce.network_time - first.network_time,
                        bounce.position,
                        bounce.vertical_speed,
                    );
                }
            }
        }
    }
    let difference = rust_active.ok_or("Rust SCP-018 never activated")?
        - native_active.ok_or("native SCP-018 never activated")?;
    assert!(
        compared > 100,
        "the comparison must reach the custom module"
    );
    if !has_intervals
        && trace.seed == 260866326
        && trace_case.breakable_doors.iter().any(|door| door.destroyed)
    {
        assert!(
            first_flight_error < 1.0,
            "the ball must clear the recorded destroyed doors on its first flight ({first_flight_error:.3} m)"
        );
    }
    eprintln!(
        "SCP-018 seed {}: {compared} active samples, activation delay {difference:.4} s, pre-switch error {before_switch_error:.4} m, first flight error {first_flight_error:.4} m, max position error {max_error:.4} m",
        trace.seed
    );
    if let Some(error) = handoff_error {
        eprintln!("handoff position error {error:.6} m");
    }
    if has_intervals {
        eprintln!(
            "native endpoint interpolation: {interpolation_samples} interior samples, maximum error {interpolation_error:.6} m"
        );
        assert!(interpolation_samples > 100 && interpolation_error < 0.01);
    }
    Ok(())
}
