//! The bounded, manually stepped Cargo Elevator Animator used by Gate B only.
//! Its sequence follows ElevatorChamber.Update; the clip tracks advance on the
//! PB1 fixed clock that occurs before the next Update, never on door progress.

use sl_physics::PhysicsWorld;
use sl_physics::math::Affine;

use super::super::{Sequence, qlerp};
use super::{BRIDGE_COLLIDER, PLATFORM_COLLIDER, Profile, SAFETY_PATH, State};

// Active PB1 Time.fixedDeltaTime as emitted by both native witnesses. The
// server's existing simulation delta drives this accumulator, not NetworkTime.
pub(super) const FIXED_SECONDS: f64 = 0.019_999_992_102_384_567;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Rotations {
    pub(super) platform: [f32; 4],
    pub(super) safety: [f32; 4],
}

#[derive(Clone, Copy, Debug)]
struct Track {
    state: usize,
    seconds: f64,
}

impl Track {
    fn new(profile: &Profile, name: &str) -> Self {
        Self {
            state: profile
                .states
                .iter()
                .position(|state| state.name == name)
                .expect("validated Gate B graph"),
            seconds: 0.0,
        }
    }

    fn elapsed(self, profile: &Profile) -> f64 {
        self.seconds / f64::from(profile.states[self.state].duration)
    }

    fn advance(&mut self, profile: &Profile) {
        self.seconds += FIXED_SECONDS * f64::from(profile.states[self.state].speed);
    }

    fn sample(self, profile: &Profile) -> Option<Rotations> {
        sample_state(&profile.states[self.state], self.elapsed(profile) as f32)
    }
}

#[derive(Clone, Copy, Debug)]
struct Blend {
    target: Track,
    elapsed: f64,
    duration: f64,
}

#[derive(Clone, Debug)]
struct Rig {
    trim: Affine,
    platform_origin: [f32; 3],
    axis_origin: [f32; 3],
    inverse_authored_platform: Affine,
    inverse_authored_axis: Affine,
}

impl Rig {
    fn bind(profile: &Profile, physics: &PhysicsWorld, body: u32) -> Option<Self> {
        let authored_platform = physics.body_affine_panel_authored(body, PLATFORM_COLLIDER)?;
        let authored_bridge = physics.body_affine_panel_authored(body, BRIDGE_COLLIDER)?;
        if physics.dynamics().is_some()
            && [PLATFORM_COLLIDER, BRIDGE_COLLIDER]
                .iter()
                .any(|path| physics.body_affine_panel_rapier_pose(body, path).is_none())
        {
            return None;
        }
        let platform = profile
            .transforms
            .iter()
            .find(|t| t.path == PLATFORM_COLLIDER)?;
        let axis = profile.transforms.iter().find(|t| t.path == SAFETY_PATH)?;
        let local = |position: [f32; 3], rotation: [f32; 4]| {
            let norm = rotation.iter().map(|q: &f32| q * q).sum::<f32>().sqrt();
            Affine::from_pose(position, rotation.map(|q| q / norm))
        };
        // The unique convex Platform mesh has its exact GameObject affine.
        // Derive the missing Trim from it, rather than rounding the trace.
        let trim = authored_platform.then(&local(platform.position, platform.rotation).inverse()?);
        if !rigid(trim) {
            return None;
        }
        let authored_axis = authored_platform.then(&local(axis.position, axis.rotation));
        let inverse_authored_axis = authored_axis.inverse()?;
        // The actual centred/scaled box remains below the axis; never replace
        // it with a new box, toggle it off, or apply the outer Platform twice.
        let authored_box_in_axis = inverse_authored_axis.then(&authored_bridge);
        if authored_box_in_axis
            .0
            .iter()
            .flatten()
            .any(|x| !x.is_finite())
            || authored_box_in_axis.determinant().abs() <= 1e-8
        {
            return None;
        }
        Some(Self {
            trim,
            platform_origin: platform.position,
            axis_origin: axis.position,
            inverse_authored_platform: authored_platform.inverse()?,
            inverse_authored_axis,
        })
    }

    fn motions(&self, rotation: Rotations) -> [(&'static str, Affine); 2] {
        let platform = self
            .trim
            .then(&Affine::from_pose(self.platform_origin, rotation.platform));
        let axis = platform.then(&Affine::from_pose(self.axis_origin, rotation.safety));
        [
            (
                PLATFORM_COLLIDER,
                platform.then(&self.inverse_authored_platform),
            ),
            (SAFETY_PATH, axis.then(&self.inverse_authored_axis)),
        ]
    }
}

fn rigid(m: Affine) -> bool {
    if m.0.iter().flatten().any(|v| !v.is_finite()) || (m.determinant() - 1.0).abs() > 1e-4 {
        return false;
    }
    let dot = |i: usize, j: usize| (0..3).map(|k| m.0[k][i] * m.0[k][j]).sum::<f32>();
    (0..3).all(|i| (dot(i, i) - 1.0).abs() <= 1e-4 && (0..i).all(|j| dot(i, j).abs() <= 1e-4))
}

#[derive(Clone, Debug)]
pub(in crate::elevators) struct Runtime {
    current: Track,
    blend: Option<Blend>,
    sequence: Sequence,
    destination: usize,
    budget: u32,
    last_now: f64,
    remainder: f64,
    rig: Option<Rig>,
    dirty: bool,
    applied: Option<Rotations>,
}

impl Runtime {
    pub(in crate::elevators) fn settled(profile: &Profile, floor: usize, now: f64) -> Self {
        // SLRusted already spawns at the selected floor in Ready, without the
        // stock's initial reposition. Match the native settled pose there.
        let mut current = Track::new(
            profile,
            if floor == 0 {
                "Entrance Arrive"
            } else {
                "Surface Arrive"
            },
        );
        current.seconds = f64::from(profile.states[current.state].duration);
        Self {
            current,
            blend: None,
            sequence: Sequence::Ready,
            destination: floor,
            budget: profile.ticks_while_active,
            last_now: now,
            remainder: 0.0,
            rig: None,
            dirty: true,
            applied: None,
        }
    }

    pub(in crate::elevators) fn bind(
        &mut self,
        profile: &Profile,
        physics: &PhysicsWorld,
        body: u32,
    ) -> bool {
        self.rig = Rig::bind(profile, physics, body);
        self.dirty = true;
        self.applied = None;
        self.rig.is_some()
    }

    pub(in crate::elevators) fn advance(&mut self, profile: &Profile, now: f64, dt: Option<f32>) {
        let seconds = dt.map(f64::from).unwrap_or(now - self.last_now);
        self.last_now = now;
        let total = self.remainder + seconds;
        if !seconds.is_finite() || seconds < 0.0 || !total.is_finite() {
            return;
        }
        self.remainder = total.rem_euclid(FIXED_SECONDS);
        let steps = (total / FIXED_SECONDS).floor().min(f64::from(self.budget)) as u32;
        for _ in 0..steps {
            self.step(profile);
        }
    }

    pub(in crate::elevators) fn latch_after_update(
        &mut self,
        profile: &Profile,
        sequence: Sequence,
        destination: usize,
    ) {
        if self.sequence != sequence {
            self.sequence = sequence;
            self.destination = destination;
            self.budget = profile.ticks_while_active;
        }
        // DiagonalCargoElevatorChamber.UpdateMovement re-arms every moving
        // frame, not only on entering the shaft or switching which shaft.
        if matches!(sequence, Sequence::MovingAway | Sequence::Arriving) {
            self.budget = profile.ticks_while_active;
        }
    }

    fn step(&mut self, profile: &Profile) {
        if self.budget == 0 {
            return;
        }
        self.budget -= 1;
        self.dirty = true;
        let before = self.current.seconds;
        self.current.advance(profile);
        if let Some(mut blend) = self.blend {
            blend.target.advance(profile);
            blend.elapsed += FIXED_SECONDS;
            if blend.elapsed >= blend.duration {
                self.current = blend.target;
                self.blend = None;
            } else {
                self.blend = Some(blend);
            }
            return;
        }

        let state = &profile.states[self.current.state];
        let sequence = match self.sequence {
            Sequence::StartingSequence => 0.0,
            Sequence::DoorClosing => 1.0,
            Sequence::MovingAway => 2.0,
            Sequence::Arriving => 3.0,
            Sequence::DoorOpening => 4.0,
            Sequence::Ready => 5.0,
        };
        if let Some(transition) = profile.any_state.iter().find(|t| {
            t.destination != state.name
                && t.conditions.iter().all(|c| {
                    let actual = match c.parameter.as_str() {
                        "CurDestination" => self.destination as f32,
                        "CurSequence" => sequence,
                        _ => return false,
                    };
                    match c.mode {
                        3 => actual > c.threshold,
                        6 => actual == c.threshold,
                        _ => false,
                    }
                })
        }) {
            let target = Track::new(profile, &transition.destination);
            if transition.duration == 0.0 {
                self.current = target;
            } else {
                self.blend = Some(Blend {
                    target,
                    elapsed: 0.0,
                    duration: f64::from(transition.duration),
                });
            }
            return;
        }

        if let Some((transition, crossing)) = state.transitions.iter().find_map(|t| {
            let crossing = f64::from(t.exit?) * f64::from(state.duration);
            (before < crossing && crossing <= self.current.seconds).then_some((t, crossing))
        }) {
            let residual = (self.current.seconds - crossing) / f64::from(state.speed);
            let mut target = Track::new(profile, &transition.destination);
            target.seconds = residual * f64::from(profile.states[target.state].speed);
            self.blend = Some(Blend {
                target,
                elapsed: residual,
                duration: f64::from(transition.duration),
            });
        }
    }

    fn rotations(&self, profile: &Profile) -> Option<Rotations> {
        let start = self.current.sample(profile)?;
        let Some(blend) = self.blend else {
            return Some(start);
        };
        let end = blend.target.sample(profile)?;
        let weight = (blend.elapsed / blend.duration) as f32;
        // A deterministic short-arc interpolation for this specific rig.
        // Both normal directions bound its pose error against native samples;
        // this is not a claim about Unity's general mixer implementation.
        Some(Rotations {
            platform: qlerp(start.platform, end.platform, weight),
            safety: qlerp(start.safety, end.safety, weight),
        })
    }

    pub(in crate::elevators) fn pose(
        &mut self,
        profile: &Profile,
        physics: &mut PhysicsWorld,
        body: u32,
    ) {
        if !self.dirty {
            return;
        }
        let (Some(rig), Some(rotations)) = (self.rig.as_ref(), self.rotations(profile)) else {
            return;
        };
        if self.applied != Some(rotations) {
            if !physics.set_body_panel_affines(body, &rig.motions(rotations)) {
                return;
            }
            self.applied = Some(rotations);
        }
        self.dirty = false;
    }
}

pub(super) fn sample_state(state: &State, normalized_time: f32) -> Option<Rotations> {
    let [px, py, pz, sx, sy, sz] = sample_euler(state, normalized_time)?;
    Some(Rotations {
        platform: unity_local_rotation([px, py, pz]),
        safety: unity_local_rotation([sx, sy, sz]),
    })
}

fn sample_euler(state: &State, normalized_time: f32) -> Option<[f32; 6]> {
    if !normalized_time.is_finite()
        || normalized_time < 0.0
        || !state.duration.is_finite()
        || state.duration <= 0.0
    {
        return None;
    }
    // AnimatorStateInfo.normalizedTime is already a state phase. Do not
    // multiply by state.speed again. Non-looping clips hold the endpoint.
    let phase = if state.looping {
        normalized_time.fract()
    } else {
        normalized_time.min(1.0)
    };
    let time = phase * state.duration;
    let past = state.frames.partition_point(|frame| frame.time <= time);
    let mut values = [None; 6];
    for (&index, &constant) in &state.constants {
        *values.get_mut(usize::from(index))? = Some(constant);
    }
    // Each streamed frame may carry different channels. Use the latest
    // active key independently per channel, not the latest frame globally.
    for frame in state.frames[..past].iter().rev() {
        let local = time - frame.time;
        for key in &frame.keys {
            let slot = values.get_mut(usize::from(key.index))?;
            if slot.is_none() {
                let [a, b, c, d] = key.coefficients;
                *slot = Some(((a * local + b) * local + c) * local + d);
            }
        }
        if values.iter().all(Option::is_some) {
            break;
        }
    }
    let [Some(a), Some(b), Some(c), Some(d), Some(e), Some(f)] = values else {
        return None;
    };
    let values = [a, b, c, d, e, f];
    values.into_iter().all(f32::is_finite).then_some(values)
}

fn unity_local_rotation([x, y, z]: [f32; 3]) -> [f32; 4] {
    // Unity raw local Euler: rotate Z, then X, then Y.
    let (sx, cx) = (x.to_radians() * 0.5).sin_cos();
    let (sy, cy) = (y.to_radians() * 0.5).sin_cos();
    let (sz, cz) = (z.to_radians() * 0.5).sin_cos();
    multiply_quaternion(
        multiply_quaternion([0.0, sy, 0.0, cy], [sx, 0.0, 0.0, cx]),
        [0.0, 0.0, sz, cz],
    )
}

fn multiply_quaternion([x, y, z, w]: [f32; 4], [a, b, c, d]: [f32; 4]) -> [f32; 4] {
    [
        w * a + x * d + y * c - z * b,
        w * b - x * c + y * d + z * a,
        w * c + x * b - y * a + z * d,
        w * d - x * a - y * b - z * c,
    ]
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;
    use crate::elevators::gate_b_animation::clip_sampling::{
        angular_error_degrees, pinned_fixture,
    };

    #[derive(Deserialize)]
    struct Capture {
        samples: Vec<Frame>,
    }

    #[derive(Deserialize)]
    struct Frame {
        trip: usize,
        frame: u32,
        destination: usize,
        sequence: String,
        fixed_time: f64,
        normalized_time: f64,
        clips: Vec<Clip>,
        platform: Pose,
        safety: Pose,
        animator_observation: Option<Observation>,
    }

    #[derive(Deserialize)]
    struct Clip {
        name: String,
        weight: f64,
    }

    #[derive(Deserialize)]
    struct Pose {
        local_rotation: [f32; 4],
    }

    #[derive(Deserialize)]
    struct Observation {
        next: Option<Phase>,
    }

    #[derive(Deserialize)]
    struct Phase {
        normalized_time: f64,
    }

    fn sequence(name: &str) -> Sequence {
        match name {
            "StartingSequence" => Sequence::StartingSequence,
            "DoorClosing" => Sequence::DoorClosing,
            "MovingAway" => Sequence::MovingAway,
            "Arriving" => Sequence::Arriving,
            "DoorOpening" => Sequence::DoorOpening,
            "Ready" => Sequence::Ready,
            _ => panic!("unknown native sequence {name}"),
        }
    }

    fn replay(profile: &Profile, rows: &[Frame]) -> (usize, usize, usize) {
        let first = &rows[0];
        let mut clock = Runtime::settled(profile, 1 - first.destination, 0.0);
        // Seed the already settled clip once, before the first sampled
        // change. No later clip, phase or weight is an input to the replay.
        assert_eq!(
            profile.states[clock.current.state].name,
            first.clips[0].name
        );
        clock.current.seconds =
            f64::from(profile.states[clock.current.state].duration) * first.normalized_time;
        clock.latch_after_update(profile, sequence(&first.sequence), first.destination);
        let mut steps = 0;
        let mut blends = 0;
        let mut compared = 0;
        for pair in rows.windows(2) {
            let [old, row] = pair else { unreachable!() };
            assert_eq!(row.frame, old.frame + 1);
            let elapsed = row.fixed_time - old.fixed_time;
            let count = (elapsed / FIXED_SECONDS).round() as usize;
            assert!(count <= 1 && (elapsed - count as f64 * FIXED_SECONDS).abs() < 1e-5);
            steps += count;
            for _ in 0..count {
                clock.step(profile);
            }
            assert_eq!(profile.states[clock.current.state].name, row.clips[0].name);
            assert!((clock.current.elapsed(profile) - row.normalized_time).abs() < 1e-5);
            if let Some(blend) = clock.blend {
                assert_eq!(row.clips.len(), 2);
                assert_eq!(profile.states[blend.target.state].name, row.clips[1].name);
                assert!((blend.elapsed / blend.duration - row.clips[1].weight).abs() < 1e-5);
                if let Some(observation) = &row.animator_observation {
                    let actual = observation.next.as_ref().unwrap().normalized_time;
                    assert!((blend.target.elapsed(profile) - actual).abs() < 1e-5);
                }
                blends += 1;
            } else {
                assert_eq!(row.clips.len(), 1);
                assert_eq!(row.clips[0].weight, 1.0);
            }
            let pose = clock.rotations(profile).unwrap();
            for (moving, observed) in [
                (pose.platform, row.platform.local_rotation),
                (pose.safety, row.safety.local_rotation),
            ] {
                let error = angular_error_degrees(moving, observed);
                assert!(error < 0.0005, "frame {}: {error}°", row.frame);
            }
            clock.latch_after_update(profile, sequence(&row.sequence), row.destination);
            compared += 1;
        }
        (compared, steps, blends)
    }

    #[test]
    #[ignore = "requires exact private Gate B profile and both PB1 capture files"]
    fn pb1_gate_b_active_clock_replays_both_native_directions() {
        let profile: Profile = serde_json::from_slice(&pinned_fixture(
            "SLRUSTED_GATE_B_ANIMATION_PROFILE",
            "e2d7a8610727f560a1dee7b3bdbcd3e88eef157d50d54c6339d27d5db7b1a328",
        ))
        .unwrap();
        profile.validate().unwrap();
        let old: Capture = serde_json::from_slice(&pinned_fixture(
            "SLRUSTED_GATE_B_ANIMATION_TRACE",
            "44281f52f0ed1ae616fe0d0a9400b196fc5f223e3276654dd06290001e2046db",
        ))
        .unwrap();
        assert_eq!(
            (old.samples[0].destination, old.samples[834].destination),
            (0, 1)
        );
        assert_eq!(replay(&profile, &old.samples), (1666, 1389, 40));
        let v2: Capture = serde_json::from_slice(&pinned_fixture(
            "SLRUSTED_GATE_B_ANIMATION_V2_TRACE",
            "e49e910d22dc8d563554612add4c7794db7e6793f94d0ab6b02d5d55a9242fa4",
        ))
        .unwrap();
        let active = v2.samples.partition_point(|frame| frame.trip == 0);
        assert_eq!(active, 833);
        assert_eq!(replay(&profile, &v2.samples[..active]), (832, 693, 19));
        println!("PB1_GATE_B_ACTIVE_CLOCK_VERIFIED=1");
    }
}
