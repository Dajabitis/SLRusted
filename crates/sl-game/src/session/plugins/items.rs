//! Items, projectiles and hazards that plugins create or change, through the paths of the game's
//! own ones.

use sl_net::ConnectionId;
use sl_net::MirrorServer;
use sl_net::world::World;
use sl_physics::dynamics::Motion;

use crate::firearms::{Change, Details};
use crate::inventory::item;
use crate::pickups::MIN_PHYSICS_WEIGHT;
use crate::players::Players;
use crate::scp330::{Candy, MAX_CANDIES};
use crate::session::{PickupSpawnState, Session};

/// What plugins change about a pickup. Positions and speeds are in the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PickupChange {
    Position([f32; 3]),
    Rotation([f32; 4]),
    Velocity([f32; 3]),
    AngularVelocity([f32; 3]),
    Locked(bool),
    /// It changes how long picking up takes, not how the pickup falls.
    Weight(f32),
    Ammo(u16),
}

/// What plugins do to SCP-018, SCP-2176 and SCP-244 in the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ThrowableChange {
    Owner(ConnectionId),
    /// Added to the speed.
    Push([f32; 3]),
    /// `Rigidbody.AddForce` for one step, in newtons.
    Force([f32; 3]),
    /// Goes off after so many seconds.
    Fuse(f64),
    /// SCP-2176 goes off, SCP-244 breaks.
    Shatter,
}

/// What plugins read of a pickup besides where it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PickupDetails {
    pub velocity: [f32; 3],
    pub angular_velocity: [f32; 3],
    pub weight: f32,
    pub in_use: bool,
    /// 0 for anything but a firearm.
    pub attachments: u32,
    pub room: Option<usize>,
}

const NO_ROTATION: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

/// What plugins read of an item that is no firearm.
#[derive(Clone, Copy, Debug)]
pub enum ItemDetails {
    Radio(crate::item_states::RadioState),
    /// The wear is a `JailbirdWearState`.
    Jailbird {
        charges: i32,
        wear: i32,
        is_charging: bool,
    },
}

impl Session {
    /// `Inventory.ServerRemoveItem`.
    pub fn plugin_remove_item(
        &mut self,
        conn: ConnectionId,
        serial: u16,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        self.inventories.as_mut().is_some_and(|inventories| {
            inventories.remove_item_by_serial(conn, serial, players, world, server, now)
        })
    }

    /// `Scp330Bag.Candies` replaced as a whole.
    pub fn plugin_set_candies(
        &mut self,
        conn: ConnectionId,
        serial: u16,
        candies: &[u8],
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let candies: Option<Vec<Candy>> = candies.iter().map(|&id| Candy::from_id(id)).collect();
        candies
            .filter(|candies| (1..=MAX_CANDIES).contains(&candies.len()))
            .zip(self.inventories.as_mut())
            .is_some_and(|(candies, inventories)| {
                inventories.set_candies(conn, serial, candies, server, now)
            })
    }

    /// `EnergyManagerModule.ServerSetEnergy` of a Micro-HID or the battery of a radio, from 0 to 1.
    /// 1 makes a Jailbird new, as `JailbirdItem.ServerReset` does; it takes nothing else.
    pub fn plugin_set_energy(&mut self, conn: ConnectionId, serial: u16, energy: f32) -> bool {
        self.inventories.as_mut().is_some_and(|inventories| {
            let energy = energy.clamp(0.0, 1.0);
            match inventories.item_by_serial(conn, serial) {
                Some(item::MICRO_HID) => inventories
                    .microhids
                    .instances
                    .get_mut(&serial)
                    .map(|instance| instance.energy = energy)
                    .is_some(),
                Some(item::RADIO) => inventories.set_radio_battery(serial, energy),
                Some(item::JAILBIRD) if energy == 1.0 => {
                    inventories.reset_jailbird(conn, serial);
                    true
                }
                _ => false,
            }
        })
    }

    pub fn plugin_item_details(&self, conn: ConnectionId, serial: u16) -> Option<ItemDetails> {
        let inventories = self.inventories.as_ref()?;
        match inventories.item_by_serial(conn, serial)? {
            item::RADIO => inventories.radio_state(serial).map(ItemDetails::Radio),
            item::JAILBIRD => {
                let jailbird = inventories.jailbirds.get(serial)?;
                Some(ItemDetails::Jailbird {
                    charges: jailbird.total_charges,
                    wear: jailbird.wear_state,
                    is_charging: jailbird.charging,
                })
            }
            _ => None,
        }
    }

    pub fn plugin_firearm_details(&self, conn: ConnectionId, serial: u16) -> Option<Details> {
        let inventories = self.inventories.as_ref()?;
        inventories.item_by_serial(conn, serial)?;
        inventories.firearms.details(serial)
    }

    pub fn plugin_change_firearm(
        &mut self,
        conn: ConnectionId,
        serial: u16,
        change: Change,
    ) -> bool {
        self.inventories
            .as_mut()
            .is_some_and(|inventories| inventories.change_firearm(conn, serial, change))
    }

    /// Attachments of a carried firearm, held or not. The code is made valid first.
    pub fn plugin_change_attachments(
        &mut self,
        conn: ConnectionId,
        serial: u16,
        code: u32,
    ) -> bool {
        self.inventories
            .as_mut()
            .is_some_and(|inventories| inventories.change_attachments(conn, serial, code).is_some())
    }

    /// `AnimatorReloaderModuleBase.ServerTryReload` / `ServerTryUnload` of the held firearm.
    /// Plugins are not asked about it. Whether it has started.
    pub fn plugin_reload(
        &mut self,
        conn: ConnectionId,
        serial: u16,
        unload: bool,
        now: f64,
    ) -> bool {
        let mut context = self.firearm_owner_context(conn, now);
        context.asker = Default::default();
        let Some(inventories) = self.inventories.as_mut() else {
            return false;
        };
        let Some((item_type, reloader)) = inventories
            .current(conn)
            .filter(|&(held, _)| held == serial)
            .and_then(|(_, item)| {
                let template = inventories.firearms.templates.get(item)?;
                Some((item, template.reloader_sync_id()))
            })
        else {
            return false;
        };
        let mut request = mirror_proto::NetworkWriter::new();
        let payload = [reloader, u8::from(unload)];
        crate::firearms::write_autosync(&mut request, serial, item_type, &payload);
        inventories
            .on_autosync_with_context(conn, request.as_bytes(), &context, now)
            .is_ok()
            && inventories
                .firearms
                .details(serial)
                .is_some_and(|gun| if unload { gun.unloading } else { gun.reloading })
    }

    pub fn plugin_pickup_details(&self, id: u32, world: &World) -> Option<PickupDetails> {
        let dynamics = self.physics.as_ref().and_then(|physics| physics.dynamics());
        let motion = self.searches.pickup_motion(id, dynamics);
        let serial = self.searches.pickup_serial(id)?;
        Some(PickupDetails {
            velocity: motion.map_or([0.0; 3], |motion| motion.velocity),
            angular_velocity: motion.map_or([0.0; 3], |motion| motion.angular_velocity),
            weight: self.searches.tracked_pickup_weight(id)?,
            in_use: self.searches.is_searched(id),
            room: world
                .get(id)
                .and_then(|object| self.rooms.room_at(object.position, self.physics.as_ref())),
            attachments: self
                .inventories
                .as_ref()
                .and_then(|inventories| inventories.firearms.attachment_code(serial))
                .unwrap_or(0),
        })
    }

    pub fn plugin_change_pickup(
        &mut self,
        id: u32,
        change: PickupChange,
        world: &mut World,
    ) -> bool {
        match change {
            PickupChange::Locked(locked) => {
                return self.searches.set_info(world, id, Some(locked), None);
            }
            PickupChange::Weight(weight) => {
                return self.searches.set_info(world, id, None, Some(weight));
            }
            PickupChange::Ammo(ammo) => return self.searches.set_saved_ammo(world, id, ammo),
            _ => {}
        }
        let dynamics = self
            .physics
            .as_mut()
            .and_then(sl_physics::PhysicsWorld::dynamics_mut);
        self.searches.change_motion(
            id,
            world,
            &self.waypoints,
            dynamics,
            |motion| match change {
                PickupChange::Position(position) => motion.position = position,
                PickupChange::Rotation(rotation) => motion.rotation = rotation,
                PickupChange::Velocity(velocity) => motion.velocity = velocity,
                PickupChange::AngularVelocity(spin) => motion.angular_velocity = spin,
                PickupChange::Locked(_) | PickupChange::Weight(_) | PickupChange::Ammo(_) => {}
            },
        )
    }

    pub fn plugin_change_pickup_attachments(&mut self, id: u32, code: u32, world: &World) -> bool {
        let Some(code) = self
            .searches
            .pickup_serial(id)
            .zip(self.inventories.as_mut())
            .and_then(|(serial, inventories)| inventories.change_pickup_attachments(serial, code))
        else {
            return false;
        };
        let dynamics = self
            .physics
            .as_mut()
            .and_then(sl_physics::PhysicsWorld::dynamics_mut);
        self.searches
            .update_attachment_body(id, code, world, dynamics);
        true
    }

    /// A thrown projectile that is active already. `fuse` replaces its own time. The motion is
    /// where it starts and how fast. Its net id, or none for what cannot be thrown so.
    #[allow(clippy::too_many_arguments)]
    pub fn plugin_spawn_grenade(
        &mut self,
        owner: ConnectionId,
        item_type: i32,
        motion: Motion,
        fuse: Option<f64>,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Option<u32> {
        // SCP-018, SCP-2176 and the fly-by grenades start with a throw.
        if !matches!(item_type, item::GRENADE_HE | item::GRENADE_FLASH) {
            return None;
        }
        let weight = self.searches.template(item_type).and_then(|(_, w)| *w);
        let (attacker, inventories) = self
            .attacker(owner, players)
            .zip(self.inventories.as_mut())?;
        let serial = inventories.next_serial();
        let is_spawned = self.grenades.spawn(
            owner,
            attacker,
            item_type,
            serial,
            weight,
            motion.position,
            motion.rotation,
            motion.velocity,
            motion.angular_velocity,
            &self.schema,
            &self.waypoints,
            world,
            server,
            now,
            false,
            self.physics.as_mut(),
        );
        let projectile = self.grenades.active.last_mut().filter(|_| is_spawned)?;
        if let Some(fuse) = fuse {
            projectile.end = now + fuse;
        }
        Some(projectile.net_id)
    }

    /// SCP-018 or SCP-2176, dropped or thrown, or a dropped SCP-244.
    #[allow(clippy::too_many_arguments)]
    pub fn plugin_change_throwable(
        &mut self,
        id: u32,
        change: ThrowableChange,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let flying = self.grenades.active.iter().position(|p| p.net_id == id);
        let item_type = match flying {
            Some(index) => self.grenades.active[index].item,
            None => match self.searches.pickup_item(id) {
                Some(item_type) => item_type,
                None => return false,
            },
        };
        let change = match change {
            ThrowableChange::Force(force) => {
                let weight = match flying {
                    Some(index) => self.grenades.active[index].weight(),
                    None => self.searches.tracked_pickup_weight(id),
                };
                let step = self.physics.as_ref().and_then(|p| p.dynamics());
                let Some(step) = step.map(|dynamics| dynamics.fixed_step() as f32) else {
                    return false;
                };
                let mass = weight.unwrap_or_default().max(MIN_PHYSICS_WEIGHT);
                ThrowableChange::Push(crate::geometry::scale(force, step / mass))
            }
            change => change,
        };
        match change {
            ThrowableChange::Owner(conn) => {
                let Some(attacker) = self.attacker(conn, players) else {
                    return false;
                };
                match flying {
                    Some(index) => {
                        let projectile = &mut self.grenades.active[index];
                        (projectile.owner, projectile.attacker) = (conn, attacker);
                    }
                    None => self.searches.set_previous_owner(id, conn, attacker),
                }
                true
            }
            ThrowableChange::Push(push) => match flying {
                Some(index) => {
                    let projectile = &mut self.grenades.active[index];
                    // `Scp018Physics` moves an activated ball, and its rigid body is kinematic.
                    if projectile
                        .scp018
                        .as_ref()
                        .is_some_and(|s| s.activated_at.is_some())
                    {
                        return false;
                    }
                    projectile.velocity = crate::geometry::add(projectile.velocity, push);
                    projectile.resting = false;
                    true
                }
                None => {
                    let dynamics = self.physics.as_mut().and_then(|p| p.dynamics_mut());
                    self.searches
                        .change_motion(id, world, &self.waypoints, dynamics, |motion| {
                            motion.velocity = crate::geometry::add(motion.velocity, push);
                        })
                }
            },
            ThrowableChange::Fuse(fuse) => {
                matches!(item_type, item::SCP018 | item::SCP2176)
                    && self.start_fuse(id, fuse, world, server, now)
            }
            ThrowableChange::Shatter if item_type == item::SCP2176 => {
                self.start_fuse(id, 0.0, world, server, now)
            }
            ThrowableChange::Shatter if crate::scp244::is_jar(item_type) => {
                let Some(serial) = self.searches.break_jar(id, world, server, now) else {
                    return false;
                };
                if let Some(inventories) = &mut self.inventories {
                    inventories.destroy_item_state(serial);
                }
                true
            }
            ThrowableChange::Shatter | ThrowableChange::Force(_) => false,
        }
    }

    /// The puddle of SCP-173.
    pub fn plugin_spawn_tantrum(
        &mut self,
        position: [f32; 3],
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let known = self.tantrum_template.is_some();
        self.spawn_tantrum(position, None, [0.0; 3], world, server, now);
        known
    }

    /// SCP-244 that stands open.
    pub fn plugin_spawn_vase(
        &mut self,
        item_type: i32,
        position: [f32; 3],
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Option<u32> {
        let (_, weight) = self
            .searches
            .template(item_type)
            .filter(|_| crate::scp244::is_jar(item_type))?;
        let pickup = sl_mapgen::pickups::SpawnedPickup {
            item_type,
            position,
            rotation: NO_ROTATION,
            weight: *weight,
            locked: false,
            source: sl_mapgen::pickups::PickupSource::Spawnpoint("SLForge".to_owned()),
            deferred: None,
        };
        self.place_pickup_with_state(&pickup, PickupSpawnState::DeployedJar, world, server, now)
            .ok()
    }
}
