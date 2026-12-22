//! The map editor's side of the session: its rooms, its commands and its spawning.

use rand::Rng;
use sl_net::world::World;
use sl_net::{ConnectionId, MirrorServer};

use super::Session;
use crate::admin_toys::PlacedToy;
use crate::geometry::Vec3;
use crate::map_editor::{Content, MapEditor, RoomFrame, Spawned};

/// How far `mp create` and `mp delete` look.
const REACH: f32 = 100.0;

impl Session {
    pub fn set_map_editor(&mut self, editor: MapEditor) {
        self.map_editor = editor;
    }

    pub fn map_editor(&mut self) -> &mut MapEditor {
        &mut self.map_editor
    }

    fn room_frames(&self) -> Vec<RoomFrame> {
        let name = |kind: &str, value: i32| {
            self.schema
                .enum_values(kind)
                .into_iter()
                .find(|(v, _)| *v == i64::from(value))
                .map_or_else(|| value.to_string(), |(_, name)| name.to_owned())
        };
        let rooms = &self.rooms;
        (0..rooms.room_count())
            .filter_map(|i| {
                Some(RoomFrame::new(
                    &name("MapGeneration.FacilityZone", rooms.room_zone(i)),
                    &name("MapGeneration.RoomShape", rooms.room_shape(i)?),
                    &name("MapGeneration.RoomName", rooms.room_name(i)?),
                    rooms.room_prefab(i)?,
                    rooms.room_position(i)?,
                    rooms.room_rotation(i)?,
                ))
            })
            .collect()
    }

    pub fn load_custom_map(&mut self, name: &str) -> Result<String, String> {
        let rooms = self.room_frames();
        self.map_editor.load(name, &rooms)
    }

    pub fn save_custom_map(&mut self, name: &str) -> Result<String, String> {
        let rooms = self.room_frames();
        self.map_editor.save(name, &rooms)
    }

    pub fn create_custom_object(&mut self, what: &str, position: Vec3) -> Result<String, String> {
        let rooms = self.room_frames();
        let room = self.rooms.room_at(position, self.physics.as_ref());
        self.map_editor.create(what, position, room, &rooms)
    }

    /// The solid surface a player looks at.
    pub fn looked_at(&self, conn: ConnectionId) -> Option<sl_physics::Hit> {
        let state = self.roles.get(&conn)?;
        let camera = self.camera(conn, state);
        self.plugin_raycast(camera.position, camera.forward(), REACH, u32::MAX)
    }

    /// One tick of spawning and removing map objects. Returns console messages.
    pub fn update_map_editor(
        &mut self,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Vec<String> {
        let round_started = self.round_started();
        if self.map_editor.is_idle(round_started) {
            return Vec::new();
        }
        let rooms = self.room_frames();
        let work = self.map_editor.work(&rooms, round_started, now);
        if !work.remove_toys.is_empty() {
            self.destroy_placed_toys(&work.remove_toys, world, server, now);
        }
        for &id in &work.remove_pickups {
            self.plugin_destroy_pickup(id, world, server, now);
        }
        let toys: Vec<PlacedToy> = work
            .placements()
            .filter_map(|p| match &p.content {
                Content::Toy(kind) => Some(PlacedToy {
                    kind: kind.clone(),
                    position: p.position,
                    rotation: p.rotation,
                    scale: p.scale,
                    smoothing: p.smoothing,
                    is_static: p.is_static,
                }),
                Content::Pickup { .. } => None,
            })
            .collect();
        let mut toys = self
            .spawn_placed_toys(&toys, world, server, now)
            .into_iter();
        let mut results = Vec::new();
        for p in work.placements() {
            results.push(match &p.content {
                Content::Toy(_) => match toys.next() {
                    Some(Ok(id)) => Spawned::Toy(id),
                    Some(Err(e)) => Spawned::Failed(e.to_string()),
                    None => Spawned::Nothing,
                },
                Content::Pickup {
                    item,
                    chance,
                    locked,
                } => {
                    if rand::thread_rng().gen_range(0.0..100.0) >= *chance {
                        Spawned::Nothing
                    } else {
                        self.schema
                            .enum_value("ItemType", item)
                            .and_then(|kind| i32::try_from(kind).ok())
                            .and_then(|kind| {
                                self.plugin_spawn_pickup_with_lock(
                                    kind, p.position, p.rotation, *locked, world, server, now,
                                )
                            })
                            .map_or_else(
                                || Spawned::Failed(format!("cannot make a {item} pickup")),
                                Spawned::Pickup,
                            )
                    }
                }
            });
        }
        self.map_editor.finish(work, results)
    }
}
