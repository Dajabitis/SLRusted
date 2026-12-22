//! Doors of the map editor: spawned like the facility's own, but at any place and size.

use std::collections::BTreeMap;

use sl_map_editor::{DoorSpec, Pose};
use sl_net::MirrorServer;
use sl_net::world::World;
use sl_physics::PanelMotion;
use sl_physics::math::Affine;
use sl_proto::templates::ObjectTemplate;

use super::Session;
use crate::collision::panel_motion_for;
use crate::doors::{Doors, lock};
use crate::objects::instantiate;

/// `PrefabManager.GetDoorPrefab` by ProjectMER's `DoorType`: the plain door, and the one with a
/// keycard reader it uses once permissions are required.
const PREFABS: [(&str, Option<&str>); 12] = [
    ("LCZ BreakableDoor", Some("Keycard BreakableDoor")),
    ("HCZ BreakableDoor", None),
    ("EZ BreakableDoor", Some("EZ Keycard BreakableDoor")),
    ("HCZ BulkDoor", None),
    (
        "Spawnable Unsecured Pryable GateDoor",
        Some("Keycard Pryable GateDoor"),
    ),
    ("SZ Exterior Double Door", None),
    ("SZ Exterior Single door", None),
    ("SZ Interior Single door", None),
    ("GarageDoor_White Variant", None),
    ("GarageDoor_White_Tall", None),
    ("GarageDoor_Yellow", None),
    ("Prison BreakableDoor", None),
];

/// A door that is moved is spawned again; ProjectMER does so ten times a second while dragging.
const MOVE_INTERVAL: f64 = 0.1;

/// The physics group of a door's frame and buttons, which stay when the door opens or breaks.
/// Shares its number band with [`crate::collision::elevator_pit_group`]; net ids are unique.
const FRAME_GROUP: u32 = 0x4000_0000;

#[derive(Debug)]
struct MapDoor {
    template: ObjectTemplate,
    /// Where it is going, until [`MOVE_INTERVAL`] has passed.
    next: Option<Pose>,
    moved_at: f64,
}

#[derive(Debug, Default)]
pub(super) struct MapDoors {
    /// Every prefab with one of the names in [`PREFABS`]; a name can have copies clients
    /// cannot spawn.
    prefabs: Vec<ObjectTemplate>,
    /// By net id, the order of `NetIdWaypoint`s.
    placed: BTreeMap<u32, MapDoor>,
}

impl MapDoors {
    pub fn load(&mut self, templates: &sl_proto::Templates) {
        let known = |name: &str| {
            PREFABS
                .iter()
                .any(|(plain, keycard)| *plain == name || *keycard == Some(name))
        };
        self.prefabs = templates
            .prefabs
            .values()
            .filter(|t| known(&t.object))
            .cloned()
            .collect();
    }

    pub fn contains(&self, net_id: u32) -> bool {
        self.placed.contains_key(&net_id)
    }

    /// The door a hit collider's group belongs to.
    pub fn of_group(&self, group: u32) -> Option<u32> {
        let id = group & !FRAME_GROUP;
        self.contains(id).then_some(id)
    }
}

fn collider_key(template: &ObjectTemplate) -> String {
    format!("door:{}", template.asset_id)
}

/// A zero axis is a legal Unity scale but has no invertible collider transform.
fn checked(pose: &Pose) -> Option<Pose> {
    let bounded = pose
        .position
        .iter()
        .chain(&pose.scale)
        .all(|v| v.is_finite() && v.abs() <= 100_000.0);
    let turn: f32 = pose.rotation.iter().map(|v| v * v).sum();
    (bounded && (turn - 1.0).abs() <= 0.001).then(|| Pose {
        scale: pose.scale.map(|v| {
            if v.abs() < 1e-4 {
                1e-4f32.copysign(v)
            } else {
                v
            }
        }),
        ..*pose
    })
}

impl Session {
    /// `SerializableDoor.SpawnOrUpdateObject`.
    pub(super) fn spawn_map_door(
        &mut self,
        spec: &DoorSpec,
        pose: &Pose,
        doors: &mut Doors,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Result<u32, String> {
        let pose = checked(pose).ok_or("a door has an unusable position or scale")?;
        let (plain, keycard) = usize::try_from(spec.kind)
            .ok()
            .and_then(|kind| PREFABS.get(kind))
            .ok_or("unknown door type")?;
        let name = keycard.filter(|_| spec.permissions != 0).unwrap_or(plain);
        let colliders = self.admin_toys.colliders();
        let mut template = self
            .map_doors
            .prefabs
            .iter()
            .filter(|t| t.object == name)
            .find(|t| colliders.is_some_and(|c| c.prefabs.contains_key(&collider_key(t))))
            .cloned()
            .ok_or("doors need a colliders.json extracted with the current tools/asset-extract")?;
        if template.net_id_waypoint && !self.waypoints.can_add_net_id() {
            return Err("no more doors of this type fit: every position anchor is used".into());
        }
        let main = template
            .behaviours
            .iter()
            .position(|b| b.door.is_some() && !b.path.contains('/'))
            .ok_or_else(|| format!("{name} has no door"))?;
        let behaviour = &mut template.behaviours[main];
        if let Some(door) = &mut behaviour.door {
            door.permissions = spec.permissions;
            door.require_all = spec.require_all;
        }
        let var = |name: &str| {
            behaviour
                .sync_var_index(name)
                .ok_or_else(|| format!("the door has no {name}"))
        };
        let (target, locks, id) = (var("TargetState")?, var("ActiveLocks")?, var("DoorId")?);
        let reason = if spec.locked {
            lock::SPECIAL_DOOR_FEATURE
        } else {
            0
        };
        let vars = &mut behaviour.state.sync_vars;
        vars.set(locks, reason.to_le_bytes().to_vec());
        vars.set(id, vec![doors.next_door_id()]);
        // The prefab's colliders are those of a closed door, so the server's own starts closed
        // and opens at once.
        vars.set(target, vec![0]);
        let mut object = instantiate(&template);
        object.components[main]
            .state_mut()
            .sync_vars
            .set(target, vec![u8::from(spec.open)]);
        object.position = pose.position;
        object.rotation = pose.rotation;
        object.scale = pose.scale;
        let net_id = world.spawn(server, object, None, now);
        self.map_doors.placed.insert(
            net_id,
            MapDoor {
                template,
                next: None,
                moved_at: now,
            },
        );
        self.settle_map_door(net_id, &pose, doors);
        self.anchor_map_doors(world);
        Ok(net_id)
    }

    /// Puts what the server itself keeps of a door at its pose.
    fn settle_map_door(&mut self, net_id: u32, pose: &Pose, doors: &mut Doors) {
        let Some(door) = self.map_doors.placed.get_mut(&net_id) else {
            return;
        };
        let prefab_scale = self
            .map_doors
            .prefabs
            .iter()
            .find(|t| t.asset_id == door.template.asset_id)
            .map_or([1.0; 3], |t| t.local_scale);
        door.template.local_scale = pose.scale;
        doors.remove(net_id);
        doors.add(net_id, &door.template, pose.position, pose.rotation);
        self.door_states.remove(&net_id);
        let room = self.rooms.room_at(pose.position, self.physics.as_ref());
        if let Some(room) = room {
            doors.set_room(net_id, room);
            let name = self.rooms.room_name(room);
            if let Some(name) = name.and_then(|name| {
                self.schema
                    .enum_name("MapGeneration.RoomName", i64::from(name))
            }) {
                doors.set_room_name(net_id, name);
            }
        }
        let (Some(physics), Some(file)) = (self.physics.as_mut(), self.admin_toys.colliders())
        else {
            return;
        };
        let layer = |name: &str| file.layers.iter().position(|l| l == name);
        let moving = [layer("Door"), layer("Glass")];
        let motions = doors.panel_motions_of(net_id);
        // The extracted poses include the prefab's own scale, which the object's replaces.
        let root = Affine::from_pose(pose.position, pose.rotation)
            .then(&Affine::scaling(pose.scale))
            .then(&Affine::scaling(prefab_scale.map(f32::recip)));
        physics.set_group_enabled(net_id, true);
        physics.set_group_trigger(net_id, false);
        physics.add_prefab_body(
            file,
            &collider_key(&door.template),
            net_id,
            room.map_or(0, |room| room as u32 + 1),
            &root,
            |collider| -> (u32, Vec<PanelMotion>) {
                let (motion, _) = panel_motion_for(motions.as_ref(), &collider.path);
                let layer = Some(usize::from(collider.layer));
                if !motion.is_empty() || moving.contains(&layer) {
                    (net_id, motion)
                } else {
                    (FRAME_GROUP | net_id, motion)
                }
            },
        );
        physics.register_body_panels(net_id);
    }

    /// `NetIdWaypoint.Update`: the placed doors that anchor positions, after the facility's.
    fn anchor_map_doors(&mut self, world: &World) {
        let positions = self
            .map_doors
            .placed
            .iter()
            .filter(|(_, door)| door.template.net_id_waypoint)
            .filter_map(|(id, _)| Some(world.get(*id)?.position))
            .collect();
        self.waypoints.set_added_net_ids(positions);
    }

    pub(super) fn aim_map_door(&mut self, net_id: u32, pose: Pose) {
        if let Some(door) = self.map_doors.placed.get_mut(&net_id) {
            door.next = Some(pose);
        }
    }

    /// Moves the doors whose turn it is.
    pub(super) fn move_map_doors(
        &mut self,
        doors: &mut Doors,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let due: Vec<_> = self
            .map_doors
            .placed
            .iter_mut()
            .filter(|(_, door)| now - door.moved_at >= MOVE_INTERVAL)
            .filter_map(|(id, door)| {
                let pose = checked(&door.next.take()?)?;
                door.moved_at = now;
                Some((*id, pose))
            })
            .collect();
        if due.is_empty() {
            return;
        }
        for (id, pose) in due {
            if let Some(object) = world.get_mut(id) {
                object.position = pose.position;
                object.rotation = pose.rotation;
                object.scale = pose.scale;
            }
            world.respawn(server, id, now);
            self.settle_map_door(id, &pose, doors);
        }
        self.anchor_map_doors(world);
    }

    pub(super) fn destroy_map_doors(
        &mut self,
        ids: &[u32],
        doors: &mut Doors,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let mut first_anchor = None;
        for &id in ids {
            let Some(door) = self.map_doors.placed.remove(&id) else {
                continue;
            };
            if door.template.net_id_waypoint {
                first_anchor = Some(first_anchor.map_or(id, |first: u32| first.min(id)));
            }
            doors.remove(id);
            self.door_states.remove(&id);
            self.pry_gates.retain(|(gate, _), _| *gate != id);
            if let Some(physics) = self.physics.as_mut() {
                physics.remove_body(id);
                physics.set_group_enabled(id, true);
                physics.set_group_trigger(id, false);
            }
            world.destroy(server, id, now);
        }
        let Some(first) = first_anchor else { return };
        self.anchor_map_doors(world);
        // Clients number the anchors again only when one appears: without this, those who saw
        // the removed door would disagree with the server about every later one.
        let later = self
            .map_doors
            .placed
            .range(first..)
            .rfind(|(_, door)| door.template.net_id_waypoint)
            .map(|(id, _)| *id);
        if let Some(id) = later {
            world.respawn(server, id, now);
        }
    }
}
