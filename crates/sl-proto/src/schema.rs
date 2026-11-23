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
}

impl Schema {
    pub fn load(path: &Path) -> Result<Self, LoadError> {
        let name = path.display().to_string();
        let text = std::fs::read_to_string(path).map_err(|e| LoadError::Io(name.clone(), e))?;
        serde_json::from_str(&text).map_err(|e| LoadError::Json(name, e))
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
    pub fn hierarchy(&self, name: &str) -> Vec<&Behaviour> {
        let mut chain = Vec::new();
        let mut current = self.behaviour(name);
        while let Some(b) = current {
            if b.name == "Mirror.NetworkBehaviour" {
                break;
            }
            chain.push(b);
            current = b.base.as_deref().and_then(|n| self.behaviour(n));
        }
        chain.reverse();
        chain
    }
}
