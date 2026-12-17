//! Test-only rotation hypotheses for frames actually present in the V2 trace.
//! Neither interpolator is selected for production based on this evidence.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::{
    Profile, TraceClip, TraceLocalRotation, angular_error_degrees, pinned_fixture, sample_unblended,
};

const TRACE_SHA256: &str = "e49e910d22dc8d563554612add4c7794db7e6793f94d0ab6b02d5d55a9242fa4";
const PROFILE_SHA256: &str = "e2d7a8610727f560a1dee7b3bdbcd3e88eef157d50d54c6339d27d5db7b1a328";

#[derive(Deserialize)]
struct Trace {
    format: String,
    sample_point: String,
    game_version: String,
    unity_version: String,
    probe_mvid: String,
    game_mvid: String,
    animation_module_mvid: String,
    seed: u32,
    net_id: u32,
    samples: Vec<Frame>,
}

#[derive(Deserialize)]
struct Frame {
    sample_index: usize,
    frame: usize,
    trip: usize,
    destination: usize,
    sequence: String,
    transition: bool,
    clips: Vec<TraceClip>,
    animator_observation: Observation,
    platform: TraceLocalRotation,
    safety: TraceLocalRotation,
    trim: Trim,
    collider_enabled: bool,
    collider_trigger: bool,
}

#[derive(Deserialize)]
struct Observation {
    current: Phase,
    next: Option<Phase>,
    transition_state: Option<Transition>,
    update_mode: String,
    enabled: bool,
    sample_in_fixed_time_step: bool,
    observed_fixed_time_s_precise: f64,
    observed_fixed_delta_s: f64,
}

#[derive(Deserialize)]
struct Phase {
    full_path_hash: i32,
    normalized_time: f32,
}

#[derive(Deserialize)]
struct Transition {
    normalized_time: f32,
    duration: f32,
    duration_unit: String,
    any_state: bool,
}

#[derive(Deserialize)]
struct Trim {
    local_position: [f64; 3],
    local_rotation: [f32; 4],
    local_scale: [f64; 3],
}

fn unit(q: [f64; 4]) -> [f64; 4] {
    let len = q.into_iter().map(|x| x * x).sum::<f64>().sqrt();
    assert!(len.is_finite() && len > 0.0);
    q.map(|x| x / len)
}

fn hypotheses(a: [f32; 4], b: [f32; 4], incoming: f32) -> [[f32; 4]; 2] {
    let a = unit(a.map(f64::from));
    let mut b = unit(b.map(f64::from));
    let mut dot = a.into_iter().zip(b).map(|(x, y)| x * y).sum::<f64>();
    if dot < 0.0 {
        b = b.map(|x| -x);
        dot = -dot;
    }
    let incoming = f64::from(incoming);
    let chord = unit(std::array::from_fn(|i| {
        a[i] * (1.0 - incoming) + b[i] * incoming
    }));
    let angle = dot.clamp(0.0, 1.0).acos();
    let arc = if angle < 1e-7 {
        chord
    } else {
        let w0 = ((1.0 - incoming) * angle).sin() / angle.sin();
        let w1 = (incoming * angle).sin() / angle.sin();
        unit(std::array::from_fn(|i| w0 * a[i] + w1 * b[i]))
    };
    [chord.map(|x| x as f32), arc.map(|x| x as f32)]
}

#[test]
#[ignore = "requires private, pinned PB1 Gate B V2 raw trace and Animator profile"]
fn gate_b_v2_observed_blends_fit_both_quaternion_hypotheses() {
    let profile_bytes = pinned_fixture("SLRUSTED_GATE_B_ANIMATION_PROFILE", PROFILE_SHA256);
    let trace_bytes = pinned_fixture("SLRUSTED_GATE_B_ANIMATION_V2_TRACE", TRACE_SHA256);
    let profile: Profile = serde_json::from_slice(&profile_bytes).unwrap();
    profile.validate().unwrap();
    let trace: Trace = serde_json::from_slice(&trace_bytes).unwrap();
    assert_eq!(trace.format, "sloracle-gate-b-animation-v2");
    assert_eq!(trace.sample_point, "mec_resume_after_wait_one_frame");
    assert_eq!(trace.game_version, "15.0.0-public-beta-1-0b66881b");
    assert_eq!(trace.unity_version, "6000.4.11f1");
    assert_eq!(trace.probe_mvid, "85b2dac7-23ba-4ae2-a6c2-e444855381e2");
    assert_eq!(trace.game_mvid, "62627bcb-0739-43c4-aa57-eeb2e702d345");
    assert_eq!(
        trace.animation_module_mvid,
        "71461a0d-0f53-4cd5-8ef5-eec0fcd68a58"
    );
    assert_eq!(
        (trace.seed, trace.net_id, trace.samples.len()),
        (12345, 584, 974)
    );

    let mut clip_names = BTreeMap::new();
    for row in trace.samples.iter().filter(|row| !row.transition) {
        let [clip] = row.clips.as_slice() else {
            panic!("expected exactly one clip at native frame {}", row.frame);
        };
        assert_eq!(clip.weight, 1.0);
        let id = row.animator_observation.current.full_path_hash;
        if let Some(known) = clip_names.insert(id, clip.name.as_str()) {
            assert_eq!(known, clip.name);
        }
    }
    assert_eq!(clip_names.len(), 5);

    let mut per_trip = [0; 2];
    let mut ready = [None; 2];
    let mut edges = BTreeMap::new();
    let mut fixed_changes = Vec::new();
    let mut previous_fixed = None::<(f64, f64)>;
    let mut direct = 0;
    let mut dominant_platform_error: f64 = 0.0;
    for (index, row) in trace.samples.iter().enumerate() {
        let o = &row.animator_observation;
        assert_eq!((row.sample_index, row.frame), (index, index + 898));
        assert!(row.trip < 2);
        assert_eq!(row.destination, 1 - row.trip);
        assert_eq!(o.update_mode, "Fixed");
        assert!(!o.enabled && !o.sample_in_fixed_time_step);
        assert!(row.collider_enabled && !row.collider_trigger);
        assert_eq!(row.trim.local_position, [0.0, -0.81, 2.89]);
        assert_eq!(row.trim.local_scale, [1.0; 3]);
        let s = std::f32::consts::FRAC_1_SQRT_2;
        assert!(angular_error_degrees(row.trim.local_rotation, [-s, 0.0, 0.0, s]) <= 0.0005);
        let fixed = (o.observed_fixed_time_s_precise, o.observed_fixed_delta_s);
        assert!(fixed.0.is_finite() && fixed.1.is_finite() && fixed.1 > 0.0);
        if let Some((then, dt)) = previous_fixed {
            assert!(fixed.0 >= then);
            if fixed.1 != dt {
                fixed_changes.push((row.trip, row.frame));
                assert!((dt - 0.020).abs() < 1e-6);
                assert!((fixed.1 - 0.0002).abs() < 1e-6);
            }
        }
        previous_fixed = Some(fixed);
        per_trip[row.trip] += 1;
        if row.sequence == "Ready" {
            assert!(ready[row.trip].replace(row.frame).is_none());
        }

        assert_eq!(row.transition, o.next.is_some());
        assert_eq!(row.transition, o.transition_state.is_some());
        let Some(next) = &o.next else {
            direct += 1;
            continue;
        };
        let observed = o.transition_state.as_ref().unwrap();
        let [from, to] = row.clips.as_slice() else {
            panic!(
                "expected two observed blend clips at native frame {}",
                row.frame
            );
        };
        assert_eq!(clip_names[&o.current.full_path_hash], from.name);
        assert_eq!(clip_names[&next.full_path_hash], to.name);
        assert!((0.0..=1.0).contains(&from.weight) && (0.0..=1.0).contains(&to.weight));
        assert!((from.weight + to.weight - 1.0).abs() <= 1e-6);
        // Observed agreement on these particular transitions, not a general
        // assumption: the reconstruction below uses the measured clip weight.
        assert!((to.weight - observed.normalized_time).abs() <= 1e-6);
        assert_eq!(observed.duration_unit, "Fixed");
        let duration = if observed.any_state { 0.05 } else { 0.25 };
        assert!((observed.duration - duration).abs() <= 1e-6);
        *edges
            .entry((row.trip, from.name.as_str(), to.name.as_str()))
            .or_insert(0) += 1;

        let from_pose = sample_unblended(&profile, &from.name, o.current.normalized_time).unwrap();
        let to_pose = sample_unblended(&profile, &to.name, next.normalized_time).unwrap();
        for (start, end, recorded) in [
            (
                from_pose.platform,
                to_pose.platform,
                row.platform.local_rotation,
            ),
            (from_pose.safety, to_pose.safety, row.safety.local_rotation),
        ] {
            for candidate in hypotheses(start, end, to.weight) {
                let error = angular_error_degrees(candidate, recorded);
                assert!(error <= 0.0005, "frame {}: {error} degrees", row.frame);
            }
        }
        let dominant = if to.weight < 0.5 {
            from_pose.platform
        } else {
            to_pose.platform
        };
        dominant_platform_error = dominant_platform_error
            .max(angular_error_degrees(dominant, row.platform.local_rotation));
        if row.trip == 1 && row.sequence == "Ready" {
            assert!((0.12..0.13).contains(&to.weight));
        }
    }
    assert_eq!(per_trip, [833, 141]);
    assert_eq!(ready, [Some(1730), Some(1871)]);
    assert_eq!(fixed_changes, [(1, 1858)]);
    assert_eq!(direct, 953);
    assert_eq!(
        edges,
        BTreeMap::from([
            ((0, "Entrance Depart", "Moving Loop"), 15),
            ((0, "Moving Loop", "Surface Arrive"), 4),
            ((1, "Surface Depart", "Entrance Arrive"), 2),
        ])
    );
    assert!(dominant_platform_error > 0.1);
}
