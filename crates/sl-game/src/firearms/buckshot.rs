//! `BuckshotHitreg` pellet pattern, `SpreadPredictability` / `SpreadMultiplier` blending,
//! and per-target pellet cap (`MaxHitsPerTarget`).

use std::collections::HashMap;
use std::hash::Hash;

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

/// `BuckshotHitreg.DamageAtDistance`: the base hitscan damage divided by the active
/// pattern's `MaxHits`, applied per pellet.
pub fn pellet_damage(damage_at_distance: f32, max_hits: usize) -> f32 {
    damage_at_distance / max_hits.max(1) as f32
}

/// `BuckshotHitreg.ServerApplyDestructibleDamage`: per-destructible pellet cap. Returns
/// true (and counts the hit) while fewer than `max_hits` pellets have been applied to
/// this destructible during the shot; the counter is keyed by the destructible's
/// network id (for a player, its owner's id — `HitboxIdentity.NetworkId`).
pub fn count_hit<K: Eq + Hash>(counter: &mut HashMap<K, usize>, key: K, max_hits: usize) -> bool {
    let count = counter.entry(key).or_default();
    if *count >= max_hits.max(1) {
        return false;
    }
    *count += 1;
    true
}

/// `BuckshotHitreg.HitmarkerSizeAtDamage`: with `_noMissesHitmarker` 1.7 and
/// `_minHitMarkerSize` 0.4, sized by the pellets that missed out of this shot's
/// `MaxHits` allowance. No hitmarker when every pellet missed.
pub fn hitmarker_size(pellets_fired: usize, misses: usize, max_hits: usize) -> f32 {
    if pellets_fired <= misses {
        return 0.0;
    }
    let ratio = misses as f32 / max_hits.max(1) as f32;
    if ratio == 0.0 {
        return 1.7;
    }
    1.0 - ratio + 0.4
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

    #[test]
    fn pellet_damage_is_divided_by_max_hits() {
        // `BuckshotHitreg.DamageAtDistance`: BaseDamage 91 over MaxHits 9.
        assert!((pellet_damage(91.0, 9) - 91.0 / 9.0).abs() < 1e-5);
        assert_eq!(
            pellet_damage(50.0, 0),
            50.0,
            "a zero cap never divides by zero"
        );
    }

    #[test]
    fn per_target_cap_allows_exactly_max_hits_pellets() {
        let mut counter = HashMap::new();
        let accepted: Vec<bool> = (0..13).map(|_| count_hit(&mut counter, 7u32, 9)).collect();
        assert_eq!(accepted.iter().filter(|&&a| a).count(), 9);
        assert!(
            count_hit(&mut counter, 8u32, 9),
            "other targets have their own cap"
        );
    }

    #[test]
    fn hitmarker_size_tracks_misses() {
        assert_eq!(hitmarker_size(13, 0, 9), 1.7);
        assert!((hitmarker_size(13, 4, 9) - (1.0 - 4.0 / 9.0 + 0.4)).abs() < 1e-6);
        assert_eq!(hitmarker_size(13, 13, 9), 0.0);
    }
}
