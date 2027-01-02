//! One entrance for the many small things of the game world that plugins read and change: a request
//! and its answer are JSON, so a new one needs no function of its own in the plugin ABI.

use mirror_proto::{RemoteCall, function_hash};
use serde::Deserialize;
use serde_json::{Value, json};
use sl_net::ConnectionId;
use sl_net::MirrorServer;
use sl_net::server::RELIABLE;
use sl_net::world::{HOST_CONNECTION, World};
use sl_physics::{Filter, PhysicsWorld};

use crate::admin::broadcast::TARGET_CLEAR_ELEMENTS;
use crate::admin_toys::{Pose, ToyKind};
use crate::doors::Doors;
use crate::geometry::Vec3;
use crate::players::Players;
use crate::respawn::Wave;
use crate::session::Session;

/// Farther out than any part of the map.
const FARTHEST: f32 = 100_000.0;

const WAVES: [Wave; 4] = [Wave::Ntf, Wave::Chaos, Wave::NtfMini, Wave::ChaosMini];

/// What a request may use besides the session.
pub struct Surroundings<'a> {
    pub players: &'a Players,
    pub world: &'a mut World,
    pub doors: Option<&'a mut Doors>,
    pub server: &'a mut MirrorServer,
    pub now: f64,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum Request {
    Round,
    SetRound {
        field: String,
        value: Value,
    },
    Generators,
    SetGenerator {
        id: u32,
        field: String,
        value: f32,
    },
    Teslas,
    SetTesla {
        id: u32,
        inactive: f32,
    },
    BurstTesla {
        id: u32,
    },
    Cameras,
    DoorRooms,
    RoomAt {
        position: Vec3,
    },
    RoomBounds {
        room: usize,
    },
    Layer {
        name: String,
    },
    CheckCapsule {
        start: Vec3,
        end: Vec3,
        radius: f32,
        layers: u32,
        triggers: bool,
    },
    Lockers,
    Hazards,
    Waves,
    SetWave {
        wave: usize,
        field: String,
        value: f64,
    },
    Decontamination,
    SetDecontamination {
        field: String,
        value: f64,
    },
    Intercom {
        text: Option<String>,
    },
    Toys,
    SpawnToy {
        kind: String,
        pose: [f32; 10],
    },
    SetToy {
        id: u32,
        field: String,
        value: Value,
    },
    DestroyToy {
        id: u32,
    },
    Player,
    SetPlayer {
        field: String,
        value: Value,
    },
    /// An item the player has.
    Item {
        serial: u16,
    },
    ClearBroadcasts,
    EffectLeft {
        name: String,
    },
    /// Everybody's state that plugins are told changes of.
    States,
}

fn number(value: &Value) -> Result<f32, String> {
    let number = value.as_f64().ok_or("a number is missing")? as f32;
    if number.is_finite() && number.abs() <= FARTHEST {
        Ok(number)
    } else {
        Err("the number is out of range".to_owned())
    }
}

fn numbers<const N: usize>(value: &Value) -> Result<[f32; N], String> {
    let list = value.as_array().filter(|list| list.len() == N);
    let mut out = [0.0; N];
    for (slot, item) in out
        .iter_mut()
        .zip(list.ok_or("a list of numbers is missing")?)
    {
        *slot = number(item)?;
    }
    Ok(out)
}

fn rotation(value: [f32; 4]) -> Result<[f32; 4], String> {
    let length: f32 = value.iter().map(|part| part * part).sum();
    if (length - 1.0).abs() <= 0.01 {
        Ok(value)
    } else {
        Err("the rotation is no unit quaternion".to_owned())
    }
}

fn integer(value: &Value, least: i64, most: i64) -> Result<i64, String> {
    let number = value.as_i64().ok_or("a whole number is missing")?;
    if (least..=most).contains(&number) {
        Ok(number)
    } else {
        Err("the number is out of range".to_owned())
    }
}

fn switch(value: &Value) -> Result<bool, String> {
    value
        .as_bool()
        .ok_or_else(|| "true or false is missing".to_owned())
}

/// Text or null, which takes the text away.
fn text(value: &Value) -> Result<Option<&str>, String> {
    match value {
        Value::Null => Ok(None),
        Value::String(text) if !text.contains('\0') => Ok(Some(text)),
        _ => Err("a text is missing".to_owned()),
    }
}

fn known(is_done: bool, what: &str) -> Result<Value, String> {
    if is_done {
        Ok(Value::Bool(true))
    } else {
        Err(format!("the server has no such {what}"))
    }
}

/// `Physics.CheckCapsule`: a sphere that goes from one end to the other, and what it meets at once.
fn touches_capsule(
    physics: &PhysicsWorld,
    start: Vec3,
    end: Vec3,
    radius: f32,
    filter: Filter,
) -> bool {
    let along = [end[0] - start[0], end[1] - start[1], end[2] - start[2]];
    let length = along.iter().map(|part| part * part).sum::<f32>().sqrt();
    physics.check_sphere(start, radius, filter)
        || (length > 0.0
            && physics
                .sphere_cast_with_normal(start, radius, along, length, filter, |_| true)
                .is_some())
}

impl Session {
    /// Answers one request of a plugin. `conn` is the player it is about, if any.
    pub fn plugin_world_request(
        &mut self,
        request: &str,
        conn: Option<ConnectionId>,
        at: Surroundings<'_>,
    ) -> Result<Value, String> {
        let request: Request = serde_json::from_str(request).map_err(|e| e.to_string())?;
        let about = || conn.ok_or_else(|| "the player has left".to_owned());
        Ok(match request {
            Request::Round => self.plugin_round(),
            Request::SetRound { field, value } => {
                return self.plugin_set_round(&field, &value, at);
            }
            Request::Generators => self.plugin_generators(at.world),
            Request::SetGenerator { id, field, value } => {
                let value = number(&json!(value))?;
                let changed = (self.generators).plugin_change(id, &field, value, at.world, at.now);
                return known(changed, "generator");
            }
            Request::Teslas => self.plugin_teslas(at.world),
            Request::SetTesla { id, inactive } => {
                let inactive = number(&json!(inactive))?;
                let schema = self.schema.clone();
                let changed = (self.teslas).set_inactive_time(id, inactive, &schema, at.world);
                return known(changed, "Tesla gate");
            }
            Request::BurstTesla { id } => {
                json!(self.plugin_burst_tesla(id, at.world, at.server, at.now))
            }
            Request::Cameras => self.plugin_cameras(),
            Request::DoorRooms => {
                let doors = at.doors.as_deref().ok_or("no doors")?;
                let physics = self.physics.as_ref();
                let room_at = |position| self.rooms.room_at(position, physics);
                doors
                    .scp079_doors(at.world, room_at)
                    .into_iter()
                    .map(|(id, view, _)| json!({ "id": id, "rooms": view.rooms }))
                    .collect()
            }
            Request::RoomAt { position } => {
                let position = numbers(&json!(position))?;
                json!(self.rooms.room_at(position, self.physics.as_ref()))
            }
            Request::RoomBounds { room } => {
                json!(
                    self.rooms
                        .renderer_bounds(room)
                        .map(|bounds| [bounds.min, bounds.max])
                )
            }
            Request::Layer { name } => {
                let physics = self.physics.as_ref().ok_or("the server has no physics")?;
                json!(physics.layers().index(&name))
            }
            Request::CheckCapsule {
                start,
                end,
                radius,
                layers,
                triggers,
            } => {
                let (start, end) = (numbers(&json!(start))?, numbers(&json!(end))?);
                let radius = number(&json!(radius))?;
                if radius < 0.0 {
                    return Err("the radius is out of range".to_owned());
                }
                let physics = self.physics.as_ref().ok_or("the server has no physics")?;
                let filter = Filter {
                    triggers,
                    ..Filter::from(layers)
                };
                json!(touches_capsule(physics, start, end, radius, filter))
            }
            Request::Lockers => self.plugin_lockers(at.world),
            Request::Hazards => self.plugin_hazards(),
            Request::Waves => self.plugin_waves(at.now),
            Request::SetWave { wave, field, value } => {
                return self.plugin_set_wave(wave, &field, value, at);
            }
            Request::Decontamination => match self.decontamination() {
                Some(d) => json!({
                    "status": d.status() as i32,
                    "elapsed": d.elapsed(at.now).unwrap_or(0.0),
                    "offset": d.time_offset(),
                    "is_decontaminating": d.is_decontaminating(),
                }),
                None => Value::Null,
            },
            Request::SetDecontamination { field, value } => {
                return self.plugin_set_decontamination(&field, value, at);
            }
            Request::Intercom { text } => {
                json!(self.set_intercom_text(text.as_deref(), at.world))
            }
            Request::Toys => self.plugin_toys(at.world),
            Request::SpawnToy { kind, pose } => return self.plugin_spawn_toy(&kind, pose, at),
            Request::SetToy { id, field, value } => {
                return self.plugin_set_toy(id, &field, &value, at);
            }
            Request::DestroyToy { id } => {
                let gone = self.destroy_admin_toy(id, at.world, at.server, at.now);
                json!(gone.is_some())
            }
            Request::Player => self.plugin_player(about()?, at.now),
            Request::SetPlayer { field, value } => {
                return self.plugin_set_player(about()?, &field, &value, at);
            }
            Request::Item { serial } => {
                let conn = about()?;
                let inventories = self.inventories.as_ref();
                json!(inventories.and_then(|all| all.plugin_item(conn, serial)))
            }
            Request::ClearBroadcasts => {
                let conn = about()?;
                let host = at.players.host().ok_or("the server has no host")?;
                let component = at.players.factory.component_index("Broadcast");
                let call = RemoteCall {
                    net_id: host.net_id,
                    component_index: component.ok_or("the host has no broadcasts")?,
                    function_hash: function_hash(TARGET_CLEAR_ELEMENTS),
                    payload: Vec::new(),
                };
                (at.world).send_target_rpc(at.server, call, Some(conn), RELIABLE, at.now);
                Value::Bool(true)
            }
            Request::EffectLeft { name } => {
                let effect = crate::effects::by_name(&name).ok_or("unknown effect")?;
                json!(self.effects.time_left(about()?, effect, at.now))
            }
            Request::States => self.plugin_states(at.players, at.now),
        })
    }

    fn plugin_round(&self) -> Value {
        let end = self.summary.as_ref().map(|summary| &summary.end);
        json!({
            "lobby_locked": self.round.lobby_lock,
            "timer": self.round.timer(),
            "locked": end.is_some_and(|end| end.locked()),
            "extra_targets": end.map_or(0, |end| end.extra_targets()),
            "targets": self.round_class_list().targets(),
            "scp_kills": end.map_or(0, |end| end.scp_kills),
            "escaped_class_ds": end.map_or(0, |end| end.escaped_class_ds),
            "escaped_scientists": end.map_or(0, |end| end.escaped_scientists),
            "friendly_fire": self.config.friendly_fire,
        })
    }

    fn plugin_set_round(
        &mut self,
        field: &str,
        value: &Value,
        at: Surroundings<'_>,
    ) -> Result<Value, String> {
        match field {
            "lobby_locked" => self.round.lobby_lock = switch(value)?,
            "friendly_fire" => {
                self.config.friendly_fire = switch(value)?;
                self.refresh_server_config(at.world);
            }
            "extra_targets" => {
                let count = integer(value, -1000, 1000)? as i32;
                return known(self.set_extra_round_targets(count, at.world), "round");
            }
            "escaped_class_ds" | "escaped_scientists" | "scp_kills" => {
                let count = integer(value, 0, 100_000)? as i32;
                let summary = self.summary.as_mut().ok_or("the round has no summary")?;
                match field {
                    "escaped_class_ds" => summary.end.escaped_class_ds = count,
                    "escaped_scientists" => summary.end.escaped_scientists = count,
                    _ => summary.end.scp_kills = count,
                }
            }
            _ => return Err(format!("a round has no {field}")),
        }
        Ok(Value::Bool(true))
    }

    /// Where an object is, and the room it is in.
    fn plugin_place(&self, net_id: u32, world: &World) -> Value {
        let Some(object) = world.get(net_id) else {
            return Value::Null;
        };
        json!({
            "position": object.position,
            "rotation": object.rotation,
            "room": self.rooms.room_at(object.position, self.physics.as_ref()),
        })
    }

    fn plugin_generators(&self, world: &World) -> Value {
        let mut all: Vec<_> = self.generators.plugin_states().collect();
        all.sort_unstable_by_key(|(id, _)| *id);
        all.into_iter()
            .map(|(id, state)| {
                json!({
                    "id": id,
                    "place": self.plugin_place(id, world),
                    "unlocked": state.is_unlocked,
                    "open": state.is_open,
                    "activating": state.is_activating,
                    "engaged": state.is_engaged,
                    "permissions": state.permissions,
                    "activation_time": state.activation_time,
                    "deactivation_time": state.deactivation_time,
                    "remaining": state.remaining,
                })
            })
            .collect()
    }

    fn plugin_teslas(&self, world: &World) -> Value {
        self.teslas
            .gate_positions()
            .map(|(id, position)| {
                let config = self.teslas.config(id);
                json!({
                    "id": id,
                    // It is a part of its room, so the object itself does not know where it is.
                    "place": {
                        "position": position,
                        "rotation": world.get(id).map(|object| object.rotation),
                        "room": self.rooms.room_at(position, self.physics.as_ref()),
                    },
                    "inactive": self.teslas.inactive_time(id),
                    "in_progress": self.teslas.is_in_progress(id),
                    "trigger_radius": config.map(|config| config.trigger_radius),
                    "idle_radius": config.map(|config| config.idle_radius),
                })
            })
            .collect()
    }

    fn plugin_cameras(&self) -> Value {
        let used: Vec<u16> = self.scp079.values().map(|scp| scp.camera).collect();
        self.scp079_cameras
            .cameras()
            .iter()
            .map(|camera| {
                json!({
                    "id": camera.id,
                    "room": camera.room,
                    "position": camera.position,
                    "label": camera.label,
                    "is_main": camera.is_main,
                    "is_used": used.contains(&camera.id),
                })
            })
            .collect()
    }

    fn plugin_lockers(&self, world: &World) -> Value {
        self.lockers
            .ids()
            .into_iter()
            .map(|id| {
                let contents: Vec<Vec<u32>> = (self.lockers.chambers(id).into_iter())
                    .map(|(_, _, pickups)| pickups)
                    .collect();
                json!({
                    "id": id,
                    "place": self.plugin_place(id, world),
                    "contents": contents,
                    "opened": self.lockers.ever_opened(id),
                })
            })
            .collect()
    }

    fn plugin_hazards(&self) -> Value {
        self.tantrums
            .iter()
            .map(|tantrum| {
                json!({
                    "id": tantrum.net_id,
                    "position": tantrum.position,
                    "elapsed": tantrum.elapsed,
                    "active": tantrum.active,
                    "affected": tantrum.affected,
                })
            })
            .collect()
    }

    fn plugin_waves(&self, now: f64) -> Value {
        WAVES
            .iter()
            .map(|&wave| {
                let state = self.wave_debug(wave, now);
                json!({
                    "elapsed": state.elapsed,
                    "time_left": state.time_left,
                    "interval": state.interval,
                    "tokens": state.tokens,
                    "pause_left": state.pause_time_left,
                    "paused": self.wave_force_paused(wave),
                    "max_size": state.max_size,
                    "influence": state.influence,
                    "animation": wave.animation_duration(),
                })
            })
            .collect()
    }

    fn plugin_set_wave(
        &mut self,
        wave: usize,
        field: &str,
        value: f64,
        at: Surroundings<'_>,
    ) -> Result<Value, String> {
        let &wave = WAVES.get(wave).ok_or("unknown wave")?;
        let amount = f64::from(number(&json!(value))?);
        let Surroundings {
            players,
            world,
            doors,
            server,
            now,
        } = at;
        match field {
            "elapsed" => self.set_wave_timer(wave, amount, false, server, now),
            "tokens" => self.set_wave_tokens(wave, amount as i32, false, server, now),
            "influence" => self.set_wave_influence(wave, amount as f32, false, server, now),
            "pause" => self.set_wave_pause(wave, amount.max(0.0), server, now),
            "paused" => self.set_wave_force_paused(wave, amount != 0.0, server, now),
            "animation" => self.trigger_wave_animation(wave, world, server, now),
            "start" => return Ok(json!(self.force_wave(wave))),
            "spawn" => {
                let ready: Vec<_> = (players.connections().into_iter())
                    .filter(|&conn| server.is_ready(conn))
                    .map(|conn| {
                        let id = self.player_user_id(conn).unwrap_or_default();
                        (conn, id.to_owned())
                    })
                    .collect();
                let count = self
                    .force_spawn_wave_with_doors(wave, players, world, server, &ready, now, doors);
                return Ok(json!(count));
            }
            _ => return Err(format!("a wave has no {field}")),
        }
        Ok(Value::Bool(true))
    }

    fn plugin_set_decontamination(
        &mut self,
        field: &str,
        value: f64,
        at: Surroundings<'_>,
    ) -> Result<Value, String> {
        use crate::decontamination::Status;
        let amount = number(&json!(value))?;
        let changed = match field {
            "status" => {
                let status = match amount as i32 {
                    0 => Status::None,
                    1 => Status::Disabled,
                    2 => Status::Forced,
                    _ => return Err("unknown status".to_owned()),
                };
                let doors = at.doors.ok_or("the map is not there")?;
                self.set_decontamination_status(status, at.world, doors)
            }
            "elapsed" => self.set_decontamination_elapsed(amount, at.server, at.now),
            "offset" => self.set_decontamination_time_offset(amount, at.world, at.now),
            _ => return Err(format!("decontamination has no {field}")),
        };
        known(changed, "decontamination")
    }

    fn plugin_toys(&self, world: &World) -> Value {
        let mut ids = self.admin_toy_ids();
        ids.sort_unstable();
        ids.into_iter()
            .filter_map(|id| {
                let (kind, parent) = self.admin_toys.plugin_facts(id)?;
                let (position, rotation, scale) = self.admin_toy_world_pose(id, world)?;
                Some(json!({
                    "id": id,
                    "kind": kind.prefab(),
                    "parent": parent,
                    "position": position,
                    "rotation": rotation,
                    "scale": scale,
                    "smoothing": self.admin_toys.smoothing(id),
                    "is_static": self.admin_toys.is_static(id),
                }))
            })
            .collect()
    }

    fn plugin_spawn_toy(
        &mut self,
        kind: &str,
        pose: [f32; 10],
        at: Surroundings<'_>,
    ) -> Result<Value, String> {
        let [px, py, pz, rx, ry, rz, rw, sx, sy, sz] = pose;
        let position: Vec3 = numbers(&json!([px, py, pz]))?;
        let turned = rotation([rx, ry, rz, rw])?;
        let size: Vec3 = numbers(&json!([sx, sy, sz]))?;
        let kind = (ToyKind::ALL.into_iter())
            .find(|known| known.prefab() == kind)
            .ok_or("unknown kind of toy")?;
        let place = Pose {
            camera: position,
            camera_rotation: turned,
            feet: position,
            yaw: 0.0,
            fpc: false,
            room: self.rooms.main_coords(position, self.physics.as_ref()),
        };
        let physics = self.physics.as_mut();
        let waypoints = &mut self.waypoints;
        let id = self
            .admin_toys
            .spawn(
                kind,
                HOST_CONNECTION,
                &[],
                place,
                physics,
                at.world,
                waypoints,
                at.server,
                at.now,
            )
            .map_err(|e| e.to_string())?;
        if kind.is_camera() {
            self.register_camera_toy(id, position);
        }
        // Some kinds look for the ground by themselves.
        self.set_admin_toy_transform(
            id,
            Some(position),
            Some(turned),
            Some(size),
            at.world,
            at.server,
            at.now,
        );
        Ok(json!(id))
    }

    fn plugin_set_toy(
        &mut self,
        id: u32,
        field: &str,
        value: &Value,
        at: Surroundings<'_>,
    ) -> Result<Value, String> {
        let Surroundings {
            world, server, now, ..
        } = at;
        if !self.admin_toy_handles(id) {
            return Err("the server has no such toy".to_owned());
        }
        let changed = match field {
            "position" => {
                let position = Some(numbers(value)?);
                self.set_admin_toy_transform(id, position, None, None, world, server, now)
            }
            "rotation" => {
                let turned = Some(rotation(numbers(value)?)?);
                self.set_admin_toy_transform(id, None, turned, None, world, server, now)
            }
            "scale" => {
                let size = Some(numbers(value)?);
                self.set_admin_toy_transform(id, None, None, size, world, server, now)
            }
            "smoothing" => self.set_admin_toy_smoothing(id, integer(value, 0, 255)? as u8, world),
            "static" => self.set_admin_toy_static(id, switch(value)?, world),
            "parent" => {
                let parent = integer(value, 0, i64::from(u32::MAX))? as u32;
                self.set_admin_toy_parent(id, parent, world, server, now)
            }
            "type" => self.set_admin_toy_primitive_type(id, integer(value, 0, 5)? as i32, world),
            "color" => self.set_admin_toy_primitive_color(id, numbers(value)?, world),
            "flags" => self.set_admin_toy_primitive_flags(id, integer(value, 0, 255)? as u8, world),
            "LightIntensity" | "LightRange" | "ShadowStrength" | "SpotAngle" | "InnerSpotAngle" => {
                self.set_admin_toy_light(id, field, json!(number(value)?), world)
            }
            "LightColor" => {
                let [r, g, b, a] = numbers(value)?;
                let color = json!({ "r": r, "g": g, "b": b, "a": a });
                self.set_admin_toy_light(id, field, color, world)
            }
            "ShadowType" | "LightType" | "LightShape" => {
                self.set_admin_toy_light(id, field, json!(integer(value, 0, 10)?), world)
            }
            "text" => self.set_admin_toy_text(id, text(value)?, world),
            "size" => self.set_admin_toy_text_size(id, numbers(value)?, world),
            "arguments" => {
                let list = value.as_array().ok_or("a list of texts is missing")?;
                let list = (list.iter())
                    .map(|item| text(item).map(|text| text.unwrap_or_default().to_owned()))
                    .collect::<Result<Vec<_>, _>>()?;
                self.set_admin_toy_text_arguments(id, &list, world)
            }
            "collisions" => self.set_admin_toy_capybara_collisions(id, switch(value)?, world),
            "locked" => self.set_admin_toy_interactable_locked(id, switch(value)?, world),
            "duration" => self.set_admin_toy_interactable_duration(id, number(value)?, world),
            "shape" => {
                let shape = integer(value, 0, 10)? as i32;
                self.admin_toys.set_interactable_shape(id, shape, world)
            }
            "controller" => {
                self.set_admin_toy_speaker_controller(id, integer(value, 0, 255)? as u8, world)
            }
            "IsSpatial" => self.set_admin_toy_speaker(id, field, json!(switch(value)?), world),
            "Volume" | "MinDistance" | "MaxDistance" => {
                self.set_admin_toy_speaker(id, field, json!(number(value)?), world)
            }
            "bounds" => self.set_admin_toy_waypoint_bounds(id, numbers(value)?, world),
            "priority" => self.set_admin_toy_waypoint_priority(id, number(value)?, world),
            "visualize" => self.set_admin_toy_waypoint_visualize(id, switch(value)?, world),
            _ => return Err(format!("a toy has no {field}")),
        };
        // False also when it was like that already.
        Ok(json!(changed))
    }

    fn plugin_player(&self, conn: ConnectionId, now: f64) -> Value {
        let health = self.health.get(&conn);
        let role = self.role(conn).unwrap_or_default();
        json!({
            "display_name": self.player_meta.display_names.get(&conn),
            "custom_info": self.player_meta.custom_infos.get(&conn),
            "ahp": health.map_or(0.0, |health| health.ahp.value()),
            "max_ahp": health.map_or(0.0, |health| health.ahp.max()),
            "hume": health.map_or(0.0, |health| health.hume_shield),
            "max_hume": health
                .and_then(|health| self.scp_shield_max(role.role, health))
                .unwrap_or(0.0),
            "velocity": self.velocity(conn),
            "unit": role.unit_name_id,
            "role_seconds": self.role_started_at.get(&conn).map(|since| now - since),
            "noclip_permitted": self.noclip_permitted(conn),
            "intercom": self.intercom_override(conn),
            "is_speaking_on_intercom": self.intercom_speaker() == Some(conn),
            "incarnation": self.plugin_player_incarnation(conn),
        })
    }

    fn plugin_set_player(
        &mut self,
        conn: ConnectionId,
        field: &str,
        value: &Value,
        at: Surroundings<'_>,
    ) -> Result<Value, String> {
        let Surroundings {
            players,
            world,
            server,
            now,
            ..
        } = at;
        match field {
            "display_name" => self.set_display_name(conn, text(value)?, players, world),
            "custom_info" => self.set_custom_info(conn, text(value)?, players, world),
            "ahp" | "hume" => {
                let amount = number(value)?.max(0.0);
                let health = self
                    .health
                    .get_mut(&conn)
                    .ok_or("the player has no health")?;
                if field == "hume" {
                    health.hume_shield = amount;
                } else {
                    health.ahp.kill_all_processes();
                    if amount > 0.0 {
                        health.ahp.add(amount);
                    }
                }
                self.send_health(conn, players, server, now);
            }
            "ahp_process" => {
                let [amount, limit, decay, efficacy, sustain, persistent] = numbers(value)?;
                let health = self
                    .health
                    .get_mut(&conn)
                    .ok_or("the player has no health")?;
                let efficacy = efficacy.clamp(0.0, 1.0);
                (health.ahp).add_process(
                    amount.max(0.0),
                    limit.max(0.0),
                    decay,
                    efficacy,
                    sustain,
                    persistent != 0.0,
                );
                let most = health.ahp.max();
                self.send_ahp_max(conn, most, players, server, now);
                self.send_health(conn, players, server, now);
            }
            "noclip_permitted" => self.set_noclip_permitted(conn, switch(value)?),
            "spectatable" => {
                self.set_spectatable_hidden(conn, !switch(value)?, players, server, now);
            }
            "intercom" => {
                let is_on = switch(value)?;
                return Ok(json!(self.set_intercom_override(conn, is_on)));
            }
            "scp079_exp" | "scp079_aux" | "scp079_lost" => {
                let amount = number(value)?;
                let scp = self.scp079.get_mut(&conn).zip(self.scp079_params.as_ref());
                let (scp, params) = scp.ok_or("the player is not SCP-079")?;
                match field {
                    "scp079_exp" => scp.set_total_exp(params, amount.max(0.0) as i32),
                    "scp079_aux" => scp.set_aux(params, amount),
                    _ => {
                        let action = scp.lose_signal_duration(params, now, amount.max(0.0));
                        self.run_scp079_action(conn, action, players, world, server, now);
                    }
                }
            }
            "scp106_vigor" => {
                let scp = self
                    .scp106
                    .get_mut(&conn)
                    .ok_or("the player is not SCP-106")?;
                scp.vigor = number(value)?.clamp(0.0, 1.0);
            }
            _ => return Err(format!("a player has no {field}")),
        }
        Ok(Value::Bool(true))
    }

    fn plugin_states(&self, players: &Players, now: f64) -> Value {
        let net_id = |conn: ConnectionId| players.get(conn).map(|player| player.net_id);
        let mut out = Vec::new();
        for (&conn, scp) in &self.scp079 {
            let Some((id, params)) = net_id(conn).zip(self.scp079_params.as_ref()) else {
                continue;
            };
            out.push(json!({
                "id": id, "scp": 79, "tier": scp.tier(), "exp": scp.total_exp(), "aux": scp.aux(),
                "max_aux": scp.max_aux(params), "lost": scp.lost(now), "camera": scp.camera,
                "map_open": scp.map_open(),
            }));
        }
        for (&conn, scp) in &self.scp096 {
            let Some(id) = net_id(conn) else { continue };
            out.push(json!({ "id": id, "scp": 96, "rage": scp.rage(), "ability": scp.ability() }));
        }
        for (&conn, scp) in &self.scp106 {
            let Some(id) = net_id(conn) else { continue };
            out.push(json!({
                "id": id, "scp": 106, "vigor": scp.vigor, "submerged": scp.submerged,
                "stalking": scp.stalk_active,
            }));
        }
        for (&conn, scp) in &self.scp173 {
            let Some(id) = net_id(conn) else { continue };
            out.push(json!({
                "id": id, "scp": 173, "observers": scp.current_observers(),
                "breakneck": scp.breakneck_active(),
            }));
        }
        for (&conn, scp) in &self.scp049 {
            let Some(id) = net_id(conn) else { continue };
            out.push(json!({
                "id": id, "scp": 49, "target": scp.sense_target_conn().and_then(net_id),
                "resurrecting": scp.resurrect_in_progress(),
            }));
        }
        for (&conn, scp) in &self.scp0492 {
            let Some(id) = net_id(conn) else { continue };
            out.push(json!({ "id": id, "scp": 492, "ragdoll": scp.consume_ragdoll() }));
        }
        Value::Array(out)
    }
}
