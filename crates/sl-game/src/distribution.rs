//! The distributors' objects in the round: structures (`StructureDistributor`: lockers, SCP
//! pedestals, wall medkits, generators, workstations), locker contents (`Locker
//! .ServerFillChambers`) and floor items (`ItemDistributor`). What a spawnpoint holds back for a
//! named door (`TriggerDoorName`) is spawned when that door first opens
//! (`SpawnablesDistributorBase.SpawnForDoor`).

use std::collections::HashMap;

use sl_mapgen::pickups::{Deferral, LockerRef, PickupSource, SpawnedPickup};
use sl_mapgen::{Facility, MapGenData, SpawnedStructure};
use sl_net::MirrorServer;
use sl_net::world::{HOST_CONNECTION, World};
use sl_proto::{Schema, Templates};

use crate::map::set_structure_pose;
use crate::objects::instantiate;
use crate::session::Session;

/// Something waiting for a named door.
enum Waiting {
    Pickup(SpawnedPickup),
    Structure(usize),
}

/// What was spawned, for the log.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Spawned {
    pub structures: usize,
    pub lockers: usize,
    pub pickups: usize,
    pub waiting: usize,
}

/// The round's distributed objects that are not spawned yet.
pub struct Distribution {
    structures: Vec<SpawnedStructure>,
    /// Locker contents by locker, until the locker is spawned.
    contents: HashMap<LockerRef, Vec<SpawnedPickup>>,
    /// Door net id -> its `DoorNametagExtension` name.
    door_names: HashMap<u32, String>,
    waiting: HashMap<String, Vec<Waiting>>,
    /// Errors to log (missing templates...).
    pub warnings: Vec<String>,
}

/// Net ids of the named doors: room doors by the nametag's path in the room, connector doors by
/// their prefab instance (`owners`: (prefab instance, identity path) -> net id).
pub fn door_names(
    data: &MapGenData,
    facility: &Facility,
    owners: &HashMap<(usize, String), u32>,
) -> HashMap<u32, String> {
    let mut names = HashMap::new();
    for (i, room) in facility.rooms.iter().enumerate() {
        for tag in &data.room(&room.room).door_nametags {
            if !tag.active || tag.nametag.is_empty() {
                continue;
            }
            // The nametag sits on the door's identity or below it.
            let door = owners
                .iter()
                .filter(|((instance, path), _)| {
                    *instance == i
                        && (tag.path == *path || tag.path.starts_with(&format!("{path}/")))
                })
                .max_by_key(|((_, path), _)| path.len())
                .map(|(_, id)| *id);
            if let Some(door) = door {
                names.insert(door, tag.nametag.clone());
            }
        }
    }
    for (i, connector) in facility.connectors.iter().enumerate() {
        let Some(tag) = &connector.nametag else {
            continue;
        };
        let instance = facility.rooms.len() + i;
        for ((owner, _), id) in owners {
            if *owner == instance {
                names.insert(*id, tag.clone());
            }
        }
    }
    names
}

impl Distribution {
    pub fn new(
        structures: Vec<SpawnedStructure>,
        locker_contents: Vec<SpawnedPickup>,
        door_names: HashMap<u32, String>,
    ) -> Self {
        let mut contents: HashMap<LockerRef, Vec<SpawnedPickup>> = HashMap::new();
        for p in locker_contents {
            if let PickupSource::Locker { locker, .. } = p.source {
                contents.entry(locker).or_default().push(p);
            }
        }
        Self {
            structures,
            contents,
            door_names,
            waiting: HashMap::new(),
            warnings: Vec::new(),
        }
    }

    /// Registers the lockers built into rooms (already spawned with their room) and fills them.
    #[allow(clippy::too_many_arguments)]
    pub fn add_room_lockers(
        &mut self,
        data: &MapGenData,
        facility: &Facility,
        templates: &Templates,
        owners: &HashMap<(usize, String), u32>,
        session: &mut Session,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Spawned {
        let mut spawned = Spawned::default();
        for (i, room) in facility.rooms.iter().enumerate() {
            for (j, l) in data.room(&room.room).lockers.iter().enumerate() {
                if !l.active {
                    continue;
                }
                let reference = LockerRef::Room { room: i, locker: j };
                let (Some(&net_id), Some(template)) = (
                    owners.get(&(i, l.path.clone())),
                    templates.nested.get(&(room.prefab.clone(), l.path.clone())),
                ) else {
                    self.warnings
                        .push(format!("locker {} is not a spawned object", l.path));
                    continue;
                };
                let position = crate::geometry::add(
                    room.position,
                    crate::geometry::rotate(room.rotation, l.local_position),
                );
                let rotation = crate::geometry::multiply(room.rotation, l.local_rotation);
                if !session.lockers_mut().add(
                    net_id,
                    reference,
                    &l.locker,
                    template,
                    position,
                    rotation,
                    &crate::lockers::LockerPanelSet::room_instance(&room.room, &l.path, i),
                ) {
                    self.warnings
                        .push(format!("locker {} has no Locker component", l.path));
                    continue;
                }
                if let Some(door) = &l.locker.hid_door
                    && let Some(&door) = owners.get(&(i, door.clone()))
                {
                    session.lockers_mut().set_hid_door(net_id, door);
                }
                spawned.lockers += 1;
                spawned.pickups += self.fill(reference, session, world, server, now);
            }
        }
        spawned
    }

    /// Spawns the structures (or holds them back for their door), then the floor items.
    #[allow(clippy::too_many_arguments)]
    pub fn spawn(
        &mut self,
        data: &MapGenData,
        schema: &Schema,
        templates: &Templates,
        floor: Vec<SpawnedPickup>,
        session: &mut Session,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Spawned {
        let mut spawned = Spawned::default();
        for index in 0..self.structures.len() {
            match self.structures[index].deferred_until_door.clone() {
                Some(door) => {
                    self.waiting
                        .entry(door)
                        .or_default()
                        .push(Waiting::Structure(index));
                    spawned.waiting += 1;
                }
                None => {
                    spawned.add(self.spawn_structure(
                        index, data, schema, templates, session, world, server, now,
                    ))
                }
            }
        }
        for pickup in floor {
            match &pickup.deferred {
                Some(Deferral::Door(door)) => {
                    self.waiting
                        .entry(door.clone())
                        .or_default()
                        .push(Waiting::Pickup(pickup));
                    spawned.waiting += 1;
                }
                _ => match session.place_pickup(&pickup, world, server, now) {
                    Ok(_) => spawned.pickups += 1,
                    Err(e) => self.warnings.push(e),
                },
            }
        }
        spawned
    }

    /// `SpawnForDoor`: a named door opened; what waited for it is spawned (once).
    #[allow(clippy::too_many_arguments)]
    pub fn on_door_opened(
        &mut self,
        door: u32,
        data: &MapGenData,
        schema: &Schema,
        templates: &Templates,
        session: &mut Session,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Spawned {
        let mut spawned = Spawned::default();
        let Some(waiting) = self
            .door_names
            .get(&door)
            .and_then(|name| self.waiting.remove(name))
        else {
            return spawned;
        };
        for w in waiting {
            match w {
                Waiting::Pickup(p) => match session.place_pickup(&p, world, server, now) {
                    Ok(_) => spawned.pickups += 1,
                    Err(e) => self.warnings.push(e),
                },
                Waiting::Structure(index) => {
                    spawned.add(self.spawn_structure(
                        index, data, schema, templates, session, world, server, now,
                    ))
                }
            }
        }
        spawned
    }

    /// `SpawnStructure`: the prefab at its spawnpoint; a locker is registered and filled.
    #[allow(clippy::too_many_arguments)]
    fn spawn_structure(
        &mut self,
        index: usize,
        data: &MapGenData,
        schema: &Schema,
        templates: &Templates,
        session: &mut Session,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Spawned {
        let mut spawned = Spawned::default();
        let s = &self.structures[index];
        let Some(template) = s.asset_id.and_then(|a| templates.prefabs.get(&a)) else {
            self.warnings
                .push(format!("no template for structure {}", s.prefab));
            return spawned;
        };
        let mut object = instantiate(template);
        object.position = s.position;
        object.rotation = s.rotation;
        if let Err(e) = set_structure_pose(schema, template, &mut object, s.position, s.rotation) {
            self.warnings.push(format!("structure {}: {e}", s.prefab));
            return spawned;
        }
        let (position, rotation) = (s.position, s.rotation);
        let net_id = world.spawn(server, object, None, now);
        session.register_facility_object(net_id, template, position, rotation, None, world);
        session.add_generator(net_id, template, position, rotation, now);
        spawned.structures += 1;
        if let Some(locker) = &data.structures.templates[s.template].locker {
            let reference = LockerRef::Structure(index);
            if session.lockers_mut().add(
                net_id,
                reference,
                locker,
                template,
                position,
                rotation,
                &crate::lockers::LockerPanelSet::structure_instance(&s.prefab, index),
            ) {
                spawned.lockers += 1;
                spawned.pickups += self.fill(reference, session, world, server, now);
            }
        }
        spawned
    }

    /// Places a spawned locker's contents: locked in their chambers, or held back until the
    /// chamber first opens. Returns the pickups spawned.
    fn fill(
        &mut self,
        reference: LockerRef,
        session: &mut Session,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> usize {
        let mut count = 0;
        for p in self.contents.remove(&reference).unwrap_or_default() {
            let PickupSource::Locker { chamber, .. } = p.source else {
                continue;
            };
            if p.deferred == Some(Deferral::ChamberOpening) {
                session.lockers_mut().hold_back(reference, chamber, p);
                continue;
            }
            match session.place_pickup(&p, world, server, now) {
                Ok(id) => {
                    session.lockers_mut().add_content(reference, chamber, id);
                    // `MicroHIDPedestal.ServerFillChambers`: the client must know this serial
                    // before the pickup is taken so its first equip plays the pickup sound.
                    if p.item_type == crate::inventory::item::MICRO_HID
                        && session.lockers().is_micro_hid_pedestal(reference)
                        && let Some(serial) = session.searches.pickup_serial(id)
                    {
                        let inv = session.inventories_mut().expect("inventories are set");
                        let effects = inv.microhids.register_pickup_serial(serial);
                        inv.push_effects(
                            HOST_CONNECTION,
                            serial,
                            crate::inventory::item::MICRO_HID,
                            effects,
                        );
                    }
                    count += 1;
                }
                Err(e) => self.warnings.push(e),
            }
        }
        count
    }
}

impl Spawned {
    fn add(&mut self, other: Spawned) {
        self.structures += other.structures;
        self.lockers += other.lockers;
        self.pickups += other.pickups;
        self.waiting += other.waiting;
    }
}
