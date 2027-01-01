//! `Scp079Generator`: server-side interaction state and activation timing.

use std::collections::HashMap;

use mirror_proto::{NetworkWriter, RemoteCall, function_hash};
use sl_net::server::RELIABLE;
use sl_net::{ConnectionId, MirrorServer, world::World};
use sl_proto::ObjectTemplate;
use sl_proto::templates::BehaviourTemplate;

use crate::objectives::HubFootprint;
use crate::{
    doors::{Interactor, PermissionFeedback},
    geometry,
};

pub(crate) const SCRIPT: &str = "MapGeneration.Distributors.Scp079Generator";
pub(crate) const FLAGS: &str = "_flags";
pub(crate) const SYNC_TIME: &str = "_syncTime";
pub(crate) const TOTAL_ACTIVATION: &str = "_totalActivationTime";
pub(crate) const TOTAL_DEACTIVATION: &str = "_totalDeactivationTime";

pub(crate) const UNLOCKED: u8 = 2;
pub(crate) const OPEN: u8 = 4;
pub(crate) const ACTIVATING: u8 = 8;
pub(crate) const ENGAGED: u8 = 16;
const RPC_DENIED: &str = "System.Void MapGeneration.Distributors.GeneratorBase::RpcDenied(Interactables.Interobjects.DoorUtils.DoorPermissionFlags)";

pub mod collider {
    pub const DOOR: u8 = 0;
    pub const SWITCH: u8 = 1;
    pub const CANCEL_BUTTON: u8 = 2;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interaction {
    Changed(u32),
    Denied(u32),
    Ignored,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Activated {
    pub net_id: u32,
    pub actor: Option<(ConnectionId, HubFootprint)>,
}

#[derive(Clone)]
struct Collider {
    id: u8,
    point: [f32; 3],
}

struct Generator {
    component: usize,
    flags_index: usize,
    sync_time_index: usize,
    flags: u8,
    sync_time: i16,
    total_activation: f32,
    total_deactivation: f32,
    required_permission: u16,
    denied_cooldown: f32,
    door_cooldown: f32,
    unlock_cooldown: f32,
    lever_delay: f32,
    target_cooldown: f32,
    next_interaction: f64,
    next_denied: f64,
    colliders: Vec<Collider>,
    progress: f32,
    last_update: f64,
    activation_started: Option<f64>,
    activator: Option<(ConnectionId, HubFootprint)>,
}

impl Generator {
    /// Engagement ends the pending activation, but does not reset the replicated lever.
    fn activation_pending(&self) -> bool {
        self.flags & (ACTIVATING | ENGAGED) == ACTIVATING
    }
}

/// What plugins read of a generator.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PluginState {
    pub is_unlocked: bool,
    pub is_open: bool,
    pub is_activating: bool,
    pub is_engaged: bool,
    pub permissions: u16,
    pub activation_time: f32,
    pub deactivation_time: f32,
    pub remaining: f32,
}

#[derive(Default)]
pub struct Generators {
    entries: HashMap<u32, Generator>,
    /// Number of generators that ran the activation/retraction update. Diagnostic for the idle
    /// regression test; advancing `last_update` on early-out is not counted as work.
    update_steps: u64,
}

fn setting_f32(b: &BehaviourTemplate, key: &str) -> Option<f32> {
    let v = b.settings.get(key)?.as_f64()? as f32;
    (v.is_finite() && v >= 0.0).then_some(v)
}

fn setting_u16(b: &BehaviourTemplate, key: &str) -> Option<u16> {
    u16::try_from(b.settings.get(key)?.as_u64()?).ok()
}

fn rotate(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    geometry::rotate(q, v)
}

fn place_colliders(
    template: &ObjectTemplate,
    position: [f32; 3],
    rotation: [f32; 4],
) -> Vec<Collider> {
    template
        .colliders
        .iter()
        .filter(|c| {
            c.target
                .as_ref()
                .is_some_and(|target| target.script == SCRIPT)
        })
        .map(|c| Collider {
            id: c.collider_id,
            point: geometry::add(position, rotate(rotation, c.point)),
        })
        .collect()
}

impl Generators {
    /// Moves a generator that was spawned again, which keeps its state and progress.
    pub fn move_to(
        &mut self,
        old_id: u32,
        net_id: u32,
        template: &ObjectTemplate,
        position: [f32; 3],
        rotation: [f32; 4],
    ) {
        if let Some(mut g) = self.entries.remove(&old_id) {
            g.colliders = place_colliders(template, position, rotation);
            self.entries.insert(net_id, g);
        }
    }

    /// `Scp079Generator.OnDestroy`.
    pub fn remove(&mut self, net_id: u32) -> bool {
        self.entries.remove(&net_id).is_some()
    }

    /// Whether any generator is registered.
    pub fn has_any(&self) -> bool {
        !self.entries.is_empty()
    }

    /// One-lookup (open, unlocked, activating) snapshot for transition diffs.
    pub fn state_flags(&self, net_id: u32) -> (bool, bool, bool) {
        self.entries
            .get(&net_id)
            .map_or((false, false, false), |g| {
                (
                    g.flags & OPEN != 0,
                    g.flags & UNLOCKED != 0,
                    g.activation_pending(),
                )
            })
    }

    /// Whether the generator's door is currently open.
    pub fn is_open(&self, net_id: u32) -> bool {
        self.entries
            .get(&net_id)
            .is_some_and(|g| g.flags & OPEN != 0)
    }

    /// Whether the generator's door is currently unlocked.
    pub fn is_unlocked(&self, net_id: u32) -> bool {
        self.entries
            .get(&net_id)
            .is_some_and(|g| g.flags & UNLOCKED != 0)
    }

    /// Whether the generator is currently in the activating (not yet engaged) state.
    pub fn is_activating(&self, net_id: u32) -> bool {
        self.entries
            .get(&net_id)
            .is_some_and(Generator::activation_pending)
    }

    pub fn handles(&self, net_id: u32) -> bool {
        self.entries.contains_key(&net_id)
    }

    /// Registers generator state from the extracted prefab and world pose.
    pub fn add(
        &mut self,
        net_id: u32,
        template: &ObjectTemplate,
        position: [f32; 3],
        rotation: [f32; 4],
        now: f64,
    ) -> bool {
        let Some((component, behavior)) = template
            .behaviours
            .iter()
            .enumerate()
            .find(|(_, b)| b.script == SCRIPT)
        else {
            return false;
        };
        let (
            Some(flags_index),
            Some(sync_time_index),
            Some(_activation_index),
            Some(_deactivation_index),
        ) = (
            behavior.sync_var_index(FLAGS),
            behavior.sync_var_index(SYNC_TIME),
            behavior.sync_var_index(TOTAL_ACTIVATION),
            behavior.sync_var_index(TOTAL_DEACTIVATION),
        )
        else {
            return false;
        };
        let (
            Some(required_permission),
            Some(denied_cooldown),
            Some(door_cooldown),
            Some(unlock_cooldown),
            Some(lever_delay),
        ) = (
            setting_u16(behavior, "_requiredPermission"),
            setting_f32(behavior, "_deniedCooldownTime"),
            setting_f32(behavior, "_doorToggleCooldownTime"),
            setting_f32(behavior, "_unlockCooldownTime"),
            setting_f32(behavior, "_leverDelay"),
        )
        else {
            return false;
        };
        let read_u8 = |name: &str| {
            mirror_proto::NetworkReader::new(
                behavior.state.sync_vars.get(behavior.sync_var_index(name)?),
            )
            .read_u8()
            .ok()
        };
        let read_i16 = |name: &str| {
            mirror_proto::NetworkReader::new(
                behavior.state.sync_vars.get(behavior.sync_var_index(name)?),
            )
            .read_i16()
            .ok()
        };
        let read_f32 = |name: &str| {
            mirror_proto::NetworkReader::new(
                behavior.state.sync_vars.get(behavior.sync_var_index(name)?),
            )
            .read_f32()
            .ok()
        };
        let (Some(flags), Some(sync_time), Some(total_activation), Some(total_deactivation)) = (
            read_u8(FLAGS),
            read_i16(SYNC_TIME),
            read_f32(TOTAL_ACTIVATION),
            read_f32(TOTAL_DEACTIVATION),
        ) else {
            return false;
        };
        if !total_activation.is_finite()
            || total_activation <= 0.0
            || !total_deactivation.is_finite()
            || total_deactivation <= 0.0
            || !position.iter().all(|v| v.is_finite())
        {
            return false;
        }
        let colliders = place_colliders(template, position, rotation);
        self.entries.insert(
            net_id,
            Generator {
                component,
                flags_index,
                sync_time_index,
                flags,
                sync_time,
                total_activation,
                total_deactivation,
                required_permission,
                denied_cooldown,
                door_cooldown,
                unlock_cooldown,
                lever_delay,
                target_cooldown: 0.0,
                next_interaction: now,
                next_denied: now,
                colliders,
                progress: if flags & ACTIVATING != 0 {
                    (total_activation - sync_time as f32).max(0.0)
                } else {
                    0.0
                },
                last_update: now,
                activation_started: (flags & ACTIVATING != 0).then_some(now),
                activator: None,
            },
        );
        true
    }

    /// What unlocking a generator would come to, when the player can reach it.
    pub fn access(
        &self,
        net_id: u32,
        collider_id: u8,
        player: Interactor,
        now: f64,
    ) -> Option<crate::doors::AccessCheck> {
        let g = self.entries.get(&net_id)?;
        let collider = g.colliders.iter().find(|c| c.id == collider_id)?;
        if collider_id != collider::DOOR
            || g.flags & UNLOCKED != 0
            || now < g.next_interaction
            || geometry::sqr_distance(player.position, collider.point)
                > crate::doors::MAX_DISTANCE * crate::doors::MAX_DISTANCE
        {
            return None;
        }
        Some(crate::doors::AccessCheck {
            required: g.required_permission,
            can_open: player.bypass
                || crate::doors::check_permissions(
                    g.required_permission,
                    false,
                    player.permissions,
                ),
            ..Default::default()
        })
    }

    /// Whether a door that opens or a switch that starts, when the player can use it. Unlocking is
    /// not among them, see [`Self::access`].
    pub(crate) fn next_state(
        &self,
        net_id: u32,
        collider_id: u8,
        player: Interactor,
        role_is_scp: bool,
        now: f64,
    ) -> Option<bool> {
        let g = self.entries.get(&net_id)?;
        let collider = g.colliders.iter().find(|c| c.id == collider_id)?;
        let is_near = geometry::sqr_distance(player.position, collider.point)
            <= crate::doors::MAX_DISTANCE * crate::doors::MAX_DISTANCE;
        if !player.alive || !is_near || now < g.next_interaction || g.flags & UNLOCKED == 0 {
            return None;
        }
        let (is_open, is_active) = (g.flags & OPEN != 0, g.flags & ACTIVATING != 0);
        match collider_id {
            collider::DOOR => Some(!is_open),
            _ if !is_open || g.flags & ENGAGED != 0 => None,
            collider::SWITCH if !role_is_scp || is_active => Some(!is_active),
            collider::CANCEL_BUTTON if is_active => Some(false),
            _ => None,
        }
    }

    /// `Scp079Generator.ServerInteract` collider ids.
    #[allow(clippy::too_many_arguments)]
    pub fn interact_with_feedback(
        &mut self,
        net_id: u32,
        collider_id: u8,
        player: Interactor,
        role_is_scp: bool,
        conn: ConnectionId,
        actor: HubFootprint,
        now: f64,
        world: &mut World,
        server: &mut MirrorServer,
    ) -> (Interaction, Option<PermissionFeedback>) {
        let required = self.entries.get(&net_id).and_then(|generator| {
            (collider_id == collider::DOOR
                && generator.flags & UNLOCKED == 0
                && !player.bypass
                && generator.required_permission != 0)
                .then_some(generator.required_permission)
        });
        let result = self.interact(
            net_id,
            collider_id,
            player,
            role_is_scp,
            conn,
            actor,
            now,
            world,
            server,
        );
        let feedback = required.and_then(|required| {
            let success = match result {
                Interaction::Changed(_) => true,
                Interaction::Denied(_) => false,
                Interaction::Ignored => return None,
            };
            Some(PermissionFeedback {
                required,
                success,
                requester: None,
            })
        });
        (result, feedback)
    }

    /// The interaction without the optional permission-provider feedback.
    #[allow(clippy::too_many_arguments)]
    pub fn interact(
        &mut self,
        net_id: u32,
        collider_id: u8,
        player: Interactor,
        role_is_scp: bool,
        conn: ConnectionId,
        actor: HubFootprint,
        now: f64,
        world: &mut World,
        server: &mut MirrorServer,
    ) -> Interaction {
        let Some(g) = self.entries.get_mut(&net_id) else {
            return Interaction::Ignored;
        };
        let Some(collider) = g.colliders.iter().find(|c| c.id == collider_id) else {
            return Interaction::Ignored;
        };
        if !player.alive
            || !player.position.iter().all(|v| v.is_finite())
            || geometry::sqr_distance(player.position, collider.point)
                > crate::doors::MAX_DISTANCE * crate::doors::MAX_DISTANCE
            || now < g.next_interaction
            || (collider_id != collider::DOOR && g.flags & OPEN == 0)
        {
            return Interaction::Ignored;
        }
        match collider_id {
            collider::DOOR if g.flags & UNLOCKED != 0 => {
                g.flags ^= OPEN;
                g.target_cooldown = g.door_cooldown;
                g.next_interaction = now + g.target_cooldown as f64;
            }
            collider::DOOR
                if !player.bypass
                    && !crate::doors::check_permissions(
                        g.required_permission,
                        false,
                        player.permissions,
                    ) =>
            {
                if now < g.next_denied {
                    return Interaction::Ignored;
                }
                g.next_denied = now + g.denied_cooldown as f64;
                let mut writer = NetworkWriter::new();
                writer.write_u16(player.permissions);
                world.send_rpc(
                    server,
                    RemoteCall {
                        net_id,
                        component_index: g.component as u8,
                        function_hash: function_hash(RPC_DENIED),
                        payload: writer.into_bytes(),
                    },
                    true,
                    RELIABLE,
                    now,
                );
                return Interaction::Denied(net_id);
            }
            collider::DOOR => {
                g.flags |= UNLOCKED;
                g.target_cooldown = g.unlock_cooldown;
                g.next_interaction = now + g.target_cooldown as f64;
            }
            collider::SWITCH
                if (role_is_scp && g.flags & ACTIVATING == 0) || g.flags & ENGAGED != 0 =>
            {
                return Interaction::Ignored;
            }
            collider::SWITCH => {
                if g.flags & ACTIVATING == 0 {
                    g.flags |= ACTIVATING;
                    // GeneratorBase.Activating starts the stopwatch at interaction time.
                    g.activation_started = Some(now);
                    g.activator = Some((conn, actor));
                } else {
                    g.flags &= !ACTIVATING;
                    g.activation_started = None;
                    g.activator = None;
                }
                g.target_cooldown = g.door_cooldown;
                g.next_interaction = now + g.target_cooldown as f64;
            }
            collider::CANCEL_BUTTON if g.flags & ACTIVATING != 0 && g.flags & ENGAGED == 0 => {
                g.flags &= !ACTIVATING;
                g.activation_started = None;
                g.activator = None;
                g.target_cooldown = g.unlock_cooldown;
                g.next_interaction = now + g.target_cooldown as f64;
            }
            collider::CANCEL_BUTTON => return Interaction::Ignored,
            _ => return Interaction::Ignored,
        }
        Self::sync(g, world, net_id);
        Interaction::Changed(net_id)
    }

    /// Advance the native activation/deactivation timer and return newly engaged generators.
    pub fn update(&mut self, world: &mut World, now: f64) -> Vec<Activated> {
        self.update_inner(world, now, None)
    }

    /// Native lever delay is wall-clock; activation progress follows Unity `Time.deltaTime`.
    pub fn update_with_simulation(
        &mut self,
        world: &mut World,
        now: f64,
        simulation_dt: f32,
    ) -> Vec<Activated> {
        self.update_inner(world, now, Some(simulation_dt.max(0.0)))
    }

    fn update_inner(
        &mut self,
        world: &mut World,
        now: f64,
        simulation_dt: Option<f32>,
    ) -> Vec<Activated> {
        #[cfg(feature = "profiling")]
        let _span = sl_profiling::begin(sl_profiling::scopes::GENERATORS);
        let mut events = Vec::new();
        for (&net_id, g) in &mut self.entries {
            // Any external write to `_flags`/`_syncTime` (generated setter, generic
            // `set_sync_var`, or a direct `sync_vars` replacement) must invalidate the idle
            // early-out. Adopt the published values, then run the full update below, which writes
            // the locally reconciled values back.
            let published = Self::published_state(g, world, net_id);
            let external_change = published
                .is_some_and(|(flags, sync_time)| flags != g.flags || sync_time != g.sync_time);
            if let Some((flags, sync_time)) = published
                && external_change
            {
                let was_engaged = g.flags & ENGAGED != 0;
                g.flags = flags;
                g.sync_time = sync_time;
                if !was_engaged && g.flags & ENGAGED != 0 {
                    // An external SyncVar write engaged the generator directly; report it
                    // like a timed completion (actor is whoever was recorded, if anyone).
                    g.activation_started = None;
                    let actor = g.activator.take();
                    events.push(Activated { net_id, actor });
                }
            }
            if !external_change
                && g.flags & ACTIVATING == 0
                && g.activation_started.is_none()
                && g.progress <= 0.0
                && g.sync_time == g.total_activation as i16
            {
                g.last_update = now;
                continue;
            }
            self.update_steps += 1;
            let previous_update = g.last_update;
            let dt = simulation_dt.unwrap_or((now - previous_update).max(0.0) as f32);
            g.last_update = now;
            let previous_flags = g.flags;
            let previous_sync_time = g.sync_time;
            let was_full = g.progress >= g.total_activation;
            if !was_full {
                // ServerUpdate publishes SyncTime from the pre-frame progress.
                g.sync_time = (g.total_activation - g.progress).floor() as i16;
            }
            let activation_ready = g.flags & ACTIVATING != 0
                && g.activation_started
                    .is_some_and(|start| now - start > g.lever_delay as f64);
            if activation_ready {
                if was_full && g.flags & ENGAGED == 0 {
                    // GeneratorBase.Engaged changes only its own SyncVar bit.
                    g.flags |= ENGAGED;
                    let actor = g.activator.take();
                    g.activation_started = None;
                    events.push(Activated { net_id, actor });
                } else if !was_full {
                    // GeneratorBase.ServerUpdate samples ActivationReady first, then
                    // applies the whole Unity frame's Time.deltaTime. Only the helper
                    // without an explicit simulation step estimates time from wall time.
                    let active_dt = simulation_dt.unwrap_or_else(|| {
                        let ready_at = g
                            .activation_started
                            .map_or(now, |start| start + g.lever_delay as f64);
                        (now - previous_update.max(ready_at)).max(0.0) as f32
                    });
                    g.progress = (g.progress + active_dt).min(g.total_activation);
                }
            } else if !was_full && g.progress > 0.0 {
                g.progress = (g.progress - g.total_activation / g.total_deactivation * dt).max(0.0);
            }
            if g.flags != previous_flags || g.sync_time != previous_sync_time {
                Self::sync(g, world, net_id);
            }
        }
        events
    }

    /// Diagnostic counter: how many generators ran the full update. The idle early-out still
    /// advances `last_update`, but is not counted as work.
    pub fn update_steps(&self) -> u64 {
        self.update_steps
    }

    /// `Scp079Generator.Engaged` of every generator, and the total count
    /// (`Scp079Recontainer.AllGenerators`).
    pub fn engaged_count(&self) -> (usize, usize) {
        let engaged = self
            .entries
            .values()
            .filter(|g| g.flags & ENGAGED != 0)
            .count();
        (engaged, self.entries.len())
    }

    /// `Scp079Recontainer.OnServerRoleChanged`: force every generator's `Engaged` flag.
    /// Returns the ids that newly transitioned to engaged (already-engaged generators are
    /// not reported again), for the session's GeneratorEngaged notifications.
    pub fn engage_all(&mut self, world: &mut World) -> Vec<u32> {
        let ids: Vec<u32> = self.entries.keys().copied().collect();
        let mut newly_engaged = Vec::new();
        for id in ids {
            if let Some(g) = self.entries.get_mut(&id) {
                if g.flags & ENGAGED == 0 {
                    newly_engaged.push(id);
                }
                // Forced engagement leaves the lever and its stopwatch alone, even
                // mid-countdown. The ENGAGED guard prevents another completion event.
                g.flags |= ENGAGED;
                g.activator = None;
                Self::sync(g, world, id);
            }
        }
        newly_engaged
    }

    /// What plugins read of every generator, by net id.
    pub(crate) fn plugin_states(&self) -> impl Iterator<Item = (u32, PluginState)> + '_ {
        self.entries.iter().map(|(&net_id, g)| {
            let state = PluginState {
                is_unlocked: g.flags & UNLOCKED != 0,
                is_open: g.flags & OPEN != 0,
                is_activating: g.flags & ACTIVATING != 0,
                is_engaged: g.flags & ENGAGED != 0,
                permissions: g.required_permission,
                activation_time: g.total_activation,
                deactivation_time: g.total_deactivation,
                remaining: g.total_activation - g.progress,
            };
            (net_id, state)
        })
    }

    /// Changes one property for a plugin. False for an unknown generator or property.
    pub(crate) fn plugin_change(
        &mut self,
        net_id: u32,
        field: &str,
        value: f32,
        world: &mut World,
        now: f64,
    ) -> bool {
        let Some(g) = self.entries.get_mut(&net_id) else {
            return false;
        };
        let is_on = value != 0.0;
        let flag = match field {
            "unlocked" => UNLOCKED,
            "open" => OPEN,
            "activating" => {
                g.activation_started = is_on.then_some(now);
                ACTIVATING
            }
            "engaged" => {
                // Written for the clients only: the next update takes it over and tells of it,
                // as with a generator that ran to its end.
                let flags = if is_on {
                    g.flags | ENGAGED
                } else {
                    g.flags & !ENGAGED
                };
                let Some(object) = world.get_mut(net_id) else {
                    return false;
                };
                let vars = &mut object.components[g.component].state_mut().sync_vars;
                vars.set(g.flags_index, vec![flags]);
                return true;
            }
            "remaining" => {
                g.progress = (g.total_activation - value).clamp(0.0, g.total_activation);
                g.sync_time = (g.total_activation - g.progress).floor() as i16;
                Self::sync(g, world, net_id);
                return true;
            }
            "permissions" => {
                g.required_permission = value.clamp(0.0, f32::from(u16::MAX)) as u16;
                return true;
            }
            "activation_time" if value > 0.0 => {
                g.total_activation = value;
                g.progress = g.progress.min(value);
                return true;
            }
            "deactivation_time" if value > 0.0 => {
                g.total_deactivation = value;
                return true;
            }
            _ => return false,
        };
        if is_on {
            g.flags |= flag;
        } else {
            g.flags &= !flag;
        }
        Self::sync(g, world, net_id);
        true
    }

    /// Forget recorded activators for a departed connection, so a later engagement
    /// completion cannot attribute the activation to a reused connection id.
    pub fn clear_activator(&mut self, conn: ConnectionId) {
        for g in self.entries.values_mut() {
            if g.activator.as_ref().is_some_and(|(c, _)| *c == conn) {
                g.activator = None;
            }
        }
    }

    fn sync(g: &Generator, world: &mut World, net_id: u32) {
        if let Some(object) = world.get_mut(net_id) {
            let vars = &mut object.components[g.component].state_mut().sync_vars;
            vars.set(g.flags_index, vec![g.flags]);
            vars.set(g.sync_time_index, g.sync_time.to_le_bytes().to_vec());
        }
    }

    /// Decode the two SyncVars the idle cache watches. A missing object means there is no
    /// observable SyncVar to invalidate from, so the local values stand.
    fn published_state(g: &Generator, world: &World, net_id: u32) -> Option<(u8, i16)> {
        let object = world.get(net_id)?;
        let vars = &object.components.get(g.component)?.state().sync_vars;
        if g.flags_index >= vars.len() || g.sync_time_index >= vars.len() {
            return None;
        }
        let flags = *vars.get(g.flags_index).first()?;
        let bytes = vars.get(g.sync_time_index);
        let sync_time = i16::from_le_bytes([*bytes.first()?, *bytes.get(1)?]);
        Some((flags, sync_time))
    }
}

#[cfg(test)]
mod tests {
    use mirror_proto::component::{ComponentState, SyncVars};
    use sl_net::{MirrorServer, ServerConfig, world::NetObject};

    use super::*;

    fn generator(flags: u8, progress: f32) -> Generator {
        Generator {
            component: 0,
            flags_index: 0,
            sync_time_index: 1,
            flags,
            sync_time: 100,
            total_activation: 100.0,
            total_deactivation: 100.0,
            required_permission: 0,
            denied_cooldown: 0.0,
            door_cooldown: 0.0,
            unlock_cooldown: 0.0,
            lever_delay: 0.0,
            target_cooldown: 0.0,
            next_interaction: 0.0,
            next_denied: 0.0,
            colliders: Vec::new(),
            progress,
            last_update: 0.0,
            activation_started: (flags & ACTIVATING != 0).then_some(0.0),
            activator: None,
        }
    }

    fn world_generator(flags: u8, sync_time: i16) -> (World, u32) {
        let mut server = MirrorServer::new(ServerConfig::default());
        let mut world = World::new();
        let state = ComponentState::new(
            SyncVars::new(
                vec![3],
                vec![vec![flags], sync_time.to_le_bytes().to_vec(), vec![0]],
            ),
            0,
        );
        let id = world.spawn(
            &mut server,
            NetObject::new(0, 0, vec![Box::new(state)]),
            None,
            0.0,
        );
        (world, id)
    }

    #[test]
    fn generator_progress_and_retraction_follow_scaled_delta() {
        let mut generators = Generators::default();
        let mut activating = generator(ACTIVATING, 0.0);
        activating.activation_started = Some(0.5);
        generators.entries.insert(7, activating);
        let mut world = World::default();
        generators.update_with_simulation(&mut world, 1.0, 0.01);
        assert!((generators.entries[&7].progress - 0.01).abs() < f32::EPSILON);

        generators.entries.insert(7, generator(0, 50.0));
        generators.update_with_simulation(&mut world, 2.0, 0.01);
        assert!((generators.entries[&7].progress - 49.99).abs() < 1e-4);
    }

    #[test]
    fn a_plugin_opens_and_engages_a_generator() {
        let (mut world, id) = world_generator(0, 100);
        let mut generators = Generators::default();
        generators.entries.insert(id, generator(0, 0.0));
        let mut change = |generators: &mut Generators, field: &str, value: f32| {
            generators.plugin_change(id, field, value, &mut world, 1.0)
        };
        assert!(change(&mut generators, "open", 1.0) && change(&mut generators, "remaining", 40.0));
        assert!(!change(&mut generators, "nonsense", 1.0));
        let (_, state) = generators.plugin_states().next().unwrap();
        assert!(state.is_open && !state.is_engaged && state.remaining == 40.0);

        // The next update takes it over and tells of it once.
        assert!(change(&mut generators, "engaged", 1.0));
        assert_eq!(generators.update(&mut world, 2.0).len(), 1);
        assert_eq!(generators.update(&mut world, 3.0).len(), 0);
        assert!(generators.plugin_states().next().unwrap().1.is_engaged);
        assert!(!generators.plugin_change(id + 1, "open", 1.0, &mut world, 1.0));
    }

    /// An idle generator skips activation/retraction math while keeping its wall-clock
    /// timestamp current for callers that derive their frame duration from wall time.
    #[test]
    fn idle_generator_keeps_its_timestamp_before_reactivation() {
        let (mut world, id) = world_generator(0, 100);
        let mut generators = Generators::default();
        let mut idle = generator(0, 0.0);
        idle.last_update = 1.0;
        generators.entries.insert(id, idle);

        generators.update_with_simulation(&mut world, 100.0, 0.25);
        let after_register = generators.update_steps();
        for tick in 1..=600 {
            generators.update_with_simulation(&mut world, 100.0 + tick as f64 / 60.0, 0.25);
        }
        assert_eq!(
            generators.update_steps(),
            after_register,
            "an idle generator must not be stepped on later ticks"
        );
        assert_eq!(generators.entries[&id].last_update, 110.0);
        assert_eq!(generators.entries[&id].progress, 0.0);

        {
            let g = generators.entries.get_mut(&id).unwrap();
            g.flags |= ACTIVATING;
            g.activation_started = Some(110.0);
            Generators::sync(g, &mut world, id);
        }
        generators.update_with_simulation(&mut world, 111.0, 0.25);
        assert!(
            (generators.entries[&id].progress - 0.25).abs() < 1e-6,
            "the skipped idle interval must not stretch the next activation"
        );
    }

    /// The switch toggles ACTIVATING on/off; `is_activating` is what the session uses to
    /// tell a start (GeneratorStarted) from a switch-off.
    #[test]
    fn switch_toggles_activating_state() {
        let mut generators = Generators::default();
        let mut g = generator(OPEN, 0.0);
        g.colliders = vec![Collider {
            id: collider::SWITCH,
            point: [0.0, 0.0, 0.0],
        }];
        generators.entries.insert(7, g);
        assert!(!generators.is_activating(7));
        assert!(!generators.is_activating(999));

        let mut world = World::default();
        let mut server = MirrorServer::new(ServerConfig::default());
        let player = Interactor {
            position: [0.0, 0.0, 0.0],
            alive: true,
            permissions: 0,
            bypass: false,
        };
        let actor = HubFootprint::new("p", 1);
        let first = generators.interact(
            7,
            collider::SWITCH,
            player,
            false,
            1,
            actor.clone(),
            1.0,
            &mut world,
            &mut server,
        );
        assert_eq!(first, Interaction::Changed(7));
        assert!(generators.is_activating(7));

        let second = generators.interact(
            7,
            collider::SWITCH,
            player,
            false,
            1,
            actor,
            2.0,
            &mut world,
            &mut server,
        );
        assert_eq!(second, Interaction::Changed(7));
        assert!(!generators.is_activating(7));
    }

    #[test]
    fn generator_switch_uses_one_lever_delay_and_first_ready_frame_delta() {
        let (mut world, id) = world_generator(OPEN, 100);
        let mut server = MirrorServer::new(ServerConfig::default());
        let mut generators = Generators::default();
        let mut g = generator(OPEN, 0.0);
        g.lever_delay = 0.5;
        g.colliders = vec![Collider {
            id: collider::SWITCH,
            point: [0.0; 3],
        }];
        generators.entries.insert(id, g);
        assert_eq!(
            generators.interact(
                id,
                collider::SWITCH,
                Interactor {
                    position: [0.0; 3],
                    alive: true,
                    permissions: 0,
                    bypass: false,
                },
                false,
                1,
                HubFootprint::new("p", 1),
                1.0,
                &mut world,
                &mut server,
            ),
            Interaction::Changed(id)
        );

        generators.update_with_simulation(&mut world, 1.49, 0.125);
        generators.update_with_simulation(&mut world, 1.5, 0.125);
        assert_eq!(generators.entries[&id].progress, 0.0);

        generators.update_with_simulation(&mut world, 1.51, 0.125);
        let g = &generators.entries[&id];
        assert_eq!(g.progress, 0.125, "one delay, then a full scaled frame");
        assert_eq!(g.sync_time, 100, "publish pre-frame progress");

        generators.update_with_simulation(&mut world, 1.52, 0.125);
        assert_eq!(generators.entries[&id].sync_time, 99);
    }

    /// A completed activation yields exactly one Activated carrying the recorded activator
    /// (or none for externally driven flags) — the payload GeneratorEngaged is built from.
    #[test]
    fn completed_activation_reports_recorded_actor() {
        let mut generators = Generators::default();
        let mut g = generator(OPEN | ACTIVATING, 100.0);
        g.activation_started = Some(0.0);
        g.activator = Some((3, HubFootprint::new("p", 1)));
        generators.entries.insert(7, g);
        let mut world = World::default();
        let events = generators.update_with_simulation(&mut world, 1.0, 0.01);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].net_id, 7);
        assert_eq!(events[0].actor.as_ref().map(|(conn, _)| *conn), Some(3));
        assert!(generators.entries[&7].flags & ENGAGED != 0);
        // No second Activated on the next tick.
        let events = generators.update_with_simulation(&mut world, 2.0, 0.01);
        assert!(events.is_empty());

        let mut generators = Generators::default();
        let mut g = generator(OPEN | ACTIVATING, 100.0);
        g.activation_started = Some(0.0);
        g.activator = None;
        generators.entries.insert(9, g);
        let events = generators.update_with_simulation(&mut world, 1.0, 0.01);
        assert_eq!(events.len(), 1);
        assert!(events[0].actor.is_none());
    }

    #[test]
    fn generator_engagement_keeps_the_replicated_lever_after_timed_completion() {
        let flags = OPEN | UNLOCKED | ACTIVATING;
        let (mut world, id) = world_generator(flags, 1);
        let mut generators = Generators::default();
        let mut g = generator(flags, 99.75);
        g.sync_time = 1;
        g.activator = Some((3, HubFootprint::new("p", 1)));
        generators.entries.insert(id, g);

        // The frame reaching full progress is not the engagement frame.
        assert!(
            generators
                .update_with_simulation(&mut world, 1.0, 0.25)
                .is_empty()
        );
        assert!(generators.is_activating(id));
        let events = generators.update_with_simulation(&mut world, 1.25, 0.25);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].actor.as_ref().map(|(conn, _)| *conn), Some(3));
        assert_eq!(generators.state_flags(id), (true, true, false));
        assert!(!generators.is_activating(id));
        let vars = &world.get(id).unwrap().components[0].state().sync_vars;
        assert_eq!(vars.get(0), &[flags | ENGAGED]);
        assert!(
            generators
                .update_with_simulation(&mut world, 1.5, 0.25)
                .is_empty()
        );
        assert!(generators.engage_all(&mut world).is_empty());
    }

    #[test]
    fn generator_engagement_preserves_switch_and_clock_when_forced() {
        let mut server = MirrorServer::new(ServerConfig::default());
        for flags in [OPEN, OPEN | ACTIVATING] {
            let (mut world, id) = world_generator(flags, 100);
            let mut generators = Generators::default();
            let mut g = generator(flags, 0.0);
            g.lever_delay = 0.5;
            g.colliders = vec![Collider {
                id: collider::SWITCH,
                point: [0.0; 3],
            }];
            generators.entries.insert(id, g);

            assert_eq!(generators.engage_all(&mut world), vec![id]);
            assert!(generators.engage_all(&mut world).is_empty());
            assert!(!generators.is_activating(id));
            for role_is_scp in [false, true] {
                assert_eq!(
                    generators.interact(
                        id,
                        collider::SWITCH,
                        Interactor {
                            position: [0.0; 3],
                            alive: true,
                            permissions: 0,
                            bypass: false,
                        },
                        role_is_scp,
                        1,
                        HubFootprint::new("p", 1),
                        0.25,
                        &mut world,
                        &mut server,
                    ),
                    Interaction::Ignored
                );
            }
            assert!(
                generators
                    .update_with_simulation(&mut world, 0.5, 0.25)
                    .is_empty()
            );
            assert_eq!(generators.entries[&id].progress, 0.0);
            assert!(
                generators
                    .update_with_simulation(&mut world, 0.75, 0.25)
                    .is_empty()
            );
            let expected = if flags & ACTIVATING != 0 { 0.25 } else { 0.0 };
            assert_eq!(generators.entries[&id].progress, expected);
            let vars = &world.get(id).unwrap().components[0].state().sync_vars;
            assert_eq!(vars.get(0), &[flags | ENGAGED]);
        }
    }

    /// engage_all reports only newly engaged generators, exactly once.
    #[test]
    fn engage_all_reports_only_newly_engaged() {
        let mut generators = Generators::default();
        generators.entries.insert(7, generator(OPEN, 0.0));
        generators
            .entries
            .insert(8, generator(OPEN | ENGAGED, 100.0));
        let mut world = World::default();
        assert_eq!(generators.engage_all(&mut world), vec![7]);
        assert!(generators.entries[&7].flags & ENGAGED != 0);
        assert!(generators.engage_all(&mut world).is_empty());
    }

    /// An external SyncVar write that engages the generator directly yields one
    /// Activated with no recorded actor (the adoption path, not the timed path).
    #[test]
    fn external_engaged_flags_yield_one_activated_without_actor() {
        let (mut world, id) = world_generator(ENGAGED, 100);
        let mut generators = Generators::default();
        generators.entries.insert(id, generator(0, 0.0));
        let events = generators.update_with_simulation(&mut world, 1.0, 0.25);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].net_id, id);
        assert!(events[0].actor.is_none());
        let events = generators.update_with_simulation(&mut world, 2.0, 0.25);
        assert!(events.is_empty(), "external engagement must not re-fire");
    }

    /// Clearing a departed activator prevents misattribution to a reused connection.
    #[test]
    fn clear_activator_forgets_only_that_connection() {
        let mut generators = Generators::default();
        let mut g = generator(OPEN | ACTIVATING, 0.0);
        g.activator = Some((3, HubFootprint::new("p", 1)));
        generators.entries.insert(7, g);
        let mut g = generator(OPEN | ACTIVATING, 0.0);
        g.activator = Some((4, HubFootprint::new("q", 1)));
        generators.entries.insert(8, g);
        generators.clear_activator(3);
        assert!(generators.entries[&7].activator.is_none());
        assert!(generators.entries[&8].activator.is_some());
    }

    /// An external `SyncVars` replacement must defeat the idle early-out. Without the byte check
    /// the generator would stay parked and never publish the locally reconciled state again.
    #[test]
    fn external_generator_syncvar_change_forces_an_update_and_is_reconciled() {
        let (mut world, id) = world_generator(0, 100);
        let mut generators = Generators::default();
        generators.entries.insert(id, generator(0, 0.0));
        generators.update_with_simulation(&mut world, 1.0, 0.25);
        let after_idle = generators.update_steps();

        let replacement = ComponentState::new(
            SyncVars::new(
                vec![3],
                vec![vec![ACTIVATING], 50i16.to_le_bytes().to_vec(), vec![0]],
            ),
            0,
        );
        world.get_mut(id).unwrap().components[0] = Box::new(replacement);

        generators.update_with_simulation(&mut world, 2.0, 0.25);
        assert!(
            generators.update_steps() > after_idle,
            "an external SyncVar write must wake the generator"
        );
        let g = &generators.entries[&id];
        assert_eq!(g.flags, ACTIVATING);
        assert_eq!(g.sync_time, 100);
        let vars = &world.get(id).unwrap().components[0].state().sync_vars;
        assert_eq!(vars.get(0), &[ACTIVATING]);
        assert_eq!(vars.get(1), &100i16.to_le_bytes());
    }
}
