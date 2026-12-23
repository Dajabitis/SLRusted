//! Lockers in ProjectMER's files: `SerializableLockerLoot` and `SerializableLockerChamber`.

use serde_json::Value;

use crate::files::values;
use crate::files::yaml::Yaml;
use crate::object::{LockerChamber, LockerLoot, LockerSpec};

/// More pickups than this in one chamber is a typo, not a map.
const MAX_AMOUNT: i32 = 50;
/// Each point is a ticket in the draw.
const MAX_POINTS: i32 = 1000;

impl LockerLoot {
    pub fn new(item: String, uses: i32, points: i32, min: i32, max: i32) -> Self {
        let min = min.clamp(0, MAX_AMOUNT);
        Self {
            item,
            uses: uses.max(0),
            points: points.clamp(-1, MAX_POINTS),
            min,
            // `Random.Range(min, max + 1)` gives `min` when `max` is just below it, which is how
            // the experimental weapon locker is set up.
            max: max.clamp(min - 1, MAX_AMOUNT.max(min)),
        }
    }
}

fn whole(text: &str) -> Option<i32> {
    text.trim().parse().ok()
}

/// A property the file has but cannot be read is an error, a missing one is the default.
fn read<T>(
    value: Option<String>,
    key: &str,
    parse: impl Fn(&str) -> Option<T>,
    default: T,
) -> Result<T, String> {
    match value.filter(|text| !text.is_empty()) {
        Some(text) => parse(&text).ok_or_else(|| format!("bad {key} \"{text}\"")),
        None => Ok(default),
    }
}

/// `text` finds a property by its C# name.
fn loot(text: impl Fn(&str) -> Option<String>) -> Result<LockerLoot, String> {
    let int = |key: &str, default: i32| read(text(key), key, whole, default);
    Ok(LockerLoot::new(
        text("TargetItem").ok_or("loot without TargetItem")?,
        int("RemainingUses", 0)?,
        int("ProbabilityPoints", 0)?,
        int("MinPerChamber", 1)?,
        int("MaxPerChamber", 0)?,
    ))
}

fn chamber(
    text: impl Fn(&str) -> Option<String>,
    items: Vec<String>,
) -> Result<LockerChamber, String> {
    Ok(LockerChamber {
        items,
        open: read(text("IsOpen"), "IsOpen", values::boolean, false)?,
        permissions: read(
            text("RequiredPermissions"),
            "RequiredPermissions",
            values::door_permissions,
            0,
        )?,
    })
}

/// `TargetItem` as YamlDotNet's underscored convention writes it.
fn underscored(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_uppercase() && !out.is_empty() {
            out.push('_');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

/// The `loot` list of a map's locker, or `None` when it has the prefab's.
pub fn loot_list(entry: &Yaml) -> Result<Option<Vec<LockerLoot>>, String> {
    let Some(list) = entry.get("loot") else {
        return Ok(None);
    };
    list.items()
        .iter()
        .map(|item| loot(|key| Some(item.get(&underscored(key))?.text()?.to_owned())))
        .collect::<Result<_, _>>()
        .map(Some)
}

/// The `chambers` list of a map's locker, or `None` when it has the prefab's.
pub fn chamber_list(entry: &Yaml) -> Result<Option<Vec<LockerChamber>>, String> {
    let Some(list) = entry.get("chambers") else {
        return Ok(None);
    };
    list.items()
        .iter()
        .map(|item| {
            let items = item.get("acceptable_items").map(Yaml::items);
            chamber(
                |key| Some(item.get(&underscored(key))?.text()?.to_owned()),
                items
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|item| Some(item.text()?.to_owned()))
                    .collect(),
            )
        })
        .collect::<Result<_, _>>()
        .map(Some)
}

pub fn loot_yaml(loot: &[LockerLoot]) -> Yaml {
    let entry = |l: &LockerLoot| {
        let int = |key: &str, value: i32| (key.to_owned(), Yaml::plain(value.to_string()));
        Yaml::Map(vec![
            ("target_item".to_owned(), Yaml::plain(&l.item)),
            int("remaining_uses", l.uses),
            int("max_per_chamber", l.max),
            int("probability_points", l.points),
            int("min_per_chamber", l.min),
        ])
    };
    Yaml::List(loot.iter().map(entry).collect())
}

pub fn chambers_yaml(chambers: &[LockerChamber]) -> Yaml {
    let entry = |c: &LockerChamber| {
        let items = c.items.iter().map(Yaml::plain).collect();
        let permissions = values::door_permissions_text(c.permissions);
        Yaml::Map(vec![
            ("acceptable_items".to_owned(), Yaml::List(items)),
            ("is_open".to_owned(), Yaml::plain(c.open.to_string())),
            ("required_permissions".to_owned(), Yaml::plain(permissions)),
        ])
    };
    Yaml::List(chambers.iter().map(entry).collect())
}

fn json_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(_) | Value::Bool(_) => Some(value.to_string()),
        _ => None,
    }
}

/// A schematic's locker. The exporter writes every list element as JSON inside a string.
pub fn from_schematic(
    kind: i32,
    property: impl Fn(&str) -> Option<Value>,
) -> Result<LockerSpec, String> {
    let list = |key: &str| -> Result<Option<Vec<Value>>, String> {
        let Some(Value::Array(items)) = property(key) else {
            return Ok(None);
        };
        items
            .into_iter()
            .map(|item| match item {
                Value::String(text) => serde_json::from_str(&text).map_err(|e| e.to_string()),
                item => Ok(item),
            })
            .collect::<Result<_, _>>()
            .map(Some)
    };
    let loot = list("Loot")?
        .map(|items| {
            let one = |item: &Value| loot(|key| json_text(item.get(key)?));
            items.iter().map(one).collect::<Result<_, _>>()
        })
        .transpose()?;
    let chambers = list("Chambers")?
        .map(|items| {
            let one = |item: &Value| {
                let accepted = item.get("AcceptableItems").and_then(Value::as_array);
                chamber(
                    |key| json_text(item.get(key)?),
                    accepted
                        .into_iter()
                        .flatten()
                        .filter_map(json_text)
                        .collect(),
                )
            };
            items.iter().map(one).collect::<Result<_, _>>()
        })
        .transpose()?;
    Ok(LockerSpec {
        kind,
        loot,
        chambers,
    })
}
