//! Remote Admin password login: `PlayerAuthenticationManager.CmdHandlePasswordAuthentication`
//! and `AssignPasswordOverrideGroup`. A player who knows `override_password` (from
//! `config_remoteadmin.txt`) gets the `override_password_role` group; in offline mode this is
//! also what sets up the player's encrypted channel.

use sl_admin::logs::{LogType, Module};
use sl_net::ConnectionId;

use super::{Ctx, LogColor, roles};
use crate::auth::PasswordOutcome;

/// `CmdHandlePasswordAuthentication` from `conn`. False for a payload that does not
/// deserialize (the sender is disconnected).
pub fn on_password_authentication(ctx: &mut Ctx, conn: ConnectionId, payload: &[u8]) -> bool {
    let password = ctx
        .data
        .permissions
        .override_enabled()
        .then(|| ctx.data.permissions.override_password().to_owned());
    let Some(outcome) = ctx.auth.on_password_authentication(
        ctx.players,
        ctx.world,
        ctx.server,
        conn,
        payload,
        password.as_deref(),
        ctx.now,
    ) else {
        return false;
    };
    match outcome {
        PasswordOutcome::Refused => {}
        PasswordOutcome::Invalid => {
            let text = format!(
                "{} attempted to use an invalid RemoteAdmin override password.",
                ctx.logged_name(conn)
            );
            ctx.log_color(text.clone(), LogColor::Magenta);
            ctx.server_log(Module::Permissions, &text, LogType::ConnectionUpdate);
        }
        PasswordOutcome::Accepted => assign_override_group(ctx, conn),
    }
    true
}

/// `AssignPasswordOverrideGroup`.
fn assign_override_group(ctx: &mut Ctx, conn: ConnectionId) {
    match ctx.data.permissions.override_group().cloned() {
        Some(group) => {
            let text = format!(
                "{} used a valid RemoteAdmin override password.",
                ctx.logged_name(conn)
            );
            ctx.log_color(text.clone(), LogColor::DarkYellow);
            ctx.server_log(Module::Permissions, &text, LogType::ConnectionUpdate);
            roles::set_group(ctx, conn, Some(group), true, false);
        }
        None => {
            let text = "Non-existing group is assigned for override password!";
            ctx.log_color(text, LogColor::Red);
            ctx.game_console(conn, text, "red");
        }
    }
}
