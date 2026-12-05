//! Compare extracted source curves against recorded Unity Animator time and blend weights.
//! This does not yet test the runtime state machine or the positions of collision shapes.

use std::{env, fs, path::PathBuf};

use serde::Deserialize;
use sl_game::door_curves::{blend, position, rotation};
use sl_proto::templates::DoorAnimation;

#[derive(Deserialize)]
struct Trace {
    format: String,
    samples: Vec<Sample>,
}
#[derive(Deserialize)]
struct Sample {
    phase: String,
    layers: Vec<Layer>,
    leaves: Vec<Leaf>,
}
#[derive(Deserialize)]
struct Layer {
    normalized_time: f32,
    transition: bool,
    next_normalized_time: Option<f32>,
    clips: Vec<Clip>,
}
#[derive(Deserialize)]
struct Clip {
    weight: f32,
}
#[derive(Deserialize)]
struct Leaf {
    path: String,
    transform: Pose,
}
#[derive(Deserialize)]
struct Pose {
    local_position: [f32; 3],
    local_rotation: [f32; 4],
}

#[test]
fn lcz_streamed_positions_match_unity_recorded_animator_state() {
    let Some(oracle) = env::var_os("SLRUSTED_DOOR_ORACLE") else {
        eprintln!("skipped: optional private Unity door Oracle path not supplied");
        return;
    };
    let identities = PathBuf::from(
        env::var_os("SLRUSTED_DOOR_IDENTITIES")
            .expect("SLRUSTED_DOOR_IDENTITIES is required with the Oracle"),
    );
    let doc: serde_json::Value =
        serde_json::from_slice(&fs::read(identities).expect("cannot read extracted identities"))
            .expect("invalid identities JSON");
    let prefab = doc["prefabs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["object"] == "LCZ BreakableDoor")
        .expect("LCZ door prefab missing");
    let animation: DoorAnimation = prefab["behaviours"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|b| b.get("door")?.get("animation"))
        .map(|a| serde_json::from_value(a.clone()).expect("invalid door animation"))
        .expect("door animation missing");
    let clips = animation
        .compiled_curves
        .expect("regenerate identities.json with streamed door curves");
    let trace: Trace = serde_json::from_slice(&fs::read(oracle).expect("cannot read door Oracle"))
        .expect("invalid door Oracle");
    assert_eq!(trace.format, "sloracle-door-animation-v1");
    let mut count = 0;
    let mut worst = 0.0_f32;
    let mut rotation_count = 0;
    let mut rotation_worst = 0.0_f32;
    for sample in trace
        .samples
        .iter()
        .filter(|s| s.phase == "open" || s.phase == "close")
    {
        let layer = sample.layers.first().expect("missing Animator layer");
        let (target, previous) = if sample.phase == "open" {
            (&clips.open, &clips.close)
        } else {
            (&clips.close, &clips.open)
        };
        for suffix in ["Door_Left_Group", "Door_Right_Group"] {
            let leaf = sample
                .leaves
                .iter()
                .find(|l| l.path.ends_with(suffix))
                .expect("missing leaf");
            let expected = if layer.transition {
                let old = position(previous, &leaf.path, 1.0).expect("missing previous clip curve");
                let new = position(
                    target,
                    &leaf.path,
                    layer.next_normalized_time.expect("missing next state time"),
                )
                .expect("missing next clip curve");
                blend(
                    old,
                    new,
                    1.0 - layer.clips.first().expect("missing clip weight").weight,
                )
                .unwrap()
            } else {
                position(target, &leaf.path, layer.normalized_time).expect("missing clip curve")
            };
            let error = expected
                .iter()
                .zip(leaf.transform.local_position)
                .map(|(a, b)| (a - b).powi(2))
                .sum::<f32>()
                .sqrt();
            worst = worst.max(error);
            count += 1;
            if !layer.transition {
                let expected = rotation(target, &leaf.path, layer.normalized_time)
                    .expect("missing Euler curve");
                let dot = expected
                    .iter()
                    .zip(leaf.transform.local_rotation)
                    .map(|(a, b)| a * b)
                    .sum::<f32>()
                    .abs()
                    .min(1.0);
                rotation_worst = rotation_worst.max(2.0 * dot.acos());
                rotation_count += 1;
            }
        }
    }
    assert!(count > 0, "Oracle contained no comparable samples");
    eprintln!("Unity Animator leaf positions: {count} samples; max error {worst:.9} m");
    assert!(worst < 0.0001, "streamed curve mismatch: {worst} m");
    eprintln!(
        "Unity Animator leaf rotations: {rotation_count} samples; max error {rotation_worst:.6} rad"
    );
    assert!(
        rotation_count > 0 && rotation_worst < 0.002,
        "streamed rotation mismatch: {rotation_worst} rad"
    );
}
