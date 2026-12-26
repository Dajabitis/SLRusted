//! `CheaterReport.CmdReport`: a player reports another one, either to the staff of this server or
//! to Northwood's global moderation. What goes over the network is left to the caller.

use std::collections::{HashMap, HashSet, VecDeque};

use mirror_proto::{NetworkReader, ReadError};
use sl_auth::channel::Channel;
use sl_auth::report::{CheaterReport, to_latin};
use sl_net::ConnectionId;

use super::{Ctx, LogColor};
use crate::session::plugins::decisions::{Subject, action};

pub const CMD_REPORT: &str = "System.Void CheaterReport::CmdReport(System.UInt32,System.String,System.Byte[],System.Boolean)";

/// `CheaterReport.MaxReasonLength`, in UTF-16 units.
const MAX_REASON_LENGTH: usize = 300;
/// `RateLimitAmount` and `RateLimitTimeWindow`.
const RATE_LIMIT_AMOUNT: usize = 3;
const RATE_LIMIT_WINDOW: f64 = 3.0;

/// A report that was accepted.
pub struct Report {
    pub reporter: ConnectionId,
    pub reported_net_id: u32,
    pub reporter_id: String,
    pub reporter_name: String,
    pub reported_id: String,
    pub reported_name: String,
    pub reason: String,
    /// For one to global moderation.
    pub cheater: Option<CheaterReport>,
}

#[derive(Default)]
struct Reporter {
    times: VecDeque<f64>,
    /// `_reportedPlayers`, by net id.
    reported: HashSet<u32>,
}

/// The `CheaterReport` components of the players.
#[derive(Default)]
pub struct Reports(HashMap<ConnectionId, Reporter>);

impl Reports {
    pub fn on_disconnected(&mut self, conn: ConnectionId) {
        self.0.remove(&conn);
    }

    /// A new round has new players.
    pub fn clear(&mut self) {
        self.0.clear();
    }

    /// The report has arrived where it was sent, so it is not taken again.
    pub fn delivered(&mut self, conn: ConnectionId, reported_net_id: u32) {
        self.0
            .entry(conn)
            .or_default()
            .reported
            .insert(reported_net_id);
    }

    /// `RateLimiter(0f, 3, 3f)`.
    fn is_too_fast(&mut self, conn: ConnectionId, now: f64) -> bool {
        let times = &mut self.0.entry(conn).or_default().times;
        while times
            .front()
            .is_some_and(|time| now - time > RATE_LIMIT_WINDOW)
        {
            times.pop_front();
        }
        if times.len() >= RATE_LIMIT_AMOUNT {
            return true;
        }
        times.push_back(now);
        false
    }

    /// `is_registered`: verified by the Central Server, and with its passcode.
    pub fn on_command(
        &mut self,
        ctx: &mut Ctx,
        conn: ConnectionId,
        payload: &[u8],
        is_registered: bool,
    ) -> Result<Option<Report>, ReadError> {
        let mut reader = NetworkReader::new(payload);
        let net_id = reader.read_u32()?;
        let reason = reader.read_string()?;
        let signature = reader.read_bytes_and_size()?;
        let to_northwood = reader.read_bool()?;
        match self.receive(
            ctx,
            conn,
            net_id,
            reason,
            signature,
            to_northwood,
            is_registered,
        ) {
            Ok(report) => Ok(report),
            Err((text, color)) => {
                ctx.game_console(conn, &format!("[REPORTING] {text}"), color);
                Ok(None)
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn receive(
        &mut self,
        ctx: &mut Ctx,
        conn: ConnectionId,
        net_id: u32,
        reason: Option<String>,
        signature: Option<&[u8]>,
        to_northwood: bool,
        is_registered: bool,
    ) -> Result<Option<Report>, (&'static str, &'static str)> {
        if self.is_too_fast(conn, ctx.now) {
            return Err(("Reporting rate limit exceeded (1).", "red"));
        }
        let Some(reason) =
            reason.filter(|reason| reason.encode_utf16().count() <= MAX_REASON_LENGTH)
        else {
            return Err(("Reason is empty or too long (>300 characters)", "red"));
        };
        if to_northwood && !is_registered {
            return Err((
                "Server is not verified - you can't use report feature on this server.",
                "red",
            ));
        }
        let Some(target) = ctx
            .players
            .connections()
            .into_iter()
            .find(|&other| ctx.players.get(other).is_some_and(|p| p.net_id == net_id))
        else {
            return Err(("Can't find player with that PlayerID.", "red"));
        };
        if self
            .0
            .get(&conn)
            .is_some_and(|reporter| reporter.reported.contains(&net_id))
        {
            return Err(("You have already reported that player.", "red"));
        }
        let Some(reported_id) = user_id(ctx, target) else {
            return Err(("Failed: User ID of reported player is null.", "red"));
        };
        let Some(reporter_id) = user_id(ctx, conn) else {
            return Err(("Failed: your User ID is null :eyebrow:", "red"));
        };
        if reporter_id == reported_id {
            return Err(("You can't report yourself!\n", "yellow"));
        }
        let mut cheater = None;
        if to_northwood {
            let Some(signature) = signature else {
                return Ok(None);
            };
            let key = ctx.auth.public_key(conn).unwrap_or_default().to_owned();
            let synced = ctx.auth.synced_user_id(target).unwrap_or_default();
            let signed = format!("{synced};{}", to_latin(&reason));
            if !sl_crypto::PublicKey::from_pem(&key).is_ok_and(|key| key.verify(&signed, signature))
            {
                return Err(("Invalid report signature.", "red"));
            }
            let text = |value: Option<&str>| value.unwrap_or_default().to_owned();
            cheater = Some(CheaterReport {
                reporter_auth: text(ctx.auth.auth_token(conn)),
                reporter_ip: text(ctx.auth.address(conn)),
                reported_auth: text(ctx.auth.auth_token(target)),
                reported_ip: text(ctx.auth.address(target)),
                reason: String::new(),
                signature: signature.to_vec(),
                reporter_key: key,
            });
        }

        let subject = Subject {
            net_id,
            action: if to_northwood {
                action::REPORT_CHEATER
            } else {
                action::REPORT_PLAYER
            },
            ..Subject::default()
        };
        let reporter_net_id = ctx.players.get(conn).map_or(0, |player| player.net_id);
        let Some(answer) =
            ctx.session
                .plugin_asker()
                .act(reporter_net_id, subject, [0.0; 3], 0.0, reason)
        else {
            return Ok(None);
        };
        let reason = answer.effect.into_owned();
        if let Some(cheater) = &mut cheater {
            cheater.reason.clone_from(&reason);
        }

        let reporter_name = ctx.player_nickname(conn);
        let reported_name = ctx.player_nickname(target);
        // One line for one report, whatever the player wrote.
        let shown = reason.replace(char::is_control, " ");
        let end = if to_northwood {
            " Sending report to Global Moderation."
        } else {
            ""
        };
        ctx.log_color(
            format!(
                "Player {reporter_name} ({reporter_id}) reported player {reported_name} ({reported_id}) with reason {shown}.{end}"
            ),
            LogColor::Gray,
        );
        if !to_northwood {
            ctx.game_console(
                conn,
                "[REPORTING] Player report successfully sent to local administrators.",
                "green",
            );
        }
        let report = Report {
            reporter: conn,
            reported_net_id: net_id,
            reporter_id,
            reporter_name,
            reported_id,
            reported_name,
            reason,
            cheater,
        };
        notify_staff(ctx, &report);
        Ok(Some(report))
    }
}

/// Without authentication nobody has an id, so players are told apart by their object, like
/// `PlayerAuthenticationManager.Start` does.
fn user_id(ctx: &Ctx, conn: ConnectionId) -> Option<String> {
    match ctx.auth.user_id(conn) {
        Some(id) => Some(id.to_owned()).filter(|id| !id.is_empty()),
        None if ctx.auth.settings.online_mode => None,
        None => ctx
            .players
            .get(conn)
            .map(|player| format!("ID_Offline_{}", player.net_id)),
    }
}

/// `CheaterReport.SendStaffChatNotification`: admin chat without a sender.
fn notify_staff(ctx: &mut Ctx, report: &Report) {
    let content = format!(
        "0!<align=center><color=red><u>REPORT RECEIVED</u></color></align>\n<color=yellow>Reporter:</color>\n{} ({})\n<color=yellow>Reported:</color>\n{} ({})\n<color=yellow>Reason:</color>\n{}",
        report.reporter_name,
        report.reporter_id,
        report.reported_name,
        report.reported_id,
        report.reason
    );
    for conn in super::chat::staff(ctx) {
        ctx.auth.send_channel(
            ctx.server,
            conn,
            Channel::AdminChat,
            content.as_bytes(),
            ctx.now,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_reports_fit_in_three_seconds() {
        let mut reports = Reports::default();
        assert_eq!(
            [0.0, 0.1, 0.2, 0.3, 3.05].map(|now| reports.is_too_fast(1, now)),
            [false, false, false, true, false]
        );
        assert!(!reports.is_too_fast(2, 0.3));
    }
}
