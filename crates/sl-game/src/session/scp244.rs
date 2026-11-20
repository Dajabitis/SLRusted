//! Deploying jars through the normal pickup path and the server-side Hypothermia effects.

use rand::{Rng, seq::SliceRandom};
use sl_mapgen::Facility;
use sl_mapgen::pickups::{PickupSource, SpawnedPickup};
use sl_net::{ConnectionId, MirrorServer, world::World};
use sl_physics::dynamics::Motion;

use super::{PickupSpawnState, Session};
use crate::damage::{DamageHandler, translation};
use crate::effects::Effect;
use crate::geometry::{add, rotate, yaw_rotation};
use crate::inventory::item;
use crate::players::Players;
use crate::scp244::Exposure;

pub(super) struct Cold {
    exposure: Exposure,
    speed: f32,
    search: (f32, f32),
}

impl Default for Cold {
    fn default() -> Self {
        Self {
            exposure: Exposure::default(),
            speed: 1.0,
            search: (1.0, 0.0),
        }
    }
}

impl Session {
    /// `Scp244Spawner`: at most one active SCP-244b in an eligible HCZ room.
    pub fn spawn_scp244b(
        &mut self,
        facility: &Facility,
        rng: &mut impl Rng,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Result<Option<u32>, String> {
        const SPAWN_CHANCE: f32 = 0.35;
        const ROOM_OFFSETS: [(&str, [f32; 3]); 5] = [
            ("Unnamed", [0.0, 1.0, 0.0]),
            ("HczWarhead", [6.8, 401.0, 11.6]),
            ("HczMicroHID", [-7.4, 1.0, -6.8]),
            ("HczArmory", [-3.8, 1.0, 0.8]),
            ("HczTestroom", [0.0, 0.26, 7.0]),
        ];
        let Some((_, weight)) = self.searches.template(item::SCP244B) else {
            return Ok(None);
        };
        if !self
            .inventories
            .as_ref()
            .is_some_and(|inv| inv.jar_settings().contains_key(&item::SCP244B))
        {
            return Ok(None);
        }
        let room_offsets: Vec<_> = ROOM_OFFSETS
            .into_iter()
            .filter_map(|(name, offset)| {
                Some((self.schema.enum_value("RoomName", name)? as i32, offset))
            })
            .collect();
        let eligible: Vec<_> = facility
            .rooms
            .iter()
            .filter(|room| room.zone == crate::zones::zone::HEAVY_CONTAINMENT)
            .filter_map(|room| {
                let (_, offset) = room_offsets.iter().find(|(name, _)| *name == room.name)?;
                Some(add(room.position, rotate(room.rotation, *offset)))
            })
            .collect();
        if eligible.is_empty() || rng.r#gen::<f32>() > SPAWN_CHANCE {
            return Ok(None);
        }
        let Some(&position) = eligible.choose(rng) else {
            return Ok(None);
        };
        let pickup = SpawnedPickup {
            item_type: item::SCP244B,
            position,
            rotation: [0.0, 0.0, 0.0, 1.0],
            weight: *weight,
            locked: false,
            source: PickupSource::Spawnpoint("Scp244Spawner".to_owned()),
            deferred: None,
        };
        self.place_pickup_with_state(&pickup, PickupSpawnState::DeployedJar, world, server, now)
            .map(Some)
    }

    /// `Scp244Item.ServerDropItem`: both normal and primed drops keep the owner's feet and yaw.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn drop_jar(
        &mut self,
        conn: ConnectionId,
        serial: u16,
        active: bool,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let Some(role) = self.roles.get(&conn) else {
            return;
        };
        let rotation = yaw_rotation(self.camera(conn, role).yaw);
        let Some(inv) = self.inventories.as_mut() else {
            return;
        };
        self.searches.drop_item_with_state(
            conn,
            serial,
            role.position,
            Some(Motion::at(role.position, rotation)),
            active,
            inv,
            players,
            world,
            server,
            now,
            &self.waypoints,
        );
    }

    pub(super) fn cold_movement_modifier(&self, conn: ConnectionId) -> f32 {
        self.cold.get(&conn).map_or(1.0, |cold| cold.speed)
    }

    pub(super) fn cold_search_modifiers(&self, conn: ConnectionId) -> (f32, f32) {
        self.cold.get(&conn).map_or((1.0, 0.0), |cold| cold.search)
    }

    pub(super) fn update_cold(
        &mut self,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
        dt: f32,
    ) {
        self.searches.update_jars(world, server, now, dt);
        let Some(settings) = players.factory.hypothermia.as_ref() else {
            return;
        };
        let affected: Vec<_> = self
            .roles
            .iter()
            .filter(|(conn, role)| role.is_alive() && self.fpc.contains_key(conn))
            .map(|(&conn, role)| (conn, self.camera(conn, role).position))
            .collect();
        for (conn, camera) in affected {
            let vitality = self
                .effects
                .active(conn, Effect::Vitality, self.simulation_now);
            let exposure = if vitality {
                0.0
            } else {
                self.searches
                    .jar_exposure(camera, world, &self.rooms, self.physics.as_ref())
            };
            if exposure == 0.0 && !self.cold.contains_key(&conn) {
                continue;
            }
            let rainbow =
                Effect::rainbow_multiplier(self.effects.intensity(conn, Effect::RainbowTaste));
            let can_damage = self
                .health
                .get(&conn)
                .is_some_and(|health| health.hume_shield <= 0.0);
            let cold = self.cold.entry(conn).or_default();
            let damage = settings.step(&mut cold.exposure, exposure, rainbow, can_damage, dt);
            cold.speed = if vitality {
                1.0
            } else {
                settings.movement_multiplier(&cold.exposure, rainbow)
            };
            cold.search = settings.search_modifiers(&cold.exposure, rainbow);
            // Hypothermia.IntensityRatio = 0.1. Any still-active subeffect keeps intensity >= 1.
            let active = cold.exposure.active();
            let intensity = if active {
                (1.0 + exposure / 0.1).round_ties_even().min(255.0) as u8
            } else {
                0
            };
            if self.effects.intensity(conn, Effect::Hypothermia) != intensity {
                self.effects.set_state(
                    conn,
                    Effect::Hypothermia,
                    intensity,
                    0.0,
                    self.simulation_now,
                    players,
                    world,
                );
            }
            if damage > 0.0 {
                self.deal_damage(
                    conn,
                    DamageHandler::universal(damage, translation::HYPOTHERMIA),
                    None,
                    players,
                    world,
                    server,
                    now,
                );
            }
            if !active {
                self.cold.remove(&conn);
            }
        }
    }
}
