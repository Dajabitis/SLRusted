//! Network objects for floor pickups selected by the map distributor.

use serde_json::json;
use sl_mapgen::pickups::SpawnedPickup;
use sl_net::world::NetObject;
use sl_proto::{ObjectTemplate, Schema};

use crate::objects::{ObjectError, instantiate, set_sync_var};

pub fn instantiate_pickup(
    schema: &Schema,
    template: &ObjectTemplate,
    pickup: &SpawnedPickup,
    serial: u16,
) -> Result<NetObject, ObjectError> {
    let mut object = instantiate(template);
    object.position = pickup.position;
    object.rotation = pickup.rotation;
    let behaviour = template
        .behaviours
        .iter()
        .find(|b| b.sync_var_index("Info").is_some())
        .ok_or_else(|| {
            ObjectError::MissingComponent(template.object.clone(), "ItemPickupBase".into())
        })?;
    set_sync_var(
        schema,
        template,
        &mut object,
        &behaviour.script,
        "Info",
        json!({
            "ItemId": pickup.item_type,
            "Serial": serial,
            "WeightKg": pickup.weight.unwrap_or(0.0),
            "SyncedFlags": if pickup.locked { 1 } else { 0 },
        }),
    )?;
    Ok(object)
}
