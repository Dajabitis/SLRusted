//! `FriendlyFireDetector.TakeAction`: what the detector does once a threshold is reached, and
//! the `FriendlyFireDetectorCommand` helpers (`status`, `pause`, `unpause`, the stats block).
//!
//! The session only counts (`crate::friendly_fire`); the actions need bans, `auth`, the roles
//! and the log, so the main loop runs them through [`execute`] with the usual [`Ctx`].

use sl_admin::bans::validate_nick;
use sl_admin::logs::{LogType, Module};
use sl_net::ConnectionId;

use super::broadcast::{self, flags};
use super::{Ctx, Sender};
use crate::damage::{DamageHandler, KILL, translation};
use crate::friendly_fire::{Action, Trigger};
use crate::roles::role_name;

/// `FriendlyFireDetector.TakeAction`.
pub fn execute(ctx: &mut Ctx, trigger: &Trigger) {
    let settings = ctx.session.friendly_fire().config().clone();
    // `@!<seconds> <text>` on the Remote Admin channel: the client shows it as admin chat.
    if let Some(message) = &trigger.admin_message
        && settings.admin_chat_time > 0
    {
        let text = message.replace("%nick", &trigger.nickname);
        let content = format!("@!{} {text}", settings.admin_chat_time);
        let receivers: Vec<ConnectionId> = ctx
            .join_order
            .iter()
            .copied()
            .filter(|c| ctx.auth.user_id(*c).is_some() || !ctx.auth.settings.online_mode)
            .filter(|c| ctx.roles.get(*c).is_some_and(|p| p.admin_chat))
            .collect();
        for conn in receivers {
            ctx.reply(&Sender::Player(conn), &content, true, false, "");
        }
    }
    if let Some(message) = &trigger.broadcast
        && settings.broadcast_time > 0
    {
        let text = message.replace("%nick", &trigger.nickname);
        broadcast::rpc_add_element(ctx, &text, settings.broadcast_time, flags::NORMAL);
    }
    let playing_as = role_name(trigger.role);
    match trigger.action {
        Action::Noop => {}
        Action::Kill => {
            let Some(conn) = trigger.conn else {
                return;
            };
            let text = format!(
                "{} playing as {playing_as} has been automatically killed for teamkilling. \
                 Detector: {}.",
                ctx.logged_name(conn),
                trigger.detector
            );
            ctx.server_log(Module::Detector, &text, LogType::Teamkill);
            ctx.session.deal_damage(
                conn,
                DamageHandler::universal(KILL, translation::FRIENDLY_FIRE),
                None,
                ctx.players,
                ctx.world,
                ctx.server,
                ctx.now,
            );
        }
        Action::Kick => {
            let Some(conn) = trigger.conn else {
                return;
            };
            let text = format!(
                "{} playing as {playing_as} has been automatically kicked for teamkilling. \
                 Detector: {}.",
                ctx.logged_name(conn),
                trigger.detector
            );
            ctx.server_log(Module::Detector, &text, LogType::Teamkill);
            ctx.auth.kick(
                ctx.players,
                ctx.world,
                ctx.server,
                conn,
                &format!("You have been kicked. Reason: {}", trigger.ban_reason),
                ctx.now,
            );
        }
        Action::Ban => {
            let logged = match trigger.conn {
                Some(conn) => ctx.logged_name(conn),
                // `LoggedNameFromFootprint` without a hub: `Nickname (LogUserID)`.
                None => format!("{} (null)", trigger.nickname),
            };
            let text = format!(
                "{logged} playing as {playing_as} has been automatically banned for \
                 teamkilling. Detector: {}. Duration: {} seconds.",
                trigger.detector, trigger.ban_time
            );
            ctx.server_log(Module::Detector, &text, LogType::Teamkill);
            ban(ctx, trigger);
        }
    }
}

/// `BanPlayer.BanUser(Footprint, ServerConsole.Scs, reason, duration)`: the IP ban when
/// `ip_banning` is on, the user id ban, then the disconnect. A disconnected attacker whose
/// identity was not captured cannot be written to the ban files; that is logged instead of
/// pretending the ban happened.
fn ban(ctx: &mut Ctx, trigger: &Trigger) {
    // `Footprint.BypassStaff`.
    let user_id = trigger.user_id.as_deref();
    if user_id.is_some_and(|id| ctx.auth.is_ban_exempt(id)) {
        return;
    }
    let settings = ctx.info.bans.clone();
    let issuer = ctx.log_name(&Sender::Console);
    let name = validate_nick(
        &trigger.nickname,
        settings.nickname_max_length,
        settings.nickname_trim_unicode,
    );
    let mut written = false;
    if settings.ip_banning
        && let Some(ip) = trigger.ip.as_deref().filter(|ip| !ip.is_empty())
    {
        let details = sl_admin::BanDetails::new(
            &name,
            ip,
            trigger.ban_time,
            &trigger.ban_reason,
            &issuer,
            ctx.utc,
        );
        match ctx.data.bans.issue_ban(details, sl_admin::BanType::Ip) {
            Ok(true) => written = true,
            Ok(false) => {}
            Err(e) => ctx.log(format!("Failed to write the IP ban: {e}")),
        }
    }
    if let Some(user_id) = trigger.user_id.as_deref()
        && !user_id.is_empty()
    {
        let details = sl_admin::BanDetails::new(
            &name,
            user_id,
            trigger.ban_time,
            &trigger.ban_reason,
            &issuer,
            ctx.utc,
        );
        match ctx.data.bans.issue_ban(details, sl_admin::BanType::UserId) {
            Ok(true) => written = true,
            Ok(false) => {}
            Err(e) => ctx.log(format!("Failed to write the user id ban: {e}")),
        }
    }
    if !written {
        ctx.log(format!(
            "Friendly fire detector: no user id or address of {} was available, so the ban was \
             not written.",
            trigger.nickname
        ));
    }
    if let Some(conn) = trigger.conn {
        ctx.auth.kick(
            ctx.players,
            ctx.world,
            ctx.server,
            conn,
            &format!("You have been banned. Reason: {}", trigger.ban_reason),
            ctx.now,
        );
    }
}

/// `FriendlyFireDetectorCommand`'s `status` line.
pub fn status_text(paused: bool) -> String {
    format!(
        "FFD#Friendly fire detector is currently {}paused.",
        if paused { "" } else { "**NOT** " }
    )
}

/// The stats block of `FriendlyFireDetectorCommand` for one player.
pub fn stats_text(stats: &crate::friendly_fire::Stats, window: f64, spawn_window: f64) -> String {
    format!(
        "--- Friendly Fire Detector Stats ---\nKills - Damage dealt\n\nRound: {} - {}\nLife: {} - \
         {}\nWindow: {} - {} [Window: {window}s]\nRespawn: {} - {} [Window: {spawn_window}s]",
        stats.round_kills,
        stats.round_damage,
        stats.life_kills,
        stats.life_damage,
        stats.window_kills,
        stats.window_damage,
        stats.spawn_kills,
        stats.spawn_damage
    )
}
