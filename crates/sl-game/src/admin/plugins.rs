//! What plugins hear of commands, the admin chat and bans, and may change about them.

use std::io;

use sl_admin::{BanDetails, BanType};

use super::{Ctx, Sender};
use crate::session::plugins::decisions::{Subject, action, listen};

/// Between the words of a command, which may hold anything a player can type.
const WORD: char = '\u{1f}';
/// Between the words of a command and its answer.
const ANSWER: char = '\u{1e}';

/// `LabApi.Features.Enums.CommandType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub(super) enum CommandType {
    Console = 0,
    RemoteAdmin = 1,
    Client = 2,
}

fn joined(words: &[String]) -> String {
    let words: Vec<String> = words
        .iter()
        .map(|w| w.replace([WORD, ANSWER], " "))
        .collect();
    words.join(WORD.encode_utf8(&mut [0; 4]))
}

impl Ctx<'_> {
    fn sender_net_id(&self, sender: &Sender) -> u32 {
        let player = sender.conn().and_then(|conn| self.players.get(conn));
        player.map_or(0, |player| player.net_id)
    }

    /// `ServerEvents.CommandExecuting`: the words of the command as a plugin leaves them, or `None`
    /// when it refuses.
    pub(super) fn command_allowed(
        &mut self,
        sender: &Sender,
        kind: CommandType,
        words: Vec<String>,
        built_in: bool,
    ) -> Option<Vec<String>> {
        let asker = self.session.plugin_asker();
        if !asker.asks(listen::ACTION) {
            return Some(words);
        }
        let found = built_in
            || words.first().is_some_and(|typed| {
                super::plugin_command_names(self)
                    .iter()
                    .any(|name| name.eq_ignore_ascii_case(typed))
            });
        let subject = Subject {
            item: kind as i32,
            detail: found.into(),
            action: action::COMMAND,
            ..Subject::default()
        };
        let text = joined(&words);
        let player = self.sender_net_id(sender);
        let answer = asker.act(player, subject, [0.0; 3], 0.0, text.clone())?;
        if answer.effect == text {
            return Some(words);
        }
        let changed: Vec<String> = answer.effect.split(WORD).map(str::to_owned).collect();
        // Without a name there is nothing to run.
        changed[0]
            .trim()
            .is_empty()
            .then_some(words)
            .or(Some(changed))
    }

    /// `ServerEvents.CommandExecuted`: whether the command worked and its answer, as a plugin
    /// leaves them.
    pub(super) fn command_done(
        &self,
        sender: &Sender,
        kind: CommandType,
        words: &[String],
        success: bool,
        response: String,
    ) -> (bool, String) {
        let asker = self.session.plugin_asker();
        if !asker.asks(listen::ACTION) {
            return (success, response);
        }
        let subject = Subject {
            item: kind as i32,
            detail: success.into(),
            action: action::COMMAND_DONE,
            ..Subject::default()
        };
        let text = format!("{}{ANSWER}{response}", joined(words));
        let player = self.sender_net_id(sender);
        match asker.act(player, subject, [0.0; 3], 0.0, text) {
            Some(answer) => {
                let response = answer
                    .effect
                    .split_once(ANSWER)
                    .map(|(_, text)| text.to_owned());
                (answer.subject.detail != 0, response.unwrap_or_default())
            }
            None => (success, response),
        }
    }

    /// `ServerEvents.SendingAdminChat`.
    pub(super) fn admin_chat_allowed(&self, sender: &Sender, message: String) -> Option<String> {
        let subject = Subject {
            action: action::ADMIN_CHAT,
            ..Subject::default()
        };
        self.session
            .plugin_asker()
            .act(self.sender_net_id(sender), subject, [0.0; 3], 0.0, message)
            .map(|answer| answer.effect.into_owned())
    }

    /// The ban as a plugin leaves it, or `None` when it refuses.
    fn ban_allowed(
        &self,
        action: u8,
        ban_type: BanType,
        line: String,
    ) -> Option<(BanType, Option<BanDetails>)> {
        let subject = Subject {
            item: ban_type as i32,
            action,
            ..Subject::default()
        };
        let asker = self.session.plugin_asker();
        let answer = asker.act(0, subject, [0.0; 3], 0.0, line)?;
        let ban_type = BanType::from_i32(answer.subject.item)?;
        let line = answer.effect.lines().next().unwrap_or_default();
        Some((ban_type, BanDetails::parse(line, ban_type)))
    }

    /// `BanHandler.IssueBan` with `BanIssuing` or, when the id is banned already, `BanUpdating`.
    /// False when the ban is refused.
    pub(super) fn issue_ban(&mut self, mut ban: BanDetails, ban_type: BanType) -> io::Result<bool> {
        let bans = &mut self.data.bans;
        if !self.session.plugin_asker().asks(listen::ACTION) {
            return bans.issue_ban(ban, ban_type);
        }
        if ban_type == BanType::Ip && ban.id.eq_ignore_ascii_case("localClient") {
            return Ok(false);
        }
        for text in [
            &mut ban.original_name,
            &mut ban.id,
            &mut ban.reason,
            &mut ban.issuer,
        ] {
            *text = text.replace(['\r', '\n'], " ");
        }
        // As it is written to the file, where a user id without `@` is a Steam id.
        let Some(ban) = BanDetails::parse(&ban.to_line(), ban_type) else {
            return bans.issue_ban(ban, ban_type);
        };
        let old = bans
            .get_bans(ban_type)?
            .into_iter()
            .find(|old| old.id == ban.id);
        let (kind, line) = match &old {
            Some(old) => (
                action::BAN_UPDATE,
                format!("{}\n{}", ban.to_line(), old.to_line()),
            ),
            None => (action::BAN_ISSUE, ban.to_line()),
        };
        let Some((new_type, Some(new))) = self.ban_allowed(kind, ban_type, line) else {
            return Ok(false);
        };
        // The game removes the old ban before it writes the new one.
        if let Some(old) = old.filter(|old| new_type != ban_type || old.id != new.id) {
            self.data.bans.remove_ban(&old.id, ban_type)?;
        }
        self.data.bans.issue_ban(new, new_type)
    }

    /// `BanHandler.RemoveBan` with `BanRevoking`, which also comes when there is no such ban.
    pub(super) fn remove_ban(&mut self, id: &str, ban_type: BanType) -> io::Result<()> {
        if self.session.plugin_asker().asks(listen::ACTION) {
            let ban = self.data.bans.get_ban(id, ban_type)?;
            let line = ban.map(|ban| ban.to_line()).unwrap_or_default();
            if self
                .ban_allowed(action::BAN_REVOKE, ban_type, line)
                .is_none()
            {
                return Ok(());
            }
        }
        self.data.bans.remove_ban(id, ban_type)
    }
}
