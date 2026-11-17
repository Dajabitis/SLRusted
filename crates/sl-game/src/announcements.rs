//! CASSIE reinforcement announcements (`WaveAnnouncementBase` and its wave variants).

use mirror_proto::{NetworkWriter, message_id, pack};

use crate::respawn::Wave;

const CASSIE_TTS_PAYLOAD: &str = "Cassie.CassieTtsPayload";
/// `CassieTtsPayload.SubtitleMode.FromTranslation` plus its PlayBackground bit.
const FROM_TRANSLATION_BACKGROUND: u8 = 127 + 3;

/// `Subtitles.SubtitleType` values from the 14.2.9 schema.
mod subtitle {
    pub const NTF_ENTRANCE: u8 = 0;
    pub const AWAIT_CONTAIN_PLURAL: u8 = 1;
    pub const AWAIT_CONTAIN_SINGLE: u8 = 2;
    pub const THREAT_REMAINS: u8 = 3;
    pub const NTF_MINIWAVE_ENTRANCE: u8 = 28;
    pub const CHAOS_ENTRANCE: u8 = 29;
    pub const CHAOS_MINIWAVE_ENTRANCE: u8 = 30;
}

#[derive(Debug)]
struct Part {
    kind: u8,
    data: Option<String>,
}

/// `WaveAnnouncementBase.PlayAnnouncement`: a Mirror message containing a CASSIE line and
/// translated subtitle parts. `callsign` is the current NTF naming rule's `ALPHA-03` name.
pub fn wave_packet(
    wave: Wave,
    callsign: Option<&str>,
    scp_count: usize,
    spawned_count: usize,
) -> Vec<u8> {
    let (content, parts) = match wave {
        Wave::Ntf => ntf_primary(callsign, scp_count),
        Wave::Chaos => (
            format!(
                "ATTENTIONALLPERSONNEL . DETECTED {spawned_count} CHAOSINSURGENCY FORCES AT GATE A . LETHALFORCEAUTHORIZED"
            ),
            vec![Part {
                kind: subtitle::CHAOS_ENTRANCE,
                data: Some(spawned_count.to_string()),
            }],
        ),
        Wave::NtfMini => ntf_mini(scp_count),
        Wave::ChaosMini => (
            format!(
                "ACQUIRED {spawned_count} ADDITIONAL HOSTILEFORCES AT GATE A . DEFENSEMODULEUPDATED"
            ),
            vec![Part {
                kind: subtitle::CHAOS_MINIWAVE_ENTRANCE,
                data: Some(spawned_count.to_string()),
            }],
        ),
    };

    let mut writer = NetworkWriter::new();
    writer
        .write_string(Some(&content))
        .write_u8(FROM_TRANSLATION_BACKGROUND)
        .write_u8(parts.len() as u8);
    for part in parts {
        match part.data {
            Some(value) => {
                writer.write_u8(1).write_string(Some(&value));
            }
            None => {
                writer.write_u8(0);
            }
        }
        writer.write_u8(part.kind);
    }
    pack(message_id(CASSIE_TTS_PAYLOAD), writer.as_bytes())
}

/// `CassieTtsPayload` with `Automatic` (or `None`) subtitles: the announcement commands.
pub fn tts_packet(content: &str, automatic_subtitles: bool, background: bool) -> Vec<u8> {
    let mut writer = NetworkWriter::new();
    writer.write_string(Some(content));
    let mode = u8::from(automatic_subtitles);
    writer.write_u8(mode + if background { 127 } else { 0 });
    pack(message_id(CASSIE_TTS_PAYLOAD), writer.as_bytes())
}

/// `CassieTtsPayload` with `SubtitleMode.Custom`: `cassieadvanced`.
pub fn custom_tts_packet(content: &str, subtitles: &str, background: bool) -> Vec<u8> {
    let mut writer = NetworkWriter::new();
    writer.write_string(Some(content));
    writer.write_u8(2 + if background { 127 } else { 0 });
    writer.write_string(Some(subtitles));
    pack(message_id(CASSIE_TTS_PAYLOAD), writer.as_bytes())
}

/// `CassieAnnouncementDispatcher.ClearAll`: an empty custom payload silences the clients.
pub fn clear_packet() -> Vec<u8> {
    custom_tts_packet("", "", false)
}

fn ntf_primary(callsign: Option<&str>, scp_count: usize) -> (String, Vec<Part>) {
    let Some(callsign) = callsign else {
        // Native returns null subtitles when the team's naming rule is unavailable.
        return (String::new(), Vec::new());
    };
    let translated = translate_ntf_callsign(callsign);
    let mut content =
        format!("MTFUNIT EPSILON 11 DESIGNATED {translated} HASENTERED ALLREMAINING ");
    let mut parts = vec![Part {
        kind: subtitle::NTF_ENTRANCE,
        data: Some(callsign.to_owned()),
    }];
    append_scp_status(&mut content, &mut parts, scp_count);
    (content, parts)
}

fn ntf_mini(scp_count: usize) -> (String, Vec<Part>) {
    let mut content = String::from("NINETAILEDFOXBACKUPUNIT HASENTERED ");
    let mut parts = vec![Part {
        kind: subtitle::NTF_MINIWAVE_ENTRANCE,
        data: None,
    }];
    append_scp_status(&mut content, &mut parts, scp_count);
    (content, parts)
}

fn append_scp_status(content: &mut String, parts: &mut Vec<Part>, scp_count: usize) {
    if scp_count == 0 {
        content.push_str("NOSCPSLEFT");
        parts.push(Part {
            kind: subtitle::THREAT_REMAINS,
            data: None,
        });
    } else {
        content.push_str("AWAITINGRECONTAINMENT ");
        content.push_str(&scp_count.to_string());
        if scp_count == 1 {
            content.push_str(" SCPSUBJECT");
            parts.push(Part {
                kind: subtitle::AWAIT_CONTAIN_SINGLE,
                data: None,
            });
        } else {
            content.push_str(" SCPSUBJECTS");
            parts.push(Part {
                kind: subtitle::AWAIT_CONTAIN_PLURAL,
                data: Some(scp_count.to_string()),
            });
        }
    }
}

/// `NineTailedFoxNamingRule.TranslateToCassie`.
fn translate_ntf_callsign(callsign: &str) -> String {
    let Some((unit, number)) = callsign.split_once('-') else {
        return "ERROR".to_owned();
    };
    let Some(first) = unit.chars().next() else {
        return "ERROR".to_owned();
    };
    if number.is_empty() {
        return "ERROR".to_owned();
    }
    format!("NATO_{first} {number}")
}
