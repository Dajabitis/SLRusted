//! `SchematicAnimator`: plays an exported Animator Controller. States, parameters and
//! transitions work like Unity's, but a transition switches at once instead of blending.

use std::collections::HashMap;
use std::sync::Arc;

use super::{Node, Scene};
use crate::files::animator::{Clip, Condition, Controller, Curve, State, Transition};
use crate::math::{euler, euler_angles, normalize_quaternion};
use crate::object::Content;
use crate::object::placed::PlacedKind;

/// `AnimatorControllerParameterType.Trigger`.
const TRIGGER: i32 = 9;

/// What a curve changes; the number is a component.
#[derive(Clone, Copy, Debug)]
enum Channel {
    Position(usize),
    Scale(usize),
    /// Degrees.
    Euler(usize),
    Quaternion(usize),
    Active,
    Color(usize),
    Intensity,
    Range,
}

#[derive(Debug)]
struct Bound {
    node: usize,
    /// Curves of the clip by number.
    curves: Vec<(usize, Channel)>,
}

#[derive(Debug)]
pub(super) struct Animator {
    node: usize,
    controller: Arc<Controller>,
    /// Number of the current state.
    state: usize,
    /// Seconds in it.
    time: f32,
    /// The clip has ended and holds its last pose.
    settled: bool,
    pub speed: f32,
    /// Type and value; a boolean or trigger is 0 or 1.
    parameters: HashMap<String, (i32, f32)>,
    /// What each clip changes.
    clips: Vec<Vec<Bound>>,
}

impl Animator {
    pub fn new(node: usize, controller: Arc<Controller>) -> Self {
        let parameters = controller.parameters.iter().map(|p| {
            let value = match p.kind {
                1 => p.default_float,
                3 => p.default_int as f32,
                4 => f32::from(u8::from(p.default_bool)),
                _ => 0.0,
            };
            (p.name.clone(), (p.kind, value))
        });
        let mut animator = Self {
            node,
            parameters: parameters.collect(),
            controller: controller.clone(),
            state: 0,
            time: 0.0,
            settled: false,
            speed: 1.0,
            clips: Vec::new(),
        };
        animator.state = animator.default_state();
        animator
    }

    pub fn node(&self) -> usize {
        self.node
    }

    fn state_named(&self, name: &str) -> Option<usize> {
        self.controller.states.iter().position(|s| s.name == name)
    }

    fn default_state(&self) -> usize {
        let name = self.controller.default_state.as_deref();
        name.and_then(|name| self.state_named(name)).unwrap_or(0)
    }

    fn enter(&mut self, state: usize) {
        self.state = state;
        self.time = 0.0;
        self.settled = false;
    }

    /// `Animator.Play`.
    pub fn play(&mut self, name: &str) -> bool {
        let state = self.state_named(name);
        if let Some(state) = state {
            self.enter(state);
        }
        state.is_some()
    }

    pub fn set(&mut self, parameter: &str, value: f32) -> bool {
        let known = self.parameters.get_mut(parameter);
        known.map(|(_, old)| *old = value).is_some()
    }

    fn clip_of(&self, state: &State) -> Option<usize> {
        let name = state.clip.as_ref()?;
        self.controller.clips.iter().position(|c| c.name == *name)
    }

    fn is_met(&self, condition: &Condition) -> bool {
        let value = self.parameters.get(&condition.parameter);
        let value = value.map_or(0.0, |(_, value)| *value);
        let threshold = condition.threshold;
        // `Mathf.Approximately`.
        let near = (1e-6 * value.abs().max(threshold.abs())).max(f32::EPSILON * 8.0);
        match condition.mode {
            1 => value != 0.0,
            2 => value == 0.0,
            3 => value > threshold,
            4 => value < threshold,
            6 => (value - threshold).abs() < near,
            7 => (value - threshold).abs() >= near,
            _ => false,
        }
    }

    /// The state a transition leads to if it is due.
    fn destination(&self, transition: &Transition, plays: f32) -> Option<usize> {
        let due = if transition.has_exit_time {
            plays >= transition.exit_time
        } else {
            !transition.conditions.is_empty()
        };
        if !due || !transition.conditions.iter().all(|c| self.is_met(c)) {
            return None;
        }
        match &transition.destination {
            Some(name) => self.state_named(name),
            None => Some(self.default_state()),
        }
    }

    fn transition(&mut self) {
        let controller = self.controller.clone();
        let Some(state) = controller.states.get(self.state) else {
            return;
        };
        let length = self
            .clip_of(state)
            .map(|clip| controller.clips[clip].length);
        let plays = self.time / length.filter(|length| *length > 0.0).unwrap_or(1.0);
        let any = controller.any_state_transitions.iter().filter(|t| {
            t.can_transition_to_self || t.destination.as_deref() != Some(state.name.as_str())
        });
        for transition in any.chain(&state.transitions) {
            let Some(destination) = self.destination(transition, plays) else {
                continue;
            };
            for condition in &transition.conditions {
                if let Some((TRIGGER, value)) = self.parameters.get_mut(&condition.parameter) {
                    *value = 0.0;
                }
            }
            self.enter(destination);
            return;
        }
    }
}

fn channel(curve: &Curve) -> Option<Channel> {
    let (group, axis) = curve
        .property
        .rsplit_once('.')
        .unwrap_or((&curve.property, ""));
    let component = |count: usize| {
        let at = ["x", "y", "z", "w"].iter().position(|name| *name == axis);
        at.or_else(|| ["r", "g", "b", "a"].iter().position(|name| *name == axis))
            .filter(|at| *at < count)
    };
    Some(match (curve.target.as_str(), group) {
        ("Transform", "m_LocalPosition") => Channel::Position(component(3)?),
        ("Transform", "m_LocalScale") => Channel::Scale(component(3)?),
        ("Transform", "localEulerAnglesRaw") => Channel::Euler(component(3)?),
        ("Transform", "m_LocalRotation") => Channel::Quaternion(component(4)?),
        ("GameObject", "m_IsActive") => Channel::Active,
        ("Primitive" | "Light", "Color") => Channel::Color(component(4)?),
        ("Light", "Intensity") => Channel::Intensity,
        ("Light", "Range") => Channel::Range,
        _ => return None,
    })
}

impl Node {
    /// Returns whether anything is different.
    fn animate(&mut self, clip: &Clip, curves: &[(usize, Channel)], time: f32) -> bool {
        let pose = (self.position, self.rotation, self.scale, self.active);
        let before = self.content.clone();
        let mut angles = None;
        let mut turned = false;
        for &(curve, channel) in curves {
            let value = clip.curves[curve].at(time);
            if !value.is_finite() {
                continue;
            }
            match channel {
                Channel::Position(i) => self.position[i] = value,
                Channel::Scale(i) => self.scale[i] = value,
                Channel::Euler(i) => {
                    angles.get_or_insert_with(|| euler_angles(self.rotation))[i] = value;
                }
                Channel::Quaternion(i) => {
                    self.rotation[i] = value;
                    turned = true;
                }
                Channel::Active => self.active = value > 0.5,
                Channel::Color(i) => {
                    if let Some(Content::Toy(
                        PlacedKind::Primitive { color, .. } | PlacedKind::Light { color, .. },
                    )) = &mut self.content
                    {
                        color[i] = value;
                    }
                }
                Channel::Intensity | Channel::Range => {
                    if let Some(Content::Toy(PlacedKind::Light {
                        intensity, range, ..
                    })) = &mut self.content
                    {
                        match channel {
                            Channel::Range => *range = value,
                            _ => *intensity = value,
                        }
                    }
                }
            }
        }
        if turned {
            self.rotation = normalize_quaternion(self.rotation);
        } else if let Some([x, y, z]) = angles {
            self.rotation = euler(x, y, z);
        }
        pose != (self.position, self.rotation, self.scale, self.active) || before != self.content
    }
}

impl Scene {
    /// `Transform.Find`.
    fn find(&self, from: usize, path: &str) -> Option<usize> {
        let mut names = path.split('/').filter(|name| !name.is_empty());
        names.try_fold(from, |node, name| {
            let mut children = self.nodes[node].children.iter().copied();
            children.find(|child| self.nodes[*child].name == name)
        })
    }

    /// Finds what the clips of an animator change, and shows its first state.
    pub(super) fn bind(&mut self, animator: usize) {
        let controller = self.animators[animator].controller.clone();
        let from = self.animators[animator].node;
        let mut clips = Vec::new();
        for clip in &controller.clips {
            let mut bound: Vec<Bound> = Vec::new();
            for (index, curve) in clip.curves.iter().enumerate() {
                let Some(channel) = channel(curve).filter(|_| !curve.keys.is_empty()) else {
                    self.messages.push(format!(
                        "animation {} changes {}.{}, which is not supported",
                        clip.name, curve.target, curve.property
                    ));
                    continue;
                };
                let Some(node) = self.find(from, &curve.path) else {
                    self.messages.push(format!(
                        "animation {} changes {}, which is not in the schematic",
                        clip.name, curve.path
                    ));
                    continue;
                };
                match bound.iter_mut().find(|bound| bound.node == node) {
                    Some(bound) => bound.curves.push((index, channel)),
                    None => bound.push(Bound {
                        node,
                        curves: vec![(index, channel)],
                    }),
                }
            }
            clips.push(bound);
        }
        self.animators[animator].clips = clips;
        self.show(animator);
    }

    /// Sets what the current state's clip changes to its current time.
    fn show(&mut self, index: usize) {
        let animator = &mut self.animators[index];
        let controller = animator.controller.clone();
        let state = controller.states.get(animator.state);
        let Some((state, number)) = state.and_then(|s| Some((s, animator.clip_of(s)?))) else {
            return;
        };
        let clip = &controller.clips[number];
        let mut time = animator.time;
        if clip.looping && clip.length > 0.0 {
            time = time.rem_euclid(clip.length);
        } else if time >= clip.length || time <= 0.0 && animator.speed * state.speed < 0.0 {
            time = time.clamp(0.0, clip.length.max(0.0));
            animator.settled = animator.time != 0.0;
        }
        for bound in &self.animators[index].clips[number] {
            let node = &mut self.nodes[bound.node];
            if !node.gone && node.animate(clip, &bound.curves, time) {
                self.changed.insert(bound.node);
            }
        }
    }

    pub(super) fn animate(&mut self, index: usize, step: f32) {
        let animator = &mut self.animators[index];
        if self.nodes[animator.node].gone {
            return;
        }
        if !animator.settled {
            let states = &animator.controller.states;
            let speed = states.get(animator.state).map_or(1.0, |s| s.speed);
            animator.time += step * animator.speed * speed;
            self.show(index);
        }
        let before = (self.animators[index].state, self.animators[index].time);
        self.animators[index].transition();
        if before != (self.animators[index].state, self.animators[index].time) {
            self.show(index);
        }
    }

    /// `Animator` actions address a block by number.
    pub(super) fn animator_of(&mut self, node: usize) -> Option<&mut Animator> {
        self.animators.iter_mut().find(|a| a.node == node)
    }
}
