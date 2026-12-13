//! Deploying jars through the normal pickup path and the server-side Hypothermia effects.

use mirror_proto::{NetworkWriter, message_id, pack};
use rand::{Rng, seq::SliceRandom};
use sl_mapgen::Facility;
use sl_mapgen::pickups::{PickupSource, SpawnedPickup};
use sl_net::server::RELIABLE;
use sl_net::{
    ConnectionId, MirrorServer,
    world::{HOST_CONNECTION, World},
};
use sl_physics::dynamics::Motion;

use super::{PickupSpawnState, Session};
use crate::damage::{DamageHandler, translation};
use crate::doors::Doors;
use crate::effects::Effect;
use crate::firearms::types::ColdWeaponModifiers;
use crate::fpc::write_player_id;
use crate::geometry::{add, rotate, yaw_rotation};
use crate::inventory::item;
use crate::players::Players;
use crate::scp244::{Exposure, ShieldExposure};

const FORCED_HYPOTHERMIA_MESSAGE: &str =
    "InventorySystem.Items.Usables.Scp244.Hypothermia.Hypothermia+ForcedHypothermiaMessage";
const HUME_BLOCK_MESSAGE: &str =
    "InventorySystem.Items.Usables.Scp244.Hypothermia.HumeShieldSubEffect+HumeBlockMsg";

/// `Hypothermia.CheckForceState` latches the intensity as exposure when the timer starts.
#[derive(Default)]
struct ForcedExposure {
    until: Option<f64>,
    requested: f32,
    exposure: Option<f32>,
}

impl ForcedExposure {
    fn set(&mut self, intensity: u8, duration: f32, now: f64) {
        self.until = (duration.is_finite() && duration > 0.0).then(|| now + f64::from(duration));
        self.requested = f32::from(intensity) / 100.0;
    }

    fn update(&mut self, now: f64) -> bool {
        let was_forced = self.exposure.is_some();
        if self.until.is_some_and(|until| now < until) {
            self.exposure.get_or_insert(self.requested);
        } else {
            self.exposure = None;
        }
        was_forced != self.exposure.is_some()
    }
}

fn forced_message(player_id: i32, exposure: Option<f32>) -> Vec<u8> {
    let mut writer = NetworkWriter::new();
    writer
        .write_bool(exposure.is_some())
        .write_f32(exposure.unwrap_or(0.0));
    // `ReferenceHubReaderWriter.WriteReferenceHub` writes a `RecyclablePlayerId`.
    write_player_id(&mut writer, player_id);
    pack(message_id(FORCED_HYPOTHERMIA_MESSAGE), writer.as_bytes())
}

pub(super) struct Cold {
    exposure: Exposure,
    forced: ForcedExposure,
    speed: f32,
    search: (f32, f32),
    pub(super) weapon_modifiers: ColdWeaponModifiers,
    pub(super) shield: ShieldExposure,
}

impl Default for Cold {
    fn default() -> Self {
        Self {
            exposure: Exposure::default(),
            forced: ForcedExposure::default(),
            speed: 1.0,
            search: (1.0, 0.0),
            weapon_modifiers: ColdWeaponModifiers::default(),
            shield: ShieldExposure::default(),
        }
    }
}

impl Session {
    /// Registers the static `DoorVariant.DoorsByRoom` topology for SCP-244.
    pub fn register_fog_doors(&mut self, doors: &Doors) {
        self.fog_layout = crate::scp244::transfer::Layout::new(
            &self.rooms,
            self.physics.as_ref(),
            doors.fog_portals(),
        );
        self.searches.resample_jar_rooms();
    }

    pub(super) fn force_cold(&mut self, conn: ConnectionId, intensity: u8, duration: f32) {
        if self.roles.get(&conn).is_some_and(|role| role.is_alive()) && self.fpc.contains_key(&conn)
        {
            self.cold
                .entry(conn)
                .or_default()
                .forced
                .set(intensity, duration, self.simulation_now);
        }
    }

    /// Effective forced-hypothermia intensity (0..=100 scale of the requested
    /// value) while a forced exposure is latched and unexpired.
    pub(super) fn hypothermia_intensity(&self, conn: ConnectionId) -> u8 {
        let Some(cold) = self.cold.get(&conn) else {
            return 0;
        };
        if cold
            .forced
            .until
            .is_some_and(|until| self.simulation_now < until)
        {
            (cold.forced.requested * 100.0).round().clamp(0.0, 255.0) as u8
        } else {
            0
        }
    }

    pub(super) fn clear_forced_cold(&mut self, conn: ConnectionId) {
        if let Some(cold) = self.cold.get_mut(&conn) {
            cold.forced.until = None;
        }
    }

    fn send_forced_cold(
        &self,
        conn: ConnectionId,
        exposure: Option<f32>,
        players: &Players,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let Some(player) = players.get(conn) else {
            return;
        };
        let message = forced_message(player.player_id, exposure);
        for &receiver in &self.order {
            if receiver != HOST_CONNECTION && server.is_ready(receiver) {
                server.send_packed(receiver, &message, RELIABLE, now);
            }
        }
    }

    pub(super) fn reset_cold(
        &mut self,
        conn: ConnectionId,
        players: &Players,
        server: &mut MirrorServer,
        now: f64,
    ) {
        if self
            .cold
            .remove(&conn)
            .is_some_and(|cold| cold.forced.exposure.is_some())
        {
            self.send_forced_cold(conn, None, players, server, now);
        }
    }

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
        doors: Option<&Doors>,
        now: f64,
        dt: f32,
    ) {
        let facility = doors
            .filter(|_| self.rooms.has_renderer_bounds())
            .map(|doors| (&self.fog_layout, doors));
        self.searches.update_jars(
            world,
            server,
            facility,
            &self.rooms,
            self.physics.as_ref(),
            now,
            self.simulation_now,
            dt,
        );
        let Some(settings) = players.factory.hypothermia.as_ref() else {
            return;
        };
        let affected: Vec<_> = self
            .roles
            .iter()
            .filter(|(conn, role)| role.is_alive() && self.fpc.contains_key(conn))
            .map(|(&conn, role)| (conn, role.role, self.camera(conn, role).position))
            .collect();
        for (conn, role, camera) in affected {
            let (changed, forced) = self.cold.get_mut(&conn).map_or((false, None), |cold| {
                (
                    cold.forced.update(self.simulation_now),
                    cold.forced.exposure,
                )
            });
            if changed {
                self.send_forced_cold(conn, forced, players, server, now);
            }
            let vitality = self
                .effects
                .active(conn, Effect::Vitality, self.simulation_now);
            // `Hypothermia.Update`: `if (!Vitality.CheckPlayer(Hub) &&
            // !SpawnProtected.CheckPlayer(Hub)) UpdateExposure();`. Both effects keep the
            // current exposure at zero, so every sub-effect resets as well.
            let immune = vitality || self.spawn_protected(conn);
            let exposure = if immune {
                0.0
            } else {
                self.searches
                    .jar_exposure(camera, world, &self.rooms, self.physics.as_ref())
                    + forced.unwrap_or(0.0)
            };
            if exposure == 0.0 && !self.cold.contains_key(&conn) {
                continue;
            }
            let rainbow =
                Effect::rainbow_multiplier(self.effects.intensity(conn, Effect::RainbowTaste));
            let shield = self.spawnpoints.shield(role);
            let shield_exposure = if shield.is_some_and(|shield| shield.dynamic())
                && !self.has_admin_flag(conn, super::admin::admin_flag::GOD_MODE)
            {
                exposure
            } else {
                0.0
            };
            let cold = self.cold.entry(conn).or_default();
            let (drain, started) =
                settings.update_shield(&mut cold.shield, shield_exposure, now, dt);
            if started && server.is_ready(conn) {
                server.send_packed(
                    conn,
                    &pack(message_id(HUME_BLOCK_MESSAGE), &[]),
                    RELIABLE,
                    now,
                );
            }
            let mut previous_shield = None;
            let can_damage = self.health.get_mut(&conn).is_some_and(|health| {
                if drain > 0.0 {
                    previous_shield = Some(health.hume_shield);
                    health.hume_shield = (health.hume_shield - drain).max(0.0);
                }
                shield.is_none() || health.hume_shield <= 0.0
            });
            let damage = settings.step(&mut cold.exposure, exposure, rainbow, can_damage, dt);
            cold.speed = if immune {
                1.0
            } else {
                settings.movement_multiplier(&cold.exposure, rainbow)
            };
            cold.search = settings.search_modifiers(&cold.exposure, rainbow);
            cold.weapon_modifiers = if immune {
                ColdWeaponModifiers::default()
            } else {
                settings.weapon_modifiers(&cold.exposure, rainbow)
            };
            // Hypothermia.IntensityRatio = 0.1. Any still-active subeffect keeps intensity >= 1.
            let active = cold.exposure.active() || cold.shield.active(now);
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
            if let Some(previous) = previous_shield {
                self.send_hume_current(conn, previous, players, server, now);
                if let Some(health) = self.health.get(&conn) {
                    self.send_scp_shield_break(
                        conn,
                        previous,
                        health.hume_shield,
                        players,
                        server,
                        now,
                    );
                }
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
            if !active && forced.is_none() {
                self.cold.remove(&conn);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mirror_proto::{NetworkReader, unpack};

    #[test]
    fn forced_exposure_latches_on_start_and_only_broadcasts_edges() {
        let mut force = ForcedExposure::default();
        assert!(!force.update(1.0));
        force.set(150, 3.0, 1.0);
        assert!(force.update(1.0));
        assert_eq!(force.exposure, Some(1.5));

        force.set(25, 5.0, 2.0);
        assert!(!force.update(4.0));
        assert_eq!(force.exposure, Some(1.5));
        assert!(force.update(7.0));
        assert_eq!(force.exposure, None);
        assert!(!force.update(8.0));

        force.set(30, 2.0, 8.0);
        assert!(force.update(8.0));
        assert_eq!(force.exposure, Some(0.3));
        force.set(90, 0.0, 8.5);
        assert!(force.update(8.5));
        assert_eq!(force.exposure, None);
    }

    #[test]
    fn forced_hypothermia_packet_uses_the_reference_hub_player_id() {
        for exposure in [Some(1.5), None] {
            let player_id = 300;
            let packet = forced_message(player_id, exposure);
            let (id, body) = unpack(&packet).unwrap();
            assert_eq!(id, message_id(FORCED_HYPOTHERMIA_MESSAGE));
            let mut reader = NetworkReader::new(body);
            assert_eq!(reader.read_bool().unwrap(), exposure.is_some());
            assert_eq!(reader.read_f32().unwrap(), exposure.unwrap_or(0.0));
            assert_eq!(crate::fpc::read_player_id(&mut reader).unwrap(), player_id);
            assert_eq!(reader.remaining(), 0);
        }
    }
}
