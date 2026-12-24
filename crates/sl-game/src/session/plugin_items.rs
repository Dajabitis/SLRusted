//! Items, projectiles and hazards that plugins create or change, through the paths of the game's
//! own ones.

use sl_net::ConnectionId;
use sl_net::MirrorServer;
use sl_net::world::World;

use super::{PickupSpawnState, Session};
use crate::inventory::item;
use crate::players::Players;
use crate::scp330::{Candy, MAX_CANDIES};

const NO_ROTATION: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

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

    /// `EnergyManagerModule.ServerSetEnergy` of a Micro-HID, from 0 to 1.
    pub fn plugin_set_energy(&mut self, conn: ConnectionId, serial: u16, energy: f32) -> bool {
        self.inventories.as_mut().is_some_and(|inventories| {
            inventories.item_by_serial(conn, serial) == Some(item::MICRO_HID)
                && inventories
                    .microhids
                    .instances
                    .get_mut(&serial)
                    .map(|instance| instance.energy = energy.clamp(0.0, 1.0))
                    .is_some()
        })
    }

    /// A thrown projectile that is active already. `fuse` replaces its own time.
    #[allow(clippy::too_many_arguments)]
    pub fn plugin_spawn_grenade(
        &mut self,
        owner: ConnectionId,
        item_type: i32,
        position: [f32; 3],
        fuse: Option<f64>,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        // SCP-018, SCP-2176 and the fly-by grenades start with a throw.
        if !matches!(item_type, item::GRENADE_HE | item::GRENADE_FLASH) {
            return false;
        }
        let weight = self.searches.template(item_type).and_then(|(_, w)| *w);
        let Some((attacker, inventories)) =
            self.attacker(owner, players).zip(self.inventories.as_mut())
        else {
            return false;
        };
        let serial = inventories.next_serial();
        let is_spawned = self.grenades.spawn(
            owner,
            attacker,
            item_type,
            serial,
            weight,
            position,
            NO_ROTATION,
            [0.0; 3],
            [0.0; 3],
            &self.schema,
            &self.waypoints,
            world,
            server,
            now,
            false,
            self.physics.as_mut(),
        );
        if let Some((fuse, projectile)) = fuse.zip(self.grenades.active.last_mut())
            && is_spawned
        {
            projectile.end = now + fuse;
        }
        is_spawned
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
