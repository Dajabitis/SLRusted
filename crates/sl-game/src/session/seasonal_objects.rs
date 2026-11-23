//! `Session` integration for the holiday NetworkBehaviours: the `HolidaySpawner` roll at round
//! setup spawns the SCP-956 pinata and the SCP-559 cake; every frame the pinata's AI and the
//! cake's appear/hide cycle run, and a cake interaction takes a slice.
//!
//! None of this exists in a stock 14.2.9 round (`ActiveHoliday = None`); the server owner opts
//! in with `gameplay.active_holiday`.

use std::collections::HashMap;

use rand::Rng;
use sl_net::world::World;
use sl_net::{ConnectionId, MirrorServer, server::RELIABLE};
use sl_proto::{ObjectTemplate, Templates};

use super::{Log, Session};
use crate::damage::Outcome;
use crate::effects::Effect as Status;
use crate::geometry::{Vec3, add, length, normalized, rotate, scale, sqr_distance, sub};
use crate::inventory::item;
use crate::players::Players;
use crate::roles::is_human;
use crate::scp559::{self, Cake, CakeParams, CakeSpot};
use crate::scp956::{self, Pinata, PinataParams, TargetView};
use crate::seasonal::{self, SeasonalData};

/// A `Scp559Spawnpoint` placed in the generated map.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PlacedCakeSpot {
    pub room: usize,
    pub spot: CakeSpot,
}

/// The seasonal objects' runtime state.
#[derive(Default)]
pub(crate) struct SeasonalObjects {
    pub pinata: Option<Pinata>,
    pub cake: Option<Cake>,
    /// Every placed `Scp559Spawnpoint` with the room it belongs to.
    pub cake_spots: Vec<PlacedCakeSpot>,
    pub params: Option<PinataParams>,
    pub cake_params: Option<CakeParams>,
    /// The spawnable chances persist across rounds (`HolidaySpawnable.CurrentSpawnChance`).
    pub chances: HashMap<String, f32>,
}

/// A breakable door of the map, as `Scp956Pinata.TryGetSpawnPos` walks them: the
/// `DoorVariant` pose (position, forward, right) and its zone.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PinataDoor {
    pub position: Vec3,
    pub forward: Vec3,
    pub right: Vec3,
    pub zone: i32,
}

impl Session {
    /// The extracted `data/world/seasonal.json` (spawnables and room spawnpoints).
    pub fn set_seasonal_data(&mut self, data: SeasonalData) {
        self.seasonal = data;
    }

    pub fn seasonal(&self) -> &SeasonalData {
        &self.seasonal
    }

    /// `HolidaySpawner.Start`: rolls the spawnables for the active holiday and spawns their
    /// objects. Returns the objects spawned, for the startup log.
    pub fn spawn_holiday_objects(
        &mut self,
        seed: i32,
        templates: &Templates,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Vec<String> {
        let active = self.config.active_holiday;
        if active == seasonal::holiday::NONE {
            return Vec::new();
        }
        let decisions = seasonal::roll_spawnables(
            &self.seasonal,
            active,
            seed,
            &mut self.seasonal_objects.chances,
        );
        let mut spawned = Vec::new();
        for decision in decisions {
            for object in decision.objects {
                let Some(template) = seasonal_template(&object, templates) else {
                    continue;
                };
                let result = if template.behaviour_index(scp956::SCRIPT).is_some() {
                    self.spawn_pinata(&template, world, server, now)
                } else if template.behaviour_index(scp559::SCRIPT).is_some() {
                    self.spawn_cake(&template, world, server, now)
                } else {
                    Err("no seasonal behaviour".to_owned())
                };
                match result {
                    Ok(()) => spawned.push(object),
                    Err(error) => eprintln!("holiday object {object}: {error}"),
                }
            }
        }
        spawned
    }

    fn spawn_pinata(
        &mut self,
        template: &ObjectTemplate,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Result<(), String> {
        let params = PinataParams::from_template(template)
            .ok_or("Scp956Pinata settings missing; regenerate identities.json")?;
        let pinata = Pinata::spawn(template, world, server, now).ok_or("pinata spawn failed")?;
        self.seasonal_objects.params = Some(params);
        self.seasonal_objects.pinata = Some(pinata);
        Ok(())
    }

    fn spawn_cake(
        &mut self,
        template: &ObjectTemplate,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Result<(), String> {
        let params = CakeParams::from_template(template)
            .ok_or("Scp559Cake settings missing; regenerate identities.json")?;
        let cake = Cake::spawn(template, world, server, now).ok_or("cake spawn failed")?;
        self.seasonal_objects.cake_params = Some(params);
        self.seasonal_objects.cake = Some(cake);
        Ok(())
    }

    /// Places the `Scp559Spawnpoint`s of the holiday room variants once the map exists.
    pub fn place_cake_spawnpoints(&mut self) {
        if self.config.active_holiday == seasonal::holiday::NONE {
            return;
        }
        let rooms: Vec<(usize, Vec3, [f32; 4], String)> = self
            .rooms
            .all_positions()
            .filter_map(|(room, position)| {
                let rotation = self.rooms.room_rotation(room)?;
                let prefab = self.rooms.room_prefab(room)?.to_owned();
                Some((room, position, rotation, prefab))
            })
            .collect();
        let mut spots = Vec::new();
        for (room, position, rotation, prefab) in rooms {
            let Some(list) = self.seasonal.spawnpoints.get(&prefab) else {
                continue;
            };
            for point in list.iter().filter(|p| p.kind == "scp559") {
                spots.push(PlacedCakeSpot {
                    room,
                    spot: CakeSpot {
                        position: add(position, rotate(rotation, point.local_position)),
                        hide_pedestal: point.hide_pedestal,
                    },
                });
            }
        }
        self.seasonal_objects.cake_spots = spots;
    }

    pub fn pinata_net_id(&self) -> Option<u32> {
        self.seasonal_objects.pinata.as_ref().map(|p| p.net_id)
    }

    pub fn cake_net_id(&self) -> Option<u32> {
        self.seasonal_objects.cake.as_ref().map(|c| c.net_id)
    }

    /// Whether a `CmdServerInteract` targets the SCP-559 cake.
    pub fn cake_handles(&self, net_id: u32) -> bool {
        self.seasonal_objects.cake.as_ref().map(|c| c.net_id) == Some(net_id)
    }

    /// The appeared cake's world position (`Scp559Cake.position`), for the reach check.
    pub fn cake_position(&self) -> Option<Vec3> {
        self.seasonal_objects
            .cake
            .as_ref()
            .filter(|c| c.is_spawned)
            .map(|c| c.position)
    }

    /// A placed `Scp559Spawnpoint` (tests place players where the cake can appear).
    pub fn first_cake_spot(&self) -> Option<Vec3> {
        self.seasonal_objects
            .cake_spots
            .first()
            .map(|s| s.spot.position)
    }

    /// How many slices the current cake has (`Scp559Cake._remainingSlices`), for tests.
    pub fn cake_slices(&self) -> Option<u8> {
        self.seasonal_objects
            .cake
            .as_ref()
            .filter(|c| c.is_spawned)
            .map(|c| c.remaining_slices)
    }

    /// Whether a player carries an item of `item_type` (tests and the pinata's candy check).
    pub fn has_item(&self, conn: ConnectionId, item_type: i32) -> bool {
        self.inventories
            .as_ref()
            .is_some_and(|inv| inv.has_item(conn, item_type))
    }

    /// `Scp559Cake.ServerInteract`: a human within reach takes a slice and gains
    /// `Scp559Effect`.
    pub fn interact_cake(
        &mut self,
        conn: ConnectionId,
        players: &Players,
        world: &mut World,
    ) -> bool {
        let Some(role) = self.roles.get(&conn).copied() else {
            return true;
        };
        if !is_human(role.role) || !self.can_interact(conn) {
            return true;
        }
        let affected = self
            .effects
            .active(conn, Status::Scp559Effect, self.simulation_now);
        let Some(mut cake) = self.seasonal_objects.cake.take() else {
            return true;
        };
        let in_reach =
            scp559::within_reach(&cake, role.position, crate::doors::MAX_DISTANCE.powi(2));
        let action = if in_reach {
            cake.interact(role.role, affected)
        } else {
            None
        };
        if let Some(action) = action {
            apply_cake_action(&mut cake, &self.schema, world, action);
            self.effects.enable_until_disabled(
                conn,
                Status::Scp559Effect,
                self.simulation_now,
                players,
                world,
            );
        }
        self.seasonal_objects.cake = Some(cake);
        true
    }

    /// The frame update of the pinata AI and the cake cycle.
    pub(super) fn update_seasonal_objects(
        &mut self,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
        dt: f32,
    ) -> Vec<Log> {
        if self.config.active_holiday == seasonal::holiday::NONE {
            return Vec::new();
        }
        let mut logs = self.update_pinata(players, world, server, now, dt);
        self.update_cake(players, world, now, dt);
        logs.shrink_to_fit();
        logs
    }

    /// `Scp559Cake.UpdateServer` for this frame.
    fn update_cake(&mut self, players: &Players, world: &mut World, now: f64, dt: f32) {
        let (Some(params), Some(mut cake)) = (
            self.seasonal_objects.cake_params,
            self.seasonal_objects.cake.take(),
        ) else {
            return;
        };
        let humans: Vec<(usize, bool)> = self
            .order
            .iter()
            .filter_map(|&conn| {
                let role = self.roles.get(&conn)?;
                if !is_human(role.role) || !role.is_alive() {
                    return None;
                }
                let room = self.rooms.room_at(role.position, self.physics.as_ref())?;
                let affected = self
                    .effects
                    .active(conn, Status::Scp559Effect, self.simulation_now);
                Some((room, affected))
            })
            .collect();
        let spots: Vec<(usize, CakeSpot)> = self
            .seasonal_objects
            .cake_spots
            .iter()
            .map(|s| (s.room, s.spot))
            .collect();
        let checker_mask = self.physics.as_ref().and_then(|p| {
            let layers = &p.layers;
            let pickup = layers.index("Pickup")?;
            let mut mask = layers.colliding_with(pickup);
            if let Some(hitbox) = layers.index("Hitbox") {
                mask |= layers.colliding_with(hitbox);
            }
            Some(mask)
        });
        let free = |position: Vec3, radius: f32| {
            self.physics.as_ref().is_none_or(|physics| {
                checker_mask
                    .is_none_or(|mask| physics.overlap_sphere(position, radius, mask).is_empty())
            })
        };
        let round_length = self
            .started_at
            .map_or(0.0, |started| (now - started).max(0.0));
        let round_started = self.round_started();
        let mut rng = rand::thread_rng();
        let actions = cake.update(&params, dt, round_started, round_length, || {
            scp559::pick_spawnpoint(&humans, &spots, params.cake_radius, free, &mut rng)
        });
        for action in actions {
            apply_cake_action(&mut cake, &self.schema, world, action);
        }
        self.seasonal_objects.cake = Some(cake);
        let _ = players;
    }

    /// `Scp956Pinata.UpdateAi` for this frame.
    fn update_pinata(
        &mut self,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
        dt: f32,
    ) -> Vec<Log> {
        let (Some(params), Some(mut pinata)) = (
            self.seasonal_objects.params,
            self.seasonal_objects.pinata.take(),
        ) else {
            return Vec::new();
        };
        let mut targets = Vec::new();
        let mut target_rooms: Vec<(usize, i32, bool)> = Vec::new();
        for &conn in &self.order {
            let Some(role) = self.roles.get(&conn).copied() else {
                continue;
            };
            if !is_human(role.role) || !role.is_alive() {
                continue;
            }
            let child = self
                .effects
                .active(conn, Status::Scp559Effect, self.simulation_now);
            let candy = self
                .inventories
                .as_ref()
                .is_some_and(|inv| inv.has_item(conn, item::SCP330));
            let reason = if child {
                scp956::effect_reason::CHILD
            } else if candy {
                scp956::effect_reason::HAS_CANDY
            } else {
                scp956::effect_reason::NONE
            };
            let eligible = if reason == scp956::effect_reason::NONE {
                false
            } else {
                sqr_distance(role.position, pinata.sync_pos)
                    <= params.targetting_range * params.targetting_range
                    && !self.waypoints.inside_elevator(role.position)
                    && self.capsule_clear(
                        pinata.sync_pos,
                        role.position,
                        params.targetting_thickness,
                    )
            };
            if let Some(room) = self.rooms.room_at(role.position, self.physics.as_ref()) {
                target_rooms.push((room, self.rooms.room_zone(room), eligible));
            }
            targets.push(TargetView {
                conn,
                position: role.position,
                reason,
                eligible,
            });
        }
        // TryDespawn's visibility check against every living first person player.
        let pinata_pos = pinata.sync_pos;
        let others: Vec<Vec3> = self
            .order
            .iter()
            .filter_map(|&conn| {
                let role = self.roles.get(&conn)?;
                role.is_alive().then_some(role.position)
            })
            .collect();
        let seen_from = |session: &Session, position: Vec3, thickness: f32| {
            others
                .iter()
                .any(|&p| session.capsule_clear(position, p, thickness))
        };
        let doors = self.pinata_doors.clone();
        let mut rng = rand::thread_rng();
        let zone = target_rooms
            .iter()
            .filter(|(_, zone, eligible)| *eligible && params.spawnable_zones.contains(zone))
            .fold(HashMap::<i32, i32>::new(), |mut counts, (_, zone, _)| {
                *counts.entry(*zone).or_insert(0) += 1;
                counts
            })
            .into_iter()
            .max_by_key(|(zone, count)| (*count, *zone))
            .map(|(zone, _)| zone);
        let mut logs = Vec::new();
        {
            let visibility =
                |position: Vec3| seen_from(self, position, params.targetting_thickness);
            let physics = self.physics.as_ref();
            let mut spawn_rng = rand::thread_rng();
            let spawn_position = || -> Option<Vec3> {
                let zone = zone?;
                pinata_spawn_position(physics, &doors, zone, &params, &visibility, &mut spawn_rng)
            };
            let actions =
                pinata.update(&params, &targets, dt, visibility, spawn_position, &mut rng);
            for action in actions {
                logs.extend(self.run_pinata_action(&pinata, action, players, world, server, now));
            }
        }
        let _ = pinata_pos;
        self.seasonal_objects.pinata = Some(pinata);
        logs
    }

    #[allow(clippy::too_many_arguments)]
    fn run_pinata_action(
        &mut self,
        pinata: &Pinata,
        action: scp956::Action,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Vec<Log> {
        match action {
            scp956::Action::SyncVar(name, value) => {
                pinata.apply_sync(&self.schema, world, name, value);
                Vec::new()
            }
            scp956::Action::Target { conn, intensity } => {
                if intensity == 0 {
                    self.effects
                        .disable(conn, Status::Scp956Target, players, world);
                } else {
                    self.effects.set_state(
                        conn,
                        Status::Scp956Target,
                        intensity,
                        0.0,
                        self.simulation_now,
                        players,
                        world,
                    );
                }
                Vec::new()
            }
            scp956::Action::AttackRpc => {
                world.send_rpc(server, pinata.attack_rpc(), true, RELIABLE, now);
                Vec::new()
            }
            scp956::Action::Kill { victim, direction } => {
                let handler = Pinata::kill_handler(direction);
                let (outcome, _) =
                    self.deal_damage(victim, handler, None, players, world, server, now);
                if outcome == Outcome::Death {
                    self.scatter_pinata_candies(victim, direction, world, server, now);
                    vec![format!("connection {victim} was killed by SCP-956")]
                } else {
                    Vec::new()
                }
            }
        }
    }

    /// `Scp956DamageHandler.ApplyDamage`: 20 candy pickups thrown out from the corpse.
    fn scatter_pinata_candies(
        &mut self,
        victim: ConnectionId,
        direction: Vec3,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let Some(position) = self.roles.get(&victim).map(|r| r.position) else {
            return;
        };
        let mut rng = rand::thread_rng();
        let (candies, velocity) = scp956::scatter_candies(direction, &mut rng);
        for candy in candies {
            let pickup = sl_mapgen::pickups::SpawnedPickup {
                item_type: item::SCP330,
                position,
                rotation: [0.0, 0.0, 0.0, 1.0],
                weight: None,
                locked: false,
                source: sl_mapgen::pickups::PickupSource::Spawnpoint("scp956".to_owned()),
                deferred: None,
            };
            let Ok(net_id) = self.place_pickup_with_state(
                &pickup,
                super::PickupSpawnState::Candy(candy),
                world,
                server,
                now,
            ) else {
                continue;
            };
            self.searches.set_initial_motion(
                net_id,
                sl_physics::dynamics::Motion {
                    position,
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    velocity,
                    angular_velocity: [0.0; 3],
                    sleeping: false,
                },
            );
        }
    }

    /// `Physics.CheckCapsule(from, to, radius, PlayerMask)`: whether nothing blocks the line.
    fn capsule_clear(&self, from: Vec3, to: Vec3, radius: f32) -> bool {
        let Some(physics) = self.physics.as_ref() else {
            return true;
        };
        let Some(player) = physics.layers.index("Player") else {
            return true;
        };
        let mask = physics.layers.colliding_with(player);
        let delta = sub(to, from);
        let distance = length(delta);
        let dir = normalized(delta);
        let steps = ((distance / radius.max(0.05)).ceil() as usize).clamp(1, 32);
        for step in 0..=steps {
            let point = add(from, scale(dir, distance * step as f32 / steps as f32));
            if !physics.overlap_sphere(point, radius, mask).is_empty() {
                return false;
            }
        }
        true
    }

    /// Rebuilds the pinata's breakable-door list (with the door's zone), once per round.
    pub fn build_pinata_doors(&mut self, doors: &crate::doors::Doors, world: &World) {
        let rooms = &self.rooms;
        self.pinata_doors = doors
            .breakables(world)
            .into_iter()
            .filter_map(|door| {
                Some(PinataDoor {
                    position: door.position,
                    forward: door.forward,
                    right: door.right,
                    zone: rooms.room_zone(door.room?),
                })
            })
            .collect();
    }
}

/// The prefab of a holiday spawnable by its GameObject name.
fn seasonal_template(object: &str, templates: &Templates) -> Option<ObjectTemplate> {
    templates
        .prefabs
        .values()
        .find(|t| t.object == object)
        .cloned()
}

/// `Scp956Pinata.TryGetSpawnPos`: a random breakable door of `zone`, a sphere cast through it
/// to a wall, out of every player's sight.
fn pinata_spawn_position(
    physics: Option<&sl_physics::PhysicsWorld>,
    doors: &[PinataDoor],
    zone: i32,
    params: &PinataParams,
    visible: &impl Fn(Vec3) -> bool,
    rng: &mut impl Rng,
) -> Option<Vec3> {
    let physics = physics?;
    let mask = physics.layers.mask(&["Default"]);
    let mut candidates: Vec<&PinataDoor> = doors.iter().filter(|d| d.zone == zone).collect();
    while !candidates.is_empty() {
        let index = rng.gen_range(0..candidates.len());
        let door = candidates.swap_remove(index);
        let sign = if rng.r#gen::<f32>() > 0.5 { 1.0 } else { -1.0 };
        let origin = add(
            add(
                door.position,
                scale(door.forward, params.door_offset * sign),
            ),
            [0.0, params.raycast_height, 0.0],
        );
        let Some(hit) = physics.sphere_cast(
            origin,
            params.pinata_radius,
            scale(door.right, sign),
            params.raycast_range,
            mask,
        ) else {
            continue;
        };
        if hit.distance < params.min_distance {
            continue;
        }
        let wall = add(hit.point, scale(hit.normal, params.pinata_radius));
        let position = [wall[0], door.position[1] + params.floor_height, wall[2]];
        if !visible(position) {
            return Some(position);
        }
    }
    None
}

fn apply_cake_action(
    cake: &mut Cake,
    schema: &sl_proto::Schema,
    world: &mut World,
    action: scp559::Action,
) {
    let scp559::Action::SyncVar(name, value) = action;
    cake.apply_sync(schema, world, name, value);
}
