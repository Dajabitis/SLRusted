//! Player actions that only plugins use: a grenade explosion on a player, a kill with its own
//! death text, a role that only the others are told, and hiding a player completely.

use std::collections::{HashMap, HashSet};

use mirror_proto::{NetworkWriter, pack};
use sl_net::server::RELIABLE;
use sl_net::world::{HOST_CONNECTION, World};
use sl_net::{ConnectionId, MirrorServer};

use super::Session;
use crate::damage::{DamageHandler, Outcome, explosion_type};
use crate::players::Players;
use crate::roles::{PlayerRole, role};

/// What plugins changed about how the others see a player. Ends with the role or the connection.
#[derive(Default)]
pub(super) struct PluginPlayers {
    fake_roles: HashMap<ConnectionId, i8>,
    ghosts: HashSet<ConnectionId>,
}

impl Session {
    /// `ExplosionUtils.ServerExplode(hub, ExplosionType.Grenade)`: a frag grenade goes off where
    /// the player stands, with that player as the attacker.
    pub fn plugin_explode(
        &mut self,
        conn: ConnectionId,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let Some(position) = self
            .roles
            .get(&conn)
            .filter(|state| state.is_alive())
            .map(|state| state.position)
        else {
            return false;
        };
        let Some(attacker) = self.attacker(conn, players) else {
            return false;
        };
        self.explode_consumable(
            position,
            explosion_type::GRENADE,
            conn,
            &attacker,
            players,
            world,
            server,
            now,
        );
        self.drain_effect_changes(server, players);
        true
    }

    /// `PlayerStats.KillPlayer(new CustomReasonDamageHandler(reason))`.
    pub fn plugin_kill(
        &mut self,
        conn: ConnectionId,
        reason: &str,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let handler = DamageHandler::custom_reason_kill(reason);
        let (outcome, _) = self.deal_damage(conn, handler, None, players, world, server, now);
        self.drain_effect_changes(server, players);
        outcome == Outcome::Death
    }

    /// Tells everyone but the player that the player has another role; `None` tells the real one
    /// again. Only roles with a body can be disguised, and the next role change ends it.
    pub fn plugin_set_fake_role(
        &mut self,
        conn: ConnectionId,
        fake: Option<i8>,
        players: &Players,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let Some(state) = self.roles.get(&conn) else {
            return false;
        };
        match fake {
            Some(fake) => {
                if !crate::roles::is_fpc(state.role)
                    || fake == role::NONE
                    || !crate::roles::is_supported(fake)
                {
                    return false;
                }
                self.plugin_players.fake_roles.insert(conn, fake);
            }
            None => {
                if self.plugin_players.fake_roles.remove(&conn).is_none() {
                    return true;
                }
            }
        }
        let Some(target) = players.get(conn) else {
            return false;
        };
        // The others build a new body, so they need the whole movement state again.
        self.clear_sent_position(conn);
        let (state, zombie) = self.role_for_others(conn, self.role_with_live_yaw(conn));
        for &receiver in &self.order {
            if receiver == HOST_CONNECTION || receiver == conn || !server.is_ready(receiver) {
                continue;
            }
            let mut w = NetworkWriter::new();
            crate::roles::write_role_sync(
                &mut w,
                target.net_id,
                &state,
                false,
                self.gameplay_data(receiver),
                &self.waypoints,
                zombie,
            );
            let message = pack(self.network.role_sync_id, w.as_bytes());
            server.send_packed(receiver, &message, RELIABLE, now);
        }
        true
    }

    /// The role and zombie data everyone but the player is sent.
    pub(super) fn role_for_others(
        &self,
        conn: ConnectionId,
        state: PlayerRole,
    ) -> (PlayerRole, Option<(u16, bool)>) {
        let Some(&fake) = self.plugin_players.fake_roles.get(&conn) else {
            return (state, self.zombie_health.get(&conn).copied());
        };
        let max_health = self.health.get(&conn).map_or(0.0, |h| h.max_health);
        (
            PlayerRole {
                role: fake,
                unit_name_id: 0,
                ..state
            },
            Some((max_health.ceil() as u16, true)),
        )
    }

    /// Hides a living player from the others: no body, no place in the spectator list, no
    /// proximity voice, no damage and no reaction from Tesla gates.
    pub fn plugin_set_ghost(
        &mut self,
        conn: ConnectionId,
        ghost: bool,
        players: &Players,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let Some(state) = self.roles.get(&conn) else {
            return false;
        };
        if ghost && !crate::roles::is_fpc(state.role) {
            return false;
        }
        let changed = if ghost {
            self.plugin_players.ghosts.insert(conn)
        } else {
            self.plugin_players.ghosts.remove(&conn)
        };
        if changed {
            self.set_spectatable_hidden(conn, ghost, players, server, now);
        }
        true
    }

    pub fn is_ghost(&self, conn: ConnectionId) -> bool {
        self.plugin_players.ghosts.contains(&conn)
    }

    /// Every `(receiver, target)` pair of a ghost.
    pub(super) fn add_ghost_pairs(&self, hidden: &mut HashSet<(ConnectionId, ConnectionId)>) {
        for &ghost in &self.plugin_players.ghosts {
            hidden.extend(self.order.iter().map(|&receiver| (receiver, ghost)));
        }
    }

    pub(super) fn end_plugin_appearance(
        &mut self,
        conn: ConnectionId,
        players: &Players,
        server: &mut MirrorServer,
        now: f64,
    ) {
        self.plugin_players.fake_roles.remove(&conn);
        if self.plugin_players.ghosts.remove(&conn) {
            self.set_spectatable_hidden(conn, false, players, server, now);
        }
    }

    pub(super) fn forget_plugin_appearance(&mut self, conn: ConnectionId) {
        self.plugin_players.fake_roles.remove(&conn);
        self.plugin_players.ghosts.remove(&conn);
    }
}
