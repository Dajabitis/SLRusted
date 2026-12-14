//! Custom-world environment: per-player forced fog and operator-authored zones.
//!
//! Fog is the one weather-like lever the stock client exposes to a server: the
//! `CustomPlayerEffects.FogControl` status effect. Its intensity byte is
//! `FogType + 1` (`FogControl.MaxIntensity` is the `FogType` count, 13), and the client
//! forces that fog for the local/spectated player only. There is **no** server-controllable
//! falling snow on the stock client: the only snow particles are script-less emitters baked
//! into the Christmas surface prefab, selected by the client's own compiled holiday.
//! Do not fake snowfall with networked objects; see docs/CUSTOM-WORLD.md.
//!
//! Zones are server-side only: a bounds volume (and optionally a fog applied to players
//! inside it). They replicate nothing by themselves; membership is evaluated on the owner
//! thread from authoritative positions.

use std::collections::{HashMap, HashSet};

use sl_net::ConnectionId;
use sl_net::world::World;

use crate::effects::{Effect, Effects};
use crate::players::Players;

/// `CustomRendering.FogType` (byte enum; identical values in the 14.2.8 and Unity trees).
pub mod fog_type {
    pub const NONE: u8 = 0;
    pub const INSIDE: u8 = 1;
    pub const OUTSIDE: u8 = 2;
    pub const DECONTAMINATION: u8 = 3;
    pub const AMNESIA: u8 = 4;
    pub const NUKE: u8 = 5;
    pub const SCP244: u8 = 6;
    pub const BECOMING_FLAMINGO: u8 = 7;
    pub const HALLOWEEN_INSIDE: u8 = 8;
    pub const HALLOWEEN_OUTSIDE: u8 = 9;
    pub const CHRISTMAS_INSIDE: u8 = 10;
    pub const CHRISTMAS_OUTSIDE: u8 = 11;
    pub const POCKET_DIMENSION: u8 = 12;
    /// `Enum.GetValues<FogType>().Length`: valid fog values are `0..COUNT`.
    pub const COUNT: u8 = 13;
}

/// Whether a fog value names a real `FogType`.
pub fn fog_type_valid(fog: u8) -> bool {
    fog < fog_type::COUNT
}

/// Sets (or with `None`, clears) one player's forced fog through `FogControl`.
/// Returns false for an out-of-range fog value; a missing player is a no-op in `Effects`.
pub(crate) fn set_player_fog(
    effects: &mut Effects,
    conn: ConnectionId,
    fog: Option<u8>,
    now: f64,
    players: &Players,
    world: &mut World,
) -> bool {
    match fog {
        Some(fog) if fog_type_valid(fog) => {
            effects.set_state(conn, Effect::FogControl, fog + 1, 0.0, now, players, world);
            true
        }
        Some(_) => false,
        None => {
            effects.set_state(conn, Effect::FogControl, 0, 0.0, now, players, world);
            true
        }
    }
}

/// A zone volume in world space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ZoneBounds {
    /// Axis-aligned box: centre and half-extents.
    Box { center: [f32; 3], half: [f32; 3] },
    /// Sphere: centre and radius (boundary inclusive).
    Sphere { center: [f32; 3], radius: f32 },
}

impl ZoneBounds {
    pub fn contains(&self, position: [f32; 3]) -> bool {
        match *self {
            ZoneBounds::Box { center, half } => {
                (0..3).all(|axis| (position[axis] - center[axis]).abs() <= half[axis])
            }
            ZoneBounds::Sphere { center, radius } => {
                let dist_sq: f32 = (0..3)
                    .map(|axis| (position[axis] - center[axis]).powi(2))
                    .sum();
                dist_sq <= radius * radius
            }
        }
    }

    fn valid(&self) -> bool {
        match *self {
            ZoneBounds::Box { center, half } => {
                center.iter().all(|v| v.is_finite())
                    && half.iter().all(|v| v.is_finite() && *v >= 0.0)
            }
            ZoneBounds::Sphere { center, radius } => {
                center.iter().all(|v| v.is_finite()) && radius.is_finite() && radius >= 0.0
            }
        }
    }
}

/// One custom zone: bounds plus the fog forced on players inside (`None` = no fog).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CustomZone {
    pub bounds: ZoneBounds,
    pub fog: Option<u8>,
}

/// Handle of a custom zone. Ids are monotonic per session and never reused within it,
/// so a stale handle simply resolves to nothing after a destroy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ZoneHandle {
    id: u64,
}

impl ZoneHandle {
    pub fn id(self) -> u64 {
        self.id
    }
}

/// The session's custom zones plus the fog each connection currently carries from them.
#[derive(Clone, Debug, Default)]
pub struct CustomZones {
    zones: HashMap<u64, CustomZone>,
    next_id: u64,
    /// Connection -> (zone, fog type) whose `FogControl` this registry applied.
    applied: HashMap<ConnectionId, (ZoneHandle, u8)>,
}

impl CustomZones {
    pub fn create(&mut self, bounds: ZoneBounds, fog: Option<u8>) -> Option<ZoneHandle> {
        if !bounds.valid() || fog.is_some_and(|f| !fog_type_valid(f)) {
            return None;
        }
        let id = self.next_id.checked_add(1)?;
        self.next_id = id;
        self.zones.insert(id, CustomZone { bounds, fog });
        Some(ZoneHandle { id })
    }

    /// Removes the zone. Fog already applied from it is cleared by the next `apply`
    /// (or immediately through `clear_applied_for` + effect writes by the session).
    pub fn destroy(&mut self, handle: ZoneHandle) -> bool {
        self.zones.remove(&handle.id).is_some()
    }

    /// Connections whose applied fog came from this zone; their tracking entries are
    /// dropped. The caller disables their `FogControl` effect.
    pub(crate) fn clear_applied_for(&mut self, handle: ZoneHandle) -> Vec<ConnectionId> {
        let conns: Vec<ConnectionId> = self
            .applied
            .iter()
            .filter(|(_, (zone, _))| *zone == handle)
            .map(|(conn, _)| *conn)
            .collect();
        for conn in &conns {
            self.applied.remove(conn);
        }
        conns
    }

    pub fn set_fog(&mut self, handle: ZoneHandle, fog: Option<u8>) -> bool {
        if fog.is_some_and(|f| !fog_type_valid(f)) {
            return false;
        }
        let Some(zone) = self.zones.get_mut(&handle.id) else {
            return false;
        };
        zone.fog = fog;
        true
    }

    pub fn get(&self, handle: ZoneHandle) -> Option<&CustomZone> {
        self.zones.get(&handle.id)
    }

    pub fn contains(&self, handle: ZoneHandle, position: [f32; 3]) -> bool {
        self.zones
            .get(&handle.id)
            .is_some_and(|zone| zone.bounds.contains(position))
    }

    /// The lowest-id zone containing the position (deterministic overlap resolution).
    pub fn zone_at(&self, position: [f32; 3]) -> Option<ZoneHandle> {
        self.zones
            .iter()
            .filter(|(_, zone)| zone.bounds.contains(position))
            .map(|(id, _)| *id)
            .min()
            .map(|id| ZoneHandle { id })
    }

    fn desired_fog(&self, position: [f32; 3]) -> Option<(ZoneHandle, u8)> {
        let handle = self.zone_at(position)?;
        let fog = self.zones.get(&handle.id)?.fog?;
        Some((handle, fog))
    }

    pub fn is_empty(&self) -> bool {
        self.zones.is_empty()
    }

    pub fn len(&self) -> usize {
        self.zones.len()
    }

    /// Reconciles zone fog for the given authoritative positions: players entering a fog
    /// zone gain its `FogControl`, leaving (or the zone losing its fog, or a disconnect)
    /// clears exactly what this registry applied.
    pub(crate) fn apply(
        &mut self,
        effects: &mut Effects,
        players: &Players,
        world: &mut World,
        positions: &[(ConnectionId, [f32; 3])],
        now: f64,
    ) {
        if self.zones.is_empty() && self.applied.is_empty() {
            return;
        }
        let seen: HashSet<ConnectionId> = positions.iter().map(|(conn, _)| *conn).collect();
        for (conn, position) in positions {
            let desired = self.desired_fog(*position);
            // Self-heal against writers outside this registry (RA commands, C#
            // Environment, role-change resets, connection-id reuse): reapply when the
            // tracked state and the actual effect disagree.
            let actual = effects.intensity(*conn, Effect::FogControl);
            match desired {
                Some((handle, fog)) => {
                    if self.applied.get(conn) != Some(&(handle, fog)) || actual != fog + 1 {
                        set_player_fog(effects, *conn, Some(fog), now, players, world);
                        self.applied.insert(*conn, (handle, fog));
                    }
                }
                None => {
                    if self.applied.remove(conn).is_some() {
                        set_player_fog(effects, *conn, None, now, players, world);
                    }
                }
            }
        }
        // Connections that vanished (disconnect) lose their applied fog tracking;
        // the effect itself dies with the player object.
        self.applied.retain(|conn, _| seen.contains(conn));
    }

    /// Drops every zone and tracking entry; the caller disables applied fog first.
    pub(crate) fn clear(&mut self) -> usize {
        let count = self.zones.len();
        self.zones.clear();
        self.applied.clear();
        count
    }

    pub(crate) fn has_applied(&self) -> bool {
        !self.applied.is_empty()
    }

    pub(crate) fn applied_connections(&self) -> Vec<ConnectionId> {
        self.applied.keys().copied().collect()
    }

    pub(crate) fn forget_applied(&mut self, conn: ConnectionId) {
        self.applied.remove(&conn);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::{PlayerConfig, PlayerFactory};
    use sl_net::{MirrorServer, ServerConfig};
    use std::path::Path;
    use std::sync::Arc;

    fn player_harness() -> Option<(Players, World, Effects, MirrorServer)> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        if !root.join("world/identities.json").exists() {
            assert_ne!(
                std::env::var("SLRUSTED_STRICT_FIXTURES").as_deref(),
                Ok("1"),
                "required extracted data missing under SLRUSTED_STRICT_FIXTURES=1"
            );
            return None;
        }
        let schema = Arc::new(sl_proto::Schema::load(&root.join("schema/schema.json")).ok()?);
        let templates =
            sl_proto::Templates::load(&schema, &root.join("world/identities.json")).ok()?;
        let mut server = MirrorServer::new(ServerConfig::default());
        let mut world = World::new();
        let mut players = Players::new(
            PlayerFactory::new(schema, &templates, PlayerConfig::default(), 0).ok()?,
            "salt".into(),
        );
        players.spawn_host(&mut world, &mut server, 0.0).ok()?;
        server.on_connected(1, 0.0);
        players
            .on_add_player(&mut world, &mut server, 1, 0.0)
            .ok()??;
        Some((players, world, Effects::default(), server))
    }

    #[test]
    fn zone_bounds_and_registry_validation() {
        let mut zones = CustomZones::default();
        let bounds = ZoneBounds::Box {
            center: [0.0, 0.0, 0.0],
            half: [1.0, 2.0, 3.0],
        };
        assert!(bounds.contains([1.0, -2.0, 3.0]));
        assert!(!bounds.contains([1.1, 0.0, 0.0]));
        let sphere = ZoneBounds::Sphere {
            center: [0.0, 0.0, 0.0],
            radius: 2.0,
        };
        assert!(sphere.contains([0.0, 2.0, 0.0]));
        assert!(!sphere.contains([0.0, 2.1, 0.0]));

        assert!(
            zones
                .create(
                    ZoneBounds::Sphere {
                        center: [0.0; 3],
                        radius: -1.0,
                    },
                    None
                )
                .is_none()
        );
        assert!(zones.create(bounds, Some(fog_type::COUNT)).is_none());
        assert!(
            zones
                .create(
                    ZoneBounds::Box {
                        center: [f32::NAN, 0.0, 0.0],
                        half: [1.0; 3],
                    },
                    None
                )
                .is_none()
        );

        let first = zones
            .create(bounds, Some(fog_type::CHRISTMAS_OUTSIDE))
            .unwrap();
        let second = zones.create(sphere, None).unwrap();
        // Overlapping zones resolve to the lowest id, deterministically.
        assert_eq!(zones.zone_at([0.0, 0.0, 0.0]), Some(first));
        assert!(zones.contains(second, [0.0, 1.0, 0.0]));
        assert!(!zones.set_fog(first, Some(99)));
        assert!(zones.set_fog(first, None));
        assert_eq!(zones.get(first).unwrap().fog, None);
        assert!(zones.destroy(first));
        assert!(!zones.destroy(first));
        assert_eq!(zones.zone_at([0.0, 0.0, 0.0]), Some(second));
    }

    #[test]
    fn zone_fog_applies_inside_and_clears_outside() {
        let Some((players, mut world, mut effects, _)) = player_harness() else {
            return;
        };
        let mut zones = CustomZones::default();
        let zone = zones
            .create(
                ZoneBounds::Sphere {
                    center: [0.0, 0.0, 0.0],
                    radius: 5.0,
                },
                Some(fog_type::CHRISTMAS_OUTSIDE),
            )
            .unwrap();

        zones.apply(
            &mut effects,
            &players,
            &mut world,
            &[(1, [0.0, 0.0, 0.0])],
            0.0,
        );
        assert_eq!(
            effects.intensity(1, Effect::FogControl),
            fog_type::CHRISTMAS_OUTSIDE + 1
        );

        // Staying inside does not restack; leaving clears exactly the applied fog.
        zones.apply(
            &mut effects,
            &players,
            &mut world,
            &[(1, [100.0, 0.0, 0.0])],
            1.0,
        );
        assert_eq!(effects.intensity(1, Effect::FogControl), 0);

        // Destroying the zone mid-stay clears its applied fog on the next apply.
        zones.apply(
            &mut effects,
            &players,
            &mut world,
            &[(1, [0.0, 0.0, 0.0])],
            2.0,
        );
        assert_eq!(
            effects.intensity(1, Effect::FogControl),
            fog_type::CHRISTMAS_OUTSIDE + 1
        );
        assert!(zones.destroy(zone));
        zones.apply(
            &mut effects,
            &players,
            &mut world,
            &[(1, [0.0, 0.0, 0.0])],
            3.0,
        );
        assert_eq!(effects.intensity(1, Effect::FogControl), 0);
    }

    #[test]
    fn late_join_fog_serializes_priority_transitions_for_the_correct_player() {
        let Some((mut players, mut world, mut effects, mut server)) = player_harness() else {
            assert_ne!(
                std::env::var("SLRUSTED_STRICT_FIXTURES").as_deref(),
                Ok("1")
            );
            return;
        };
        let mut zones = CustomZones::default();
        let high = zones
            .create(
                ZoneBounds::Sphere {
                    center: [0.0; 3],
                    radius: 2.0,
                },
                Some(fog_type::CHRISTMAS_OUTSIDE),
            )
            .unwrap();
        zones
            .create(
                ZoneBounds::Sphere {
                    center: [0.0; 3],
                    radius: 5.0,
                },
                Some(fog_type::INSIDE),
            )
            .unwrap();

        // A pre-existing player stays in the wider zone. A new player is
        // evaluated at the overlap spawnpoint before receiving any movement.
        zones.apply(
            &mut effects,
            &players,
            &mut world,
            &[(1, [4.0, 0.0, 0.0])],
            0.0,
        );
        server.on_connected(2, 1.0);
        players
            .on_add_player(&mut world, &mut server, 2, 1.0)
            .unwrap()
            .unwrap();

        let check_wire_state = |world: &World, conn, expected| {
            let net_id = players.get(conn).unwrap().net_id;
            let object = world.get(net_id).unwrap();
            assert_eq!(object.owner(), Some(conn));
            let (index, component) = players.factory.fog_effect_component();
            let mut writer = mirror_proto::NetworkWriter::new();
            object.components[component].on_serialize(&mut writer, true);
            let mut reader = mirror_proto::NetworkReader::new(writer.as_bytes());
            assert!(reader.read_u32().unwrap() as usize > index);
            for _ in 0..index {
                reader.read_u8().unwrap();
            }
            assert_eq!(reader.read_u8().unwrap(), expected);
        };
        for (t, position, expected) in [
            (1.0, [0.0; 3], fog_type::CHRISTMAS_OUTSIDE + 1),
            (2.0, [4.0, 0.0, 0.0], fog_type::INSIDE + 1),
            (3.0, [0.0; 3], fog_type::CHRISTMAS_OUTSIDE + 1),
        ] {
            zones.apply(
                &mut effects,
                &players,
                &mut world,
                &[(1, [4.0, 0.0, 0.0]), (2, position)],
                t,
            );
            check_wire_state(&world, 1, fog_type::INSIDE + 1);
            check_wire_state(&world, 2, expected);
        }

        assert!(zones.destroy(high));
        zones.apply(
            &mut effects,
            &players,
            &mut world,
            &[(1, [4.0, 0.0, 0.0]), (2, [0.0; 3])],
            4.0,
        );
        check_wire_state(&world, 1, fog_type::INSIDE + 1);
        check_wire_state(&world, 2, fog_type::INSIDE + 1);
    }

    #[test]
    fn manual_fog_sets_and_clears_one_player() {
        let Some((players, mut world, mut effects, _)) = player_harness() else {
            return;
        };
        assert!(set_player_fog(
            &mut effects,
            1,
            Some(fog_type::NUKE),
            0.0,
            &players,
            &mut world
        ));
        assert_eq!(effects.intensity(1, Effect::FogControl), fog_type::NUKE + 1);
        assert!(!set_player_fog(
            &mut effects,
            1,
            Some(fog_type::COUNT),
            1.0,
            &players,
            &mut world
        ));
        assert!(set_player_fog(
            &mut effects,
            1,
            None,
            2.0,
            &players,
            &mut world
        ));
        assert_eq!(effects.intensity(1, Effect::FogControl), 0);
    }
}
