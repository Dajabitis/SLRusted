//! The vector math of Unity's transforms (left-handed, y up).

pub(crate) mod transform;

pub type Vec3 = [f32; 3];

pub fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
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

/// `Quaternion.normalized` (identity for a zero quaternion).
pub fn normalize_quaternion(q: [f32; 4]) -> [f32; 4] {
    let m = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if m < f32::EPSILON {
        [0.0, 0.0, 0.0, 1.0]
    } else {
        q.map(|c| c / m)
    }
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

/// `Quaternion.eulerAngles`, each from -180 to 180.
pub fn euler_angles(q: [f32; 4]) -> Vec3 {
    let forward = rotate(q, [0.0, 0.0, 1.0]);
    let right = rotate(q, [1.0, 0.0, 0.0]);
    let up = rotate(q, [0.0, 1.0, 0.0]);
    let level = forward[0].hypot(forward[2]);
    let x = (-forward[1]).atan2(level);
    // Looking straight up or down, turning and rolling are the same.
    let (y, z) = if level > 1e-5 {
        (forward[0].atan2(forward[2]), right[1].atan2(up[1]))
    } else {
        ((-right[2]).atan2(right[0]), 0.0)
    };
    [x, y, z].map(f32::to_degrees)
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
