//! `ActionEventHostObject`: runs the actions of a block when something happens to it.

use super::{DoorChange, MAX_RUNS, Scene};
use crate::editor::User;
use crate::files::actions::{Action, ActionKind};
use crate::files::schematic::block;
use crate::files::values;
use crate::object::Content;
use crate::object::placed::PlacedKind;

/// The actions of an event, one per tick, each after its delay.
#[derive(Debug)]
pub(super) struct Run {
    node: usize,
    event: usize,
    next: usize,
    /// The delay of the next action has begun.
    waiting: bool,
    at: f64,
    user: Option<User>,
}

const NOT_SUPPORTED: &str = "is not supported";

impl Scene {
    pub(super) fn start_event(&mut self, node: usize, event: &str, user: Option<User>, now: f64) {
        for (index, listed) in self.nodes[node].events.iter().enumerate() {
            if listed.id == event && !listed.actions.is_empty() && self.runs.len() < MAX_RUNS {
                self.runs.push(Run {
                    node,
                    event: index,
                    next: 0,
                    waiting: false,
                    at: now,
                    user,
                });
            }
        }
    }

    pub(super) fn run_actions(&mut self, now: f64) {
        for mut run in std::mem::take(&mut self.runs) {
            if now >= run.at {
                let actions = &self.nodes[run.node].events[run.event].actions;
                let Some(action) = actions.get(run.next) else {
                    continue;
                };
                if action.delay > 0.0 && !run.waiting {
                    run.waiting = true;
                    run.at = now + f64::from(action.delay);
                } else {
                    let action = action.clone();
                    self.act(run.node, &action, run.user);
                    run.waiting = false;
                    run.next += 1;
                }
            }
            if run.next < self.nodes[run.node].events[run.event].actions.len() {
                self.runs.push(run);
            }
        }
    }

    fn act(&mut self, host: usize, action: &Action, user: Option<User>) {
        if action.kind == ActionKind::Command {
            if !action.value.trim().is_empty() {
                self.commands.push((action.value.trim().to_owned(), user));
            }
            return;
        }
        let target = match action.target {
            0 => Some(host),
            id => self.by_id.get(&id).copied(),
        };
        let Some(target) = target.filter(|target| !self.nodes[*target].gone) else {
            let id = action.target;
            if self.absent.contains(&id) {
                return;
            }
            self.messages
                .push(format!("an action needs block {id}, which is not there"));
            return;
        };
        let result = match action.kind {
            ActionKind::Animation => self.control_animator(target, action),
            ActionKind::SetProperty => self.set_property(target, action),
            ActionKind::Destroy => {
                self.destroy(target);
                Ok(())
            }
            ActionKind::Command => Ok(()),
            ActionKind::Unknown(kind) => Err(format!("type {kind} {NOT_SUPPORTED}")),
        };
        if let Err(problem) = result {
            let name = &self.nodes[target].name;
            self.messages.push(format!("action on {name}: {problem}"));
        }
    }

    fn destroy(&mut self, target: usize) {
        for index in self.family(target) {
            let node = &mut self.nodes[index];
            if !std::mem::replace(&mut node.gone, true) {
                self.removed.extend(node.part.take());
            }
        }
    }

    fn control_animator(&mut self, target: usize, action: &Action) -> Result<(), String> {
        if action.param.trim().is_empty() {
            return Ok(());
        }
        let animator = self.animator_of(target).ok_or("it has no animator")?;
        match action.param.as_str() {
            "Pause" => animator.speed = 0.0,
            "Resume" => animator.speed = 1.0,
            param => {
                // `Animation/State` or `Parameters/Name`.
                let mut path = param.split('/');
                let first = path.next().unwrap_or_default();
                let name = path.next();
                let known = match name {
                    Some(state) if first == "Animation" => animator.play(state),
                    _ => {
                        let value = match action.param_type {
                            1 | 3 => read(values::number, action)?,
                            4 => f32::from(u8::from(read(values::boolean, action)?)),
                            9 => 1.0,
                            other => return Err(format!("parameter type {other} {NOT_SUPPORTED}")),
                        };
                        animator.set(name.unwrap_or(first), value)
                    }
                };
                if !known {
                    return Err(format!("its animator has no {param}"));
                }
            }
        }
        Ok(())
    }

    /// `ExecuteSetComponentPropertyAction`.
    fn set_property(&mut self, target: usize, action: &Action) -> Result<(), String> {
        let param = action.param.as_str();
        if param.trim().is_empty() {
            return Ok(());
        }
        let unknown = || Err(format!("changing {param} {NOT_SUPPORTED}"));
        let choice = |names: &'static [(&'static str, i32)]| {
            read(|text| values::enum_value(text, names), action)
        };
        let number = || read(values::number, action);
        let flag = || read(values::boolean, action);
        let node = &mut self.nodes[target];
        if param == "MovementSmoothing" {
            node.smoothing = number()?.clamp(0.0, 255.0) as u8;
            self.changed.insert(target);
            return Ok(());
        }
        if action.block != node.block_type {
            return Err("it is not a block of the type the action is for".to_owned());
        }
        if node.block_type == block::TRIGGER {
            if param != "TargetType" {
                return unknown();
            }
            let kind = choice(values::TRIGGER_TARGETS)?;
            let mut triggers = self.triggers.iter_mut();
            if let Some(trigger) = triggers.find(|trigger| trigger.node == target) {
                trigger.target = kind;
            }
            return Ok(());
        }
        match &mut node.content {
            Some(Content::Door(door)) => {
                let change = match param {
                    "IsOpen" => DoorChange::Open(flag()?),
                    "IsLocked" => DoorChange::Locked(flag()?),
                    "RequiredPermissions" => {
                        DoorChange::Permissions(read(values::door_permissions, action)?)
                    }
                    "RequireAll" => DoorChange::RequireAll(flag()?),
                    _ => return unknown(),
                };
                match change {
                    DoorChange::Open(open) => door.open = open,
                    DoorChange::Locked(locked) => door.locked = locked,
                    DoorChange::Permissions(permissions) => door.permissions = permissions,
                    DoorChange::RequireAll(all) => door.require_all = all,
                }
                self.doors.extend(node.part.map(|part| (part, change)));
                return Ok(());
            }
            Some(Content::Toy(PlacedKind::Primitive { color, flags, .. })) => {
                let mut switch = |bit: u8| -> Result<(), String> {
                    *flags = if flag()? { *flags | bit } else { *flags & !bit };
                    Ok(())
                };
                match param {
                    "Collidable" => switch(1)?,
                    "Visible" => switch(2)?,
                    "Color" => *color = read(values::color, action)?,
                    _ => return unknown(),
                }
            }
            Some(Content::Toy(PlacedKind::Light {
                color,
                intensity,
                range,
                shadow_type,
                shadow_strength,
                light_type,
                spot_angle,
                inner_spot_angle,
                ..
            })) => match param {
                "Color" => *color = read(values::color, action)?,
                "Intensity" => *intensity = number()?,
                "Range" => *range = number()?,
                "ShadowStrength" => *shadow_strength = number()?,
                "SpotAngle" => *spot_angle = number()?,
                "InnerSpotAngle" => *inner_spot_angle = number()?,
                "LightShadows" => *shadow_type = choice(values::LIGHT_SHADOWS)?,
                "LightType" => *light_type = choice(values::LIGHT_TYPES)?,
                _ => return unknown(),
            },
            Some(Content::Toy(PlacedKind::Interactable {
                shape,
                duration,
                locked,
            })) => match param {
                "Shape" => *shape = choice(values::COLLIDER_SHAPES)?,
                "InteractionDuration" => *duration = number()?,
                "IsLocked" => *locked = flag()?,
                "Permissions" => node.access.permissions = read(values::door_permissions, action)?,
                "RequireAll" => node.access.require_all = flag()?,
                _ => return unknown(),
            },
            Some(Content::Toy(PlacedKind::Text {
                format,
                display_size,
            })) => match param {
                "Text" => format.clone_from(&action.value),
                "DisplaySize" => {
                    let [x, y, _] = read(values::vector, action)?;
                    *display_size = [x, y];
                }
                _ => return unknown(),
            },
            _ => return unknown(),
        }
        self.changed.insert(target);
        Ok(())
    }
}

fn read<T>(parse: impl Fn(&str) -> Option<T>, action: &Action) -> Result<T, String> {
    let Action { value, param, .. } = action;
    parse(value).ok_or_else(|| format!("\"{value}\" is not a value for {param}"))
}
