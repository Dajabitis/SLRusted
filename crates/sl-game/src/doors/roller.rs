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

// The measured RollerBoxCollider retains the authored size. Its ray/bounds and
// ClosestPoint paths have distinct centres under the exterior parent shear.
struct RollerBoxGeometry {
    ray_bounds: Affine,
    closest_center: Vec3,
    rotation: [f32; 4],
    half_extents: Vec3,
}

fn rotation_frame_scale(transform: &Affine, rotation: [f32; 4]) -> Result<Vec3, MotionError> {
    let norm = rotation.iter().map(|x| x * x).sum::<f32>();
    let determinant = transform.determinant();
    // Measured quaternion norm² deviations were below 3.2e-7. Normalise
    // only near-unit input; no inferred support for arbitrary matrices.
    if !norm.is_finite()
        || (norm - 1.0).abs() > 1e-5
        || !determinant.is_finite()
        || determinant <= 0.0
        || transform.0.iter().flatten().any(|v| !v.is_finite())
        || transform.inverse().is_none()
    {
        return Err(MotionError::InvalidInput);
    }
    let frame = Affine::from_pose([0.0; 3], q_conj(q_normalized(rotation)));
    let residual = frame.then(transform);
    let scale = std::array::from_fn(|axis| residual.0[axis][axis]);
    // Only the measured positive-scale hierarchy is supported here.
    if scale.iter().any(|v| !v.is_finite() || *v <= 1e-6) {
        return Err(MotionError::InvalidInput);
    }
    Ok(scale)
}

impl RollerBoxGeometry {
    fn new(
        rest: &Affine,
        rest_rotation: [f32; 4],
        current: &Affine,
        current_rotation: [f32; 4],
        local_center: Vec3,
        local_size: Vec3,
    ) -> Result<Self, MotionError> {
        if local_center.iter().any(|v| !v.is_finite())
            || local_size.iter().any(|v| !v.is_finite() || *v <= 1e-6)
        {
            return Err(MotionError::InvalidInput);
        }
        let rest_scale = rotation_frame_scale(rest, rest_rotation)?;
        let current_scale = rotation_frame_scale(current, current_rotation)?;
        let size = std::array::from_fn(|axis| rest_scale[axis] * local_size[axis]);
        let rotation = q_normalized(current_rotation);
        let ray_center = current.point(local_center);
        let scaled_center = std::array::from_fn(|axis| current_scale[axis] * local_center[axis]);
        let closest_center = add(current.point([0.0; 3]), q_rotate(rotation, scaled_center));
        let ray_bounds = Affine::from_pose(ray_center, rotation).then(&Affine::scaling(size));
        if ray_bounds.0.iter().flatten().any(|v| !v.is_finite())
            || ray_bounds.inverse().is_none()
            || closest_center.iter().any(|v| !v.is_finite())
        {
            return Err(MotionError::InvalidInput);
        }
        Ok(Self {
            ray_bounds,
            closest_center,
            rotation,
            half_extents: scale(size, 0.5),
        })
    }

    fn closest_point(&self, point: Vec3) -> Result<Vec3, MotionError> {
        if point.iter().any(|v| !v.is_finite()) {
            return Err(MotionError::InvalidInput);
        }
        let local = q_rotate(q_conj(self.rotation), sub(point, self.closest_center));
        let clamped = std::array::from_fn(|axis| {
            local[axis].clamp(-self.half_extents[axis], self.half_extents[axis])
        });
        let result = add(self.closest_center, q_rotate(self.rotation, clamped));
        if result.iter().any(|v| !v.is_finite()) {
            return Err(MotionError::InvalidInput);
        }
        Ok(result)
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
                // Exact Unity 6000.4.11f1 zero-vector Slerp returns zero.
                if self.start == self.center && self.finish == self.center {
                    return Ok(self.center);
                }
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
        coordinate(
            tall.evaluate(&sample(1.0)).unwrap().segments[5].point([0.0; 3]),
            [0.0, 5.0, 0.0],
        );
        coordinate(
            tall.evaluate(&sample(f32::from_bits(0x3f7fffff)))
                .unwrap()
                .segments[5]
                .point([0.0; 3]),
            [0.0, 5.0, 0.0],
        );
        assert!(matches!(
            tall.evaluate(&sample(f32::from_bits(0x3f800001))),
            Err(MotionError::InvalidInput)
        ));
        let unsupported = Geometry::new(
            [[0.0; 3], [0.0, 5.0, 0.0], [0.0, 5.1, 0.0], [0.0, 5.1, 0.0]],
            [1.0, 0.0, 0.0],
            segments,
            pose([0.0, 2.0, 0.0]),
            [0.0, 0.0, 0.0, 1.0],
        )
        .unwrap();
        assert!(matches!(
            unsupported.evaluate(&sample(1.0)),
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
    struct LocalTrs {
        position: Vec3,
        rotation: [f32; 4],
        scale: Vec3,
    }
    #[derive(Deserialize)]
    struct Transform {
        path: String,
        hierarchy_local_trs: Vec<LocalTrs>,
        identity_root_relative: Relative,
    }
    impl Transform {
        fn pose(&self) -> RestPose {
            RestPose {
                position: self.identity_root_relative.local_position,
                rotation: self.identity_root_relative.local_rotation,
            }
        }
        fn placed_pose(&self) -> RestPose {
            let mut transform = Affine::IDENTITY;
            let mut rotation = [0.0, 0.0, 0.0, 1.0];
            for node in &self.hierarchy_local_trs {
                transform = transform
                    .then(&Affine::from_pose(
                        node.position,
                        q_normalized(node.rotation),
                    ))
                    .then(&Affine::scaling(node.scale));
                rotation = q_normalized(q_mul(rotation, node.rotation));
            }
            RestPose {
                position: transform.point([0.0; 3]),
                rotation,
            }
        }
        fn uniform_chain(&self) -> bool {
            self.hierarchy_local_trs.iter().all(|n| {
                (n.scale[0] - n.scale[1]).abs() < 1e-5 && (n.scale[0] - n.scale[2]).abs() < 1e-5
            })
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
    struct Join {
        collider_index: usize,
        path: String,
        exact_owner: bool,
    }
    #[derive(Deserialize)]
    struct Row {
        source_key: String,
        identity_path: String,
        collider_descendant_joins: Vec<Join>,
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
            approx(curves.close.evaluate(0.5), 0.69971973_f64 as f32);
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
                approx(half.segments[5].point([0.0; 3])[1], 5.814980_f64 as f32);
                coordinate(
                    geometry.evaluate(&sample(1.0)).unwrap().segments[5].point([0.0; 3]),
                    p.end.pose().position,
                );
            } else {
                approx(geometry.start_threshold, 0.41243239_f64 as f32);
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

    #[test]
    #[ignore = "requires pinned Unity 6000.4.11f1 editor measurement and PB2 authored fixture"]
    fn pb2_roller_tall_editor_endpoint() {
        let read = |key, digest| {
            let path = std::env::var_os(key).expect("explicit private fixture required");
            let bytes = std::fs::read(path).expect("private fixture");
            assert_eq!(format!("{:x}", Sha256::digest(&bytes)), digest);
            bytes
        };
        let authored = read(
            "SLRUSTED_PB2_ROLLER_FIXTURE",
            "aca61e66049250770e9f3ac3aaa5541978ea3d2d94446dd0ff77d7bd0f85396d",
        );
        let measurement = read(
            "SLRUSTED_PB2_ROLLER_EDITOR_MEASUREMENT",
            "648afbff3ee8846949bdc232bd492b5a593dce0099b4b1b7b83fb3e14b9418db",
        );
        let artifact: Artifact = serde_json::from_slice(&authored).unwrap();
        let records: Vec<serde_json::Value> = std::str::from_utf8(&measurement)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(records.len(), 5272);
        assert!(records.iter().all(|r| r["version"] == "6000.4.11f1"));
        assert_eq!(records.last().unwrap()["kind"], "complete");
        let zero: Vec<_> = records
            .iter()
            .filter(|r| {
                r["kind"] == "slerp" && r["label"].as_str().unwrap().starts_with("zero_zero:")
            })
            .collect();
        assert_eq!(zero.len(), 3);
        for (r, t) in zero.into_iter().zip(["00000000", "3F000000", "3F800000"]) {
            assert_eq!(
                r["bits"],
                serde_json::json!([t, "00000000", "00000000", "00000000"])
            );
        }
        let equal = records
            .iter()
            .find(|r| r["kind"] == "inverse_lerp")
            .unwrap();
        assert_eq!(
            equal["bits"],
            serde_json::json!(["3F800000", "3F800000", "3F800000", "00000000"])
        );
        let row = artifact
            .rows
            .iter()
            .find(|r| r.source_key == "sharedassets2.assets:420988")
            .unwrap();
        let p = &row.points;
        let geometry = Geometry::new(
            [
                p.bottom.placed_pose().position,
                p.start.placed_pose().position,
                p.finish.placed_pose().position,
                p.end.placed_pose().position,
            ],
            q_rotate(p.start.placed_pose().rotation, [0.0, 0.0, 1.0]),
            std::array::from_fn(|i| row.segments[i].placed_pose()),
            p.holder.placed_pose(),
            p.holder_final.placed_pose().rotation,
        )
        .unwrap();
        assert_eq!(
            (geometry.start_threshold, geometry.finish_threshold),
            (1.0, 1.0)
        );
        assert_eq!(geometry.start, geometry.center);
        assert_eq!(geometry.finish, geometry.center);
        for (phase, state) in [("sample1", f32::from_bits(0x3f7fffff)), ("sample2", 1.0)] {
            let poses = geometry
                .evaluate(&Sample {
                    exact: state,
                    pose: state,
                    holder: 0.0,
                })
                .unwrap();
            for i in 0..6 {
                let expected: Vec<_> = records
                    .iter()
                    .filter(|r| {
                        r["kind"] == "segment"
                            && r["row"] == "420988"
                            && r["phase"] == phase
                            && r["index"].as_u64() == Some(i as u64)
                    })
                    .collect();
                assert_eq!(expected.len(), 1);
                let expected = expected[0];
                assert_eq!(expected["finite"], true);
                if i == 5 {
                    assert!(expected["label"].as_str().unwrap().starts_with("arc:"));
                    assert_eq!(expected["bits"][1], "3F800000");
                }
                let expected_position: Vec3 = std::array::from_fn(|axis| {
                    f32::from_bits(
                        u32::from_str_radix(expected["bits"][axis + 2].as_str().unwrap(), 16)
                            .unwrap(),
                    )
                });
                let actual = poses.segments[i].point([0.0; 3]);
                for axis in 0..3 {
                    assert!((actual[axis] - expected_position[axis]).abs() < 2e-4);
                }
            }
        }
    }

    #[test]
    fn pb2_roller_box_rejects_unmeasured_or_invalid_scale() {
        let rotation = [0.0, 0.0, 0.0, 1.0];
        let rest = Affine::IDENTITY;
        let make = |current: &Affine, q, size| {
            RollerBoxGeometry::new(&rest, rotation, current, q, [0.0; 3], size)
        };
        for invalid in [
            Affine::scaling([0.0, 1.0, 1.0]),
            Affine::scaling([-1.0, 1.0, 1.0]),
            Affine::scaling([-1.0, -1.0, 1.0]),
            Affine::scaling([f32::NAN, 1.0, 1.0]),
            // Positive diagonal entries alone do not rule out a mirror.
            Affine([
                [1.0, 2.0, 0.0, 0.0],
                [2.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
            ]),
        ] {
            assert!(matches!(
                make(&invalid, rotation, [1.0; 3]),
                Err(MotionError::InvalidInput)
            ));
        }
        assert!(matches!(
            make(&rest, [0.0; 4], [1.0; 3]),
            Err(MotionError::InvalidInput)
        ));
        assert!(matches!(
            make(&rest, rotation, [1.0, 0.0, 1.0]),
            Err(MotionError::InvalidInput)
        ));
        assert!(matches!(
            make(&rest, [0.0, 0.0, 0.0, 2.0], [1.0; 3]),
            Err(MotionError::InvalidInput)
        ));
        // A positive determinant and a small shear in the measured cohort
        // must not collapse the two query-specific centres into one.
        let shear = Affine([
            [1.0, 0.01, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
        ]);
        let sheared =
            RollerBoxGeometry::new(&rest, rotation, &shear, rotation, [0.0, 0.5, 0.0], [1.0; 3])
                .unwrap();
        coordinate(sheared.ray_bounds.point([0.0; 3]), [0.005, 0.5, 0.0]);
        coordinate(sheared.closest_center, [0.0, 0.5, 0.0]);
        let valid = make(&rest, rotation, [1.0; 3]).unwrap();
        coordinate(
            valid.closest_point([0.1, 0.2, 0.3]).unwrap(),
            [0.1, 0.2, 0.3],
        );
        assert!(matches!(
            valid.closest_point([f32::NAN, 0.0, 0.0]),
            Err(MotionError::InvalidInput)
        ));
    }

    #[test]
    #[ignore = "requires pinned Unity 6000.4.11f1 editor primitive measurement"]
    fn pb2_roller_box_editor_query_differential() {
        use sl_physics::math::Aabb;
        use sl_physics::{Layers, PhysicsWorld, Shape};
        use std::collections::BTreeMap;
        #[derive(Deserialize)]
        struct Record {
            kind: String,
            row: String,
            phase: String,
            index: i32,
            version: String,
            bits: Vec<String>,
            finite: bool,
        }
        impl Record {
            fn numbers(&self) -> Vec<f32> {
                self.bits
                    .iter()
                    .map(|bits| f32::from_bits(u32::from_str_radix(bits, 16).unwrap()))
                    .collect()
            }
        }
        let path = std::env::var_os("SLRUSTED_PB2_ROLLER_EDITOR_MEASUREMENT")
            .expect("explicit editor fixture required");
        let bytes = std::fs::read(path).expect("PB2 editor measurement");
        assert_eq!(
            format!("{:x}", Sha256::digest(&bytes)),
            "648afbff3ee8846949bdc232bd492b5a593dce0099b4b1b7b83fb3e14b9418db"
        );
        let records: Vec<Record> = std::str::from_utf8(&bytes)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(records.len(), 5272);
        assert_eq!(records.last().unwrap().kind, "complete");
        assert!(
            records
                .iter()
                .all(|r| r.version == "6000.4.11f1" && r.finite)
        );
        assert!(!records.iter().any(|r| r.kind == "box_query_miss"));
        let mut poses = BTreeMap::new();
        let mut queries = BTreeMap::<_, Vec<&Record>>::new();
        for record in &records {
            let key = (record.row.as_str(), record.phase.as_str(), record.index);
            if record.kind == "box_pose" {
                assert!(poses.insert(key, record.numbers()).is_none());
            } else if record.kind == "box_query" {
                queries.entry(key).or_default().push(record);
            }
        }
        assert_eq!((poses.len(), queries.len()), (259, 259));
        let vector =
            |values: &[f32], start| -> Vec3 { values[start..start + 3].try_into().unwrap() };
        let rotation = |values: &[f32]| -> [f32; 4] { values[13..17].try_into().unwrap() };
        let matrix = |values: &[f32]| Affine::from_rows(&values[20..32].try_into().unwrap());
        const POSITION_TOLERANCE_M: f32 = 2e-5;
        const NORMAL_TOLERANCE: f32 = 2e-6;
        let near_vec = |a: Vec3, b: Vec3| {
            assert!(length(sub(a, b)) <= POSITION_TOLERANCE_M, "{a:?} != {b:?}");
        };
        let near_scale = |a: Vec3, b: Vec3| {
            assert!(length(sub(a, b)) <= NORMAL_TOLERANCE, "{a:?} != {b:?}");
        };
        let mut compared = 0;
        let mut distinct_exteriors = std::collections::BTreeSet::new();
        for (&(row, phase, index), current) in &poses {
            assert_eq!(current.len(), 47);
            let rest = &poses[&(row, "authored", index)];
            assert!(
                current[32..38]
                    .iter()
                    .zip(&rest[32..38])
                    .all(|(a, b)| a.to_bits() == b.to_bits()),
                "authored collider center/size raw bits changed"
            );
            let rest_matrix = matrix(rest);
            let current_matrix = matrix(current);
            let rest_rotation = rotation(rest);
            let current_rotation = rotation(current);
            near_scale(
                rotation_frame_scale(&rest_matrix, rest_rotation).unwrap(),
                vector(rest, 17),
            );
            near_scale(
                rotation_frame_scale(&current_matrix, current_rotation).unwrap(),
                vector(current, 17),
            );
            let geometry = RollerBoxGeometry::new(
                &rest_matrix,
                rest_rotation,
                &current_matrix,
                current_rotation,
                vector(current, 32),
                vector(current, 35),
            )
            .unwrap();
            let center = geometry.ray_bounds.point([0.0; 3]);
            let closest_center = geometry.closest_center;
            near_vec(center, vector(current, 38));
            near_vec(center, vector(current, 41));
            let extents = vector(current, 44);
            let bounds = Aabb {
                min: [-0.5; 3],
                max: [0.5; 3],
            }
            .transformed(&geometry.ray_bounds);
            near_vec(bounds.min, sub(center, extents));
            near_vec(bounds.max, add(center, extents));
            if matches!(row, "405657" | "408435")
                && phase == "sample1"
                && length(sub(center, closest_center)) > 0.002
            {
                distinct_exteriors.insert(row);
            }
            // Single exact shape: no room/neighbor hit can satisfy a collider-specific native query.
            let world = PhysicsWorld::new(
                Layers {
                    names: vec!["Default".into()],
                    collision_matrix: vec![1],
                },
                vec![],
                vec![(Shape::Box, geometry.ray_bounds, 0, false, 1, 0)],
            );
            let query = &queries[&(row, phase, index)];
            assert_eq!(query.len(), 18);
            for record in query {
                let m = record.numbers();
                assert_eq!(m.len(), 18);
                assert_eq!(m[7], 1.0);
                let origin = vector(&m, 0);
                let direction = vector(&m, 3);
                let hit = world
                    .raycast(origin, direction, m[6], 1u32)
                    .expect("native ray hit");
                assert_eq!(hit.instance, 0);
                assert!(
                    (hit.distance - m[14]).abs() <= POSITION_TOLERANCE_M,
                    "distance {} != {} for {row}/{phase}/{index}",
                    hit.distance,
                    m[14]
                );
                near_vec(hit.point, vector(&m, 8));
                assert!(
                    length(sub(hit.normal, vector(&m, 11))) <= NORMAL_TOLERANCE,
                    "normal {:?} != {:?} for {row}/{phase}/{index}",
                    hit.normal,
                    vector(&m, 11)
                );
                near_vec(geometry.closest_point(origin).unwrap(), vector(&m, 15));
                // Rust-only controls: these rays were not captured in Unity.
                assert!(
                    world
                        .raycast(origin, scale(direction, -1.0), m[6], 1u32)
                        .is_none()
                );
                assert!(world.raycast(origin, direction, m[6], 0u32).is_none());
                compared += 1;
            }
            // Existing Rust box raycast is front-face only; inside origin is a local negative control.
            assert!(world.raycast(center, [1.0, 0.0, 0.0], 10.0, 1u32).is_none());
            near_vec(
                geometry.closest_point(closest_center).unwrap(),
                closest_center,
            );
        }
        assert_eq!(compared, 4662);
        assert_eq!(
            distinct_exteriors,
            ["405657", "408435"].into_iter().collect()
        );
    }

    #[test]
    #[ignore = "requires explicitly pinned private PB2 roller, geometry and auxiliary fixtures"]
    fn pb2_roller_placed_geometry_and_static_queries() {
        use sl_physics::data::{ColliderFile, ShapeData, WorldBuilder, box_transform};
        use sl_physics::{Filter, PanelMotion};

        let read = |key, digest| {
            let path = std::env::var_os(key).expect("explicit private PB2 fixture required");
            let bytes = std::fs::read(path).expect("PB2 fixture");
            assert_eq!(format!("{:x}", Sha256::digest(&bytes)), digest);
            bytes
        };
        let authored = read(
            "SLRUSTED_PB2_ROLLER_FIXTURE",
            "aca61e66049250770e9f3ac3aaa5541978ea3d2d94446dd0ff77d7bd0f85396d",
        );
        let colliders = read(
            "SLRUSTED_PB2_COLLIDERS_FIXTURE",
            "eec0c81657dafe40b1b9aad9f2ca93badf0f2894a26bb1190f6c62d13862ab8a",
        );
        let auxiliary = read(
            "SLRUSTED_PB2_ROLLER_AUX_FIXTURE",
            "20514862c44a8d75636149af78bf7bf077fa4a2067481f3d39198ab9034b8628",
        );
        let authored: Artifact = serde_json::from_slice(&authored).unwrap();
        let colliders: ColliderFile = serde_json::from_slice(&colliders).unwrap();
        let auxiliary: serde_json::Value = serde_json::from_slice(&auxiliary).unwrap();
        let auxiliary = auxiliary["rows"].as_array().unwrap();
        assert_eq!(auxiliary.len(), 14);
        assert_eq!(authored.rows.len(), 7);
        let room = "room:sharedassets2.assets:391249";
        let room_colliders = &colliders.prefabs[room];
        assert_eq!(room_colliders.len(), 3506);
        let mut query_rows = 0;
        let mut position_only_rows = 0;
        let near = |a: f32, b: f32| assert!((a - b).abs() < 2e-4, "{a} != {b}");
        let near_point = |a: Vec3, b: Vec3| {
            for i in 0..3 {
                near(a[i], b[i]);
            }
        };
        let near_affine = |a: &Affine, b: &Affine| {
            for i in 0..3 {
                for j in 0..4 {
                    near(a.0[i][j], b.0[i][j]);
                }
            }
        };
        for row in &authored.rows {
            // Expectations are independent local arithmetic on the authenticated full authored TRS chain.
            let (first, uniform, thresholds, half_first, half_last, open_last) =
                match row.source_key.as_str() {
                    "sharedassets2.assets:391583" => (
                        3241,
                        true,
                        [0.41243239_f64 as f32, 0.57445083],
                        [-5.28, 3.857058, -15.804869],
                        [-5.28, 5.583, -17.68448],
                        [-5.28, 5.582999, -19.696],
                    ),
                    "sharedassets2.assets:396696" => (
                        3248,
                        true,
                        [0.41243239_f64 as f32, 0.57445083],
                        [-10.51, 3.857058, -15.804869],
                        [-10.51, 5.583, -17.68448],
                        [-10.51, 5.582999, -19.696],
                    ),
                    "sharedassets2.assets:402302" => (
                        391,
                        false,
                        [0.41243239_f64 as f32, 0.57445083],
                        [-18.424001, 4.750614, 10.720918],
                        [-18.424, 6.041618, 12.126867],
                        [-18.423999_f64 as f32, 6.041618, 13.631484],
                    ),
                    "sharedassets2.assets:405657" => (
                        828,
                        false,
                        [0.40826929_f64 as f32, 0.57143567_f64 as f32],
                        [-28.549197, 3.245593, -3.968015],
                        [-27.166851, 4.467838, -3.968014],
                        [-25.683965, 4.467838, -3.968014],
                    ),
                    "sharedassets2.assets:408435" => (
                        835,
                        false,
                        [0.40826926, 0.57143566],
                        [-35.190682_f64 as f32, 3.245592, 2.565472],
                        [-35.190682_f64 as f32, 4.467837, 3.947818],
                        [-35.190681_f64 as f32, 4.467837, 5.430704],
                    ),
                    "sharedassets2.assets:418584" => (
                        821,
                        false,
                        [0.41243242, 0.57445084],
                        [-6.772197, 4.767899, 5.536976],
                        [-5.388146, 6.038796, 5.536977],
                        [-3.906965, 6.038795, 5.536977],
                    ),
                    "sharedassets2.assets:420988" => (
                        3255,
                        true,
                        [1.0, 1.0],
                        [-4.864, -0.052442, -26.974131_f64 as f32],
                        [-4.864, 3.27098, -26.974131_f64 as f32],
                        [-4.864, 4.80599976_f64 as f32, -26.97413],
                    ),
                    other => panic!("unexpected PB2 garage door {other}"),
                };
            assert_eq!(row.segments.iter().all(Transform::uniform_chain), uniform);
            let owns = |c: &sl_physics::data::ColliderData| {
                c.identity_source.as_deref() == Some(row.source_key.as_str())
                    && c.identity.as_deref() == Some(row.identity_path.as_str())
            };
            let owner: Vec<_> = room_colliders
                .iter()
                .enumerate()
                .filter(|(_, c)| owns(c))
                .collect();
            assert_eq!(
                owner.iter().map(|(i, _)| *i).collect::<Vec<_>>(),
                (first..first + 7).collect::<Vec<_>>()
            );
            assert_eq!(row.collider_descendant_joins.len(), 5);
            let moving = |path: &str| row.segments[1..].iter().any(|segment| segment.path == path);
            for (i, c) in &owner {
                assert!(!c.trigger && matches!(c.shape, ShapeData::Box { .. }));
                let expected_moving = *i < first + 5;
                assert_eq!(moving(&c.path), expected_moving);
                assert_eq!(
                    colliders.layers[usize::from(c.layer)],
                    if expected_moving {
                        "Door"
                    } else {
                        "InteractableNoPlayerCollision"
                    }
                );
                if expected_moving {
                    let join = row
                        .collider_descendant_joins
                        .iter()
                        .find(|j| j.collider_index == *i)
                        .expect("moving path join");
                    assert!(join.exact_owner);
                    assert_eq!(join.path, c.path);
                }
            }
            for path in [&row.segments[0].path, &row.points.holder.path] {
                let rows: Vec<_> = auxiliary
                    .iter()
                    .filter(|a| {
                        a["door_source"].as_str() == Some(row.source_key.as_str())
                            && a["root_path"].as_str() == Some(path.as_str())
                    })
                    .collect();
                assert_eq!(rows.len(), 1);
                assert!(rows[0]["colliders"].as_array().unwrap().is_empty());
            }
            let p = &row.points;
            let geometry = Geometry::new(
                [
                    p.bottom.placed_pose().position,
                    p.start.placed_pose().position,
                    p.finish.placed_pose().position,
                    p.end.placed_pose().position,
                ],
                q_rotate(p.start.placed_pose().rotation, [0.0, 0.0, 1.0]),
                std::array::from_fn(|i| row.segments[i].placed_pose()),
                p.holder.placed_pose(),
                p.holder_final.placed_pose().rotation,
            )
            .unwrap();
            near(geometry.start_threshold, thresholds[0]);
            near(geometry.finish_threshold, thresholds[1]);
            let at = |state: f32, i: usize| {
                geometry.point(state * (1.0 - geometry.offsets[5]) + geometry.offsets[i])
            };
            near_point(at(0.5, 1).unwrap(), half_first);
            near_point(at(0.5, 5).unwrap(), half_last);
            near_point(at(1.0, 5).unwrap(), open_last);
            if !uniform {
                // Nonuniform parent scale changes collider geometry as rotations change. The existing
                // dynamic collider API only reposes, so this row earns placed positions only.
                position_only_rows += 1;
                continue;
            }
            query_rows += 1;
            let mut builder = WorldBuilder::new(&colliders);
            assert!(
                builder
                    .add_prefab_with_panels_filtered(
                        room,
                        [0.0; 3],
                        [0.0, 0.0, 0.0, 1.0],
                        1,
                        |c| if moving(&c.path) { 1 } else { 2 },
                        |c| (
                            if moving(&c.path) {
                                vec![PanelMotion::sliding([0.0; 3], [0.0; 3])]
                            } else {
                                vec![]
                            },
                            [0.0; 3]
                        ),
                        owns
                    )
                    .unwrap()
            );
            let mut world = builder.build();
            world.register_group_panels(1);
            assert_eq!(world.group_panel_count(1), 5);
            assert_eq!(world.instances().len(), 7);
            let rest: Vec<_> = owner
                .iter()
                .map(|(_, c)| {
                    let ShapeData::Box { center, size } = &c.shape else {
                        unreachable!()
                    };
                    let transform = box_transform(&Affine::from_rows(&c.matrix), *center, *size);
                    let index = world
                        .instances()
                        .iter()
                        .position(|i| i.path == c.path)
                        .expect("actual instance path");
                    near_affine(&world.instances()[index].transform, &transform);
                    (index, c.path.as_str(), transform)
                })
                .collect();
            let probe = |world: &sl_physics::PhysicsWorld, index: usize, expected: &Affine| {
                near_affine(&world.instances()[index].transform, expected);
                let center = expected.point([0.0; 3]);
                let edge = expected.vector([0.0, 0.0, 1.0]);
                let dir = unit(edge).unwrap();
                let origin = sub(center, scale(dir, length(edge) + 0.1));
                let hits = world.raycast_all(
                    origin,
                    dir,
                    length(edge) * 2.0 + 0.2,
                    Filter::solid(1u32 << world.instances()[index].layer),
                );
                assert!(
                    hits.iter().any(|hit| hit.instance == index),
                    "missing actual moved box query"
                );
            };
            let c = &row.curves;
            let curves = Curves::new(&c.open, &c.close, &c.pry, &c.authority, &c.holder).unwrap();
            let sample = |pose| Sample {
                exact: pose,
                pose,
                holder: curves.holder.evaluate(pose).clamp(0.0, 1.0),
            };
            for (index, _, transform) in &rest {
                probe(&world, *index, transform);
            }
            let mut stages = vec![sample(0.5)];
            // Apply genuine evaluated pry/open/close samples as well as a geometric midpoint.
            let mut playback = Playback::new(false, row.timing.on, row.timing.off).unwrap();
            playback.set_target(true);
            playback.trigger_pry(&curves, true);
            for dt in [1.0, 0.0, 1.0, 0.0] {
                stages.push(playback.advance(&curves, dt).unwrap().unwrap());
            }
            stages.push(playback.advance(&curves, 3.0).unwrap().unwrap());
            stages.push(playback.advance(&curves, 0.0).unwrap().unwrap());
            playback.set_target(false);
            for dt in [2.5, 2.5] {
                stages.push(playback.advance(&curves, dt).unwrap().unwrap());
            }
            for state in stages {
                let poses = geometry.evaluate(&state).unwrap();
                let motions: Vec<_> = (1..6)
                    .map(|i| {
                        (
                            row.segments[i].path.clone(),
                            poses.segments[i].then(&geometry.rest[i].inverse().unwrap()),
                        )
                    })
                    .collect();
                assert!(world.set_group_panel_affines(1, &motions));
                for (index, path, transform) in &rest {
                    let expected = motions
                        .iter()
                        .find(|(p, _)| p.as_str() == *path)
                        .map_or(*transform, |(_, delta)| delta.then(transform));
                    probe(&world, *index, &expected);
                }
            }
            let identity: Vec<_> = row.segments[1..]
                .iter()
                .map(|s| (s.path.clone(), Affine::IDENTITY))
                .collect();
            assert!(world.set_group_panel_affines(1, &identity));
            for (index, _, transform) in &rest {
                probe(&world, *index, transform);
            }
        }
        assert_eq!((query_rows, position_only_rows), (3, 4));
    }

    #[test]
    #[ignore = "requires pinned private PB2 roller, geometry, auxiliary and role fixtures"]
    fn pb2_roller_dynamic_contact_and_cct_controls() {
        use crate::motor::{Capsule, sweep};
        use sl_physics::data::{ColliderFile, ShapeData, WorldBuilder, box_transform};
        use sl_physics::dynamics::Motion;
        use sl_physics::math::q_from_affine;
        use sl_physics::{Filter, PanelMotion, PhysicsWorld};

        let read = |key, digest| {
            let path = std::env::var_os(key).expect("explicit private PB2 fixture required");
            let bytes = std::fs::read(path).expect("PB2 fixture");
            assert_eq!(format!("{:x}", Sha256::digest(&bytes)), digest);
            bytes
        };
        let authored: Artifact = serde_json::from_slice(&read(
            "SLRUSTED_PB2_ROLLER_FIXTURE",
            "aca61e66049250770e9f3ac3aaa5541978ea3d2d94446dd0ff77d7bd0f85396d",
        ))
        .unwrap();
        let colliders: ColliderFile = serde_json::from_slice(&read(
            "SLRUSTED_PB2_COLLIDERS_FIXTURE",
            "eec0c81657dafe40b1b9aad9f2ca93badf0f2894a26bb1190f6c62d13862ab8a",
        ))
        .unwrap();
        let auxiliary: serde_json::Value = serde_json::from_slice(&read(
            "SLRUSTED_PB2_ROLLER_AUX_FIXTURE",
            "20514862c44a8d75636149af78bf7bf077fa4a2067481f3d39198ab9034b8628",
        ))
        .unwrap();
        assert_eq!(auxiliary["rows"].as_array().unwrap().len(), 14);
        let roles: Vec<serde_json::Value> = serde_json::from_slice(&read(
            "SLRUSTED_PB2_ROLES_FIXTURE",
            "99c56d6cecf7a888056937663ba627be7a42fbdc40ef0fb7159166ff64ffeb3c",
        ))
        .unwrap();
        let role = roles.iter().find(|r| r["object"] == "ClassDRole").unwrap();
        let m = &role["movement"];
        let f = |key: &str| m[key].as_f64().unwrap() as f32;
        let capsule = Capsule {
            radius: f("radius"),
            height: f("height"),
            step_offset: f("step_offset"),
            skin_width: f("skin_width"),
        };
        let slope = f("slope_limit");
        assert_eq!(
            (
                capsule.radius,
                capsule.height,
                capsule.step_offset,
                capsule.skin_width,
                slope
            ),
            (0.36, 1.8, 0.22, 0.06, 45.0)
        );
        assert_eq!(m["controller_center"], serde_json::json!([0.0, 0.0, 0.0]));
        let walkable = slope.to_radians().cos();
        const MEDKIT_ASSET: u32 = 2808038258;
        const MEDKIT_TYPE: i32 = 14;
        assert!(colliders.dynamics.as_ref().is_some());
        assert_eq!(
            colliders.prefabs[&format!("pickup:{MEDKIT_ASSET}")].len(),
            1
        );
        let room = "room:sharedassets2.assets:391249";
        let room_colliders = &colliders.prefabs[room];
        let near = |a: Vec3, b: Vec3| length(sub(a, b)) < 2e-4;
        let mut checked = 0;
        let mut rotation_controls = 0;
        for row in &authored.rows {
            let first = match row.source_key.as_str() {
                "sharedassets2.assets:391583" => 3241,
                "sharedassets2.assets:396696" => 3248,
                "sharedassets2.assets:420988" => 3255,
                _ => continue, // Nonuniform moving shapes need a separate native shape oracle.
            };
            checked += 1;
            assert!(row.segments.iter().all(Transform::uniform_chain));
            let owns = |c: &sl_physics::data::ColliderData| {
                c.identity_source.as_deref() == Some(row.source_key.as_str())
                    && c.identity.as_deref() == Some(row.identity_path.as_str())
            };
            let moving = |path: &str| row.segments[1..].iter().any(|segment| segment.path == path);
            let owner: Vec<_> = room_colliders
                .iter()
                .enumerate()
                .filter(|(_, c)| owns(c))
                .collect();
            assert_eq!(
                owner.iter().map(|(i, _)| *i).collect::<Vec<_>>(),
                (first..first + 7).collect::<Vec<_>>()
            );
            let mut builder = WorldBuilder::new(&colliders);
            assert!(
                builder
                    .add_prefab_with_panels_filtered(
                        room,
                        [0.0; 3],
                        [0.0, 0.0, 0.0, 1.0],
                        1,
                        |c| if moving(&c.path) { 1 } else { 2 },
                        |c| (
                            if moving(&c.path) {
                                vec![PanelMotion::sliding([0.0; 3], [0.0; 3])]
                            } else {
                                vec![]
                            },
                            [0.0; 3]
                        ),
                        owns,
                    )
                    .unwrap()
            );
            let mut world = builder.build_with_dynamics().expect("PB2 rigid-body world");
            world.register_group_panels(1);
            assert_eq!(world.group_panel_count(1), 5);
            assert_eq!(world.instances().len(), 7);
            assert!(world.dynamics().is_some());
            let mask = world.layers().mask(&["Door"]);
            assert_ne!(mask, 0);
            let solid = Filter::solid(mask);
            let rest: Vec<_> = owner
                .iter()
                .map(|(_, c)| {
                    let ShapeData::Box { center, size } = &c.shape else {
                        panic!("expected box")
                    };
                    let expected = box_transform(&Affine::from_rows(&c.matrix), *center, *size);
                    let index = world
                        .instances()
                        .iter()
                        .position(|i| i.path == c.path)
                        .unwrap();
                    (index, c.path.clone(), expected)
                })
                .collect();
            let check_pose = |world: &PhysicsWorld, motions: &[(String, Affine)]| {
                let actual = world.group_panel_poses(1);
                let centers = world.dynamics().unwrap().group_panel_positions(1);
                assert_eq!((actual.len(), centers.len()), (5, 5));
                let mut unmatched = centers.clone();
                for (index, path, initial) in &rest {
                    let expected = motions
                        .iter()
                        .find(|(p, _)| p.as_str() == path.as_str())
                        .map_or(*initial, |(_, delta)| delta.then(initial));
                    let current = &world.instances()[*index].transform;
                    for i in 0..3 {
                        for j in 0..4 {
                            assert!((current.0[i][j] - expected.0[i][j]).abs() < 2e-4);
                        }
                    }
                    if moving(path) {
                        let (_, p, q, _) = actual.iter().find(|(i, _, _, _)| i == index).unwrap();
                        let expected_q = q_from_affine(&expected);
                        assert!(
                            q.iter()
                                .zip(expected_q)
                                .map(|(a, b)| *a * b)
                                .sum::<f32>()
                                .abs()
                                > 0.99999
                        );
                        let center = expected.point([0.0; 3]);
                        assert!(near(*p, center));
                        let hit = unmatched
                            .iter()
                            .position(|&x| near(x, center))
                            .expect("Rapier panel center");
                        unmatched.swap_remove(hit);
                    }
                }
                assert!(unmatched.is_empty());
            };
            let p = &row.points;
            let geometry = Geometry::new(
                [
                    p.bottom.placed_pose().position,
                    p.start.placed_pose().position,
                    p.finish.placed_pose().position,
                    p.end.placed_pose().position,
                ],
                q_rotate(p.start.placed_pose().rotation, [0.0, 0.0, 1.0]),
                std::array::from_fn(|i| row.segments[i].placed_pose()),
                p.holder.placed_pose(),
                p.holder_final.placed_pose().rotation,
            )
            .unwrap();
            let c = &row.curves;
            let curves = Curves::new(&c.open, &c.close, &c.pry, &c.authority, &c.holder).unwrap();
            let evaluate = |pose: f32| {
                let state = Sample {
                    exact: pose,
                    pose,
                    holder: curves.holder.evaluate(pose).clamp(0.0, 1.0),
                };
                let p = geometry.evaluate(&state).unwrap();
                (1..6)
                    .map(|i| {
                        (
                            row.segments[i].path.clone(),
                            p.segments[i].then(&geometry.rest[i].inverse().unwrap()),
                        )
                    })
                    .collect::<Vec<_>>()
            };
            let identity: Vec<_> = row.segments[1..]
                .iter()
                .map(|s| (s.path.clone(), Affine::IDENTITY))
                .collect();

            // Test the actual closed passage around the first owner slat, not a guessed room floor.
            let initial = rest[0].2;
            let center = initial.point([0.0; 3]);
            let axis = initial.vector([1.0, 0.0, 0.0]);
            assert!(axis[1].abs() < 1e-3);
            let normal = unit([axis[0], 0.0, axis[2]]).unwrap();
            let from = sub(center, scale(normal, 1.2));
            let to = add(center, scale(normal, 1.2));
            let cct_move = |world: &PhysicsWorld, from, to| {
                // Same horizontal cast/overlap semantics as session/movement.rs; no Session/socket.
                sweep(
                    from,
                    to,
                    &capsule,
                    capsule.step_offset,
                    slope,
                    |o, dir, max| {
                        if let Some(n) =
                            world.sphere_overlap_normal_matching(o, capsule.radius, solid, |n| {
                                n[1] < walkable && dot(dir, n) < -1e-6
                            })
                        {
                            return Some((0.0, n));
                        }
                        world
                            .sphere_cast_with_normal(o, capsule.radius, dir, max, solid, |n| {
                                n[1] < walkable
                            })
                            .map(|h| (h.distance, h.normal))
                    },
                )
            };
            let closed = cct_move(&world, from, to);
            assert!(
                dot(sub(closed, center), normal) < -0.2,
                "{} closed CCT {closed:?}",
                row.source_key
            );
            let overlapping = add(center, scale(normal, 0.1));
            let into = cct_move(&world, overlapping, center);
            let retreat = cct_move(&world, overlapping, to);
            assert!(
                near(into, overlapping),
                "{} opposing overlap",
                row.source_key
            );
            assert!(near(retreat, to), "{} retreat", row.source_key);
            check_pose(&world, &identity);

            // Put an actual PB2 medkit into the closed slab's contact surface; keep it alive as
            // the door moves. Gravity/fixed step/materials come from the pinned ColliderFile.
            let id = 100;
            let start_contact = sub(center, scale(normal, 0.07));
            let sim = world.dynamics_mut().unwrap();
            assert!(sim.spawn_item(
                id,
                MEDKIT_ASSET,
                Motion::at(start_contact, [0.0, 0.0, 0.0, 1.0]),
                None,
                false,
                Some((MEDKIT_TYPE, 0))
            ));
            let dt = sim.fixed_step();
            let mut updates = Vec::new();
            let mut contact = false;
            for _ in 0..3 {
                sim.advance(dt, &mut updates);
                contact |= sim
                    .item_contacts(id)
                    .iter()
                    .any(|(p, sensor, _)| !sensor && near(*p, center));
            }
            assert!(
                contact,
                "{} closed Rapier contact not observed",
                row.source_key
            );
            let middle = evaluate(0.5);
            assert!(world.set_group_panel_affines(1, &middle));
            check_pose(&world, &middle);
            {
                let sim = world.dynamics_mut().unwrap();
                sim.advance(dt, &mut updates);
                assert!(
                    !sim.item_contacts(id)
                        .iter()
                        .any(|(p, sensor, _)| !sensor && near(*p, center)),
                    "{} stale closed contact after move",
                    row.source_key
                );
                assert!(
                    sim.motion(id)
                        .unwrap()
                        .position
                        .iter()
                        .all(|v| v.is_finite())
                );
                assert!(sim.remove(id));
            }

            // Same passage, real open box placements. A free sweep is required, not just no ray.
            let open = evaluate(1.0);
            assert!(world.set_group_panel_affines(1, &open));
            check_pose(&world, &open);
            assert!(
                near(cct_move(&world, from, to), to),
                "{} open CCT",
                row.source_key
            );

            // Compare closed and opened dynamic traversal with the same actual pickup and
            // deliberately short test impulse. CCD is explicit here, not a claim about stock settings.
            let dynamic_pass = |world: &mut PhysicsWorld, id, expected_centers: &[Vec3]| {
                let sim = world.dynamics_mut().unwrap();
                let start = sub(center, scale(normal, 0.55));
                assert!(sim.spawn_item(
                    id,
                    MEDKIT_ASSET,
                    Motion::at(start, [0.0, 0.0, 0.0, 1.0]),
                    None,
                    true,
                    Some((MEDKIT_TYPE, 0))
                ));
                assert!(sim.apply_impulse(id, scale(normal, 6.0)));
                let mut contact = false;
                let mut updates = Vec::new();
                for _ in 0..12 {
                    sim.advance(dt, &mut updates);
                    contact |= sim.item_contacts(id).iter().any(|(p, sensor, _)| {
                        !sensor && expected_centers.iter().any(|&c| near(*p, c))
                    });
                }
                let pos = sim.motion(id).unwrap().position;
                assert!(pos.iter().all(|v| v.is_finite()));
                assert!(sim.remove(id));
                (dot(sub(pos, center), normal), contact)
            };
            let open_centers = world.dynamics().unwrap().group_panel_positions(1);
            let (along, contact) = dynamic_pass(&mut world, 101, &open_centers);
            assert!(
                along > 0.25 && !contact,
                "{} open pickup {along} contact={contact}",
                row.source_key
            );

            // The two regular rigid rows turn the final slat; Tall is a pure translation endpoint.
            // A same-center, unrotated control discriminates rotation by actual Rapier contact.
            if first != 3255 {
                let (_, path, last) = &rest[4];
                let (_, delta) = open
                    .iter()
                    .find(|(p, _)| p.as_str() == path.as_str())
                    .unwrap();
                let moved = delta.then(last);
                let moved_center = moved.point([0.0; 3]);
                let previous_center = {
                    let (_, p, t) = &rest[3];
                    open.iter()
                        .find(|(path, _)| path == p)
                        .unwrap()
                        .1
                        .then(t)
                        .point([0.0; 3])
                };
                let v = unit(moved.vector([0.0, 0.0, 1.0])).unwrap();
                let away = if dot(v, sub(moved_center, previous_center)) >= 0.0 {
                    v
                } else {
                    scale(v, -1.0)
                };
                let witness = add(moved_center, scale(away, 0.30));
                assert!(
                    world.check_sphere(witness, 0.05, solid),
                    "rotated witness must be inside panel"
                );
                let rotated_trial = |world: &mut PhysicsWorld, id| {
                    let sim = world.dynamics_mut().unwrap();
                    assert!(sim.spawn_item(
                        id,
                        MEDKIT_ASSET,
                        Motion::at(witness, [0.0, 0.0, 0.0, 1.0]),
                        None,
                        false,
                        Some((MEDKIT_TYPE, 0))
                    ));
                    let mut contact = false;
                    let mut updates = Vec::new();
                    for _ in 0..3 {
                        sim.advance(dt, &mut updates);
                        contact |= sim
                            .item_contacts(id)
                            .iter()
                            .any(|(p, sensor, _)| !sensor && near(*p, moved_center));
                    }
                    assert!(sim.remove(id));
                    contact
                };
                assert!(
                    rotated_trial(&mut world, 102),
                    "{} rotated Rapier contact",
                    row.source_key
                );
                let translation_only: Vec<_> = open
                    .iter()
                    .map(|(p, d)| {
                        (
                            p.clone(),
                            if p.as_str() == path.as_str() {
                                Affine::translation(sub(moved_center, last.point([0.0; 3])))
                            } else {
                                *d
                            },
                        )
                    })
                    .collect();
                assert!(world.set_group_panel_affines(1, &translation_only));
                check_pose(&world, &translation_only);
                assert!(
                    !world.check_sphere(witness, 0.18, solid),
                    "{} same-center comparison witness must be clear",
                    row.source_key
                );
                assert!(
                    !rotated_trial(&mut world, 103),
                    "{} unrotated control contact",
                    row.source_key
                );
                rotation_controls += 1;
            }
            // Closing passes back through the same intermediate poses, restoring the original
            // unanimated buttons and collider registry, then the closed traversal is blocked.
            assert!(world.set_group_panel_affines(1, &middle));
            check_pose(&world, &middle);
            assert!(world.set_group_panel_affines(1, &identity));
            check_pose(&world, &identity);
            assert!(dot(sub(cct_move(&world, from, to), center), normal) < -0.2);
            let closed_centers = world.dynamics().unwrap().group_panel_positions(1);
            let (along, contact) = dynamic_pass(&mut world, 104, &closed_centers);
            assert!(
                along < 0.2 && contact,
                "{} closed pickup {along} contact={contact}",
                row.source_key
            );
            eprintln!(
                "PB2 uniform rolling fixture {}: CCT/contact/pose controls complete",
                row.source_key
            );
        }
        assert_eq!((checked, rotation_controls), (3, 2));
    }

    #[test]
    #[ignore = "requires pinned PB2 frozen roller fixtures and Unity run02"]
    fn pb2_roller_frozen_rest_overlap_numeric_witness() {
        use crate::motor::{Capsule, sweep};
        use sl_physics::Filter;
        use sl_physics::data::{ColliderFile, ShapeData, WorldBuilder, box_transform};

        let read = |key, digest| {
            let path = std::env::var_os(key).expect("explicit private PB2 fixture required");
            let bytes = std::fs::read(path).expect("PB2 fixture");
            assert_eq!(format!("{:x}", Sha256::digest(&bytes)), digest);
            bytes
        };
        let authored: Artifact = serde_json::from_slice(&read(
            "SLRUSTED_PB2_ROLLER_FIXTURE",
            "aca61e66049250770e9f3ac3aaa5541978ea3d2d94446dd0ff77d7bd0f85396d",
        ))
        .unwrap();
        let colliders: ColliderFile = serde_json::from_slice(&read(
            "SLRUSTED_PB2_COLLIDERS_FIXTURE",
            "eec0c81657dafe40b1b9aad9f2ca93badf0f2894a26bb1190f6c62d13862ab8a",
        ))
        .unwrap();
        let auxiliary: serde_json::Value = serde_json::from_slice(&read(
            "SLRUSTED_PB2_ROLLER_AUX_FIXTURE",
            "20514862c44a8d75636149af78bf7bf077fa4a2067481f3d39198ab9034b8628",
        ))
        .unwrap();
        assert_eq!(auxiliary["rows"].as_array().unwrap().len(), 14);
        let roles: Vec<serde_json::Value> = serde_json::from_slice(&read(
            "SLRUSTED_PB2_ROLES_FIXTURE",
            "99c56d6cecf7a888056937663ba627be7a42fbdc40ef0fb7159166ff64ffeb3c",
        ))
        .unwrap();
        let raw = read(
            "SLRUSTED_PB2_ROLLER_CCT_MEASUREMENT",
            "830597fe6ab227acf3ee732b73f2a3e06348a60d0960ad44ccee5f8a5780b402",
        );
        let records: Vec<serde_json::Value> = std::str::from_utf8(&raw)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(records.len(), 849);
        assert!(
            records
                .iter()
                .all(|r| r["finite"] == true && r["version"] == "6000.4.11f1")
        );
        let m = &roles.iter().find(|r| r["object"] == "ClassDRole").unwrap()["movement"];
        let f = |k: &str| m[k].as_f64().unwrap() as f32;
        let capsule = Capsule {
            radius: f("radius"),
            height: f("height"),
            step_offset: f("step_offset"),
            skin_width: f("skin_width"),
        };
        let slope = f("slope_limit");
        assert_eq!(
            (
                capsule.radius,
                capsule.height,
                capsule.step_offset,
                capsule.skin_width,
                slope
            ),
            (0.36, 1.8, 0.22, 0.06, 45.0)
        );
        assert_eq!(m["controller_center"], serde_json::json!([0.0, 0.0, 0.0]));
        let walkable = slope.to_radians().cos();
        const EPS: f32 = 2e-4;
        let near = |a: Vec3, b: Vec3| length(sub(a, b)) < EPS;
        let room = "room:sharedassets2.assets:391249";
        let room_colliders = &colliders.prefabs[room];
        assert_eq!(room_colliders.len(), 3506);
        let mut checked = 0;
        let mut differing = 0;
        for row in &authored.rows {
            let (id, first, uniform) = match row.source_key.as_str() {
                "sharedassets2.assets:391583" => ("391583", 3241, true),
                "sharedassets2.assets:396696" => ("396696", 3248, true),
                "sharedassets2.assets:420988" => ("420988", 3255, true),
                "sharedassets2.assets:402302" => ("402302", 391, false),
                "sharedassets2.assets:405657" => ("405657", 828, false),
                "sharedassets2.assets:408435" => ("408435", 835, false),
                "sharedassets2.assets:418584" => ("418584", 821, false),
                _ => panic!("unexpected PB2 row"),
            };
            assert_eq!(row.segments.iter().all(Transform::uniform_chain), uniform);
            let record = |kind: &str, phase: &str| {
                let matches: Vec<_> = records
                    .iter()
                    .filter(|r| r["row"] == id && r["kind"] == kind && r["phase"] == phase)
                    .collect();
                assert_eq!(matches.len(), 1);
                matches[0]["values"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| v.as_str().unwrap().parse::<f32>().unwrap())
                    .collect::<Vec<_>>()
            };
            let owns = |c: &sl_physics::data::ColliderData| {
                c.identity_source.as_deref() == Some(row.source_key.as_str())
                    && c.identity.as_deref() == Some(row.identity_path.as_str())
            };
            let owner: Vec<_> = room_colliders
                .iter()
                .enumerate()
                .filter(|(_, c)| owns(c))
                .collect();
            assert_eq!(
                owner.iter().map(|(i, _)| *i).collect::<Vec<_>>(),
                (first..first + 7).collect::<Vec<_>>()
            );
            let mut builder = WorldBuilder::new(&colliders);
            assert!(
                builder
                    .add_prefab_with_panels_filtered(
                        room,
                        [0.0; 3],
                        [0.0, 0.0, 0.0, 1.0],
                        1,
                        |_| 1,
                        |_| (vec![], [0.0; 3]),
                        owns
                    )
                    .unwrap()
            );
            let world = builder.build();
            assert_eq!(world.instances().len(), 7);
            assert!(world.dynamics().is_none());
            let solid = Filter::solid(world.layers().mask(&["Door"]));
            let (.., first_box) = owner[0];
            let ShapeData::Box { center, size } = &first_box.shape else {
                panic!("expected box")
            };
            let rest = box_transform(&Affine::from_rows(&first_box.matrix), *center, *size);
            let center = rest.point([0.0; 3]);
            let axis = rest.vector([1.0, 0.0, 0.0]);
            let n = unit([axis[0], 0.0, axis[2]]).unwrap();
            let approach = record("approach", "closed");
            let v3 = |a: &[f32]| [a[0], a[1], a[2]];
            assert!(near(center, v3(&approach[0..3])) && near(n, v3(&approach[3..6])));
            let from = v3(&approach[6..9]);
            let to = v3(&approach[9..12]);
            let overlap = v3(&approach[12..15]);
            assert!(
                near(from, sub(center, scale(n, 1.2)))
                    && near(to, add(center, scale(n, 1.2)))
                    && near(overlap, add(center, scale(n, 0.1)))
            );
            assert_eq!(record("endpoint_precondition", "closed"), [0.0, 0.0]);
            assert_eq!(record("overlap_precondition", "closed"), [2.0]);
            let half = (capsule.height / 2.0 - capsule.radius).max(0.0);
            let low = capsule.step_offset.min(2.0 * half);
            let origins = |p: Vec3| [[p[0], p[1] - half + low, p[2]], [p[0], p[1] + half, p[2]]];
            let thick = capsule.radius + capsule.skin_width;
            for p in [from, to] {
                assert!(
                    origins(p)
                        .iter()
                        .all(|&o| !world.check_sphere(o, thick, solid))
                );
            }
            // Directional clearance from the two actual local sweep spheres, not a contact manifold.
            let clearance = |o: Vec3, radius: f32| {
                assert!(
                    world.check_sphere(o, radius, solid),
                    "{id} both local sphere samples must overlap at radius={radius} origin={o:?}"
                );
                let normal = world
                    .sphere_overlap_normal_matching(o, radius, solid, |normal| {
                        normal[1] < walkable && dot(n, normal) > 0.9999
                    })
                    .expect("overlap must have outward direction along approach");
                assert!(near(normal, n));
                let (mut lo, mut hi) = (0.0, 1.0);
                assert!(!world.check_sphere(add(o, scale(n, hi)), radius, solid));
                for _ in 0..22 {
                    let mid = (lo + hi) * 0.5;
                    if world.check_sphere(add(o, scale(n, mid)), radius, solid) {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                assert!(lo < hi && hi - lo < EPS);
                assert!(world.check_sphere(add(o, scale(n, lo)), radius, solid));
                assert!(!world.check_sphere(add(o, scale(n, hi)), radius, solid));
                eprintln!(
                    "PB2 witness {id} origin={o:?} normal={normal:?} radius={radius} bracket=({lo},{hi})"
                );
                hi
            };
            let centerline = origins(overlap);
            let depths = centerline.map(|o| clearance(o, capsule.radius));
            let skin_clearances = centerline.map(|o| clearance(o, thick));
            let expected_depths = match id {
                "391583" | "396696" => [0.318662115_f64 as f32, 0.312026950_f64 as f32],
                "420988" => [0.318662456_f64 as f32, 0.312027325_f64 as f32],
                "402302" => [0.303879894_f64 as f32, 0.298916728_f64 as f32],
                "405657" => [0.303196353_f64 as f32, 0.298310626_f64 as f32],
                "408435" => [0.303195814_f64 as f32, 0.298309985_f64 as f32],
                "418584" => [0.303196103_f64 as f32, 0.298310378_f64 as f32],
                _ => unreachable!(),
            };
            // Independently calculated frozen-box plane distances for lower and upper samples.
            for i in 0..2 {
                assert!(
                    (depths[i] - expected_depths[i]).abs() < EPS,
                    "{id} sample {i} depth {}",
                    depths[i]
                );
                assert!(
                    (skin_clearances[i] - expected_depths[i] - capsule.skin_width).abs() < EPS,
                    "{id} sample {i} inflated clearance {}",
                    skin_clearances[i]
                );
            }
            let depth = depths[0].max(depths[1]);
            let skin_clearance = skin_clearances[0].max(skin_clearances[1]);
            let move_local = |p, t| {
                sweep(p, t, &capsule, capsule.step_offset, slope, |o, dir, max| {
                    if let Some(normal) =
                        world.sphere_overlap_normal_matching(o, capsule.radius, solid, |normal| {
                            normal[1] < walkable && dot(dir, normal) < -1e-6
                        })
                    {
                        return Some((0.0, normal));
                    }
                    world
                        .sphere_cast_with_normal(o, capsule.radius, dir, max, solid, |normal| {
                            normal[1] < walkable
                        })
                        .map(|h| (h.distance, h.normal))
                })
            };
            let cct = |phase: &str, p: Vec3, t: Vec3, flags: f32| {
                let values = record("controller_move", phase);
                assert_eq!(values.len(), 14);
                assert!(
                    near(p, v3(&values[..3]))
                        && near(p, v3(&values[3..6]))
                        && near(t, v3(&values[6..9]))
                );
                assert_eq!(values[12], flags);
                assert_eq!(values[13], 0.0); // Callback identity/point/normal remains HOLD.
                v3(&values[9..12])
            };
            let unity_closed = cct("closed/traverse", from, to, 1.0);
            let unity_into = cct("closed/inward", overlap, center, 3.0);
            let unity_retreat = cct("closed/retreat", overlap, to, 2.0);
            assert!(near(unity_closed, cct("reset/traverse", from, to, 1.0)));
            assert!(near(unity_into, cct("reset/inward", overlap, center, 3.0)));
            assert!(near(unity_retreat, cct("reset/retreat", overlap, to, 2.0)));
            let correction = dot(sub(unity_into, overlap), n);
            assert!(near(unity_into, add(overlap, scale(n, correction))));
            assert!(near(unity_retreat, add(to, scale(n, correction))));
            let closed = move_local(from, to);
            let into = move_local(overlap, center);
            let retreat = move_local(overlap, to);
            eprintln!(
                "PB2 frozen {id} uniform={uniform} depth={depth} skin_clearance={skin_clearance} Unity_correction={correction} Rust_closed={closed:?} Unity_closed={unity_closed:?} Rust_into={into:?} Unity_into={unity_into:?} Rust_retreat={retreat:?} Unity_retreat={unity_retreat:?}"
            );
            assert!(near(closed, unity_closed), "{id} closed sweep differential");
            assert!(
                (depth + capsule.skin_width - correction).abs() < EPS,
                "{id} directional depth plus skin"
            );
            assert!(
                (skin_clearance - correction).abs() < EPS,
                "{id} inflated sphere clearance"
            );
            // Characterization of current local controller, not Unity overlap-correction acceptance.
            assert!(
                near(into, overlap) && near(retreat, to),
                "{id} existing local sweep policy changed"
            );
            assert!(
                length(sub(into, unity_into)) > EPS && length(sub(retreat, unity_retreat)) > EPS
            );
            differing += 2;
            checked += 1;
            eprintln!(
                "PB2 frozen {id} overlap-correction parity HOLD (inward and retreat); callbacks HOLD"
            );
        }
        assert_eq!((checked, differing), (7, 14));
    }

    // Restricted diagnostic only: a tiny frozen query world, explicitly identified boxes and one
    // previously measured horizontal recovery direction. This is not a general CCT solver.
    struct RecoveryMotion {
        normal: Vec3,
        from: Vec3,
        to: Vec3,
    }

    fn frozen_collinear_recovery_probe(
        world: &sl_physics::PhysicsWorld,
        solid: sl_physics::Filter,
        allowed: &[usize],
        seams: &[(usize, usize, f32)],
        capsule: &crate::motor::Capsule,
        slope: f32,
        motion: RecoveryMotion,
    ) -> Option<(Vec3, f32)> {
        let RecoveryMotion {
            normal: n,
            from,
            to,
        } = motion;
        use crate::motor::sweep;
        use sl_physics::Shape;
        const EPS: f32 = 2e-4;
        let delta = sub(to, from);
        let along = dot(delta, n);
        if world.instances().len() > 17
            || world.dynamic_count() != 0
            || world.dynamics().is_some()
            || allowed.is_empty()
            || allowed.len() > solid.excluded_instances.len()
            || allowed
                .iter()
                .enumerate()
                .any(|(i, &id)| id >= world.instances().len() || allowed[..i].contains(&id))
            || seams.iter().enumerate().any(|(i, &(edge, face, delta))| {
                edge == face
                    || !allowed.contains(&edge)
                    || !allowed.contains(&face)
                    || !delta.is_finite()
                    || seams[..i].iter().any(|&(e, f, _)| e == edge && f == face)
            })
            || ![
                capsule.radius,
                capsule.height,
                capsule.step_offset,
                capsule.skin_width,
                slope,
            ]
            .iter()
            .all(|v| v.is_finite())
            || capsule.radius <= 0.0
            || capsule.height < 2.0 * capsule.radius
            || capsule.step_offset < 0.0
            || capsule.skin_width <= 0.0
            || !(0.0..90.0).contains(&slope)
            || !n
                .iter()
                .chain(from.iter())
                .chain(to.iter())
                .chain(delta.iter())
                .all(|v| v.is_finite())
            || !along.is_finite()
            || !(capsule.radius + capsule.skin_width).is_finite()
            || n[1].abs() >= EPS
            || (length(n) - 1.0).abs() >= EPS
            || along.abs() < EPS
            || length(sub(delta, scale(n, along))) >= EPS
            || solid.excluded_instances.iter().any(|&i| i != u32::MAX)
        {
            return None;
        }
        if allowed.iter().any(|&id| {
            let inst = &world.instances()[id];
            !matches!(&inst.shape, Shape::Box)
                || inst.trigger
                || inst.transform.0.iter().flatten().any(|v| !v.is_finite())
                || world.group_panel_count(inst.group) != 0
        }) {
            return None;
        }
        let half = (capsule.height / 2.0 - capsule.radius).max(0.0);
        let low = capsule.step_offset.min(2.0 * half);
        let origins = |p: Vec3| [[p[0], p[1] - half + low, p[2]], [p[0], p[1] + half, p[2]]];
        let walkable = slope.to_radians().cos();
        let thick = capsule.radius + capsule.skin_width;
        let samples = origins(from);

        #[derive(Clone, Copy, Debug)]
        struct FrozenFace {
            plane: f32,
            lateral: [f32; 2],
            vertical: [f32; 2],
            edge: bool,
        }
        let face_geometry = |inst: &sl_physics::Instance, o: Vec3| -> Option<FrozenFace> {
            let columns = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
                .map(|axis| inst.transform.vector(axis));
            let lengths = columns.map(length);
            let axes = [
                unit(columns[0]).ok()?,
                unit(columns[1]).ok()?,
                unit(columns[2]).ok()?,
            ];
            if (0..3).any(|i| ((i + 1)..3).any(|j| dot(axes[i], axes[j]).abs() >= EPS)) {
                return None;
            }
            let thin = (0..3).min_by(|&i, &j| lengths[i].total_cmp(&lengths[j]))?;
            if (0..3).any(|i| i != thin && lengths[i] - lengths[thin] < EPS) {
                return None;
            }
            let sign = dot(axes[thin], n).signum();
            if length(sub(scale(axes[thin], sign), n)) >= EPS {
                return None;
            }
            let vertical = (0..3).find(|&i| {
                i != thin && length(sub(scale(axes[i], axes[i][1].signum()), [0.0, 1.0, 0.0])) < EPS
            })?;
            let lateral_axis = (0..3).find(|&i| i != thin && i != vertical)?;
            let local = inst.transform.inverse()?.point(o);
            if sign * local[thin] <= 0.5 || local[lateral_axis].abs() > 0.5 {
                return None; // Never admit interior or side/corner recovery.
            }
            let center = inst.transform.point([0.0; 3]);
            let lateral = [-n[2], 0.0, n[0]];
            let interval = |axis| {
                let midpoint = dot(center, axis);
                let half_extent = columns.iter().map(|&v| dot(v, axis).abs()).sum::<f32>() * 0.5;
                [midpoint - half_extent, midpoint + half_extent]
            };
            Some(FrozenFace {
                plane: dot(add(center, scale(columns[thin], sign * 0.5)), n),
                lateral: interval(lateral),
                vertical: interval([0.0, 1.0, 0.0]),
                edge: local[vertical].abs() > 0.5,
            })
        };
        let direction_clearance = |o: Vec3, radius: f32, filter: sl_physics::Filter| {
            let (mut lo, mut hi) = (0.0, radius);
            if !world.check_sphere(o, radius, filter)
                || world.check_sphere(add(o, scale(n, hi)), radius, filter)
            {
                return None;
            }
            for _ in 0..22 {
                let mid = (lo + hi) * 0.5;
                if world.check_sphere(add(o, scale(n, mid)), radius, filter) {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            if !(lo < hi
                && hi - lo < EPS
                && world.check_sphere(add(o, scale(n, lo)), radius, filter)
                && !world.check_sphere(add(o, scale(n, hi)), radius, filter))
            {
                return None;
            }
            Some(hi)
        };
        let mut initial_thick: [Vec<usize>; 2] = [Vec::new(), Vec::new()];
        for (sample, o) in samples.into_iter().enumerate() {
            for (radius_index, radius) in [capsule.radius, thick].into_iter().enumerate() {
                let hits = world.overlap_sphere(o, radius, solid);
                if hits.is_empty() {
                    return None;
                }
                let mut contacts = Vec::new();
                for hit in hits {
                    if !allowed.contains(&hit.instance) || hit.trigger {
                        return None;
                    }
                    let inst = &world.instances()[hit.instance];
                    if !matches!(&inst.shape, Shape::Box) {
                        return None;
                    }
                    if inst
                        .transform
                        .inverse()?
                        .point(o)
                        .iter()
                        .all(|v| v.abs() <= 0.5)
                    {
                        return None; // Interior recovery direction has not been qualified.
                    }
                    let mut only = solid;
                    for (dst, i) in only
                        .excluded_instances
                        .iter_mut()
                        .zip((0..world.instances().len()).filter(|&i| i != hit.instance))
                    {
                        *dst = i as u32;
                    }

                    let normal = world.sphere_overlap_normal(o, radius, only)?;
                    let geometry = face_geometry(inst, o)?;
                    if !normal.iter().all(|v| v.is_finite())
                        || (geometry.edge && dot(normal, n) <= 0.0)
                        || (!geometry.edge
                            && (normal[1] >= walkable || length(sub(normal, n)) >= EPS))
                    {
                        return None;
                    }
                    let clearance = direction_clearance(o, radius, only)?;
                    contacts.push((hit.instance, geometry, normal, clearance));

                    if radius_index == 1 && !initial_thick[sample].contains(&hit.instance) {
                        initial_thick[sample].push(hit.instance);
                    }
                }

                // Each sample and radius needs a genuine separating face. A vertical edge is
                // eligible only through its explicitly pinned adjacent same-owner slat pair.
                if !contacts.iter().any(|(_, g, _, _)| !g.edge) {
                    return None;
                }
                for &(edge_id, edge, normal, edge_clearance) in
                    contacts.iter().filter(|(_, g, _, _)| g.edge)
                {
                    let matched = contacts.iter().any(|&(face_id, face, _, face_clearance)| {
                        if face.edge {
                            return false;
                        }
                        let seam = seams
                            .iter()
                            .find(|&&(e, f, _)| e == edge_id && f == face_id);
                        let Some(&(_, _, plane_delta)) = seam else {
                            return false;
                        };
                        let a = &world.instances()[edge_id];
                        let b = &world.instances()[face_id];
                        let adjacent = (edge.vertical[0] < face.vertical[0]
                            && edge.vertical[1] < face.vertical[1])
                            || (face.vertical[0] < edge.vertical[0]
                                && face.vertical[1] < edge.vertical[1]);
                        a.owner != 0
                            && a.owner == b.owner
                            && a.group == b.group
                            && adjacent
                            && edge.vertical[1].min(face.vertical[1])
                                - edge.vertical[0].max(face.vertical[0])
                                > EPS
                            && (edge.lateral[0] - face.lateral[0]).abs() < EPS
                            && (edge.lateral[1] - face.lateral[1]).abs() < EPS
                            && (edge.plane - face.plane - plane_delta).abs() < EPS
                            && edge_clearance + EPS < face_clearance
                    });
                    eprintln!(
                        "frozen seam sample={sample} radius={radius} edge={edge_id} normal={normal:?} plane={} clearance={edge_clearance} matched={matched}",
                        edge.plane
                    );
                    if !matched {
                        return None;
                    }
                }
            }
        }
        let mut correction = 0.0_f32;
        for o in samples {
            let (mut lo, mut hi) = (0.0, thick);
            if world.check_sphere(add(o, scale(n, hi)), thick, solid) {
                return None;
            }
            for _ in 0..22 {
                let mid = (lo + hi) * 0.5;
                if world.check_sphere(add(o, scale(n, mid)), thick, solid) {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            if !(lo < hi
                && hi - lo < EPS
                && world.check_sphere(add(o, scale(n, lo)), thick, solid)
                && !world.check_sphere(add(o, scale(n, hi)), thick, solid))
            {
                return None;
            }
            correction = correction.max(hi);
        }
        for (sample, o) in samples.into_iter().enumerate() {
            let mut other = solid;
            let initial = &initial_thick[sample];
            if initial.is_empty() || initial.len() > other.excluded_instances.len() {
                return None;
            }
            for (dst, &i) in other.excluded_instances.iter_mut().zip(initial.iter()) {
                *dst = i as u32;
            }
            if world
                .sphere_cast_with_normal(o, thick, n, correction, other, |_| true)
                .is_some()
            {
                return None;
            }
        }
        let separated = add(from, scale(n, correction));
        if origins(separated)
            .iter()
            .any(|&o| world.check_sphere(o, thick, solid))
        {
            return None;
        }
        // Keep the requested displacement, not the pre-separation absolute target.
        let end = sweep(
            separated,
            add(separated, delta),
            capsule,
            capsule.step_offset,
            slope,
            |o, dir, max| {
                if let Some(normal) =
                    world.sphere_overlap_normal_matching(o, capsule.radius, solid, |normal| {
                        normal[1] < walkable && dot(dir, normal) < -1e-6
                    })
                {
                    return Some((0.0, normal));
                }
                world
                    .sphere_cast_with_normal(o, capsule.radius, dir, max, solid, |normal| {
                        normal[1] < walkable
                    })
                    .map(|h| (h.distance, h.normal))
            },
        );
        Some((end, correction))
    }

    #[test]
    fn frozen_collinear_recovery_probe_controls() {
        use crate::motor::Capsule;
        use sl_physics::{Filter, Layers, PhysicsWorld, Placement, Shape};
        let capsule = Capsule {
            radius: 0.36,
            height: 1.8,
            step_offset: 0.22,
            skin_width: 0.06,
        };
        let n = [1.0, 0.0, 0.0];
        let from = [0.1, 0.0, 0.0];
        let solid = Filter::solid(1);
        let wall = |center, size: Vec3, q| -> Placement {
            let t = Affine::from_pose(center, q).then(&Affine([
                [size[0], 0.0, 0.0, 0.0],
                [0.0, size[1], 0.0, 0.0],
                [0.0, 0.0, size[2], 0.0],
            ]));
            (Shape::Box, t, 0, false, 1, 1)
        };
        let identity = [0.0, 0.0, 0.0, 1.0];
        let main = || wall([0.0; 3], [0.1, 4.0, 4.0], identity);
        let world = |placed| {
            PhysicsWorld::new(
                Layers {
                    names: vec!["Door".into()],
                    collision_matrix: vec![1],
                },
                vec![],
                placed,
            )
        };
        let isolated = world(vec![main()]);
        let probe = |w: &PhysicsWorld, allowed: &[usize], p, t| {
            frozen_collinear_recovery_probe(
                w,
                solid,
                allowed,
                &[],
                &capsule,
                45.0,
                RecoveryMotion {
                    normal: n,
                    from: p,
                    to: t,
                },
            )
        };
        let (into, correction) = probe(&isolated, &[0], from, [0.0; 3]).unwrap();
        let (retreat, away_correction) = probe(&isolated, &[0], from, [1.2, 0.0, 0.0]).unwrap();
        let near = |a: Vec3, b: Vec3| length(sub(a, b)) < 2e-4;
        assert!((correction - 0.37).abs() < 2e-4 && (away_correction - correction).abs() < 2e-4);
        assert!(near(into, [0.47, 0.0, 0.0]) && near(retreat, [1.57, 0.0, 0.0]));
        // Two coplanar, overlapping vertical slats, with the upper sample straddling a seam.
        let lower_slat = || wall([0.0, -0.6, 0.0], [0.1, 2.0, 4.0], identity);
        let upper_slat = |x| wall([x, 0.9, 0.0], [0.1, 1.1, 4.0], identity);
        let seam_world = world(vec![lower_slat(), upper_slat(0.0)]);
        let seam_probe = |w: &PhysicsWorld, target| {
            frozen_collinear_recovery_probe(
                w,
                solid,
                &[0, 1],
                &[(0, 1, 0.0)],
                &capsule,
                45.0,
                RecoveryMotion {
                    normal: n,
                    from,
                    to: target,
                },
            )
        };
        let (seam_into, seam_correction) =
            seam_probe(&seam_world, [0.0; 3]).expect("coplanar seam");
        let (seam_retreat, _) =
            seam_probe(&seam_world, [1.2, 0.0, 0.0]).expect("coplanar seam retreat");
        assert!((seam_correction - 0.37).abs() < 2e-4);
        assert!(near(seam_into, [0.47, 0.0, 0.0]) && near(seam_retreat, [1.57, 0.0, 0.0]));
        let unverified_stagger = world(vec![lower_slat(), upper_slat(0.02)]);
        assert!(seam_probe(&unverified_stagger, [0.0; 3]).is_none());
        let mut separate_owner = upper_slat(0.0);
        separate_owner.5 = 2;
        let foreign_seam = world(vec![lower_slat(), separate_owner]);
        assert!(seam_probe(&foreign_seam, [0.0; 3]).is_none());
        assert!(probe(&isolated, &[], from, [0.0; 3]).is_none()); // Not a designated door.
        assert!(probe(&isolated, &[usize::MAX], from, [0.0; 3]).is_none());
        assert!(probe(&isolated, &[0, 0], from, [0.0; 3]).is_none());
        assert!(probe(&isolated, &[0], from, [f32::NAN, 0.0, 0.0]).is_none());
        let mut moving = world(vec![main()]);
        moving.add_body(7, vec![wall([2.0, 0.0, 0.0], [0.1, 4.0, 4.0], identity)]);
        assert!(moving.dynamic_count() > 0);
        assert!(probe(&moving, &[0], from, [0.0; 3]).is_none());
        assert!(probe(&isolated, &[0], from, [0.1, 0.0, 1.0]).is_none()); // Tangential.
        assert!(probe(&isolated, &[0], from, from).is_none());
        assert!(probe(&isolated, &[0], [1.2, 0.0, 0.0], [1.3, 0.0, 0.0]).is_none());
        assert!(probe(&isolated, &[0], [0.44, 0.0, 0.0], [0.0; 3]).is_none()); // Skin only.
        assert!(probe(&isolated, &[0], [0.0; 3], [1.2, 0.0, 0.0]).is_none()); // Inside box.
        let corner = world(vec![
            main(),
            wall([0.0, 0.0, -0.1], [4.0, 4.0, 0.1], identity),
        ]);
        assert!(probe(&corner, &[0, 1], from, [0.0; 3]).is_none()); // Same owner, second axis.
        let floor = world(vec![
            main(),
            wall([0.0, -0.7, 0.0], [4.0, 0.1, 4.0], identity),
        ]);
        let lower = [0.1, -0.32, 0.0];
        assert!(
            floor
                .overlap_sphere(lower, capsule.radius, solid)
                .iter()
                .any(|h| h.instance == 1)
        );
        assert!(probe(&floor, &[0], from, [0.0; 3]).is_none());
        let q = [
            0.0,
            0.0,
            15.0_f32.to_radians().sin(),
            15.0_f32.to_radians().cos(),
        ];
        let slope = world(vec![main(), wall([0.0, -0.6, 0.0], [4.0, 0.1, 4.0], q)]);
        let only_main = Filter {
            excluded_instances: {
                let mut e = solid.excluded_instances;
                e[0] = 1;
                e
            },
            ..solid
        };
        let only_second = Filter {
            excluded_instances: {
                let mut e = solid.excluded_instances;
                e[0] = 0;
                e
            },
            ..solid
        };
        assert!(
            slope.check_sphere(lower, capsule.radius, only_main)
                && slope.check_sphere([0.1, 0.54, 0.0], capsule.radius, only_main)
        );
        assert!(
            slope
                .sphere_overlap_normal(lower, capsule.radius, only_second)
                .unwrap()[1]
                > 45.0_f32.to_radians().cos()
        );
        assert!(probe(&slope, &[0, 1], from, [0.0; 3]).is_none());
        let blocker = world(vec![
            main(),
            wall([0.7, 0.0, 0.0], [0.1, 4.0, 4.0], identity),
        ]);
        assert!(
            !blocker
                .overlap_sphere(lower, capsule.radius + capsule.skin_width, solid)
                .iter()
                .any(|h| h.instance == 1)
        );
        assert!(blocker.check_sphere(
            [0.47, lower[1], 0.0],
            capsule.radius + capsule.skin_width,
            only_second
        ));
        assert!(probe(&blocker, &[0], from, [0.0; 3]).is_none()); // Correction endpoint blocked.
        let crossing = world(vec![
            main(),
            wall([0.285, 0.0, 0.42], [0.01, 4.0, 0.01], identity),
        ]);
        let thick = capsule.radius + capsule.skin_width;
        let only_crossing = Filter {
            excluded_instances: {
                let mut e = solid.excluded_instances;
                e[0] = 0;
                e
            },
            ..solid
        };
        assert!(!crossing.check_sphere(lower, thick, only_crossing));
        assert!(!crossing.check_sphere([0.47, lower[1], 0.0], thick, only_crossing));
        assert!(
            crossing
                .sphere_cast_with_normal(lower, thick, n, 0.37, only_crossing, |_| true)
                .is_some()
        );
        assert!(probe(&crossing, &[0], from, [0.0; 3]).is_none()); // Other owner mid-correction crossing.
        assert!(probe(&crossing, &[0, 1], from, [0.0; 3]).is_none()); // Even listed same-owner clear panel.
    }

    #[test]
    #[ignore = "requires pinned frozen-rest PB2 geometry and Unity run02"]
    fn pb2_roller_frozen_collinear_recovery_prototype() {
        use crate::motor::Capsule;
        use sl_physics::Filter;
        use sl_physics::data::{ColliderFile, ShapeData, WorldBuilder, box_transform};
        let read = |key, digest| {
            let bytes =
                std::fs::read(std::env::var_os(key).expect("explicit PB2 fixture")).unwrap();
            assert_eq!(format!("{:x}", Sha256::digest(&bytes)), digest);
            bytes
        };
        let authored: Artifact = serde_json::from_slice(&read(
            "SLRUSTED_PB2_ROLLER_FIXTURE",
            "aca61e66049250770e9f3ac3aaa5541978ea3d2d94446dd0ff77d7bd0f85396d",
        ))
        .unwrap();
        let colliders: ColliderFile = serde_json::from_slice(&read(
            "SLRUSTED_PB2_COLLIDERS_FIXTURE",
            "eec0c81657dafe40b1b9aad9f2ca93badf0f2894a26bb1190f6c62d13862ab8a",
        ))
        .unwrap();
        let auxiliary: serde_json::Value = serde_json::from_slice(&read(
            "SLRUSTED_PB2_ROLLER_AUX_FIXTURE",
            "20514862c44a8d75636149af78bf7bf077fa4a2067481f3d39198ab9034b8628",
        ))
        .unwrap();
        assert_eq!(auxiliary["rows"].as_array().unwrap().len(), 14);
        let roles: Vec<serde_json::Value> = serde_json::from_slice(&read(
            "SLRUSTED_PB2_ROLES_FIXTURE",
            "99c56d6cecf7a888056937663ba627be7a42fbdc40ef0fb7159166ff64ffeb3c",
        ))
        .unwrap();
        let m = &roles.iter().find(|r| r["object"] == "ClassDRole").unwrap()["movement"];
        let f = |k: &str| m[k].as_f64().unwrap() as f32;
        let capsule = Capsule {
            radius: f("radius"),
            height: f("height"),
            step_offset: f("step_offset"),
            skin_width: f("skin_width"),
        };
        let slope = f("slope_limit");
        assert_eq!(
            (
                capsule.radius,
                capsule.height,
                capsule.step_offset,
                capsule.skin_width,
                slope
            ),
            (0.36, 1.8, 0.22, 0.06, 45.0)
        );
        assert_eq!(m["controller_center"], serde_json::json!([0.0, 0.0, 0.0]));
        let raw = read(
            "SLRUSTED_PB2_ROLLER_CCT_MEASUREMENT",
            "830597fe6ab227acf3ee732b73f2a3e06348a60d0960ad44ccee5f8a5780b402",
        );
        let records: Vec<serde_json::Value> = std::str::from_utf8(&raw)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(records.len(), 849);
        assert!(
            records
                .iter()
                .all(|r| r["finite"] == true && r["version"] == "6000.4.11f1")
        );
        let mut checked = 0;
        for row in &authored.rows {
            let (id, first) = match row.source_key.as_str() {
                "sharedassets2.assets:391583" => ("391583", 3241),
                "sharedassets2.assets:396696" => ("396696", 3248),
                "sharedassets2.assets:420988" => ("420988", 3255),
                "sharedassets2.assets:402302" => ("402302", 391),
                "sharedassets2.assets:405657" => ("405657", 828),
                "sharedassets2.assets:408435" => ("408435", 835),
                "sharedassets2.assets:418584" => ("418584", 821),
                _ => panic!("unexpected PB2 row"),
            };
            let owns = |c: &sl_physics::data::ColliderData| {
                c.identity_source.as_deref() == Some(row.source_key.as_str())
                    && c.identity.as_deref() == Some(row.identity_path.as_str())
            };
            let room = "room:sharedassets2.assets:391249";
            let ids: Vec<_> = colliders.prefabs[room]
                .iter()
                .enumerate()
                .filter(|(_, c)| owns(c))
                .map(|(i, _)| i)
                .collect();
            assert_eq!(ids, (first..first + 7).collect::<Vec<_>>());
            let mut builder = WorldBuilder::new(&colliders);
            assert!(
                builder
                    .add_prefab_with_panels_filtered(
                        room,
                        [0.0; 3],
                        [0.0, 0.0, 0.0, 1.0],
                        1,
                        |_| 1,
                        |_| (vec![], [0.0; 3]),
                        owns
                    )
                    .unwrap()
            );
            let world = builder.build();
            assert_eq!(world.instances().len(), 7);
            let mask = world.layers().mask(&["Door"]);
            let allowed: Vec<_> = world
                .instances()
                .iter()
                .enumerate()
                .filter(|(_, inst)| {
                    mask & (1_u32 << inst.layer) != 0
                        && row.segments[1..].iter().any(|s| s.path == inst.path)
                })
                .map(|(i, _)| i)
                .collect();
            assert_eq!(allowed.len(), 5);
            // Signed outward-face offsets are explicit observations of these frozen slats,
            // not a tolerance permitting arbitrary staggered/noncoplanar panels.
            let (front1_minus_front2, front3_minus_front2) = match id {
                "391583" | "396696" => (0.006635666, None),
                "420988" => (0.006633759, None),
                "402302" => (0.004962921, Some(-0.000000954)),
                "405657" => (0.004884719, Some(0.0)),
                "408435" => (0.004885673, Some(-0.000000238)),
                "418584" => (0.004885673, Some(0.0)),
                _ => unreachable!(),
            };
            let slat = |index: usize| {
                world
                    .instances()
                    .iter()
                    .position(|i| i.path == row.segments[index].path)
                    .unwrap()
            };
            let mut seams = vec![(slat(1), slat(2), front1_minus_front2)];
            if let Some(delta) = front3_minus_front2 {
                seams.push((slat(3), slat(2), delta));
            }
            let values = |kind: &str, phase: &str| {
                let hits: Vec<_> = records
                    .iter()
                    .filter(|r| r["row"] == id && r["kind"] == kind && r["phase"] == phase)
                    .collect();
                assert_eq!(hits.len(), 1);
                hits[0]["values"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| v.as_str().unwrap().parse::<f32>().unwrap())
                    .collect::<Vec<_>>()
            };
            let a = values("approach", "closed");
            let v3 = |a: &[f32]| [a[0], a[1], a[2]];
            let n = v3(&a[3..6]);
            let p = v3(&a[12..15]);
            let near = |a, b| length(sub(a, b)) < 2e-4;
            let first_box = &colliders.prefabs[room][first];
            let ShapeData::Box { center, size } = &first_box.shape else {
                panic!("expected box")
            };
            let rest = box_transform(&Affine::from_rows(&first_box.matrix), *center, *size);
            let center = rest.point([0.0; 3]);
            let axis = rest.vector([1.0, 0.0, 0.0]);
            assert!(near(center, v3(&a[..3])) && near(n, unit([axis[0], 0.0, axis[2]]).unwrap()));
            assert!(
                near(p, add(center, scale(n, 0.1)))
                    && near(v3(&a[9..12]), add(center, scale(n, 1.2)))
            );
            for (phase, target) in [
                ("closed/inward", v3(&a[..3])),
                ("closed/retreat", v3(&a[9..12])),
            ] {
                let observed = values("controller_move", phase);
                assert!(
                    near(p, v3(&observed[..3]))
                        && near(p, v3(&observed[3..6]))
                        && near(target, v3(&observed[6..9]))
                );
                let expected = v3(&observed[9..12]);
                let (actual, correction) = frozen_collinear_recovery_probe(
                    &world,
                    Filter::solid(mask),
                    &allowed,
                    &seams,
                    &capsule,
                    slope,
                    RecoveryMotion {
                        normal: n,
                        from: p,
                        to: target,
                    },
                )
                .unwrap_or_else(|| panic!("{id} {phase} prototype eligibility HOLD"));
                eprintln!(
                    "PB2 frozen correction prototype {id} {phase} correction={correction} actual={actual:?} Unity={expected:?}"
                );
                assert!(
                    near(actual, expected),
                    "{id} {phase} prototype endpoint differs"
                );
                let half = (capsule.height / 2.0 - capsule.radius).max(0.0);
                let low = capsule.step_offset.min(2.0 * half);
                let origins = [
                    [actual[0], actual[1] - half + low, actual[2]],
                    [actual[0], actual[1] + half, actual[2]],
                ];
                assert!(
                    actual.iter().all(|v| v.is_finite())
                        && correction.is_finite()
                        && origins.iter().all(|&origin| {
                            !world.check_sphere(origin, capsule.radius, Filter::solid(mask))
                        }),
                    "{id} {phase} prototype endpoint must have clear real-radius samples"
                );
                let repeat_target = add(actual, sub(target, p));
                let repeat_delta = sub(repeat_target, actual);
                let repeat_along = dot(repeat_delta, n);
                assert!(
                    repeat_along.abs() >= 2e-4
                        && length(sub(repeat_delta, scale(n, repeat_along))) < 2e-4
                        && frozen_collinear_recovery_probe(
                            &world,
                            Filter::solid(mask),
                            &allowed,
                            &seams,
                            &capsule,
                            slope,
                            RecoveryMotion {
                                normal: n,
                                from: actual,
                                to: repeat_target
                            },
                        )
                        .is_none(),
                    "{id} {phase} clear endpoint must not need another recovery"
                );
                checked += 1;
            }
        }
        // Direct prototype parity only; live motor, animated nonuniform shape and callbacks unchanged.
        assert_eq!(checked, 14);
    }
}
