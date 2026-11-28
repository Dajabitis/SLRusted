//! Protocol replay: feeds recorded or synthetic messages through the local decoders and a
//! sans-IO Mirror server, classifying each outcome.
//!
//! Replay acceptance is not a comparison against the official server. Unknown payloads and
//! transforms are never discarded when comparing messages.

use mirror_proto::{Message, NetworkReader, unbatch, unpack};
use rand::{Rng, SeedableRng, rngs::StdRng};
use serde::{Deserialize, Serialize};

/// One recorded message: a packed Mirror message (id + payload), optionally inside a batch.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordFormat {
    #[default]
    Message,
    Batch,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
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
    /// Explicit framing; omitted by old single-message fixtures.
    #[serde(default)]
    pub format: RecordFormat,
    /// Transport channel, recorded for diagnostics; the Mirror replay is sans-I/O.
    #[serde(default)]
    pub channel: Option<u8>,
    /// Optional human-readable message type supplied by the trace producer.
    #[serde(default)]
    pub message_type: Option<String>,
    /// Additional simulated delay before delivery.
    #[serde(default)]
    pub delay_ms: f64,
    /// Begin a fresh logical connection immediately before this record.
    #[serde(default)]
    pub reconnect: bool,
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
    Accepted,
    Exact,
    Semantic,
    Nondeterministic,
    Different,
    Dropped,
    Violation,
}

/// The result of one record.
#[derive(Clone, Debug, Serialize)]
pub struct RecordResult {
    pub index: usize,
    pub label: Option<String>,
    pub dir: String,
    pub channel: Option<u8>,
    pub message_type: Option<String>,
    pub delivery_time: f64,
    pub verdict: Verdict,
    pub detail: String,
}

/// A replay report.
#[derive(Clone, Debug, Serialize)]
pub struct Report {
    pub fixture: String,
    pub records: Vec<RecordResult>,
    pub violations: usize,
    pub dropped: usize,
    pub options: ReplayOptions,
    pub error: Option<String>,
}

impl Report {
    pub fn ok(&self) -> bool {
        self.violations == 0 && self.error.is_none()
    }
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct ReplayOptions {
    pub seed: u64,
    pub loss_probability: f64,
    pub jitter_ms: f64,
}

impl Default for ReplayOptions {
    fn default() -> Self {
        Self {
            seed: 12345,
            loss_probability: 0.0,
            jitter_ms: 0.0,
        }
    }
}

/// Replays a fixture's client-to-server records through a sans-IO `MirrorServer`, checking
/// that each decodes and is accepted (no disconnect). Server-to-client records are decoded
/// with the bot's client decoder.
pub fn replay(fixture: &Fixture, schema: &sl_proto::Schema) -> Report {
    let options = ReplayOptions::default();
    replay_with_options(fixture, schema, options).unwrap_or_else(|error| Report {
        fixture: fixture.name.clone(),
        records: Vec::new(),
        violations: 1,
        dropped: 0,
        options,
        error: Some(error),
    })
}

/// Replay in simulated delivery-time order. Loss and jitter are deterministic for a seed.
pub fn replay_with_options(
    fixture: &Fixture,
    schema: &sl_proto::Schema,
    options: ReplayOptions,
) -> Result<Report, String> {
    if !options.loss_probability.is_finite()
        || !(0.0..=1.0).contains(&options.loss_probability)
        || !options.jitter_ms.is_finite()
        || options.jitter_ms < 0.0
    {
        return Err("invalid loss probability or jitter".into());
    }
    let mut rng = StdRng::seed_from_u64(options.seed);
    let mut schedule = Vec::with_capacity(fixture.records.len());
    for (index, record) in fixture.records.iter().enumerate() {
        let timestamp = record.timestamp.unwrap_or(index as f64 * 0.016);
        if !timestamp.is_finite()
            || timestamp < 0.0
            || !record.delay_ms.is_finite()
            || record.delay_ms < 0.0
        {
            return Err(format!("invalid timestamp or delay at record {index}"));
        }
        let jitter = if options.jitter_ms == 0.0 {
            0.0
        } else {
            (rng.gen_range(0.0..=1.0) * 2.0 - 1.0) * options.jitter_ms
        };
        let delivery = (timestamp + (record.delay_ms + jitter) / 1000.0).max(0.0);
        if !delivery.is_finite() {
            return Err(format!("delivery time overflow at record {index}"));
        }
        let dropped =
            options.loss_probability > 0.0 && rng.gen_range(0.0..1.0) < options.loss_probability;
        schedule.push((index, record, delivery, dropped));
    }
    schedule.sort_by(|a, b| a.2.total_cmp(&b.2).then(a.0.cmp(&b.0)));
    let mut server = sl_net::MirrorServer::new(sl_net::ServerConfig::default());
    for id in schema.game_message_ids() {
        server.register(id);
    }
    server.on_connected(1, 0.0);
    let mut results = Vec::new();
    let mut violations = 0;
    let mut dropped_count = 0;
    let mut connected = true;
    for (index, record, now, dropped) in schedule {
        if record.reconnect {
            if connected {
                server.on_disconnected(1);
            }
            server.on_connected(1, now);
            connected = true;
        }
        if dropped {
            dropped_count += 1;
            results.push(RecordResult {
                index,
                label: record.label.clone(),
                dir: record.dir.clone(),
                channel: record.channel,
                message_type: record.message_type.clone(),
                delivery_time: now,
                verdict: Verdict::Dropped,
                detail: "simulated loss".into(),
            });
            continue;
        }
        let bytes = match record.bytes() {
            Ok(b) => b,
            Err(e) => {
                violations += 1;
                results.push(RecordResult {
                    index,
                    label: record.label.clone(),
                    dir: record.dir.clone(),
                    channel: record.channel,
                    message_type: record.message_type.clone(),
                    delivery_time: now,
                    verdict: Verdict::Violation,
                    detail: e,
                });
                continue;
            }
        };
        let (verdict, detail) = match record.dir.as_str() {
            "c2s" if connected => replay_c2s(&mut server, &bytes, record.format, now),
            "s2c" if connected => replay_s2c(&bytes, record.format),
            "c2s" | "s2c" => (Verdict::Violation, "connection is closed".into()),
            _ => (Verdict::Violation, "invalid direction".into()),
        };
        if verdict == Verdict::Violation {
            violations += 1;
            if connected && record.dir == "c2s" {
                server.on_disconnected(1);
                connected = false;
            }
        }
        results.push(RecordResult {
            index,
            label: record.label.clone(),
            dir: record.dir.clone(),
            channel: record.channel,
            message_type: record.message_type.clone(),
            delivery_time: now,
            verdict,
            detail,
        });
    }
    Ok(Report {
        fixture: fixture.name.clone(),
        records: results,
        violations,
        dropped: dropped_count,
        options,
        error: None,
    })
}

fn messages(bytes: &[u8], format: RecordFormat) -> Result<Vec<&[u8]>, String> {
    match format {
        RecordFormat::Message => Ok(vec![bytes]),
        RecordFormat::Batch => unbatch(bytes)
            .map(|(_, messages)| messages)
            .map_err(|e| e.to_string()),
    }
}

fn replay_c2s(
    server: &mut sl_net::MirrorServer,
    bytes: &[u8],
    format: RecordFormat,
    now: f64,
) -> (Verdict, String) {
    let messages = match messages(bytes, format) {
        Ok(messages) => messages,
        Err(_) => return (Verdict::Violation, "malformed batch".into()),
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
    let batch = match format {
        RecordFormat::Batch => bytes.to_vec(),
        RecordFormat::Message => {
            let mut b = mirror_proto::Batcher::new(usize::MAX);
            b.add_message(bytes, now);
            b.take_batch().unwrap()
        }
    };
    server.on_data(1, &batch, now);
    if server.poll_disconnect().is_some() {
        return (Verdict::Violation, "server disconnected".into());
    }
    while server.poll_event().is_some() {}
    (Verdict::Accepted, detail.join("; "))
}

fn replay_s2c(bytes: &[u8], format: RecordFormat) -> (Verdict, String) {
    let messages = match messages(bytes, format) {
        Ok(messages) => messages,
        Err(_) => return (Verdict::Violation, "malformed batch".into()),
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
    (Verdict::Accepted, detail.join("; "))
}

/// Compare complete messages without discarding payloads or object transforms.
pub fn compare(a: &[u8], b: &[u8]) -> Verdict {
    let (Ok(ma), Ok(mb)) = (Message::decode(a), Message::decode(b)) else {
        return Verdict::Violation;
    };
    if a == b {
        return Verdict::Exact;
    }
    match (ma, mb) {
        (Some(ma @ Message::Ping { .. }), Some(mb @ Message::Ping { .. }))
        | (Some(ma @ Message::Pong { .. }), Some(mb @ Message::Pong { .. }))
            if ma.encode() == a && mb.encode() == b =>
        {
            Verdict::Nondeterministic
        }
        (Some(ma), Some(mb)) if ma == mb && ma.encode() == a && mb.encode() == b => {
            Verdict::Semantic
        }
        _ => Verdict::Different,
    }
}

pub fn hex_decode(s: &str) -> Option<Vec<u8>> {
    let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    if !s.is_ascii() || !s.len().is_multiple_of(2) {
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
                    ..Default::default()
                },
                Record {
                    dir: "c2s".into(),
                    hex: hex_encode(&Message::AddPlayer.encode()),
                    timestamp: None,
                    label: Some("addplayer".into()),
                    ..Default::default()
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
                ..Default::default()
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
        assert_eq!(compare(&a, &b), Verdict::Nondeterministic);
        assert_eq!(compare(&a, &a), Verdict::Exact);
    }

    #[test]
    fn different_messages_are_violations() {
        let a = Message::Ready.encode();
        let b = Message::AddPlayer.encode();
        assert_eq!(compare(&a, &b), Verdict::Different);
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
                format: RecordFormat::Batch,
                ..Default::default()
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
                ..Default::default()
            }],
        };
        let report = replay(&fixture, &schema());
        assert_eq!(report.violations, 1);
    }

    #[test]
    fn differing_unknown_payloads_are_not_semantically_equal() {
        let a = pack(0xffff, &[1, 2]);
        let b = pack(0xffff, &[1, 3]);
        assert_ne!(compare(&a, &b), Verdict::Semantic);
    }

    #[test]
    fn differing_command_payloads_are_not_semantically_equal() {
        let call = |payload| {
            Message::Command(mirror_proto::RemoteCall {
                net_id: 1,
                component_index: 0,
                function_hash: 2,
                payload,
            })
            .encode()
        };
        assert_ne!(compare(&call(vec![1]), &call(vec![2])), Verdict::Semantic);
    }

    #[test]
    fn identical_invalid_bytes_are_not_exact() {
        assert_eq!(compare(&[0], &[0]), Verdict::Violation);
    }

    #[test]
    fn non_ascii_hex_is_rejected_without_panicking() {
        assert!(hex_decode("💥").is_none());
    }

    #[test]
    fn invalid_direction_is_not_treated_as_server_to_client() {
        let fixture = Fixture {
            name: "bad direction".into(),
            description: String::new(),
            records: vec![Record {
                dir: "invalid".into(),
                hex: hex_encode(&Message::Ready.encode()),
                ..Default::default()
            }],
        };
        assert_eq!(replay(&fixture, &schema()).violations, 1);
    }

    #[test]
    fn a_packed_message_is_not_interpreted_as_an_empty_batch() {
        let fixture = Fixture {
            name: "packed".into(),
            description: String::new(),
            records: vec![Record {
                dir: "c2s".into(),
                hex: hex_encode(&[0; 8]),
                ..Default::default()
            }],
        };
        assert_eq!(replay(&fixture, &schema()).violations, 1);
    }

    #[test]
    fn replay_uses_timestamp_delay_and_channel_in_delivery_order() {
        let fixture = Fixture {
            name: "ordered".into(),
            description: String::new(),
            records: vec![
                Record {
                    dir: "c2s".into(),
                    hex: hex_encode(&Message::Ready.encode()),
                    timestamp: Some(1.0),
                    delay_ms: 500.0,
                    channel: Some(2),
                    ..Default::default()
                },
                Record {
                    dir: "c2s".into(),
                    hex: hex_encode(&Message::AddPlayer.encode()),
                    timestamp: Some(1.2),
                    channel: Some(3),
                    ..Default::default()
                },
            ],
        };
        let report = replay_with_options(&fixture, &schema(), ReplayOptions::default()).unwrap();
        assert!(report.ok());
        assert_eq!(
            report.records.iter().map(|r| r.index).collect::<Vec<_>>(),
            vec![1, 0]
        );
        assert_eq!(report.records[1].channel, Some(2));
        assert!((report.records[1].delivery_time - 1.5).abs() < 1e-10);
    }

    #[test]
    fn seeded_jitter_and_loss_are_reproducible() {
        let fixture = Fixture {
            name: "loss".into(),
            description: String::new(),
            records: (0..20)
                .map(|i| Record {
                    dir: "c2s".into(),
                    hex: hex_encode(&Message::Ready.encode()),
                    timestamp: Some(i as f64 / 100.0),
                    ..Default::default()
                })
                .collect(),
        };
        let options = ReplayOptions {
            seed: 42,
            loss_probability: 0.4,
            jitter_ms: 50.0,
        };
        let first = replay_with_options(&fixture, &schema(), options).unwrap();
        let second = replay_with_options(&fixture, &schema(), options).unwrap();
        let summary = |report: &Report| {
            report
                .records
                .iter()
                .map(|r| (r.index, r.delivery_time.to_bits(), r.verdict.clone()))
                .collect::<Vec<_>>()
        };
        assert_eq!(summary(&first), summary(&second));
        assert!(first.dropped > 0 && first.dropped < 20);
    }

    #[test]
    fn invalid_timing_and_loss_are_rejected() {
        let fixture = Fixture {
            name: "bad".into(),
            description: String::new(),
            records: vec![Record {
                dir: "c2s".into(),
                hex: "00".into(),
                timestamp: Some(-1.0),
                ..Default::default()
            }],
        };
        assert!(replay_with_options(&fixture, &schema(), ReplayOptions::default()).is_err());
        let options = ReplayOptions {
            loss_probability: 1.1,
            ..Default::default()
        };
        assert!(replay_with_options(&fixture, &schema(), options).is_err());
    }

    #[test]
    fn a_rejected_message_closes_the_connection_until_reconnect() {
        let mut fixture = Fixture {
            name: "reconnect".into(),
            description: String::new(),
            records: vec![
                Record {
                    dir: "c2s".into(),
                    hex: "01".into(),
                    ..Default::default()
                },
                Record {
                    dir: "c2s".into(),
                    hex: hex_encode(&Message::Ready.encode()),
                    ..Default::default()
                },
            ],
        };
        assert_eq!(replay(&fixture, &schema()).violations, 2);
        fixture.records[1].reconnect = true;
        assert_eq!(replay(&fixture, &schema()).violations, 1);
    }
}
