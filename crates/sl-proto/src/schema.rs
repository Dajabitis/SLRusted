//! The schema extracted from the game's assemblies (`data/schema/schema.json`, from
//! `tools/schema-extract`). It is read at runtime: game-derived data is never committed.

use std::collections::HashMap;
use std::path::Path;

use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
pub struct SyncVar {
    pub name: String,
    #[serde(rename = "type")]
    pub ty: String,
    pub hook: Option<String>,
    pub dirty_bit: u64,
    /// The constant the constructor assigns, if any.
    pub initializer: Option<serde_json::Value>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SyncObject {
    pub name: String,
    #[serde(rename = "type")]
    pub ty: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct RemoteCall {
    pub kind: String,
    pub signature: String,
    pub hash: u16,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Behaviour {
    pub name: String,
    pub base: Option<String>,
    pub is_abstract: bool,
    pub overrides_on_serialize: bool,
    /// The class declares its own Weaver `SerializeSyncVars` (a dirty mask per such class).
    #[serde(default)]
    pub overrides_serialize_sync_vars: bool,
    pub sync_vars: Vec<SyncVar>,
    pub sync_objects: Vec<SyncObject>,
    pub remote_calls: Vec<RemoteCall>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Message {
    pub name: String,
    pub id: u16,
}

#[derive(Clone, Debug, Deserialize)]
pub struct WriteStep {
    pub field: Option<String>,
    pub call: String,
}

/// Where a holiday class gets `TargetHolidays` from; `holidays` when built in code.
#[derive(Clone, Debug, Deserialize)]
pub struct HolidayInfo {
    pub holidays: Option<Vec<i32>>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Schema {
    pub game_version: Option<String>,
    pub messages: Vec<Message>,
    pub behaviours: Vec<Behaviour>,
    /// Type → writer method (`Class::Method`).
    pub writers: HashMap<String, String>,
    /// Type → the steps of its Weaver-generated writer.
    pub generated_writers: HashMap<String, Vec<WriteStep>>,
    /// Every `StatusEffectBase` class; `Some` for `IHolidayEffect`s.
    #[serde(default)]
    pub status_effects: HashMap<String, Option<HolidayInfo>>,
    /// The Central Server's master key (`CentralServerKeyCache.MasterKey`).
    pub central_master_key_pem: Option<String>,
    #[serde(default)]
    pub enums: Vec<EnumDef>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct EnumDef {
    pub name: String,
    pub values: Vec<EnumValue>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct EnumValue {
    pub name: String,
    pub value: i64,
}

#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    #[error("reading {0}: {1}")]
    Io(String, std::io::Error),
    #[error("parsing {0}: {1}")]
    Json(String, serde_json::Error),
    #[error("cyclic behaviour hierarchy in {0}: {1}")]
    BehaviourCycle(String, String),
}

impl Schema {
    pub fn load(path: &Path) -> Result<Self, LoadError> {
        let name = path.display().to_string();
        let text = std::fs::read_to_string(path).map_err(|e| LoadError::Io(name.clone(), e))?;
        Self::parse(&text, name)
    }

    fn parse(text: &str, name: String) -> Result<Self, LoadError> {
        let schema: Self =
            serde_json::from_str(text).map_err(|e| LoadError::Json(name.clone(), e))?;
        for behaviour in &schema.behaviours {
            if schema.checked_hierarchy(&behaviour.name).is_none() {
                return Err(LoadError::BehaviourCycle(name, behaviour.name.clone()));
            }
        }
        Ok(schema)
    }

    /// Ids of the game's own network messages (everything but Mirror's). Registering them all
    /// keeps a client from being disconnected for a message the server does not handle yet;
    /// the game registers a handler for each message clients send.
    pub fn game_message_ids(&self) -> impl Iterator<Item = u16> + '_ {
        self.messages
            .iter()
            .filter(|m| !m.name.starts_with("Mirror."))
            .map(|m| m.id)
    }

    /// A value of an enum (by its short or full name) by name, ignoring case, or by number.
    pub fn enum_value(&self, enum_name: &str, value: &str) -> Option<i64> {
        let e = self
            .enums
            .iter()
            .find(|e| e.name == enum_name || e.name.ends_with(&format!(".{enum_name}")))?;
        if let Ok(n) = value.parse::<i64>() {
            return e.values.iter().any(|v| v.value == n).then_some(n);
        }
        e.values
            .iter()
            .find(|v| v.name.eq_ignore_ascii_case(value))
            .map(|v| v.value)
    }

    /// The name of an enum value.
    pub fn enum_name(&self, enum_name: &str, value: i64) -> Option<&str> {
        self.enums
            .iter()
            .find(|e| e.name == enum_name || e.name.ends_with(&format!(".{enum_name}")))?
            .values
            .iter()
            .find(|v| v.value == value)
            .map(|v| v.name.as_str())
    }

    /// Every value of an enum, in declaration order (`Enum.GetValues`); empty when unknown.
    /// Unity's `LightType` declares both the obsolete `Area` and its replacement `Rectangle` at
    /// the same value, and `Enum.GetValues` returns both.
    pub fn enum_values(&self, enum_name: &str) -> Vec<(i64, &str)> {
        self.enums
            .iter()
            .find(|e| e.name == enum_name || e.name.ends_with(&format!(".{enum_name}")))
            .map(|e| {
                e.values
                    .iter()
                    .map(|v| (v.value, v.name.as_str()))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn behaviour(&self, name: &str) -> Option<&Behaviour> {
        self.behaviours.iter().find(|b| b.name == name)
    }

    /// The class chain of a behaviour, base first, up to (excluding) `Mirror.NetworkBehaviour`.
    /// An invalid cycle in a directly constructed schema yields no usable hierarchy.
    pub fn hierarchy(&self, name: &str) -> Vec<&Behaviour> {
        self.checked_hierarchy(name).unwrap_or_default()
    }

    fn checked_hierarchy(&self, name: &str) -> Option<Vec<&Behaviour>> {
        let mut chain: Vec<&Behaviour> = Vec::new();
        let mut current = self.behaviour(name);
        while let Some(b) = current {
            if b.name == "Mirror.NetworkBehaviour" {
                break;
            }
            if chain.iter().any(|previous| std::ptr::eq(*previous, b)) {
                return None;
            }
            chain.push(b);
            current = b.base.as_deref().and_then(|n| self.behaviour(n));
        }
        chain.reverse();
        Some(chain)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cyclic_behaviour_hierarchy_is_rejected_without_changing_valid_chains() {
        fn schema_text(rows: &[(&str, Option<&str>)]) -> String {
            let behaviours: Vec<_> = rows
                .iter()
                .map(|(name, base)| {
                    serde_json::json!({
                        "name": name,
                        "base": base,
                        "is_abstract": false,
                        "overrides_on_serialize": false,
                        "sync_vars": [],
                        "sync_objects": [],
                        "remote_calls": [],
                    })
                })
                .collect();
            serde_json::json!({
                "messages": [],
                "behaviours": behaviours,
                "writers": {},
                "generated_writers": {},
            })
            .to_string()
        }

        for rows in [
            vec![("SelfCycle", Some("SelfCycle"))],
            vec![("A", Some("B")), ("B", Some("A")), ("Leaf", Some("A"))],
        ] {
            let text = schema_text(&rows);
            assert!(matches!(
                Schema::parse(&text, "test schema".to_owned()),
                Err(LoadError::BehaviourCycle(_, _))
            ));
            let direct: Schema = serde_json::from_str(&text).unwrap();
            for (name, _) in rows {
                assert!(direct.hierarchy(name).is_empty());
            }
        }

        let text = schema_text(&[
            ("Leaf", Some("Base")),
            ("Sibling", Some("Base")),
            ("Base", Some("ExternalParent")),
            ("TerminalChild", Some("Mirror.NetworkBehaviour")),
            // Mirror.NetworkBehaviour is the intentional traversal boundary.
            ("Mirror.NetworkBehaviour", Some("TerminalChild")),
            // Existing first-name lookup semantics are unchanged.
            ("Base", Some("Sibling")),
        ]);
        let schema = Schema::parse(&text, "test schema".to_owned()).unwrap();
        for (name, expected) in [("Leaf", ["Base", "Leaf"]), ("Sibling", ["Base", "Sibling"])] {
            assert_eq!(
                schema
                    .hierarchy(name)
                    .iter()
                    .map(|b| b.name.as_str())
                    .collect::<Vec<_>>(),
                expected
            );
        }
        assert_eq!(schema.hierarchy("TerminalChild")[0].name, "TerminalChild");
        assert_eq!(schema.hierarchy("TerminalChild").len(), 1);
        assert!(schema.hierarchy("Mirror.NetworkBehaviour").is_empty());
        assert!(schema.hierarchy("Unknown").is_empty());
    }
}
