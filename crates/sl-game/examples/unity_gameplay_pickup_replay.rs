//! Replays motion captured from native inventory drops and throws up to a module change.
//! The inputs are the native spawn pose/velocities, not simulated client throw requests.

use std::{collections::HashMap, env, error::Error, fs, path::Path};

use serde::Deserialize;
use sl_game::{
    collision::build_collisions,
    geometry::{length, sub},
    map::map_objects,
};
use sl_mapgen::{MapGenData, MapGenerator};
use sl_physics::{data::ColliderFile, dynamics::Motion};

#[derive(Deserialize)]
struct Trace {
    format: String,
    game_version: String,
    unity_version: String,
    seed: i32,
    fixed_step: f64,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    item: String,
    item_type: i32,
    asset_id: u32,
    input: String,
    attachment_code: Option<u32>,
    samples: Vec<Sample>,
}

#[derive(Deserialize)]
struct Sample {
    fixed_time: f64,
    mass: f32,
    physics_module: String,
    position: [f32; 3],
    rotation: [f32; 4],
    velocity: [f32; 3],
    angular_velocity: [f32; 3],
    sleeping: bool,
}

fn main() -> Result<(), Box<dyn Error>> {
    let paths: Vec<_> = env::args_os().skip(1).collect();
    let [trace, data] = paths.as_slice() else {
        return Err(
            "usage: unity_gameplay_pickup_replay <gameplay-pickups-v1.json> <data-dir>".into(),
        );
    };
    let trace: Trace = serde_json::from_slice(&fs::read(trace)?)?;
    if trace.format != "sloracle-gameplay-pickups-v1"
        || !trace.fixed_step.is_finite()
        || trace.fixed_step <= 0.0
        || trace.cases.is_empty()
    {
        return Err("invalid gameplay pickup trace".into());
    }
    let data = Path::new(data);
    let colliders = ColliderFile::load(&data.join("world/colliders.json"))?;
    let step = colliders
        .dynamics
        .as_ref()
        .ok_or("missing rigid bodies")?
        .fixed_step;
    if (step - trace.fixed_step).abs() > 1e-8 {
        return Err(format!(
            "fixed-step mismatch: Unity {}, Rust {step}",
            trace.fixed_step
        )
        .into());
    }
    let schema = sl_proto::Schema::load(&data.join("schema/schema.json"))?;
    let templates = sl_proto::Templates::load(&schema, &data.join("world/identities.json"))?;
    let facility =
        MapGenerator::new(&MapGenData::load(data.join("world/mapgen.json"))?)?.generate(trace.seed);
    let (objects, _) = map_objects(&facility, &templates);
    let owners: HashMap<_, _> = objects
        .iter()
        .enumerate()
        .map(|(index, object)| ((object.instance, object.path.clone()), index as u32 + 2))
        .collect();
    let (mut physics, _) = build_collisions(&colliders, &facility, &owners, Default::default())?;
    let dynamics = physics.dynamics_mut().ok_or("missing Rapier world")?;
    println!(
        "game={} unity={} seed={} fixed_step={step}",
        trace.game_version, trace.unity_version, trace.seed
    );
    for case in trace.cases {
        let first = case.samples.first().ok_or("empty gameplay case")?;
        let initial = Motion {
            position: first.position,
            rotation: first.rotation,
            velocity: first.velocity,
            angular_velocity: first.angular_velocity,
            sleeping: first.sleeping,
        };
        let spawned = match case.input.as_str() {
            "inventory_drop" => dynamics.spawn_item(
                1,
                case.asset_id,
                initial,
                Some(first.mass),
                initial.velocity != [0.0; 3],
                Some((case.item_type, case.attachment_code.unwrap_or_default())),
            ),
            "throw_full_force" => {
                dynamics.spawn_thrown_projectile(1, case.asset_id, initial, first.mass)
            }
            other => return Err(format!("unexpected gameplay input {other}").into()),
        };
        if !spawned {
            return Err(format!(
                "missing runtime prototype for {} (asset {})",
                case.item, case.asset_id
            )
            .into());
        }
        let mut updates = Vec::new();
        let mut position_error = 0.0_f32;
        let mut velocity_error = 0.0_f32;
        let mut angular_velocity_error = 0.0_f32;
        let mut sleep_disagreements = 0;
        let mut previous_tick = 0;
        let mut compared = 0;
        for sample in case
            .samples
            .iter()
            .take_while(|sample| sample.physics_module == first.physics_module)
        {
            let tick = ((sample.fixed_time - first.fixed_time) / step).round() as usize;
            if tick < previous_tick || !sample.fixed_time.is_finite() {
                return Err(format!("invalid fixed time in {}", case.item).into());
            }
            for _ in previous_tick..tick {
                dynamics.advance(step, &mut updates);
            }
            previous_tick = tick;
            let actual = dynamics.motion(1).ok_or("body removed during replay")?;
            position_error = position_error.max(length(sub(actual.position, sample.position)));
            velocity_error = velocity_error.max(length(sub(actual.velocity, sample.velocity)));
            angular_velocity_error = angular_velocity_error.max(length(sub(
                actual.angular_velocity,
                sample.angular_velocity,
            )));
            sleep_disagreements += usize::from(actual.sleeping != sample.sleeping);
            compared += 1;
        }
        dynamics.remove(1);
        println!(
            "item={} input={} samples={compared}/{} max_position_m={position_error:.4} max_velocity_mps={velocity_error:.4} max_angular_velocity_radps={angular_velocity_error:.4} sleep_disagreements={sleep_disagreements}",
            case.item,
            case.input,
            case.samples.len(),
        );
    }
    Ok(())
}
