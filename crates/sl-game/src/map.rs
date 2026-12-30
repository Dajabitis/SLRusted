//! The networked objects of the generated facility: those inside rooms
//! (`SpawnableRoom.SetupNetIdHandlers`) and the room connectors (doors, hallways, clutter).
//!
//! Clients build the rooms themselves from the seed and resolve room objects by asset id to their
//! own copy; the spawn message then sets the object's *local* transform, so room objects carry
//! the transform they have relative to their parent in the room prefab.

use std::collections::HashMap;

use mirror_proto::NetworkReader;
use serde_json::json;
use sl_mapgen::Facility;
use sl_net::world::NetObject;
use sl_proto::{ObjectTemplate, Schema, Templates};

use crate::objects::{ObjectError, instantiate, set_sync_var};

const DOOR_VARIANT: &str = "Interactables.Interobjects.DoorUtils.DoorVariant";
/// `DoorLockReason.SpecialDoorFeature`.
const SPECIAL_DOOR_FEATURE: u16 = 0x40;

/// A networked object of the map, before it is spawned.
pub struct MapObject {
    pub object: NetObject,
    /// World position, for logs and comparisons (the spawn message carries the local one).
    pub world_position: [f32; 3],
    pub world_rotation: [f32; 4],
    /// Accumulated scale, including for identities that stay under a scaled parent.
    pub world_scale: [f32; 3],
    /// Room prefab and path, or connector prefab.
    pub source: String,
    /// The prefab instance the object belongs to: a room (its index in `Facility::rooms`) or a
    /// connector (the room count + its index in `Facility::connectors`). With a component's own
    /// path this names the component instance, which nested identities share.
    pub instance: usize,
    /// Hierarchy path of the object in its instance.
    pub path: String,
    /// Serialized identity component key, when present in the local extracts.
    pub source_key: Option<String>,
    pub template: ObjectTemplate,
}

/// `AlphaWarheadOutsitePanel.Start`: the `localPosition` the panel gives itself.
const OUTSITE_PANEL_START: [f32; 3] = [0.0, 0.0, 9.0];

/// The start button and the card reader are siblings of the panel, so they stay where the prefab
/// has them when the panel moves away. Their points are relative to the panel in the prefab,
/// without the scale of the parent. Afterwards they are relative to where it has moved.
fn leave_buttons_behind(panel: &mut ObjectTemplate, world_scale: [f32; 3]) {
    let moved = crate::geometry::sub(panel.local_position, OUTSITE_PANEL_START);
    let moved = crate::geometry::rotate(crate::geometry::conjugate(panel.local_rotation), moved);
    let parent_scale: [f32; 3] = std::array::from_fn(|i| world_scale[i] / panel.local_scale[i]);
    for button in &mut panel.colliders {
        let point = crate::geometry::add(button.point, moved);
        button.point = std::array::from_fn(|i| point[i] * parent_scale[i]);
    }
}

/// Room objects first (rooms in generation order), then connectors, like the server spawns them.
/// Objects without a template are reported in the second list.
pub fn map_objects(facility: &Facility, templates: &Templates) -> (Vec<MapObject>, Vec<String>) {
    collect_map_objects(facility, templates, true)
}

/// PB2 build 27538155 keeps room identities under their authored parents.
/// StaticBaker.OnGenerationStage does not run ExtractType in this build.
pub fn pb2_map_objects(
    facility: &Facility,
    templates: &Templates,
) -> (Vec<MapObject>, Vec<String>) {
    collect_map_objects(facility, templates, false)
}

fn collect_map_objects(
    facility: &Facility,
    templates: &Templates,
    static_baking: bool,
) -> (Vec<MapObject>, Vec<String>) {
    let mut objects = Vec::new();
    let mut missing = Vec::new();
    for (room_index, room) in facility.rooms.iter().enumerate() {
        let mut path_counts = HashMap::new();
        for identity in &room.identities {
            *path_counts.entry(identity.path.as_str()).or_insert(0usize) += 1;
        }
        for identity in &room.identities {
            // Older extracts have only paths. A duplicated path cannot select the correct
            // sibling safely; require both extracts with source keys for those objects.
            let ambiguous = path_counts[identity.path.as_str()] > 1;
            let Some(template) = identity
                .source_key
                .as_ref()
                .and_then(|key| templates.nested_by_source.get(key))
                .or_else(|| {
                    (!ambiguous)
                        .then(|| {
                            templates
                                .nested
                                .get(&(room.prefab.clone(), identity.path.clone()))
                        })
                        .flatten()
                })
            else {
                missing.push(format!(
                    "{} / {}{}",
                    room.prefab,
                    identity.path,
                    if ambiguous {
                        " (ambiguous; regenerate identities.json and mapgen.json)"
                    } else {
                        ""
                    }
                ));
                continue;
            };
            let mut object = instantiate(template);
            object.asset_id = identity.asset_id;
            // StaticBaker moved extracted objects (doors, lockers...) to a root container
            // keeping their world pose; the others keep their place under their parent.
            if static_baking && identity.extracted {
                object.position = identity.position;
                object.rotation = identity.rotation;
                // Reparented to a scale-1 root, the spawn localScale is the accumulated (lossy)
                // scale, not the object's own prefab scale (`NetworkServer.SendSpawnMessage`).
                object.scale = identity.scale;
            } else {
                object.position = template.local_position;
                object.rotation = template.local_rotation;
            }
            objects.push(MapObject {
                object,
                world_position: identity.position,
                world_rotation: identity.rotation,
                world_scale: identity.scale,
                source: format!("{}/{}", room.prefab, identity.path),
                instance: room_index,
                path: identity.path.clone(),
                source_key: identity.source_key.clone(),
                template: template.clone(),
            });
        }
    }
    for (connector_index, connector) in facility.connectors.iter().enumerate() {
        let Some(asset_id) = connector.asset_id else {
            continue;
        };
        let Some(template) = templates.prefabs.get(&asset_id) else {
            missing.push(format!("connector {} ({asset_id})", connector.prefab));
            continue;
        };
        let mut object = instantiate(template);
        object.position = connector.position;
        object.rotation = connector.rotation;
        objects.push(MapObject {
            object,
            world_position: connector.position,
            world_rotation: connector.rotation,
            world_scale: template.local_scale,
            source: connector.prefab.clone(),
            instance: facility.rooms.len() + connector_index,
            path: template.object.clone(),
            source_key: None,
            template: template.clone(),
        });
    }
    (objects, missing)
}

/// `Transform.eulerAngles.y` in degrees, [0, 360) (Unity's Z-X-Y Euler order).
fn euler_y(q: [f32; 4]) -> f32 {
    let [x, y, z, w] = q;
    let yaw = (2.0 * (x * z + w * y))
        .atan2(1.0 - 2.0 * (x * x + y * y))
        .to_degrees();
    // Quaternion.Internal_MakePositive: tiny negative angles stay as they are.
    const NEGATIVE_FLIP: f32 = -0.0001;
    if yaw < NEGATIVE_FLIP {
        yaw + 360.0
    } else if yaw > 360.0 + NEGATIVE_FLIP {
        yaw - 360.0
    } else {
        yaw
    }
}

/// What server code sets on the map's objects between their instantiation and their spawn
/// (`Awake`/`Start`), in the order the objects woke up. `door_id_clock` is
/// `DoorVariant._serverDoorIdClock`, which carries over between rounds.
pub fn apply_spawn_state(
    schema: &Schema,
    objects: &mut [MapObject],
    door_id_clock: &mut u32,
) -> Result<(), ObjectError> {
    // A door woken up once keeps its id however many identities list it: a component belongs to
    // the identity on whose GameObject it sits (nested identities share their components with
    // the ones above them), or to its hierarchy path when no identity sits there.
    #[derive(Hash, PartialEq, Eq)]
    enum Owner {
        Identity(usize),
        Path(usize, String),
    }
    let mut identity_at: HashMap<(usize, &str), usize> = HashMap::new();
    for (i, o) in objects.iter().enumerate() {
        identity_at
            .entry((o.instance, o.path.as_str()))
            .or_insert(i);
    }
    let owners: Vec<Vec<Owner>> = objects
        .iter()
        .enumerate()
        .map(|(i, o)| {
            o.template
                .behaviours
                .iter()
                .map(|b| match b.path.split_once('/') {
                    None => Owner::Identity(i),
                    Some((_, below)) => {
                        let full = format!("{}/{below}", o.path);
                        match identity_at.get(&(o.instance, full.as_str())) {
                            Some(&j) => Owner::Identity(j),
                            None => Owner::Path(o.instance, full),
                        }
                    }
                })
                .collect()
        })
        .collect();
    // `LandlinePhone.Start` (server): phones sharing a prefab name are
    // suffixed with NATO codes in spawn order — the second phone renames the
    // first to `<name> ALPHA`, the third is `<name> CHARLIE`, and from the
    // 27th duplicate on the suffix is numeric. Names are finalized here,
    // before the objects spawn (the vanilla rename lands a frame later but
    // reaches the same wire state).
    {
        const LANDLINE_PHONE: &str = "PlayerRoles.Voice.LandlinePhones.LandlinePhone";
        const CODES: [&str; 26] = [
            "ALPHA", "BRAVO", "CHARLIE", "DELTA", "ECHO", "FOXTROT", "GOLF", "HOTEL", "INDIA",
            "JULIETT", "KILO", "LIMA", "MIKE", "NOVEMBER", "OSCAR", "PAPA", "QUEBEC", "ROMEO",
            "SIERRA", "TANGO", "UNIFORM", "VICTOR", "WHISKEY", "XRAY", "YANKEE", "ZULU",
        ];
        let mut phone_objects: Vec<usize> = Vec::new();
        let mut phone_names: Vec<String> = Vec::new();
        let mut renames: Vec<(usize, String)> = Vec::new();
        for (i, o) in objects.iter().enumerate() {
            let Some(component) = o.template.behaviour_index(LANDLINE_PHONE) else {
                continue;
            };
            let behaviour = &o.template.behaviours[component];
            if !behaviour.enabled || behaviour.path != o.template.object {
                continue;
            }
            let Some(var) = behaviour.sync_var_index("<PhoneName>k__BackingField") else {
                continue;
            };
            let bytes = o.object.components[component].state().sync_vars.get(var);
            if bytes.is_empty() {
                continue;
            }
            let mut reader = NetworkReader::new(bytes);
            let Ok(Some(base)) = reader.read_string() else {
                continue;
            };
            let mut num = 0usize;
            let mut first: Option<usize> = None;
            for (j, name) in phone_names.iter().enumerate() {
                if name.starts_with(&base) {
                    if num == 0 {
                        first = Some(j);
                    }
                    num += 1;
                }
            }
            let final_name = if num == 0 {
                base.clone()
            } else if num >= CODES.len() {
                format!("{base} {num}")
            } else {
                if num == 1
                    && let Some(j) = first
                {
                    let renamed = format!("{base} {}", CODES[0]);
                    phone_names[j] = renamed.clone();
                    renames.push((phone_objects[j], renamed));
                }
                format!("{base} {}", CODES[num])
            };
            phone_objects.push(i);
            phone_names.push(final_name);
        }
        for (index, name) in renames {
            let o = &mut objects[index];
            let _ = set_sync_var(
                schema,
                &o.template.clone(),
                &mut o.object,
                LANDLINE_PHONE,
                "<PhoneName>k__BackingField",
                json!(name),
            );
        }
        // Every phone whose final name differs from its prefab base name.
        for (&index, name) in phone_objects.iter().zip(&phone_names) {
            let o = &mut objects[index];
            let _ = set_sync_var(
                schema,
                &o.template.clone(),
                &mut o.object,
                LANDLINE_PHONE,
                "<PhoneName>k__BackingField",
                json!(name),
            );
        }
    }
    for o in objects.iter_mut() {
        if o.template
            .behaviour_index("AlphaWarheadOutsitePanel")
            .is_some()
        {
            leave_buttons_behind(&mut o.template, o.world_scale);
        }
    }
    let mut door_ids: HashMap<(Owner, String), u8> = HashMap::new();
    for (o, owners) in objects.iter_mut().zip(owners) {
        let template = &o.template;
        for ((index, behaviour), owner) in template.behaviours.iter().enumerate().zip(owners) {
            let script = behaviour.script.as_str();
            let state = o.object.components[index].state_mut();
            if behaviour.enabled && behaviour.path == template.object {
                match script {
                    "AlphaWarheadOutsitePanel" => {
                        // AlphaWarheadOutsitePanel.Start changes the spawn-local pose only.
                        o.object.position = OUTSITE_PANEL_START;
                    }
                    "MapGeneration.Distributors.EmergencyGenerator" => {
                        // GeneratorBase.ServerUpdate publishes the floored time remaining.
                        // A fresh generator starts with zero elapsed time.
                        let field = |name: &str| {
                            behaviour.sync_var_index(name).ok_or_else(|| {
                                ObjectError::MissingSyncVar(script.into(), name.into())
                            })
                        };
                        let total = field("_totalActivationTime")?;
                        let remaining = field("_syncTime")?;
                        if let Ok(seconds) =
                            NetworkReader::new(state.sync_vars.get(total)).read_f32()
                            && seconds.is_finite()
                            && seconds > 0.0
                            && seconds.floor() <= f32::from(i16::MAX)
                        {
                            let initial = seconds.floor() as i16;
                            state
                                .sync_vars
                                .set(remaining, initial.to_le_bytes().to_vec());
                        }
                    }
                    _ => {}
                }
            }
            if schema
                .hierarchy(script)
                .iter()
                .any(|c| c.name == DOOR_VARIANT)
            {
                // DoorVariant.Awake: the next door id, wrapping 255 → 1.
                let key = (owner, script.to_owned());
                let door_id = *door_ids.entry(key).or_insert_with(|| {
                    *door_id_clock += 1;
                    if *door_id_clock > 255 {
                        *door_id_clock = 1;
                    }
                    *door_id_clock as u8
                });
                let id = behaviour
                    .sync_var_index("DoorId")
                    .expect("DoorVariant.DoorId");
                state.sync_vars.set(id, vec![door_id]);
                if script == "Interactables.Interobjects.Timed173PryableDoor" {
                    // Locked until the round starts.
                    let locks = behaviour
                        .sync_var_index("ActiveLocks")
                        .expect("DoorVariant.ActiveLocks");
                    let current =
                        u16::from_le_bytes(state.sync_vars.get(locks).try_into().unwrap());
                    state.sync_vars.set(
                        locks,
                        (current | SPECIAL_DOOR_FEATURE).to_le_bytes().to_vec(),
                    );
                }
            }
        }
        let starts = |script: &str| {
            template
                .behaviour_index(script)
                .is_some_and(|i| template.behaviours[i].enabled)
        };
        if starts("RoomLightController") {
            set_sync_var(
                schema,
                template,
                &mut o.object,
                "RoomLightController",
                "LightsEnabled",
                json!(true),
            )?;
        }
        if starts(STRUCTURE_POSITION_SYNC) {
            set_structure_pose(
                schema,
                template,
                &mut o.object,
                o.world_position,
                o.world_rotation,
            )?;
        }
    }
    Ok(())
}

const STRUCTURE_POSITION_SYNC: &str = "MapGeneration.Distributors.StructurePositionSync";

/// `StructurePositionSync.Start` on the server: the world pose, yaw in steps of 5.625°.
/// 15.0 removed `StructurePositionSync`; structures take their spawn transform
/// directly, so a missing behaviour is a no-op rather than an error.
pub fn set_structure_pose(
    schema: &Schema,
    template: &ObjectTemplate,
    object: &mut NetObject,
    position: [f32; 3],
    rotation: [f32; 4],
) -> Result<(), ObjectError> {
    if template.behaviour_index(STRUCTURE_POSITION_SYNC).is_none() {
        return Ok(());
    }
    let [x, y, z] = position;
    let yaw = (euler_y(rotation) / 5.625).round_ties_even() as i32 as i8;
    set_sync_var(
        schema,
        template,
        object,
        STRUCTURE_POSITION_SYNC,
        "_position",
        json!({ "x": x, "y": y, "z": z }),
    )?;
    set_sync_var(
        schema,
        template,
        object,
        STRUCTURE_POSITION_SYNC,
        "_rotationY",
        json!(yaw),
    )?;
    Ok(())
}
