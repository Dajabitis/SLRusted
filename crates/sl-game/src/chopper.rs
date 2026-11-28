//! The OH-58D's animation, as extracted from the client's `Startup`/`Landing`/`Landed` clips.
//!
//! `Outside.prefab` has three capsule colliders below `Chopper/OH-58D/Colliders`. They have no
//! rigidbody: the client moves them with the `OH-58D` Transform, and `Startup.anim` switches their
//! common `Colliders` GameObject off from 6.25 s to 24.8667 s. The server therefore registers them
//! as one moving body (group [`CHOPPER_GROUP`]) instead of baking them into the room, and drives it
//! from the same root curves. The clip data comes from `data/world/chopper.json`; nothing about the
//! flight path is hardcoded here.
//!
//! `OH-58D.controller` has `Startup` as its default state, `Startup -> Landing` on `Play`, then
//! `Landing -> Landed -> Startup`. The blend and exit times are extracted with the clips; no
//! controller values are hardcoded here.

use std::collections::HashMap;
use std::path::Path;

use serde::Deserialize;

use crate::geometry::{Vec3, conjugate, euler, multiply, normalize_quaternion, rotate};

/// The value `colliders.json` uses for a collider whose GameObject is animated by the chopper.
pub const ANIMATED: &str = "chopper";
/// The collision group of every OH-58D capsule; the client's `Colliders` activation drives it.
pub const CHOPPER_GROUP: u32 = u32::MAX - 1;
/// Reserved body ids, far above room net ids and the elevator/locker groups.
const CHOPPER_BODY_BASE: u32 = u32::MAX - 0x1_0000;
const CHOPPER_BODY_LIMIT: u32 = 0xFFFF;
/// `[time, coeff0, coeff1, coeff2, value]` of one Hermite curve key. `coeff2` is Unity's
/// `outSlope`; `coeff1` is needed to recover the next key's `inSlope`.
pub type CurveKey = [f32; 5];

#[derive(Clone, Debug, Deserialize)]
pub struct ChopperFile {
    /// The authored local rotation of `OH-58D`; animation euler angles are relative to it.
    #[serde(default = "default_authored_rotation")]
    pub authored_rotation: [f32; 4],
    pub clips: HashMap<String, ClipData>,
    /// `OH-58D.controller` transitions, extracted alongside the clips.
    pub transitions: Transitions,
}

/// One `AnimatorStateTransition`. `exit` is absent on the `Play`-triggered transition.
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Transition {
    /// `m_TransitionDuration`, in seconds of the outgoing clip.
    pub blend: f32,
    /// `m_ExitTime`, a normalized fraction of the outgoing clip.
    pub exit: Option<f32>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Transitions {
    pub startup_to_landing: Transition,
    pub landing_to_landed: Transition,
    pub landed_to_startup: Transition,
}

fn default_authored_rotation() -> [f32; 4] {
    [0.0, 0.0, 0.0, 1.0]
}

impl ChopperFile {
    /// `data/world/chopper.json`, generated from the client's animation clips.
    pub fn load(path: &Path) -> Result<Self, sl_physics::data::DataError> {
        use sl_physics::data::DataError;

        let text = std::fs::read_to_string(path)
            .map_err(|e| DataError::Io(path.display().to_string(), e))?;
        serde_json::from_str(&text).map_err(|e| DataError::Json(path.display().to_string(), e))
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct ClipData {
    pub duration: f32,
    /// Three Hermite curves, one per world delta position axis (in prefab-root space).
    pub position: Vec<Vec<CurveKey>>,
    /// Three Hermite curves of the authored `m_LocalEulerAngles`, in degrees.
    pub euler: Vec<Vec<CurveKey>>,
    /// `Colliders/m_IsActive`, a stepped Hermite curve. Empty when the clip does not animate it.
    #[serde(default)]
    pub active: Vec<CurveKey>,
}

/// `UnityEngine.AnimationCurve.Evaluate` for a streamed key: `outSlope` on the left and the
/// `CalculateNextInSlope` tangent on the right. A curve whose first three coefficients are zero
/// is stepped and holds its previous value.
fn sample_curve(keys: &[CurveKey], time: f32) -> f32 {
    let Some(&first) = keys.first() else {
        return 0.0;
    };
    if time <= first[0] {
        return first[4];
    }
    for pair in keys.windows(2) {
        let (left, right) = (pair[0], pair[1]);
        // Unity's stepped curve changes to the next key's value *at* the key time, and a
        // Hermite segment evaluated at its far end gives the right key anyway.
        if time >= right[0] {
            continue;
        }
        if left[1] == 0.0 && left[2] == 0.0 && left[3] == 0.0 {
            return left[4];
        }
        let dx = (right[0] - left[0]).max(0.0001);
        let u = ((time - left[0]) / dx).clamp(0.0, 1.0);
        let out = left[3];
        let inside = (3.0 * (right[4] - left[4]) - 2.0 * out * dx - left[2] / (dx * dx)) / dx;
        let u2 = u * u;
        let u3 = u2 * u;
        return (2.0 * u3 - 3.0 * u2 + 1.0) * left[4]
            + (u3 - 2.0 * u2 + u) * dx * out
            + (-2.0 * u3 + 3.0 * u2) * right[4]
            + (u3 - u2) * dx * inside;
    }
    keys.last().map_or(0.0, |k| k[4])
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Startup,
    Landing,
    Landed,
}

impl State {
    fn clip(self) -> &'static str {
        match self {
            Self::Startup => "Startup",
            Self::Landing => "Landing",
            Self::Landed => "Landed",
        }
    }
}

/// An unfinished `AnimatorStateTransition`: the outgoing pose is still sampled while the incoming
/// clip blends in for the controller's `m_TransitionDuration`.
#[derive(Clone, Copy, Debug)]
struct Blend {
    from: State,
    time: f32,
    elapsed: f32,
    duration: f32,
}

/// The animator's current pose in prefab-root space, relative to the authored chopper pose.
fn pose_of(file: &ChopperFile, state: State, time: f32) -> (Vec3, [f32; 4]) {
    let Some(clip) = file.clips.get(state.clip()) else {
        return ([0.0; 3], [0.0, 0.0, 0.0, 1.0]);
    };
    let position = std::array::from_fn(|axis| {
        clip.position
            .get(axis)
            .map_or(0.0, |curve| sample_curve(curve, time))
    });
    let angles: Vec3 = std::array::from_fn(|axis| {
        clip.euler
            .get(axis)
            .map_or(0.0, |curve| sample_curve(curve, time))
    });
    let rotation = normalize_quaternion(multiply(
        conjugate(file.authored_rotation),
        euler(angles[0], angles[1], angles[2]),
    ));
    (position, rotation)
}

fn active_of(file: &ChopperFile, state: State, time: f32) -> bool {
    file.clips
        .get(state.clip())
        .and_then(|clip| (!clip.active.is_empty()).then(|| sample_curve(&clip.active, time) >= 0.5))
        .unwrap_or(true)
}

/// Linear interpolation of a translation and spherical interpolation of a rotation.
fn blend(from: (Vec3, [f32; 4]), to: (Vec3, [f32; 4]), t: f32) -> (Vec3, [f32; 4]) {
    let t = t.clamp(0.0, 1.0);
    let position = std::array::from_fn(|i| from.0[i] + (to.0[i] - from.0[i]) * t);
    let a = from.1;
    let mut b = to.1;
    if a.iter().zip(b).map(|(x, y)| x * y).sum::<f32>() < 0.0 {
        b = b.map(|v| -v);
    }
    let cos = a
        .iter()
        .zip(b)
        .map(|(x, y)| x * y)
        .sum::<f32>()
        .clamp(-1.0, 1.0);
    let angle = cos.acos();
    let rotation = if angle < 1e-4 {
        normalize_quaternion(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t))
    } else {
        let sin = angle.sin();
        let wa = ((1.0 - t) * angle).sin() / sin;
        let wb = (t * angle).sin() / sin;
        normalize_quaternion(std::array::from_fn(|i| a[i] * wa + b[i] * wb))
    };
    (position, rotation)
}

/// A room pose: the chopper body's local colliders are authored in prefab-root space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyPose {
    pub id: u32,
    pub position: Vec3,
    pub rotation: [f32; 4],
}

/// Where a room's chopper body is registered by `collision::build_collisions`.
pub fn body_id(index: usize) -> u32 {
    CHOPPER_BODY_BASE.saturating_add(index as u32)
}

/// Whether a body id belongs to a chopper rather than an elevator or a networked toy.
pub fn is_chopper_body(id: u32) -> bool {
    id >= CHOPPER_BODY_BASE && id < CHOPPER_BODY_BASE.saturating_add(CHOPPER_BODY_LIMIT)
}

/// The OH-58D animator. It owns no data from the game; `attach` finds the registered bodies and
/// `tick` moves them with the extracted root curves.
#[derive(Clone, Debug)]
pub struct Chopper {
    file: ChopperFile,
    state: State,
    time: f32,
    previous: Option<Blend>,
    active: bool,
    bodies: Vec<BodyPose>,
}

impl Chopper {
    pub fn new(file: ChopperFile) -> Self {
        let active = active_of(&file, State::Startup, 0.0);
        Self {
            file,
            state: State::Startup,
            time: 0.0,
            previous: None,
            active,
            bodies: Vec::new(),
        }
    }

    /// Finds the chopper bodies of the current round. Their registered pose is the room pose: the
    /// extracted delta is applied on top of it, so both the ordinary and Christmas Outside rooms
    /// work with the same animation.
    pub fn attach(&mut self, physics: &sl_physics::PhysicsWorld) -> usize {
        self.bodies.clear();
        let mut found: Vec<(u32, Vec3, [f32; 4])> = physics
            .bodies()
            .into_iter()
            .filter(|(id, _, _)| is_chopper_body(*id))
            .collect();
        found.sort_unstable_by_key(|(id, _, _)| *id);
        self.bodies = found
            .into_iter()
            .map(|(id, position, rotation)| BodyPose {
                id,
                position,
                rotation,
            })
            .collect();
        self.apply(None);
        self.bodies.len()
    }

    pub fn bodies(&self) -> &[BodyPose] {
        &self.bodies
    }

    /// The value of `Colliders/m_IsActive` at `time`. A clip that does not bind it leaves the node
    /// in the state the previous clip wrote (`Landing`/`Landed` both inherit `Startup`'s end).
    fn active_at(&self, state: State, time: f32) -> bool {
        self.file
            .clips
            .get(state.clip())
            .and_then(|clip| {
                (!clip.active.is_empty()).then(|| sample_curve(&clip.active, time) >= 0.5)
            })
            .unwrap_or(self.active)
    }

    /// The `Play` trigger on `OH-58D.controller`: only `Startup` has that transition.
    pub fn play(&mut self) -> bool {
        if self.state != State::Startup {
            return false;
        }
        self.active = self.active_at(self.state, self.time);
        self.transition(State::Landing);
        true
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn state(&self) -> &'static str {
        self.state.clip()
    }

    fn transition_of(&self, next: State) -> Transition {
        let transitions = &self.file.transitions;
        match (self.state, next) {
            (State::Startup, State::Landing) => transitions.startup_to_landing,
            (State::Landing, State::Landed) => transitions.landing_to_landed,
            (State::Landed, State::Startup) => transitions.landed_to_startup,
            // Any other edge is not in `OH-58D.controller`; keep the pose but do not blend.
            _ => Transition {
                blend: 0.0,
                exit: None,
            },
        }
    }

    fn exit_of(&self) -> Option<f32> {
        match self.state {
            State::Landing => self.file.transitions.landing_to_landed.exit,
            State::Landed => self.file.transitions.landed_to_startup.exit,
            State::Startup => None,
        }
    }

    fn transition(&mut self, next: State) {
        self.previous = Some(Blend {
            from: self.state,
            time: self.time,
            elapsed: 0.0,
            duration: self.transition_of(next).blend.max(0.0),
        });
        self.state = next;
        self.time = 0.0;
    }

    /// Advances the animator by Unity's scaled frame time and returns the new body poses.
    pub fn tick(&mut self, dt: f32) -> Vec<(u32, Vec3, [f32; 4])> {
        let dt = dt.max(0.0);
        self.active = self.active_at(self.state, self.time);
        if let Some(blend) = &mut self.previous {
            blend.elapsed += dt;
            if blend.elapsed >= blend.duration {
                self.previous = None;
            }
        }
        self.time += dt;
        let duration = self
            .file
            .clips
            .get(self.state.clip())
            .map_or(0.0, |c| c.duration.max(0.0));
        let exit = self.exit_of();
        match self.state {
            State::Startup => self.time = self.time.min(duration),
            State::Landing | State::Landed
                if exit.is_some_and(|exit| self.time >= duration * exit) =>
            {
                self.transition(if self.state == State::Landing {
                    State::Landed
                } else {
                    State::Startup
                });
            }
            State::Landing | State::Landed => self.time = self.time.min(duration),
        }
        self.active = self.active_at(self.state, self.time);
        self.apply(Some(dt));
        self.poses()
    }

    /// Applies the animator state to the registered bodies and the colliders' activation group.
    fn apply(&mut self, _dt: Option<f32>) {
        // The physics world is updated by `Session::sync_chopper_physics`, which owns it. The
        // pose is stored here so late joiners and the first frame see the same state.
    }

    /// The room bodies' new world poses, composed with the extracted delta.
    pub fn poses(&self) -> Vec<(u32, Vec3, [f32; 4])> {
        let mut pose = pose_of(&self.file, self.state, self.time);
        if let Some(blend_state) = self.previous {
            let earlier = pose_of(
                &self.file,
                blend_state.from,
                blend_state.time + blend_state.elapsed,
            );
            let t = if blend_state.duration > 0.0 {
                blend_state.elapsed / blend_state.duration
            } else {
                1.0
            };
            pose = blend(earlier, pose, t);
        }
        let (delta_position, delta_rotation) = pose;
        self.bodies
            .iter()
            .map(|body| {
                (
                    body.id,
                    crate::geometry::add(body.position, rotate(body.rotation, delta_position)),
                    multiply(body.rotation, delta_rotation),
                )
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn curve(values: &[f32]) -> Vec<CurveKey> {
        values
            .iter()
            .enumerate()
            .map(|(i, v)| [i as f32, 0.0, 0.0, 0.0, *v])
            .collect()
    }

    fn transitions() -> Transitions {
        // Test fixture only; the real values are extracted from `OH-58D.controller`.
        Transitions {
            startup_to_landing: Transition {
                blend: 0.25,
                exit: None,
            },
            landing_to_landed: Transition {
                blend: 0.25,
                exit: Some(0.9859419),
            },
            landed_to_startup: Transition {
                blend: 0.25,
                exit: Some(0.75),
            },
        }
    }

    fn file() -> ChopperFile {
        let mut clips = HashMap::new();
        for (name, duration, active) in [
            (
                "Startup",
                4.0,
                vec![[0.0, 0.0, 0.0, 0.0, 1.0], [1.0, 0.0, 0.0, 0.0, 0.0]],
            ),
            ("Landing", 2.0, Vec::new()),
            ("Landed", 1.0, Vec::new()),
        ] {
            clips.insert(
                name.to_owned(),
                ClipData {
                    duration,
                    position: vec![curve(&[0.0, 1.0]), curve(&[0.0, 0.0]), curve(&[0.0, 0.0])],
                    euler: vec![curve(&[0.0, 0.0]), curve(&[0.0, 0.0]), curve(&[0.0, 0.0])],
                    active,
                },
            );
        }
        ChopperFile {
            authored_rotation: [0.0, 0.0, 0.0, 1.0],
            clips,
            transitions: transitions(),
        }
    }

    #[test]
    fn stepped_active_curve_follows_the_clips_keys() {
        let file = file();
        assert!(active_of(&file, State::Startup, 0.0));
        assert!(!active_of(&file, State::Startup, 1.0));
        // A clip without an `m_IsActive` binding leaves the node in its last written state.
        assert!(active_of(&file, State::Landing, 0.0));
    }

    #[test]
    fn controller_exit_time_comes_from_the_extracted_file() {
        let mut file = file();
        file.transitions.landing_to_landed.exit = Some(0.25);
        let mut chopper = Chopper::new(file);
        assert!(chopper.play());
        // The outgoing clip lasts 2 s: a 0.25 exit fires at 0.5 s, while the old hardcoded
        // 0.9859419 would still be in `Landing` here.
        chopper.tick(0.5);
        assert_eq!(chopper.state(), "Landed");
    }

    #[test]
    fn controller_blend_duration_comes_from_the_extracted_file() {
        let mut file = file();
        file.transitions.startup_to_landing.blend = 0.1;
        let mut chopper = Chopper::new(file);
        assert!(chopper.play());
        chopper.tick(0.2);
        assert!(
            chopper.previous.is_none(),
            "a 0.1 s blend must finish within 0.2 s"
        );
    }

    #[test]
    fn landing_and_landed_cycle_back_to_startup() {
        let mut chopper = Chopper::new(file());
        chopper.bodies = vec![BodyPose {
            id: body_id(0),
            position: [1.0, 2.0, 3.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
        }];
        assert_eq!(chopper.state(), "Startup");
        assert!(chopper.play());
        assert!(!chopper.play(), "trigger during a transition is ignored");
        for _ in 0..10 {
            chopper.tick(0.25);
        }
        assert_eq!(chopper.state(), "Landed");
        for _ in 0..4 {
            chopper.tick(0.25);
        }
        assert_eq!(chopper.state(), "Startup");
        assert!(chopper.play(), "a finished cycle accepts Play again");
    }

    #[test]
    fn body_pose_is_composed_with_the_room_pose() {
        let mut chopper = Chopper::new(file());
        chopper.bodies = vec![BodyPose {
            id: body_id(0),
            position: [10.0, 0.0, 0.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
        }];
        chopper.tick(1.0);
        let poses = chopper.poses();
        assert_eq!(poses.len(), 1);
        assert_eq!(poses[0].1, [11.0, 0.0, 0.0]);
    }
}
