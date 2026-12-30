//! What a plugin's ray meets, by the object that the collider belongs to, and what plugins do
//! with lockers and the warhead's panels.

use sl_net::MirrorServer;
use sl_net::world::World;

use crate::doors::Doors;
use crate::geometry::{normalized, sqr_distance};
use crate::session::Session;

/// How far a collider may be from the point of its interactable, for one that stands open too.
const REACH: f32 = 3.0;

/// A collider of the map that a ray has met.
pub(crate) struct Met<'a> {
    /// From the root of its prefab.
    pub path: &'a str,
    pub point: [f32; 3],
}

/// How well an object fits to a [`Met`]. Prefabs repeat the same names, so the place counts too.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Fit {
    path_length: usize,
    distance: f32,
}

impl Fit {
    /// The deeper object first, as the components of a parent come later, then the closer one.
    pub(crate) fn is_better(&self, other: &Self) -> bool {
        self.path_length > other.path_length
            || (self.path_length == other.path_length && self.distance < other.distance)
    }
}

impl Met<'_> {
    /// Whether the collider is on or below the object at `path`, which is at `point`. The path may
    /// start anywhere below the root of the prefab.
    pub(crate) fn fit(&self, path: &str, point: [f32; 3]) -> Option<Fit> {
        let distance = sqr_distance(self.point, point);
        let starts = |at: usize| at == 0 || self.path.as_bytes()[at - 1] == b'/';
        let ends = |at: usize| at == self.path.len() || self.path.as_bytes()[at] == b'/';
        let is_part = !path.is_empty()
            && distance <= REACH * REACH
            && self
                .path
                .match_indices(path)
                .any(|(at, _)| starts(at) && ends(at + path.len()));
        is_part.then_some(Fit {
            path_length: path.len(),
            distance,
        })
    }
}

/// What a ray has met. The meaning of [`Aim::part`] depends on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum AimKind {
    Map,
    /// The leaf of a door. The part is the door component.
    Door,
    DoorButton,
    /// The part is the elevator group.
    ElevatorPanel,
    /// The part is the chamber, or -1.
    Locker,
    /// At the silo. The part is the collider id, or -1.
    WarheadLever,
    /// On the surface.
    WarheadStart,
    /// The part is the item type.
    Pickup,
    Projectile,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Aim {
    pub kind: AimKind,
    pub net_id: u32,
    pub part: i32,
    /// The name of the object, as Unity has it.
    pub name: String,
    pub point: [f32; 3],
    pub normal: [f32; 3],
    pub distance: f32,
    pub layer: u8,
    pub group: u32,
}

impl Session {
    /// `Physics.Raycast` with everything but players in the way.
    pub fn plugin_aim(
        &self,
        origin: [f32; 3],
        direction: [f32; 3],
        max_distance: f32,
        mask: u32,
        doors: &Doors,
        world: &World,
    ) -> Option<Aim> {
        let wall = self.plugin_raycast(origin, direction, max_distance, mask);
        let direction = normalized(direction);
        let reach = wall.map_or(max_distance, |hit| hit.distance);
        let dynamics = self.physics.as_ref().and_then(|p| p.dynamics());
        let item = dynamics
            .and_then(|d| d.raycast_items(origin, direction, reach, mask))
            .into_iter()
            .chain(self.grenades.raycast(origin, direction, reach, mask))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((net_id, distance, normal)) = item {
            return self
                .aim_at_item(net_id, world)
                .map(|(kind, item, name, layer)| Aim {
                    kind,
                    net_id,
                    part: item,
                    name,
                    point: std::array::from_fn(|k| origin[k] + direction[k] * distance),
                    normal,
                    distance,
                    layer,
                    group: 0,
                });
        }
        let hit = wall?;
        let physics = self.physics.as_ref()?;
        let path = physics.instance(hit.instance)?.path.as_str();
        let met = Met {
            path,
            point: hit.point,
        };
        let is_button = physics.layers().index("InteractableNoPlayerCollision") == Some(hit.layer);
        let (kind, net_id, part) = self.owner_of(&met, is_button, doors);
        Some(Aim {
            kind,
            net_id,
            part,
            name: path.rsplit('/').next().unwrap_or_default().to_owned(),
            point: hit.point,
            normal: hit.normal,
            distance: hit.distance,
            layer: hit.layer,
            group: hit.group,
        })
    }

    fn aim_at_item(&self, net_id: u32, world: &World) -> Option<(AimKind, i32, String, u8)> {
        world.get(net_id)?;
        let layers = self.physics.as_ref()?.layers();
        let layer = |name: &str| layers.index(name).unwrap_or_default();
        if let Some(projectile) = self.grenades.active.iter().find(|p| p.net_id == net_id) {
            let config = self.grenades.configs.get(&projectile.item)?;
            let layer = config.raw.projectile.layer.unwrap_or(layer("Grenade"));
            let name = config.template.object.clone();
            return Some((AimKind::Projectile, projectile.item, name, layer));
        }
        let item = self.searches.pickup_item(net_id)?;
        let name = self.searches.template(item)?.0.object.clone();
        let layer = layer("InteractableNoPlayerCollision");
        Some((AimKind::Pickup, item, name, layer))
    }

    /// Whose a collider of the map is.
    fn owner_of(&self, met: &Met, is_button: bool, doors: &Doors) -> (AimKind, u32, i32) {
        let mut best = None;
        let mut offer = |fit: Fit, found| {
            if best.is_none_or(|(known, _)| fit.is_better(&known)) {
                best = Some((fit, found));
            }
        };
        if let Some((fit, (net_id, component))) = doors.interactable_at(met) {
            offer(
                fit,
                match self.elevators.group_of(net_id) {
                    Some(group) => (AimKind::ElevatorPanel, net_id, group),
                    None if is_button => (AimKind::DoorButton, net_id, component as i32),
                    None => (AimKind::Door, net_id, component as i32),
                },
            );
        }
        if let Some((fit, net_id)) = self.elevators.inner_panel_at(met)
            && let Some(group) = self.elevators.group_of(net_id)
        {
            offer(fit, (AimKind::ElevatorPanel, net_id, group));
        }
        if let Some((fit, net_id, chamber)) = self.lockers.interactable_at(met) {
            offer(
                fit,
                (AimKind::Locker, net_id, chamber.map_or(-1, i32::from)),
            );
        }
        if let Some((fit, net_id, is_silo, button)) = self.warhead_panels.interactable_at(met) {
            let kind = if is_silo {
                AimKind::WarheadLever
            } else {
                AimKind::WarheadStart
            };
            offer(fit, (kind, net_id, button.map_or(-1, i32::from)));
        }
        best.map_or((AimKind::Map, 0, 0), |(_, found)| found)
    }

    /// `LockerChamber.SetDoor`, then `RefreshOpenedSyncvar`. False without such a door.
    pub fn plugin_set_locker(
        &mut self,
        net_id: u32,
        chamber: u8,
        open: bool,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let index = usize::from(chamber);
        let Some(known) = self
            .lockers
            .facts(net_id, now)
            .and_then(|(_, chambers)| chambers.get(index).copied())
        else {
            return false;
        };
        if known.open == open {
            return true;
        }
        let result = self.lockers.toggle(world, net_id, index, now);
        self.locker_toggled(net_id, &result, world, server, now);
        use crate::lockers::LockerInteraction;
        matches!(
            result,
            LockerInteraction::Toggled { .. } | LockerInteraction::DrawerToggled { .. }
        )
    }

    /// `Locker.RpcPlayDenied`.
    pub fn plugin_deny_locker(
        &self,
        net_id: u32,
        chamber: u8,
        permissions: u16,
        world: &World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        self.lockers
            .play_denied(world, server, net_id, chamber, permissions, now)
    }

    /// `AlphaWarheadActivationPanel.IsUnlocked`.
    pub fn warhead_unlocked(&self) -> bool {
        self.warhead_panels.is_unlocked()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_fits_to_whole_names_only_and_the_deeper_object_wins() {
        let met = Met {
            path: "LCZ_Armory/Gun Locker (1)/Chamber/Door",
            point: [0.0; 3],
        };
        let near = [0.5, 0.0, 0.0];
        assert_eq!(met.fit("Gun Locker", near), None);
        assert_eq!(met.fit("Chamber/Door", [4.0, 0.0, 0.0]), None);
        assert_eq!(met.fit("", near), None);
        let locker = met.fit("Gun Locker (1)", near).unwrap();
        let chamber = met.fit("Gun Locker (1)/Chamber", [1.0, 0.0, 0.0]).unwrap();
        assert!(chamber.is_better(&locker) && !locker.is_better(&chamber));
        let closer = met.fit("Gun Locker (1)", [0.1, 0.0, 0.0]).unwrap();
        assert!(closer.is_better(&locker));
    }
}
