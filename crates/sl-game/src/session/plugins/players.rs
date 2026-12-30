//! Player actions that only plugins use: a grenade explosion on a player, a kill with its own
//! death text, a role that only the others are told, hiding a player completely, lines in a
//! player's own console and texts on a player's screen.

use std::collections::{HashMap, HashSet};

use mirror_proto::{NetworkWriter, pack};
use sl_net::server::RELIABLE;
use sl_net::world::{HOST_CONNECTION, World};
use sl_net::{ConnectionId, MirrorServer};

use crate::damage::{DamageHandler, Outcome, explosion_type};
use crate::displaykit::{
    Element, Length, ObserverStatus, StyleColor, StyleEnum, StyleLength, StyleScale, StyleTranslate,
};
use crate::players::Players;
use crate::roles::{PlayerRole, role};
use crate::session::Session;

/// What plugins changed about how the others see a player. Ends with the role or the connection.
#[derive(Default)]
pub(in crate::session) struct PluginPlayers {
    fake_roles: HashMap<ConnectionId, i8>,
    /// Roles that only one player is told, by `(player, viewer)`. They go before `fake_roles`.
    seen_roles: HashMap<(ConnectionId, ConnectionId), SeenRole>,
    ghosts: HashSet<ConnectionId>,
    /// `(player, text, color)` for the players' own consoles.
    console: Vec<(ConnectionId, String, String)>,
    /// Lines for the server console.
    commands: Vec<String>,
    /// Texts on screens, by canvas.
    texts: HashMap<i32, ScreenText>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SeenRole {
    pub role: i8,
    /// For roles with a unit name. `None` keeps the player's own unit, if there is one.
    pub unit_name_id: Option<u8>,
}

struct ScreenText {
    conn: ConnectionId,
    element: i32,
    changed: bool,
}

/// Where a plugin's text stands on the screen. `None` leaves the client's default.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TextPlace {
    pub top: Option<Length>,
    pub right: Option<Length>,
    pub bottom: Option<Length>,
    pub left: Option<Length>,
    /// Moves the text by a part of its own size.
    pub translate: Option<(Length, Length)>,
    pub font_size: Option<Length>,
    /// `UnityEngine.TextAnchor`.
    pub align: Option<i32>,
    /// `DisplayKit.Enums.FontType`.
    pub font: u8,
    pub margin_left: Option<Length>,
    /// Red, green, blue and alpha from 0 to 1.
    pub color: Option<[f32; 4]>,
    pub scale: Option<f32>,
}

impl TextPlace {
    fn apply(&self, label: &mut Element) {
        if let Some(top) = self.top {
            label.set_position_top(StyleLength::value(top));
        }
        if let Some(right) = self.right {
            label.set_position_right(StyleLength::value(right));
        }
        if let Some(bottom) = self.bottom {
            label.set_position_bottom(StyleLength::value(bottom));
        }
        if let Some(left) = self.left {
            label.set_position_left(StyleLength::value(left));
        }
        if let Some((x, y)) = self.translate {
            label.set_transform_translate(StyleTranslate::value(x, y, 0.0));
        }
        if let Some(size) = self.font_size {
            label.set_text_font_size(StyleLength::value(size));
        }
        if let Some(align) = self.align {
            label.set_text_align(StyleEnum::value(align));
        }
        label.set_text_font(self.font);
        if let Some(margin) = self.margin_left {
            label.set_spacing_margin_left(StyleLength::value(margin));
        }
        if let Some(color) = self.color {
            label.set_text_color(StyleColor::value(color));
        }
        if let Some(scale) = self.scale {
            label.set_transform_scale(StyleScale::value([scale; 2]));
        }
    }
}

impl Session {
    /// `StaminaStat.CurValue`, for roles that have it.
    pub fn plugin_stamina(&self, conn: ConnectionId) -> Option<f32> {
        self.motors.get(&conn).map(|motor| motor.stamina())
    }

    pub fn plugin_set_stamina(&mut self, conn: ConnectionId, value: f32) -> bool {
        let motor = self.motors.get_mut(&conn);
        motor.map(|motor| motor.set_stamina(value)).is_some()
    }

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
        for &receiver in &self.order {
            if receiver != HOST_CONNECTION && receiver != conn && server.is_ready(receiver) {
                self.tell_role(conn, target.net_id, receiver, server, now);
            }
        }
        true
    }

    /// `FpcServerPositionDistributor.RoleSyncEvent`: tells one viewer that the player has another
    /// role; `None` tells what the others are told. Ends as [`Self::plugin_set_fake_role`].
    pub fn plugin_set_seen_role(
        &mut self,
        conn: ConnectionId,
        viewer: ConnectionId,
        seen: Option<SeenRole>,
        players: &Players,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let key = (conn, viewer);
        if self.plugin_players.seen_roles.get(&key) == seen.as_ref() {
            return true;
        }
        let (Some(state), Some(target)) = (self.roles.get(&conn), players.get(conn)) else {
            return false;
        };
        if conn == viewer || viewer == HOST_CONNECTION || !server.is_ready(viewer) {
            return false;
        }
        match seen {
            Some(seen) => {
                if !crate::roles::is_fpc(state.role)
                    || seen.role == role::NONE
                    || !crate::roles::is_supported(seen.role)
                {
                    return false;
                }
                self.plugin_players.seen_roles.insert(key, seen);
            }
            None => {
                self.plugin_players.seen_roles.remove(&key);
            }
        }
        if let Some(history) = self.sent.get_mut(&viewer) {
            history.remove(&conn);
        }
        self.tell_role(conn, target.net_id, viewer, server, now);
        true
    }

    /// `FpcServerPositionDistributor.SendRole` to someone other than the player.
    fn tell_role(
        &self,
        conn: ConnectionId,
        net_id: u32,
        viewer: ConnectionId,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let (state, zombie) = self.role_for(conn, viewer, self.role_with_live_yaw(conn));
        let mut w = NetworkWriter::new();
        crate::roles::write_role_sync(
            &mut w,
            net_id,
            &state,
            false,
            self.gameplay_data(viewer),
            &self.waypoints,
            zombie,
        );
        let message = pack(self.network.role_sync_id, w.as_bytes());
        server.send_packed(viewer, &message, RELIABLE, now);
    }

    /// The role and zombie data that `viewer`, who is not the player, is sent.
    pub(in crate::session) fn role_for(
        &self,
        conn: ConnectionId,
        viewer: ConnectionId,
        state: PlayerRole,
    ) -> (PlayerRole, Option<(u16, bool)>) {
        let plugin = &self.plugin_players;
        let (fake, unit_name_id) = match (
            plugin.seen_roles.get(&(conn, viewer)),
            plugin.fake_roles.get(&conn),
        ) {
            (Some(seen), _) => (seen.role, seen.unit_name_id.unwrap_or(state.unit_name_id)),
            (None, Some(&fake)) => (fake, 0),
            (None, None) => return (state, self.zombie_health.get(&conn).copied()),
        };
        let max_health = self.health.get(&conn).map_or(0.0, |h| h.max_health);
        (
            PlayerRole {
                role: fake,
                unit_name_id,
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
    pub(in crate::session) fn add_ghost_pairs(
        &self,
        hidden: &mut HashSet<(ConnectionId, ConnectionId)>,
    ) {
        for &ghost in &self.plugin_players.ghosts {
            hidden.extend(self.order.iter().map(|&receiver| (receiver, ghost)));
        }
    }

    /// `GameConsoleTransmission.SendToClient`, sent by the caller of [`Self::take_plugin_console`].
    pub fn plugin_console(&mut self, conn: ConnectionId, text: String, color: String) {
        self.plugin_players.console.push((conn, text, color));
    }

    /// `ServerConsole.EnterCommand`, run by the caller of [`Self::take_plugin_commands`].
    pub fn plugin_command(&mut self, line: String) {
        self.plugin_players.commands.push(line);
    }

    pub fn take_plugin_commands(&mut self) -> Vec<String> {
        std::mem::take(&mut self.plugin_players.commands)
    }

    pub fn take_plugin_console(&mut self) -> Vec<(ConnectionId, String, String)> {
        std::mem::take(&mut self.plugin_players.console)
    }

    /// The net id of the player that a spectator watches.
    pub fn spectated_net_id(&self, conn: ConnectionId) -> Option<u32> {
        self.spectating
            .target_of(conn)
            .filter(|target| *target != 0)
    }

    /// Puts a text on one player's screen, on a canvas of its own whose id is returned.
    pub fn plugin_show_text(
        &mut self,
        conn: ConnectionId,
        text: &str,
        place: &TextPlace,
        server: &mut MirrorServer,
        now: f64,
    ) -> Option<i32> {
        // `Position.Absolute`.
        let absolute = StyleEnum::value(1);
        let percent = |value| StyleLength::value(Length { value, unit: 1 });
        let canvas = self.display_canvas_create();
        let root = self.display_canvas_element_mut(canvas, canvas)?;
        root.set_position_position(absolute);
        root.set_position_top(percent(0.0));
        root.set_position_left(percent(0.0));
        root.set_size_width(percent(100.0));
        root.set_size_height(percent(100.0));
        let element = self.display_canvas_add_text(server, now, canvas, canvas, text)?;
        let label = self.display_canvas_element_mut(canvas, element)?;
        label.set_position_position(absolute);
        place.apply(label);
        self.display_canvas_spawn_to(server, now, canvas, conn);
        let text = ScreenText {
            conn,
            element,
            changed: false,
        };
        self.plugin_players.texts.insert(canvas, text);
        Some(canvas)
    }

    /// Changes a text of [`Self::plugin_show_text`]. False when it is not that player's.
    pub fn plugin_change_text(
        &mut self,
        conn: ConnectionId,
        canvas: i32,
        text: &str,
        place: Option<&TextPlace>,
    ) -> bool {
        let Some(shown) = self.plugin_players.texts.get_mut(&canvas) else {
            return false;
        };
        if shown.conn != conn {
            return false;
        }
        shown.changed = true;
        let element = shown.element;
        let Some(label) = self.display_canvas_element_mut(canvas, element) else {
            return false;
        };
        label.set_content(Some(text.to_owned()));
        if let Some(place) = place {
            place.apply(label);
        }
        true
    }

    pub fn plugin_hide_text(
        &mut self,
        conn: ConnectionId,
        canvas: i32,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let texts = &mut self.plugin_players.texts;
        if texts.get(&canvas).is_none_or(|text| text.conn != conn) {
            return false;
        }
        texts.remove(&canvas);
        self.display_canvas_destroy(server, now, canvas);
        true
    }

    /// Sends the changed texts. A client that is still building its canvas gets them afterwards.
    pub(in crate::session) fn update_plugin_texts(&mut self, server: &mut MirrorServer, now: f64) {
        let ready: Vec<i32> = self
            .plugin_players
            .texts
            .iter()
            .filter(|(canvas, text)| {
                let status = self.display_canvases.observer_status(**canvas, text.conn);
                text.changed && status == Some(ObserverStatus::Constructed)
            })
            .map(|(canvas, _)| *canvas)
            .collect();
        for canvas in ready {
            self.display_canvas_flush(server, now, canvas);
            if let Some(text) = self.plugin_players.texts.get_mut(&canvas) {
                text.changed = false;
            }
        }
    }

    pub(in crate::session) fn end_plugin_appearance(
        &mut self,
        conn: ConnectionId,
        players: &Players,
        server: &mut MirrorServer,
        now: f64,
    ) {
        self.plugin_players.fake_roles.remove(&conn);
        self.plugin_players
            .seen_roles
            .retain(|&(player, _), _| player != conn);
        if self.plugin_players.ghosts.remove(&conn) {
            self.set_spectatable_hidden(conn, false, players, server, now);
        }
    }

    pub(in crate::session) fn forget_plugin_appearance(&mut self, conn: ConnectionId) {
        self.plugin_players.fake_roles.remove(&conn);
        self.plugin_players
            .seen_roles
            .retain(|&(player, viewer), _| player != conn && viewer != conn);
        self.plugin_players.ghosts.remove(&conn);
        self.plugin_players.console.retain(|line| line.0 != conn);
        self.plugin_decisions.accounts.remove(&conn);
        let left: Vec<i32> = self
            .plugin_players
            .texts
            .iter()
            .filter(|(_, text)| text.conn == conn)
            .map(|(canvas, _)| *canvas)
            .collect();
        for canvas in left {
            self.plugin_players.texts.remove(&canvas);
            // Nobody else sees it, so there is nobody to tell.
            self.display_canvases.destroy(canvas);
        }
    }
    /// `Hitmarker.SendHitmarkerDirectly`: the player and whoever spectates them see and hear a
    /// hit. False for someone who is not in the game.
    #[allow(clippy::too_many_arguments)]
    pub fn show_hitmarker(
        &self,
        conn: ConnectionId,
        size: f32,
        audio: bool,
        kind: i32,
        players: &Players,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let Some(target) = players.get(conn) else {
            return false;
        };
        let mut w = NetworkWriter::new();
        crate::damage::write_hitmarker_kind(&mut w, size, audio, kind);
        let packed = pack(self.network.hitmarker_id, w.as_bytes());
        for &to in &self.order {
            let sees = to == conn || self.spectating.is_spectating(to, target.net_id);
            if sees && to != HOST_CONNECTION {
                server.send_packed(to, &packed, RELIABLE, now);
            }
        }
        true
    }
}
