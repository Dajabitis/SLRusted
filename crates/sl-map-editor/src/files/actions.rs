//! What blocks do: the `ActionEvents` property of a schematic's block.

use serde_json::{Map, Value};

use crate::files::values;

/// `ActionType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionKind {
    Command,
    Animation,
    SetProperty,
    Destroy,
    Unknown(i32),
}

/// `ActionGame`.
#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    pub kind: ActionKind,
    /// Seconds to wait before it.
    pub delay: f32,
    pub value: String,
    /// The block it acts on, or 0 for the one it belongs to.
    pub target: i64,
    /// `BlockType` of the target.
    pub block: i32,
    pub param: String,
    /// `AnimatorControllerParameterType`.
    pub param_type: i32,
}

/// `ActionEventList`: what happens on an event such as `OnInteracted`.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub id: String,
    pub actions: Vec<Action>,
}

fn field<'a>(object: &'a Map<String, Value>, key: &str) -> Option<&'a Value> {
    object.get(key).or_else(|| {
        let mut entries = object.iter();
        entries
            .find(|(name, _)| name.eq_ignore_ascii_case(key))
            .map(|(_, value)| value)
    })
}

/// Lists and objects may be stored as text that holds JSON.
fn unpacked(value: &Value) -> Option<Value> {
    match value {
        Value::String(text) => serde_json::from_str(text).ok(),
        Value::Null => None,
        other => Some(other.clone()),
    }
}

fn items(value: &Value) -> Vec<Value> {
    match unpacked(value) {
        Some(Value::Array(items)) => items,
        Some(single @ Value::Object(_)) => vec![single],
        _ => Vec::new(),
    }
}

fn text(object: &Map<String, Value>, key: &str) -> String {
    match field(object, key) {
        Some(Value::String(text)) => text.clone(),
        None | Some(Value::Null | Value::Array(_) | Value::Object(_)) => String::new(),
        Some(other) => other.to_string(),
    }
}

/// `ActionEventSerialization.ReadEventListsFromObject`.
pub fn events(value: &Value) -> Vec<Event> {
    items(value)
        .iter()
        .filter_map(unpacked)
        .enumerate()
        .filter_map(|(index, event)| {
            let event = event.as_object()?;
            let id = [text(event, "Id"), text(event, "EventId")]
                .into_iter()
                .find(|id| !id.trim().is_empty())
                .unwrap_or_else(|| format!("Event{}", index + 1));
            let actions = field(event, "Actions").map(items).unwrap_or_default();
            let actions = actions.iter().filter_map(unpacked);
            let actions = actions.filter_map(|a| Some(action(a.as_object()?)));
            Some(Event {
                id,
                actions: actions.collect(),
            })
        })
        .collect()
}

fn action(object: &Map<String, Value>) -> Action {
    let choice = |key: &str, names: &[(&str, i32)]| {
        let text = text(object, key);
        values::enum_value(&text, names).or_else(|| text.trim().parse().ok())
    };
    let kinds = [
        ("Command", 0),
        ("Animation", 1),
        ("SetComponentProperty", 3),
        ("Destroy", 4),
    ];
    let parameters = [("Float", 1), ("Int", 3), ("Bool", 4), ("Trigger", 9)];
    Action {
        kind: match choice("Type", &kinds).unwrap_or(0) {
            0 => ActionKind::Command,
            1 => ActionKind::Animation,
            3 => ActionKind::SetProperty,
            4 => ActionKind::Destroy,
            other => ActionKind::Unknown(other),
        },
        delay: values::number(&text(object, "ActionDelay")).unwrap_or(0.0),
        value: text(object, "Value"),
        target: text(object, "TargetId").trim().parse().unwrap_or(0),
        block: choice("BlockType", &[]).unwrap_or(0),
        param: text(object, "Param"),
        param_type: choice("ParamType", &parameters).unwrap_or(0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_read_from_objects_and_from_text() {
        let plain = serde_json::json!([
            {"Id": "OnInteracted", "Actions": [
                {"Type": 1, "ActionDelay": 0.5, "TargetId": 1099511653269i64,
                 "Param": "Parameters/Switch", "ParamType": 9},
                {"type": "Command", "value": "bc 5 hi"},
                {"Type": 2}
            ]},
            {"Actions": null}
        ]);
        let read = events(&plain);
        assert_eq!(read, events(&Value::String(plain.to_string())));
        assert_eq!(
            (read[0].id.as_str(), read[1].id.as_str()),
            ("OnInteracted", "Event2")
        );
        let [animation, command, unknown] = &read[0].actions[..] else {
            panic!("{read:?}");
        };
        assert_eq!(animation.kind, ActionKind::Animation);
        assert_eq!(
            (animation.delay, animation.target),
            (0.5, 1_099_511_653_269)
        );
        assert_eq!(
            (animation.param_type, animation.param.as_str()),
            (9, "Parameters/Switch")
        );
        assert_eq!(
            (command.kind, command.value.as_str()),
            (ActionKind::Command, "bc 5 hi")
        );
        assert_eq!(unknown.kind, ActionKind::Unknown(2));
        assert!(events(&serde_json::json!("not json")).is_empty());
    }
}
