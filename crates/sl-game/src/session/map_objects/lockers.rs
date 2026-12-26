//! Lockers and workstations of the map editor. A locker that is moved closes and is filled
//! again once it stands still.

use std::collections::BTreeMap;

use serde_json::json;
use sl_map_editor::{LOCKER_TYPES, LockerChamber, LockerLoot, LockerSpec, Pose};
use sl_mapgen::MapGenData;
use sl_mapgen::data::{LocalTransform, LockerData, LockerLootData};
use sl_mapgen::pickups::{Deferral, LockerInstance, LockerRef, PickupSource};
use sl_net::MirrorServer;
use sl_net::world::World;
use sl_physics::PrefabPart;
use sl_physics::math::Affine;
use sl_world::ItemTemplate;

use super::{FRAME_GROUP, Kind, Session, checked, collider_key};
use crate::doors::Doors;
use crate::lockers::{LockerAnimations, LockerPanel, matching_motions};
use crate::objects::{instantiate, set_sync_var};
use crate::session::workstations;

/// `PrefabManager`'s lockers, by ProjectMER's `LockerType`.
const PREFABS: [&str; 17] = [
    "Scp500PedestalStructure Variant",
    "LargeGunLockerStructure",
    "RifleRackStructure",
    "MiscLocker",
    "RegularMedkitStructure",
    "AdrenalineMedkitStructure",
    "Scp018PedestalStructure Variant",
    "Scp207PedestalStructure Variant",
    "Scp244PedestalStructure Variant",
    "Scp268PedestalStructure Variant",
    "Scp1853PedestalStructure Variant",
    "Scp2176PedestalStructure Variant",
    "Scp1576PedestalStructure Variant",
    "AntiScp207PedestalStructure Variant",
    "Scp1344PedestalStructure Variant",
    "Experimental Weapon Locker",
    "Scp1509PedestalStructure Variant",
];
pub(super) const WORKSTATION: &str = "Spawnable Work Station Structure";

/// `WorkstationStatus` has no such value: the client shows no screen and nobody can start it.
const UNUSABLE: u8 = 4;

/// How long a moved locker stands still before it is filled again.
const REFILL_DELAY: f64 = 0.5;

const _: () = assert!(PREFABS.len() == LOCKER_TYPES.len());

/// The game's lockers, for maps to change.
#[derive(Debug, Default)]
pub(super) struct Lockers {
    /// By [`PREFABS`] index: the prefab clients can spawn and what it holds.
    types: BTreeMap<usize, (u32, LockerData)>,
    /// The staff's lockers, which maps place as a `Prefab`, by the prefab's name.
    personnel: BTreeMap<String, LockerData>,
    animations: LockerAnimations,
    items: BTreeMap<i32, ItemTemplate>,
    placed: BTreeMap<u32, Placed>,
}

#[derive(Debug)]
struct Placed {
    data: LockerData,
    /// Chambers that start open.
    open: Vec<usize>,
    panels: Vec<LockerPanel>,
    fill_at: Option<f64>,
}

impl Placed {
    /// The collision groups of the flaps, each a body of its own.
    fn groups(&self) -> Vec<u32> {
        let mut groups: Vec<_> = self.panels.iter().map(|p| p.group).collect();
        groups.sort_unstable();
        groups.dedup();
        groups
    }
}

impl Lockers {
    pub fn is_prefab(name: &str) -> bool {
        name == WORKSTATION || PREFABS.contains(&name)
    }

    pub fn personnel(&self, prefab: &str) -> Option<LockerData> {
        self.personnel.get(prefab).cloned()
    }

    /// The locker a flap belongs to.
    pub fn of_group(&self, group: u32) -> Option<u32> {
        let mut placed = self.placed.iter();
        placed
            .find(|(_, locker)| locker.panels.iter().any(|p| p.group == group))
            .map(|(id, _)| *id)
    }
}

/// The transforms of a chamber are relative to the locker, whose scale stretches them.
fn scaled(data: &LockerData, scale: [f32; 3]) -> LockerData {
    let mut data = data.clone();
    let stretch = |at: &mut LocalTransform| {
        at.local_position = std::array::from_fn(|i| at.local_position[i] * scale[i]);
    };
    for chamber in &mut data.chambers {
        chamber.spawnpoint.iter_mut().for_each(stretch);
        chamber.spawnpoints.iter_mut().for_each(stretch);
        for special in &mut chamber.spawnpoint_overrides {
            stretch(&mut special.spawnpoint);
        }
    }
    data
}

impl Session {
    /// What the map editor needs to place lockers.
    pub fn set_map_lockers(
        &mut self,
        mapgen: &MapGenData,
        animations: LockerAnimations,
        items: &sl_mapgen::pickups::AvailableItems,
    ) {
        let lockers = &mut self.map_objects.lockers;
        lockers.types = PREFABS
            .iter()
            .enumerate()
            .filter_map(|(kind, name)| {
                let mut templates = mapgen.structures.templates.iter();
                let found = templates.find(|t| t.prefab == *name)?;
                Some((kind, (found.asset_id?, found.locker.clone()?)))
            })
            .collect();
        lockers.personnel = mapgen
            .structures
            .templates
            .iter()
            .filter_map(|t| Some((t.prefab.clone(), t.locker.clone()?)))
            .filter(|(_, data)| data.is_personnel())
            .collect();
        lockers.animations = animations;
        lockers.items = items
            .iter()
            .map(|(id, item)| (*id, (*item).clone()))
            .collect();
    }

    /// `SerializableLocker.SetDefaultSettings`, for the editor's commands.
    pub(in crate::session) fn map_locker_defaults(&self) -> Vec<LockerSpec> {
        let item = |id: i32| {
            self.schema
                .enum_name("ItemType", i64::from(id))
                .map_or_else(|| id.to_string(), str::to_owned)
        };
        let types = self.map_objects.lockers.types.iter();
        types
            .map(|(kind, (_, data))| LockerSpec {
                kind: *kind as i32,
                loot: Some(
                    data.loot
                        .iter()
                        .map(|l| {
                            LockerLoot::new(
                                item(l.item),
                                l.remaining_uses,
                                l.probability_points,
                                l.min_per_chamber,
                                l.max_per_chamber,
                            )
                        })
                        .collect(),
                ),
                chambers: Some(
                    data.chambers
                        .iter()
                        .map(|c| LockerChamber {
                            items: c.acceptable_items.iter().map(|id| item(*id)).collect(),
                            open: false,
                            permissions: c.required_permissions as u16,
                        })
                        .collect(),
                ),
            })
            .collect()
    }

    fn map_item(&self, name: &str) -> Result<i32, String> {
        name.parse()
            .ok()
            .or_else(|| {
                let value = self.schema.enum_value("ItemType", name)?;
                i32::try_from(value).ok()
            })
            .ok_or_else(|| format!("a locker has an unknown item {name}"))
    }

    fn map_locker_data(
        &self,
        default: &LockerData,
        spec: &LockerSpec,
    ) -> Result<LockerData, String> {
        let mut data = default.clone();
        // ProjectMER fills the experimental weapon locker like any other, without the limits
        // it shares with the facility's.
        data.script = "MapGeneration.Distributors.Locker".to_owned();
        data.global_limits.clear();
        if let Some(loot) = &spec.loot {
            data.loot = loot
                .iter()
                .map(|l| {
                    Ok(LockerLootData {
                        item: self.map_item(&l.item)?,
                        remaining_uses: l.uses,
                        max_per_chamber: l.max,
                        probability_points: l.points,
                        min_per_chamber: l.min,
                    })
                })
                .collect::<Result<_, String>>()?;
        }
        for (chamber, set) in data.chambers.iter_mut().zip(spec.chambers.iter().flatten()) {
            chamber.required_permissions = i64::from(set.permissions);
            chamber.acceptable_items = set
                .items
                .iter()
                .map(|name| self.map_item(name))
                .collect::<Result<_, _>>()?;
        }
        Ok(data)
    }

    /// `SerializableLocker.SpawnOrUpdateObject`.
    pub(in crate::session) fn spawn_map_locker(
        &mut self,
        spec: &LockerSpec,
        pose: &Pose,
        doors: &mut Doors,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Result<u32, String> {
        let pose = checked(pose).ok_or("a locker has an unusable position or scale")?;
        let (asset_id, default) = usize::try_from(spec.kind)
            .ok()
            .and_then(|kind| self.map_objects.lockers.types.get(&kind))
            .ok_or("this type of locker is not in world/mapgen.json")?;
        let data = self.map_locker_data(default, spec)?;
        let template = self
            .map_objects
            .prefabs
            .iter()
            .find(|t| t.asset_id == *asset_id)
            .cloned()
            .ok_or("this type of locker is not in world/identities.json")?;
        let chambers = spec.chambers.iter().flatten().enumerate();
        let open = chambers.filter(|(_, c)| c.open).map(|(i, _)| i).collect();
        let object = instantiate(&template);
        let id = self.spawn_map_object(
            Kind::Locker,
            template,
            object,
            &pose,
            doors,
            world,
            server,
            now,
        );
        self.set_up_map_locker(id, data, open, &pose, now);
        Ok(id)
    }

    /// Makes a spawned object a locker that can be opened.
    pub(super) fn set_up_map_locker(
        &mut self,
        id: u32,
        data: LockerData,
        open: Vec<usize>,
        pose: &Pose,
        now: f64,
    ) {
        self.map_objects.lockers.placed.insert(
            id,
            Placed {
                data,
                open,
                panels: Vec::new(),
                fill_at: Some(now),
            },
        );
        self.settle_map_locker(id, pose);
    }

    /// `SerializableWorkstation.SpawnOrUpdateObject`.
    pub(in crate::session) fn spawn_map_workstation(
        &mut self,
        interactable: bool,
        pose: &Pose,
        doors: &mut Doors,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Result<u32, String> {
        let pose = checked(pose).ok_or("a workstation has an unusable position or scale")?;
        let kind = Kind::Workstation { interactable };
        let template = self.map_prefab(kind, WORKSTATION)?;
        let mut object = instantiate(&template);
        if !interactable {
            self.set_workstation_status(&template, &mut object, UNUSABLE)?;
        }
        let id = self.spawn_map_object(kind, template, object, &pose, doors, world, server, now);
        Ok(id)
    }

    fn set_workstation_status(
        &self,
        template: &sl_proto::ObjectTemplate,
        object: &mut sl_net::world::NetObject,
        status: u8,
    ) -> Result<(), String> {
        let script = workstations::SCRIPT;
        set_sync_var(
            &self.schema,
            template,
            object,
            script,
            "Status",
            json!(status),
        )
        .map(|_| ())
        .map_err(|e| e.to_string())
    }

    /// Registers a locker at its pose, closed and empty.
    fn settle_map_locker(&mut self, id: u32, pose: &Pose) {
        let lockers = &mut self.map_objects.lockers;
        let (Some(object), Some(placed)) = (
            self.map_objects.placed.get(&id),
            lockers.placed.get_mut(&id),
        ) else {
            return;
        };
        let root =
            Affine::from_pose(pose.position, pose.rotation).then(&Affine::scaling(pose.scale));
        let (instance, panels) = self.lockers.place(
            id,
            &object.template.object,
            &placed.data,
            &root,
            pose.rotation,
            &lockers.animations,
        );
        placed.panels = panels;
        let reference = LockerRef::Placed(id);
        if !self.lockers.add(
            id,
            reference,
            &placed.data,
            &object.template,
            pose.position,
            pose.rotation,
            &instance,
        ) {
            log::warn!("locker {id} is incomplete in identities.json");
        }
    }

    /// Takes out what is in a locker and the bodies of its flaps.
    fn empty_map_locker(
        &mut self,
        id: u32,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        for (_, _, content) in self.lockers.chambers(id) {
            for pickup in content {
                self.plugin_destroy_pickup(pickup, world, server, now);
            }
        }
        self.locker_waypoints.retain(|(locker, _), _| *locker != id);
        let waypoints = &mut self.waypoints;
        self.locker_waypoint_ids.retain(|(locker, _), waypoint| {
            let keep = *locker != id;
            if !keep {
                waypoints.release_locker_frame(*waypoint);
            }
            keep
        });
        let Some(placed) = self.map_objects.lockers.placed.get(&id) else {
            return;
        };
        for group in placed.groups() {
            self.locker_states.remove(&group);
            if let Some(physics) = self.physics.as_mut() {
                physics.remove_body(group);
            }
        }
    }

    /// Before a moved object is spawned again at its new place.
    pub(super) fn reset_map_object(
        &mut self,
        id: u32,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let Some((kind, template)) = self
            .map_objects
            .placed
            .get(&id)
            .map(|object| (object.kind, object.template.clone()))
        else {
            return;
        };
        match kind {
            Kind::Locker => {
                self.empty_map_locker(id, world, server, now);
                if let Some(object) = world.get_mut(id) {
                    for (component, behaviour) in
                        object.components.iter_mut().zip(&template.behaviours)
                    {
                        component.state_mut().sync_vars = behaviour.state.sync_vars.clone();
                    }
                }
            }
            Kind::Workstation { interactable: true } => {
                if let Some(object) = world.get_mut(id)
                    && let Err(e) = self.set_workstation_status(&template, object, 0)
                {
                    log::warn!("workstation {id}: {e}");
                }
            }
            _ => {}
        }
    }

    /// After a locker was spawned again at its new place.
    pub(super) fn moved_map_locker(&mut self, old_id: u32, id: u32, pose: &Pose, now: f64) {
        if let Some(mut placed) = self.map_objects.lockers.placed.remove(&old_id) {
            placed.fill_at = Some(now + REFILL_DELAY);
            self.map_objects.lockers.placed.insert(id, placed);
            self.settle_map_locker(id, pose);
        }
    }

    pub(super) fn remove_map_locker(
        &mut self,
        id: u32,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        self.empty_map_locker(id, world, server, now);
        self.lockers.remove(id);
        self.map_objects.lockers.placed.remove(&id);
    }

    /// Fills the lockers whose turn it is and opens the chambers that start open.
    pub(in crate::session) fn fill_map_lockers(
        &mut self,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let placed = self.map_objects.lockers.placed.iter_mut();
        let due: Vec<_> = placed
            .filter_map(|(id, locker)| {
                locker.fill_at.take_if(|at| *at <= now)?;
                Some(*id)
            })
            .collect();
        for id in due {
            self.fill_map_locker(id, world, server, now);
        }
    }

    fn fill_map_locker(&mut self, id: u32, world: &mut World, server: &mut MirrorServer, now: f64) {
        self.split_map_locker_body(id, world);
        let lockers = &self.map_objects.lockers;
        let (Some(object), Some(placed)) = (world.get(id), lockers.placed.get(&id)) else {
            return;
        };
        let data = scaled(&placed.data, object.scale);
        let open = placed.open.clone();
        let reference = LockerRef::Placed(id);
        let contents = sl_mapgen::fill_lockers(
            &[LockerInstance {
                reference,
                data: &data,
                position: object.position,
                rotation: object.rotation,
            }],
            &lockers.items.iter().map(|(id, item)| (*id, item)).collect(),
            &mut sl_mapgen::DotNetRandom::new(rand::random()),
        );
        for pickup in contents {
            let PickupSource::Locker { chamber, .. } = pickup.source else {
                continue;
            };
            if pickup.deferred == Some(Deferral::ChamberOpening) {
                self.lockers.hold_back(reference, chamber, pickup);
                continue;
            }
            match self.place_pickup(&pickup, world, server, now) {
                Ok(pickup) => self.lockers.add_content(reference, chamber, pickup),
                Err(e) => log::warn!("locker {id}: {e}"),
            }
        }
        for chamber in open {
            let result = self.lockers.toggle(world, id, chamber, now);
            self.locker_toggled(id, &result, world, server, now);
        }
    }

    /// Gives each flap a body of its own, so that it can move.
    fn split_map_locker_body(&mut self, id: u32, world: &World) {
        let (Some(physics), Some(file)) = (self.physics.as_mut(), self.admin_toys.colliders())
        else {
            return;
        };
        let (Some(object), Some(locker), Some(placed)) = (
            world.get(id),
            self.map_objects.placed.get(&id),
            self.map_objects.lockers.placed.get(&id),
        ) else {
            return;
        };
        if placed.panels.is_empty() {
            return;
        }
        let pose = Pose {
            position: object.position,
            rotation: object.rotation,
            scale: object.scale,
        };
        let root = super::collider_root(&pose, self.map_objects.prefab_scale(&locker.template));
        let room = self.rooms.room_at(pose.position, Some(&*physics));
        let owner = room.map_or(0, |room| room as u32 + 1);
        let key = collider_key(Kind::Locker, &locker.template);
        let panels: Vec<_> = placed.panels.iter().collect();
        physics.add_prefab_body(file, &key, id, owner, &root, |collider| {
            matching_motions(&panels, &collider.path)
                .is_none()
                .then(|| PrefabPart {
                    group: FRAME_GROUP | id,
                    ..PrefabPart::default()
                })
        });
        for group in placed.groups() {
            physics.add_prefab_body(file, &key, group, owner, &root, |collider| {
                let (panel, motions, center) = matching_motions(&panels, &collider.path)?;
                (panel.group == group).then_some(PrefabPart {
                    group,
                    motions,
                    center,
                })
            });
            physics.register_body_panels(group);
        }
    }
}
