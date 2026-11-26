//! `Session` integration for `MicroHIDItem`: the per-tick cycle update, beam damage
//! (`PrimaryFireModeModule.ServerFire` / `ChargeFireModeModule.ServerFire`), forced door
//! opening and the overcharge explosion (`ChargeFireModeModule.ServerExplode`).

use sl_net::world::HOST_CONNECTION;
use sl_net::{ConnectionId, MirrorServer, world::World};

use super::{Log, Session};
use crate::damage::{DamageHandler, Kind, micro_hid_firing_mode};
use crate::geometry::{ray_capsule, sub};
use crate::microhid::{self, HidEvent, mode};
use crate::players::Players;

impl Session {
    pub(crate) fn update_microhid(
        &mut self,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
        dt: f32,
    ) -> Vec<Log> {
        let mut logs = Vec::new();
        let Some(inv) = &mut self.inventories else {
            return logs;
        };
        let serials: Vec<u16> = inv.microhids.instances.keys().copied().collect();
        let mut events = Vec::new();
        for serial in serials {
            let (effects, hid_events) = inv.microhids.update(serial, dt, now);
            // The owner is whoever holds the serial (the beam needs their camera).
            let owner = inv.owner_of(serial).unwrap_or(HOST_CONNECTION);
            inv.push_effects(owner, serial, crate::inventory::item::MICRO_HID, effects);
            for event in hid_events {
                events.push((owner, event));
            }
        }
        for (owner, event) in events {
            match event {
                HidEvent::Fire {
                    serial,
                    mode: firing_mode,
                    damage,
                } => {
                    logs.extend(self.microhid_beam(
                        owner,
                        serial,
                        firing_mode,
                        damage,
                        players,
                        world,
                        server,
                        now,
                    ));
                }
                HidEvent::Explode { serial } => {
                    logs.extend(self.microhid_explode(owner, serial, players, world, server, now));
                }
                HidEvent::WindDown { serial, readiness } => {
                    // `HidStoppedReward.OnPhaseChanged`: only the hub whose current item is the
                    // Micro-HID counts (`InventoryExtensions.TryGetHubHoldingSerial`).
                    let holder = self.inventories.as_ref().and_then(|inv| {
                        self.order.iter().copied().find(|&conn| {
                            inv.current(conn).is_some_and(|(s, kind)| {
                                s == serial && kind == crate::inventory::item::MICRO_HID
                            })
                        })
                    });
                    if let Some(holder) = holder {
                        // `CycleController.OnPhaseChanged` checks `_microDamageCooldown`.
                        self.scp079_hid_stopped(holder, readiness, now, true);
                    }
                }
            }
        }
        logs
    }

    /// `PrimaryFireModeModule.ServerFire` / `ChargeFireModeModule.ServerFire`: a sphere cast
    /// along the owner's camera; the nearest player takes the frame damage, doors in the
    /// charge beam force open. `BrokenFireModeModule` is a 30° cone instead.
    #[allow(clippy::too_many_arguments)]
    fn microhid_beam(
        &mut self,
        owner: ConnectionId,
        _serial: u16,
        firing_mode: u8,
        damage: f32,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Vec<Log> {
        let mut logs = Vec::new();
        let Some(state) = self.roles.get(&owner).copied().filter(|r| r.is_alive()) else {
            return logs;
        };
        let Some(attacker) = self.attacker(owner, players) else {
            return logs;
        };
        let params = microhid::mode_params(firing_mode);
        let cam = self.camera(owner, &state);
        let forward = cam.forward();
        let handler_kind = |disintegrate: bool| Kind::MicroHid {
            firing_mode,
            disintegrate,
        };
        if firing_mode == mode::BROKEN_FIRE {
            // `BrokenFireModeModule.ServerFire`: OverlapSphere at 4 m, a 30° half-angle cone.
            let candidates: Vec<ConnectionId> = self
                .order
                .iter()
                .copied()
                .filter(|&conn| {
                    conn != HOST_CONNECTION
                        && conn != owner
                        && self.roles.get(&conn).is_some_and(|r| {
                            r.is_alive()
                                && microhid::in_broken_cone(sub(r.position, cam.position), forward)
                        })
                })
                .collect();
            for conn in candidates {
                let handler = DamageHandler {
                    attacker: Some(attacker.clone()),
                    damage,
                    kind: handler_kind(false),
                };
                let (outcome, applied) =
                    self.deal_damage(conn, handler, Some(owner), players, world, server, now);
                if outcome != crate::damage::Outcome::Nothing {
                    logs.push(format!(
                        "connection {owner} fried connection {conn} with the Micro-HID ({applied:.1} damage)"
                    ));
                }
            }
            return logs;
        }
        // The beam: a sphere cast along the camera; the nearest player hit takes the damage.
        let walls = self
            .physics
            .as_ref()
            .map(|p| p.layers.mask(&["Default", "Glass", "CCTV", "Door"]));
        let wall = match (&self.physics, walls) {
            (Some(p), Some(mask)) => p
                .sphere_cast(
                    cam.position,
                    params.thickness,
                    forward,
                    params.firing_range,
                    mask,
                )
                .map_or(params.firing_range, |h| h.distance),
            _ => params.firing_range,
        };
        let mut best: Option<(f32, ConnectionId)> = None;
        for &conn in &self.order {
            if conn == HOST_CONNECTION || conn == owner {
                continue;
            }
            let Some(r) = self.roles.get(&conn).filter(|r| r.is_alive()) else {
                continue;
            };
            let stats = self.spawnpoints.stats(r.role as i32);
            let (radius, height) = stats.map_or((0.36, 1.8), |s| (s.radius, s.height));
            if let Some(d) = ray_capsule(
                cam.position,
                forward,
                wall,
                r.position,
                height / 2.0,
                radius + params.thickness,
            ) && best.is_none_or(|b| d < b.0)
            {
                best = Some((d, conn));
            }
        }
        if let Some((_, victim)) = best {
            let handler = DamageHandler {
                attacker: Some(attacker.clone()),
                damage,
                kind: handler_kind(firing_mode == mode::CHARGE_FIRE),
            };
            let (outcome, applied) =
                self.deal_damage(victim, handler, Some(owner), players, world, server, now);
            if outcome != crate::damage::Outcome::Nothing {
                logs.push(format!(
                    "connection {owner} fried connection {victim} with the Micro-HID ({applied:.1} damage)"
                ));
            }
        }
        // `ChargeFireModeModule.HandlePotentialDoor`: force breakable doors open.
        if firing_mode == mode::CHARGE_FIRE
            && let Some(p) = &self.physics
        {
            let mask = p.layers.mask(&["Door"]);
            let hits = p.sphere_cast_all(
                cam.position,
                params.thickness,
                forward,
                params.firing_range,
                mask,
            );
            for h in hits {
                if h.group != 0 && self.door_targets.contains_key(&h.group) {
                    self.pending_door_ops
                        .push(crate::doors::DoorOp::ForceOpenBreakable { net_id: h.group });
                }
            }
        }
        logs
    }

    /// `ChargeFireModeModule.ServerExplode`: 350 door damage in 10 m with line of sight,
    /// the room lights flicker for 1 s and the owner takes 125 disintegrating damage.
    #[allow(clippy::too_many_arguments)]
    /// `MicroHidDamageHandler(float, MicroHIDItem)`: the overcharge constructor sets
    /// `Disintegrate = true` but never assigns `FiringMode`, so the serialized byte stays
    /// `PrimaryFire (0)` even though the explosion belongs to the charge mode.
    fn overcharge_damage_kind() -> Kind {
        Kind::MicroHid {
            firing_mode: micro_hid_firing_mode::PRIMARY_FIRE,
            disintegrate: true,
        }
    }

    fn microhid_explode(
        &mut self,
        owner: ConnectionId,
        serial: u16,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Vec<Log> {
        let mut logs = Vec::new();
        let Some(state) = self.roles.get(&owner).copied().filter(|r| r.is_alive()) else {
            return logs;
        };
        let center = state.position;
        // `CheckIntercolLineOfSight`: doors in range take 350 grenade-type damage only
        // when the line to them is clear (or the first thing hit is the door itself).
        let attack_mask = self
            .physics
            .as_ref()
            .map(|p| p.layers.mask(&["Default", "Glass", "CCTV", "Door"]));
        let doors: Vec<u32> = self
            .door_targets
            .iter()
            .filter(|(id, pos)| {
                if crate::geometry::sqr_distance(**pos, center)
                    > microhid::EXPLOSION_RADIUS * microhid::EXPLOSION_RADIUS
                {
                    return false;
                }
                match (&self.physics, attack_mask) {
                    (Some(p), Some(mask)) => p
                        .raycast(
                            center,
                            crate::geometry::normalized(crate::geometry::sub(**pos, center)),
                            crate::geometry::length(crate::geometry::sub(**pos, center)),
                            mask,
                        )
                        .is_none_or(|h| h.group == **id),
                    _ => true,
                }
            })
            .map(|(id, _)| *id)
            .collect();
        for net_id in doors {
            self.pending_door_ops
                .push(crate::doors::DoorOp::DamageByNetId {
                    net_id,
                    damage: microhid::EXPLOSION_DOOR_DAMAGE,
                    damage_type: crate::doors::damage_type::GRENADE,
                });
        }
        // The room lights flicker.
        if let Some(room) = self.current_room(owner) {
            self.facility.flicker_room_lights(
                &self.schema,
                world,
                room,
                microhid::EXPLOSION_BLACKOUT,
                microhid::EXPLOSION_BLACKOUT,
            );
        }
        // The owner takes 125 disintegrating damage.
        if let Some(attacker) = self.attacker(owner, players) {
            let handler = DamageHandler {
                attacker: Some(attacker),
                damage: microhid::MicroHids::explosion_player_damage(),
                kind: Self::overcharge_damage_kind(),
            };
            let (outcome, _) =
                self.deal_damage(owner, handler, Some(owner), players, world, server, now);
            if outcome != crate::damage::Outcome::Nothing {
                logs.push(format!(
                    "connection {owner} overcharged the Micro-HID (serial {serial})"
                ));
            }
        }
        logs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `MicroHidDamageHandler.WriteAdditionalData` writes `FiringMode` before `Disintegrate`.
    #[test]
    fn overcharge_handler_keeps_the_primary_firing_mode_byte() {
        assert_eq!(
            Session::overcharge_damage_kind(),
            Kind::MicroHid {
                firing_mode: micro_hid_firing_mode::PRIMARY_FIRE,
                disintegrate: true,
            }
        );
    }
}
