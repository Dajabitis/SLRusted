//! Shared firearm animation event sequences (`AnimationTriggerReloaderModule`) and extracted
//! `AnimatorController` state/transition graphs (`data/world/items.json` `firearm.animator`).

use std::collections::{HashMap, VecDeque};

use serde::Deserialize;

use super::attachments::{AttachmentTable, param, slot};
use super::types::{OwnerContext, RawCallTarget, RawEvent, RawFirearm, field};

/// What an animation event does on the server.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Op {
    RemoveMagazine,
    /// An authored ClutterDroppingModule event at this exact clip position.
    DropMagazineClutter(u8),
    InsertMagazine,
    InsertEmptyMagazine,
    LoadAmmo(i32),
    CycleAction,
    UnloadChambered,
    LockBolt,
    Stop,
    Equip,
    /// `DoubleActionModule.SetCocked` (PersistentListenerMode.Bool is 6).
    SetCocked(bool),
    /// DoubleActionModule.OnDecockingAnimComplete: fires the pending reload/spin trigger.
    EndDecock,
    /// `CylinderAmmoModule.RotateCylinder`.
    RotateCylinder(i32),
    /// `CylinderAmmoModule.UnloadAllChambers`.
    UnloadAllChambers,
    /// `RevolverClipReloaderModule.ServerWithholdAmmo`.
    WithholdAmmo,
    /// `RevolverClipReloaderModule.InsertAmmoFromClip`.
    InsertAmmoFromClip,
    /// `RevolverRouletteModule.ServerRandomize`.
    RandomizeCylinder,
    /// `RevolverRouletteModule.EndSpin`.
    EndSpin,
    /// `PumpActionModule.Pump`.
    Pump,
    /// `AudioModule.PlayQuiet`/`PlayNormal` fired from a clip event: the clip's asset path
    /// id and whether the quiet (5 m) or normal (12 m) range applies. `PlayClientside` is
    /// skipped — it never reaches the network.
    Audio {
        path_id: i64,
        quiet: bool,
    },
    /// `Scp127AnimEventVoiceTrigger.Play(Scp127VoiceLineCollection)` from a clip event.
    /// The collection is carried by the animation event; SCP-127 resolves it and sends the
    /// manager's `PlayLine` RPC when the event fires on the server.
    PlayVoice {
        path_id: i64,
    },
}

impl Op {
    pub(crate) fn parse(
        method: &str,
        int: i64,
        mode: i64,
        bool_arg: bool,
        object: Option<&serde_json::Value>,
        target: Option<&RawCallTarget>,
    ) -> Option<Op> {
        Some(match method {
            "ServerRemoveMagazine" => Op::RemoveMagazine,
            "ServerDropClutter" => {
                let module = target.filter(|t| t.script.ends_with(".ClutterDroppingModule"))?;
                Op::DropMagazineClutter(u8::try_from(module.index?).ok()?)
            }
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
            "SetCocked" => Op::SetCocked(bool_arg),
            "OnDecockingAnimComplete" => Op::EndDecock,
            "RotateCylinder" => Op::RotateCylinder(if mode == 3 { int as i32 } else { 1 }),
            "UnloadAllChambers" => Op::UnloadAllChambers,
            "ServerWithholdAmmo" => Op::WithholdAmmo,
            "InsertAmmoFromClip" => Op::InsertAmmoFromClip,
            "ServerRandomize" => Op::RandomizeCylinder,
            "EndSpin" => Op::EndSpin,
            "Pump" => Op::Pump,
            // Clip audio calls (`ProcessEvent` with `sync: true` broadcast to the players
            // near the owner; `PlayClientside` stays local).
            "PlayQuiet" | "PlayNormal" => {
                return object
                    .and_then(|object| object["path_id"].as_i64())
                    .map(|path_id| Op::Audio {
                        path_id,
                        quiet: method == "PlayQuiet",
                    });
            }
            "Play" => {
                let voice = object
                    .is_some_and(|object| object["kind"].as_str() == Some("voice_collection"))
                    && target.is_some_and(|target| {
                        target.script.ends_with(".Scp127AnimEventVoiceTrigger")
                    });
                return voice
                    .then(|| object.and_then(|object| object["path_id"].as_i64()))
                    .flatten()
                    .map(|path_id| Op::PlayVoice { path_id });
            }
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
    pub(crate) loop_clip: bool,
}

impl Sequence {
    pub(crate) fn has(&self, op: fn(&Op) -> bool) -> bool {
        self.events.iter().any(|(_, o)| op(o))
    }

    pub(crate) fn sorted_from_events(events: &[RawEvent]) -> Vec<Self> {
        let mut sorted: Vec<Sequence> = Self::by_state(events)
            .into_values()
            .filter(|s| !s.events.is_empty())
            .collect();
        sorted.sort_by(|a, b| a.length.total_cmp(&b.length));
        sorted
    }

    /// The server event sequence of every animation state, keyed by its name hash.
    pub(crate) fn by_state(events: &[RawEvent]) -> HashMap<i64, Sequence> {
        Self::states_with_magazine_clutter(events, &[])
    }

    fn states_with_magazine_clutter(
        events: &[RawEvent],
        magazine_clutter: &[(u8, bool)],
    ) -> HashMap<i64, Sequence> {
        let mut states: HashMap<i64, Sequence> = HashMap::new();
        for e in events {
            let Some(clip) = &e.clip else {
                continue;
            };
            let seq = states.entry(e.state).or_default();
            seq.length = clip.length;
            let time = e.frame / clip.sample_rate.max(1.0);
            for c in &e.calls {
                if let Some(op) = Op::parse(
                    &c.method,
                    c.int,
                    c.mode,
                    c.bool,
                    c.object.as_ref(),
                    c.target.as_ref(),
                ) {
                    if let Op::DropMagazineClutter(id) = op
                        && !magazine_clutter.iter().any(|&(module, _)| module == id)
                    {
                        continue;
                    }
                    seq.events.push((time, op));
                }
            }
        }
        for seq in states.values_mut() {
            seq.events.sort_by(|a, b| a.0.total_cmp(&b.0));
        }
        states
    }
}

/// Selects the animation state an AnyState transition leads to when `trigger` fires, given the
/// current animator parameter values, and returns that state's server event sequence. This is
/// how the revolver/shotgun reload, unload, cock and spin branches are chosen on the server.
pub(crate) fn triggered_sequence(
    raw: &RawFirearm,
    trigger: &str,
    param: &impl Fn(&str) -> Option<f32>,
) -> Option<Sequence> {
    let by_hash = Sequence::by_state(&raw.events);
    let (_, _, state) = triggered_state(raw, trigger, param, &by_hash)?;
    let mut seq = by_hash.get(&state.hash)?.clone();
    seq.loop_clip = state.loop_clip;
    Some(seq)
}

/// Small compiled AnyState selector for reloads whose authored events differ by stock,
/// role, or the synchronized random byte. Keep order as in the exported controller.
#[derive(Clone, Debug)]
pub(crate) struct TriggeredSequences(Vec<(Vec<RawAnimatorCondition>, Sequence)>);

impl TriggeredSequences {
    pub(crate) fn parse(raw: &RawFirearm, trigger: &str, clutter: &[(u8, bool)]) -> Self {
        let by_hash = Sequence::states_with_magazine_clutter(&raw.events, clutter);
        let mut branches = Vec::new();
        if let Some(animator) = &raw.animator {
            for layer in &animator.layers {
                for tr in &layer.any_state_transitions {
                    if !tr
                        .conditions
                        .iter()
                        .any(|c| c.param == trigger && c.mode == RawAnimatorCondition::IF)
                    {
                        continue;
                    }
                    let Some(state) = layer
                        .states
                        .iter()
                        .find(|state| Some(state.index) == tr.destination_state)
                    else {
                        continue;
                    };
                    let Some(mut seq) = by_hash.get(&state.hash).cloned() else {
                        continue;
                    };
                    seq.loop_clip = state.loop_clip;
                    let conditions = tr
                        .conditions
                        .iter()
                        .filter(|condition| condition.param != trigger)
                        .cloned()
                        .collect();
                    branches.push((conditions, seq));
                }
            }
        }
        Self(branches)
    }

    pub(crate) fn select(&self, param: impl Fn(&str) -> Option<f32>) -> Option<&Sequence> {
        self.0.iter().find_map(|(conditions, sequence)| {
            conditions
                .iter()
                .all(|condition| param(&condition.param).is_some_and(|v| condition.matches(v)))
                .then_some(sequence)
        })
    }
}

fn triggered_state<'a>(
    raw: &'a RawFirearm,
    trigger: &str,
    param: &impl Fn(&str) -> Option<f32>,
    by_hash: &HashMap<i64, Sequence>,
) -> Option<(
    &'a RawAnimatorLayer,
    &'a RawAnimatorTransition,
    &'a RawAnimatorState,
)> {
    let animator = raw.animator.as_ref()?;
    for layer in &animator.layers {
        for tr in &layer.any_state_transitions {
            let fires = tr
                .conditions
                .iter()
                .any(|c| c.param == trigger && c.mode == RawAnimatorCondition::IF);
            if !fires {
                continue;
            }
            let matches = tr.conditions.iter().all(|c| {
                if c.param == trigger {
                    return true;
                }
                param(&c.param).is_some_and(|v| c.matches(v))
            });
            if !matches {
                continue;
            }
            let Some(dest) = tr.destination_state else {
                continue;
            };
            let Some(state) = layer.states.iter().find(|s| s.index == dest) else {
                continue;
            };
            if by_hash.contains_key(&state.hash) {
                return Some((layer, tr, state));
            }
        }
    }
    None
}

/// Select a direct magazine-dependent reload branch only when its state has a simple terminal
/// transition. More complex transitions continue to use the existing animation handling.
pub(crate) fn terminal_magazine_reload_sequence(
    raw: &RawFirearm,
    param: &impl Fn(&str) -> Option<f32>,
) -> Option<Sequence> {
    let by_hash = Sequence::by_state(&raw.events);
    let (layer, entry, state) = triggered_state(raw, "Reload", param, &by_hash)?;
    let layer_enabled = u32::try_from(layer.index)
        .ok()
        .and_then(|index| 1i64.checked_shl(index))
        .is_some_and(|mask| raw.affected_layers & mask != 0);
    if !layer_enabled
        || !entry.conditions.iter().any(|c| c.param == "AmmunitionId")
        || state.tag != "Reload"
        || state.loop_clip
        || state.speed != 1.0
        || state.speed_param.as_deref() != Some("ReloadSpeedMultiplier")
    {
        return None;
    }
    let [exit] = state.transitions.as_slice() else {
        return None;
    };
    let next = layer
        .states
        .iter()
        .find(|s| Some(s.index) == exit.destination_state)?;
    if !exit.has_exit_time
        || exit.is_exit
        || exit.exit_time < 1.0
        || exit.duration != 0.0
        || !exit.conditions.is_empty()
        || next.tag == "Reload"
    {
        return None;
    }
    by_hash.get(&state.hash).cloned()
}

/// PB1's opted-in magazine clutter relies on the *selected* controller state, not the
/// shortest reload clip with similar ammo operations. Admit only direct Reload entries and
/// a single authored immediate ammunition-slot redirect; this is not an Animator emulator.
pub(crate) fn authored_magazine_clutter_reload(
    raw: &RawFirearm,
    magazine_clutter: &[(u8, bool)],
    param: &impl Fn(&str) -> Option<f32>,
    reload_rate: f32,
) -> Option<(Sequence, RateParameter)> {
    if magazine_clutter.is_empty() {
        return None;
    }
    let animator = raw.animator.as_ref()?;
    let states = Sequence::states_with_magazine_clutter(&raw.events, magazine_clutter);
    let mut entry_state = None;
    for layer in &animator.layers {
        let enabled = u32::try_from(layer.index)
            .ok()
            .and_then(|index| 1i64.checked_shl(index))
            .is_some_and(|mask| raw.affected_layers & mask != 0);
        if !enabled {
            continue;
        }
        for entry in &layer.any_state_transitions {
            if !entry
                .conditions
                .iter()
                .any(|c| c.param == "Reload" && c.mode == RawAnimatorCondition::IF)
            {
                continue;
            }
            let mut unresolved = false;
            let matches = entry.conditions.iter().all(|c| {
                let value = if c.param == "Reload" {
                    Some(1.0)
                } else {
                    param(&c.param)
                };
                match value {
                    Some(value) => c.matches(value),
                    None => {
                        unresolved = true;
                        true
                    }
                }
            });
            if !matches {
                continue;
            }
            if unresolved || entry.is_exit || entry.has_exit_time || entry.offset != 0.0 {
                return None;
            }
            let target = entry.destination_state?;
            let state = layer.states.iter().find(|state| state.index == target)?;
            if entry_state.replace((layer, state)).is_some() {
                return None; // two different enabled layers would run gameplay events
            }
            break;
        }
    }
    let (layer, mut active) = entry_state?;
    let mut redirect = None;
    for transition in active.transitions.iter().filter(|tr| !tr.has_exit_time) {
        let [condition] = transition.conditions.as_slice() else {
            return None;
        };
        if transition.is_exit
            || transition.offset != 0.0
            || !transition.has_fixed_duration
            || transition.duration < 0.0
            || !transition.duration.is_finite()
            || condition.param != "AmmunitionId"
        {
            return None;
        }
        if condition.matches(param("AmmunitionId")?) && redirect.replace(transition).is_some() {
            return None;
        }
    }
    if let Some(transition) = redirect {
        let target = transition.destination_state?;
        let next = layer.states.iter().find(|state| state.index == target)?;
        // Both animations use the same local clock here. Refuse an overlap with outgoing
        // server events; do not guess at order across a real blended server event.
        let overlap = transition.duration * reload_rate;
        if active.speed != 1.0
            || active.speed_param.as_deref() != Some("ReloadSpeedMultiplier")
            || next.speed_param != active.speed_param
            || states
                .get(&active.hash)?
                .events
                .iter()
                .any(|(at, _)| *at <= overlap)
            || next.transitions.iter().any(|tr| !tr.has_exit_time)
        {
            return None;
        }
        active = next;
    }
    if active.loop_clip || active.speed != 1.0 {
        return None;
    }
    let rate = match active.speed_param.as_deref() {
        Some("ReloadSpeedMultiplier") => RateParameter::Reload,
        None => RateParameter::Constant,
        _ => return None,
    };
    let sequence = states.get(&active.hash)?;
    let mut earliest_exit = f32::INFINITY;
    for tr in active.transitions.iter().filter(|tr| tr.has_exit_time) {
        let time = tr.exit_time * sequence.length;
        if !time.is_finite() || time <= 0.0 || tr.is_exit || tr.destination_state.is_none() {
            return None;
        }
        earliest_exit = earliest_exit.min(time);
    }
    if !earliest_exit.is_finite() {
        return None;
    }
    let before_exit = |op: fn(&Op) -> bool| {
        sequence
            .events
            .iter()
            .any(|(at, event)| *at < earliest_exit && op(event))
    };
    if !before_exit(|op| matches!(op, Op::DropMagazineClutter(_)))
        || !before_exit(|op| matches!(op, Op::RemoveMagazine))
        || !before_exit(|op| matches!(op, Op::InsertMagazine | Op::LoadAmmo(_)))
        || sequence
            .events
            .iter()
            .filter(|(_, op)| matches!(op, Op::DropMagazineClutter(_)))
            .count()
            != 1
    {
        return None;
    }
    Some((sequence.clone(), rate))
}

/// The named state's server event sequence on the first layer that has it (used for the
/// revolver's cock/decock clips, which are selected by attachment rather than a trigger).
pub(crate) fn named_sequence(raw: &RawFirearm, name_prefix: &str) -> Option<Sequence> {
    let animator = raw.animator.as_ref()?;
    let by_hash = Sequence::by_state(&raw.events);
    for layer in &animator.layers {
        for state in &layer.states {
            if state.name.starts_with(name_prefix)
                && let Some(seq) = by_hash.get(&state.hash)
            {
                let mut seq = seq.clone();
                seq.loop_clip = state.loop_clip;
                return Some(seq);
            }
        }
    }
    None
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum JobKind {
    Reload,
    Unload,
    /// Chambering after a magazine was loaded into an unloaded weapon.
    Chamber,
    /// The first draw, which cocks the weapon.
    Pickup,
    /// `RevolverRouletteModule`: the spin animation.
    Spin,
    /// `DoubleActionModule.TriggerCocking`: the hammer cock animation.
    Cock,
    /// `DoubleActionModule.TriggerDecocking`: the hammer decock animation.
    Decock,
}

#[derive(Clone, Debug)]
pub(crate) struct Job {
    pub(crate) kind: JobKind,
    pub(crate) started: f64,
    pub(crate) speed: f32,
    pub(crate) rate_parameter: RateParameter,
    pub(crate) sequence: Sequence,
    pub(crate) next: usize,
    pub(crate) chamber_after: bool,
}

impl Job {
    pub(crate) fn elapsed(&self, now: f64) -> f32 {
        (now - self.started).max(0.0) as f32 * self.speed
    }

    pub(crate) fn change_speed(&mut self, now: f64, speed: f32) {
        if self.speed != speed {
            let elapsed = self.elapsed(now);
            self.started = now - f64::from(elapsed) / f64::from(speed);
            self.speed = speed;
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct AnimationRates {
    pub draw: f32,
    pub reload: f32,
}

impl AnimationRates {
    pub(crate) fn for_owner(table: &AttachmentTable, code: u32, owner: &OwnerContext) -> Self {
        Self {
            draw: table.value_for_owner(code, param::DRAW_SPEED_MULTIPLIER, owner),
            reload: table.value_for_owner(code, param::RELOAD_SPEED_MULTIPLIER, owner),
        }
    }

    pub(crate) fn rate(self, parameter: RateParameter) -> f32 {
        match parameter {
            RateParameter::Constant => 1.0,
            RateParameter::Draw => self.draw,
            RateParameter::Reload => self.reload,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum RateParameter {
    Constant,
    Draw,
    Reload,
}

#[derive(Clone, Copy, Debug)]
struct DrawSpan {
    seconds: f64,
    parameter: RateParameter,
}

/// Values exposed by the equipped item's `AnimatorStateSetterModule` during draw.
pub(crate) struct DrawInputs<'a> {
    pub table: &'a AttachmentTable,
    pub code: u32,
    pub chambered: i32,
    pub magazine: i32,
    pub cocked: bool,
}

impl DrawInputs<'_> {
    pub(crate) fn parameter(&self, name: &str) -> Option<f32> {
        let slot = match name {
            "ChamberedAmmo" => return Some(self.chambered as f32),
            "MagazineAmmo" => return Some(self.magazine as f32),
            "IsCocked" => return Some(f32::from(u8::from(self.cocked))),
            "AmmunitionId" => slot::AMMUNITION,
            "StockId" => slot::STOCK,
            "StabilityId" => slot::STABILITY,
            _ => return None,
        };
        // `AnimatorStateSetterModule.ExposeAttachments`: the index among all attachments in the slot.
        let mut selected = None;
        for (index, (bit, _)) in self
            .table
            .attachments
            .iter()
            .enumerate()
            .take(32)
            .filter(|(_, attachment)| attachment.slot == slot)
            .enumerate()
        {
            selected = Some(index as f32);
            if self.code & (1 << bit) != 0 {
                break;
            }
        }
        selected
    }
}

#[derive(Clone, Debug)]
pub(crate) struct DrawPlayback {
    spans: VecDeque<DrawSpan>,
    last_update: f64,
    rates: AnimationRates,
}

impl DrawPlayback {
    pub(crate) fn equip_rate_parameter(&self) -> Option<RateParameter> {
        self.spans.back().map(|span| span.parameter)
    }

    pub(crate) fn advance(&mut self, now: f64, rates: AnimationRates) -> bool {
        let mut available = (now - self.last_update).max(0.0);
        while let Some(span) = self.spans.front_mut() {
            let rate = f64::from(self.rates.rate(span.parameter));
            let consumed = available * rate.max(0.0);
            if consumed < span.seconds {
                span.seconds -= consumed;
                break;
            }
            let spent = if rate > 0.0 { span.seconds / rate } else { 0.0 };
            available -= spent;
            self.spans.pop_front();
        }
        self.last_update = now;
        self.rates = rates;
        self.spans.is_empty()
    }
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

impl RawAnimatorCondition {
    // UnityEditor.Animations.AnimatorConditionMode, as stored in the controller.
    const IF: i64 = 1;
    const IF_NOT: i64 = 2;
    const GREATER: i64 = 3;
    const LESS: i64 = 4;
    const EQUALS: i64 = 6;
    const NOT_EQUAL: i64 = 7;

    pub(crate) fn matches(&self, value: f32) -> bool {
        match self.mode {
            Self::IF => value != 0.0,
            Self::IF_NOT => value == 0.0,
            Self::GREATER => value > self.threshold,
            Self::LESS => value < self.threshold,
            Self::EQUALS => value == self.threshold,
            Self::NOT_EQUAL => value != self.threshold,
            _ => false,
        }
    }
}

/// The startup path to `EventBasedEquipperModule.Equip` in the server animation layers.
/// `EventManagerModule` checks events in both the current and blending-in state.
#[derive(Clone, Debug)]
pub(crate) struct DrawAnimation {
    controller: RawAnimator,
    equip_times: HashMap<i64, f32>,
    randomized: bool,
}

impl DrawAnimation {
    pub(crate) fn parse(raw: &RawFirearm) -> Option<Self> {
        let mut controller = raw.animator.clone()?;
        let mut equip_times = HashMap::new();
        for event in &raw.events {
            if event.length_frames > 0.0
                && event.frame > 0.0
                && event.calls.iter().any(|call| call.method == "Equip")
            {
                let time = event.frame / event.length_frames;
                equip_times
                    .entry(event.state)
                    .and_modify(|earliest: &mut f32| *earliest = earliest.min(time))
                    .or_insert(time);
            }
        }
        controller.layers.retain(|layer| {
            u32::try_from(layer.index)
                .ok()
                .and_then(|index| 1i64.checked_shl(index))
                .is_some_and(|mask| raw.affected_layers & mask != 0)
                && layer
                    .states
                    .iter()
                    .any(|state| equip_times.contains_key(&state.hash))
        });
        let randomized = raw
            .subcomponent_index(".EventBasedEquipperModule")
            .is_some_and(|index| {
                field(&raw.subcomponents[index].fields, "RandomizeOnEquip").as_i64() == Some(1)
            });
        (!controller.layers.is_empty()).then_some(Self {
            controller,
            equip_times,
            randomized,
        })
    }

    #[cfg(test)]
    pub(crate) fn ready_after(
        &self,
        serial: u16,
        parameter: impl Fn(&str) -> Option<f32>,
    ) -> Option<f32> {
        let rates = AnimationRates {
            draw: parameter("DrawSpeedMultiplier").unwrap_or(1.0),
            reload: parameter("ReloadSpeedMultiplier").unwrap_or(1.0),
        };
        let plan = self.prepare(serial, parameter, 0.0, rates)?;
        Some(
            plan.spans
                .iter()
                .map(|span| span.seconds as f32 / rates.rate(span.parameter))
                .sum(),
        )
    }

    /// Select the startup branch from the draw inputs. Keep each clip's time unscaled so
    /// changes to the exposed draw and reload speed parameters preserve animation progress.
    pub(crate) fn prepare(
        &self,
        serial: u16,
        parameter: impl Fn(&str) -> Option<f32>,
        now: f64,
        rates: AnimationRates,
    ) -> Option<DrawPlayback> {
        // `EventBasedEquipperModule.Randomize` falls back to the serial on the dedicated server.
        let random = self
            .randomized
            .then(|| sl_mapgen::DotNetRandom::new(i32::from(serial)).next_double() as f32);
        let value = |name: &str| {
            let exposed = match name {
                "DrawSpeedMultiplier" => Some(rates.draw),
                "ReloadSpeedMultiplier" => Some(rates.reload),
                "Random" => random,
                _ => parameter(name),
            };
            exposed.or_else(|| {
                let param = self
                    .controller
                    .parameters
                    .iter()
                    .find(|param| param.name == name)?;
                param.default_value.as_f64().map(|v| v as f32).or_else(|| {
                    param
                        .default_value
                        .as_bool()
                        .map(|v| f32::from(u8::from(v)))
                })
            })
        };
        self.controller
            .layers
            .iter()
            .filter_map(|layer| self.layer_ready_after(layer, &value))
            .min_by(|left, right| left.0.total_cmp(&right.0))
            .map(|(_, spans)| DrawPlayback {
                spans: spans.into(),
                last_update: now,
                rates,
            })
    }

    fn layer_ready_after(
        &self,
        layer: &RawAnimatorLayer,
        parameter: &impl Fn(&str) -> Option<f32>,
    ) -> Option<(f32, Vec<DrawSpan>)> {
        let passes = |transition: &RawAnimatorTransition| {
            transition.conditions.iter().all(|condition| {
                parameter(&condition.param).is_some_and(|value| condition.matches(value))
            })
        };
        let mut index = layer
            .entry_transitions
            .iter()
            .find(|transition| passes(transition))
            .and_then(|transition| transition.destination_state)
            .or(layer.default_state)?;
        let mut elapsed = 0.0;
        let mut offset = 0.0;
        let mut path = Vec::new();
        let mut earliest: Option<(f32, Vec<DrawSpan>)> = None;
        for _ in &layer.states {
            let state = layer.states.iter().find(|state| state.index == index)?;
            let speed = state.speed
                * state
                    .speed_param
                    .as_deref()
                    .and_then(parameter)
                    .unwrap_or(1.0);
            let state_length = state.clip.as_ref().map_or(0.0, |clip| clip.length);
            if !speed.is_finite() || speed <= 0.0 {
                return earliest;
            }
            let length = state_length / speed;
            let distance = |normalized: f32| (normalized - offset).max(0.0) * length;
            let rate_parameter = match state.speed_param.as_deref() {
                Some("DrawSpeedMultiplier") => RateParameter::Draw,
                Some("ReloadSpeedMultiplier") => RateParameter::Reload,
                _ => RateParameter::Constant,
            };
            let span = |normalized: f32| {
                let length = match rate_parameter {
                    RateParameter::Constant => length,
                    _ => state_length / state.speed,
                };
                DrawSpan {
                    seconds: f64::from((normalized - offset).max(0.0) * length),
                    parameter: rate_parameter,
                }
            };
            let exit = |transition: &RawAnimatorTransition| {
                if transition.has_exit_time {
                    distance(transition.exit_time)
                } else {
                    0.0
                }
            };
            let next = state
                .transitions
                .iter()
                .filter(|transition| passes(transition))
                .min_by(|left, right| exit(left).total_cmp(&exit(right)));
            let event = self.equip_times.get(&state.hash).copied();
            let candidate = |event| {
                let mut spans = path.clone();
                spans.push(span(event));
                (elapsed + distance(event), spans)
            };
            let Some(transition) = next else {
                return earliest
                    .into_iter()
                    .chain(event.map(candidate))
                    .min_by(|left, right| left.0.total_cmp(&right.0));
            };
            let blend = if transition.has_fixed_duration {
                transition.duration
            } else {
                transition.duration * length
            };
            let leave = exit(transition);
            if let Some(event) = event.filter(|&event| distance(event) <= leave + blend) {
                let value = candidate(event);
                if earliest.as_ref().is_none_or(|old| value.0 < old.0) {
                    earliest = Some(value);
                }
            }
            if transition.has_exit_time {
                path.push(span(transition.exit_time));
            }
            elapsed += leave;
            if earliest.as_ref().is_some_and(|(time, _)| *time <= elapsed) {
                return earliest;
            }
            let Some(destination) = transition.destination_state.filter(|_| !transition.is_exit)
            else {
                return earliest;
            };
            index = destination;
            offset = transition.offset;
        }
        earliest
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn changing_draw_speed_keeps_the_elapsed_clip_and_fixed_prefix() {
        let original = AnimationRates {
            draw: 1.0,
            reload: 1.0,
        };
        let slower = AnimationRates {
            draw: 0.5,
            ..original
        };
        let mut playback = DrawPlayback {
            spans: [
                DrawSpan {
                    seconds: 0.25,
                    parameter: RateParameter::Constant,
                },
                DrawSpan {
                    seconds: 1.0,
                    parameter: RateParameter::Draw,
                },
            ]
            .into(),
            last_update: 0.0,
            rates: original,
        };
        assert!(!playback.advance(0.5, slower));
        assert!(!playback.advance(1.99, slower));
        assert!(playback.advance(2.0, slower));
    }

    #[test]
    fn changing_reload_speed_resumes_from_the_same_animation_time() {
        let mut job = Job {
            kind: JobKind::Reload,
            started: 0.0,
            speed: 1.0,
            rate_parameter: RateParameter::Reload,
            sequence: Sequence::default(),
            next: 0,
            chamber_after: false,
        };
        job.change_speed(0.5, 0.5);
        assert_eq!(job.elapsed(0.5), 0.5);
        assert_eq!(job.elapsed(1.5), 1.0);
    }

    #[test]
    fn draw_readiness_uses_the_selected_clip_speed_and_transition_offset() {
        let clip = json!({"length": 2.0, "sample_rate": 30.0});
        let raw = serde_json::from_value(json!({
            "affected_layers": 1,
            "events": [
                {"state": 100, "frame": 45.0, "length_frames": 60.0, "clip": clip,
                 "calls": [{"method": "Equip"}]},
                {"state": 200, "frame": 30.0, "length_frames": 60.0, "clip": clip,
                 "calls": [{"method": "Equip"}]}
            ],
            "animator": {"layers": [{
                "default_state": 0,
                "states": [
                    {"index": 0, "hash": 100, "clip": clip, "speed_param": "DrawSpeedMultiplier",
                     "transitions": [{"destination_state": 1, "has_exit_time": true,
                        "exit_time": 0.25, "offset": 0.25,
                        "conditions": [{"mode": RawAnimatorCondition::EQUALS,
                            "param": "ChamberedAmmo", "threshold": 0.0}]}]},
                    {"index": 1, "hash": 200, "clip": clip, "speed": 0.5,
                     "speed_param": "ReloadSpeedMultiplier"}
                ]
            }]}
        }))
        .unwrap();
        let draw = DrawAnimation::parse(&raw).unwrap();
        let delay = |chambered| {
            draw.ready_after(1, |parameter| match parameter {
                "ChamberedAmmo" => Some(chambered),
                "DrawSpeedMultiplier" => Some(2.0),
                "ReloadSpeedMultiplier" => Some(1.0),
                _ => None,
            })
        };
        assert_eq!(delay(1.0), Some(0.75));
        assert_eq!(delay(0.0), Some(1.25));
    }
}
