//! Server TRS; quaternion order is XYZW. Scale is component-wise (no shear).
use super::{Error, Result};

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pose {
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
}

impl Default for Pose {
    fn default() -> Self {
        Self {
            position: [0.; 3],
            rotation: [0., 0., 0., 1.],
            scale: [1.; 3],
        }
    }
}

fn multiply([x, y, z, w]: [f32; 4], [a, b, c, d]: [f32; 4]) -> [f32; 4] {
    [
        w * a + x * d + y * c - z * b,
        w * b + y * d + z * a - x * c,
        w * c + z * d + x * b - y * a,
        w * d - x * a - y * b - z * c,
    ]
}
fn inverse([x, y, z, w]: [f32; 4]) -> [f32; 4] {
    [-x, -y, -z, w]
}
fn rotate(q: [f32; 4], [x, y, z]: [f32; 3]) -> [f32; 3] {
    let [a, b, c, _] = multiply(multiply(q, [x, y, z, 0.]), inverse(q));
    [a, b, c]
}

impl Pose {
    pub(super) fn validate(mut self) -> Result<Self> {
        let n = self.rotation.iter().map(|x| x * x).sum::<f32>().sqrt();
        if !n.is_finite()
            || n < 1e-6
            || self.position.iter().any(|v| !v.is_finite())
            || self.scale.iter().any(|v| !v.is_finite() || *v <= 0.)
        {
            return Err(Error::InvalidTransform);
        }
        self.rotation = self.rotation.map(|v| v / n);
        Ok(self)
    }
    pub(super) fn compose(self, local: Self) -> Result<Self> {
        let p = rotate(
            self.rotation,
            std::array::from_fn(|i| local.position[i] * self.scale[i]),
        );
        Self {
            position: std::array::from_fn(|i| p[i] + self.position[i]),
            rotation: multiply(self.rotation, local.rotation),
            scale: std::array::from_fn(|i| self.scale[i] * local.scale[i]),
        }
        .validate()
    }
    pub(super) fn relative(self, world: Self) -> Result<Self> {
        let q = inverse(self.rotation);
        let p = rotate(
            q,
            std::array::from_fn(|i| world.position[i] - self.position[i]),
        );
        Self {
            position: std::array::from_fn(|i| p[i] / self.scale[i]),
            rotation: multiply(q, world.rotation),
            scale: std::array::from_fn(|i| world.scale[i] / self.scale[i]),
        }
        .validate()
    }
}
