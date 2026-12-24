//! Item templates: what `InventoryItemLoader.AvailableItems` holds on the server.
//!
//! Built from `data/world/items.json` (asset data, `tools/asset-extract`) and the item rules in
//! `data/schema/schema.json` (`tools/schema-extract`): how each item class computes its weight and
//! which holidays a holiday item belongs to.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use serde::Deserialize;
use serde_json::Value;

/// `ItemType.None`.
pub const ITEM_TYPE_NONE: i32 = -1;

/// `MapGeneration.Holidays.HolidayType`; 14.2.9 ships with `None`.
pub type HolidayType = i32;
pub const HOLIDAY_NONE: HolidayType = 0;

/// Weight of an item template in kilograms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ItemWeight {
    Known(f32),
    /// Firearms: template weight (`BaseWeight` plus default `ValidateAttachmentsCode(0)` slot
    /// attachments); equipped/dropped instances add their active attachment weights dynamically.
    Firearm {
        default_kg: f32,
    },
}

impl ItemWeight {
    /// Template weight in kilograms (`PickupSyncInfo(id, template.Weight)`).
    pub const fn kg(self) -> f32 {
        match self {
            Self::Known(w) => w,
            Self::Firearm { default_kg } => default_kg,
        }
    }
}

#[derive(Clone, Debug)]
pub struct PickupTemplate {
    pub script: String,
    pub prefab: String,
    pub asset_id: Option<u32>,
    /// `AmmoPickup.SavedAmmo` of ammo pickups.
    pub saved_ammo: Option<u16>,
}

#[derive(Clone, Debug)]
pub struct ItemTemplate {
    pub item_type: i32,
    /// `ItemType` member name.
    pub name: String,
    pub script: String,
    pub prefab: String,
    pub category: i32,
    pub tier_flags: i32,
    pub weight: ItemWeight,
    pub pickup: Option<PickupTemplate>,
    /// `IHolidayItem.TargetHolidays`, for holiday items.
    pub holidays: Option<Vec<HolidayType>>,
    /// Scalar serialized fields of the item script (raw, for systems that need them).
    pub fields: BTreeMap<String, Value>,
}

impl ItemTemplate {
    /// `IHolidayItem.IsAvailable` on a release build: no holidays listed, or one of them active.
    pub fn is_available(&self, active_holiday: HolidayType) -> bool {
        match &self.holidays {
            None => true,
            Some(h) => h.is_empty() || h.contains(&active_holiday),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ItemDataError {
    #[error("cannot read {0}: {1}")]
    Io(String, std::io::Error),
    #[error("invalid json in {0}: {1}")]
    Json(String, serde_json::Error),
    #[error("{0}")]
    Invalid(String),
}

/// Every item template shipped with the game.
#[derive(Clone, Debug)]
pub struct ItemDatabase {
    /// In database order.
    pub templates: Vec<ItemTemplate>,
}

impl ItemDatabase {
    pub fn load(
        items_json: impl AsRef<Path>,
        schema_json: impl AsRef<Path>,
    ) -> Result<Self, ItemDataError> {
        let items: ItemsFile = read_json(items_json.as_ref())?;
        let schema: SchemaSubset = read_json(schema_json.as_ref())?;
        Self::from_data(items, schema)
    }

    fn from_data(items: ItemsFile, schema: SchemaSubset) -> Result<Self, ItemDataError> {
        let mut item_enums = schema
            .enums
            .iter()
            .filter(|e| e.name == "ItemType" || e.name.ends_with(".ItemType"));
        let item_enum = item_enums
            .next()
            .ok_or_else(|| ItemDataError::Invalid("missing ItemType enum".into()))?;
        if item_enums.next().is_some() {
            return Err(ItemDataError::Invalid("ambiguous ItemType enum".into()));
        }
        let type_names: HashMap<i64, String> = item_enum
            .values
            .iter()
            .map(|v| (v.value, v.name.clone()))
            .collect();

        let templates = items
            .items
            .into_iter()
            .map(|raw| {
                let name = type_names
                    .get(&(raw.item_type as i64))
                    .filter(|name| !name.trim().is_empty())
                    .cloned()
                    .ok_or_else(|| invalid(&raw, "missing or empty ItemType name"))?;
                let saved_ammo = saved_ammo(&raw)?;
                let weight = weight(&raw, &schema, saved_ammo)?;
                let holidays = holidays(&raw, &schema)?;
                Ok(ItemTemplate {
                    name,
                    item_type: raw.item_type,
                    weight,
                    holidays,
                    pickup: raw.pickup.map(|p| PickupTemplate {
                        saved_ammo,
                        script: p.script,
                        prefab: p.prefab,
                        asset_id: p.asset_id,
                    }),
                    script: raw.script,
                    prefab: raw.prefab,
                    category: raw.category,
                    tier_flags: raw.tier_flags,
                    fields: raw.fields,
                })
            })
            .collect::<Result<_, ItemDataError>>()?;
        Ok(Self { templates })
    }

    /// `InventoryItemLoader.AvailableItems`: templates sorted by item type, without `None` and
    /// without holiday items whose holidays are not active. (Item variants are not substituted;
    /// none apply outside holidays.)
    pub fn available(&self, active_holiday: HolidayType) -> BTreeMap<i32, &ItemTemplate> {
        let mut sorted: Vec<&ItemTemplate> = self.templates.iter().collect();
        sorted.sort_by_key(|t| t.item_type);
        let mut result = BTreeMap::new();
        for t in sorted {
            if t.item_type != ITEM_TYPE_NONE && t.is_available(active_holiday) {
                result.entry(t.item_type).or_insert(t);
            }
        }
        result
    }
}

fn saved_ammo(raw: &RawItem) -> Result<Option<u16>, ItemDataError> {
    raw.pickup
        .as_ref()
        .and_then(|p| p.fields.get("SavedAmmo"))
        .map(|v| {
            v.as_u64()
                .and_then(|n| u16::try_from(n).ok())
                .ok_or_else(|| invalid(raw, "pickup SavedAmmo is not a u16"))
        })
        .transpose()
}

/// `Weight` of a template, following the getter of its class.
fn weight(
    raw: &RawItem,
    schema: &SchemaSubset,
    saved_ammo: Option<u16>,
) -> Result<ItemWeight, ItemDataError> {
    let rule = schema
        .item_weights
        .get(&raw.script)
        .ok_or_else(|| ItemDataError::Invalid(format!("no weight rule for {}", raw.script)))?;
    let w = match rule.kind.as_str() {
        "constant" => rule
            .value
            .ok_or_else(|| invalid(raw, "constant without value"))?,
        "field" => {
            let field = rule
                .field
                .as_deref()
                .ok_or_else(|| invalid(raw, "field rule without field"))?;
            raw.fields
                .get(field)
                .and_then(Value::as_f64)
                .ok_or_else(|| invalid(raw, &format!("missing weight field {field}")))?
                as f32
        }
        "computed" => match rule.declared_in.as_str() {
            "InventorySystem.Items.Firearms.Firearm" => {
                return Ok(ItemWeight::Firearm {
                    default_kg: firearm_default_weight(raw)?,
                });
            }
            // 0.25f + (float)(int)SavedAmmo * 0.01f, evaluated the way Mono does (see `mono_float`).
            "InventorySystem.Items.Firearms.Ammo.AmmoItem" => {
                let saved =
                    saved_ammo.ok_or_else(|| invalid(raw, "ammo pickup missing SavedAmmo"))?;
                mono_float(0.25f32 as f64 + saved as i32 as f32 as f64 * 0.01f32 as f64)
            }
            // 0.01f + KeycardGfx.ExtraWeight
            "InventorySystem.Items.Keycards.KeycardItem" => {
                let extra = raw
                    .keycard_extra_weight
                    .ok_or_else(|| invalid(raw, "keycard without graphics"))?;
                mono_float(0.01f32 as f64 + extra as f64)
            }
            other => {
                return Err(invalid(
                    raw,
                    &format!("unmodelled weight computation in {other}"),
                ));
            }
        },
        other => return Err(invalid(raw, &format!("unknown weight rule {other}"))),
    };
    Ok(ItemWeight::Known(w))
}

/// `TargetHolidays` of a holiday item (`None` for regular items).
fn holidays(
    raw: &RawItem,
    schema: &SchemaSubset,
) -> Result<Option<Vec<HolidayType>>, ItemDataError> {
    let Some(rule) = schema.holiday_items.get(&raw.script) else {
        return Ok(None);
    };
    let list = match rule.source.as_str() {
        "serialized" => {
            let field = rule.field.as_deref().unwrap_or_default();
            match raw.fields.get(field) {
                Some(Value::Array(values)) => values
                    .iter()
                    .filter_map(Value::as_i64)
                    .map(|v| v as i32)
                    .collect(),
                _ => Vec::new(),
            }
        }
        "code" => rule
            .holidays
            .as_ref()
            .ok_or_else(|| invalid(raw, "holiday list could not be read from code"))?
            .iter()
            .map(|&v| v as i32)
            .collect(),
        other => return Err(invalid(raw, &format!("unknown holiday source {other}"))),
    };
    Ok(Some(list))
}

/// The game's Mono runtime evaluates `float` expressions with `double` intermediates and rounds
/// to `float` only when a value is stored (local, field, return value): `0.25f + 30 * 0.01f` is
/// 0.55f there, not the 0.54999995f that pure f32 arithmetic gives. A single operation on two
/// floats followed by a store gives the same result either way, so only multi-operation
/// expressions need this.
fn mono_float(value: f64) -> f32 {
    value as f32
}

/// `Firearm.Weight` on the prefab template (`BaseWeight` + first attachment of each distinct
/// `AttachmentSlot`, matching `FirearmUtils.TotalWeightKg` after `ValidateAttachmentsCode(0)`).
fn firearm_default_weight(raw: &RawItem) -> Result<f32, ItemDataError> {
    let base = raw
        .fields
        .get("<BaseWeight>k__BackingField")
        .and_then(Value::as_f64)
        .ok_or_else(|| invalid(raw, "missing firearm BaseWeight"))? as f32;
    let mut total = base;
    if let Some(firearm) = &raw.firearm {
        let mut seen_slots = std::collections::HashSet::new();
        for sub in &firearm.subcomponents {
            let Some(slot) = sub.fields.get("_slot").and_then(Value::as_i64) else {
                continue;
            };
            if seen_slots.insert(slot) {
                let w = sub
                    .fields
                    .get("_weight")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0) as f32;
                total += w;
            }
        }
    }
    Ok(total)
}

fn invalid(raw: &RawItem, message: &str) -> ItemDataError {
    ItemDataError::Invalid(format!(
        "item {} ({}): {message}",
        raw.item_type, raw.prefab
    ))
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<T, ItemDataError> {
    let name = path.display().to_string();
    let text = std::fs::read_to_string(path).map_err(|e| ItemDataError::Io(name.clone(), e))?;
    serde_json::from_str(&text).map_err(|e| ItemDataError::Json(name, e))
}

#[derive(Deserialize)]
struct ItemsFile {
    items: Vec<RawItem>,
}

#[derive(Deserialize)]
struct RawItem {
    item_type: i32,
    script: String,
    prefab: String,
    category: i32,
    tier_flags: i32,
    fields: BTreeMap<String, Value>,
    pickup: Option<RawPickup>,
    keycard_extra_weight: Option<f32>,
    #[serde(default)]
    firearm: Option<RawFirearm>,
}

#[derive(Deserialize)]
struct RawFirearm {
    #[serde(default)]
    subcomponents: Vec<RawSubcomponent>,
}

#[derive(Deserialize)]
struct RawSubcomponent {
    #[serde(default)]
    fields: BTreeMap<String, Value>,
}

#[derive(Deserialize)]
struct RawPickup {
    script: String,
    prefab: String,
    asset_id: Option<u32>,
    fields: BTreeMap<String, Value>,
}

/// The parts of schema.json this module needs.
#[derive(Deserialize)]
struct SchemaSubset {
    enums: Vec<EnumInfo>,
    item_weights: HashMap<String, WeightRule>,
    holiday_items: HashMap<String, HolidayRule>,
}

#[derive(Deserialize)]
struct EnumInfo {
    name: String,
    values: Vec<EnumValue>,
}

#[derive(Deserialize)]
struct EnumValue {
    name: String,
    value: i64,
}

#[derive(Deserialize)]
struct WeightRule {
    kind: String,
    declared_in: String,
    value: Option<f32>,
    field: Option<String>,
}

#[derive(Deserialize)]
struct HolidayRule {
    source: String,
    field: Option<String>,
    holidays: Option<Vec<i64>>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn load_test_item(enums: Value) -> Result<ItemDatabase, ItemDataError> {
        let items: ItemsFile = serde_json::from_value(json!({
            "items": [{
                "item_type": 7,
                "script": "Example.Item",
                "prefab": "Example",
                "category": 0,
                "tier_flags": 0,
                "fields": {},
            }]
        }))
        .unwrap();
        let schema: SchemaSubset = serde_json::from_value(json!({
            "enums": enums,
            "item_weights": {
                "Example.Item": {
                    "kind": "constant",
                    "declared_in": "Example.Item",
                    "value": 1.0,
                }
            },
            "holiday_items": {},
        }))
        .unwrap();
        ItemDatabase::from_data(items, schema)
    }

    #[test]
    fn ammo_pickup_requires_exact_u16_for_template_and_weight() {
        let load = |pickup: Value| {
            let items = serde_json::from_value(json!({"items": [{
                "item_type": 29, "script": "AmmoItem", "prefab": "Ammo9x19mm",
                "category": 0, "tier_flags": 0, "fields": {}, "pickup": pickup
            }]}))
            .unwrap();
            let schema = serde_json::from_value(json!({
                "enums": [{"name": "ItemType", "values": [{"name": "Ammo9x19mm", "value": 29}]}],
                "item_weights": {"AmmoItem": {"kind": "computed", "declared_in":
                    "InventorySystem.Items.Firearms.Ammo.AmmoItem"}}, "holiday_items": {}
            }))
            .unwrap();
            ItemDatabase::from_data(items, schema)
        };
        let pickup = |fields: Value| {
            json!({
                "script": "AmmoPickup", "prefab": "AmmoPickup", "asset_id": 1, "fields": fields
            })
        };
        for fields in [
            json!({}),
            json!({"SavedAmmo":null}),
            json!({"SavedAmmo":-1}),
            json!({"SavedAmmo":1.5}),
            json!({"SavedAmmo":"15"}),
            json!({"SavedAmmo":65536}),
        ] {
            assert!(
                load(pickup(fields))
                    .unwrap_err()
                    .to_string()
                    .contains("SavedAmmo")
            );
        }
        assert!(
            load(Value::Null)
                .unwrap_err()
                .to_string()
                .contains("SavedAmmo")
        );
        for count in [0_u16, 6, 14, 15, 30, 40, u16::MAX] {
            let db = load(pickup(json!({"SavedAmmo": count}))).unwrap();
            let item = &db.templates[0];
            assert_eq!(item.pickup.as_ref().unwrap().saved_ammo, Some(count));
            assert_eq!(
                item.weight,
                ItemWeight::Known(mono_float(
                    0.25f32 as f64 + f64::from(count) * 0.01f32 as f64
                ))
            );
        }
    }

    #[test]
    fn rejects_missing_or_ambiguous_item_type_enum() {
        let missing = load_test_item(json!([])).unwrap_err();
        assert!(missing.to_string().contains("missing ItemType enum"));

        let ambiguous = load_test_item(json!([
            {"name": "ItemType", "values": [{"name": "Example", "value": 7}]},
            {"name": "Other.ItemType", "values": [{"name": "Example", "value": 7}]},
        ]))
        .unwrap_err();
        assert!(ambiguous.to_string().contains("ambiguous ItemType enum"));
    }

    #[test]
    fn rejects_unknown_or_empty_item_type_name() {
        for values in [
            json!([{"name": "Other", "value": 8}]),
            json!([{"name": "", "value": 7}]),
            json!([{"name": "  ", "value": 7}]),
        ] {
            let error =
                load_test_item(json!([{"name": "ItemType", "values": values}])).unwrap_err();
            assert!(error.to_string().contains("missing or empty ItemType name"));
        }
    }

    #[test]
    fn preserves_valid_item_type_name_and_existing_ordinal_alias_order() {
        let data = load_test_item(json!([{
            "name": "InventorySystem.Items.ItemType",
            "values": [{"name": "Example", "value": 7}],
        }]))
        .unwrap();
        assert_eq!(data.templates[0].name, "Example");
        assert_eq!(data.templates[0].weight, ItemWeight::Known(1.0));

        let alias = load_test_item(json!([{
            "name": "InventorySystem.Items.ItemType",
            "values": [{"name": "Example", "value": 7}, {"name": "ExampleAlias", "value": 7}],
        }]))
        .unwrap();
        assert_eq!(alias.templates[0].name, "ExampleAlias");
    }
}
