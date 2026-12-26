//! Server-specific settings that plugins define, next to those of the examples and the map editor.

use std::collections::{HashMap, VecDeque};

use sl_net::world::HOST_CONNECTION;
use sl_net::{ConnectionId, MirrorServer};

use crate::session::Session;
use crate::sss::{ResponseMode, Setting};

/// More answers than this are not kept for a plugin that does not fetch them.
const MOST_ANSWERS: usize = 1024;

/// What a client has reported about the settings of plugins.
#[derive(Clone, Debug, PartialEq)]
pub enum SettingAnswer {
    /// `SSSClientResponse`, checked against the defined setting.
    Value {
        type_code: u8,
        id: i32,
        payload: Vec<u8>,
    },
    /// `SSSUserStatusReport`.
    Status { version: i32, tab_open: bool },
}

#[derive(Default)]
pub(in crate::session) struct PluginSettings {
    /// `ServerSpecificSettingsSync.DefinedSettings`. None while no plugin uses settings.
    defined: Option<Vec<Setting>>,
    /// The version and the settings that plugins have sent to each player last.
    sent: HashMap<ConnectionId, (i32, Vec<Setting>)>,
    answers: VecDeque<(ConnectionId, SettingAnswer)>,
}

impl PluginSettings {
    pub(in crate::session) fn sent(&self, conn: ConnectionId) -> Option<(i32, &[Setting])> {
        self.sent
            .get(&conn)
            .map(|(version, settings)| (*version, settings.as_slice()))
    }

    /// `ServerPrevalidateClientResponse`: the defined setting of this id and type.
    pub(in crate::session) fn find(&self, id: i32, type_code: u8) -> Option<&Setting> {
        self.defined
            .iter()
            .flatten()
            .find(|setting| setting.id == id && setting.kind.type_code() == type_code)
    }

    pub(in crate::session) fn answer(&mut self, conn: ConnectionId, answer: SettingAnswer) {
        if self.defined.is_some() && self.answers.len() < MOST_ANSWERS {
            self.answers.push_back((conn, answer));
        }
    }

    pub(in crate::session) fn forget(&mut self, conn: ConnectionId) {
        self.sent.remove(&conn);
        self.answers.retain(|(from, _)| *from != conn);
    }
}

impl Session {
    /// `ServerSpecificSettingsSync.DefinedSettings`: what players may answer to. None when the
    /// plugins are gone, which also takes the settings back from the players.
    pub fn plugin_define_settings(
        &mut self,
        defined: Option<Vec<Setting>>,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let settings = self.plugin_settings_mut();
        settings.defined = defined;
        if settings.defined.is_some() {
            return;
        }
        settings.answers.clear();
        for conn in std::mem::take(&mut settings.sent).into_keys() {
            self.sss_resend(conn, server, now);
        }
    }

    /// `ServerSpecificSettingsSync.SendToPlayer`. False for someone who cannot get them.
    pub fn plugin_send_settings(
        &mut self,
        conn: ConnectionId,
        version: i32,
        settings: Vec<Setting>,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        if conn == HOST_CONNECTION || !server.is_ready(conn) {
            return false;
        }
        self.plugin_settings_mut()
            .sent
            .insert(conn, (version, settings));
        self.sss_resend(conn, server, now);
        true
    }

    /// `ServerSpecificSettingBase.SendUpdate`: changes a setting that the player has got already.
    pub fn plugin_update_setting(
        &mut self,
        conn: ConnectionId,
        id: i32,
        type_code: u8,
        payload: &[u8],
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let Some(setting) = self
            .plugin_settings_mut()
            .sent
            .get(&conn)
            .and_then(|(_, settings)| {
                settings
                    .iter()
                    .find(|s| s.id == id && s.kind.type_code() == type_code)
            })
            .cloned()
        else {
            return false;
        };
        self.sss_send_update(conn, &setting, payload, server, now);
        true
    }

    /// The oldest answer that no plugin has seen.
    pub fn plugin_next_setting_answer(&mut self) -> Option<(ConnectionId, SettingAnswer)> {
        self.plugin_settings_mut().answers.pop_front()
    }
}

impl SettingAnswer {
    /// Whether the game tells plugins of the value of such a setting.
    pub(in crate::session) fn is_reported(setting: &Setting) -> bool {
        setting.response_mode() != ResponseMode::None
    }
}
