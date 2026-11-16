//! Shared registration and room-object interactions.

use super::Session;
use sl_net::{ConnectionId, MirrorServer, world::World};
use sl_proto::ObjectTemplate;

impl Session {
    #[allow(clippy::too_many_arguments)]
    pub fn register_facility_object(
        &mut self,
        id: u32,
        template: &ObjectTemplate,
        position: [f32; 3],
        rotation: [f32; 4],
        room: Option<usize>,
        world: &mut World,
    ) {
        self.facility
            .add(id, template, position, rotation, room, &self.schema, world);
        self.add_intercom(id, template, position);
        self.add_workstation(id, template, position, rotation);
        if template.behaviour_index("TeslaGate").is_some()
            && let Err(error) = self.add_tesla(id, template, position, rotation)
        {
            eprintln!("Tesla Gate unavailable at net id {id}: {error}");
        }
    }

    pub fn coffee_handles(&self, id: u32) -> bool {
        self.facility.coffee_handles(id)
    }

    pub fn interact_coffee(
        &mut self,
        conn: ConnectionId,
        target: u32,
        collider: u8,
        world: &mut World,
    ) -> bool {
        if !self.can_interact(conn) {
            return true;
        }
        let Some(role) = self.roles.get(&conn) else {
            return true;
        };
        if let Some(curve) =
            self.facility
                .drink(&self.schema, world, conn, target, collider, role.position)
        {
            // Coffee: TotalRegenerationTime=15, TotalHpToRegenerate=50.
            self.medicines
                .add_regeneration(conn, curve, 15.0, 50.0, self.simulation_now);
        }
        true
    }

    pub fn blackout(&mut self, room: Option<usize>, seconds: f32, world: &mut World) -> usize {
        self.facility.blackout(&self.schema, world, room, seconds)
    }

    pub fn set_room_color(&mut self, room: Option<usize>, color: [f32; 4], world: &mut World) {
        self.facility.set_color(&self.schema, world, room, color);
    }

    pub fn destroy_scp244_for_warhead(
        &mut self,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> usize {
        self.searches.destroy_scp244_pickups(world, server, now)
    }
}
