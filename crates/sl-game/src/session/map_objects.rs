//! Doors, tesla gates, generators, lockers, workstations, elevators and prefabs of the map editor: spawned
//! like the facility's own, but at any place and size.

mod elevator;
mod lockers;
mod prefabs;

use std::collections::BTreeMap;

use serde_json::json;
use sl_map_editor::{DoorSpec, GeneratorSpec, Pose, TeslaSpec};
use sl_net::MirrorServer;
use sl_net::world::{NetObject, World};
use sl_physics::PrefabPart;
use sl_physics::math::Affine;
use sl_proto::templates::ObjectTemplate;

use super::Session;
use crate::collision::panel_motion_for;
use crate::doors::{Doors, lock};
use crate::generators;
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

/// `PrefabManager.TeslaGate` and `PrefabManager.Generator`.
const TESLA: &str = "Tesla Gate Rework";
const GENERATOR: &str = "Scp079GeneratorStructure";
/// `PrefabManager.CullingParent`.
const CULLING_PARENT: &str = "CullableParentToy";

/// An object that is moved is spawned again; ProjectMER does so ten times a second while dragging.
const MOVE_INTERVAL: f64 = 0.1;

/// The physics group of what does not move: a door's frame and buttons stay when it opens or
/// breaks.
/// Shares its number band with [`crate::collision::elevator_pit_group`]; net ids are unique.
const FRAME_GROUP: u32 = 0x4000_0000;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Door,
    Tesla,
    Generator,
    Locker,
    Workstation {
        interactable: bool,
    },
    /// A decoration between rooms.
    Clutter,
    /// Solid, and nothing more.
    Structure,
    Phone,
    /// The cabin; its doors are objects of their own.
    Elevator,
    Hazard(prefabs::Hazard),
    CullingParent,
}

#[derive(Debug)]
struct MapObject {
    kind: Kind,
    template: ObjectTemplate,
    /// Where it is going, until [`MOVE_INTERVAL`] has passed.
    next: Option<Pose>,
    moved_at: f64,
}

#[derive(Debug, Default)]
pub(super) struct MapObjects {
    /// Every prefab with one of the names above; a name can have copies clients cannot spawn.
    prefabs: Vec<ObjectTemplate>,
    /// By net id, the order of `NetIdWaypoint`s.
    placed: BTreeMap<u32, MapObject>,
    lockers: lockers::Lockers,
    /// By the net id of the cabin.
    elevators: BTreeMap<u32, elevator::Elevator>,
    hazards: BTreeMap<u32, prefabs::PlacedHazard>,
    /// Old and new net ids of objects that were moved, for the editor.
    moved: Vec<(u32, u32)>,
}

impl MapObjects {
    pub fn load(&mut self, templates: &sl_proto::Templates) {
        let known = |name: &str| {
            name == TESLA
                || name == GENERATOR
                || name == CULLING_PARENT
                || name == elevator::CABIN
                || lockers::Lockers::is_prefab(name)
                || prefabs::is_prefab(name)
                || PREFABS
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

    /// The prefab's own scale, which an object's replaces.
    fn prefab_scale(&self, template: &ObjectTemplate) -> [f32; 3] {
        self.prefabs
            .iter()
            .find(|t| t.asset_id == template.asset_id)
            .map_or([1.0; 3], |t| t.local_scale)
    }

    /// The object a hit collider's group belongs to.
    pub fn of_group(&self, group: u32) -> Option<u32> {
        let id = group & !FRAME_GROUP;
        // An elevator's doors are part of it.
        self.elevator_of(id)
            .or_else(|| self.contains(id).then_some(id))
            .or_else(|| self.lockers.of_group(group))
    }
}

fn collider_key(kind: Kind, template: &ObjectTemplate) -> String {
    match kind {
        Kind::Door => format!("door:{}", template.asset_id),
        Kind::Tesla => format!("tesla:{}", template.asset_id),
        Kind::Generator | Kind::Locker | Kind::Workstation { .. } | Kind::Structure => {
            format!("structure:{}", template.object)
        }
        Kind::Clutter => format!("connector:{}", template.object),
        Kind::Elevator => format!("elevator:{}", template.object),
        Kind::Phone | Kind::Hazard(_) | Kind::CullingParent => {
            format!("prefab:{}", template.asset_id)
        }
    }
}

/// Where a prefab's extracted colliders go. Their poses include the prefab's own scale.
fn collider_root(pose: &Pose, prefab_scale: [f32; 3]) -> Affine {
    Affine::from_pose(pose.position, pose.rotation)
        .then(&Affine::scaling(pose.scale))
        .then(&Affine::scaling(prefab_scale.map(f32::recip)))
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
    /// The prefab of this name that clients can spawn, which is the one with colliders.
    fn map_prefab(&self, kind: Kind, name: &str) -> Result<ObjectTemplate, String> {
        let colliders = self.admin_toys.colliders();
        self.map_objects
            .prefabs
            .iter()
            .filter(|t| t.object == name)
            .find(|t| {
                // These have no colliders, and one prefab each.
                matches!(kind, Kind::Hazard(_) | Kind::CullingParent)
                    || colliders.is_some_and(|c| c.prefabs.contains_key(&collider_key(kind, t)))
            })
            .cloned()
            .ok_or_else(|| {
                format!(
                    "{name} needs a colliders.json extracted with the current tools/asset-extract"
                )
            })
    }

    /// `SerializableTeslaGate.SpawnOrUpdateObject`.
    pub(super) fn spawn_map_tesla(
        &mut self,
        spec: &TeslaSpec,
        pose: &Pose,
        doors: &mut Doors,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Result<u32, String> {
        let pose = checked(pose).ok_or("a tesla gate has an unusable position or scale")?;
        let mut template = self.map_prefab(Kind::Tesla, TESLA)?;
        let gate = template
            .behaviour_index("TeslaGate")
            .ok_or("the tesla gate prefab has no TeslaGate")?;
        let settings = &mut template.behaviours[gate].settings;
        for (key, value) in [
            ("sizeOfTrigger", spec.trigger_range),
            ("distanceToIdle", spec.idle_range),
            ("windupTime", spec.windup_time),
            ("cooldownTime", spec.cooldown_time),
        ] {
            if value >= 0.0 {
                settings.insert(key.to_owned(), json!(value));
            }
        }
        let object = instantiate(&template);
        let id = self.spawn_map_object(
            Kind::Tesla,
            template,
            object,
            &pose,
            doors,
            world,
            server,
            now,
        );
        Ok(id)
    }

    /// `SchematicBlockData.CreateCullingParent`.
    pub(super) fn spawn_culling_parent(
        &mut self,
        position: [f32; 3],
        size: [f32; 3],
        doors: &mut Doors,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Result<u32, String> {
        let pose = Pose {
            position,
            rotation: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0; 3],
        };
        let pose = checked(&pose)
            .filter(|_| size.iter().all(|v| v.is_finite()))
            .ok_or("a culling parent has an unusable position or size")?;
        let mut template = self.map_prefab(Kind::CullingParent, CULLING_PARENT)?;
        for (name, value) in [("BoundsPosition", position), ("BoundsSize", size)] {
            let behaviour = &mut template.behaviours[0];
            let index = behaviour
                .sync_var_index(name)
                .ok_or_else(|| format!("the culling parent has no {name}"))?;
            let bytes = value.iter().flat_map(|v| v.to_le_bytes()).collect();
            behaviour.state.sync_vars.set(index, bytes);
        }
        let object = instantiate(&template);
        let kind = Kind::CullingParent;
        Ok(self.spawn_map_object(kind, template, object, &pose, doors, world, server, now))
    }

    /// `SerializableGenerator.SetupGenerator`.
    pub(super) fn spawn_map_generator(
        &mut self,
        spec: &GeneratorSpec,
        pose: &Pose,
        doors: &mut Doors,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Result<u32, String> {
        let pose = checked(pose).ok_or("a generator has an unusable position or scale")?;
        let mut template = self.map_prefab(Kind::Generator, GENERATOR)?;
        let main = template
            .behaviour_index(generators::SCRIPT)
            .ok_or("the generator prefab has no Scp079Generator")?;
        let behaviour = &mut template.behaviours[main];
        behaviour
            .settings
            .insert("_requiredPermission".to_owned(), json!(spec.permissions));
        let var = |name: &str| {
            behaviour
                .sync_var_index(name)
                .ok_or_else(|| format!("the generator has no {name}"))
        };
        let flags_index = var(generators::FLAGS)?;
        let time_index = var(generators::SYNC_TIME)?;
        let activation_index = var(generators::TOTAL_ACTIVATION)?;
        let deactivation_index = var(generators::TOTAL_DEACTIVATION)?;
        // The remaining time is synchronized as whole seconds in an `Int16`, and the progress
        // is divided by both times.
        let seconds = |time: f32| time.clamp(0.01, f32::from(i16::MAX));
        let activation = seconds(spec.activation_time);
        let vars = &mut behaviour.state.sync_vars;
        let mut flags = vars.get(flags_index).first().copied().unwrap_or(0);
        for (flag, set) in [
            (generators::OPEN, spec.open),
            (generators::UNLOCKED, spec.unlocked),
            (generators::ENGAGED, spec.engaged),
            (generators::ACTIVATING, spec.activating),
        ] {
            flags = if set { flags | flag } else { flags & !flag };
        }
        vars.set(flags_index, vec![flags]);
        vars.set(time_index, (activation as i16).to_le_bytes().to_vec());
        vars.set(activation_index, activation.to_le_bytes().to_vec());
        vars.set(
            deactivation_index,
            seconds(spec.deactivation_time).to_le_bytes().to_vec(),
        );
        let object = instantiate(&template);
        let id = self.spawn_map_object(
            Kind::Generator,
            template,
            object,
            &pose,
            doors,
            world,
            server,
            now,
        );
        Ok(id)
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_map_object(
        &mut self,
        kind: Kind,
        template: ObjectTemplate,
        mut object: NetObject,
        pose: &Pose,
        doors: &mut Doors,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> u32 {
        object.position = pose.position;
        object.rotation = pose.rotation;
        object.scale = pose.scale;
        let net_id = world.spawn(server, object, None, now);
        self.map_objects.placed.insert(
            net_id,
            MapObject {
                kind,
                template,
                next: None,
                moved_at: now,
            },
        );
        self.settle_map_object(net_id, None, pose, doors, now);
        net_id
    }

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
        let mut template = self.map_prefab(Kind::Door, name)?;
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
        let net_id = self.spawn_map_object(
            Kind::Door,
            template,
            object,
            &pose,
            doors,
            world,
            server,
            now,
        );
        self.anchor_map_doors(world);
        Ok(net_id)
    }

    /// Puts what the server itself keeps of an object at its pose. One that was moved had another
    /// net id before.
    fn settle_map_object(
        &mut self,
        net_id: u32,
        old_id: Option<u32>,
        pose: &Pose,
        doors: &mut Doors,
        now: f64,
    ) {
        let Some(placed) = self.map_objects.placed.get_mut(&net_id) else {
            return;
        };
        placed.template.local_scale = pose.scale;
        let (kind, template) = (placed.kind, placed.template.clone());
        let prefab_scale = self.map_objects.prefab_scale(&template);
        // The points of what is used are relative to the object, without its scale.
        let scaled = || {
            let mut scaled = template.clone();
            for collider in &mut scaled.colliders {
                collider.point = std::array::from_fn(|i| collider.point[i] * pose.scale[i]);
            }
            scaled
        };
        let room = self.rooms.room_at(pose.position, self.physics.as_ref());
        match kind {
            Kind::Door => self.settle_map_door(net_id, &template, pose, room, doors),
            Kind::Tesla => {
                // Clients build it anew, so its burst and its idling start over.
                if let Err(e) = self
                    .teslas
                    .add_from_template(net_id, &template, pose.position)
                {
                    log::warn!("tesla gate {net_id}: {e}");
                }
            }
            Kind::Generator => {
                let scaled = scaled();
                if let Some(old_id) = old_id {
                    self.generators
                        .move_to(old_id, net_id, &scaled, pose.position, pose.rotation);
                } else if !self
                    .generators
                    .add(net_id, &scaled, pose.position, pose.rotation, now)
                {
                    log::warn!("generator {net_id} is incomplete in identities.json");
                }
            }
            // Its contents need more than a pose: see `settle_map_locker`.
            Kind::Locker
            | Kind::Clutter
            | Kind::Structure
            | Kind::CullingParent
            | Kind::Elevator => {}
            Kind::Phone => self.settle_map_phone(net_id, old_id, &scaled(), pose),
            Kind::Hazard(hazard) => {
                let placed = prefabs::PlacedHazard::new(hazard, *pose);
                self.map_objects.hazards.insert(net_id, placed);
            }
            Kind::Workstation { interactable } => {
                if interactable
                    && !self
                        .workstations
                        .add(net_id, &scaled(), pose.position, pose.rotation)
                {
                    log::warn!("workstation {net_id} is incomplete in identities.json");
                }
            }
        }
        let (Some(physics), Some(file)) = (self.physics.as_mut(), self.admin_toys.colliders())
        else {
            return;
        };
        let layer = |name: &str| file.layers.iter().position(|l| l == name);
        let moving = [layer("Door"), layer("Glass")];
        let motions = (kind == Kind::Door)
            .then(|| doors.panel_motions_of(net_id))
            .flatten();
        // A cabin moves on, so its colliders are placed around its own origin.
        let moves = kind == Kind::Elevator;
        let root = if moves {
            collider_root(
                &Pose {
                    position: [0.0; 3],
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    ..*pose
                },
                prefab_scale,
            )
        } else {
            collider_root(pose, prefab_scale)
        };
        physics.set_group_enabled(net_id, true);
        physics.set_group_trigger(net_id, false);
        physics.add_prefab_body(
            file,
            &collider_key(kind, &template),
            net_id,
            room.map_or(0, |room| room as u32 + 1),
            &root,
            |collider| {
                if kind == Kind::Elevator && collider.path == elevator::CABIN_LEAVES {
                    return None;
                }
                let (motions, _) = panel_motion_for(motions.as_ref(), &collider.path);
                let layer = Some(usize::from(collider.layer));
                let moves = !motions.is_empty() || moving.contains(&layer);
                Some(PrefabPart {
                    group: if moves { net_id } else { FRAME_GROUP | net_id },
                    motions,
                    ..PrefabPart::default()
                })
            },
        );
        if moves {
            physics.set_body_pose(net_id, pose.position, pose.rotation);
        }
        if kind == Kind::Door {
            physics.register_body_panels(net_id);
        }
    }

    fn settle_map_door(
        &mut self,
        net_id: u32,
        template: &ObjectTemplate,
        pose: &Pose,
        room: Option<usize>,
        doors: &mut Doors,
    ) {
        doors.add(net_id, template, pose.position, pose.rotation);
        self.warhead_panels.add_blast_door(net_id, template);
        let Some(room) = room else { return };
        doors.set_room(net_id, room);
        let name = self.rooms.room_name(room);
        if let Some(name) = name.and_then(|name| {
            self.schema
                .enum_name("MapGeneration.RoomName", i64::from(name))
        }) {
            doors.set_room_name(net_id, name);
        }
    }

    /// `NetIdWaypoint.Update`: the placed doors that anchor positions, after the facility's.
    fn anchor_map_doors(&mut self, world: &World) {
        let positions = self
            .map_objects
            .placed
            .iter()
            .filter(|(_, door)| door.template.net_id_waypoint)
            .filter_map(|(id, _)| Some(world.get(*id)?.position))
            .collect();
        self.waypoints.set_added_net_ids(positions);
    }

    pub(super) fn aim_map_object(&mut self, net_id: u32, pose: Pose) {
        if let Some(door) = self.map_objects.placed.get_mut(&net_id) {
            door.next = Some(pose);
        }
    }

    /// Moves the objects whose turn it is.
    pub(super) fn move_map_objects(
        &mut self,
        doors: &mut Doors,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let due: Vec<_> = self
            .map_objects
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
            self.reset_map_object(id, world, server, now);
            let kind = self.map_objects.placed.get(&id).map(|o| o.kind);
            if let Some(object) = world.get_mut(id) {
                if let Some(Kind::Hazard(hazard)) = kind {
                    self.sync_map_hazard(hazard, pose.position, object);
                }
                object.position = pose.position;
                object.rotation = pose.rotation;
                object.scale = pose.scale;
            }
            let Some(new_id) = world.respawn(server, id, now) else {
                continue;
            };
            if let Some(object) = self.map_objects.placed.remove(&id) {
                match object.kind {
                    Kind::Door => self.forget_map_door(id, doors),
                    Kind::Tesla => self.teslas.remove(id),
                    Kind::Workstation { .. } => self.workstations.remove(id),
                    Kind::Locker => self.lockers.remove(id),
                    // It goes on under its new id.
                    Kind::Generator | Kind::Phone => {}
                    Kind::Hazard(_) => {
                        self.map_objects.hazards.remove(&id);
                    }
                    // The editor makes an elevator anew instead.
                    Kind::Clutter | Kind::Structure | Kind::CullingParent | Kind::Elevator => {}
                }
                self.map_objects.placed.insert(new_id, object);
                self.map_objects.renumber_stop(id, new_id);
            }
            self.remove_map_body(id);
            self.settle_map_object(new_id, Some(id), &pose, doors, now);
            doors.add_airlock(world, new_id);
            self.moved_map_locker(id, new_id, &pose, now);
            self.map_objects.moved.push((id, new_id));
        }
        self.anchor_map_doors(world);
    }

    /// The old and new net ids of the objects moved since the last call.
    pub(super) fn take_moved_map_objects(&mut self) -> Vec<(u32, u32)> {
        std::mem::take(&mut self.map_objects.moved)
    }

    fn forget_map_door(&mut self, id: u32, doors: &mut Doors) {
        doors.remove(id);
        self.warhead_panels.remove_blast_door(id);
        self.door_states.remove(&id);
        self.pry_gates.retain(|(gate, _), _| *gate != id);
    }

    fn remove_map_body(&mut self, id: u32) {
        if let Some(physics) = self.physics.as_mut() {
            physics.remove_body(id);
            physics.set_group_enabled(id, true);
            physics.set_group_trigger(id, false);
        }
    }

    pub(super) fn destroy_map_objects(
        &mut self,
        ids: &[u32],
        doors: &mut Doors,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let mut first_anchor = None;
        for &id in ids {
            let Some(door) = self.map_objects.placed.remove(&id) else {
                continue;
            };
            if door.template.net_id_waypoint {
                first_anchor = Some(first_anchor.map_or(id, |first: u32| first.min(id)));
            }
            match door.kind {
                Kind::Door => self.forget_map_door(id, doors),
                Kind::Tesla => self.teslas.remove(id),
                Kind::Locker => self.remove_map_locker(id, world, server, now),
                Kind::Workstation { .. } => self.workstations.remove(id),
                Kind::Phone => self.remove_phone(id),
                Kind::Hazard(_) => {
                    self.map_objects.hazards.remove(&id);
                }
                Kind::Elevator => self.forget_map_elevator(id, doors, world, server, now),
                Kind::Clutter | Kind::Structure | Kind::CullingParent => {}
                Kind::Generator => {
                    self.generators.remove(id);
                    let (engaged, _) = self.generators.engaged_count();
                    if let Some(recontainer) = &mut self.scp079_recontainer {
                        recontainer.generator_removed(engaged);
                    }
                }
            }
            self.remove_map_body(id);
            world.destroy(server, id, now);
        }
        let Some(first) = first_anchor else { return };
        self.anchor_map_doors(world);
        // Clients number the anchors again only when one appears: without this, those who saw
        // the removed door would disagree with the server about every later one.
        let later = self
            .map_objects
            .placed
            .range_mut(first..)
            .rfind(|(_, door)| door.template.net_id_waypoint);
        if let Some((id, door)) = later
            && let Some(object) = world.get(*id)
        {
            door.next.get_or_insert(Pose {
                position: object.position,
                rotation: object.rotation,
                scale: object.scale,
            });
            door.moved_at = f64::NEG_INFINITY;
        }
    }
}
