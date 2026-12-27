//! Connections that plugins hold before the game knows them, as a Mirror `NetworkAuthenticator`
//! does. Such a client has its connection and nothing else: no scene, no broadcasts, and only
//! Mirror's own pings are read from it. `ConnectedPopup` can show it a text meanwhile.

use std::collections::VecDeque;

use mirror_proto::{NetworkWriter, message_id, pack};

use super::{ConnectionId, MirrorServer, RELIABLE, ServerEvent};

/// `ShowPopup` and `ClearPopup`: their handlers need no authentication.
const SHOW_POPUP: &str = "ShowPopup";
const CLEAR_POPUP: &str = "ClearPopup";

/// The longest text of a popup, in bytes.
pub const MOST_POPUP: usize = 8 * 1024;

/// A listener reports every tick. One that has not for so long is gone.
const LISTENER_TIMEOUT: f64 = 30.0;

/// Shown when the listener lets someone in while every slot is taken.
const NO_SLOT_YET: &str =
    "<align=center>The server is full.\n\nYou will be connected when a slot is available.";

/// Someone who has connected and waits for an answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Newcomer {
    pub conn: ConnectionId,
    /// Empty in offline mode.
    pub user_id: String,
    pub address: String,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Waiting {
    /// May exceed the slots, like those with a reserved one.
    reserved: bool,
    has_popup: bool,
}

#[derive(Debug, Default)]
pub(super) struct Gate {
    is_held: bool,
    last_heard: f64,
    newcomers: VecDeque<Newcomer>,
    /// Let in by the listener, in this order as slots become free.
    accepted: VecDeque<ConnectionId>,
}

impl Gate {
    pub(super) fn is_held(&self) -> bool {
        self.is_held
    }

    pub(super) fn forget(&mut self, conn: ConnectionId) {
        self.newcomers.retain(|newcomer| newcomer.conn != conn);
        self.accepted.retain(|&accepted| accepted != conn);
    }
}

impl MirrorServer {
    /// Whether a listener decides about new connections. Without one everybody gets in at once.
    /// It has to say so again and again, see [`LISTENER_TIMEOUT`].
    pub fn hold_newcomers(&mut self, hold: bool, now: f64) {
        self.gate.is_held = hold;
        self.gate.last_heard = now;
    }

    pub fn holds_newcomers(&self) -> bool {
        self.gate.is_held
    }

    pub fn slots(&self) -> usize {
        self.config.slots
    }

    /// The connections there may be, those who wait included.
    pub fn most_connections(&self) -> usize {
        self.config.max_connections
    }

    pub fn is_waiting(&self, conn: ConnectionId) -> bool {
        self.connections
            .get(&conn)
            .is_some_and(|c| c.waiting.is_some() && !c.closing)
    }

    /// Everybody who takes a slot, also while they load. The host and dummies have no connection.
    pub fn inside(&self) -> usize {
        self.connections().count()
    }

    /// How many more fit into the game.
    pub fn free_slots(&self) -> usize {
        self.config.slots.saturating_sub(self.inside())
    }

    /// Tells the listener of a waiting connection.
    pub fn announce_newcomer(&mut self, newcomer: Newcomer, reserved: bool) {
        if let Some(waiting) = self
            .connections
            .get_mut(&newcomer.conn)
            .and_then(|c| c.waiting.as_mut())
        {
            waiting.reserved = reserved;
            self.gate.newcomers.push_back(newcomer);
        }
    }

    /// Lets someone in whom no plugin may keep out. `reserved` as in [`Self::announce_newcomer`].
    pub fn admit_at_once(&mut self, conn: ConnectionId, reserved: bool) {
        if let Some(waiting) = self
            .connections
            .get_mut(&conn)
            .and_then(|c| c.waiting.as_mut())
        {
            waiting.reserved = reserved;
            self.accept_newcomer(conn);
        }
    }

    pub fn next_newcomer(&mut self) -> Option<Newcomer> {
        self.gate.newcomers.pop_front()
    }

    /// `NetworkAuthenticator.ServerAccept`. They enter with the next free slot.
    pub fn accept_newcomer(&mut self, conn: ConnectionId) -> bool {
        if !self.is_waiting(conn) || self.gate.accepted.contains(&conn) {
            return false;
        }
        self.gate.accepted.push_back(conn);
        true
    }

    /// `ConnectedPopup.Show`. False for someone who does not wait, or for a text too long.
    pub fn show_popup(&mut self, conn: ConnectionId, text: &str, now: f64) -> bool {
        if text.len() > MOST_POPUP || !self.is_waiting(conn) || self.gate.accepted.contains(&conn) {
            return false;
        }
        self.send_popup(conn, text, now);
        true
    }

    /// `ConnectedPopup.Clear`.
    pub fn clear_popup(&mut self, conn: ConnectionId, now: f64) -> bool {
        self.is_waiting(conn) && {
            self.take_popup(conn, now);
            true
        }
    }

    /// Lets in whom the listener has accepted. Returns those who have to go, because the
    /// listener is gone and there is no slot for them.
    pub fn step_waiting(&mut self, now: f64) -> Vec<ConnectionId> {
        if self.gate.is_held && now - self.gate.last_heard > LISTENER_TIMEOUT {
            self.gate.is_held = false;
        }
        if !self.gate.is_held {
            self.gate.newcomers.clear();
            let left: Vec<_> = self.waiting().collect();
            for conn in left {
                self.accept_newcomer(conn);
            }
        }
        if self.gate.accepted.is_empty() {
            return Vec::new();
        }
        let mut free = self.free_slots();
        for conn in std::mem::take(&mut self.gate.accepted) {
            let Some(waiting) = self.connections.get(&conn).and_then(|c| c.waiting) else {
                continue;
            };
            if free > 0 || waiting.reserved {
                free = free.saturating_sub(1);
                self.enter(conn, now);
                continue;
            }
            if !waiting.has_popup {
                self.send_popup(conn, NO_SLOT_YET, now);
            }
            self.gate.accepted.push_back(conn);
        }
        if self.gate.is_held {
            return Vec::new();
        }
        std::mem::take(&mut self.gate.accepted).into()
    }

    pub fn waiting(&self) -> impl Iterator<Item = ConnectionId> + '_ {
        self.connections
            .iter()
            .filter(|(_, c)| c.waiting.is_some() && !c.closing)
            .map(|(&conn, _)| conn)
    }

    fn enter(&mut self, conn: ConnectionId, now: f64) {
        self.take_popup(conn, now);
        if let Some(c) = self.connections.get_mut(&conn) {
            c.waiting = None;
        }
        // A reload sends the scene to everybody when it is done.
        if !self.scene_loading {
            self.send_scene(conn, now);
        }
        self.events.push_back(ServerEvent::Entered(conn));
    }

    fn send_popup(&mut self, conn: ConnectionId, text: &str, now: f64) {
        let mut w = NetworkWriter::new();
        w.write_string(Some(text));
        self.set_popup(conn, true);
        self.send_packed(
            conn,
            &pack(message_id(SHOW_POPUP), w.as_bytes()),
            RELIABLE,
            now,
        );
    }

    fn take_popup(&mut self, conn: ConnectionId, now: f64) {
        if self.set_popup(conn, false) {
            self.send_packed(conn, &pack(message_id(CLEAR_POPUP), &[]), RELIABLE, now);
        }
    }

    fn set_popup(&mut self, conn: ConnectionId, shown: bool) -> bool {
        self.connections
            .get_mut(&conn)
            .and_then(|c| c.waiting.as_mut())
            .is_some_and(|waiting| std::mem::replace(&mut waiting.has_popup, shown))
    }
}

#[cfg(test)]
mod tests {
    use mirror_proto::{Message, unbatch, unpack};

    use super::*;
    use crate::ServerConfig;

    fn server(slots: usize) -> MirrorServer {
        let mut server = MirrorServer::new(ServerConfig {
            slots,
            scene_name: "Facility".into(),
            ..ServerConfig::default()
        });
        server.hold_newcomers(true, 0.0);
        server
    }

    fn connect(server: &mut MirrorServer, conn: ConnectionId) {
        server.on_connected(conn, 0.0);
        server.announce_newcomer(
            Newcomer {
                conn,
                user_id: format!("{conn}@steam"),
                address: "127.0.0.1".into(),
            },
            false,
        );
    }

    /// The message ids that `conn` gets, without Mirror's own time messages.
    fn ids(server: &mut MirrorServer, conn: ConnectionId, now: f64) -> Vec<u16> {
        server.flush(now);
        let mut out = Vec::new();
        while let Some(t) = server.poll_transmit() {
            for message in unbatch(&t.data).unwrap().1 {
                if t.conn == conn
                    && !matches!(
                        Message::decode(message),
                        Ok(Some(Message::Ping { .. } | Message::TimeSnapshot))
                    )
                {
                    out.push(unpack(message).unwrap().0);
                }
            }
        }
        out
    }

    fn entered(server: &mut MirrorServer) -> Vec<ConnectionId> {
        std::iter::from_fn(|| server.poll_event())
            .filter_map(|event| match event {
                ServerEvent::Entered(conn) => Some(conn),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn nobody_waits_without_a_listener() {
        let mut server = MirrorServer::new(ServerConfig {
            scene_name: "Facility".into(),
            ..ServerConfig::default()
        });
        server.on_connected(1, 0.0);
        assert!(!server.is_waiting(1));
        assert_eq!(server.connections().collect::<Vec<_>>(), [1]);
        assert_eq!(ids(&mut server, 1, 0.1).len(), 1);
    }

    #[test]
    fn a_held_connection_gets_only_the_popup_until_it_is_let_in() {
        let mut server = server(2);
        connect(&mut server, 1);
        assert_eq!(server.next_newcomer().unwrap().user_id, "1@steam");
        assert_eq!(server.next_newcomer(), None);
        assert_eq!(server.connections().count(), 0);
        assert!(server.show_popup(1, "Wait", 0.0));
        assert_eq!(ids(&mut server, 1, 0.1), [message_id(SHOW_POPUP)]);
        assert!(!server.show_popup(1, &"a".repeat(MOST_POPUP + 1), 0.0));

        // It cannot take part in the game by asking for it.
        let mut batcher = mirror_proto::Batcher::new(1200);
        batcher.add_message(&Message::Ready.encode(), 0.0);
        batcher.add_message(&Message::AddPlayer.encode(), 0.0);
        while let Some(batch) = batcher.take_batch() {
            server.on_data(1, &batch, 0.2);
        }
        assert!(!server.is_ready(1) && server.is_waiting(1));
        assert_eq!(entered(&mut server), []);

        assert!(server.accept_newcomer(1) && !server.accept_newcomer(1));
        assert!(server.step_waiting(0.3).is_empty());
        assert_eq!(entered(&mut server), [1]);
        assert_eq!(server.connections().collect::<Vec<_>>(), [1]);
        let got = ids(&mut server, 1, 0.4);
        assert_eq!(got.len(), 2, "the popup goes, the scene comes: {got:?}");
        assert_eq!(got[0], message_id(CLEAR_POPUP));
        assert!(!server.show_popup(1, "Late", 0.5));
    }

    #[test]
    fn those_let_in_wait_for_a_slot_in_their_order() {
        let mut server = server(1);
        for conn in 1..=4 {
            connect(&mut server, conn);
        }
        for conn in [1, 3, 2] {
            assert!(server.accept_newcomer(conn));
        }
        assert!(server.step_waiting(0.0).is_empty());
        assert_eq!(entered(&mut server), [1]);
        assert_eq!((server.inside(), server.free_slots()), (1, 0));
        assert_eq!(ids(&mut server, 3, 0.1), [message_id(SHOW_POPUP)]);
        assert!(server.step_waiting(0.2).is_empty());
        assert!(ids(&mut server, 3, 0.3).is_empty(), "said once");

        server.on_disconnected(1);
        server.step_waiting(0.4);
        assert_eq!(entered(&mut server), [3]);
        server.on_disconnected(2);
        server.on_disconnected(3);
        server.step_waiting(0.5);
        assert_eq!(entered(&mut server), []);
        assert_eq!(server.waiting().collect::<Vec<_>>(), [4]);
    }

    #[test]
    fn a_reserved_slot_does_not_wait_for_a_free_one() {
        let mut server = server(1);
        connect(&mut server, 1);
        server.on_connected(2, 0.0);
        server.announce_newcomer(
            Newcomer {
                conn: 2,
                user_id: String::new(),
                address: String::new(),
            },
            true,
        );
        server.accept_newcomer(1);
        server.accept_newcomer(2);
        server.step_waiting(0.0);
        assert_eq!(entered(&mut server), [1, 2]);
    }

    #[test]
    fn more_than_the_slots_may_connect_when_preauthentication_lets_them() {
        let mut server = server(1);
        server.hold_newcomers(false, 0.0);
        server.set_slots(1, 0);
        for conn in 1..=3 {
            server.on_connected(conn, 0.0);
        }
        assert_eq!(server.poll_disconnect(), None);
        assert_eq!((server.inside(), server.slots()), (3, 1));
        for conn in 4..=53 {
            server.on_connected(conn, 0.0);
        }
        assert_eq!(server.poll_disconnect(), Some((53, None)), "the hard limit");
    }

    #[test]
    fn no_plugin_hears_of_someone_it_may_not_keep_out() {
        let mut server = server(1);
        connect(&mut server, 1);
        server.accept_newcomer(1);
        server.on_connected(2, 0.0);
        server.admit_at_once(2, true);
        server.step_waiting(0.0);
        assert_eq!(entered(&mut server), [1, 2]);
        assert_eq!(server.next_newcomer().map(|n| n.conn), Some(1));
        assert_eq!(server.next_newcomer(), None);
    }

    #[test]
    fn a_listener_that_is_gone_keeps_nobody_out() {
        for silent in [false, true] {
            let mut server = server(1);
            connect(&mut server, 1);
            connect(&mut server, 2);
            assert!(server.step_waiting(LISTENER_TIMEOUT - 1.0).is_empty());
            assert_eq!(entered(&mut server), []);
            if !silent {
                server.hold_newcomers(false, 1.0);
            }
            assert_eq!(server.step_waiting(LISTENER_TIMEOUT + 1.0), [2]);
            assert_eq!(entered(&mut server), [1]);
            assert!(!server.holds_newcomers());
        }
    }

    #[test]
    fn a_reload_leaves_the_waiting_alone() {
        let mut server = server(2);
        connect(&mut server, 1);
        server.begin_scene_reload(0.0);
        server.finish_scene_reload(0.1);
        assert!(ids(&mut server, 1, 0.2).is_empty());
        server.begin_scene_reload(0.3);
        server.accept_newcomer(1);
        server.step_waiting(0.3);
        assert!(ids(&mut server, 1, 0.4).is_empty());
        server.finish_scene_reload(0.5);
        assert_eq!(ids(&mut server, 1, 0.6).len(), 1, "one scene, not two");
    }
}
