//! Networked objects built from templates, and the scene objects of the Facility scene.

use mirror_proto::NetworkWriter;
use mirror_proto::component::Component;
use serde_json::{Value, json};
use sl_net::MirrorServer;
use sl_net::world::{NetObject, World};
use sl_proto::values::{EncodeError, encode};
use sl_proto::{ObjectTemplate, Schema};

#[derive(Debug, thiserror::Error)]
pub enum ObjectError {
    #[error("{0} has no component {1}")]
    MissingComponent(String, String),
    #[error("{0} has no SyncVar {1}")]
    MissingSyncVar(String, String),
    #[error("encoding {0}.{1}: {2}")]
    Encode(String, String, EncodeError),
}

/// `Instantiate`: the template's components, scale and (for scene objects) transform.
pub fn instantiate(template: &ObjectTemplate) -> NetObject {
    let components: Vec<Box<dyn Component>> = template
        .behaviours
        .iter()
        .map(|b| Box::new(b.state.clone()) as Box<dyn Component>)
        .collect();
    let mut object = NetObject::new(template.scene_id, template.asset_id, components);
    object.server_only = template.server_only;
    object.scale = template.local_scale;
    if template.scene_id != 0 {
        object.position = template.local_position;
        object.rotation = template.local_rotation;
    }
    object
}

/// Sets a SyncVar by name, marking it dirty if the value changes.
pub fn set_sync_var(
    schema: &Schema,
    template: &ObjectTemplate,
    object: &mut NetObject,
    script: &str,
    sync_var: &str,
    value: Value,
) -> Result<bool, ObjectError> {
    let c = template
        .behaviour_index(script)
        .ok_or_else(|| ObjectError::MissingComponent(template.object.clone(), script.into()))?;
    let b = &template.behaviours[c];
    let i = b
        .sync_var_index(sync_var)
        .ok_or_else(|| ObjectError::MissingSyncVar(script.into(), sync_var.into()))?;
    let mut w = NetworkWriter::new();
    encode(schema, &mut w, &b.sync_vars[i].1, Some(&value))
        .map_err(|e| ObjectError::Encode(script.into(), sync_var.into(), e))?;
    Ok(object.components[c]
        .state_mut()
        .sync_vars
        .set(i, w.into_bytes()))
}

/// Server settings the scene objects show to clients.
#[derive(Clone, Debug)]
pub struct SceneConfig {
    /// `player_list_title`: the player list's header (`ServerConfigSynchronizer.ServerName`),
    /// rich text allowed.
    pub player_list_title: String,
}

impl Default for SceneConfig {
    fn default() -> Self {
        Self {
            player_list_title: "<color=red>SL: Rusted</color>".into(),
        }
    }
}

/// `NetworkServer.SpawnObjects` for the Facility scene: every scene object, with what server code
/// changes on them before anyone connects. Returns their net ids.
pub fn spawn_scene_objects(
    schema: &Schema,
    scene: &[ObjectTemplate],
    config: &SceneConfig,
    world: &mut World,
    server: &mut MirrorServer,
    now: f64,
) -> Result<Vec<u32>, ObjectError> {
    let mut ids = Vec::new();
    for template in scene {
        let mut object = instantiate(template);
        if template.behaviour_index("AlphaWarheadController").is_some() {
            // AlphaWarheadController resets the cooldown when the round is set up.
            set_sync_var(
                schema,
                template,
                &mut object,
                "AlphaWarheadController",
                "CooldownEndTime",
                json!(0.0),
            )?;
        }
        if template
            .behaviour_index("ServerConfigSynchronizer")
            .is_some()
        {
            // PlayerList.RefreshTitle.
            set_sync_var(
                schema,
                template,
                &mut object,
                "ServerConfigSynchronizer",
                "ServerName",
                json!(config.player_list_title),
            )?;
        }
        ids.push(world.spawn(server, object, None, now));
    }
    Ok(ids)
}
