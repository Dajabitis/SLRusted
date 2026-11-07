//! KeycardDetailSynchronizer's serial-indexed payloads, in prefab Details order.
use mirror_proto::{NetworkWriter, message_id, pack};
use serde::Deserialize;

pub const DETAILS: &str = "InventorySystem.Items.Keycards.KeycardDetailSynchronizer+DetailsSyncMsg";

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CardOptions {
    pub name: Option<String>,
    pub holder: Option<String>,
    pub label: Option<String>,
    pub serial_number: Option<String>,
    pub containment: u8,
    pub armory: u8,
    pub admin: u8,
    pub permission_color: Option<[u8; 4]>,
    pub tint: Option<[u8; 4]>,
    pub label_color: Option<[u8; 4]>,
    pub wear: u8,
    pub rank: u8,
}

impl CardOptions {
    pub fn validate(&self) -> Result<(), String> {
        if [self.containment, self.armory, self.admin]
            .iter()
            .any(|v| *v > 3)
        {
            return Err("card permission levels must be 0..3".into());
        }
        if self
            .serial_number
            .as_ref()
            .is_some_and(|s| s.len() > 32 || !s.bytes().all(|b| b.is_ascii_digit()))
        {
            return Err("card serial_number must contain at most 32 digits".into());
        }
        if [&self.name, &self.holder, &self.label]
            .iter()
            .any(|s| s.as_ref().is_some_and(|s| s.len() > 128))
        {
            return Err("card text must be at most 128 UTF-8 bytes".into());
        }
        Ok(())
    }
}

pub fn payload(details: &[String], serial: u16, options: &CardOptions) -> Result<Vec<u8>, String> {
    options.validate()?;
    let mut w = NetworkWriter::new();
    for detail in details {
        match detail.rsplit('.').next().unwrap_or(detail) {
            "CustomItemNameDetail" => {
                w.write_string(options.name.as_deref());
            }
            "CustomPermsDetail" => {
                w.write_u16(crate::inventory::level_permissions(
                    options.containment as i64,
                    options.armory as i64,
                    options.admin as i64,
                ));
                w.write_bool(options.permission_color.is_some());
                if let Some(color) = options.permission_color {
                    w.write_bytes(&color);
                }
            }
            "CustomTintDetail" => {
                w.write_bytes(&options.tint.unwrap_or([255; 4]));
            }
            "CustomLabelDetail" => {
                w.write_string(options.label.as_deref())
                    .write_bytes(&options.label_color.unwrap_or([255; 4]));
            }
            "NametagDetail" => {
                w.write_string(options.holder.as_deref().or(Some("Name Not Set")));
            }
            "CustomSerialNumberDetail" => {
                w.write_string(options.serial_number.as_deref());
            }
            "SerialNumberDetail" => {
                w.write_u64(serial as u64).write_u8(0);
            }
            "CustomWearDetail" => {
                w.write_u8(options.wear);
            }
            "CustomRankDetail" => {
                w.write_u8(options.rank);
            }
            // Predefined details are applied directly from the client's prefab.
            "PredefinedPermsDetail"
            | "PredefinedRankDetail"
            | "PredefinedTintDetail"
            | "PredefinedWearDetail"
            | "TranslatedLabelDetail" => {}
            name => return Err(format!("unsupported keycard detail {name}")),
        }
    }
    if w.len() > 2048 {
        return Err("keycard payload is too large".into());
    }
    Ok(w.into_bytes())
}

pub fn message(serial: u16, payload: &[u8]) -> Vec<u8> {
    let mut w = NetworkWriter::new();
    // WriteArraySegment writes a fixed int length, unlike WriteBytesAndSize.
    w.write_u16(serial)
        .write_i32(payload.len() as i32)
        .write_bytes(payload);
    pack(message_id(DETAILS), w.as_bytes())
}
