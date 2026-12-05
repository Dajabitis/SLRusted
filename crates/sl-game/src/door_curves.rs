//! Evaluation of locally extracted Unity streamed door-animation keys.
//!
//! These functions evaluate recorded Animator times and weights. They are not yet wired to
//! collision posing or to the Animator state machine.

use sl_proto::templates::DoorCompiledClip;

/// Evaluate Unity's compiled cubic segment `[time, cubic, quadratic, linear, value]`.
pub fn sample(keys: &[[f32; 5]], time: f32) -> Option<f32> {
    if !time.is_finite() || keys.is_empty() || keys.iter().flatten().any(|v| !v.is_finite()) {
        return None;
    }
    let mut previous = keys[0];
    if time <= previous[0] {
        return Some(previous[4]);
    }
    for &next in &keys[1..] {
        if next[0] < previous[0] {
            return None;
        }
        if time < next[0] {
            let dt = time - previous[0];
            return Some(((previous[1] * dt + previous[2]) * dt + previous[3]) * dt + previous[4]);
        }
        previous = next;
    }
    Some(previous[4])
}

/// Local position for one binding at a recorded normalized Animator state time.
pub fn position(clip: &DoorCompiledClip, path: &str, normalized: f32) -> Option<[f32; 3]> {
    if !normalized.is_finite() || !clip.clip_duration.is_finite() || clip.clip_duration <= 0.0 {
        return None;
    }
    let binding = clip
        .bindings
        .iter()
        .find(|b| b.path == path && b.attribute == 1)?;
    if binding.curves.len() != 3 {
        return None;
    }
    let time = normalized.clamp(0.0, 1.0) * clip.clip_duration;
    Some([
        sample(&binding.curves[0], time)?,
        sample(&binding.curves[1], time)?,
        sample(&binding.curves[2], time)?,
    ])
}

/// Local rotation from a three-axis streamed Euler binding.
pub fn rotation(clip: &DoorCompiledClip, path: &str, normalized: f32) -> Option<[f32; 4]> {
    if !normalized.is_finite() || !clip.clip_duration.is_finite() || clip.clip_duration <= 0.0 {
        return None;
    }
    let binding = clip
        .bindings
        .iter()
        .find(|b| b.path == path && b.attribute == 4 && b.curves.len() == 3)?;
    let time = normalized.clamp(0.0, 1.0) * clip.clip_duration;
    Some(crate::geometry::euler(
        sample(&binding.curves[0], time)?,
        sample(&binding.curves[1], time)?,
        sample(&binding.curves[2], time)?,
    ))
}

/// Blend two evaluated local positions with the recorded Animator transition weight.
pub fn blend(from: [f32; 3], to: [f32; 3], weight: f32) -> Option<[f32; 3]> {
    if !weight.is_finite()
        || !(0.0..=1.0).contains(&weight)
        || from.iter().chain(&to).any(|v| !v.is_finite())
    {
        return None;
    }
    Some(std::array::from_fn(|i| {
        from[i] * (1.0 - weight) + to[i] * weight
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streamed_curve_uses_the_left_segment_and_exact_key_boundaries() {
        let keys = [[0.0, 1.0, 2.0, 3.0, 4.0], [1.0, 0.0, 0.0, 0.0, 10.0]];
        assert_eq!(sample(&keys, 0.5), Some(6.125));
        assert_eq!(sample(&keys, 1.0), Some(10.0));
        assert_eq!(sample(&keys, f32::NAN), None);
        assert_eq!(blend([0.0; 3], [2.0; 3], 0.25), Some([0.5; 3]));
    }
}
