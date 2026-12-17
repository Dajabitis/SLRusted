//! Authored stock explosion and death triggers share each alarm's timer.

use std::collections::{BTreeMap, HashMap};

use serde_json::json;
use sl_net::world::World;
use sl_physics::PhysicsWorld;
use sl_proto::{ObjectTemplate, Schema};

use super::Object;
use crate::{geometry::Vec3, geometry::sqr_distance, objects::set_sync_var, zones::Rooms};

const ENVIRONMENTAL_ALARM: &str = "MapGeneration.Decoration.EnvironmentalAlarmSync";
const EXPLOSION_ALARM_MARKER: &str = "explosion_alarm_trigger";
const DEATH_ALARM_MARKER: &str = "death_alarm_trigger";
const ACTIVE_VAR: &str = "IsEnabled";
const DURATION: f32 = 20.0;
const RANGE_SQR: f32 = 20.0 * 20.0;

struct Alarm {
    component: usize,
    runtime_asset_id: u32,
    position: Vec3,
    // AlarmTriggerBase binds RoomUtils.TryGetRoom once; the native fallback is its own transform.
    origin: Option<Vec3>,
    remaining: f32,
    death_trigger: bool,
}

#[derive(Default)]
pub(super) struct ExplosionAlarms(BTreeMap<u32, Alarm>);

impl ExplosionAlarms {
    pub(super) fn register(
        &mut self,
        id: u32,
        template: &ObjectTemplate,
        position: Vec3,
        room: Option<usize>,
        world: &World,
    ) {
        self.0.remove(&id);
        if room.is_none()
            || template.scene_id != 0
            || template.server_only
            || !position.iter().all(|value| value.is_finite())
        {
            return;
        }
        let Some(component) = template.behaviour_index(ENVIRONMENTAL_ALARM) else {
            return;
        };
        let behaviour = &template.behaviours[component];
        // A prefab alias can serialize a child's behaviour but cannot own its trigger.
        if !behaviour.enabled
            || behaviour.path != template.object
            || behaviour
                .settings
                .get(EXPLOSION_ALARM_MARKER)
                .and_then(serde_json::Value::as_bool)
                != Some(true)
            || behaviour.sync_vars.len() != 1
            || behaviour.sync_vars[0].0 != ACTIVE_VAR
            || behaviour.sync_vars[0].1 != "System.Boolean"
            || behaviour.state.sync_vars.len() != 1
            || behaviour.state.sync_vars.get(0) != [0]
        {
            return;
        }
        // Room identities use the generated wire asset id, not the prefab template id.
        let Some(net_object) = world.get(id).filter(|object| !object.server_only) else {
            return;
        };
        self.0.insert(
            id,
            Alarm {
                component,
                runtime_asset_id: net_object.asset_id,
                position,
                origin: None,
                remaining: 0.0,
                death_trigger: behaviour
                    .settings
                    .get(DEATH_ALARM_MARKER)
                    .and_then(serde_json::Value::as_bool)
                    == Some(true),
            },
        );
    }

    pub(super) fn on_exploded(
        &mut self,
        position: Vec3,
        rooms: &Rooms,
        physics: Option<&PhysicsWorld>,
    ) {
        self.trigger(position, rooms, physics, false);
    }

    pub(super) fn on_death(
        &mut self,
        position: Vec3,
        rooms: &Rooms,
        physics: Option<&PhysicsWorld>,
    ) {
        self.trigger(position, rooms, physics, true);
    }

    fn trigger(
        &mut self,
        position: Vec3,
        rooms: &Rooms,
        physics: Option<&PhysicsWorld>,
        death: bool,
    ) {
        if !position.iter().all(|value| value.is_finite()) {
            return;
        }
        for alarm in self.0.values_mut() {
            if death && !alarm.death_trigger {
                continue;
            }
            if alarm.origin.is_none() {
                alarm.origin = rooms
                    .room_at(alarm.position, physics)
                    .and_then(|room| rooms.room_position(room))
                    // Grid-aligned rooms can resolve while physics loads. A grid miss without
                    // the raycast world does not prove the native no-room fallback applies.
                    .or_else(|| physics.map(|_| alarm.position));
            }
            if alarm
                .origin
                .is_some_and(|origin| sqr_distance(origin, position) <= RANGE_SQR)
            {
                alarm.remaining += DURATION;
            }
        }
    }

    pub(super) fn update(
        &mut self,
        schema: &Schema,
        world: &mut World,
        objects: &HashMap<u32, Object>,
        dt: f32,
    ) {
        self.0.retain(|&id, alarm| {
            let (Some(metadata), Some(net_object)) = (objects.get(&id), world.get_mut(id)) else {
                return false;
            };
            if net_object.asset_id != alarm.runtime_asset_id || net_object.server_only {
                return false;
            }
            let Some(component) = net_object.components.get(alarm.component) else {
                return false;
            };
            let vars = &component.state().sync_vars;
            if vars.len() != 1 || !matches!(vars.get(0), [0] | [1]) {
                return false;
            }
            alarm.remaining = (alarm.remaining - dt).max(0.0);
            let enabled = alarm.remaining > 0.0;
            if vars.get(0) == [u8::from(enabled)] {
                return true;
            }
            set_sync_var(
                schema,
                &metadata.template,
                net_object,
                ENVIRONMENTAL_ALARM,
                ACTIVE_VAR,
                json!(enabled),
            )
            .is_ok()
        });
    }
}
