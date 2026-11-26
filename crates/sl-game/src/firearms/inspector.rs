//! `SimpleInspectorModule`: the prefab sync id and its authored inspect transitions.

use super::animator::RawAnimatorCondition;
use super::types::RawFirearm;

#[derive(Clone, Debug)]
struct Branch {
    conditions: Vec<RawAnimatorCondition>,
    duration: f64,
}

#[derive(Clone, Debug)]
pub(super) struct Template {
    pub sync_id: u8,
    branches: Vec<Branch>,
}

impl Template {
    pub fn parse(raw: &RawFirearm) -> Option<Self> {
        let index = raw.subcomponent_index(".SimpleInspectorModule")?;
        let sync_id = u8::try_from(index).ok()?;
        let mask = raw.subcomponents[index].fields["_inspectLayer"]["_maskValue"]
            .as_u64()
            .unwrap_or(0);
        let mut branches = Vec::new();
        if let Some(animator) = &raw.animator {
            for layer in &animator.layers {
                let Some(bit) = u32::try_from(layer.index)
                    .ok()
                    .and_then(|n| 1u64.checked_shl(n))
                else {
                    continue;
                };
                if mask & bit == 0 {
                    continue;
                }
                let entries = layer.any_state_transitions.iter().chain(
                    layer
                        .states
                        .iter()
                        .filter(|state| state.tag == "Idle")
                        .flat_map(|state| state.transitions.iter()),
                );
                for entry in entries {
                    if !entry
                        .conditions
                        .iter()
                        .any(|c| (c.param == "Inspect" || c.param == "StartInspect") && c.mode == 1)
                    {
                        continue;
                    }
                    let Some(state) = layer
                        .states
                        .iter()
                        .find(|s| Some(s.index) == entry.destination_state)
                    else {
                        continue;
                    };
                    let Some(clip) = &state.clip else { continue };
                    if state.loop_clip || state.speed <= 0.0 || state.speed_param.is_some() {
                        continue;
                    }
                    let Some(exit) = state.transitions.iter().find(|t| {
                        t.has_exit_time
                            && t.conditions.is_empty()
                            && layer
                                .states
                                .iter()
                                .any(|s| Some(s.index) == t.destination_state && s.tag == "Idle")
                    }) else {
                        continue;
                    };
                    let clip_seconds = f64::from(clip.length / state.speed);
                    let transition_seconds = if exit.has_fixed_duration {
                        f64::from(exit.duration)
                    } else {
                        clip_seconds * f64::from(exit.duration)
                    };
                    let duration = clip_seconds * f64::from(exit.exit_time) + transition_seconds;
                    if duration.is_finite() && duration > 0.0 {
                        branches.push(Branch {
                            conditions: entry.conditions.clone(),
                            duration,
                        });
                    }
                }
            }
        }
        Some(Self { sync_id, branches })
    }

    /// The first transition matching the current animator inputs, if the exported graph
    /// contains a timed path back to an idle-tagged state.
    pub fn duration(&self, parameter: impl Fn(&str) -> Option<f32>) -> Option<f64> {
        self.branches
            .iter()
            .find(|branch| {
                branch.conditions.iter().all(|condition| {
                    let value = match condition.param.as_str() {
                        "Inspect" | "StartInspect" => Some(1.0),
                        name => parameter(name),
                    };
                    value.is_some_and(|value| condition.matches(value))
                })
            })
            .map(|branch| branch.duration)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::firearms::types::RawItems;

    #[test]
    fn exported_inspectors_have_timed_idle_paths() {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/world/items.json");
        if !path.exists() {
            return;
        }
        let items: RawItems =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let mut found = 0;
        for item in items.items {
            let Some(raw) = item.firearm else { continue };
            let Some(template) = Template::parse(&raw) else {
                continue;
            };
            found += 1;
            assert!(
                !template.branches.is_empty(),
                "item {} has no timed inspect exit; regenerate items.json",
                item.item_type
            );
        }
        assert!(found > 0, "no inspector modules; regenerate items.json");
    }
}
