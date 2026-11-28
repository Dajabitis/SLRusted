use sl_net::world::World;
use sl_net::{ConnectionId, MirrorServer};

use crate::damage::{DamageHandler, Outcome, translation};
use crate::effects::Effect as Status;
use crate::players::Players;
use crate::session::Session;
use crate::zones::room_name;

impl Session {
    /// Register a scene PocketDimensionTeleport after its identity has been instantiated.
    pub fn add_pocket_teleport(
        &mut self,
        net_id: u32,
        _template: &sl_proto::ObjectTemplate,
        position: [f32; 3],
        _rotation: [f32; 4],
        radius: f32,
    ) {
        self.pocket_dimension.add_teleport(net_id, position, radius);
    }

    pub fn remove_pocket_teleport(&mut self, net_id: u32) {
        self.pocket_dimension.remove_teleport(net_id);
    }

    /// Register a spawned pickup already tracked by Searches after it enters Pocket.
    pub fn add_pocket_item(
        &mut self,
        net_id: u32,
        rarity: usize,
        return_position: [f32; 3],
        now: f64,
    ) {
        self.pocket_dimension
            .add_item(net_id, rarity, return_position, now);
    }

    pub fn remove_pocket_item(&mut self, net_id: u32) {
        self.pocket_dimension.remove_item(net_id);
    }

    /// Process `Scp106PocketItemManager.Update` recycle/return actions. The pickup position is
    /// changed on the authoritative object; subsequent spawn snapshots carry the returned pose.
    pub fn update_pocket_items(
        &mut self,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Vec<crate::pocket_dimension::ItemAction> {
        let actions = self.pocket_dimension.take_item_actions(now);
        for action in &actions {
            match *action {
                crate::pocket_dimension::ItemAction::Warn { .. } => {}
                crate::pocket_dimension::ItemAction::Destroy { net_id } => {
                    self.searches.forget_pickup(net_id);
                    world.destroy(server, net_id, now);
                    self.pocket_dimension.remove_item(net_id);
                }
                crate::pocket_dimension::ItemAction::Return { net_id, position } => {
                    if let Some(object) = world.get_mut(net_id) {
                        object.position = position;
                        if let Some(dynamics) = self
                            .physics
                            .as_mut()
                            .and_then(sl_physics::PhysicsWorld::dynamics_mut)
                        {
                            dynamics.teleport(net_id, position, object.rotation);
                        }
                    }
                    self.pocket_dimension.remove_item(net_id);
                }
            }
        }
        actions
    }

    /// Called by SCP-106's validated attack subroutine after the target receives its initial hit.
    /// A target already carrying Corroding is captured on the next successful hit.
    pub fn capture_in_pocket_dimension(
        &mut self,
        victim: ConnectionId,
        pocket_position: [f32; 3],
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let Some(position) = self
            .roles
            .get(&victim)
            .filter(|r| r.is_alive())
            .map(|r| r.position)
        else {
            return false;
        };
        if !self.teleport(victim, pocket_position, server, now) {
            return false;
        }
        self.pocket_dimension.capture(victim, position, now);
        self.effects
            .enable_until_disabled(victim, Status::PocketCorroding, now, players, world);
        true
    }

    /// `PocketDimensionTeleport.DebugBool = ...` from `pddebug`.
    /// `PocketDimensionTeleport.RefreshExit` (`setconfig PD_REFRESH_EXIT`); the original
    /// writes the static but never reads it in 14.2.9.
    pub fn set_pocket_dimension_refresh_exit(&mut self, value: bool) {
        self.pocket_dimension.refresh_exit = value;
    }

    pub fn set_pocket_dimension_debug(&mut self, debug: bool) {
        self.pocket_dimension.set_debug(debug);
    }

    /// The toggle half of `pddebug`.
    pub fn toggle_pocket_dimension_debug(&mut self) -> bool {
        self.pocket_dimension.toggle_debug()
    }

    /// Process one trigger enter after checking the victim's role and active time.
    #[allow(clippy::too_many_arguments)]
    pub fn pocket_dimension_trigger(
        &mut self,
        victim: ConnectionId,
        teleport_id: u32,
        debug: bool,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
        doors: Option<&crate::doors::Doors>,
    ) -> bool {
        let Some(action) = self.pocket_dimension.trigger(
            teleport_id,
            self.warhead
                .as_ref()
                .is_some_and(crate::warhead::Warhead::detonated),
            debug,
        ) else {
            return false;
        };
        match action {
            crate::pocket_dimension::TriggerAction::Exit => {
                let capture = self
                    .pocket_dimension
                    .escaped(victim)
                    .or_else(|| self.roles.get(&victim).map(|r| r.position));
                let Some(capture) = capture else {
                    return false;
                };
                // `Scp106PocketExitFinder.GetBestExitPosition`: a safe pose in the capture
                // room's zone, else the capture position itself.
                let position = self.pocket_exit_position(victim, capture, doors);
                let returned = self.teleport(victim, position, server, now);
                if returned {
                    self.effects
                        .disable(victim, Status::PocketCorroding, players, world);
                    // Corroding is disabled on a successful exit too.
                    self.effects
                        .disable(victim, Status::Corroding, players, world);
                    // `PocketDimensionTeleport`: Disabled uses addDuration: true.
                    self.effects.extend_state(
                        victim,
                        Status::Disabled,
                        1,
                        10.0,
                        now,
                        players,
                        world,
                    );
                    self.effects.enable_until_disabled(
                        victim,
                        Status::Traumatized,
                        now,
                        players,
                        world,
                    );
                }
                returned
            }
            crate::pocket_dimension::TriggerAction::Kill => {
                self.pocket_dimension.decayed(victim);
                self.effects
                    .disable(victim, Status::PocketCorroding, players, world);
                self.kill(
                    victim,
                    &DamageHandler::universal(crate::damage::KILL, translation::POCKET_DECAY),
                    players,
                    world,
                    server,
                    now,
                )
            }
        }
    }

    /// `Scp106PocketExitFinder.GetBestExitPosition`: a random safe pose among the passable
    /// connectors and doors of the capture room's zone (far from the SCPs), else the capture
    /// position. Without a collision world or poses the capture position stands.
    pub fn pocket_exit_position(
        &self,
        victim: ConnectionId,
        capture: [f32; 3],
        doors: Option<&crate::doors::Doors>,
    ) -> [f32; 3] {
        let Some(physics) = self.physics.as_ref() else {
            return capture;
        };
        let Some(room) = self.rooms.room_at(capture, Some(physics)) else {
            return capture;
        };
        let zone = self.rooms.room_zone(room);
        let poses = self.pocket_exit_poses(doors, zone);
        if poses.is_empty() {
            return capture;
        }
        let mut rng = rand::thread_rng();
        let Some(pose) = self.pocket_exit_pose(&poses, &mut rng) else {
            return capture;
        };
        let (radius, height) = self.character_size(victim);
        crate::pocket_exit::safe_position_for_pose(
            &pose,
            crate::pocket_exit::raycast_range(zone),
            radius,
            height,
            physics,
            &mut rng,
        )
    }

    /// `PocketCorroding.OnTick`: escalating damage while the victim remains in Pocket.
    pub fn update_pocket_dimension(
        &mut self,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
        doors: Option<&crate::doors::Doors>,
    ) -> Vec<(ConnectionId, Outcome, f32)> {
        let mut outcomes = Vec::new();
        let positions: std::collections::HashMap<_, _> = self
            .roles
            .iter()
            .filter_map(|(&conn, state)| {
                (state.is_alive() && self.fpc.contains_key(&conn)).then_some((conn, state.position))
            })
            .collect();
        let entries = self.pocket_dimension.trigger_entries(&positions);
        for (victim, teleport_id) in entries {
            if !self
                .role_started_at
                .get(&victim)
                .is_some_and(|started| now - *started >= 1.0)
            {
                continue;
            }
            let debug = self.pocket_dimension.debug();
            self.pocket_dimension_trigger(
                victim,
                teleport_id,
                debug,
                players,
                world,
                server,
                now,
                doors,
            );
        }
        // `PocketCorroding.OnTick` only damages while the victim's last known room is Pocket;
        // outside it the effect disables itself (and the captive is released).
        let pocket_rooms = self.rooms_named(room_name::POCKET);
        for (victim, amount) in self.pocket_dimension.take_damage_ticks(now) {
            let in_pocket = self.roles.get(&victim).is_some_and(|r| r.is_alive())
                && self
                    .current_room(victim)
                    .is_some_and(|room| pocket_rooms.contains(&room));
            if !in_pocket {
                self.pocket_dimension.decayed(victim);
                self.effects
                    .disable(victim, Status::PocketCorroding, players, world);
                continue;
            }
            let (outcome, actual) = self.deal_damage(
                victim,
                DamageHandler::universal(amount, translation::POCKET_DECAY),
                None,
                players,
                world,
                server,
                now,
            );
            if matches!(outcome, Outcome::Death) {
                self.pocket_dimension.decayed(victim);
                self.effects
                    .disable(victim, Status::PocketCorroding, players, world);
            }
            outcomes.push((victim, outcome, actual));
        }
        outcomes
    }
}
