//! `CommandProcessor.ProcessAdminChat`: staff chat between players with the `AdminChat`
//! permission, relayed on the encrypted AdminChat channel as `<sender net id>!<message>`.

use sl_admin::logs::{LogType, Module};
use sl_admin::permissions::perm;
use sl_auth::channel::Channel;
use sl_net::ConnectionId;

use super::text::sanitize_rich_text;
use super::{Ctx, LogColor, Sender};

/// `CommandProcessor.MaxStaffChatMessageLength`.
const MAX_MESSAGE_LENGTH: usize = 2000;

/// Who reads the admin chat.
pub(super) fn staff(ctx: &Ctx) -> Vec<ConnectionId> {
    ctx.join_order
        .iter()
        .copied()
        .filter(|c| ctx.auth.user_id(*c).is_some() || !ctx.auth.settings.online_mode)
        .filter(|c| ctx.roles.get(*c).is_some_and(|p| p.admin_chat))
        .collect()
}

pub fn process_admin_chat(ctx: &mut Ctx, sender: &Sender, message: &str) {
    if !ctx.has_permission(sender, perm::ADMIN_CHAT) {
        if let Sender::Player(conn) = sender {
            let text = "You don't have permissions to access Admin Chat!";
            ctx.game_console(*conn, text, "red");
            ctx.reply(sender, text, false, true, "");
        }
        return;
    }
    // The host's net id stands in for the console and query clients.
    let net_id = match sender {
        Sender::Player(conn) => ctx.players.get(*conn).map_or(0, |h| h.net_id),
        Sender::Console | Sender::Query(_) => ctx.players.host().map_or(0, |h| h.net_id),
    };
    let mut q = sanitize_rich_text(&message.replace('~', "-"), "[", "]")
        .trim()
        .to_owned();
    if q.replace('@', "").trim().is_empty() {
        return;
    }
    if q.chars().count() > MAX_MESSAGE_LENGTH {
        q = q.chars().take(MAX_MESSAGE_LENGTH).collect::<String>() + "...";
    }
    let Some(q) = ctx.admin_chat_allowed(sender, q) else {
        if let Sender::Player(conn) = sender {
            let text = "A server plugin cancelled the message.";
            ctx.game_console(*conn, text, "red");
            ctx.reply(sender, text, false, true, "");
        }
        return;
    };
    let log_name = ctx.log_name(sender);
    ctx.log_color(format!("[AC {log_name}] {q}"), LogColor::DarkYellow);
    ctx.server_log(
        Module::Administrative,
        &format!("[{log_name}] {q}"),
        LogType::AdminChat,
    );
    let content = format!("{net_id}!{q}");
    for conn in staff(ctx) {
        ctx.auth.send_channel(
            ctx.server,
            conn,
            Channel::AdminChat,
            content.as_bytes(),
            ctx.now,
        );
    }
}
