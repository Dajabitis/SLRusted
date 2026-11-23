//! `UnityEngine.AnimationCurve.Evaluate` for non-weighted keyframes with clamped ends, which is
//! all the game's distributor curves use.

use crate::data::AnimationCurveData;

/// `WrapMode.ClampForever`, the only infinity mode supported here.
const WRAP_CLAMP_FOREVER: i32 = 2;

#[derive(Clone, Debug)]
pub struct AnimationCurve<'a> {
    data: &'a AnimationCurveData,
}

impl<'a> AnimationCurve<'a> {
    /// Fails on features this evaluator does not implement (weighted tangents, looping ends).
    pub fn new(data: &'a AnimationCurveData) -> Result<Self, String> {
        // Weighted tangents with zero weight are constant (stepped) segments; the evaluator
        // treats infinite tangents as steps below, which is what Unity does for them. Only
        // nonzero weights would need the weighted Hermite form.
        if data
            .keys
            .iter()
            .any(|k| k.weighted_mode != 0 && (k.in_weight != 0.0 || k.out_weight != 0.0))
        {
            return Err("weighted keyframes are not supported".into());
        }
        if data.pre_infinity != WRAP_CLAMP_FOREVER || data.post_infinity != WRAP_CLAMP_FOREVER {
            return Err(format!(
                "unsupported wrap modes {}/{}",
                data.pre_infinity, data.post_infinity
            ));
        }
        Ok(Self { data })
    }

    pub fn evaluate(&self, time: f32) -> f32 {
        let keys = &self.data.keys;
        let (Some(first), Some(last)) = (keys.first(), keys.last()) else {
            return 0.0;
        };
        if time <= first.time {
            return first.value;
        }
        if time >= last.time {
            return last.value;
        }
        let i = keys
            .windows(2)
            .position(|w| time < w[1].time)
            .expect("time is inside the curve");
        let (k0, k1) = (keys[i], keys[i + 1]);
        // Infinite tangents make the segment a step. +Infinity (Unity's "Constant" tangent)
        // holds the left key; -Infinity jumps to the right key. The sign rule is inferred from
        // the official server: with "hold left" for both, the Experimental Weapon Locker curve
        // would spawn a second locker on ~13% of maps, the server did on 23 of 50.
        if k0.out_slope == f32::NEG_INFINITY || k1.in_slope == f32::NEG_INFINITY {
            return k1.value;
        }
        if !k0.out_slope.is_finite() || !k1.in_slope.is_finite() {
            return k0.value;
        }
        let dt = k1.time - k0.time;
        let t = (time - k0.time) / dt;
        let m0 = k0.out_slope * dt;
        let m1 = k1.in_slope * dt;
        let t2 = t * t;
        let t3 = t2 * t;
        let a = 2.0 * t3 - 3.0 * t2 + 1.0;
        let b = t3 - 2.0 * t2 + t;
        let c = t3 - t2;
        let d = -2.0 * t3 + 3.0 * t2;
        a * k0.value + b * m0 + c * m1 + d * k1.value
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::KeyframeData;

    fn key(time: f32, value: f32, in_slope: f32, out_slope: f32) -> KeyframeData {
        KeyframeData {
            time,
            value,
            in_slope,
            out_slope,
            weighted_mode: 0,
            in_weight: 0.0,
            out_weight: 0.0,
        }
    }

    fn curve(keys: Vec<KeyframeData>) -> AnimationCurveData {
        AnimationCurveData {
            keys,
            pre_infinity: 2,
            post_infinity: 2,
        }
    }

    #[test]
    fn linear_segment_and_clamping() {
        // Tangents equal to the segment slope give a straight line.
        let data = curve(vec![
            key(0.0, 2.0, 0.0, 5.0),
            key(0.8, 6.0, 5.0, 0.0),
            key(1.0, 6.0, 0.0, 0.0),
        ]);
        let c = AnimationCurve::new(&data).unwrap();
        assert_eq!(c.evaluate(-1.0), 2.0);
        assert!((c.evaluate(0.4) - 4.0).abs() < 1e-5);
        assert_eq!(c.evaluate(0.9), 6.0);
        assert_eq!(c.evaluate(2.0), 6.0);
    }

    #[test]
    fn infinite_tangent_is_a_step() {
        let data = curve(vec![
            key(0.0, 0.0, 0.0, 0.0),
            key(0.85, 1.0, f32::INFINITY, f32::INFINITY),
            key(1.0, 1.0, 1.0, 1.0),
        ]);
        let c = AnimationCurve::new(&data).unwrap();
        assert_eq!(c.evaluate(0.84), 0.0);
        assert_eq!(c.evaluate(0.9), 1.0);
    }

    #[test]
    fn negative_infinite_tangent_jumps_to_the_right_key() {
        let data = curve(vec![
            key(0.0, 1.0, 0.0, 0.0),
            key(0.5, 1.0, f32::NEG_INFINITY, f32::NEG_INFINITY),
            key(0.87, 2.0, 2.7, 2.7),
        ]);
        let c = AnimationCurve::new(&data).unwrap();
        assert_eq!(c.evaluate(0.3), 1.0);
        assert_eq!(c.evaluate(0.6), 2.0);
    }

    #[test]
    fn stepped_curve_with_zero_weights_evaluates_past_the_last_key() {
        // SCP-3114's ShieldOverHealth: constant (infinite-tangent) keys with weightedMode 3
        // but zero weights; Evaluate(1) must clamp to the last key, not fail.
        let data = curve(vec![
            KeyframeData {
                time: 0.1,
                value: 700.0,
                in_slope: f32::INFINITY,
                out_slope: f32::INFINITY,
                weighted_mode: 3,
                in_weight: 0.0,
                out_weight: 0.0,
            },
            KeyframeData {
                time: 0.9,
                value: 350.0,
                in_slope: f32::INFINITY,
                out_slope: f32::INFINITY,
                weighted_mode: 3,
                in_weight: 0.0,
                out_weight: 0.0,
            },
        ]);
        let c = AnimationCurve::new(&data).expect("zero-weight stepped curve");
        assert_eq!(c.evaluate(1.0), 350.0);
        assert_eq!(c.evaluate(0.05), 700.0);
        assert_eq!(c.evaluate(0.5), 700.0);
    }
}
