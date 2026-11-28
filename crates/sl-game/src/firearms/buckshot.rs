//! `BuckshotHitreg` pellet pattern, `SpreadPredictability` / `SpreadMultiplier` blending,
//! and per-target pellet cap (`MaxHitsPerTarget`).

use crate::geometry::{Vec3, rotate};

/// Serialized `BuckshotSettings` (`BuckshotHitreg.BasePattern` /
/// `BuckshotPatternAttachment.Pattern`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pattern {
    /// `PredefinedPellets`: fixed local `(x, y)` points in degrees before scaling.
    pub pellets: Vec<[f32; 2]>,
    /// `MaxHits`: the per-target pellet cap and the damage divisor.
    pub max_hits: usize,
    pub randomness: f32,
    pub overall_scale: f32,
}

impl Pattern {
    pub(crate) fn parse(v: &serde_json::Value) -> Option<Self> {
        let pellets = v["PredefinedPellets"]
            .as_array()?
            .iter()
            .map(|p| Some([p["x"].as_f64()? as f32, p["y"].as_f64()? as f32]))
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            pellets,
            max_hits: v["MaxHits"].as_u64()? as usize,
            randomness: v["Randomness"].as_f64()? as f32,
            overall_scale: v["OverallScale"].as_f64()? as f32,
        })
    }
}

/// Serialized `BuckshotHitreg.BuckshotPattern` + pellet hitreg parameters for one shotgun shot.
#[derive(Clone, Debug, PartialEq)]
pub struct ShotSpec {
    pub pattern: Pattern,
    /// `BuckshotScale`: `OverallScale * AttachmentsValue(SpreadMultiplier)`.
    pub spread_multiplier: f32,
    /// `AttachmentsValue(SpreadPredictability)`.
    pub spread_predictability: f32,
}

/// `BuckshotHitreg.Fire`: one `RandomizeRay` for the whole pattern, then
/// `GetPelletDirection` per predefined pellet. `randomize_ray` applies the shared
/// `HitscanHitregModuleBase.RandomizeRay` to the camera forward first.
pub fn pellet_directions(
    spec: &ShotSpec,
    forward: Vec3,
    right: Vec3,
    up: Vec3,
    inaccuracy_deg: f32,
    rng: &mut impl rand::Rng,
) -> Vec<Vec3> {
    let base = crate::geometry::spread(forward, inaccuracy_deg, rng);
    let pattern = &spec.pattern;
    // `randomness = 1 - Clamp01(1 - pattern.Randomness) * SpreadPredictability`.
    let randomness = 1.0 - (1.0 - pattern.randomness).clamp(0.0, 1.0) * spec.spread_predictability;
    let scale = pattern.overall_scale * spec.spread_multiplier;
    pattern
        .pellets
        .iter()
        .map(|&point| {
            // `Vector2.Lerp(pelletVector, Random.insideUnitCircle, randomness) * scale`.
            let circle = loop {
                let p = [rng.gen_range(-1.0f32..1.0), rng.gen_range(-1.0f32..1.0)];
                if p[0] * p[0] + p[1] * p[1] <= 1.0 {
                    break p;
                }
            };
            let x = (point[0] + (circle[0] - point[0]) * randomness) * scale;
            let y = (point[1] + (circle[1] - point[1]) * randomness) * scale;
            // AngleAxis(x, camera.up) then AngleAxis(y, camera.right).
            let dir = rotate(axis_angle(up, x), base);
            rotate(axis_angle(right, y), dir)
        })
        .collect()
}

/// `Quaternion.AngleAxis(angle, axis)` for a unit axis.
fn axis_angle(axis: Vec3, angle_deg: f32) -> [f32; 4] {
    let half = angle_deg.to_radians() * 0.5;
    let (s, c) = half.sin_cos();
    [axis[0] * s, axis[1] * s, axis[2] * s, c]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> ShotSpec {
        ShotSpec {
            pattern: Pattern {
                pellets: vec![[0.0, 0.0], [1.0, 0.0]],
                max_hits: 8,
                randomness: 0.4,
                overall_scale: 1.62,
            },
            spread_multiplier: 1.0,
            // Full predictability keeps the predefined points intact.
            spread_predictability: 1.0 / 0.6,
        }
    }

    #[test]
    fn predictable_pellets_keep_the_pattern_angles() {
        let mut rng = rand::thread_rng();
        let dirs = pellet_directions(
            &spec(),
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            0.0,
            &mut rng,
        );
        assert_eq!(dirs.len(), 2);
        assert!((dirs[0][0]).abs() < 1e-5);
        // The second pellet turns 1.62 degrees to the right around the camera up.
        let expected = 1.62f32.to_radians().sin();
        assert!((dirs[1][0] - expected).abs() < 1e-4);
    }

    #[test]
    fn zero_predictability_scatters_every_pellet() {
        let mut spec = spec();
        spec.spread_predictability = 0.0;
        let mut rng = rand::thread_rng();
        let dirs = pellet_directions(
            &spec,
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            0.0,
            &mut rng,
        );
        // Fully random points inside the scaled unit circle stay within the scale.
        for dir in dirs {
            let angle = dir[2].acos().to_degrees();
            assert!(angle <= 1.62 * 1.5);
        }
    }
}
