//! Candidate PB2 animator-root motion. The existing PB1 articulation is not
//! switched until the PB2 animation attachment and terminal pose are verified.

use crate::geometry::{
    Vec3, add, conjugate, dot, length, multiply, normalize_quaternion, rotate, scale, sub,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub position: Vec3,
    pub rotation: [f32; 4],
}

#[derive(Clone, Copy, Default)]
pub struct Dragger {
    last: Option<(Pose, Pose)>,
    lateral_velocity: Vec3,
    angular_velocity: Vec3,
}

impl Dragger {
    /// Loss of a usable attachment invalidates motion history and momentum.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Inputs are animator poses, not player-origin or historical rig offsets.
    pub fn update(&mut self, current: Pose, attachment: Pose, dt: f32) -> Option<Pose> {
        fn checked(pose: Pose) -> Option<Pose> {
            let norm = pose.rotation.iter().map(|x| x * x).sum::<f32>();
            (pose.position.into_iter().all(f32::is_finite)
                && norm.is_finite()
                && norm > f32::EPSILON)
                .then(|| Pose {
                    position: pose.position,
                    rotation: normalize_quaternion(pose.rotation),
                })
        }

        if !dt.is_finite() || dt <= 0. {
            return None;
        }
        let current = checked(current)?;
        let attachment = checked(attachment)?;
        let mut next = *self;
        let mut pose = next.last.map_or(current, |(pose, _)| pose);

        let previous = next.last.map(|(_, previous)| previous);
        let snap = previous.filter(|previous| {
            let shift = sub(attachment.position, previous.position);
            dot(shift, shift) > 9.
        });
        if let Some(previous) = snap {
            let delta = multiply(attachment.rotation, conjugate(previous.rotation));
            pose.position = add(
                attachment.position,
                rotate(delta, sub(pose.position, previous.position)),
            );
            pose.rotation = multiply(delta, pose.rotation);
            next.lateral_velocity = [0.; 3];
            next.angular_velocity = [0.; 3];
        }

        pose.position[1] = attachment.position[1];
        if snap.is_none() {
            pose.position = damp(
                pose.position,
                attachment.position,
                &mut next.lateral_velocity,
                0.03,
                dt,
            );
            let delta =
                normalize_quaternion(multiply(pose.rotation, conjugate(attachment.rotation)));
            let delta = if delta[3] < 0. {
                delta.map(|v| -v)
            } else {
                delta
            };
            let axis = [delta[0], delta[1], delta[2]];
            let axis_len = length(axis);
            let error = if axis_len > f32::EPSILON {
                scale(axis, 2. * axis_len.atan2(delta[3]) / axis_len)
            } else {
                [0.; 3]
            };
            let error = damp(error, [0.; 3], &mut next.angular_velocity, 0.12, dt);
            let angle = length(error);
            if angle > 0. {
                let v = scale(error, (angle * 0.5).sin() / angle);
                pose.rotation =
                    multiply([v[0], v[1], v[2], (angle * 0.5).cos()], attachment.rotation);
            } else {
                pose.rotation = attachment.rotation;
            }
        }

        pose = checked(pose)?;
        if !next
            .lateral_velocity
            .into_iter()
            .chain(next.angular_velocity)
            .all(f32::is_finite)
        {
            return None;
        }
        next.last = Some((pose, attachment));
        *self = next;
        Some(pose)
    }
}

/// Critically damped vector approximation. Exact Unity frame parity still
/// requires a sampled PB2 animator trace.
fn damp(current: Vec3, target: Vec3, velocity: &mut Vec3, time: f32, dt: f32) -> Vec3 {
    let omega = 2. / time;
    let x = omega * dt;
    let decay = 1. / (1. + x + 0.48 * x * x + 0.235 * x * x * x);
    let offset = sub(current, target);
    let step = scale(add(*velocity, scale(offset, omega)), dt);
    *velocity = scale(sub(*velocity, scale(step, omega)), decay);
    let result = add(target, scale(add(offset, step), decay));
    if dot(sub(target, current), sub(result, target)) > 0. {
        *velocity = [0.; 3];
        target
    } else {
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::yaw_rotation;

    fn pose(x: f32, y: f32, yaw: f32) -> Pose {
        Pose {
            position: [x, y, 0.],
            rotation: yaw_rotation(yaw),
        }
    }

    #[test]
    fn unity_measured_pose_primitive_trace() {
        // Exact raw float bits from the retained two-scenario Unity primitive, not game poses.
        struct Sample {
            flags: (bool, bool, bool), // eligible, previous state, discontinuity branch
            current: [u32; 7],
            attachment: [u32; 7],
            expected: [u32; 7],
        }
        fn decode(bits: [u32; 7]) -> Pose {
            let [x, y, z, rx, ry, rz, rw] = bits.map(f32::from_bits);
            Pose {
                position: [x, y, z],
                rotation: [rx, ry, rz, rw],
            }
        }
        let continuous = [
            Sample {
                flags: (true, false, false),
                current: [0xbe77_f62c, 0xbf93_e22e, 0xbda2_877e, 0x8000_0000, 0xbe31_d0d5, 0x8000_0000, 0x3f7c_1c5d],
                attachment: [0xbdbc_b924, 0xbf8d_7bc8, 0xbe8f_0846, 0x8000_0000, 0x8000_0000, 0x8000_0000, 0x3f80_0000],
                expected: [0xbe49_8500, 0xbf8d_7bc8, 0xbe0f_2ff9, 0x8000_0000, 0xbe2c_33c9, 0x8000_0000, 0x3f7c_5aae],
            },
            Sample {
                flags: (true, true, false),
                current: [0xbe49_8500, 0xbf8d_7bc8, 0xbe0f_2ff9, 0x8000_0000, 0xbe2c_33c9, 0x8000_0000, 0x3f7c_5aae],
                attachment: [0xbdc4_e8ce, 0xbf8c_341a, 0xbe82_b22b, 0x8000_0000, 0x3d32_aa3e, 0x8000_0000, 0x3f7f_c1a0],
                expected: [0xbe15_a608, 0xbf8c_341a, 0xbe4e_89f1, 0x8000_0000, 0xbe1d_8a3e, 0x8000_0000, 0x3f7c_f3c5],
            },
            Sample {
                flags: (true, true, false),
                current: [0xbe15_a608, 0xbf8c_341a, 0xbe4e_89f1, 0x8000_0000, 0xbe1d_8a3e, 0x8000_0000, 0x3f7c_f3c5],
                attachment: [0xbdcb_4907, 0xbf8a_ec6c, 0xbe6a_9cea, 0x8000_0000, 0x3db2_7eb5, 0x8000_0000, 0x3f7f_069e],
                expected: [0xbdf3_ff4f, 0xbf8a_ec6c, 0xbe65_f32e, 0x8000_0000, 0xbe07_e68e, 0x8000_0000, 0x3f7d_bc49],
            },
            Sample {
                flags: (true, true, false),
                current: [0xbdf3_ff4f, 0xbf8a_ec6c, 0xbe65_f32e, 0x8000_0000, 0xbe07_e68e, 0x8000_0000, 0x3f7d_bc49],
                attachment: [0xbdcf_7d98, 0xbf89_a4be, 0xbe4d_d08c, 0x8000_0000, 0x3e05_a8a9, 0x8000_0000, 0x3f7d_cf55],
                expected: [0xbddc_fab7, 0xbf89_a4be, 0xbe61_e3b6, 0x8000_0000, 0xbdd9_bc34, 0x8000_0000, 0x3f7e_8c92],
            },
        ];
        let lifecycle = [
            Sample {
                flags: (true, false, false),
                current: [0xbe77_f62c, 0xbf93_e22e, 0xbda2_877e, 0x8000_0000, 0xbe31_d0d5, 0x8000_0000, 0x3f7c_1c5d],
                attachment: [0xbdbc_b924, 0xbf8d_7bc8, 0xbe8f_0846, 0x8000_0000, 0x8000_0000, 0x8000_0000, 0x3f80_0000],
                expected: [0xbe49_8500, 0xbf8d_7bc8, 0xbe0f_2ff9, 0x8000_0000, 0xbe2c_33c9, 0x8000_0000, 0x3f7c_5aae],
            },
            Sample {
                flags: (true, true, false),
                current: [0xbe49_8500, 0xbf8d_7bc8, 0xbe0f_2ff9, 0x8000_0000, 0xbe2c_33c9, 0x8000_0000, 0x3f7c_5aae],
                attachment: [0xbdc4_e8ce, 0xbf8c_341a, 0xbe82_b22b, 0x8000_0000, 0x3d32_aa3e, 0x8000_0000, 0x3f7f_c1a0],
                expected: [0xbe15_a608, 0xbf8c_341a, 0xbe4e_89f1, 0x8000_0000, 0xbe1d_8a3e, 0x8000_0000, 0x3f7c_f3c5],
            },
            Sample {
                flags: (false, true, false),
                current: [0xbe15_a608, 0xbf8c_341a, 0xbe4e_89f1, 0x8000_0000, 0xbe1d_8a3e, 0x8000_0000, 0x3f7c_f3c5],
                attachment: [0xbdcb_4907, 0xbf8a_ec6c, 0xbe6a_9cea, 0x8000_0000, 0x3db2_7eb5, 0x8000_0000, 0x3f7f_069e],
                expected: [0xbe15_a608, 0xbf8c_341a, 0xbe4e_89f1, 0x8000_0000, 0xbe1d_8a3e, 0x8000_0000, 0x3f7c_f3c5],
            },
            Sample {
                flags: (true, false, false),
                current: [0xbe15_a608, 0xbf8c_341a, 0xbe4e_89f1, 0x8000_0000, 0xbe1d_8a3e, 0x8000_0000, 0x3f7c_f3c5],
                attachment: [0xbdcf_7d98, 0xbf89_a4be, 0xbe4d_d08c, 0x8000_0000, 0x3e05_a8a9, 0x8000_0000, 0x3f7d_cf55],
                expected: [0xbe07_c4f6, 0xbf89_a4be, 0xbe4e_51e3, 0x8000_0000, 0xbe14_545c, 0x8000_0000, 0x3f7d_4cce],
            },
            Sample {
                flags: (true, true, true),
                current: [0xbe07_c4f6, 0xbf89_a4be, 0xbe4e_51e3, 0x8000_0000, 0xbe14_545c, 0x8000_0000, 0x3f7d_4cce],
                attachment: [0x4079_768c, 0xbf88_5d10, 0xbe2f_1968, 0x8000_0000, 0x3e31_d0d5, 0x8000_0000, 0x3f7c_1c5d],
                expected: [0x4077_7768, 0xbf88_5d10, 0xbe2c_cfbd, 0x8000_0000, 0xbdcf_fc81, 0x8000_0000, 0x3f7e_ad2b],
            },
        ];
        for (scenario, samples) in [
            ("continuous", continuous.as_slice()),
            ("lifecycle", lifecycle.as_slice()),
        ] {
            let mut dragger = Dragger::default();
            for (index, sample) in samples.iter().enumerate() {
                let (eligible, previous, snapped) = sample.flags;
                assert_eq!(dragger.last.is_some(), previous, "{scenario} {index}");
                if !eligible {
                    assert_eq!(sample.current, sample.expected);
                    dragger.reset();
                    assert!(dragger.last.is_none());
                    assert_eq!(dragger.lateral_velocity, [0.0; 3]);
                    assert_eq!(dragger.angular_velocity, [0.0; 3]);
                    continue;
                }
                let expected = decode(sample.expected);
                let actual = dragger
                    .update(decode(sample.current), decode(sample.attachment), 1.0 / 60.0)
                    .unwrap();
                assert!(dragger.last.is_some());
                assert!(length(sub(actual.position, expected.position)) < 1e-5,
                    "{scenario} {index}: position {actual:?} != {expected:?}");
                for axis in [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]] {
                    assert!(length(sub(
                        rotate(actual.rotation, axis),
                        rotate(normalize_quaternion(expected.rotation), axis),
                    )) < 1e-5, "{scenario} {index}: orientation");
                }
                if snapped {
                    assert_eq!(dragger.lateral_velocity, [0.0; 3]);
                    assert_eq!(dragger.angular_velocity, [0.0; 3]);
                }
            }
        }
    }

    #[test]
    fn height_is_immediate_and_small_motion_converges() {
        let mut dragger = Dragger::default();
        let initial = pose(0., 0., 0.);
        let target = pose(1., 2., 90.);
        let next = dragger.update(initial, target, 0.02).unwrap();
        assert_eq!(next.position[1], 2.);
        assert!((0. ..1.).contains(&next.position[0]));
        let later = dragger.update(initial, target, 0.02).unwrap();
        assert!(later.position[0] > next.position[0]);
    }

    #[test]
    fn teleport_rebases_previous_offset_and_rotation() {
        let mut dragger = Dragger::default();
        let initial = pose(0., 0., 0.);
        let previous = pose(1., 0., 0.);
        let first = dragger.update(initial, previous, 0.02).unwrap();
        let teleported = pose(5., 3., 90.);
        let next = dragger.update(initial, teleported, 0.02).unwrap();
        let expected = rotate(yaw_rotation(90.), sub(first.position, previous.position));
        assert!(length(sub(next.position, add(teleported.position, expected))) < 1e-5);
        assert!(length(sub(rotate(next.rotation, [0., 0., 1.]), [1., 0., 0.])) < 1e-5);
    }

    #[test]
    fn invalid_frame_does_not_change_history_and_reset_drops_history() {
        let mut dragger = Dragger::default();
        let initial = pose(0., 0., 0.);
        let target = pose(1., 0., 0.);
        let first = dragger.update(initial, target, 0.02).unwrap();
        let mut control = dragger;
        assert!(dragger.update(initial, target, f32::NAN).is_none());
        assert_eq!(
            dragger.update(initial, target, 0.02),
            control.update(initial, target, 0.02)
        );
        dragger.reset();
        assert_eq!(dragger.update(initial, target, 0.02), Some(first));
    }
}
