//! Stock KeycardPickup collision behavior for authentic game-map reader contacts.

use super::Session;
use crate::doors::Doors;
use sl_net::{MirrorServer, world::World};
use std::collections::HashSet;

impl Session {
    /// Owner tick only, after update_pickup_dynamics has produced contacts.
    /// No input/RPC path and no nearest-door or position-based fallback.
    pub fn process_thrown_keycard_contacts(
        &mut self,
        world: &mut World,
        server: &mut MirrorServer,
        doors: &mut Doors,
        now: f64,
    ) {
        let Some(inventories) = self.inventories.as_ref() else {
            return;
        };
        let mut seen = HashSet::new();
        for event in self.runtime.physics_events.pickup_contacts() {
            let contact = event.contact;
            let Some(map) = contact.other_map else {
                continue;
            };
            let Some(reader) = map.keycard_reader else {
                continue;
            };
            if map.group == 0 || contact.other_item.is_some() {
                continue;
            }
            let Some(serial) = self.searches.pickup_serial(contact.net_id) else {
                continue;
            };
            if world.get(contact.net_id).is_none()
                || self.searches.pickup_item(contact.net_id) != Some(event.item_type)
                || !seen.insert((contact.net_id, map.group, reader))
            {
                continue;
            }
            let Some(permissions) = inventories.thrown_keycard_permissions(event.item_type, serial)
            else {
                continue;
            };
            doors.thrown_keycard_contact(world, server, map.group, reader, permissions, now);
        }
    }
}
