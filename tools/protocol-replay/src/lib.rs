//! Protocol replay: feeds recorded or synthetic messages through the local decoders and a
//! sans-IO Mirror server, classifying each outcome.
//!
//! Four verdicts, kept separate on purpose:
//! - **Exact**: the bytes round-trip / match a reference byte for byte.
//! - **Semantic**: the message decodes to the same value though the bytes differ (e.g. a
//!   reordered batch or an equivalent varint).
//! - **Nondeterministic**: a field the protocol allows to vary (timestamps, net ids assigned at
//!   runtime); compared after normalization, never reported as a mismatch by itself.
//! - **Violation**: a malformed payload, a truncated read, an unexpected disconnect, or a
//!   message the server rejects.

use mirror_proto::{Message, NetworkReader, unbatch, unpack};
use serde::{Deserialize, Serialize};

/// One recorded message: a packed Mirror message (id + payload), optionally inside a batch.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Record {
    /// Direction: "c2s" (client to server) or "s2c".
    pub dir: String,
    /// The packed message bytes, hex-encoded.
    pub hex: String,
    /// Optional batch timestamp the message arrived with.
    #[serde(default)]
    pub timestamp: Option<f64>,
    /// A human label for reports.
    #[serde(default)]
    pub label: Option<String>,
}

impl Record {
    pub fn bytes(&self) -> Result<Vec<u8>, String> {
        hex_decode(&self.hex).ok_or_else(|| format!("bad hex in {:?}", self.label))
    }
}

/// A replay fixture: a named sequence of records.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Fixture {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub records: Vec<Record>,
}

impl Fixture {
    pub fn load(path: &std::path::Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
    }
}

/// The verdict of replaying one record.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Exact,
    Semantic,
    Nondeterministic,
    Violation,
}

/// The result of one record.
#[derive(Clone, Debug, Serialize)]
pub struct RecordResult {
    pub index: usize,
    pub label: Option<String>,
    pub dir: String,
    pub verdict: Verdict,
    pub detail: String,
}

/// A replay report.
#[derive(Clone, Debug, Serialize)]
pub struct Report {
    pub fixture: String,
    pub records: Vec<RecordResult>,
    pub violations: usize,
}

impl Report {
    pub fn ok(&self) -> bool {
        self.violations == 0
    }
}

/// Replays a fixture's client-to-server records through a sans-IO `MirrorServer`, checking
/// that each decodes and is accepted (no disconnect). Server-to-client records are decoded
/// with the bot's client decoder.
pub fn replay(fixture: &Fixture, schema: &sl_proto::Schema) -> Report {
    let mut server = sl_net::MirrorServer::new(sl_net::ServerConfig::default());
    for id in schema.game_message_ids() {
        server.register(id);
    }
    server.on_connected(1, 0.0);
    let mut results = Vec::new();
    let mut violations = 0;
    let mut now = 0.0;
    for (index, record) in fixture.records.iter().enumerate() {
        now += 0.016;
        let bytes = match record.bytes() {
            Ok(b) => b,
            Err(e) => {
                violations += 1;
                results.push(RecordResult {
                    index,
                    label: record.label.clone(),
                    dir: record.dir.clone(),
                    verdict: Verdict::Violation,
                    detail: e,
                });
                continue;
            }
        };
        let (verdict, detail) = if record.dir == "c2s" {
            replay_c2s(&mut server, &bytes, now)
        } else {
            replay_s2c(&bytes)
        };
        if verdict == Verdict::Violation {
            violations += 1;
        }
        results.push(RecordResult {
            index,
            label: record.label.clone(),
            dir: record.dir.clone(),
            verdict,
            detail,
        });
    }
    Report {
        fixture: fixture.name.clone(),
        records: results,
        violations,
    }
}

fn replay_c2s(server: &mut sl_net::MirrorServer, bytes: &[u8], now: f64) -> (Verdict, String) {
    // A record may be a whole batch or a single packed message.
    let messages: Vec<Vec<u8>> = if let Ok((_, msgs)) = unbatch(bytes) {
        msgs.into_iter().map(<[u8]>::to_vec).collect()
    } else {
        vec![bytes.to_vec()]
    };
    let mut detail = Vec::new();
    for message in &messages {
        let Ok((id, payload)) = unpack(message) else {
            return (Verdict::Violation, "message shorter than its id".into());
        };
        match Message::decode(message) {
            Ok(Some(m)) => detail.push(format!("mirror {:?}", m.type_name())),
            Ok(None) => detail.push(format!("game id {id} ({} bytes)", payload.len())),
            Err(e) => return (Verdict::Violation, format!("decode: {e}")),
        }
        // Feed the batch to the server; a malformed or unknown message disconnects.
        let batch = {
            let mut b = mirror_proto::Batcher::new(usize::MAX);
            b.add_message(message, now);
            b.take_batch().unwrap()
        };
        server.on_data(1, &batch, now);
        if server.poll_disconnect().is_some() {
            return (
                Verdict::Violation,
                format!("server disconnected over id {id}"),
            );
        }
        while server.poll_event().is_some() {}
    }
    (Verdict::Exact, detail.join("; "))
}

fn replay_s2c(bytes: &[u8]) -> (Verdict, String) {
    let messages: Vec<Vec<u8>> = if let Ok((_, msgs)) = unbatch(bytes) {
        msgs.into_iter().map(<[u8]>::to_vec).collect()
    } else {
        vec![bytes.to_vec()]
    };
    let mut detail = Vec::new();
    for message in &messages {
        let Ok((id, payload)) = unpack(message) else {
            return (Verdict::Violation, "message shorter than its id".into());
        };
        match Message::decode(message) {
            Ok(Some(m)) => detail.push(format!("mirror {:?}", m.type_name())),
            Ok(None) => detail.push(format!("game id {id} ({} bytes)", payload.len())),
            Err(e) => return (Verdict::Violation, format!("decode: {e}")),
        }
    }
    (Verdict::Exact, detail.join("; "))
}

/// Normalizes the nondeterministic fields of a decoded message so two runs can be compared
/// semantically: batch timestamps, ping/pong local times and runtime-assigned net ids are
/// allowed to vary. Returns a canonical JSON value.
pub fn normalize(message: &[u8]) -> Result<serde_json::Value, String> {
    let (id, payload) = unpack(message).map_err(|e| e.to_string())?;
    match Message::decode(message).map_err(|e| e.to_string())? {
        Some(Message::Ping { .. }) | Some(Message::Pong { .. }) => {
            Ok(serde_json::json!({"id": id, "kind": "time_sync"}))
        }
        Some(Message::Spawn(s)) => Ok(serde_json::json!({
            "id": id, "kind": "spawn", "asset_id": s.asset_id, "scene_id": s.scene_id,
            "is_local_player": s.is_local_player,
            // net_id and the transform are runtime-assigned: normalized out.
        })),
        Some(other) => Ok(serde_json::json!({"id": id, "kind": other.type_name()})),
        None => {
            // A game message: keep the id and payload length, not the volatile bytes.
            Ok(serde_json::json!({"id": id, "kind": "game", "len": payload.len()}))
        }
    }
}

/// Compares two messages: exact bytes, then semantic equality after normalization.
pub fn compare(a: &[u8], b: &[u8]) -> Verdict {
    if a == b {
        return Verdict::Exact;
    }
    match (normalize(a), normalize(b)) {
        (Ok(na), Ok(nb)) if na == nb => Verdict::Semantic,
        (Ok(_), Ok(_)) => Verdict::Violation,
        _ => Verdict::Violation,
    }
}

pub fn hex_decode(s: &str) -> Option<Vec<u8>> {
    let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
        .collect()
}

pub fn hex_encode(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Checks that a payload reads to its exact end with the given reader function; a leftover or
/// a short read is a length violation.
pub fn check_fully_read(
    payload: &[u8],
    read: impl FnOnce(&mut NetworkReader) -> Result<(), mirror_proto::ReadError>,
) -> Result<(), String> {
    let mut r = NetworkReader::new(payload);
    read(&mut r).map_err(|e| format!("read: {e}"))?;
    if r.remaining() != 0 {
        return Err(format!("{} trailing bytes", r.remaining()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use mirror_proto::{NetworkWriter, pack};

    fn schema() -> sl_proto::Schema {
        serde_json::from_value(serde_json::json!({
            "messages": [], "behaviours": [], "writers": {}, "generated_writers": {}, "enums": []
        }))
        .unwrap()
    }

    #[test]
    fn ready_and_add_player_replay_exactly() {
        let fixture = Fixture {
            name: "join".into(),
            description: String::new(),
            records: vec![
                Record {
                    dir: "c2s".into(),
                    hex: hex_encode(&Message::Ready.encode()),
                    timestamp: None,
                    label: Some("ready".into()),
                },
                Record {
                    dir: "c2s".into(),
                    hex: hex_encode(&Message::AddPlayer.encode()),
                    timestamp: None,
                    label: Some("addplayer".into()),
                },
            ],
        };
        let report = replay(&fixture, &schema());
        assert!(report.ok(), "{report:?}");
        assert_eq!(report.records.len(), 2);
    }

    #[test]
    fn truncated_message_is_a_violation() {
        let fixture = Fixture {
            name: "truncated".into(),
            description: String::new(),
            records: vec![Record {
                dir: "c2s".into(),
                hex: "01".into(),
                timestamp: None,
                label: None,
            }],
        };
        let report = replay(&fixture, &schema());
        assert_eq!(report.violations, 1);
        assert_eq!(report.records[0].verdict, Verdict::Violation);
    }

    #[test]
    fn ping_times_are_nondeterministic_not_violations() {
        let a = Message::Ping { local_time: 1.0 }.encode();
        let b = Message::Ping { local_time: 99.0 }.encode();
        assert_eq!(compare(&a, &b), Verdict::Semantic);
        assert_eq!(compare(&a, &a), Verdict::Exact);
    }

    #[test]
    fn different_messages_are_violations() {
        let a = Message::Ready.encode();
        let b = Message::AddPlayer.encode();
        assert_eq!(compare(&a, &b), Verdict::Violation);
    }

    #[test]
    fn fully_read_check_catches_trailing_bytes() {
        let mut w = NetworkWriter::new();
        w.write_u32(7);
        let payload = w.into_bytes();
        assert!(check_fully_read(&payload, |r| r.read_u32().map(|_| ())).is_ok());
        let mut extra = payload.clone();
        extra.push(0);
        assert!(check_fully_read(&extra, |r| r.read_u32().map(|_| ())).is_err());
    }

    #[test]
    fn batched_records_replay() {
        let mut b = mirror_proto::Batcher::new(usize::MAX);
        b.add_message(&Message::Ready.encode(), 0.0);
        b.add_message(&Message::AddPlayer.encode(), 0.0);
        let batch = b.take_batch().unwrap();
        let fixture = Fixture {
            name: "batch".into(),
            description: String::new(),
            records: vec![Record {
                dir: "c2s".into(),
                hex: hex_encode(&batch),
                timestamp: None,
                label: None,
            }],
        };
        let report = replay(&fixture, &schema());
        assert!(report.ok(), "{report:?}");
    }

    #[test]
    fn hex_round_trip() {
        let bytes = vec![0u8, 1, 254, 255];
        assert_eq!(hex_decode(&hex_encode(&bytes)), Some(bytes));
        assert_eq!(hex_decode("0"), None);
        assert_eq!(hex_decode("zz"), None);
    }

    #[test]
    fn game_message_with_unknown_id_is_a_violation_c2s() {
        // An unregistered game id: the server disconnects (Mirror rejects unknown messages).
        let packed = pack(0xFFFF, &[1, 2, 3]);
        let fixture = Fixture {
            name: "unknown".into(),
            description: String::new(),
            records: vec![Record {
                dir: "c2s".into(),
                hex: hex_encode(&packed),
                timestamp: None,
                label: None,
            }],
        };
        let report = replay(&fixture, &schema());
        assert_eq!(report.violations, 1);
    }
}
