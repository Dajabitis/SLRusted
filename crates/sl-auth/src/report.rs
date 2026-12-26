//! What `CheaterReport` sends: a report to the server's own Discord webhook, and one about a
//! cheater to Northwood's global moderation. Networking is blocking and belongs on a worker.

use std::time::Duration;

use chrono::{DateTime, FixedOffset, Local, Offset, SecondsFormat, Utc};
use serde::Serialize;

use crate::central::CentralError;

/// `CheaterReport.ConvertToLatin`: the signature of a report covers the reason in this form.
pub fn to_latin(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        let latin = match c {
            'а' => "a",
            'б' => "b",
            'в' => "v",
            'г' => "g",
            'д' => "d",
            'е' | 'э' => "e",
            'ё' => "yo",
            'ж' => "zh",
            'з' => "z",
            'и' | 'ы' => "i",
            'й' | 'ъ' | 'ь' => "j",
            'к' => "k",
            'л' => "l",
            'м' => "m",
            'н' => "n",
            'о' => "o",
            'п' => "p",
            'р' => "r",
            'с' => "s",
            'т' => "t",
            'у' => "u",
            'ф' => "f",
            'х' => "h",
            'ц' => "c",
            'ч' => "ch",
            'ш' => "sh",
            'щ' => "sch",
            'ю' => "yu",
            'я' => "ya",
            'А' => "A",
            'Б' => "B",
            'В' => "V",
            'Г' => "G",
            'Д' => "D",
            'Е' | 'Э' => "E",
            'Ё' => "Yo",
            'Ж' => "Zh",
            'З' => "Z",
            'И' | 'Ы' => "I",
            'Й' | 'Ъ' | 'Ь' => "J",
            'К' => "K",
            'Л' => "L",
            'М' => "M",
            'Н' => "N",
            'О' => "O",
            'П' => "P",
            'Р' => "R",
            'С' => "S",
            'Т' => "T",
            'У' => "U",
            'Ф' => "F",
            'Х' => "H",
            'Ц' => "C",
            'Ч' => "Ch",
            'Ш' => "Sh",
            'Щ' => "Sch",
            'Ю' => "Yu",
            'Я' => "Ya",
            other => {
                out.push(other);
                continue;
            }
        };
        out.push_str(latin);
    }
    out
}

/// `CheaterReport.AsDiscordCode`.
fn as_code(text: &str) -> String {
    format!("`{}`", text.replace('`', "'"))
}

/// `CheaterReport.DiscordSanitize`: no mentions, no formatting.
fn sanitize(text: &str) -> String {
    text.replace('<', "(")
        .replace('>', ")")
        .replace('@', "@ ")
        .replace('`', "'")
        .replace("~~", "∼∼")
        .replace('*', "★")
        .replace('_', "\u{ff3f}")
        .replace('&', " [AMP] ")
        .replace('?', " [QM] ")
}

/// `TimeBehaviour.Rfc3339Time`.
fn timestamp(time: DateTime<FixedOffset>) -> String {
    if time.offset().fix().local_minus_utc() == 0 {
        time.to_rfc3339_opts(SecondsFormat::Millis, true)
            .replace('T', " ")
    } else {
        time.format("%Y-%m-%d %H:%M:%S%.3f %:z").to_string()
    }
}

/// The `report_*` settings that shape the message.
#[derive(Clone, Debug, Default)]
pub struct Appearance {
    pub username: String,
    pub avatar_url: String,
    pub color: i32,
    pub server_name: String,
    pub header: String,
    pub content: String,
}

#[derive(Clone, Debug)]
pub struct ReportedPlayers<'a> {
    pub reporter_id: &'a str,
    pub reporter_name: &'a str,
    pub reported_id: &'a str,
    pub reported_name: &'a str,
    pub reported_net_id: u32,
    pub reason: &'a str,
}

/// `DiscordWebhook`, with its fields in the game's order.
#[derive(Serialize)]
struct Webhook<'a> {
    content: &'a str,
    username: &'a str,
    avatar_url: &'a str,
    tts: bool,
    embeds: [Embed<'a>; 1],
}

#[derive(Serialize)]
struct Embed<'a> {
    title: &'a str,
    #[serde(rename = "type")]
    kind: &'a str,
    description: &'a str,
    color: i32,
    fields: Vec<Field>,
}

#[derive(Serialize)]
struct Field {
    name: &'static str,
    value: String,
    inline: bool,
}

/// The body that `CheaterReport.SubmitReport` posts.
pub fn webhook_body(
    look: &Appearance,
    endpoint: &str,
    report: &ReportedPlayers<'_>,
    now: DateTime<Local>,
) -> Result<String, CentralError> {
    let fields = [
        ("Server Name", look.server_name.clone()),
        ("Server Endpoint", endpoint.to_owned()),
        ("Reporter UserID", as_code(report.reporter_id)),
        ("Reporter Nickname", sanitize(report.reporter_name)),
        ("Reported UserID", as_code(report.reported_id)),
        ("Reported Nickname", sanitize(report.reported_name)),
        ("Reported NetID", report.reported_net_id.to_string()),
        ("Reason", sanitize(report.reason)),
        ("Timestamp", timestamp(now.fixed_offset())),
        (
            "UTC Timestamp",
            timestamp(now.with_timezone(&Utc).fixed_offset()),
        ),
    ];
    serde_json::to_string(&Webhook {
        content: "",
        username: &look.username,
        avatar_url: &look.avatar_url,
        tts: false,
        embeds: [Embed {
            title: &look.header,
            kind: "rich",
            description: &look.content,
            color: look.color,
            fields: fields
                .into_iter()
                .map(|(name, value)| Field {
                    name,
                    value,
                    inline: false,
                })
                .collect(),
        }],
    })
    .map_err(|_| CentralError::Response("invalid webhook payload".to_owned()))
}

/// Posts to a webhook. Its URL is a secret, so errors leave it out.
pub fn post_webhook(url: &str, body: &str) -> Result<(), CentralError> {
    let answer = ureq::AgentBuilder::new()
        .redirects(0)
        .try_proxy_from_env(false)
        .timeout(Duration::from_secs(15))
        .build()
        .post(url)
        .set("Content-Type", "application/json")
        .send_string(body);
    match answer {
        // A redirect would mean that the report did not arrive.
        Ok(answer) if (200..300).contains(&answer.status()) => Ok(()),
        Ok(answer) | Err(ureq::Error::Status(_, answer)) => Err(CentralError::Http(format!(
            "the webhook answered {}",
            answer.status()
        ))),
        Err(ureq::Error::Transport(error)) => Err(CentralError::Http(format!(
            "the webhook could not be reached ({})",
            error.kind()
        ))),
    }
}

/// What `CheaterReport.IssueReport` sends to global moderation. Holds login tokens, so it has no
/// `Debug`.
pub struct CheaterReport {
    pub reporter_auth: String,
    pub reporter_ip: String,
    pub reported_auth: String,
    pub reported_ip: String,
    pub reason: String,
    pub signature: Vec<u8>,
    /// PEM.
    pub reporter_key: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reasons_are_transliterated_like_the_signature_expects() {
        assert_eq!(to_latin("Щука ёж, Эхо 7"), "Schuka yozh, Eho 7");
        assert_eq!(to_latin("zażółć"), "zażółć");
    }

    #[test]
    fn a_report_cannot_mention_or_format_on_discord() {
        let look = Appearance {
            username: "Cheater Report".to_owned(),
            header: "Player Report".to_owned(),
            color: 14_423_100,
            ..Appearance::default()
        };
        let report = ReportedPlayers {
            reporter_id: "1`@steam",
            reporter_name: "*A*",
            reported_id: "2@steam",
            reported_name: "B",
            reported_net_id: 7,
            reason: "<@everyone> a_b?",
        };
        let now = DateTime::parse_from_rfc3339("2026-12-26T10:00:00.250Z").unwrap();
        let body = webhook_body(&look, "203.0.113.5:7777", &report, now.into()).unwrap();
        let body: serde_json::Value = serde_json::from_str(&body).unwrap();
        let embed = &body["embeds"][0];
        assert_eq!(embed["color"], 14_423_100);
        let value = |i: usize| embed["fields"][i]["value"].as_str().unwrap();
        assert_eq!(value(2), "`1'@steam`");
        assert_eq!(value(3), "★A★");
        assert_eq!(value(7), "(@ everyone) a\u{ff3f}b [QM] ");
        assert_eq!(value(9), "2026-12-26 10:00:00.250Z");
    }
}
