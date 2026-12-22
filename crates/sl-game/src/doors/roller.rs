use sl_mapgen::{curve::AnimationCurve, data::AnimationCurveData};
use sl_physics::math::{
    Affine, Vec3, add, cross, dot, length, q_conj, q_mul, q_normalized, q_rotate, q_slerp_identity,
    scale, sub,
};

#[derive(Debug, PartialEq)]
enum MotionError {
    InvalidInput,
    UnsupportedCurve,
    DegenerateArcBoundary,
}

struct Curves<'a> {
    open: AnimationCurve<'a>,
    close: AnimationCurve<'a>,
    pry: AnimationCurve<'a>,
    authority: AnimationCurve<'a>,
    holder: AnimationCurve<'a>,
    pry_duration: f32,
}

impl<'a> Curves<'a> {
    fn new(
        open: &'a AnimationCurveData,
        close: &'a AnimationCurveData,
        pry: &'a AnimationCurveData,
        authority: &'a AnimationCurveData,
        holder: &'a AnimationCurveData,
    ) -> Result<Self, MotionError> {
        fn checked(data: &AnimationCurveData) -> Result<AnimationCurve<'_>, MotionError> {
            if data.keys.is_empty()
                || data.keys.iter().any(|k| {
                    !k.time.is_finite()
                        || !k.value.is_finite()
                        || k.in_slope.is_nan()
                        || k.out_slope.is_nan()
                        || !k.in_weight.is_finite()
                        || !k.out_weight.is_finite()
                })
                || data.keys.windows(2).any(|w| w[0].time >= w[1].time)
            {
                return Err(MotionError::InvalidInput);
            }
            AnimationCurve::new(data).map_err(|_| MotionError::UnsupportedCurve)
        }
        let pry_duration = pry.keys.last().ok_or(MotionError::InvalidInput)?.time;
        if !pry_duration.is_finite() || pry_duration <= 0.0 {
            return Err(MotionError::InvalidInput);
        }
        Ok(Self {
            open: checked(open)?,
            close: checked(close)?,
            pry: checked(pry)?,
            authority: checked(authority)?,
            holder: checked(holder)?,
            pry_duration,
        })
    }
}

struct Playback {
    current: bool,
    target: bool,
    elapsed: f32,
    on_duration: f32,
    off_duration: f32,
    pry_remaining: f32,
    playing: bool,
}

#[derive(Debug)]
struct Sample {
    exact: f32,
    pose: f32,
    holder: f32,
}

impl Playback {
    fn new(default: bool, on_duration: f32, off_duration: f32) -> Result<Self, MotionError> {
        if !on_duration.is_finite()
            || !off_duration.is_finite()
            || on_duration <= 0.0
            || off_duration <= 0.0
        {
            return Err(MotionError::InvalidInput);
        }
        Ok(Self {
            current: default,
            target: default,
            elapsed: if default { on_duration } else { off_duration },
            on_duration,
            off_duration,
            pry_remaining: 0.0,
            playing: false,
        })
    }

    fn set_target(&mut self, target: bool) {
        if self.target != target {
            self.target = target;
            self.elapsed = 0.0;
        }
        self.playing = true;
    }

    fn trigger_pry(&mut self, curves: &Curves<'_>, prying: bool) {
        if prying {
            self.pry_remaining = curves.pry_duration;
            self.playing = true;
        }
    }

    fn advance(&mut self, curves: &Curves<'_>, dt: f32) -> Result<Option<Sample>, MotionError> {
        if !dt.is_finite() || dt < 0.0 {
            return Err(MotionError::InvalidInput);
        }
        if !self.playing {
            return Ok(None);
        }
        let duration = if self.target {
            self.on_duration
        } else {
            self.off_duration
        };
        let was_in_progress = self.elapsed < duration;
        self.elapsed = (self.elapsed + dt).min(duration);
        if was_in_progress && self.elapsed >= duration {
            self.current = self.target;
        }
        let t = (self.elapsed / duration).clamp(0.0, 1.0);
        let exact = if self.target { t } else { 1.0 - t };
        let normal = if self.current {
            curves.open.evaluate(exact)
        } else {
            curves.close.evaluate(exact)
        };
        // Native samples the pry curve before subtracting this frame's delta.
        let pose = if self.pry_remaining > 0.0 {
            let time = curves.pry_duration - self.pry_remaining;
            let pry = curves.pry.evaluate(time);
            let authority = curves.authority.evaluate(time).clamp(0.0, 1.0);
            self.pry_remaining -= dt;
            let max = pry.max(normal);
            max + (pry - max) * authority
        } else {
            if self.elapsed >= duration {
                self.playing = false;
            }
            normal
        };
        let holder = curves.holder.evaluate(pose);
        if !pose.is_finite() || !(0.0..=1.0).contains(&pose) || !holder.is_finite() {
            return Err(MotionError::InvalidInput);
        }
        Ok(Some(Sample {
            exact,
            pose,
            holder: holder.clamp(0.0, 1.0),
        }))
    }
}

#[derive(Clone, Copy)]
struct RestPose {
    position: Vec3,
    rotation: [f32; 4],
}

impl RestPose {
    fn affine(self) -> Result<Affine, MotionError> {
        let norm_squared = self.rotation.iter().map(|x| x * x).sum::<f32>();
        if self
            .position
            .iter()
            .chain(&self.rotation)
            .any(|v| !v.is_finite())
            || !norm_squared.is_finite()
            || norm_squared < 1e-8
        {
            return Err(MotionError::InvalidInput);
        }
        Ok(Affine::from_pose(
            self.position,
            q_normalized(self.rotation),
        ))
    }
}

struct Geometry {
    bottom: Vec3,
    start: Vec3,
    finish: Vec3,
    end: Vec3,
    center: Vec3,
    start_threshold: f32,
    finish_threshold: f32,
    offsets: [f32; 6],
    rest: [Affine; 6],
    rotation_axis: Vec3,
    holder: RestPose,
    holder_final: [f32; 4],
}

struct Poses {
    segments: [Affine; 6],
    holder: Affine,
}

fn unit(v: Vec3) -> Result<Vec3, MotionError> {
    let n = length(v);
    if n.is_finite() && n > 1e-6 {
        Ok(scale(v, 1.0 / n))
    } else {
        Err(MotionError::InvalidInput)
    }
}

fn angle(a: Vec3, b: Vec3) -> Result<f32, MotionError> {
    Ok(dot(unit(a)?, unit(b)?).clamp(-1.0, 1.0).acos())
}

fn lerp(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    add(a, scale(sub(b, a), t))
}

fn slerp(a: Vec3, b: Vec3, t: f32) -> Result<Vec3, MotionError> {
    let theta = angle(a, b)?;
    let sin = theta.sin();
    if sin.abs() <= 1e-6 {
        return Err(MotionError::InvalidInput);
    }
    let direction = add(
        scale(unit(a)?, ((1.0 - t) * theta).sin() / sin),
        scale(unit(b)?, (t * theta).sin() / sin),
    );
    Ok(scale(direction, length(a) + (length(b) - length(a)) * t))
}

impl Geometry {
    fn new(
        points: [Vec3; 4],
        rotation_axis: Vec3,
        segments: [RestPose; 6],
        holder: RestPose,
        holder_final: [f32; 4],
    ) -> Result<Self, MotionError> {
        let [bottom, start, finish, end] = points;
        if points.iter().flatten().any(|v| !v.is_finite()) {
            return Err(MotionError::InvalidInput);
        }
        let rotation_axis = unit(rotation_axis)?;
        let center = [finish[0], start[1], finish[2]];
        let radius = length(sub(start, center));
        let arc = std::f32::consts::FRAC_PI_2 * radius;
        let vertical = (bottom[1] - start[1]).abs();
        let horizontal = (finish[0] - end[0]).hypot(finish[2] - end[2]);
        let total = vertical + arc + horizontal;
        if !total.is_finite() || vertical <= 1e-6 || total <= 1e-6 || start[1] <= bottom[1] {
            return Err(MotionError::InvalidInput);
        }
        let start_threshold = vertical / total;
        let finish_threshold = start_threshold + arc / total;
        let mut offsets = [0.0; 6];
        let mut rest = [Affine::IDENTITY; 6];
        for (i, segment) in segments.iter().enumerate() {
            rest[i] = segment.affine()?;
            let pos = segment.position;
            offsets[i] = if pos[1] < start[1] {
                (pos[1] - bottom[1]) / (start[1] - bottom[1]) * start_threshold
            } else {
                if radius <= 1e-6 {
                    return Err(MotionError::DegenerateArcBoundary);
                }
                let a = sub(start, center);
                let t =
                    (angle(a, sub(pos, center))? / angle(a, sub(finish, center))?).clamp(0.0, 1.0);
                start_threshold + (finish_threshold - start_threshold) * t
            };
        }
        if offsets.windows(2).any(|w| w[0] >= w[1]) || offsets[5] > 1.0 {
            return Err(MotionError::InvalidInput);
        }
        holder.affine()?;
        RestPose {
            position: holder.position,
            rotation: holder_final,
        }
        .affine()?;
        Ok(Self {
            bottom,
            start,
            finish,
            end,
            center,
            start_threshold,
            finish_threshold,
            offsets,
            rest,
            rotation_axis,
            holder,
            holder_final,
        })
    }

    fn point(&self, t: f32) -> Result<Vec3, MotionError> {
        if !t.is_finite() || t > 1.0 || t < self.offsets[0].min(0.0) {
            return Err(MotionError::InvalidInput);
        }
        if t < self.start_threshold {
            // The authored virtual bottom segment has a negative offset.
            Ok(lerp(self.bottom, self.start, t / self.start_threshold))
        } else if t > self.finish_threshold {
            Ok(lerp(
                self.finish,
                self.end,
                (t - self.finish_threshold) / (1.0 - self.finish_threshold),
            ))
        } else {
            if self.start_threshold == self.finish_threshold {
                // The tall door calls Unity Slerp with two zero vectors at this boundary.
                // No original runtime sample confirms its result.
                return Err(MotionError::DegenerateArcBoundary);
            }
            let u = (t - self.start_threshold) / (self.finish_threshold - self.start_threshold);
            Ok(add(
                self.center,
                slerp(
                    sub(self.start, self.center),
                    sub(self.finish, self.center),
                    u,
                )?,
            ))
        }
    }

    fn evaluate(&self, sample: &Sample) -> Result<Poses, MotionError> {
        let state = sample.pose;
        if !state.is_finite()
            || !(0.0..=1.0).contains(&state)
            || !sample.holder.is_finite()
            || !(0.0..=1.0).contains(&sample.holder)
        {
            return Err(MotionError::InvalidInput);
        }
        let mut positions = [[0.0; 3]; 6];
        for (i, offset) in self.offsets.iter().enumerate() {
            positions[i] = self.point(state * (1.0 - self.offsets[5]) + offset)?;
        }
        let mut segments = self.rest;
        for (i, position) in positions.into_iter().enumerate() {
            if i == 0 {
                for (j, row) in segments[i].0.iter_mut().enumerate() {
                    row[3] = position[j];
                }
            } else {
                let forward = unit(sub(position, positions[i - 1]))?;
                let right = unit(cross(self.rotation_axis, forward))?;
                let up = cross(forward, right);
                segments[i] = Affine(std::array::from_fn(|j| {
                    [right[j], up[j], forward[j], position[j]]
                }));
            }
        }
        let front_motion =
            segments[5].then(&self.rest[5].inverse().ok_or(MotionError::InvalidInput)?);
        let initial = q_normalized(self.holder.rotation);
        let final_rotation = q_normalized(self.holder_final);
        let rotation = q_mul(
            initial,
            q_slerp_identity(q_mul(q_conj(initial), final_rotation), sample.holder),
        );
        let holder = Affine::from_pose(front_motion.point(self.holder.position), rotation);
        Ok(Poses { segments, holder })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;
    use sha2::{Digest, Sha256};
    use sl_mapgen::data::KeyframeData;

    fn curve(end: f32, value: f32) -> AnimationCurveData {
        let key = |time, value| KeyframeData {
            time,
            value,
            in_slope: value / end,
            out_slope: value / end,
            weighted_mode: 0,
            in_weight: 0.0,
            out_weight: 0.0,
        };
        let mut first = key(0.0, 0.0);
        first.in_slope = value / end;
        first.out_slope = value / end;
        AnimationCurveData {
            keys: vec![first, key(end, value)],
            pre_infinity: 2,
            post_infinity: 2,
        }
    }

    fn approx(actual: f32, expected: f32) {
        assert!((actual - expected).abs() < 2e-5, "{actual} != {expected}");
    }
    fn coordinate(actual: Vec3, expected: Vec3) {
        for i in 0..3 {
            approx(actual[i], expected[i]);
        }
    }

    #[test]
    fn pb2_roller_playback_current_target_and_pry_order() {
        let open = curve(1.0, 0.5);
        let close = curve(1.0, 1.0);
        let pry = curve(5.0, 1.0);
        let authority = curve(5.0, 1.0);
        let holder = curve(1.0, 1.0);
        let curves = Curves::new(&open, &close, &pry, &authority, &holder).unwrap();
        let mut state = Playback::new(false, 5.0, 5.0).unwrap();
        assert!(state.advance(&curves, 0.1).unwrap().is_none());
        state.set_target(true);
        let s = state.advance(&curves, 2.0).unwrap().unwrap();
        approx(s.exact, 0.4);
        approx(s.pose, 0.4);
        state.set_target(true);
        let s = state.advance(&curves, 2.5).unwrap().unwrap();
        approx(s.exact, 0.9);
        approx(s.pose, 0.9);
        let s = state.advance(&curves, 0.5).unwrap().unwrap();
        approx(s.exact, 1.0);
        approx(s.pose, 0.5);
        assert!(state.advance(&curves, 0.1).unwrap().is_none());
        state.set_target(false);
        let s = state.advance(&curves, 1.0).unwrap().unwrap();
        approx(s.exact, 0.8);
        approx(s.pose, 0.4);
        state.set_target(true);
        let s = state.advance(&curves, 1.0).unwrap().unwrap();
        approx(s.exact, 0.2);
        approx(s.pose, 0.1);
        state.set_target(false);
        let s = state.advance(&curves, 5.0).unwrap().unwrap();
        approx(s.exact, 0.0);
        approx(s.pose, 0.0);
        state.trigger_pry(&curves, true);
        let s = state.advance(&curves, 2.0).unwrap().unwrap();
        approx(s.pose, 0.0);
        state.trigger_pry(&curves, false);
        let s = state.advance(&curves, 1.0).unwrap().unwrap();
        approx(s.pose, 0.4);
        let s = state.advance(&curves, 2.0).unwrap().unwrap();
        approx(s.pose, 0.6);
        let s = state.advance(&curves, 0.0).unwrap().unwrap();
        approx(s.pose, 0.0);
        assert!(state.advance(&curves, 0.1).unwrap().is_none());
        assert!(matches!(
            state.advance(&curves, f32::NAN),
            Err(MotionError::InvalidInput)
        ));
    }

    fn pose(position: Vec3) -> RestPose {
        RestPose {
            position,
            rotation: [0.0, 0.0, 0.0, 1.0],
        }
    }

    #[test]
    fn pb2_roller_signed_offset_and_degenerate_boundary() {
        let segments = [
            pose([0.0, -0.5, 0.0]),
            pose([0.0, 0.0, 0.0]),
            pose([0.0, 0.5, 0.0]),
            pose([0.0, 1.0, 0.0]),
            pose([0.0, 1.5, 0.0]),
            pose([0.0, 2.0, 0.0]),
        ];
        let regular = Geometry::new(
            [[0.0; 3], [0.0, 3.0, 0.0], [0.0, 4.0, 1.0], [0.0, 4.0, 3.0]],
            [1.0, 0.0, 0.0],
            segments,
            pose([0.0, 2.0, 0.0]),
            [0.0, 0.0, 0.0, 1.0],
        )
        .unwrap();
        let sample = |pose| Sample {
            exact: pose,
            pose,
            holder: 0.0,
        };
        let initial = regular.evaluate(&sample(0.0)).unwrap();
        coordinate(initial.segments[0].point([0.0; 3]), [0.0, -0.5, 0.0]);
        coordinate(initial.segments[1].point([0.0; 3]), [0.0; 3]);
        coordinate(initial.segments[0].vector([0.0, 0.0, 1.0]), [0.0, 0.0, 1.0]);
        coordinate(initial.segments[1].vector([0.0, 0.0, 1.0]), [0.0, 1.0, 0.0]);
        coordinate(initial.segments[1].vector([0.0, 1.0, 0.0]), [1.0, 0.0, 0.0]);
        let open = regular.evaluate(&sample(1.0)).unwrap();
        coordinate(open.segments[5].point([0.0; 3]), [0.0, 4.0, 3.0]);
        coordinate(open.holder.point([0.0; 3]), [0.0, 4.0, 3.0]);
        let tall = Geometry::new(
            [[0.0; 3], [0.0, 5.0, 0.0], [0.0, 5.0, 0.0], [0.0, 5.0, 0.0]],
            [1.0, 0.0, 0.0],
            segments,
            pose([0.0, 2.0, 0.0]),
            [0.0, 0.0, 0.0, 1.0],
        )
        .unwrap();
        let half = tall.evaluate(&sample(0.5)).unwrap();
        coordinate(half.segments[5].point([0.0; 3]), [0.0, 3.5, 0.0]);
        assert!(matches!(
            tall.evaluate(&sample(1.0)),
            Err(MotionError::DegenerateArcBoundary)
        ));
        for bad in [f32::NAN, -0.1, 1.1] {
            assert!(matches!(
                regular.evaluate(&sample(bad)),
                Err(MotionError::InvalidInput)
            ));
        }
    }

    #[derive(Deserialize)]
    struct Relative {
        local_position: Vec3,
        local_rotation: [f32; 4],
    }
    #[derive(Deserialize)]
    struct Transform {
        identity_root_relative: Relative,
    }
    impl Transform {
        fn pose(&self) -> RestPose {
            RestPose {
                position: self.identity_root_relative.local_position,
                rotation: self.identity_root_relative.local_rotation,
            }
        }
    }
    #[derive(Deserialize)]
    struct Points {
        #[serde(rename = "_bottomRefPoint")]
        bottom: Transform,
        #[serde(rename = "_startTurnRefPoint")]
        start: Transform,
        #[serde(rename = "_finishTurnRefPoint")]
        finish: Transform,
        #[serde(rename = "_endpointRefPoint")]
        end: Transform,
        #[serde(rename = "_holderRoot")]
        holder: Transform,
        #[serde(rename = "_holderFinalRotationRefPoint")]
        holder_final: Transform,
    }
    #[derive(Deserialize)]
    struct FixtureCurves {
        #[serde(rename = "_openAnimation")]
        open: AnimationCurveData,
        #[serde(rename = "_closeAnimation")]
        close: AnimationCurveData,
        #[serde(rename = "_pryAnimation")]
        pry: AnimationCurveData,
        #[serde(rename = "_pryAuthorityOverTime")]
        authority: AnimationCurveData,
        #[serde(rename = "_holderRotationOverState")]
        holder: AnimationCurveData,
    }
    #[derive(Deserialize)]
    struct Timing {
        #[serde(rename = "<ToggleOnDuration>k__BackingField")]
        on: f32,
        #[serde(rename = "<ToggleOffDuration>k__BackingField")]
        off: f32,
        #[serde(rename = "<DefaultValue>k__BackingField")]
        default: u8,
    }
    #[derive(Deserialize)]
    struct Row {
        source_key: String,
        timing: Timing,
        door_pry_duration: f32,
        segments: [Transform; 6],
        points: Points,
        curves: FixtureCurves,
    }
    #[derive(Deserialize)]
    struct Artifact {
        rows: Vec<Row>,
    }

    #[test]
    #[ignore = "requires explicitly pinned private PB2 roller authored fixture"]
    fn pb2_roller_authored_curves_and_geometry() {
        let file = std::env::var_os("SLRUSTED_PB2_ROLLER_FIXTURE")
            .expect("explicit PB2 roller fixture required");
        let bytes = std::fs::read(file).expect("PB2 roller fixture");
        assert_eq!(
            format!("{:x}", Sha256::digest(&bytes)),
            "aca61e66049250770e9f3ac3aaa5541978ea3d2d94446dd0ff77d7bd0f85396d"
        );
        let artifact: Artifact = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(artifact.rows.len(), 7);
        for row in &artifact.rows {
            assert_eq!(
                (
                    row.timing.on,
                    row.timing.off,
                    row.timing.default,
                    row.door_pry_duration
                ),
                (5.0, 5.0, 0, 2.0)
            );
            let c = &row.curves;
            let curves = Curves::new(&c.open, &c.close, &c.pry, &c.authority, &c.holder).unwrap();
            approx(curves.pry_duration, 5.0);
            approx(curves.close.evaluate(0.5), 0.69971973);
            approx(curves.open.evaluate(0.5), 0.33865562);
            approx(curves.holder.evaluate(1.0), 0.87402785);
            let mut playback = Playback::new(false, row.timing.on, row.timing.off).unwrap();
            playback.set_target(true);
            playback.trigger_pry(&curves, true);
            playback.advance(&curves, 1.0).unwrap();
            let at_one = playback.advance(&curves, 0.0).unwrap().unwrap();
            approx(at_one.pose, 0.548446);
            playback.advance(&curves, 1.0).unwrap();
            let at_two = playback.advance(&curves, 0.0).unwrap().unwrap();
            approx(at_two.pose, 0.617153);
            playback.advance(&curves, 1.0).unwrap();
            let at_three = playback.advance(&curves, 0.0).unwrap().unwrap();
            approx(at_three.pose, 0.862203);
            let p = &row.points;
            let geometry = Geometry::new(
                [
                    p.bottom.pose().position,
                    p.start.pose().position,
                    p.finish.pose().position,
                    p.end.pose().position,
                ],
                q_rotate(p.start.pose().rotation, [0.0, 0.0, 1.0]),
                std::array::from_fn(|i| row.segments[i].pose()),
                p.holder.pose(),
                p.holder_final.pose().rotation,
            )
            .unwrap();
            let sample = |pose| Sample {
                exact: pose,
                pose,
                holder: curves.holder.evaluate(pose).clamp(0.0, 1.0),
            };
            let initial = geometry.evaluate(&sample(0.0)).unwrap();
            for i in 0..6 {
                coordinate(
                    initial.segments[i].point([0.0; 3]),
                    row.segments[i].pose().position,
                );
            }
            let half = geometry.evaluate(&sample(0.5)).unwrap();
            if row.source_key == "sharedassets2.assets:420988" {
                approx(geometry.start_threshold, 1.0);
                approx(geometry.finish_threshold, 1.0);
                approx(geometry.offsets[0], -0.14085302);
                approx(half.segments[1].point([0.0; 3])[1], 2.491558);
                approx(half.segments[5].point([0.0; 3])[1], 5.814980);
                assert!(matches!(
                    geometry.evaluate(&sample(1.0)),
                    Err(MotionError::DegenerateArcBoundary)
                ));
            } else {
                approx(geometry.start_threshold, 0.41243239);
                approx(geometry.finish_threshold, 0.57445083);
                approx(geometry.offsets[0], -0.12235741);
                coordinate(half.segments[1].point([0.0; 3]), [0.0, 2.968058, 0.006131]);
                coordinate(half.segments[5].point([0.0; 3]), [0.0, 4.694, -1.87348]);
                coordinate(
                    geometry.evaluate(&sample(1.0)).unwrap().segments[5].point([0.0; 3]),
                    p.end.pose().position,
                );
            }
        }
    }
}
