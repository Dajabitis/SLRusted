//! `<schematic>-Animators.json`: Unity's Animator Controllers as SL-CustomObjects exports them.

use std::collections::HashMap;
use std::sync::Arc;

use serde::Deserialize;

/// `SerializableAnimatorController`.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Controller {
    pub parameters: Vec<Parameter>,
    pub default_state: Option<String>,
    pub states: Vec<State>,
    pub any_state_transitions: Vec<Transition>,
    pub clips: Vec<Clip>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Parameter {
    pub name: String,
    /// `AnimatorControllerParameterType`.
    #[serde(rename = "Type")]
    pub kind: i32,
    pub default_float: f32,
    pub default_int: i32,
    pub default_bool: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct State {
    pub name: String,
    pub clip: Option<String>,
    pub speed: f32,
    pub transitions: Vec<Transition>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            name: String::new(),
            clip: None,
            speed: 1.0,
            transitions: Vec::new(),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Transition {
    /// `None` is the default state.
    pub destination: Option<String>,
    pub has_exit_time: bool,
    /// In plays of the state's clip.
    pub exit_time: f32,
    pub can_transition_to_self: bool,
    pub conditions: Vec<Condition>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Condition {
    pub parameter: String,
    /// `AnimatorConditionMode`.
    pub mode: i32,
    pub threshold: f32,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Clip {
    pub name: String,
    /// Seconds.
    pub length: f32,
    #[serde(rename = "Loop")]
    pub looping: bool,
    pub curves: Vec<Curve>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Curve {
    /// Names from the animated block down to the target; empty is the block itself.
    pub path: String,
    /// `Transform`, `GameObject`, `Primitive` or `Light`.
    pub target: String,
    pub property: String,
    pub keys: Vec<Key>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Key {
    pub time: f32,
    pub value: f32,
    pub in_tangent: f32,
    pub out_tangent: f32,
    /// The value holds until the next key.
    pub constant: bool,
}

/// The controllers of a schematic by `AnimatorName`.
pub fn parse(json: &str) -> Result<HashMap<String, Arc<Controller>>, String> {
    let json = json.strip_prefix('\u{feff}').unwrap_or(json);
    let parsed: HashMap<String, Controller> =
        serde_json::from_str(json).map_err(|e| e.to_string())?;
    Ok(parsed
        .into_iter()
        .map(|(name, controller)| (name, Arc::new(controller)))
        .collect())
}

impl Curve {
    /// `KeyframeEvaluator.Evaluate`: Unity's Hermite interpolation between keys.
    pub fn at(&self, time: f32) -> f32 {
        let next = self.keys.partition_point(|key| key.time <= time);
        let (from, to) = match (next.checked_sub(1), self.keys.get(next)) {
            (None, first) => return first.map_or(0.0, |key| key.value),
            (Some(last), None) => return self.keys[last].value,
            (Some(from), Some(to)) => (self.keys[from], to),
        };
        if from.constant {
            return from.value;
        }
        let duration = to.time - from.time;
        let s = (time - from.time) / duration;
        let (s2, s3) = (s * s, s * s * s);
        (2.0 * s3 - 3.0 * s2 + 1.0) * from.value
            + (s3 - 2.0 * s2 + s) * duration * from.out_tangent
            + (-2.0 * s3 + 3.0 * s2) * to.value
            + (s3 - s2) * duration * to.in_tangent
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_ease_step_and_hold_their_ends() {
        let key = |time, value| Key {
            time,
            value,
            ..Key::default()
        };
        let mut curve = Curve {
            keys: vec![key(1.0, 10.0), key(3.0, 20.0)],
            ..Curve::default()
        };
        let read = |curve: &Curve| [0.0, 1.0, 1.5, 2.0, 3.0, 9.0].map(|t| curve.at(t));
        // Flat tangents ease in and out: a quarter of the way is 5/32 of the change.
        assert_eq!(read(&curve), [10.0, 10.0, 11.5625, 15.0, 20.0, 20.0]);
        curve.keys[0].constant = true;
        assert_eq!(read(&curve), [10.0, 10.0, 10.0, 10.0, 20.0, 20.0]);
        assert_eq!(Curve::default().at(1.0), 0.0);
    }
}
