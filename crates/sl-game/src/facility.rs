//! Room lights and coffee interactions (`RoomLightController`, `Coffee`).

use std::collections::{HashMap, HashSet};

use serde_json::json;
use sl_mapgen::data::AnimationCurveData;
use sl_net::{ConnectionId, world::World};
use sl_proto::{ObjectTemplate, Schema};

use crate::zones::Rooms;

use crate::{
    geometry::{Vec3, add, rotate, sqr_distance},
    objects::set_sync_var,
};

pub struct Object {
    pub template: ObjectTemplate,
    pub position: Vec3,
    pub rotation: [f32; 4],
    pub room: Option<usize>,
}

#[derive(Default)]
pub struct FacilityObjects {
    pub objects: HashMap<u32, Object>,
    blacklisted_coffee: HashSet<ConnectionId>,
    flicker: HashMap<u32, f32>,
}

impl FacilityObjects {
    #[allow(clippy::too_many_arguments)]
    pub fn add(
        &mut self,
        id: u32,
        template: &ObjectTemplate,
        position: Vec3,
        rotation: [f32; 4],
        room: Option<usize>,
        schema: &Schema,
        world: &mut World,
    ) {
        if template.behaviour_index("RoomLightController").is_some()
            && let Some(object) = world.get_mut(id)
        {
            let _ = set_sync_var(
                schema,
                template,
                object,
                "RoomLightController",
                "LightsEnabled",
                json!(true),
            );
        }
        self.objects.insert(
            id,
            Object {
                template: template.clone(),
                position,
                rotation,
                room,
            },
        );
    }

    pub fn find_named_near(&self, name: &str, position: Vec3) -> Option<u32> {
        self.objects
            .iter()
            .filter(|(_, o)| o.template.object == name)
            .min_by(|a, b| {
                sqr_distance(a.1.position, position)
                    .total_cmp(&sqr_distance(b.1.position, position))
            })
            .map(|(id, _)| *id)
    }

    /// `RoomIdentifier.GetClosestLightController`: whether the room has a light controller.
    pub fn has_light(&self, room: usize) -> bool {
        self.objects.values().any(|o| {
            o.room == Some(room) && o.template.behaviour_index("RoomLightController").is_some()
        })
    }

    /// `Scp079BlackoutRoomAbility.RefreshCurrentController`: the room's light controller
    /// within 50 m of the camera height, with its net id.
    pub fn room_light_controller(&self, room: usize, camera_y: f32) -> Option<u32> {
        self.objects
            .iter()
            .filter(|(_, o)| {
                o.room == Some(room)
                    && o.template.behaviour_index("RoomLightController").is_some()
                    && (o.position[1] - camera_y).abs() <= 50.0
            })
            .map(|(&id, _)| id)
            .min()
    }

    pub fn coffee_handles(&self, id: u32) -> bool {
        self.objects
            .get(&id)
            .is_some_and(|o| o.template.behaviour_index("Coffee").is_some())
    }

    /// `Coffee.ServerInteract`: once per player lifetime, across all cups.
    #[allow(clippy::too_many_arguments)]
    pub fn drink(
        &mut self,
        schema: &Schema,
        world: &mut World,
        conn: ConnectionId,
        id: u32,
        collider: u8,
        position: Vec3,
    ) -> Option<AnimationCurveData> {
        let object = self.objects.get(&id)?;
        let b = &object.template.behaviours[object.template.behaviour_index("Coffee")?];
        let collider = object.template.colliders.iter().find(|c| {
            c.collider_id == collider && c.target.as_ref().is_some_and(|t| t.script == "Coffee")
        })?;
        let point = add(object.position, rotate(object.rotation, collider.point));
        if !position.iter().all(|v| v.is_finite())
            || sqr_distance(point, position) > crate::doors::MAX_DISTANCE.powi(2)
            || self.blacklisted_coffee.contains(&conn)
        {
            return None;
        }
        let curve = serde_json::from_value(b.settings.get("heal_curve")?.clone()).ok()?;
        let network_object = world.get_mut(id)?;
        {
            set_sync_var(
                schema,
                &object.template,
                network_object,
                "Coffee",
                "IsConsumed",
                json!(true),
            )
            .ok()?;
        }
        self.blacklisted_coffee.insert(conn);
        Some(curve)
    }

    pub fn forget(&mut self, conn: ConnectionId) {
        self.blacklisted_coffee.remove(&conn);
    }

    /// `RoomLightController.ServerFlickerLights`; non-positive duration restores lights.
    pub fn blackout(
        &mut self,
        schema: &Schema,
        world: &mut World,
        room: Option<usize>,
        seconds: f32,
    ) -> usize {
        if !seconds.is_finite() {
            return 0;
        }
        let ids: Vec<u32> = self
            .objects
            .iter()
            .filter(|(_, o)| room.is_none_or(|r| o.room == Some(r)))
            .map(|(&id, _)| id)
            .collect();
        self.flicker_lights(schema, world, &ids, seconds)
    }

    /// `RoomLightController.ServerFlickerLights` for every light of `room`, with the duration
    /// picked from each controller's current `LightsEnabled` (`Scp2176Projectile.ServerShatter`).
    pub fn flicker_room_lights(
        &mut self,
        schema: &Schema,
        world: &mut World,
        room: usize,
        enabled_seconds: f32,
        disabled_seconds: f32,
    ) -> usize {
        if !enabled_seconds.is_finite() || !disabled_seconds.is_finite() {
            return 0;
        }
        let ids: Vec<u32> = self
            .objects
            .iter()
            .filter(|(_, o)| {
                o.room == Some(room) && o.template.behaviour_index("RoomLightController").is_some()
            })
            .map(|(&id, _)| id)
            .collect();
        let mut count = 0;
        for id in ids {
            let seconds = if self.lights_enabled(world, id) {
                enabled_seconds
            } else {
                disabled_seconds
            };
            count += self.flicker_lights(schema, world, &[id], seconds);
        }
        count
    }

    /// `RoomLightController.IsInDarkenedRoom`: any light controller of the room
    /// within 50 m in Y is disabled.
    pub fn room_darkened(&self, world: &World, room: usize, y: f32) -> bool {
        self.objects.iter().any(|(&id, o)| {
            o.room == Some(room)
                && o.template.behaviour_index("RoomLightController").is_some()
                && (o.position[1] - y).abs() <= 50.0
                && !self.lights_enabled(world, id)
        })
    }

    /// `RoomLightController.LightsEnabled` of the controller `id` (treated as on when unknown).
    pub fn lights_enabled(&self, world: &World, id: u32) -> bool {
        let Some(o) = self.objects.get(&id) else {
            return true;
        };
        let Some(behaviour) = o.template.behaviour_index("RoomLightController") else {
            return true;
        };
        let Some(var) = o.template.behaviours[behaviour].sync_var_index("LightsEnabled") else {
            return true;
        };
        world.get(id).is_none_or(|object| {
            object.components[behaviour]
                .state()
                .sync_vars
                .get(var)
                .first()
                .is_none_or(|enabled| *enabled != 0)
        })
    }

    /// `OverchargeCommand.Overcharge`: every `RoomLightController` in `zone`, or in every room
    /// when it is `None`.
    pub fn blackout_zone(
        &mut self,
        schema: &Schema,
        world: &mut World,
        rooms: &Rooms,
        zone: Option<i32>,
        seconds: f32,
    ) -> usize {
        if !seconds.is_finite() {
            return 0;
        }
        let ids: Vec<u32> = self
            .objects
            .iter()
            .filter(|(_, o)| zone.is_none_or(|z| o.room.is_some_and(|r| rooms.room_zone(r) == z)))
            .map(|(&id, _)| id)
            .collect();
        self.flicker_lights(schema, world, &ids, seconds)
    }

    fn flicker_lights(
        &mut self,
        schema: &Schema,
        world: &mut World,
        ids: &[u32],
        seconds: f32,
    ) -> usize {
        let mut count = 0;
        for &id in ids {
            let Some(o) = self.objects.get(&id) else {
                continue;
            };
            if o.template.behaviour_index("RoomLightController").is_none() {
                continue;
            }
            if let Some(object) = world.get_mut(id) {
                if seconds > 0.0 {
                    self.flicker.insert(id, seconds);
                } else {
                    self.flicker.remove(&id);
                }
                let _ = set_sync_var(
                    schema,
                    &o.template,
                    object,
                    "RoomLightController",
                    "LightsEnabled",
                    json!(seconds <= 0.0),
                );
                count += 1;
            }
        }
        count
    }

    pub fn update(&mut self, schema: &Schema, world: &mut World, dt: f32) {
        if !dt.is_finite() || dt < 0.0 {
            return;
        }
        self.flicker.retain(|id, remaining| {
            *remaining -= dt;
            if *remaining > 0.0 {
                return true;
            }
            if let (Some(o), Some(object)) = (self.objects.get(id), world.get_mut(*id)) {
                let _ = set_sync_var(
                    schema,
                    &o.template,
                    object,
                    "RoomLightController",
                    "LightsEnabled",
                    json!(true),
                );
            }
            false
        });
    }

    pub fn set_color(
        &self,
        schema: &Schema,
        world: &mut World,
        room: Option<usize>,
        color: [f32; 4],
    ) {
        if !color.iter().all(|v| v.is_finite()) {
            return;
        }
        for (&id, o) in &self.objects {
            if room.is_some() && o.room != room
                || o.template.behaviour_index("RoomLightController").is_none()
            {
                continue;
            }
            if let Some(object) = world.get_mut(id) {
                let _ = set_sync_var(
                    schema,
                    &o.template,
                    object,
                    "RoomLightController",
                    "OverrideColor",
                    json!({"r":color[0],"g":color[1],"b":color[2],"a":color[3]}),
                );
            }
        }
    }
}
