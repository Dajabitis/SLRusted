//! `BuckshotHitreg` pellet pattern, `SpreadPredictability` / `SpreadMultiplier` blending,
//! and per-target pellet cap (`MaxHitsPerTarget`).
//!
//! Wave 2 owner: Slice 5 (`author-shotgun`).

use crate::geometry::Vec3;

/// Serialized `BuckshotHitreg.BuckshotPattern` + pellet hitreg parameters for one shotgun shot.
#[derive(Clone, Debug, PartialEq)]
pub struct ShotSpec {
    /// Fixed pattern local `(x, y)` points (`_predefinedPellets`).
    pub pattern: Vec<[f32; 2]>,
    pub max_pellets: usize,
    pub max_hits_per_target: usize,
    pub spread_multiplier: f32,
    pub spread_predictability: f32,
    pub cone_angle_deg: f32,
}

/// Generates world-space unit directions for each pellet in `spec` given the shooter's camera
/// basis `(forward, right, up)` and `inaccuracy_deg`.
pub fn pellet_directions(
    spec: &ShotSpec,
    forward: Vec3,
    _right: Vec3,
    _up: Vec3,
    _inaccuracy_deg: f32,
) -> Vec<Vec3> {
    // Exact BuckshotHitreg pattern + random cone blending implemented in Wave 2 Slice 5 (`author-shotgun`).
    vec![forward; spec.max_pellets.max(1)]
}
