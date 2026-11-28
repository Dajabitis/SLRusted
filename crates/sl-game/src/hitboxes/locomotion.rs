//! Locomotion samples captured by SLOracle from Unity's humanoid Animator.

use std::collections::HashMap;

use serde::Deserialize;

use crate::geometry::{Vec3, dot};
use crate::motor::state;
use crate::roles::is_human;
use crate::spawnpoints::RoleSpawnpoints;

type Matrix = [f32; 12];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Mode {
    Standing,
    ForwardWalk,
    BackwardWalk,
    LeftWalk,
    RightWalk,
    ForwardSprint,
    StandingAirborne,
    StandingLanding(usize),
}

impl Mode {
    pub(crate) fn classify(
        movement: u8,
        velocity: Vec3,
        forward: Vec3,
        walk: f32,
        sprint: f32,
    ) -> Option<Self> {
        // Only use a captured movement when the current motion is near its sampled input.
        // These tolerances account for RelativePosition quantization and frame spacing.
        const DIRECTION_COSINE: f32 = 0.996;
        const SPEED_FRACTION: f32 = 0.06;
        let horizontal = [velocity[0], 0.0, velocity[2]];
        let speed = dot(horizontal, horizontal).sqrt();
        if movement == state::WALKING && speed < 0.02 {
            return Some(Self::Standing);
        }
        let expected = match movement {
            state::WALKING => walk,
            state::SPRINTING => sprint,
            _ => return None,
        };
        if expected <= 0.0 || (speed - expected).abs() > expected * SPEED_FRACTION {
            return None;
        }
        let forward_speed = dot(horizontal, forward);
        let aligned = speed * DIRECTION_COSINE;
        if movement == state::SPRINTING {
            return (forward_speed >= aligned).then_some(Self::ForwardSprint);
        }
        let right = [forward[2], 0.0, -forward[0]];
        let strafe_speed = dot(horizontal, right);
        [
            (forward_speed, Self::ForwardWalk),
            (-forward_speed, Self::BackwardWalk),
            (strafe_speed, Self::RightWalk),
            (-strafe_speed, Self::LeftWalk),
        ]
        .into_iter()
        .find_map(|(component, mode)| (component >= aligned).then_some(mode))
    }

    fn from_scenario(name: &str, airborne_frames: Option<usize>) -> Option<Self> {
        Some(match name {
            "standing" => Self::Standing,
            "forward_walk" => Self::ForwardWalk,
            "backward_walk" => Self::BackwardWalk,
            "left_walk" => Self::LeftWalk,
            "right_walk" => Self::RightWalk,
            "forward_sprint" => Self::ForwardSprint,
            "standing_airborne" => Self::StandingAirborne,
            "standing_landing" => Self::StandingLanding(airborne_frames?),
            _ => return None,
        })
    }
}

#[derive(Deserialize)]
struct Capture {
    sample_rate: u32,
    moving_warmup: f64,
    models: Vec<CaptureModel>,
}

#[derive(Deserialize)]
struct CaptureModel {
    role: i8,
    prefab: String,
    scenarios: Vec<CaptureScenario>,
}

#[derive(Deserialize)]
struct CaptureScenario {
    name: String,
    airborne_frames: Option<usize>,
    frames: Vec<CaptureFrame>,
}

#[derive(Deserialize)]
struct CaptureFrame {
    walk_cycle: Option<f64>,
    matrices: Vec<Matrix>,
}

#[derive(Clone)]
struct Cycle {
    duration: f64,
    frames: Vec<Vec<Matrix>>,
}

impl Cycle {
    fn from_capture(samples: Vec<CaptureFrame>, sample_rate: f64) -> Option<Self> {
        let start = samples.first()?.walk_cycle?;
        let end = samples.last()?.walk_cycle?;
        if end - start < 1.0 {
            return None;
        }
        let elapsed = (samples.len() - 1) as f64 / sample_rate;
        let duration = elapsed / (end - start);
        let frames = (duration * sample_rate).ceil() as usize + 1;
        Some(Self {
            duration,
            frames: samples
                .into_iter()
                .take(frames)
                .map(|frame| frame.matrices)
                .collect(),
        })
    }

    fn sample(&self, sample_rate: f64, elapsed: f64) -> Option<&[Matrix]> {
        let frame = (elapsed.rem_euclid(self.duration) * sample_rate).round() as usize;
        self.frames.get(frame).map(Vec::as_slice)
    }
}

#[derive(Clone)]
struct RolePoses {
    prefab: String,
    tracks: HashMap<Mode, Track>,
    hitboxes: usize,
}

#[derive(Clone)]
enum Track {
    Standing(Vec<Matrix>),
    Loop(Cycle),
    Transition(Vec<Vec<Matrix>>),
}

impl Track {
    fn from_capture(mode: Mode, frames: Vec<CaptureFrame>, sample_rate: f64) -> Option<Self> {
        if mode == Mode::Standing {
            let pose = &frames.first()?.matrices;
            return frames
                .iter()
                .all(|frame| &frame.matrices == pose)
                .then(|| Self::Standing(pose.clone()));
        }
        if matches!(mode, Mode::StandingAirborne | Mode::StandingLanding(_)) {
            return Some(Self::Transition(
                frames.into_iter().map(|frame| frame.matrices).collect(),
            ));
        }
        Cycle::from_capture(frames, sample_rate).map(Self::Loop)
    }

    fn sample(&self, sample_rate: f64, elapsed: f64) -> Option<&[Matrix]> {
        match self {
            Self::Standing(pose) => Some(pose),
            Self::Loop(cycle) => cycle.sample(sample_rate, elapsed),
            Self::Transition(frames) => {
                let frame = (elapsed * sample_rate).round() as usize;
                frames
                    .get(frame)
                    .or_else(|| frames.last())
                    .map(Vec::as_slice)
            }
        }
    }
}

/// Optional per-role data. Matrix indices agree with the native model's `Hardpoints` order.
#[derive(Clone, Default)]
pub struct LocomotionPoses {
    roles: HashMap<i8, RolePoses>,
    sample_rate: f64,
    warmup: f64,
}

impl LocomotionPoses {
    pub fn parse(bytes: &[u8]) -> Result<Self, serde_json::Error> {
        let Capture {
            sample_rate,
            moving_warmup,
            models,
        } = serde_json::from_slice(bytes)?;
        let rate = f64::from(sample_rate);
        let mut poses = Self {
            roles: HashMap::new(),
            sample_rate: rate,
            warmup: moving_warmup,
        };
        if sample_rate == 0 || moving_warmup <= 0.0 {
            return Ok(poses);
        }
        for model in models.into_iter().filter(|model| is_human(model.role)) {
            let hitboxes = model
                .scenarios
                .iter()
                .find_map(|scenario| scenario.frames.first())
                .map_or(0, |frame| frame.matrices.len());
            if hitboxes == 0 || hitboxes > usize::from(u8::MAX) + 1 {
                continue;
            }
            let mut profile = RolePoses {
                prefab: model.prefab,
                hitboxes,
                tracks: HashMap::new(),
            };
            for scenario in model.scenarios {
                if scenario.frames.is_empty()
                    || !scenario
                        .frames
                        .iter()
                        .all(|frame| frame.matrices.len() == hitboxes)
                {
                    continue;
                }
                if let Some(mode) = Mode::from_scenario(&scenario.name, scenario.airborne_frames)
                    && let Some(track) = Track::from_capture(mode, scenario.frames, rate)
                {
                    profile.tracks.insert(mode, track);
                }
            }
            if !profile.tracks.is_empty() {
                poses.roles.insert(model.role, profile);
            }
        }
        Ok(poses)
    }

    pub fn role_count(&self) -> usize {
        self.roles.len()
    }

    pub(crate) fn contains(&self, role: i8) -> bool {
        self.roles.contains_key(&role)
    }

    pub(crate) fn can_start_airborne(&self, role: i8, mode: Mode, elapsed: f64) -> bool {
        if !matches!(mode, Mode::Standing | Mode::StandingLanding(_)) {
            return false;
        }
        self.roles.get(&role).is_some_and(|profile| {
            matches!(
                (profile.tracks.get(&Mode::Standing), profile.tracks.get(&Mode::StandingAirborne)),
                (Some(Track::Standing(idle)), Some(Track::Transition(air))) if
                    air.first() == Some(idle)
                        && air.last() != Some(idle)
                        && self.sample(role, mode, elapsed) == Some(idle.as_slice())
            )
        })
    }

    pub(crate) fn landing_mode(&self, role: i8, flight_time: f64) -> Option<Mode> {
        let profile = self.roles.get(&role)?;
        let Track::Standing(idle) = profile.tracks.get(&Mode::Standing)? else {
            return None;
        };
        let Track::Transition(air) = profile.tracks.get(&Mode::StandingAirborne)? else {
            return None;
        };
        let frame = (flight_time * self.sample_rate).max(0.0);
        let current = air.get((frame.round() as usize).min(air.len().checked_sub(1)?))?;
        profile
            .tracks
            .iter()
            .filter_map(|(&mode, track)| {
                let (Mode::StandingLanding(start), Track::Transition(landing)) = (mode, track)
                else {
                    return None;
                };
                let distance = (start as f64 - frame).abs();
                // Stay within one captured tick, or accept a flight that reached the same pose.
                (landing.last() == Some(idle)
                    && landing.first() == air.get(start)
                    && (distance <= 1.0 || landing.first() == Some(current)))
                .then_some((mode, distance, start))
            })
            .min_by(|(_, a, a_start), (_, b, b_start)| a.total_cmp(b).then(a_start.cmp(b_start)))
            .map(|(mode, _, _)| mode)
    }

    pub(crate) fn match_models(&mut self, spawnpoints: &RoleSpawnpoints) {
        self.roles.retain(|&role, profile| {
            spawnpoints
                .model(i32::from(role))
                .is_some_and(|model| model.matches_capture(&profile.prefab, profile.hitboxes))
        });
    }

    pub(crate) fn sample(&self, role: i8, mode: Mode, elapsed: f64) -> Option<&[Matrix]> {
        let profile = self.roles.get(&role)?;
        let track = profile.tracks.get(&mode)?;
        let phase = if matches!(track, Track::Transition(_)) {
            elapsed
        } else if elapsed < self.warmup {
            return None;
        } else {
            elapsed - self.warmup
        };
        track.sample(self.sample_rate, phase)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grounded_walk_uses_the_view_relative_cardinal_directions() {
        let camera_forward = [1.0, 0.0, 0.0];
        let walk = |velocity| Mode::classify(state::WALKING, velocity, camera_forward, 4.0, 6.0);
        assert_eq!(walk([4.0, 0.0, 0.0]), Some(Mode::ForwardWalk));
        assert_eq!(walk([-4.0, 0.0, 0.0]), Some(Mode::BackwardWalk));
        assert_eq!(walk([0.0, 0.0, 4.0]), Some(Mode::LeftWalk));
        assert_eq!(walk([0.0, 0.0, -4.0]), Some(Mode::RightWalk));
        assert_eq!(walk([2.8, 0.0, 2.8]), None);
    }
}
