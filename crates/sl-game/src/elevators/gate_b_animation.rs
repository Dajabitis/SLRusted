//! Validated input for `DiagonalCargoElevatorChamber`'s sequence Animator.

use std::collections::{BTreeMap, HashSet};

use serde::Deserialize;

mod runtime;
pub(super) use runtime::Runtime;

#[cfg(test)]
mod clip_sampling;

const PLATFORM: &str = "Trim_Elevator_GateB/Platform";
const SAFETY: &str = "Trim_Elevator_GateB/Platform/Safety Rotation Axis";
pub(crate) const PREFAB: &str = "DiagonalCargoElevator_GateB";
pub(crate) const PLATFORM_COLLIDER: &str =
    "DiagonalCargoElevator_GateB/Trim_Elevator_GateB/Platform";
pub(crate) const SAFETY_PATH: &str =
    "DiagonalCargoElevator_GateB/Trim_Elevator_GateB/Platform/Safety Rotation Axis";
pub(crate) const BRIDGE_COLLIDER: &str =
    "DiagonalCargoElevator_GateB/Trim_Elevator_GateB/Platform/Safety Rotation Axis/Bridge_safety";

pub(crate) fn is_panel_path(path: &str) -> bool {
    path == PLATFORM_COLLIDER
        || path
            .strip_prefix(PLATFORM_COLLIDER)
            .is_some_and(|tail| tail.starts_with('/'))
}
const STATES: [&str; 5] = [
    "Moving Loop",
    "Surface Depart",
    "Entrance Arrive",
    "Entrance Depart",
    "Surface Arrive",
];

#[derive(Clone, Debug, Deserialize)]
pub(super) struct Profile {
    controller: String,
    animator_enabled: bool,
    ticks_while_active: u32,
    default: String,
    transforms: Vec<Transform>,
    states: Vec<State>,
    any_state: Vec<Transition>,
}

#[derive(Clone, Debug, Deserialize)]
struct Transform {
    path: String,
    position: [f32; 3],
    rotation: [f32; 4],
    scale: [f32; 3],
}

#[derive(Clone, Debug, Deserialize)]
struct State {
    name: String,
    clip: String,
    duration: f32,
    speed: f32,
    #[serde(rename = "loop")]
    looping: bool,
    bindings: BTreeMap<u8, (String, u32, u32)>,
    constants: BTreeMap<u8, f32>,
    frames: Vec<Frame>,
    transitions: Vec<Transition>,
}

#[derive(Clone, Debug, Deserialize)]
struct Frame {
    time: f32,
    keys: Vec<Key>,
}

#[derive(Clone, Debug, Deserialize)]
struct Key {
    index: u8,
    coefficients: [f32; 4],
}

#[derive(Clone, Debug, Deserialize)]
struct Transition {
    destination: String,
    duration: f32,
    fixed: bool,
    exit: Option<f32>,
    #[serde(rename = "self")]
    can_self: bool,
    conditions: Vec<Condition>,
}

#[derive(Clone, Debug, Deserialize)]
struct Condition {
    parameter: String,
    mode: u8,
    threshold: f32,
}

impl Profile {
    pub(super) fn validate(&self) -> Result<(), String> {
        let invalid = || "invalid Gate B Animator data; regenerate elevators.json".to_owned();
        if self.controller != "Cargo Elevator"
            || self.animator_enabled
            || self.ticks_while_active != 75
            || self.default != "Moving Loop"
            || self.states.len() != STATES.len()
            || self.any_state.len() != 4
            || self.transforms.len() != 3
        {
            return Err(invalid());
        }
        let mut paths = HashSet::new();
        for transform in &self.transforms {
            let rotation_norm: f32 = transform.rotation.iter().map(|x| x * x).sum();
            if !paths.insert(transform.path.as_str())
                || transform
                    .position
                    .iter()
                    .chain(&transform.rotation)
                    .chain(&transform.scale)
                    .any(|x| !x.is_finite())
                || rotation_norm <= f32::EPSILON
                || transform.scale != [1.0; 3]
            {
                return Err(invalid());
            }
        }
        let prefix = "DiagonalCargoElevator_GateB/";
        if !paths.contains(format!("{prefix}{PLATFORM}").as_str())
            || !paths.contains(format!("{prefix}{SAFETY}").as_str())
            || !paths.contains(format!("{prefix}{SAFETY}/Bridge_safety").as_str())
        {
            return Err(invalid());
        }
        let mut names = HashSet::new();
        for state in &self.states {
            if !STATES.contains(&state.name.as_str())
                || !names.insert(state.name.as_str())
                || state.clip != state.name
                || !state.duration.is_finite()
                || state.duration <= 0.0
                || !state.speed.is_finite()
                || state.speed != 1.0
                || state.looping != (state.name == "Moving Loop")
                || state.bindings.len() != 6
            {
                return Err(invalid());
            }
            for index in 0..6 {
                let expected = if index < 3 { PLATFORM } else { SAFETY };
                if !state
                    .bindings
                    .get(&index)
                    .is_some_and(|(path, attr, ty)| path == expected && *attr == 4 && *ty == 4)
                {
                    return Err(invalid());
                }
            }
            let mut covered = [false; 6];
            for (&index, &value) in &state.constants {
                if index >= 6 || !value.is_finite() {
                    return Err(invalid());
                }
                covered[usize::from(index)] = true;
            }
            let mut last_time = -1.0;
            for frame in &state.frames {
                if !frame.time.is_finite()
                    || frame.time < last_time
                    || frame.time > state.duration + 0.001
                {
                    return Err(invalid());
                }
                last_time = frame.time;
                let mut frame_indices = HashSet::new();
                for key in &frame.keys {
                    if key.index >= 6
                        || !frame_indices.insert(key.index)
                        || key.coefficients.iter().any(|v| !v.is_finite())
                        || state.constants.contains_key(&key.index)
                    {
                        return Err(invalid());
                    }
                    if frame.time <= 0.0 {
                        covered[usize::from(key.index)] = true;
                    }
                }
            }
            if covered.contains(&false) {
                return Err(invalid());
            }
            for transition in &state.transitions {
                validate_transition(transition, &invalid)?;
            }
        }
        for transition in &self.any_state {
            if transition.can_self {
                return Err(invalid());
            }
            validate_transition(transition, &invalid)?;
        }
        if !self.matches_active_graph() {
            return Err(invalid());
        }
        Ok(())
    }

    /// This runtime is the one authored Cargo graph, not a Unity controller interpreter.
    fn matches_active_graph(&self) -> bool {
        let condition = |t: &Transition, param: &str, mode, threshold| {
            t.conditions
                .iter()
                .filter(|c| c.parameter == param && c.mode == mode && c.threshold == threshold)
                .count()
                == 1
        };
        let any = [
            ("Surface Arrive", 1.0, 3, 3.0, 0.05),
            ("Entrance Arrive", 0.0, 3, 3.0, 0.05),
            ("Surface Depart", 0.0, 6, 1.0, 0.0),
            ("Entrance Depart", 1.0, 6, 1.0, 0.0),
        ];
        any.into_iter().all(|(name, floor, mode, seq, duration)| {
            self.any_state.iter().any(|t| {
                t.destination == name
                    && t.duration == duration
                    && t.exit.is_none()
                    && t.conditions.len() == 2
                    && condition(t, "CurDestination", 6, floor)
                    && condition(t, "CurSequence", mode, seq)
            })
        }) && self.states.iter().all(|state| {
            if matches!(state.name.as_str(), "Surface Depart" | "Entrance Depart") {
                matches!(state.transitions.as_slice(), [t]
                    if t.destination == "Moving Loop"
                        && t.duration == 0.25
                        && t.exit == Some(0.880_952_36)
                        && t.conditions.is_empty())
            } else {
                state.transitions.is_empty()
            }
        })
    }
}

fn validate_transition(t: &Transition, invalid: &impl Fn() -> String) -> Result<(), String> {
    if !STATES.contains(&t.destination.as_str())
        || !t.duration.is_finite()
        || t.duration < 0.0
        || !t.fixed
        || t.exit.is_some_and(|v| !v.is_finite() || v < 0.0)
        || t.conditions.iter().any(|c| {
            !matches!(c.parameter.as_str(), "CurDestination" | "CurSequence")
                || !matches!(c.mode, 3 | 6)
                || !c.threshold.is_finite()
        })
    {
        return Err(invalid());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::ElevatorData;
    use std::path::PathBuf;

    #[test]
    #[ignore = "requires PB1 data from SLRUSTED_GATE_B_TEST_DATA"]
    fn gate_b_profile_requires_complete_and_valid_animator() {
        let root = PathBuf::from(std::env::var_os("SLRUSTED_GATE_B_TEST_DATA").expect("PB1 data"));
        let text = std::fs::read_to_string(root.join("world/elevators.json")).unwrap();
        ElevatorData::parse(&text).expect("matching extracted PB1 Animator");
        let original: serde_json::Value = serde_json::from_str(&text).unwrap();
        let index = original["custom"]
            .as_array()
            .unwrap()
            .iter()
            .position(|item| item["group"] == 1)
            .unwrap();
        let mut missing = original.clone();
        missing["custom"][index]["chamber"]
            .as_object_mut()
            .unwrap()
            .remove("gate_b_animation");
        assert!(
            ElevatorData::parse(&missing.to_string())
                .unwrap_err()
                .contains("Gate B Animator")
        );
        let mut invalid = original;
        invalid["custom"][index]["chamber"]["gate_b_animation"]["states"][0]["duration"] = 0.into();
        assert!(
            ElevatorData::parse(&invalid.to_string())
                .unwrap_err()
                .contains("Gate B Animator")
        );
    }
}
