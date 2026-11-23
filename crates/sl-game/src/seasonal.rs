//! The seasonal SCP content of SCP:SL 14.2.9: the holiday activation gate, the
//! `HolidaySpawner` spawnables (SCP-956 pinata, SCP-559 cake, SCP-2536 tree, Hubert Moon),
//! the SCP-1507 flamingo roles and their spawner, and the Christmas gift system.
//!
//! 14.2.9 compiles `GameCore.Version.ActiveHoliday = HolidayType.None`, so none of this
//! activates in a stock round. The server exposes an explicit `gameplay.active_holiday`
//! override (a server-owner choice, like a plugin forcing the holiday); with it off the
//! seasonal objects never spawn and the flamingo roles are never assigned.

use serde::Deserialize;

/// `MapGeneration.Holidays.HolidayType`.
pub mod holiday {
    pub const NONE: i32 = 0;
    pub const CHRISTMAS: i32 = 1;
    pub const HALLOWEEN: i32 = 2;
    pub const APRIL_FOOLS: i32 = 3;
}

/// `HolidaySpawner.ChanceOverrideSeed`.
const CHANCE_OVERRIDE_SEED: i32 = 53845;

/// One `HolidaySpawnable` (or group) from `data/world/seasonal.json`.
#[derive(Clone, Debug, Deserialize)]
pub struct Spawnable {
    pub object: String,
    pub script: String,
    pub holidays: Vec<i32>,
    pub base_chance: f32,
    pub fail_increment: f32,
    pub max_chance: f32,
    #[serde(default)]
    pub sub_spawnables: Vec<Spawnable>,
}

/// A seasonal spawnpoint inside a room prefab (`Scp2536Spawnpoint`, `Scp559Spawnpoint`).
#[derive(Clone, Debug, Deserialize)]
pub struct SeasonalSpawnpoint {
    pub kind: String,
    pub path: String,
    pub local_position: [f32; 3],
    pub local_rotation: [f32; 4],
    #[serde(default)]
    pub hide_pedestal: bool,
}

/// `data/world/seasonal.json`.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct SeasonalData {
    #[serde(default)]
    pub spawnables: Vec<Spawnable>,
    /// Room prefab name -> its seasonal spawnpoints.
    #[serde(default)]
    pub spawnpoints: std::collections::HashMap<String, Vec<SeasonalSpawnpoint>>,
}

impl SeasonalData {
    pub fn load(path: &std::path::Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        serde_json::from_str(&text).map_err(|e| e.to_string())
    }
}

/// `HolidayUtils.IsAnyHolidayActive`: an empty list matches any holiday (including None).
fn holidays_match(holidays: &[i32], active: i32) -> bool {
    holidays.is_empty() || holidays.contains(&active)
}

/// The outcome of `HolidaySpawner.Start` for one spawnable: which prefab objects spawn.
#[derive(Clone, Debug, PartialEq)]
pub struct SpawnDecision {
    /// The objects to spawn (a group spawns each of its members).
    pub objects: Vec<String>,
}

/// `HolidaySpawner.ServerSpawnInstance` with `new System.Random(seed)`: the chance roll,
/// the fail increment, and the seed-53845 override. `chances` persists across rounds
/// (the spawnable's `CurrentSpawnChance`), keyed by object name.
pub fn roll_spawnables(
    data: &SeasonalData,
    active_holiday: i32,
    seed: i32,
    chances: &mut std::collections::HashMap<String, f32>,
) -> Vec<SpawnDecision> {
    let mut rng = sl_mapgen::DotNetRandom::new(seed);
    let mut out = Vec::new();
    for spawnable in &data.spawnables {
        if !holidays_match(&spawnable.holidays, active_holiday) {
            continue;
        }
        let forced = seed == CHANCE_OVERRIDE_SEED;
        let current = chances
            .get(&spawnable.object)
            .copied()
            .unwrap_or(spawnable.base_chance)
            .max(spawnable.base_chance)
            .min(spawnable.max_chance);
        if rng.next_double() * 100.0 >= f64::from(current) && !forced {
            chances.insert(
                spawnable.object.clone(),
                (current + spawnable.fail_increment).min(spawnable.max_chance),
            );
            continue;
        }
        chances.insert(spawnable.object.clone(), spawnable.base_chance);
        let objects = if spawnable.sub_spawnables.is_empty() {
            vec![spawnable.object.clone()]
        } else {
            spawnable
                .sub_spawnables
                .iter()
                .map(|s| s.object.clone())
                .collect()
        };
        out.push(SpawnDecision { objects });
    }
    out
}

/// `Scp3114Role.SupportedHolidays`: SCP-3114 spawns on Halloween and Christmas.
pub fn scp3114_spawns(active_holiday: i32) -> bool {
    matches!(active_holiday, holiday::HALLOWEEN | holiday::CHRISTMAS)
}

/// `Scp1507Role.TargetHolidays`: the flamingo roles exist on Christmas and April Fools.
pub fn scp1507_active(active_holiday: i32) -> bool {
    matches!(active_holiday, holiday::CHRISTMAS | holiday::APRIL_FOOLS)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data() -> SeasonalData {
        SeasonalData {
            spawnables: vec![
                Spawnable {
                    object: "SCP-559 & SCP-956 Group".into(),
                    script: "MapGeneration.Holidays.HolidaySpawnableGroup".into(),
                    holidays: vec![holiday::CHRISTMAS],
                    base_chance: 50.0,
                    fail_increment: 0.0,
                    max_chance: 100.0,
                    sub_spawnables: vec![
                        Spawnable {
                            object: "SCP-559 Cake".into(),
                            script: "MapGeneration.Holidays.HolidaySpawnable".into(),
                            holidays: vec![holiday::CHRISTMAS],
                            base_chance: 100.0,
                            fail_increment: 0.0,
                            max_chance: 100.0,
                            sub_spawnables: vec![],
                        },
                        Spawnable {
                            object: "SCP-956".into(),
                            script: "MapGeneration.Holidays.HolidaySpawnable".into(),
                            holidays: vec![holiday::CHRISTMAS],
                            base_chance: 100.0,
                            fail_increment: 0.0,
                            max_chance: 100.0,
                            sub_spawnables: vec![],
                        },
                    ],
                },
                Spawnable {
                    object: "SCP-2536 Tree".into(),
                    script: "MapGeneration.Holidays.HolidaySpawnable".into(),
                    holidays: vec![holiday::CHRISTMAS],
                    base_chance: 100.0,
                    fail_increment: 0.0,
                    max_chance: 100.0,
                    sub_spawnables: vec![],
                },
                Spawnable {
                    object: "Hubert Moon".into(),
                    script: "MapGeneration.Holidays.HolidaySpawnable".into(),
                    holidays: vec![holiday::HALLOWEEN],
                    base_chance: 10.0,
                    fail_increment: 1.0,
                    max_chance: 100.0,
                    sub_spawnables: vec![],
                },
            ],
            spawnpoints: Default::default(),
        }
    }

    #[test]
    fn no_holiday_spawns_nothing() {
        let mut chances: std::collections::HashMap<String, f32> = std::collections::HashMap::new();
        let out = roll_spawnables(&data(), holiday::NONE, 12345, &mut chances);
        assert!(out.is_empty());
    }

    #[test]
    fn christmas_spawns_the_tree_and_maybe_the_group() {
        let mut chances: std::collections::HashMap<String, f32> = std::collections::HashMap::new();
        // The tree is 100%; the group is 50% and depends on the seed's first roll.
        let out = roll_spawnables(&data(), holiday::CHRISTMAS, 12345, &mut chances);
        assert!(out.iter().any(|d| d.objects == ["SCP-2536 Tree"]));
        // Hubert Moon is Halloween-only.
        assert!(!out.iter().any(|d| d.objects == ["Hubert Moon"]));
    }

    #[test]
    fn override_seed_forces_every_spawn() {
        let mut chances: std::collections::HashMap<String, f32> = std::collections::HashMap::new();
        let out = roll_spawnables(&data(), holiday::CHRISTMAS, CHANCE_OVERRIDE_SEED, &mut chances);
        assert!(out.iter().any(|d| d.objects == ["SCP-559 Cake", "SCP-956"]));
        assert!(out.iter().any(|d| d.objects == ["SCP-2536 Tree"]));
    }

    #[test]
    fn hubert_moon_chance_grows_on_failure() {
        let mut chances: std::collections::HashMap<String, f32> = std::collections::HashMap::new();
        // Find a seed where the 10% roll fails, then check the increment.
        let mut failed_seed = None;
        for seed in 1..1000 {
            let mut c: std::collections::HashMap<String, f32> = std::collections::HashMap::new();
            let out = roll_spawnables(&data(), holiday::HALLOWEEN, seed, &mut c);
            if !out.iter().any(|d| d.objects == ["Hubert Moon"]) {
                failed_seed = Some(seed);
                break;
            }
        }
        let seed = failed_seed.expect("a failing seed");
        let mut c: std::collections::HashMap<String, f32> = std::collections::HashMap::new();
        roll_spawnables(&data(), holiday::HALLOWEEN, seed, &mut c);
        assert_eq!(c["Hubert Moon"], 11.0);
    }

    #[test]
    fn seasonal_role_gates() {
        assert!(scp3114_spawns(holiday::HALLOWEEN));
        assert!(scp3114_spawns(holiday::CHRISTMAS));
        assert!(!scp3114_spawns(holiday::NONE));
        assert!(!scp3114_spawns(holiday::APRIL_FOOLS));
        assert!(scp1507_active(holiday::CHRISTMAS));
        assert!(scp1507_active(holiday::APRIL_FOOLS));
        assert!(!scp1507_active(holiday::HALLOWEEN));
        assert!(!scp1507_active(holiday::NONE));
    }
}
