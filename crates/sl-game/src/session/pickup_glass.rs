//! CollisionDetectionPickup.ProcessCollision (stock 15.0 Dedicated): a normal
//! pickup's Info.WeightKg and the collision's relative linear speed determine
//! whether the exact BreakableGlass component it struck is damaged.

use sl_net::world::World;
use sl_physics::dynamics::MapContact;

use super::Session;
use crate::geometry::dot;
use crate::inventory::item;
use crate::roles::{role, role_name, team, team_of};

/// SCP-2176 calls the base collision handler only above its own activation
/// threshold. Other ordinary CollisionDetectionPickup subclasses use the base
/// gate; activated special projectiles have their separate simulation.
fn impact_damage(item_type: i32, weight_kg: f32, speed_squared: f32) -> Option<f32> {
    if !weight_kg.is_finite()
        || weight_kg <= 0.0
        || !speed_squared.is_finite()
        || speed_squared < 0.0
        || (item_type == item::SCP2176 && speed_squared < 42.25)
    {
        return None;
    }
    let energy = weight_kg * speed_squared / 2.0;
    (energy.is_finite() && energy > 15.0).then_some(energy * 0.4)
}

/// The collision-world mapping attributes Glass-layer window colliders to both
/// the window's network owner and its disable group. Never damage a neighbour
/// via a guessed ray, point or radius around the contact.
fn contacted_window(contact: MapContact, glass_layer: u8) -> Option<u32> {
    (contact.layer == glass_layer && contact.group != 0 && contact.group == contact.owner)
        .then_some(contact.group)
}

/// The exported component path is relative to its prefab identity; the
/// collision path includes the room. Unity's TryGetComponent is on the SAME
/// GameObject, not a component on a parent or sibling of that collider.
fn same_component_object(collider_path: &str, component_path: &str) -> bool {
    !component_path.is_empty()
        && (collider_path == component_path
            || collider_path
                .strip_suffix(component_path)
                .is_some_and(|prefix| prefix.ends_with('/')))
}

/// PreviousOwner.Role is a captured Footprint, not the current role. Protected
/// windows refuse SCP-team roles or roles without an existing template; an
/// unowned pickup has no valid previous human owner.
fn protected_window_refuses(previous_role: Option<i8>) -> bool {
    previous_role.is_none_or(|role_id| {
        role_id == role::NONE || role_name(role_id) == "?" || team_of(role_id) == team::SCPS
    })
}

impl Session {
    pub(super) fn publish_pickup_glass_damage(&mut self, world: &mut World) {
        let Some(glass_layer) = self
            .physics
            .as_ref()
            .and_then(|physics| physics.layers().index("Glass"))
        else {
            return;
        };
        for index in 0..self.runtime.physics_events.pickup_contacts.len() {
            let event = self.runtime.physics_events.pickup_contacts[index];
            let contact = event.contact;
            let Some(net_id) = contact
                .other_map
                .and_then(|map| contacted_window(map, glass_layer))
            else {
                continue;
            };
            let Some(window) = self.windows.windows.get(&net_id) else {
                continue;
            };
            if window.broken {
                continue;
            }
            let Some(component) = window.template.behaviours.get(window.component) else {
                continue;
            };
            let Some(map_contact) = contact.other_map else {
                continue;
            };
            let Some(collider_path) = self
                .physics
                .as_ref()
                .and_then(|physics| physics.map_contact_path(&map_contact))
            else {
                continue;
            };
            if !same_component_object(collider_path, &component.path) {
                continue;
            }
            // The extractor's collision_sounds presence (even for an empty list)
            // identifies the CollisionDetectionPickup base class. Armor/ammo
            // pickup classes do not execute this handler.
            let speed_squared = dot(
                contact.linear_relative_velocity,
                contact.linear_relative_velocity,
            );
            if self
                .inventories
                .as_ref()
                .and_then(|inventory| inventory.pickup_sound_range(event.item_type, speed_squared))
                .is_none()
            {
                continue;
            }
            let Some(weight) = self.searches.tracked_pickup_weight(contact.net_id) else {
                continue;
            };
            let Some(amount) = impact_damage(event.item_type, weight, speed_squared) else {
                continue;
            };
            let previous_role = self
                .searches
                .previous_owner(contact.net_id)
                .map(|(_, owner)| owner.role);
            if window.prevent_scps && protected_window_refuses(previous_role) {
                continue;
            }
            // Vanilla passes a null damage handler: no attacker credit, no
            // replacement of LastAttacker and no attacker damage hooks.
            self.windows.apply_damage(
                net_id,
                amount,
                false,
                &self.schema,
                world,
                self.physics.as_mut(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stock_pickup_energy_damage_boundary_and_override() {
        // Game fixture values, not a physical approximation of the item solver mass.
        assert_eq!(impact_damage(item::MEDKIT, 2.0, 15.0), None);
        assert_eq!(impact_damage(item::MEDKIT, 2.0, 20.0), Some(8.0));
        assert_eq!(impact_damage(item::MEDKIT, 1.0, 20.0), None);
        assert_eq!(impact_damage(item::GUN_COM15, 2.0, 20.0), Some(8.0));
        assert_eq!(impact_damage(item::SCP2176, 2.0, 20.0), None);
        assert_eq!(impact_damage(item::SCP2176, 2.0, 50.0), Some(20.0));
        assert_eq!(impact_damage(item::MEDKIT, f32::NAN, 50.0), None);
    }

    #[test]
    fn exact_window_group_and_previous_role_gate() {
        let identity = MapContact {
            group: 17,
            owner: 17,
            layer: 14,
            body: None,
            instance: 1,
            keycard_reader: None,
        };
        assert_eq!(contacted_window(identity, 14), Some(17));
        assert_eq!(
            contacted_window(
                MapContact {
                    owner: 18,
                    ..identity
                },
                14
            ),
            None
        );
        assert_eq!(
            contacted_window(
                MapContact {
                    layer: 2,
                    ..identity
                },
                14
            ),
            None
        );
        assert_eq!(
            contacted_window(
                MapContact {
                    group: 0,
                    owner: 0,
                    ..identity
                },
                14
            ),
            None
        );
        assert!(same_component_object("Room/Glass", "Glass"));
        assert!(same_component_object(
            "Room/All/Props/Glass",
            "All/Props/Glass"
        ));
        assert!(!same_component_object("Room/Glass/Child", "Glass"));
        assert!(!same_component_object("Room/ArmoredGlass", "Glass"));
        assert!(protected_window_refuses(None));
        assert!(protected_window_refuses(Some(role::SCP_079)));
        assert!(protected_window_refuses(Some(role::ZOMBIE_FLAMINGO)));
        assert!(protected_window_refuses(Some(role::NONE)));
        assert!(!protected_window_refuses(Some(role::SCIENTIST)));
    }
}
