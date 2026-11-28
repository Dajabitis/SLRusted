//! Encodes values of game types the way their Mirror writers do.
//!
//! Values come as JSON in the shape Unity serializes them (`{"x":..,"y":..,"z":..}` for vectors,
//! numbers for enums, objects for structs); `null` is the type's default. The writer of a type is
//! looked up in the schema: Mirror's built-in writers and Weaver-generated ones (followed step by
//! step) are handled generically, the game's hand-written writers are ported here.

use mirror_proto::NetworkWriter;
use serde_json::Value;

use crate::schema::Schema;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EncodeError {
    #[error("no writer known for type {0}")]
    UnknownType(String),
    #[error("writer {0} is not ported")]
    UnsupportedWriter(String),
}

fn num(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        Some(Value::Bool(b)) => *b as u8 as f64,
        _ => 0.0,
    }
}

fn int(v: Option<&Value>) -> i64 {
    match v {
        Some(Value::Number(n)) => n
            .as_i64()
            .or_else(|| n.as_u64().map(|u| u as i64))
            .unwrap_or_else(|| n.as_f64().unwrap_or(0.0) as i64),
        Some(Value::Bool(b)) => *b as i64,
        _ => 0,
    }
}

fn field<'a>(v: Option<&'a Value>, name: &str) -> Option<&'a Value> {
    v.and_then(|v| v.get(name)).filter(|v| !v.is_null())
}

fn floats<const N: usize>(v: Option<&Value>, names: [&str; N]) -> [f32; N] {
    names.map(|n| num(field(v, n)) as f32)
}

/// Mirror's `NetworkWriterExtensions.Write*` by method name.
fn builtin(w: &mut NetworkWriter, method: &str, v: Option<&Value>) -> bool {
    match method {
        "WriteBool" => w.write_bool(int(v) != 0),
        "WriteByte" => w.write_u8(int(v) as u8),
        "WriteSByte" => w.write_i8(int(v) as i8),
        "WriteShort" => w.write_i16(int(v) as i16),
        "WriteUShort" => w.write_u16(int(v) as u16),
        "WriteInt" => w.write_i32(int(v) as i32),
        "WriteUInt" => w.write_u32(int(v) as u32),
        "WriteLong" => w.write_i64(int(v)),
        "WriteULong" => w.write_u64(int(v) as u64),
        "WriteFloat" => w.write_f32(num(v) as f32),
        "WriteDouble" => w.write_f64(num(v)),
        "WriteString" => w.write_string(v.and_then(Value::as_str)),
        "WriteVector2" => w.write_vector2(floats(v, ["x", "y"])),
        "WriteVector3" => w.write_vector3(floats(v, ["x", "y", "z"])),
        "WriteVector4" => w.write_quaternion(floats(v, ["x", "y", "z", "w"])),
        "WriteQuaternion" => w.write_quaternion(floats(v, ["x", "y", "z", "w"])),
        "WriteColor" => w.write_quaternion(floats(v, ["r", "g", "b", "a"])),
        "WriteColor32" => {
            w.write_color32([0, 1, 2, 3].map(|i| int(field(v, ["r", "g", "b", "a"][i])) as u8))
        }
        "WriteVector3Nullable" => {
            let present = v.is_some_and(|v| !v.is_null());
            w.write_nullable(present, |w| {
                w.write_vector3(floats(v, ["x", "y", "z"]));
            })
        }
        // References are netIds; a template has no spawned object to point at.
        "WriteNetworkIdentity" | "WriteGameObject" | "WriteTransform" | "WriteNetworkBehaviour" => {
            w.write_u32(0)
        }
        _ => return false,
    };
    true
}

/// The game's hand-written writers.
fn custom(w: &mut NetworkWriter, method: &str, v: Option<&Value>) -> Result<bool, EncodeError> {
    match method {
        "RecyclablePlayerIdReaderWriter::WriteRecyclablePlayerId" => {
            let mut n = int(field(v, "Value"));
            while n >= 0 {
                w.write_u8(n.min(255) as u8);
                n -= 255;
            }
        }
        "InventorySystem.Items.Pickups.PickupSyncInfoSerializer::WritePickupSyncInfo" => {
            w.write_i8(int(field(v, "ItemId")) as i8)
                .write_u16(int(field(v, "Serial")) as u16)
                .write_f32(num(field(v, "WeightKg")) as f32)
                .write_u8(int(field(v, "SyncedFlags")) as u8);
        }
        "AlphaWarheadSyncInfoSerializer::WriteAlphaWarheadSyncInfo" => {
            let start = num(field(v, "StartTime"));
            w.write_f64(start);
            if start != 0.0 {
                w.write_u8(int(field(v, "ScenarioId")) as u8)
                    .write_u8(int(field(v, "ScenarioType")) as u8);
            }
        }
        "RelativePositioning.RelativePositionSerialization::WriteRelativePosition" => {
            let waypoint = int(field(v, "WaypointId")) as u8;
            w.write_u8(waypoint);
            if waypoint > 0 {
                for axis in ["PositionX", "PositionY", "PositionZ"] {
                    w.write_i16(int(field(v, axis)) as i16);
                }
            }
        }
        // A player reference is its RecyclablePlayerId; none in a template (player id 0).
        "Utils.Networking.ReferenceHubReaderWriter::WriteReferenceHub" => {
            w.write_u8(0);
        }
        "PlayerRoles.PlayerRoleEnumsReadersWriters::WriteRoleType" => {
            w.write_i8(int(v) as i8);
        }
        "AdminToys.RoomReaderWriters::WriteRoomIdentifier" => {
            // `MainCoords` as three sbytes; a template without a room writes 0.
            match v {
                Some(Value::Array(coords)) if coords.len() == 3 => {
                    for coord in coords {
                        w.write_i8(int(Some(coord)) as i8);
                    }
                }
                _ => {
                    w.write_bytes(&[0, 0, 0]);
                }
            }
        }
        "PlayerRoles.Ragdolls.RagdollDataReaderWriter::WriteRagdollData" => {
            return Err(EncodeError::UnsupportedWriter(method.into()));
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// Writes `value` of C# type `ty`.
pub fn encode(
    schema: &Schema,
    w: &mut NetworkWriter,
    ty: &str,
    value: Option<&Value>,
) -> Result<(), EncodeError> {
    let value = value.filter(|v| !v.is_null());
    let Some(writer) = schema.writers.get(ty) else {
        return Err(EncodeError::UnknownType(ty.into()));
    };
    encode_call(schema, w, writer, Some(ty), value)
}

fn encode_call(
    schema: &Schema,
    w: &mut NetworkWriter,
    call: &str,
    ty: Option<&str>,
    value: Option<&Value>,
) -> Result<(), EncodeError> {
    let (class, method) = call.rsplit_once("::").unwrap_or(("", call));
    if class == "Mirror.NetworkWriterExtensions" && builtin(w, method, value) {
        return Ok(());
    }
    if custom(w, call, value)? {
        return Ok(());
    }
    if class == "Mirror.GeneratedNetworkCode" {
        // `_Write_Namespace.Outer/Inner` writes `Namespace.Outer+Inner`.
        let generated = method.strip_prefix("_Write_").map(|t| t.replace('/', "+"));
        let ty = ty.map(str::to_owned).or(generated).unwrap_or_default();
        let Some(steps) = schema.generated_writers.get(&ty) else {
            return Err(EncodeError::UnknownType(ty));
        };
        for step in steps {
            let v = match &step.field {
                Some(f) => field(value, f),
                None => value,
            };
            match schema
                .writers
                .iter()
                .find(|(_, writer)| **writer == step.call)
            {
                // A step calling another type's writer: encode as that type.
                Some((step_ty, _))
                    if !step.call.starts_with("Mirror.NetworkWriterExtensions::") =>
                {
                    encode_call(schema, w, &step.call, Some(step_ty), v)?
                }
                _ => encode_call(schema, w, &step.call, None, v)?,
            }
        }
        return Ok(());
    }
    Err(EncodeError::UnsupportedWriter(call.into()))
}
