//! Unity's transform hierarchy, flattened: world pose and lossy scale of nested objects.

use crate::math::{Vec3, add, conjugate, euler, multiply, normalize_quaternion, rotate};

/// A world transform. The basis keeps what position, rotation and lossy scale cannot: the
/// shear of a rotated child under a non-uniformly scaled parent still moves its children.
#[derive(Clone, Copy, Debug)]
pub struct Transform {
    pub position: Vec3,
    pub rotation: [f32; 4],
    /// The images of the local x, y and z axes.
    basis: [Vec3; 3],
}

impl Transform {
    pub fn new(position: Vec3, rotation: [f32; 4], scale: Vec3) -> Self {
        let rotation = normalize_quaternion(rotation);
        Self {
            position,
            rotation,
            basis: axes(rotation, scale),
        }
    }

    /// `Transform.TransformPoint`.
    pub fn point(&self, local: Vec3) -> Vec3 {
        add(self.position, self.vector(local))
    }

    fn vector(&self, v: Vec3) -> Vec3 {
        std::array::from_fn(|row| (0..3).map(|axis| self.basis[axis][row] * v[axis]).sum())
    }

    /// `Transform.InverseTransformPoint` of an unscaled transform, as every room root is.
    pub fn inverse_point_unscaled(&self, world: Vec3) -> Vec3 {
        let offset = std::array::from_fn(|i| world[i] - self.position[i]);
        rotate(conjugate(self.rotation), offset)
    }

    /// `Transform.lossyScale`: the diagonal of the basis seen from the world rotation.
    pub fn lossy_scale(&self) -> Vec3 {
        let inverse = conjugate(self.rotation);
        std::array::from_fn(|axis| rotate(inverse, self.basis[axis])[axis])
    }

    /// The images of the local axes seen from the world rotation, when a lossy scale cannot stand
    /// in for them: a turned child of a non-uniformly scaled parent is sheared.
    pub fn shear(&self) -> Option<[Vec3; 3]> {
        let inverse = conjugate(self.rotation);
        let axes = self.basis.map(|axis| rotate(inverse, axis));
        let (mut off, mut largest) = (0.0f32, 0.0f32);
        for (i, axis) in axes.iter().enumerate() {
            for (row, value) in axis.iter().enumerate() {
                largest = largest.max(value.abs());
                if row != i {
                    off = off.max(value.abs());
                }
            }
        }
        // Less than this is rounding, or too little to see.
        (off > (largest * 1e-4).max(2e-5)).then_some(axes)
    }

    /// How large a box around a local box of this size is that is not turned.
    pub fn bounds(&self, size: Vec3) -> Vec3 {
        let side = |row: usize, axis: usize| (self.basis[axis][row] * size[axis]).abs();
        std::array::from_fn(|row| (0..3).map(|axis| side(row, axis)).sum())
    }

    /// A child with a local position, Euler angles in degrees and scale.
    pub fn child(&self, position: Vec3, euler_angles: Vec3, scale: Vec3) -> Self {
        let [x, y, z] = euler_angles;
        self.turned_child(position, euler(x, y, z), scale)
    }

    /// A child with a local position, unit quaternion and scale.
    pub fn turned_child(&self, position: Vec3, local: [f32; 4], scale: Vec3) -> Self {
        // Under a mirrored parent Unity mirrors the child's rotation too. A rotation axis is a
        // pseudovector, so each component flips with the other two axes' signs.
        let [sx, sy, sz] = self.lossy_scale().map(|s| if s < 0.0 { -1.0 } else { 1.0 });
        let mirrored = [
            local[0] * sy * sz,
            local[1] * sx * sz,
            local[2] * sx * sy,
            local[3],
        ];
        Self {
            position: self.point(position),
            rotation: normalize_quaternion(multiply(self.rotation, mirrored)),
            basis: axes(local, scale).map(|axis| self.vector(axis)),
        }
    }
}

fn axes(rotation: [f32; 4], scale: Vec3) -> [Vec3; 3] {
    std::array::from_fn(|i| {
        let mut axis = [0.0; 3];
        axis[i] = scale[i];
        rotate(rotation, axis)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Vec3, b: Vec3) {
        assert!(
            a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-4),
            "{a:?} != {b:?}"
        );
    }

    #[test]
    fn children_follow_a_rotated_and_scaled_parent() {
        // Unity's +90 degree yaw takes +Z to +X.
        let parent = Transform::new([10.0, 0.0, 0.0], euler(0.0, 90.0, 0.0), [2.0; 3]);
        let child = parent.child([0.0, 1.0, 3.0], [0.0; 3], [1.0, 2.0, 3.0]);
        close(child.position, [16.0, 2.0, 0.0]);
        close(child.lossy_scale(), [2.0, 4.0, 6.0]);
        close(rotate(child.rotation, [0.0, 0.0, 1.0]), [1.0, 0.0, 0.0]);
        close(
            parent.inverse_point_unscaled([10.0, 0.0, -1.0]),
            [1.0, 0.0, 0.0],
        );
    }

    #[test]
    fn a_mirrored_parent_mirrors_the_child_shape() {
        let parent = Transform::new([0.0; 3], [0.0, 0.0, 0.0, 1.0], [-1.0, 1.0, 1.0]);
        let child = parent.child([1.0, 0.0, 0.0], [0.0, 30.0, 0.0], [2.0, 1.0, 5.0]);
        close(child.position, [-1.0, 0.0, 0.0]);
        // Position, rotation and scale alone rebuild every corner of the mirrored child.
        let rebuilt = Transform::new(child.position, child.rotation, child.lossy_scale());
        for corner in [[0.5, 0.5, 0.5], [0.5, -0.5, -0.5], [-0.5, 0.5, 0.5]] {
            close(rebuilt.point(corner), child.point(corner));
        }
    }
}
