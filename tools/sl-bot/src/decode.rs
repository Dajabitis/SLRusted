//! Protocol-level decoding of what the server sends: spawn payloads (SyncVars, SyncLists),
//! role sync, stats, search promises and server-specific settings.
//!
//! The decoder walks the same schema the server encodes with (`sl_proto::Schema` writers and
//! generated writers), so a payload either reads to its exact end or is reported as malformed.

use std::collections::BTreeMap;

use mirror_proto::{NetworkReader, ReadError};
use serde_json::{Value, json};
use sl_proto::Schema;

/// A value decoded from the wire, in the JSON shape `sl_proto::values::encode` accepts, so a
/// decoded state can be re-encoded and compared byte for byte.
pub fn decode_value(schema: &Schema, r: &mut NetworkReader, ty: &str) -> Result<Value, ReadError> {
    let Some(writer) = schema.writers.get(ty) else {
        return Err(ReadError::InvalidData("no writer for type"));
    };
    decode_call(schema, r, writer, Some(ty))
}

fn decode_call(
    schema: &Schema,
    r: &mut NetworkReader,
    call: &str,
    ty: Option<&str>,
) -> Result<Value, ReadError> {
    let (class, method) = call.rsplit_once("::").unwrap_or(("", call));
    if class == "Mirror.NetworkWriterExtensions"
        && let Some(v) = builtin(r, method)?
    {
        return Ok(v);
    }
    if let Some(v) = custom(r, call)? {
        return Ok(v);
    }
    if class == "Mirror.GeneratedNetworkCode" {
        let generated = method.strip_prefix("_Write_").map(|t| t.replace('/', "+"));
        let ty = ty.map(str::to_owned).or(generated).unwrap_or_default();
        let Some(steps) = schema.generated_writers.get(&ty) else {
            return Err(ReadError::InvalidData("no generated writer"));
        };
        let mut out = serde_json::Map::new();
        for step in steps {
            let v = match schema
                .writers
                .iter()
                .find(|(_, writer)| **writer == step.call)
            {
                Some((step_ty, _))
                    if !step.call.starts_with("Mirror.NetworkWriterExtensions::") =>
                {
                    decode_call(schema, r, &step.call, Some(step_ty))?
                }
                _ => decode_call(schema, r, &step.call, None)?,
            };
            match &step.field {
                Some(f) => {
                    out.insert(f.clone(), v);
                }
                None => return Ok(v),
            }
        }
        return Ok(Value::Object(out));
    }
    Err(ReadError::InvalidData("writer not ported"))
}

fn vec3(r: &mut NetworkReader) -> Result<Value, ReadError> {
    let v = r.read_vector3()?;
    Ok(json!({"x": v[0], "y": v[1], "z": v[2]}))
}

fn builtin(r: &mut NetworkReader, method: &str) -> Result<Option<Value>, ReadError> {
    let v = match method {
        "WriteBool" => json!(r.read_bool()?),
        "WriteByte" => json!(r.read_u8()?),
        "WriteSByte" => json!(r.read_i8()?),
        "WriteShort" => json!(r.read_i16()?),
        "WriteUShort" => json!(r.read_u16()?),
        "WriteInt" => json!(r.read_i32()?),
        "WriteUInt" => json!(r.read_u32()?),
        "WriteLong" => json!(r.read_i64()?),
        "WriteULong" => json!(r.read_u64()?),
        "WriteFloat" => json!(r.read_f32()?),
        "WriteDouble" => json!(r.read_f64()?),
        "WriteString" => json!(r.read_string()?),
        "WriteVector2" => {
            let v = r.read_vector2()?;
            json!({"x": v[0], "y": v[1]})
        }
        "WriteVector3" => vec3(r)?,
        "WriteVector4" | "WriteQuaternion" => {
            let v = r.read_quaternion()?;
            json!({"x": v[0], "y": v[1], "z": v[2], "w": v[3]})
        }
        "WriteColor" => {
            let v = r.read_quaternion()?;
            json!({"r": v[0], "g": v[1], "b": v[2], "a": v[3]})
        }
        "WriteColor32" => {
            let v = r.read_color32()?;
            json!({"r": v[0], "g": v[1], "b": v[2], "a": v[3]})
        }
        "WriteVector3Nullable" => {
            if r.read_bool()? {
                vec3(r)?
            } else {
                Value::Null
            }
        }
        "WriteNetworkIdentity" | "WriteGameObject" | "WriteTransform" | "WriteNetworkBehaviour" => {
            json!(r.read_u32()?)
        }
        _ => return Ok(None),
    };
    Ok(Some(v))
}

fn custom(r: &mut NetworkReader, call: &str) -> Result<Option<Value>, ReadError> {
    let v = match call {
        "RecyclablePlayerIdReaderWriter::WriteRecyclablePlayerId" => {
            json!({"Value": sl_game::fpc::read_player_id(r)?})
        }
        "InventorySystem.Items.Pickups.PickupSyncInfoSerializer::WritePickupSyncInfo" => {
            let item = r.read_i8()?;
            let serial = r.read_u16()?;
            let weight = r.read_f32()?;
            let flags = r.read_u8()?;
            json!({"ItemId": item, "Serial": serial, "WeightKg": weight, "SyncedFlags": flags})
        }
        "AlphaWarheadSyncInfoSerializer::WriteAlphaWarheadSyncInfo" => {
            let start = r.read_f64()?;
            if start != 0.0 {
                let scenario = r.read_u8()?;
                let kind = r.read_u8()?;
                json!({"StartTime": start, "ScenarioId": scenario, "ScenarioType": kind})
            } else {
                json!({"StartTime": start})
            }
        }
        "RelativePositioning.RelativePositionSerialization::WriteRelativePosition" => {
            let p = sl_game::waypoints::RelativePosition::read(r)?;
            json!({"WaypointId": p.waypoint, "PositionX": p.x, "PositionY": p.y, "PositionZ": p.z})
        }
        "Utils.Networking.ReferenceHubReaderWriter::WriteReferenceHub" => {
            json!({"Value": sl_game::fpc::read_player_id(r)?})
        }
        "PlayerRoles.PlayerRoleEnumsReadersWriters::WriteRoleType" => json!(r.read_i8()?),
        "AdminToys.RoomReaderWriters::WriteRoomIdentifier" => {
            json!([r.read_i8()?, r.read_i8()?, r.read_i8()?])
        }
        "PlayerRoles.Ragdolls.RagdollDataReaderWriter::WriteRagdollData" => {
            // `RagdollData`: role, nickname, the damage handler, the waypoint-relative pose,
            // a low-precision quaternion, scale, creation time, serial and the player id.
            let role = r.read_i8()?;
            let nickname = r.read_string()?;
            let handler = read_damage_handler(r)?;
            let position = sl_game::waypoints::RelativePosition::read(r)?;
            let rotation = [r.read_i8()?, r.read_i8()?, r.read_i8()?, r.read_i8()?];
            let scale = r.read_vector3()?;
            let created = r.read_f64()?;
            let serial = r.read_u16()?;
            let player_id = sl_game::fpc::read_player_id(r)?;
            json!({
                "Role": role, "Nickname": nickname, "Handler": handler,
                "Position": {"WaypointId": position.waypoint, "PositionX": position.x,
                             "PositionY": position.y, "PositionZ": position.z},
                "Rotation": rotation, "Scale": scale, "CreationTime": created,
                "Serial": serial, "PlayerId": player_id,
            })
        }
        _ => return Ok(None),
    };
    Ok(Some(v))
}

/// `DamageHandlerBase.WriteDamageHandler` read back: the handler id, the victim's velocity,
/// an optional attacker and the handler's own data. Attacker presence follows the handler id
/// (the game's `AttackerDamageHandler` subclasses); handlers without one skip the player id.
fn read_damage_handler(r: &mut NetworkReader) -> Result<Value, ReadError> {
    let id = r.read_u8()?;
    // CustomReasonFirearm writes its translation before the base data.
    let pre_translation = if id == 18 { Some(r.read_u8()?) } else { None };
    let velocity = [r.read_i16()?, r.read_i16()?, r.read_i16()?];
    // AttackerDamageHandler ids: Firearm 1, Scp 4, MicroHid 7, Disruptor 11, Jailbird 12,
    // CustomReasonFirearm 18, Scp1509 20. The rest (Warhead 2, Universal 3, Explosion 9,
    // Scp018 10) have no attacker.
    let has_attacker = matches!(id, 1 | 4 | 7 | 11 | 12 | 18 | 20);
    let attacker = if has_attacker {
        Some(sl_game::fpc::read_player_id(r)?)
    } else {
        None
    };
    let extra = match id {
        2 | 9 | 10 | 12 | 20 => json!(null),
        3 | 4 => json!(r.read_u8()?),
        7 => json!({"firing_mode": r.read_u8()?, "disintegrate": r.read_bool()?}),
        11 => json!(r.read_u8()?),
        1 | 18 => json!({
            "weapon": r.read_i8()?, "ammo": r.read_i8()?, "hitbox": r.read_u8()?,
            "direction": [r.read_i8()?, r.read_i8()?],
        }),
        _ => return Err(ReadError::InvalidData("unknown damage handler id")),
    };
    Ok(json!({
        "id": id, "velocity": velocity, "attacker": attacker,
        "pre_translation": pre_translation, "extra": extra,
    }))
}

/// One SyncVar of a component: its name, type and decoded value.
#[derive(Clone, Debug)]
pub struct Var {
    pub name: String,
    pub ty: String,
    pub value: Value,
}

/// A decoded component (`NetworkBehaviour`) state.
#[derive(Clone, Debug, Default)]
pub struct ComponentView {
    pub script: String,
    pub vars: Vec<Var>,
    /// SyncLists as raw per-item bytes (their item types need game knowledge to decode).
    pub lists: Vec<Vec<Vec<u8>>>,
    /// Bytes after the SyncVars the decoder cannot type (`OnSerialize` overrides, initial tails).
    pub tail: Vec<u8>,
    /// The full component body (safety byte included) for exact comparisons.
    pub raw: Vec<u8>,
}

impl ComponentView {
    pub fn var(&self, name: &str) -> Option<&Value> {
        self.vars.iter().find(|v| v.name == name).map(|v| &v.value)
    }
}

/// Decodes one component body: the safety byte, then lists and SyncVars per the template.
/// `levels` are the SyncVar counts per class level (base first); `vars` their (name, type) pairs;
/// `list_item_sizes` the encoded size of one item of each SyncList (`None` = variable size, kept
/// as raw tail). Custom `OnSerialize` classes stop after the lists (the game formats the rest).
pub fn decode_component(
    schema: &Schema,
    body: &[u8],
    script: &str,
    levels: &[usize],
    vars: &[(String, String)],
    list_item_sizes: &[Option<usize>],
    initial: bool,
) -> Result<ComponentView, ReadError> {
    if body.is_empty() {
        return Err(ReadError::InvalidData("empty component"));
    }
    // SLRusted serializes every component with the default `ComponentState::on_serialize`
    // (no game class overrides `Component::on_serialize`); `OnSerialize` overrides that append
    // bytes in the game travel as `initial_tail` and end up in `tail` here.
    //
    // The safety byte is the body length's low 8 bits, so the true length is ambiguous when
    // several components follow. Try each candidate smallest first: the typed decode must
    // consume the candidate exactly (no trailing bytes), which picks the right one.
    let mut last_error = ReadError::InvalidData("component body length");
    for k in 0..=(body.len() / 256) {
        let candidate = k * 256 + body[0] as usize;
        if candidate > body.len() - 1 {
            continue;
        }
        match decode_component_body(
            schema,
            &body[..candidate + 1],
            script,
            levels,
            vars,
            list_item_sizes,
            initial,
        ) {
            Ok(view) => {
                if std::env::var("SLBOT_DECODE_TRACE").is_ok() && view.raw.len() > 1 {
                    eprintln!(
                        "decode ok: {script} body {} bytes, vars {:?}, tail {}",
                        view.raw.len() - 1,
                        view.vars.iter().map(|v| v.name.clone()).collect::<Vec<_>>(),
                        view.tail.len()
                    );
                }
                return Ok(view);
            }
            Err(e) => {
                if std::env::var("SLBOT_DECODE_TRACE").is_ok() {
                    eprintln!("decode candidate {candidate} for {script}: {e}");
                }
                last_error = e;
            }
        }
    }
    Err(last_error)
}

fn decode_component_body(
    schema: &Schema,
    body: &[u8],
    script: &str,
    levels: &[usize],
    vars: &[(String, String)],
    list_item_sizes: &[Option<usize>],
    initial: bool,
) -> Result<ComponentView, ReadError> {
    let mut view = ComponentView {
        script: script.to_owned(),
        raw: body.to_vec(),
        ..Default::default()
    };
    let mut r = NetworkReader::new(&body[1..]);
    // SyncLists: initial all-items, delta a dirty mask and per-list operations.
    for size in list_item_sizes {
        if initial {
            let count = r.read_u32()?;
            if count as usize > r.remaining() {
                return Err(ReadError::InvalidData("sync list count exceeds payload"));
            }
            let mut items = Vec::new();
            match size {
                Some(n) => {
                    for _ in 0..count {
                        items.push(r.read_bytes(*n)?.to_vec());
                    }
                }
                None => {
                    // Unknown item encoding: the rest of the component stays raw.
                    view.tail = r.rest().to_vec();
                    view.lists.push(items);
                    return Ok(view);
                }
            }
            let _skip = r.read_u32()?;
            view.lists.push(items);
        } else {
            // Deltas share one mask for all lists; handled by the caller below.
            break;
        }
    }
    if !initial {
        // `ComponentState::on_serialize` always writes the SyncList dirty mask in delta mode,
        // even for components without lists.
        let mask = r.read_u64()?;
        for (i, size) in list_item_sizes.iter().enumerate() {
            if mask & (1 << i) == 0 {
                continue;
            }
            let Some(n) = size else {
                view.tail = r.rest().to_vec();
                return Ok(view);
            };
            let count = r.read_u32()?;
            if count as usize > r.remaining() {
                return Err(ReadError::InvalidData("sync list ops exceed payload"));
            }
            for _ in 0..count {
                let op = r.read_u8()?;
                match op {
                    0 => {
                        r.read_bytes(*n)?;
                    }
                    1 => {}
                    2 => {
                        r.read_u32()?;
                        r.read_bytes(*n)?;
                    }
                    3 => {
                        r.read_u32()?;
                    }
                    4 => {
                        r.read_u32()?;
                        r.read_bytes(*n)?;
                    }
                    _ => return Err(ReadError::InvalidData("unknown sync list op")),
                }
            }
        }
    }
    // SyncVars per class level: initial all values, delta a mask per level then dirty values.
    // This mirrors SLRusted's `SyncVars::serialize` (one mask per level with vars), which is
    // what this server sends; the original game's weaved chain can differ for classes whose
    // base overrides `SerializeSyncVars` without declaring vars of its own.
    let mut index = 0;
    for &count in levels {
        if count == 0 {
            continue;
        }
        let mask = if initial { u64::MAX } else { r.read_u64()? };
        for (i, (name, ty)) in vars.iter().enumerate().skip(index).take(count) {
            if mask & (1 << i) != 0 {
                let value = decode_value(schema, &mut r, ty)?;
                view.vars.push(Var {
                    name: name.clone(),
                    ty: ty.clone(),
                    value,
                });
            }
        }
        index += count;
    }
    // The body must be consumed exactly: any leftover means this candidate length was wrong
    // (or the payload is malformed). Initial tails only exist on known custom classes.
    if r.remaining() != 0 {
        if initial && has_initial_tail(script) {
            view.tail = r.rest().to_vec();
        } else {
            return Err(ReadError::InvalidData("component body has trailing bytes"));
        }
    }
    Ok(view)
}

/// Classes whose `OnSerialize` appends bytes after the SyncVars in the initial state
/// (`ComponentState.initial_tail` in SLRusted): the admin toys' parent id and waypoint id.
fn has_initial_tail(script: &str) -> bool {
    script == "AdminToys.AdminToyBase"
        || script.starts_with("AdminToys.")
        || script == "MapGeneration.Distributors.StructurePositionSync"
}

/// The `NetworkIdentity` payload of a Spawn or EntityState message: a var-uint component mask,
/// then per-component bodies (safety byte + body). `component_bit` mirrors the server's
/// `(uint)(1 << i)` with the C# 5-bit shift mask.
pub fn decode_identity(
    schema: &Schema,
    payload: &[u8],
    behaviours: &[sl_proto::templates::BehaviourTemplate],
    initial: bool,
) -> Result<BTreeMap<usize, ComponentView>, ReadError> {
    let mut out = BTreeMap::new();
    if payload.is_empty() {
        return Ok(out);
    }
    let mut r = NetworkReader::new(payload);
    let mask = r.read_var_u64()?;
    for (i, b) in behaviours.iter().enumerate() {
        let bit = (1u32 << (i & 31)) as u64;
        if mask & bit == 0 {
            continue;
        }
        // The safety byte (the body length's low 8 bits) starts the component body; the
        // decoder bounds the body by it and the typed content.
        let body_at = r.position();
        let _safety = r.read_u8()?;
        let levels: Vec<usize> = schema
            .hierarchy(&b.script)
            .iter()
            .map(|c| c.sync_vars.len())
            .collect();
        let list_sizes: Vec<Option<usize>> = schema
            .hierarchy(&b.script)
            .iter()
            .flat_map(|c| c.sync_objects.iter())
            .map(|l| fixed_item_size(schema, &l.ty))
            .collect();
        // The template's list count is authoritative: the hierarchy walk can miss a base
        // class's SyncObjects, but the encoder writes exactly `state.lists.len()` of them.
        let list_sizes: Vec<Option<usize>> = if list_sizes.len() == b.state.lists.len() {
            list_sizes
        } else {
            vec![Some(1); b.state.lists.len()]
        };
        let view = decode_component(
            schema,
            &payload[body_at..],
            &b.script,
            &levels,
            &b.sync_vars,
            &list_sizes,
            initial,
        )?;
        // `decode_component` bounds the body by its safety byte; consume exactly that body.
        let consumed = view.raw.len() - 1;
        r.read_bytes(consumed)?;
        out.insert(i, view);
    }
    if r.remaining() != 0 {
        return Err(ReadError::InvalidData(
            "identity payload has trailing bytes",
        ));
    }
    Ok(out)
}

/// The encoded size of one `SyncList<T>` item when `T` is fixed size.
fn fixed_item_size(schema: &Schema, list_ty: &str) -> Option<usize> {
    // "Mirror.SyncList`1<System.Byte>" and friends.
    let item = list_ty.split('<').nth(1)?.trim_end_matches('>');
    Some(match item {
        "System.Byte" | "System.SByte" | "System.Boolean" => 1,
        "System.UInt16" | "System.Int16" => 2,
        "System.UInt32" | "System.Int32" | "System.Single" => 4,
        "System.UInt64" | "System.Int64" | "System.Double" => 8,
        _ => {
            // A generated struct of fixed-size fields could be measured, but variable-size
            // writers (strings, arrays) make the general case unbounded: keep it raw.
            let _ = schema;
            return None;
        }
    })
}

/// `PlayerRoles.RoleSyncInfo` as the receiving client sees it.
#[derive(Clone, Debug)]
pub struct RoleSync {
    pub net_id: u32,
    pub role: i8,
    pub unit_name_id: Option<u8>,
    pub position: Option<sl_game::waypoints::RelativePosition>,
    pub yaw: Option<u16>,
    /// The spectator's private byte (0 = no death screen); a death screen follows when non-zero.
    pub private: Option<u8>,
    pub death_screen: Vec<u8>,
}

pub fn decode_role_sync(payload: &[u8], receiver_net_id: u32) -> Result<RoleSync, ReadError> {
    use sl_game::roles::{is_flamingo, is_human, is_scp, role, uses_unit_names};
    let mut r = NetworkReader::new(payload);
    let net_id = r.read_u32()?;
    let role_id = r.read_i8()?;
    let mut sync = RoleSync {
        net_id,
        role: role_id,
        unit_name_id: None,
        position: None,
        yaw: None,
        private: None,
        death_screen: Vec::new(),
    };
    // `PlayerRoleBase.Serialize(writer, isReceiverOwner)`: the owner alone gets a
    // spawn-flags byte ahead of the role data (mirrors `write_role_sync`).
    if net_id == receiver_net_id {
        let _ = r.read_u8()?;
    }
    if is_flamingo(role_id) {
        let _ = r.read_u8()?; // Scp1507Role spawn reason
        sync.position = Some(sl_game::waypoints::RelativePosition::read(&mut r)?);
        sync.yaw = Some(r.read_u16()?);
    } else if is_human(role_id) || is_scp(role_id) {
        if uses_unit_names(role_id) {
            sync.unit_name_id = Some(r.read_u8()?);
        }
        if role_id == role::SCP_049_2 {
            let _ = r.read_u16()?;
            let _ = r.read_bool()?;
        }
        sync.position = Some(sl_game::waypoints::RelativePosition::read(&mut r)?);
        sync.yaw = Some(r.read_u16()?);
    } else if matches!(role_id, role::SPECTATOR | role::OVERWATCH) && net_id == receiver_net_id {
        let private = r.read_u8()?;
        sync.private = Some(private);
        if private != 0 {
            sync.death_screen = r.rest().to_vec();
        }
    }
    Ok(sync)
}

/// `PlayerStatsSystem.SyncedStatMessages+StatMessage`.
#[derive(Clone, Debug)]
pub struct StatUpdate {
    pub net_id: u32,
    pub sync_id: u8,
    pub max: bool,
    pub value: f64,
}

pub fn decode_stat(payload: &[u8]) -> Result<StatUpdate, ReadError> {
    let mut r = NetworkReader::new(payload);
    let net_id = r.read_u32()?;
    let sync_id = r.read_u8()?;
    let max = r.read_bool()?;
    // The value's width is the stat module's (`stats::class_changed`): health-like u16
    // (including the 15.0 EssenceStat, sync id 6), stamina/flags/vigor u8,
    // hume shield u16 current / f32 max.
    let value = match (sync_id, max) {
        (0 | 1 | 6, _) => f64::from(r.read_u16()?),
        (2 | 3 | 5, _) => f64::from(r.read_u8()?),
        (4, false) => f64::from(r.read_u16()?),
        (4, true) => f64::from(r.read_f32()?),
        _ => return Err(ReadError::InvalidData("unknown stat sync id")),
    };
    if r.remaining() != 0 {
        return Err(ReadError::InvalidData("stat payload has trailing bytes"));
    }
    Ok(StatUpdate {
        net_id,
        sync_id,
        max,
        value,
    })
}

/// A server-specific setting the server defined (`SSSEntriesPack`), enough to answer it.
#[derive(Clone, Debug)]
pub struct SssEntry {
    pub type_code: u8,
    pub id: i32,
    pub label: String,
    pub server_only: bool,
}

/// `SSSEntriesPack.Serialize` read back: version and the entries' identity fields.
pub fn decode_entries_pack(payload: &[u8]) -> Result<(i32, Vec<SssEntry>), ReadError> {
    let mut r = NetworkReader::new(payload);
    let version = r.read_i32()?;
    let count = r.read_u8()?;
    let mut entries = Vec::new();
    for _ in 0..count {
        let type_code = r.read_u8()?;
        let id = r.read_i32()?;
        let label = r.read_string()?.unwrap_or_default();
        let _hint = r.read_string()?;
        let _collection = r.read_u8()?;
        let server_only = r.read_bool()?;
        // The type-specific fields (`Setting::write_entry`).
        match type_code {
            0 => {
                r.read_bool()?;
            }
            1 => {
                r.read_bool()?;
                r.read_bool()?;
                r.read_i32()?;
            }
            2 => {
                r.read_u8()?;
                r.read_u8()?;
                let options = r.read_u8()?;
                for _ in 0..options {
                    r.read_string()?;
                }
            }
            3 => {
                r.read_string()?;
                r.read_string()?;
                r.read_bool()?;
            }
            4 => {
                r.read_f32()?;
                r.read_f32()?;
                r.read_f32()?;
                r.read_bool()?;
                r.read_string()?;
                r.read_string()?;
            }
            5 => {
                r.read_string()?;
                r.read_string()?;
                r.read_u16()?;
                r.read_u8()?;
            }
            6 => {
                r.read_f32()?;
                r.read_string()?;
            }
            7 => {
                r.read_u8()?;
                r.read_i32()?;
            }
            _ => return Err(ReadError::InvalidData("unknown SSS type code")),
        }
        entries.push(SssEntry {
            type_code,
            id,
            label,
            server_only,
        });
    }
    if r.remaining() != 0 {
        return Err(ReadError::InvalidData("entries pack has trailing bytes"));
    }
    Ok((version, entries))
}

#[cfg(test)]
mod tests {
    use super::*;
    use mirror_proto::NetworkWriter;

    #[test]
    fn role_sync_round_trip() {
        let mut w = NetworkWriter::new();
        w.write_u32(7).write_i8(sl_game::roles::role::CLASS_D);
        sl_game::waypoints::RelativePosition {
            waypoint: 33,
            x: 1,
            y: 2,
            z: 3,
            out_of_range: false,
        }
        .write(&mut w);
        w.write_u16(1000);
        let sync = decode_role_sync(w.as_bytes(), 9).unwrap();
        assert_eq!((sync.net_id, sync.role), (7, sl_game::roles::role::CLASS_D));
        assert_eq!(sync.position.unwrap().waypoint, 33);
        assert_eq!(sync.yaw, Some(1000));
    }

    #[test]
    fn stat_widths() {
        let mut w = NetworkWriter::new();
        w.write_u32(5).write_u8(4).write_u8(1).write_f32(1500.0);
        let s = decode_stat(w.as_bytes()).unwrap();
        assert_eq!((s.net_id, s.sync_id, s.max, s.value), (5, 4, true, 1500.0));
        let mut w = NetworkWriter::new();
        w.write_u32(5).write_u8(0).write_u8(0).write_u16(87);
        assert_eq!(decode_stat(w.as_bytes()).unwrap().value, 87.0);
    }

    /// A component body decoded against a hand-built schema: the safety byte, the always-present
    /// SyncList delta mask, one dirty-mask level and the value. This is the shape that broke the
    /// first decoder (a component without lists still carries the list mask in deltas).
    #[test]
    fn component_delta_with_empty_list_mask() {
        let schema: Schema = serde_json::from_value(json!({
            "messages": [], "behaviours": [
                {"name": "TestVar", "base": null, "is_abstract": false,
                 "overrides_on_serialize": false, "overrides_serialize_sync_vars": true,
                 "sync_vars": [{"name": "Flag", "type": "System.Boolean", "hook": null,
                                "dirty_bit": 1, "initializer": null}],
                 "sync_objects": [], "remote_calls": []}
            ],
            "writers": {"System.Boolean": "Mirror.NetworkWriterExtensions::WriteBool"},
            "generated_writers": {}, "enums": []
        }))
        .unwrap();
        // safety = 10 (body 10 bytes): list mask (8) + syncvar mask (8)... wait 8+8+1=17.
        let body = {
            let mut b = vec![17u8];
            b.extend_from_slice(&0u64.to_le_bytes()); // list mask: none
            b.extend_from_slice(&1u64.to_le_bytes()); // syncvar mask: Flag dirty
            b.push(1); // Flag = true
            b
        };
        let view = decode_component(
            &schema,
            &body,
            "TestVar",
            &[1],
            &[("Flag".into(), "System.Boolean".into())],
            &[],
            false,
        )
        .unwrap();
        assert_eq!(view.var("Flag"), Some(&json!(true)));
        assert!(view.tail.is_empty());
    }

    #[test]
    fn ragdoll_data_round_trip() {
        let schema: Schema = serde_json::from_value(json!({
            "messages": [], "behaviours": [],
            "writers": {
                "PlayerRoles.Ragdolls.RagdollData":
                    "PlayerRoles.Ragdolls.RagdollDataReaderWriter::WriteRagdollData"
            },
            "generated_writers": {}, "enums": []
        }))
        .unwrap();
        let mut w = NetworkWriter::new();
        w.write_i8(sl_game::roles::role::CLASS_D)
            .write_string(Some("Victim"));
        // Universal handler (id 3), no attacker: velocity, translation.
        w.write_u8(3);
        for c in [100i16, -200, 300] {
            w.write_i16(c);
        }
        w.write_u8(sl_game::damage::translation::DECONTAMINATION);
        sl_game::waypoints::RelativePosition {
            waypoint: 33,
            x: 1,
            y: 2,
            z: 3,
            out_of_range: false,
        }
        .write(&mut w);
        for c in [0i8, 0, 0, 127] {
            w.write_i8(c);
        }
        w.write_vector3([1.0, 1.0, 1.0])
            .write_f64(12.5)
            .write_u16(7);
        sl_game::fpc::write_player_id(&mut w, 2);
        let mut r = NetworkReader::new(w.as_bytes());
        let v = decode_value(&schema, &mut r, "PlayerRoles.Ragdolls.RagdollData").unwrap();
        assert_eq!(r.remaining(), 0);
        assert_eq!(v["Nickname"], json!("Victim"));
        assert_eq!(v["Handler"]["id"], json!(3));
        assert_eq!(v["Handler"]["attacker"], json!(null));
        assert_eq!(v["PlayerId"], json!(2));
    }

    #[test]
    fn entries_pack_round_trip() {
        let mut w = NetworkWriter::new();
        w.write_i32(1).write_u8(2);
        // A plaintext setting (type 5).
        w.write_u8(5)
            .write_i32(3)
            .write_string(Some("Custom Color"));
        w.write_string(None).write_u8(255).write_bool(true);
        w.write_string(None)
            .write_string(Some("..."))
            .write_u16(10)
            .write_u8(0);
        // A slider (type 4).
        w.write_u8(4).write_i32(0).write_string(Some("Intensity"));
        w.write_string(None).write_u8(255).write_bool(false);
        w.write_f32(1.0)
            .write_f32(0.0)
            .write_f32(100.0)
            .write_bool(false)
            .write_string(Some(""))
            .write_string(Some(""));
        let (version, entries) = decode_entries_pack(w.as_bytes()).unwrap();
        assert_eq!(version, 1);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].label, "Custom Color");
        assert!(entries[0].server_only);
        assert_eq!(entries[1].type_code, 4);
    }
}
