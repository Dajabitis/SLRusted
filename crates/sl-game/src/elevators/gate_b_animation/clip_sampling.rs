//! Gate B source-only clip sampler and external native-capture regression.
//!
//! The caller supplies recorded AnimatorStateInfo.normalizedTime. This does
//! not derive a clip clock from NetworkTime, choose a state, or sample blends.

use std::path::PathBuf;

use serde::Deserialize;
use sha2::{Digest, Sha256};

use super::Profile;

mod v2_capture;

fn sample_unblended(
    profile: &Profile,
    clip: &str,
    normalized_time: f32,
) -> Option<super::runtime::Rotations> {
    let state = profile.states.iter().find(|state| state.clip == clip)?;
    super::runtime::sample_state(state, normalized_time)
}

#[derive(Deserialize)]
struct Trace {
    format: String,
    game_version: String,
    unity_version: String,
    seed: u32,
    net_id: u32,
    samples: Vec<TraceFrame>,
}

#[derive(Deserialize)]
struct TraceFrame {
    trip: usize,
    frame: u32,
    sequence: String,
    destination: usize,
    transition: bool,
    normalized_time: f32,
    clips: Vec<TraceClip>,
    platform: TraceLocalRotation,
    safety: TraceLocalRotation,
    collider_enabled: bool,
    collider_trigger: bool,
}

#[derive(Deserialize)]
struct TraceClip {
    name: String,
    weight: f32,
}

#[derive(Deserialize)]
struct TraceLocalRotation {
    local_rotation: [f32; 4],
}

pub(super) fn pinned_fixture(variable: &str, digest: &str) -> Vec<u8> {
    let path = PathBuf::from(std::env::var_os(variable).expect(variable));
    let bytes = std::fs::read(path).expect(variable);
    assert_eq!(
        format!("{:x}", Sha256::digest(&bytes)),
        digest,
        "{variable}"
    );
    bytes
}

pub(super) fn angular_error_degrees(a: [f32; 4], b: [f32; 4]) -> f64 {
    fn normalized(q: [f32; 4]) -> [f64; 4] {
        let q = q.map(f64::from);
        let norm = q.iter().map(|value| value * value).sum::<f64>().sqrt();
        assert!(norm.is_finite() && norm > 0.0);
        q.map(|value| value / norm)
    }
    let a = normalized(a);
    let mut b = normalized(b);
    if a.iter().zip(b).map(|(x, y)| x * y).sum::<f64>() < 0.0 {
        b = b.map(|value| -value);
    }
    let chord = a
        .into_iter()
        .zip(b)
        .map(|(x, y)| (x - y).powi(2))
        .sum::<f64>()
        .sqrt();
    (4.0 * (chord * 0.5).min(1.0).asin()).to_degrees()
}

#[test]
#[ignore = "requires the exact private PB1 Animator profile and native Gate B trace"]
fn gate_b_native_unblended_rotations_match_captured_frames() {
    let profile_bytes = pinned_fixture(
        "SLRUSTED_GATE_B_ANIMATION_PROFILE",
        "e2d7a8610727f560a1dee7b3bdbcd3e88eef157d50d54c6339d27d5db7b1a328",
    );
    let trace_bytes = pinned_fixture(
        "SLRUSTED_GATE_B_ANIMATION_TRACE",
        "44281f52f0ed1ae616fe0d0a9400b196fc5f223e3276654dd06290001e2046db",
    );
    let profile: Profile = serde_json::from_slice(&profile_bytes).unwrap();
    profile.validate().unwrap();
    let trace: Trace = serde_json::from_slice(&trace_bytes).unwrap();
    assert_eq!(trace.format, "sloracle-gate-b-animation-v1");
    assert_eq!(trace.game_version, "15.0.0-public-beta-1-0b66881b");
    assert_eq!(trace.unity_version, "6000.4.11f1");
    assert_eq!((trace.seed, trace.net_id), (12345, 584));
    assert_eq!(trace.samples.len(), 1667);

    let mut counts = [0; 2];
    let mut ready = [None; 2];
    let mut compared = 0;
    let mut transitions = 0;
    for (index, row) in trace.samples.iter().enumerate() {
        assert_eq!(row.frame, 894 + u32::try_from(index).unwrap());
        assert!(row.trip < 2);
        assert_eq!(row.destination, row.trip);
        assert!(row.collider_enabled && !row.collider_trigger);
        counts[row.trip] += 1;
        if row.sequence == "Ready" {
            assert!(ready[row.trip].replace(row.frame).is_none());
        }
        if row.transition {
            // Next-state phase isn't in this record; do not silently use the
            // current normalized time for both inputs of the transition.
            assert_eq!(row.clips.len(), 2);
            transitions += 1;
            continue;
        }
        let [clip] = row.clips.as_slice() else {
            panic!("expected exactly one clip at native frame {}", row.frame);
        };
        assert_eq!(clip.weight, 1.0);
        let actual = sample_unblended(&profile, &clip.name, row.normalized_time)
            .expect("one validated native clip with six active channels");
        for (part, expected, actual) in [
            ("Platform", row.platform.local_rotation, actual.platform),
            (
                "Safety Rotation Axis",
                row.safety.local_rotation,
                actual.safety,
            ),
        ] {
            let error = angular_error_degrees(expected, actual);
            assert!(
                error <= 0.0005,
                "{part}, trip {}, frame {}, clip {}: {error} degrees",
                row.trip,
                row.frame,
                clip.name
            );
        }
        compared += 1;
    }
    assert_eq!(counts, [834, 833]);
    assert_eq!(ready, [Some(1727), Some(2560)]);
    assert_eq!((compared, transitions), (1627, 40));
}
