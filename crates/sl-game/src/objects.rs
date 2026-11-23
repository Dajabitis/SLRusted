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
    /// `ServerConfigSynchronizer.MainBoolsSync`: bit 0 friendly fire, bit 1 achievements
    /// disabled (always false here: achievements are not ported).
    pub friendly_fire: bool,
    /// `ServerConfigSynchronizer.CategoryLimits`, by `ItemCategory` value (the configured
    /// limit or the standard one; categories without a standard limit get `sbyte.MaxValue`).
    pub category_limits: Vec<i8>,
    /// `ServerConfigSynchronizer.AmmoLimitsSync`: (ammo `ItemType`, limit) pairs.
    pub ammo_limits: Vec<(i32, u16)>,
}

impl Default for SceneConfig {
    fn default() -> Self {
        Self {
            player_list_title: "<color=red>SL: Rusted</color>".into(),
            friendly_fire: false,
            category_limits: Vec::new(),
            ammo_limits: Vec::new(),
        }
    }
}

/// `ServerConfigSynchronizer.RefreshMainBools`/`RefreshCategoryLimits`/`RefreshAmmoLimits`
/// on the spawned scene object: the SyncVar and the two SyncLists clients read their limits
/// from. `net_id` is the object with the component; returns false without it.
pub fn refresh_config_synchronizer(
    template: &ObjectTemplate,
    net_id: u32,
    config: &SceneConfig,
    world: &mut World,
) -> Result<bool, ObjectError> {
    let Some(component) = template.behaviour_index("ServerConfigSynchronizer") else {
        return Ok(false);
    };
    let Some(object) = world.get_mut(net_id) else {
        return Ok(false);
    };
    // MainBoolsSync: Misc.BoolsToByte(FriendlyFire, AchievementsDisabled).
    let mut w = NetworkWriter::new();
    w.write_u8(u8::from(config.friendly_fire));
    let behaviour = &template.behaviours[component];
    if let Some(i) = behaviour.sync_var_index("MainBoolsSync") {
        object.components[component]
            .state_mut()
            .sync_vars
            .set(i, w.into_bytes());
    }
    if let Some(i) = behaviour.sync_var_index("ServerName") {
        let mut w = NetworkWriter::new();
        w.write_string(Some(&config.player_list_title));
        object.components[component]
            .state_mut()
            .sync_vars
            .set(i, w.into_bytes());
    }
    let state = object.components[component].state_mut();
    // The SyncLists in declaration order: CategoryLimits, AmmoLimitsSync,
    // RemoteAdminPredefinedBanTemplates (the last stays empty: not ported).
    if !state.lists.is_empty() && !config.category_limits.is_empty() {
        let items: Vec<Vec<u8>> = config
            .category_limits
            .iter()
            .map(|&limit| vec![limit as u8])
            .collect();
        state.lists[0].reset(items);
    }
    if state.lists.len() > 1 && !config.ammo_limits.is_empty() {
        // AmmoLimitSerializer.WriteAmmoLimit: byte AmmoType, ushort Limit.
        let items: Vec<Vec<u8>> = config
            .ammo_limits
            .iter()
            .map(|&(item_type, limit)| {
                let mut w = NetworkWriter::new();
                w.write_u8(item_type as u8).write_u16(limit);
                w.into_bytes()
            })
            .collect();
        state.lists[1].reset(items);
    }
    Ok(true)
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
            // RefreshMainBools / RefreshCategoryLimits / RefreshAmmoLimits run on the host's
            // first Update; the values are in place before anyone connects.
            let net_id = world.spawn(server, object, None, now);
            refresh_config_synchronizer(template, net_id, config, world)?;
            ids.push(net_id);
            continue;
        }
        ids.push(world.spawn(server, object, None, now));
    }
    Ok(ids)
}
