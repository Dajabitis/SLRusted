//! The map editor's side of the session: its rooms, its commands and its spawning.

use rand::Rng;
use sl_net::world::World;
use sl_net::{ConnectionId, MirrorServer};

use super::Session;
use crate::admin_toys::PlacedToy;
use crate::doors::{Doors, lock};
use crate::geometry::Vec3;
use sl_map_editor::{
    Catalog, Change, Content, DoorChange, Look, MapEditor, PlacedKind, Pose, RoomFrame, Round,
    Spawned, Surface,
};

/// How far the tools look.
const REACH: f32 = 100.0;

impl Session {
    pub fn set_map_editor(&mut self, editor: MapEditor) {
        self.map_editor = editor;
    }

    pub fn map_editor(&mut self) -> &mut MapEditor {
        if !self.map_editor.has_facility() {
            let names = |kind: &str| {
                let mut values = self.schema.enum_values(kind);
                values.retain(|(value, _)| *value >= 0);
                values
            };
            let catalog = Catalog {
                items: names("ItemType")
                    .into_iter()
                    .map(|(_, name)| name.to_owned())
                    .collect(),
                roles: names("RoleTypeId")
                    .into_iter()
                    .map(|(role, name)| {
                        let stats = self.spawnpoints.stats(role as i32);
                        let color = stats.and_then(|s| s.role_color).unwrap_or([1.0; 4]);
                        (name.to_owned(), color)
                    })
                    .collect(),
                lockers: self.map_locker_defaults(),
            };
            let rooms = self.room_frames();
            self.map_editor.set_facility(rooms, catalog);
        }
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

    /// Where a living player is and what they look at.
    pub fn editor_look(&self, conn: ConnectionId) -> Option<Look> {
        let state = self.roles.get(&conn).filter(|role| role.is_alive())?;
        let camera = self.camera(conn, state);
        let forward = camera.forward();
        // `ToolGunHandler.RaycastMask`.
        let mask = self
            .physics
            .as_ref()
            .map_or(0, |p| p.layers().mask(&["Default", "Door", "CCTV"]));
        Some(Look {
            origin: camera.position,
            forward,
            position: state.position,
            room: self.rooms.room_at(state.position, self.physics.as_ref()),
            hit: self
                .plugin_raycast(camera.position, forward, REACH, mask)
                .map(|hit| Surface {
                    point: hit.point,
                    normal: hit.normal,
                    distance: hit.distance,
                    toy: self.map_objects.of_group(hit.group).unwrap_or(hit.group),
                    room: self.rooms.room_at(hit.point, self.physics.as_ref()),
                }),
        })
    }

    /// The floor at a position typed into the console.
    pub fn editor_point(&self, point: Vec3) -> Surface {
        Surface {
            point,
            normal: [0.0, 1.0, 0.0],
            distance: 0.0,
            toy: 0,
            room: self.rooms.room_at(point, self.physics.as_ref()),
        }
    }

    /// Players stepping into teleports and triggers, and what schematics do.
    fn run_map_objects(&mut self, server: &mut MirrorServer, now: f64) {
        let players: Vec<_> = self
            .roles
            .iter()
            .filter(|(conn, role)| **conn != super::HOST_CONNECTION && role.is_alive())
            .map(|(conn, role)| (*conn, role.position))
            .collect();
        self.map_editor.run_schematics(&players, now);
        for to in self.map_editor.enter_teleports(&players, now) {
            if self.teleport(to.user, to.position, server, now) {
                self.send_rotation_override(to.user, to.look, server, now);
            }
        }
    }

    /// One tick of the editor: tools, teleports, spawning and removing map objects. Returns console messages.
    pub fn update_map_editor(
        &mut self,
        world: &mut World,
        server: &mut MirrorServer,
        doors: &mut Doors,
        now: f64,
    ) -> Vec<String> {
        self.update_tool_guns(server, now);
        self.run_map_objects(server, now);
        self.move_map_objects(doors, world, server, now);
        for (old, new) in self.take_moved_map_objects() {
            self.map_editor.renumbered(old, new);
        }
        self.fill_map_lockers(world, server, now);
        self.admin_toys.rest(world, now);
        self.admin_toys
            .update_blockers(&self.roles, world, server, now);
        let warhead = self.warhead.as_ref();
        let round = Round {
            started: self.round_started(),
            decontaminating: self
                .decontamination()
                .is_some_and(|d| d.is_decontaminating()),
            warhead: warhead.is_some_and(|w| w.in_progress()),
            detonated: warhead.is_some_and(|w| w.detonated()),
        };
        if self.map_editor.is_idle(round) {
            return Vec::new();
        }
        let work = self.map_editor().work(round, now);
        if !work.remove_toys.is_empty() {
            let (gone, toys): (Vec<u32>, Vec<u32>) = work
                .remove_toys
                .iter()
                .partition(|id| self.map_objects.contains(**id));
            self.destroy_placed_toys(&toys, world, server, now);
            self.destroy_map_objects(&gone, doors, world, server, now);
        }
        for &id in &work.remove_pickups {
            self.plugin_destroy_pickup(id, world, server, now);
        }
        for (id, to) in &work.moves {
            if self.map_objects.contains(*id) {
                self.aim_map_object(*id, *to);
                continue;
            }
            self.set_admin_toy_transform(
                *id,
                Some(to.position),
                Some(to.rotation),
                Some(to.scale),
                world,
                server,
                now,
            );
            if let Some(camera) = self.admin_toys.camera_sync_id(*id) {
                self.scp079_cameras.move_toy(camera, to.position);
                let room = self.rooms.main_coords(to.position, self.physics.as_ref());
                self.admin_toys.set_camera_room(*id, room, world);
            }
        }
        for (id, change) in &work.changes {
            match change {
                Change::Toy(kind, smoothing) => {
                    self.admin_toys.update_placed(
                        *id,
                        kind,
                        *smoothing,
                        world,
                        self.physics.as_mut(),
                    );
                }
                Change::Door(change) if self.map_objects.contains(*id) => match *change {
                    DoorChange::Open(open) => doors.set_open(world, *id, open),
                    DoorChange::Locked(locked) => {
                        doors.change_lock(world, *id, lock::SPECIAL_DOOR_FEATURE, locked);
                    }
                    DoorChange::Permissions(flags) => {
                        doors.set_permissions(*id, Some(flags), None);
                    }
                    DoorChange::RequireAll(all) => doors.set_permissions(*id, None, Some(all)),
                },
                Change::Door(_) => {}
            }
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
                    room: match kind {
                        PlacedKind::Camera { .. } => {
                            self.rooms.main_coords(p.position, self.physics.as_ref())
                        }
                        _ => [0; 3],
                    },
                }),
                _ => None,
            })
            .collect();
        let mut toys = self
            .spawn_placed_toys(&toys, world, server, now)
            .into_iter();
        let mut results = Vec::new();
        for p in work.placements() {
            let pose = Pose {
                position: p.position,
                rotation: p.rotation,
                scale: p.scale,
            };
            results.push(match &p.content {
                Content::Toy(_) => match toys.next() {
                    Some(Ok(id)) => Spawned::Toy(id),
                    Some(Err(e)) => Spawned::Failed(e.to_string()),
                    None => Spawned::Nothing,
                },
                Content::Door(door) => self
                    .spawn_map_door(door, &pose, doors, world, server, now)
                    .map_or_else(Spawned::Failed, Spawned::Toy),
                Content::Tesla(tesla) => self
                    .spawn_map_tesla(tesla, &pose, doors, world, server, now)
                    .map_or_else(Spawned::Failed, Spawned::Toy),
                Content::Generator(generator) => self
                    .spawn_map_generator(generator, &pose, doors, world, server, now)
                    .map_or_else(Spawned::Failed, Spawned::Toy),
                Content::Locker(locker) => self
                    .spawn_map_locker(locker, &pose, doors, world, server, now)
                    .map_or_else(Spawned::Failed, Spawned::Toy),
                Content::Prefab(kind) => self
                    .spawn_map_prefab(*kind, &pose, doors, world, server, now)
                    .map_or_else(Spawned::Failed, Spawned::Toy),
                Content::Workstation { interactable } => self
                    .spawn_map_workstation(*interactable, &pose, doors, world, server, now)
                    .map_or_else(Spawned::Failed, Spawned::Toy),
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
