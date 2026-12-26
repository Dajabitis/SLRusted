//! Server-specific settings (`UserSettings.ServerSpecific`): the wire protocol the Remote Admin
//! "server settings" tab uses. The server defines a list of settings, sends them as an
//! `SSSEntriesPack`, and clients answer with `SSSClientResponse` (a value) or `SSSUserStatusReport`
//! (their tab state). The server pushes label/value changes back with `SSSUpdateMessage`.
//!
//! The setting type codes and every field order come from the decompiled `ServerSpecificSettingBase`
//! subclasses and `ServerSpecificSettingsSync.AllSettingConstructors` (GroupHeader 0, Keybind 1,
//! Dropdown 2, TwoButtons 3, Slider 4, Plaintext 5, Button 6, TextArea 7).

use mirror_proto::{NetworkReader, NetworkWriter, stable_hash};

/// `UserSettings.ServerSpecific.SSSEntriesPack`.
pub const ENTRIES_PACK: &str = "UserSettings.ServerSpecific.SSSEntriesPack";
/// `UserSettings.ServerSpecific.SSSClientResponse`.
pub const CLIENT_RESPONSE: &str = "UserSettings.ServerSpecific.SSSClientResponse";
/// `UserSettings.ServerSpecific.SSSUpdateMessage`.
pub const UPDATE_MESSAGE: &str = "UserSettings.ServerSpecific.SSSUpdateMessage";
/// `UserSettings.ServerSpecific.SSSUserStatusReport`.
pub const STATUS_REPORT: &str = "UserSettings.ServerSpecific.SSSUserStatusReport";

/// `ServerSpecificSettingsSync.Version`.
pub const VERSION: i32 = 1;

/// `ServerSpecificSettingBase.UserResponseMode`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ResponseMode {
    None,
    ChangeOnly,
    AcquisitionAndChange,
}

/// The value a client reports for a setting (`DeserializeValue`), kept per user.
#[derive(Clone, Debug, PartialEq)]
pub enum UserValue {
    /// `SSKeybindSetting.SyncIsPressed` / `SSTwoButtonsSetting.SyncIsB`.
    Bool(bool),
    /// `SSDropdownSetting.SyncSelectionIndexRaw`.
    Selection(i32),
    /// `SSSliderSetting.SyncFloatValue`.
    Float(f32),
    /// `SSPlaintextSetting.SyncInputText`.
    Text(String),
    /// `SSButton.SyncLastPress` restarted (the button was pressed).
    Pressed,
}

/// The type-specific half of a setting; the common fields live on [`Setting`].
#[derive(Clone, Debug)]
pub enum Kind {
    /// `SSGroupHeader`.
    GroupHeader { reduced_padding: bool },
    /// `SSKeybindSetting`.
    Keybind {
        prevent_gui: bool,
        allow_spectator: bool,
        suggested_key: i32,
    },
    /// `SSDropdownSetting`.
    Dropdown {
        options: Vec<String>,
        default_index: u8,
        entry_type: u8,
    },
    /// `SSTwoButtonsSetting`.
    TwoButtons {
        option_a: String,
        option_b: String,
        default_is_b: bool,
    },
    /// `SSSliderSetting`.
    Slider {
        default: f32,
        min: f32,
        max: f32,
        integer: bool,
        value_format: String,
        display_format: String,
    },
    /// `SSPlaintextSetting`.
    Plaintext {
        default_text: Option<String>,
        placeholder: String,
        char_limit: u16,
        content_type: u8,
    },
    /// `SSButton`.
    Button { hold_time: f32, button_text: String },
    /// `SSTextArea`.
    TextArea { foldout: u8, alignment: i32 },
}

impl Kind {
    /// `ServerSpecificSettingsSync.GetCodeFromType`: the index in `AllSettingConstructors`.
    pub fn type_code(&self) -> u8 {
        match self {
            Kind::GroupHeader { .. } => 0,
            Kind::Keybind { .. } => 1,
            Kind::Dropdown { .. } => 2,
            Kind::TwoButtons { .. } => 3,
            Kind::Slider { .. } => 4,
            Kind::Plaintext { .. } => 5,
            Kind::Button { .. } => 6,
            Kind::TextArea { .. } => 7,
        }
    }

    pub fn response_mode(&self) -> ResponseMode {
        match self {
            Kind::GroupHeader { .. } | Kind::TextArea { .. } => ResponseMode::None,
            Kind::Button { .. } => ResponseMode::ChangeOnly,
            _ => ResponseMode::AcquisitionAndChange,
        }
    }
}

/// A defined setting (`ServerSpecificSettingBase`). `id` is the explicit `SettingId`, or the
/// label's stable hash when the constructor was given `null` (`SetId`).
#[derive(Clone, Debug)]
pub struct Setting {
    pub id: i32,
    pub label: String,
    pub hint: Option<String>,
    /// `CollectionId`; `byte.MaxValue` (255) means no collection.
    pub collection: u8,
    pub server_only: bool,
    pub kind: Kind,
}

impl Setting {
    pub fn new(id: Option<i32>, label: impl Into<String>, kind: Kind) -> Self {
        let label = label.into();
        let id = id.unwrap_or_else(|| stable_hash(&label));
        Self {
            id,
            label,
            hint: None,
            collection: u8::MAX,
            server_only: false,
            kind,
        }
    }

    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn server_only(mut self) -> Self {
        self.server_only = true;
        self
    }

    pub fn collection(mut self, collection: u8) -> Self {
        self.collection = collection;
        self
    }

    pub fn response_mode(&self) -> ResponseMode {
        self.kind.response_mode()
    }

    /// The value a fresh instance holds (`ApplyDefaultValues`); `None` for settings with no
    /// value (GroupHeader, TextArea, Button).
    pub fn default_value(&self) -> Option<UserValue> {
        match &self.kind {
            Kind::Keybind { .. } => Some(UserValue::Bool(false)),
            Kind::Dropdown { default_index, .. } => {
                Some(UserValue::Selection(i32::from(*default_index)))
            }
            Kind::TwoButtons { default_is_b, .. } => Some(UserValue::Bool(*default_is_b)),
            Kind::Slider { default, .. } => Some(UserValue::Float(*default)),
            Kind::Plaintext { default_text, .. } => Some(UserValue::Text(
                // `IsServerOnly ? DefaultText : string.Empty`.
                if self.server_only {
                    default_text.clone().unwrap_or_default()
                } else {
                    String::new()
                },
            )),
            _ => None,
        }
    }

    /// `SerializeEntry`: the base fields, then the subclass's.
    pub fn write_entry(&self, w: &mut NetworkWriter) {
        w.write_i32(self.id)
            .write_string(Some(&self.label))
            .write_string(self.hint.as_deref())
            .write_u8(self.collection)
            .write_bool(self.server_only);
        match &self.kind {
            Kind::GroupHeader { reduced_padding } => {
                w.write_bool(*reduced_padding);
            }
            Kind::Keybind {
                prevent_gui,
                allow_spectator,
                suggested_key,
            } => {
                w.write_bool(*prevent_gui)
                    .write_bool(*allow_spectator)
                    .write_i32(*suggested_key);
            }
            Kind::Dropdown {
                options,
                default_index,
                entry_type,
            } => {
                w.write_u8(*default_index)
                    .write_u8(*entry_type)
                    .write_u8(options.len() as u8);
                for option in options {
                    w.write_string(Some(option));
                }
            }
            Kind::TwoButtons {
                option_a,
                option_b,
                default_is_b,
            } => {
                w.write_string(Some(option_a))
                    .write_string(Some(option_b))
                    .write_bool(*default_is_b);
            }
            Kind::Slider {
                default,
                min,
                max,
                integer,
                value_format,
                display_format,
            } => {
                w.write_f32(*default)
                    .write_f32(*min)
                    .write_f32(*max)
                    .write_bool(*integer)
                    .write_string(Some(value_format))
                    .write_string(Some(display_format));
            }
            Kind::Plaintext {
                default_text,
                placeholder,
                char_limit,
                content_type,
            } => {
                w.write_string(default_text.as_deref())
                    .write_string(Some(placeholder))
                    .write_u16(*char_limit)
                    .write_u8(*content_type);
            }
            Kind::Button {
                hold_time,
                button_text,
            } => {
                w.write_f32(*hold_time).write_string(Some(button_text));
            }
            Kind::TextArea { foldout, alignment } => {
                w.write_u8(*foldout).write_i32(*alignment);
            }
        }
    }

    /// `DeserializeEntry`. `None` for an unknown type, a number that is not finite or a short entry.
    pub fn read_entry(r: &mut NetworkReader) -> Option<Self> {
        fn text(r: &mut NetworkReader) -> Option<String> {
            Some(r.read_string().ok()?.unwrap_or_default())
        }
        fn number(r: &mut NetworkReader) -> Option<f32> {
            r.read_f32().ok().filter(|value| value.is_finite())
        }
        let type_code = r.read_u8().ok()?;
        let id = r.read_i32().ok()?;
        let label = text(r)?;
        let hint = r.read_string().ok()?;
        let collection = r.read_u8().ok()?;
        let server_only = r.read_bool().ok()?;
        let kind = match type_code {
            0 => Kind::GroupHeader {
                reduced_padding: r.read_bool().ok()?,
            },
            1 => Kind::Keybind {
                prevent_gui: r.read_bool().ok()?,
                allow_spectator: r.read_bool().ok()?,
                suggested_key: r.read_i32().ok()?,
            },
            2 => {
                let default_index = r.read_u8().ok()?;
                let entry_type = r.read_u8().ok()?;
                let count = r.read_u8().ok()?;
                Kind::Dropdown {
                    options: (0..count).map(|_| text(r)).collect::<Option<_>>()?,
                    default_index,
                    entry_type,
                }
            }
            3 => Kind::TwoButtons {
                option_a: text(r)?,
                option_b: text(r)?,
                default_is_b: r.read_bool().ok()?,
            },
            4 => Kind::Slider {
                default: number(r)?,
                min: number(r)?,
                max: number(r)?,
                integer: r.read_bool().ok()?,
                value_format: text(r)?,
                display_format: text(r)?,
            },
            5 => Kind::Plaintext {
                default_text: r.read_string().ok()?,
                placeholder: text(r)?,
                char_limit: r.read_u16().ok()?,
                content_type: r.read_u8().ok()?,
            },
            6 => Kind::Button {
                hold_time: number(r)?,
                button_text: text(r)?,
            },
            7 => Kind::TextArea {
                foldout: r.read_u8().ok()?,
                alignment: r.read_i32().ok()?,
            },
            _ => return None,
        };
        Some(Self {
            id,
            label,
            hint,
            collection,
            server_only,
            kind,
        })
    }

    /// `DeserializeValue`: read the client's reported value. Returns `None` for settings that
    /// carry no value (GroupHeader, TextArea) or a malformed payload.
    pub fn read_value(&self, r: &mut NetworkReader) -> Option<UserValue> {
        let value = match &self.kind {
            Kind::Keybind { .. } => UserValue::Bool(r.read_bool().ok()?),
            Kind::Dropdown { .. } => UserValue::Selection(r.read_u8().ok()? as i32),
            Kind::TwoButtons { .. } => UserValue::Bool(r.read_bool().ok()?),
            Kind::Slider { .. } => {
                let value = r.read_f32().ok()?;
                let _dragging = r.read_bool().ok()?;
                if !value.is_finite() {
                    return None;
                }
                UserValue::Float(value)
            }
            Kind::Plaintext { char_limit, .. } => {
                // `ValidateInputText(reader.ReadString())`: a null string is legal and becomes
                // "" (the server-only custom colour field initializes to null). Mirror's
                // WriteString(null) is a zero length, not a malformed payload.
                let text = r.read_string().ok()?.unwrap_or_default();
                // `ValidateInputText` truncates to the original character limit.
                let text: String = text.chars().take(*char_limit as usize).collect();
                UserValue::Text(text)
            }
            Kind::Button { .. } => UserValue::Pressed,
            _ => return None,
        };
        (r.remaining() == 0).then_some(value)
    }

    /// The dropdown selection clamped to the options (`SyncSelectionIndexValidated`).
    pub fn validated_selection(&self, value: &UserValue) -> i32 {
        match (&self.kind, value) {
            (Kind::Dropdown { options, .. }, UserValue::Selection(raw)) => {
                (*raw).clamp(0, options.len().saturating_sub(1) as i32)
            }
            _ => 0,
        }
    }
}

/// `SSSEntriesPack.Serialize`: the version, the count, then each entry's type code and fields.
pub fn write_entries_pack(w: &mut NetworkWriter, settings: &[Setting], version: i32) {
    w.write_i32(version);
    w.write_u8(settings.len() as u8);
    for setting in settings {
        w.write_u8(setting.kind.type_code());
        setting.write_entry(w);
    }
}

/// `SSSEntriesPack`'s constructor from a reader: the version and the settings.
pub fn read_entries_pack(pack: &[u8]) -> Option<(i32, Vec<Setting>)> {
    let mut r = NetworkReader::new(pack);
    let version = r.read_i32().ok()?;
    let count = r.read_u8().ok()?;
    let settings = (0..count)
        .map(|_| Setting::read_entry(&mut r))
        .collect::<Option<_>>()?;
    (r.remaining() == 0).then_some((version, settings))
}

/// `SSSClientResponse`: the type code, the setting id, and the value payload.
pub struct ClientResponse {
    pub type_code: u8,
    pub id: i32,
    pub payload: Vec<u8>,
}

impl ClientResponse {
    pub fn read(payload: &[u8]) -> Option<Self> {
        let mut r = NetworkReader::new(payload);
        let type_code = r.read_u8().ok()?;
        let id = r.read_i32().ok()?;
        let len = r.read_i32().ok()?;
        if len < 0 {
            return None;
        }
        let payload = r.read_bytes(len as usize).ok()?.to_vec();
        (r.remaining() == 0).then_some(Self {
            type_code,
            id,
            payload,
        })
    }
}

/// `SSSUserStatusReport`: the client's settings version and whether the tab is open.
pub struct StatusReport {
    pub version: i32,
    pub tab_open: bool,
}

impl StatusReport {
    pub fn read(payload: &[u8]) -> Option<Self> {
        let mut r = NetworkReader::new(payload);
        let version = r.read_i32().ok()?;
        let tab_open = r.read_bool().ok()?;
        (r.remaining() == 0).then_some(Self { version, tab_open })
    }
}

/// `SSSUpdateMessage.Serialize`: the id, the type code, then the payload as an array segment
/// (`WriteArraySegment` = int length + bytes). The payload starts with the `updateBase` bool.
pub fn write_update_message(w: &mut NetworkWriter, id: i32, type_code: u8, payload: &[u8]) {
    w.write_i32(id).write_u8(type_code);
    w.write_i32(payload.len() as i32).write_bytes(payload);
}

/// A label/hint update (`SendUpdate` with `updateBase: true`), used by `SSTextArea.SendTextUpdate`
/// and the base `SendLabelUpdate`.
pub fn label_update_payload(label: &str, hint: Option<&str>) -> Vec<u8> {
    let mut w = NetworkWriter::new();
    w.write_bool(true)
        .write_string(Some(label))
        .write_string(hint);
    w.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn type_codes_follow_the_constructor_order() {
        let codes: Vec<u8> = [
            Kind::GroupHeader {
                reduced_padding: false,
            },
            Kind::Keybind {
                prevent_gui: true,
                allow_spectator: true,
                suggested_key: 0,
            },
            Kind::Dropdown {
                options: vec![],
                default_index: 0,
                entry_type: 0,
            },
            Kind::TwoButtons {
                option_a: String::new(),
                option_b: String::new(),
                default_is_b: false,
            },
            Kind::Slider {
                default: 0.0,
                min: 0.0,
                max: 1.0,
                integer: false,
                value_format: String::new(),
                display_format: String::new(),
            },
            Kind::Plaintext {
                default_text: None,
                placeholder: String::new(),
                char_limit: 64,
                content_type: 0,
            },
            Kind::Button {
                hold_time: 0.0,
                button_text: String::new(),
            },
            Kind::TextArea {
                foldout: 0,
                alignment: 257,
            },
        ]
        .iter()
        .map(Kind::type_code)
        .collect();
        assert_eq!(codes, [0, 1, 2, 3, 4, 5, 6, 7]);
    }

    #[test]
    fn a_null_id_is_the_labels_stable_hash() {
        let setting = Setting::new(
            None,
            "Confirm Spawning",
            Kind::Button {
                hold_time: 0.0,
                button_text: "Spawn".into(),
            },
        );
        assert_eq!(setting.id, stable_hash("Confirm Spawning"));
    }

    #[test]
    fn client_response_round_trips() {
        let mut w = NetworkWriter::new();
        w.write_u8(4)
            .write_i32(9)
            .write_i32(5)
            .write_bytes(&[1, 2, 3, 4, 5]);
        let response = ClientResponse::read(w.as_bytes()).unwrap();
        assert_eq!(response.type_code, 4);
        assert_eq!(response.id, 9);
        assert_eq!(response.payload, [1, 2, 3, 4, 5]);
    }

    #[test]
    fn a_slider_value_reads_the_float_and_dragging_flag() {
        let setting = Setting::new(
            Some(9),
            "Scale (X)",
            Kind::Slider {
                default: 1.0,
                min: 0.0,
                max: 25.0,
                integer: false,
                value_format: "0.00".into(),
                display_format: "x{0}".into(),
            },
        );
        let mut w = NetworkWriter::new();
        w.write_f32(2.5).write_bool(false);
        assert_eq!(
            setting.read_value(&mut NetworkReader::new(w.as_bytes())),
            Some(UserValue::Float(2.5))
        );
    }

    #[test]
    fn plaintext_truncates_to_the_character_limit() {
        let setting = Setting::new(
            Some(4),
            "Custom Color",
            Kind::Plaintext {
                default_text: None,
                placeholder: "...".into(),
                char_limit: 3,
                content_type: 0,
            },
        );
        let mut w = NetworkWriter::new();
        w.write_string(Some("255 0 0"));
        assert_eq!(
            setting.read_value(&mut NetworkReader::new(w.as_bytes())),
            Some(UserValue::Text("255".into()))
        );
    }
}
