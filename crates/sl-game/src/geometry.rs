//! Vector math in Unity's conventions (left-handed, y up; yaw about y, positive pitch looks up),
//! for the checks the server makes about where players look.

use mirror_proto::{NetworkReader, NetworkWriter, ReadError};

pub type Vec3 = [f32; 3];

pub fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn scale(a: Vec3, k: f32) -> Vec3 {
    [a[0] * k, a[1] * k, a[2] * k]
}

pub fn dot(a: Vec3, b: Vec3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn length(a: Vec3) -> f32 {
    dot(a, a).sqrt()
}

pub fn sqr_distance(a: Vec3, b: Vec3) -> f32 {
    let d = sub(a, b);
    dot(d, d)
}

/// `Vector3.normalized`: zero for tiny vectors.
pub fn normalized(a: Vec3) -> Vec3 {
    let m = length(a);
    if m > 1e-5 {
        scale(a, 1.0 / m)
    } else {
        [0.0; 3]
    }
}

/// `Quaternion * Vector3`.
pub fn rotate(q: [f32; 4], v: Vec3) -> Vec3 {
    let [x, y, z, w] = q;
    let t = [
        2.0 * (y * v[2] - z * v[1]),
        2.0 * (z * v[0] - x * v[2]),
        2.0 * (x * v[1] - y * v[0]),
    ];
    [
        v[0] + w * t[0] + (y * t[2] - z * t[1]),
        v[1] + w * t[1] + (z * t[0] - x * t[2]),
        v[2] + w * t[2] + (x * t[1] - y * t[0]),
    ]
}

/// `Quaternion.Inverse` for a unit quaternion.
pub fn conjugate(q: [f32; 4]) -> [f32; 4] {
    [-q[0], -q[1], -q[2], q[3]]
}

/// Mirror ReadQuaternion for an FPC backtracking claim.
pub(crate) fn read_claim_rotation(r: &mut NetworkReader) -> Result<[f32; 4], ReadError> {
    let q = r.read_quaternion()?;
    let norm = q.iter().map(|x| x * x).sum::<f32>();
    if !norm.is_finite() || norm < f32::EPSILON * f32::EPSILON {
        return Err(ReadError::InvalidData("invalid FPC rotation"));
    }
    Ok(normalize_quaternion(q))
}

/// `Quaternion.normalized` (identity for a zero quaternion).
pub fn normalize_quaternion(q: [f32; 4]) -> [f32; 4] {
    let m = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if m < f32::EPSILON {
        [0.0, 0.0, 0.0, 1.0]
    } else {
        q.map(|c| c / m)
    }
}

/// `LowPrecisionQuaternion.Value`: four signed bytes over 127, normalized.
pub fn read_low_precision_quaternion(r: &mut NetworkReader) -> Result<[f32; 4], ReadError> {
    let q = [r.read_i8()?, r.read_i8()?, r.read_i8()?, r.read_i8()?].map(|c| c as f32 / 127.0);
    Ok(normalize_quaternion(q))
}

/// `LowPrecisionQuaternion`'s constructor: each component times 127, truncated to a signed byte.
pub fn write_low_precision_quaternion(w: &mut NetworkWriter, q: [f32; 4]) {
    for c in q {
        w.write_i8((c * 127.0) as i8);
    }
}

/// `Quaternion.Euler(0, yaw, 0)`.
pub fn yaw_rotation(yaw: f32) -> [f32; 4] {
    let h = yaw.to_radians() / 2.0;
    [0.0, h.sin(), 0.0, h.cos()]
}

/// `Quaternion.eulerAngles.y`: the heading of the rotated forward axis, in degrees `0..360`.
/// `FpcMouseLook` and `RelativePositioning` recover a yaw with it after composing a waypoint
/// rotation, so it has to agree with `Quaternion.Euler`.
pub fn yaw_of(rotation: [f32; 4]) -> f32 {
    let forward = rotate(rotation, [0.0, 0.0, 1.0]);
    let yaw = forward[0].atan2(forward[2]).to_degrees();
    if yaw < 0.0 { yaw + 360.0 } else { yaw }
}

/// `Quaternion.eulerAngles.x`: the pitch of the rotated forward axis, positive up.
pub fn pitch_of(rotation: [f32; 4]) -> f32 {
    let forward = rotate(rotation, [0.0, 0.0, 1.0]);
    forward[1].asin().to_degrees()
}

/// `a * b`.
pub fn multiply(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let [ax, ay, az, aw] = a;
    let [bx, by, bz, bw] = b;
    [
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by + ay * bw + az * bx - ax * bz,
        aw * bz + az * bw + ax * by - ay * bx,
        aw * bw - ax * bx - ay * by - az * bz,
    ]
}

/// `Quaternion.Euler(x, y, z)` in degrees: z, then x, then y.
pub fn euler(x: f32, y: f32, z: f32) -> [f32; 4] {
    let axis = |a: f32, i: usize| {
        let h = a.to_radians() / 2.0;
        let mut q = [0.0, 0.0, 0.0, h.cos()];
        q[i] = h.sin();
        q
    };
    multiply(multiply(axis(y, 1), axis(x, 0)), axis(z, 2))
}

/// `Quaternion.eulerAngles` in degrees (Unity's Z-X-Y extraction), each in `[0, 360)`.
pub fn euler_angles(q: [f32; 4]) -> Vec3 {
    let [x, y, z, w] = normalize_quaternion(q);
    // Rotation matrix rows (Unity is left-handed; the matrix matches `euler` above).
    let m00 = 1.0 - 2.0 * (y * y + z * z);
    let m02 = 2.0 * (x * z + y * w);
    let m10 = 2.0 * (x * y + z * w);
    let m11 = 1.0 - 2.0 * (x * x + z * z);
    let m12 = 2.0 * (y * z - x * w);
    let m20 = 2.0 * (x * z - y * w);
    let m22 = 1.0 - 2.0 * (x * x + y * y);
    let (mut ex, ey, ez);
    let sx = (-m12).clamp(-1.0, 1.0);
    if sx.abs() < 0.9999999 {
        ex = sx.asin().to_degrees();
        ey = m10.atan2(m11).to_degrees();
        ez = m02.atan2(m22).to_degrees();
    } else {
        // Gimbal lock: Unity folds the y rotation into z.
        ex = sx.asin().to_degrees();
        ey = m20.atan2(m00).to_degrees();
        ez = 0.0;
    }
    let positive = |a: f32| if a < -0.0001 { a + 360.0 } else { a };
    ex = positive(ex);
    [ex, positive(ey), positive(ez)]
}

/// `HitscanHitregModuleBase.RandomizeRay`: the direction turned by up to `angle` degrees, the
/// larger of two random draws scaling a random point in the unit ball.
pub fn spread(dir: Vec3, angle: f32, rng: &mut impl rand::Rng) -> Vec3 {
    if angle <= 0.0 {
        return dir;
    }
    let k = rng.r#gen::<f32>().max(rng.r#gen::<f32>());
    let v = loop {
        let p: Vec3 = std::array::from_fn(|_| rng.gen_range(-1.0f32..=1.0));
        if dot(p, p) <= 1.0 {
            break scale(p, k * angle);
        }
    };
    normalized(rotate(euler(v[0], v[1], v[2]), dir))
}

/// `Vector2.Angle`, degrees.
pub fn angle_2d(a: [f32; 2], b: [f32; 2]) -> f32 {
    let denominator = ((a[0] * a[0] + a[1] * a[1]) * (b[0] * b[0] + b[1] * b[1])).sqrt();
    if denominator < 1e-15 {
        return 0.0;
    }
    let d = ((a[0] * b[0] + a[1] * b[1]) / denominator).clamp(-1.0, 1.0);
    d.acos().to_degrees()
}

/// `Mathf.MoveTowards`.
pub fn move_towards(current: f32, target: f32, max_delta: f32) -> f32 {
    if (target - current).abs() <= max_delta {
        target
    } else {
        current + (target - current).signum() * max_delta
    }
}

/// A first person camera: `PlayerCameraReference` with the hub rotated by the yaw and the camera
/// pitched by the vertical look (`FpcMouseLook`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub position: Vec3,
    /// Degrees about y.
    pub yaw: f32,
    /// Degrees, positive up.
    pub pitch: f32,
}

impl Camera {
    pub fn forward(&self) -> Vec3 {
        let (sy, cy) = self.yaw.to_radians().sin_cos();
        let (sp, cp) = self.pitch.to_radians().sin_cos();
        [sy * cp, sp, cy * cp]
    }

    pub fn right(&self) -> Vec3 {
        let (sy, cy) = self.yaw.to_radians().sin_cos();
        [cy, 0.0, -sy]
    }

    /// `Transform.up` of the pitched camera. The hub's yaw and the camera's pitch give
    /// `cross(forward, right)`; it is not the world's `[0, 1, 0]` when pitch is non-zero.
    pub fn up(&self) -> Vec3 {
        let (sy, cy) = self.yaw.to_radians().sin_cos();
        let (sp, cp) = self.pitch.to_radians().sin_cos();
        [-sy * sp, cp, -cy * sp]
    }

    /// The hub's `transform.forward` (yaw only).
    pub fn body_forward(&self) -> Vec3 {
        let (sy, cy) = self.yaw.to_radians().sin_cos();
        [sy, 0.0, cy]
    }

    /// `Transform.InverseTransformPoint`.
    pub fn inverse_transform_point(&self, point: Vec3) -> Vec3 {
        let d = sub(point, self.position);
        let (sy, cy) = self.yaw.to_radians().sin_cos();
        let (sp, cp) = self.pitch.to_radians().sin_cos();
        let x = d[0] * cy - d[2] * sy;
        let z = d[0] * sy + d[2] * cy;
        [x, d[1] * cp - z * sp, d[1] * sp + z * cp]
    }
}

/// Axis-aligned bounds (`UnityEngine.Bounds` by min and max).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub min: Vec3,
    pub max: Vec3,
}

impl Bounds {
    pub fn contains(&self, p: Vec3) -> bool {
        (0..3).all(|i| (self.min[i]..=self.max[i]).contains(&p[i]))
    }

    pub fn point(p: Vec3) -> Self {
        Self { min: p, max: p }
    }

    pub fn encapsulate(&mut self, p: Vec3) {
        self.min = std::array::from_fn(|i| self.min[i].min(p[i]));
        self.max = std::array::from_fn(|i| self.max[i].max(p[i]));
    }

    pub fn closest_point(&self, p: Vec3) -> Vec3 {
        std::array::from_fn(|i| p[i].clamp(self.min[i], self.max[i]))
    }

    pub fn sqr_distance(&self, p: Vec3) -> f32 {
        sqr_distance(self.closest_point(p), p)
    }
}

/// The distance along a ray (unit `dir`) to an upright capsule, if it is hit within `max`.
pub fn ray_capsule(
    origin: Vec3,
    dir: Vec3,
    max: f32,
    center: Vec3,
    half_height: f32,
    radius: f32,
) -> Option<f32> {
    // Closest approach between the ray and the capsule's segment, then a sphere test there.
    let half_segment = (half_height - radius).max(0.0);
    let a = add(center, [0.0, -half_segment, 0.0]);
    let b = add(center, [0.0, half_segment, 0.0]);
    let steps = 32;
    let mut best: Option<f32> = None;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let c = add(a, scale(sub(b, a), t));
        if let Some(d) = ray_sphere(origin, dir, c, radius)
            && d <= max
        {
            best = Some(best.map_or(d, |b: f32| b.min(d)));
        }
    }
    best
}

fn ray_sphere(origin: Vec3, dir: Vec3, center: Vec3, radius: f32) -> Option<f32> {
    let oc = sub(origin, center);
    let b = dot(oc, dir);
    let c = dot(oc, oc) - radius * radius;
    if c <= 0.0 {
        return Some(0.0);
    }
    let disc = b * b - c;
    if disc < 0.0 || b > 0.0 {
        return None;
    }
    Some(-b - disc.sqrt())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Vec3, b: Vec3) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-4)
    }

    /// Public Unity pose primitive, lifecycle step 4, raw float bits from the retained
    /// PB2 authored-transform measurement; no claim about the full grapple simulation.
    #[test]
    fn measured_attachment_jump_pose_composition() {
        let previous_position = [0xbdcf_7d98, 0xbf89_a4be, 0xbe4d_d08c].map(f32::from_bits);
        let previous_rotation = [0x8000_0000, 0x3e05_a8a9, 0x8000_0000, 0x3f7d_cf55]
            .map(f32::from_bits);
        let attachment_position = [0x4079_768c, 0xbf88_5d10, 0xbe2f_1968].map(f32::from_bits);
        let attachment_rotation = [0x8000_0000, 0x3e31_d0d5, 0x8000_0000, 0x3f7c_1c5d]
            .map(f32::from_bits);
        let root_position = [0xbe07_c4f6, 0xbf89_a4be, 0xbe4e_51e3].map(f32::from_bits);
        let root_rotation = [0x8000_0000, 0xbe14_545c, 0x8000_0000, 0x3f7d_4cce]
            .map(f32::from_bits);
        let measured_position = [0x4077_7768, 0xbf88_5d10, 0xbe2c_cfbd].map(f32::from_bits);
        let measured_rotation = [0x8000_0000, 0xbdcf_fc81, 0x8000_0000, 0x3f7e_ad2b]
            .map(f32::from_bits);

        let attachment_delta = multiply(attachment_rotation, conjugate(previous_rotation));
        let mut position = add(
            attachment_position,
            rotate(attachment_delta, sub(root_position, previous_position)),
        );
        position[1] = attachment_position[1];
        let rotation = normalize_quaternion(multiply(attachment_delta, root_rotation));
        assert!(close(position, measured_position));
        // Orientation is invariant to quaternion sign and the Transform readback normalizes.
        for axis in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] {
            assert!(close(
                rotate(rotation, axis),
                rotate(normalize_quaternion(measured_rotation), axis),
            ));
        }
    }

    #[test]
    fn camera_axes() {
        let cam = Camera {
            position: [0.0; 3],
            yaw: 90.0,
            pitch: 0.0,
        };
        assert!(close(cam.forward(), [1.0, 0.0, 0.0]));
        assert!(close(cam.right(), [0.0, 0.0, -1.0]));
        assert!(close(cam.up(), [0.0, 1.0, 0.0]));
        assert!(close(
            cam.inverse_transform_point([5.0, 0.0, 0.0]),
            [0.0, 0.0, 5.0]
        ));
        let up = Camera { pitch: 90.0, ..cam };
        assert!(close(up.forward(), [0.0, 1.0, 0.0]));
        assert!(close(
            up.inverse_transform_point([0.0, 3.0, 0.0]),
            [0.0, 0.0, 3.0]
        ));
        // The camera's rotation, Euler(0, yaw, 0) * Euler(-pitch, 0, 0), turns +z into forward.
        let tilted = Camera { pitch: 30.0, ..cam };
        assert!(close(tilted.up(), [-0.5, 0.866_025_4, 0.0]));
        let half = (-30.0f32).to_radians() / 2.0;
        let q = multiply(yaw_rotation(90.0), [half.sin(), 0.0, 0.0, half.cos()]);
        assert!(close(rotate(q, [0.0, 0.0, 1.0]), tilted.forward()));
    }

    #[test]
    fn angles_and_hits() {
        assert!((angle_2d([0.0, 1.0], [1.0, 1.0]) - 45.0).abs() < 1e-3);
        assert_eq!(move_towards(3.0, 0.0, 1.0), 2.0);
        assert_eq!(move_towards(0.5, 0.0, 1.0), 0.0);
        let hit = ray_capsule([0.0, 0.0, -2.0], [0.0, 0.0, 1.0], 5.0, [0.0; 3], 0.9, 0.36);
        assert!((hit.unwrap() - 1.64).abs() < 1e-3);
        assert!(ray_capsule([0.0, 0.0, -2.0], [0.0, 0.0, 1.0], 1.0, [0.0; 3], 0.9, 0.36).is_none());
        assert!(ray_capsule([0.0, 2.0, -2.0], [0.0, 0.0, 1.0], 5.0, [0.0; 3], 0.9, 0.36).is_none());
        let mut b = Bounds::point([0.0; 3]);
        b.encapsulate([1.0, 2.0, 0.0]);
        assert_eq!(b.closest_point([5.0, -1.0, 0.0]), [1.0, 0.0, 0.0]);
    }
}
