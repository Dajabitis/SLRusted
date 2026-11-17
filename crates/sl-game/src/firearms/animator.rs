//! Shared firearm animation event sequences (`AnimationTriggerReloaderModule`) and extracted
//! `AnimatorController` state/transition graphs (`data/world/items.json` `firearm.animator`).

use std::collections::HashMap;

use serde::Deserialize;

use super::types::RawEvent;

/// What an animation event does on the server.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Op {
    RemoveMagazine,
    InsertMagazine,
    InsertEmptyMagazine,
    LoadAmmo(i32),
    CycleAction,
    UnloadChambered,
    LockBolt,
    Stop,
    Equip,
}

impl Op {
    pub(crate) fn parse(method: &str, int: i64, mode: i64) -> Option<Op> {
        Some(match method {
            "ServerRemoveMagazine" => Op::RemoveMagazine,
            "ServerInsertMagazine" => Op::InsertMagazine,
            "ServerInsertEmptyMagazine" => Op::InsertEmptyMagazine,
            // PersistentListenerMode.Int is 3.
            "ServerLoadAmmoFromInventory" => {
                Op::LoadAmmo(if mode == 3 { int as i32 } else { i32::MAX })
            }
            "ServerCycleAction" => Op::CycleAction,
            "ServerUnloadChambered" => Op::UnloadChambered,
            "ServerLockBolt" => Op::LockBolt,
            "StopReloadingAndUnloading" => Op::Stop,
            "Equip" => Op::Equip,
            _ => return None,
        })
    }
}

/// The server events of one animation state: (seconds from the state's start, what happens),
/// and the state's length.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Sequence {
    pub(crate) events: Vec<(f32, Op)>,
    pub(crate) length: f32,
}

impl Sequence {
    pub(crate) fn has(&self, op: fn(&Op) -> bool) -> bool {
        self.events.iter().any(|(_, o)| op(o))
    }

    pub(crate) fn sorted_from_events(events: &[RawEvent]) -> Vec<Self> {
        let mut states: HashMap<i64, Sequence> = HashMap::new();
        for e in events {
            let Some(clip) = &e.clip else {
                continue;
            };
            let seq = states.entry(e.state).or_default();
            seq.length = clip.length;
            let time = e.frame / clip.sample_rate.max(1.0);
            for c in &e.calls {
                if let Some(op) = Op::parse(&c.method, c.int, c.mode) {
                    seq.events.push((time, op));
                }
            }
        }
        let mut sorted: Vec<Sequence> = states
            .into_values()
            .filter(|s| !s.events.is_empty())
            .collect();
        for s in &mut sorted {
            s.events.sort_by(|a, b| a.0.total_cmp(&b.0));
        }
        sorted.sort_by(|a, b| a.length.total_cmp(&b.length));
        sorted
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum JobKind {
    Reload,
    Unload,
    /// Chambering after a magazine was loaded into an unloaded weapon.
    Chamber,
    /// The first draw, which cocks the weapon.
    Pickup,
}

#[derive(Clone, Debug)]
pub(crate) struct Job {
    pub(crate) kind: JobKind,
    pub(crate) started: f64,
    pub(crate) speed: f32,
    pub(crate) sequence: Sequence,
    pub(crate) next: usize,
    pub(crate) chamber_after: bool,
}

/// Extracted `AnimatorController` graph from `items.json` (`firearm.animator`).
#[allow(dead_code)]
#[derive(Clone, Debug, Default, Deserialize)]
pub(crate) struct RawAnimator {
    #[serde(default)]
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) parameters: Vec<RawAnimatorParam>,
    #[serde(default)]
    pub(crate) layers: Vec<RawAnimatorLayer>,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct RawAnimatorParam {
    #[serde(default)]
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) hash: i64,
    #[serde(default, rename = "type")]
    pub(crate) param_type: String,
    #[serde(default, rename = "default")]
    pub(crate) default_value: serde_json::Value,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct RawAnimatorLayer {
    #[serde(default)]
    pub(crate) index: i64,
    #[serde(default)]
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) default_weight: f32,
    #[serde(default)]
    pub(crate) blending_mode: i64,
    #[serde(default)]
    pub(crate) default_state: Option<i64>,
    #[serde(default)]
    pub(crate) states: Vec<RawAnimatorState>,
    #[serde(default)]
    pub(crate) any_state_transitions: Vec<RawAnimatorTransition>,
    #[serde(default)]
    pub(crate) entry_transitions: Vec<RawAnimatorTransition>,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct RawAnimatorState {
    #[serde(default)]
    pub(crate) index: i64,
    #[serde(default)]
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) hash: i64,
    #[serde(default)]
    pub(crate) tag: String,
    #[serde(default = "default_speed")]
    pub(crate) speed: f32,
    #[serde(default)]
    pub(crate) speed_param: Option<String>,
    #[serde(default)]
    pub(crate) speed_param_hash: Option<i64>,
    #[serde(default, rename = "loop")]
    pub(crate) loop_clip: bool,
    #[serde(default)]
    pub(crate) clip: Option<super::types::RawClip>,
    #[serde(default)]
    pub(crate) transitions: Vec<RawAnimatorTransition>,
}

fn default_speed() -> f32 {
    1.0
}

#[allow(dead_code)]
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct RawAnimatorTransition {
    #[serde(default)]
    pub(crate) destination_state: Option<i64>,
    #[serde(default)]
    pub(crate) is_exit: bool,
    #[serde(default)]
    pub(crate) has_exit_time: bool,
    #[serde(default)]
    pub(crate) exit_time: f32,
    #[serde(default)]
    pub(crate) has_fixed_duration: bool,
    #[serde(default)]
    pub(crate) duration: f32,
    #[serde(default)]
    pub(crate) offset: f32,
    #[serde(default)]
    pub(crate) conditions: Vec<RawAnimatorCondition>,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct RawAnimatorCondition {
    #[serde(default)]
    pub(crate) mode: i64,
    #[serde(default)]
    pub(crate) param: String,
    #[serde(default)]
    pub(crate) param_hash: i64,
    #[serde(default)]
    pub(crate) threshold: f32,
}
