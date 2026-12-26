use super::Session;
use super::plugins::decisions::{Subject, action};
use crate::doors::Interactor;
use crate::generators::Interaction as GeneratorInteraction;
use crate::objectives::{Completion, HubFootprint};
use crate::players::Players;
use sl_net::server::RELIABLE;
use sl_net::world::World;
use sl_net::{ConnectionId, MirrorServer};
use sl_proto::ObjectTemplate;

impl Session {
    /// Captures the display name and role at the moment an objective is completed.
    pub fn objective_hub(&self, conn: sl_net::ConnectionId) -> Option<HubFootprint> {
        let role = self.roles.get(&conn)?.role;
        Some(HubFootprint::new(
            self.nicknames
                .get(&conn)
                .cloned()
                .unwrap_or_else(|| "???".into()),
            role,
        ))
    }

    pub(super) fn send_objective(
        &self,
        completion: Completion,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let packet = completion.packet();
        for &conn in &self.order {
            if conn != sl_net::world::HOST_CONNECTION && server.is_ready(conn) {
                server.send_packed(conn, &packet, RELIABLE, now);
            }
        }
    }

    pub fn add_generator(
        &mut self,
        net_id: u32,
        template: &ObjectTemplate,
        position: [f32; 3],
        rotation: [f32; 4],
        now: f64,
    ) -> bool {
        self.generators
            .add(net_id, template, position, rotation, now)
    }

    pub fn generator_handles(&self, net_id: u32) -> bool {
        self.generators.handles(net_id)
    }

    /// `Scp079Recontainer.OnServerRoleChanged`: force every generator's `Engaged` flag.
    /// Returns false when no generators are registered.
    pub fn engage_all_generators(&mut self, world: &mut World) -> bool {
        let had_any = self.generators.has_any();
        for generator_net_id in self.generators.engage_all(world) {
            self.pending_world_events.push(
                crate::session::admin::PendingWorldEvent::GeneratorEngaged {
                    actor: None,
                    generator_net_id,
                },
            );
        }
        had_any
    }

    #[allow(clippy::too_many_arguments)]
    pub fn interact_generator(
        &mut self,
        conn: ConnectionId,
        net_id: u32,
        collider_id: u8,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> GeneratorInteraction {
        let Some(role) = self.roles.get(&conn).copied() else {
            return GeneratorInteraction::Ignored;
        };
        if !self.can_interact(conn) || players.get(conn).is_none() {
            return GeneratorInteraction::Ignored;
        }
        let interactor = Interactor {
            position: role.position,
            alive: role.is_alive(),
            permissions: self.door_permissions(conn),
            bypass: self.has_admin_flag(conn, crate::session::admin::admin_flag::BYPASS_MODE),
        };
        let Some(actor) = self.objective_hub(conn) else {
            return GeneratorInteraction::Ignored;
        };
        if let Some(on) = self.generators.next_state(
            net_id,
            collider_id,
            interactor,
            crate::roles::is_scp(role.role),
            now,
        ) {
            let subject = Subject {
                net_id,
                old_item: i32::from(collider_id),
                detail: i32::from(on),
                action: action::GENERATOR,
                ..Subject::default()
            };
            let player = players.get(conn).map_or(0, |player| player.net_id);
            if self.plugin_asker().acts(player, subject).is_none() {
                return GeneratorInteraction::Ignored;
            }
        }
        let (was_open, was_unlocked, was_any_activating) = self.generators.state_flags(net_id);
        let was_activating =
            collider_id == crate::generators::collider::SWITCH && was_any_activating;
        let (result, feedback) = self.generators.interact_with_feedback(
            net_id,
            collider_id,
            interactor,
            crate::roles::is_scp(role.role),
            conn,
            actor,
            now,
            world,
            server,
        );
        if let Some(feedback) = &feedback {
            self.on_keycard_permission_used(conn, feedback);
        }
        if collider_id == crate::generators::collider::SWITCH
            && matches!(result, GeneratorInteraction::Changed(_))
            && !was_activating
            && conn >= 0
            && world.get(net_id).is_some()
        {
            self.pending_world_events.push(
                crate::session::admin::PendingWorldEvent::GeneratorStarted {
                    conn,
                    generator_net_id: net_id,
                },
            );
        }
        if matches!(result, GeneratorInteraction::Changed(_))
            && conn >= 0
            && world.get(net_id).is_some()
        {
            let (now_open, now_unlocked, now_activating) = self.generators.state_flags(net_id);
            if collider_id == crate::generators::collider::DOOR && !was_unlocked && now_unlocked {
                self.pending_world_events.push(
                    crate::session::admin::PendingWorldEvent::GeneratorUnlocked {
                        conn,
                        generator_net_id: net_id,
                    },
                );
            }
            if collider_id == crate::generators::collider::DOOR && was_open != now_open {
                self.pending_world_events.push(
                    crate::session::admin::PendingWorldEvent::GeneratorDoorToggled {
                        conn,
                        generator_net_id: net_id,
                        opened: now_open,
                    },
                );
            }
            if was_any_activating && !now_activating {
                self.pending_world_events.push(
                    crate::session::admin::PendingWorldEvent::GeneratorActivationStopped {
                        conn,
                        generator_net_id: net_id,
                        via_cancel_button: collider_id
                            == crate::generators::collider::CANCEL_BUTTON,
                    },
                );
            }
        }
        result
    }

    pub(super) fn update_generators(
        &mut self,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
        simulation_dt: f32,
    ) {
        let events = self
            .generators
            .update_with_simulation(world, now, simulation_dt);
        for event in &events {
            if world.get(event.net_id).is_some() {
                self.pending_world_events.push(
                    crate::session::admin::PendingWorldEvent::GeneratorEngaged {
                        actor: event
                            .actor
                            .as_ref()
                            .map(|(conn, _)| *conn)
                            .filter(|conn| *conn >= 0),
                        generator_net_id: event.net_id,
                    },
                );
            }
        }
        let scp079_alive = self
            .roles
            .values()
            .any(|r| r.is_alive() && r.role == crate::roles::role::SCP_079);
        if !scp079_alive {
            return;
        }
        for event in events {
            let Some((_conn, actor)) = event.actor else {
                continue;
            };
            if let Some(wave) = self
                .spawnpoints
                .team(actor.role as i32)
                .and_then(|team| crate::respawn::Wave::for_team(team as u8))
            {
                // GeneratorActivatedObjective: 3 influence and 10 seconds while SCP-079 exists.
                self.waves.reward(wave, 10.0, 3.0);
            }
            self.send_objective(
                Completion::Generator {
                    actor,
                    influence: 3.0,
                    time: -10.0,
                },
                server,
                now,
            );
        }
    }

    pub(super) fn record_scp_pickup_objective(
        &mut self,
        conn: ConnectionId,
        item_type: i32,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let Some(actor) = self.objective_hub(conn) else {
            return;
        };
        let wave = self
            .roles
            .get(&conn)
            .and_then(|r| self.spawnpoints.team(r.role as i32))
            .and_then(|team| crate::respawn::Wave::for_team(team as u8));
        let consumable = self
            .inventories
            .as_ref()
            .is_some_and(|inv| inv.is_consumable(item_type));
        let time = if consumable { -2.0 } else { -5.0 };
        if let Some(wave) = wave {
            self.waves.reward(wave, -time as f64, 1.0);
        }
        self.send_objective(
            Completion::ScpItemPickup {
                actor,
                item_type: item_type as u8,
                influence: 1.0,
                time,
            },
            server,
            now,
        );
    }
}
