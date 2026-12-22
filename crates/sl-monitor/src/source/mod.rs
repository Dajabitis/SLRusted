//! Background polling. The UI thread never performs network or process I/O.

pub mod http;
pub mod prometheus;

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{SyncSender, TrySendError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use sl_telemetry::{LogEntry, Snapshot, schema::SCHEMA_VERSION};

use crate::config::Options;
use crate::local::{LocalSampler, LocalStats};
use crate::model::SourceKind;

/// One successful poll.
#[derive(Clone, Debug)]
pub struct PollData {
    pub snapshot: Snapshot,
    pub source: SourceKind,
    pub at: Instant,
    pub fetch_ms: u64,
    pub local: LocalStats,
    /// Lines from `--log`; used only when the snapshot carries no server log ring.
    pub log_tail: Vec<LogEntry>,
}

#[derive(Clone, Debug)]
pub enum PollResult {
    Data(Box<PollData>),
    Failure {
        error: String,
        at: Instant,
        local: LocalStats,
        failures: u32,
    },
}

pub struct Poller {
    stop: Arc<AtomicBool>,
    pause: Arc<AtomicBool>,
    refresh: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl Poller {
    pub fn spawn(options: Options, sender: SyncSender<PollResult>) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let pause = Arc::new(AtomicBool::new(false));
        let refresh = Arc::new(AtomicBool::new(false));
        let thread_stop = stop.clone();
        let thread_pause = pause.clone();
        let thread_refresh = refresh.clone();
        let handle = thread::Builder::new()
            .name("sl-monitor-poll".into())
            .spawn(move || {
                poll_loop(options, sender, thread_stop, thread_pause, thread_refresh);
            });
        Self {
            stop,
            pause,
            refresh,
            handle: handle.ok(),
        }
    }

    pub fn set_paused(&self, paused: bool) {
        self.pause.store(paused, Ordering::Release);
    }

    pub fn is_paused(&self) -> bool {
        self.pause.load(Ordering::Acquire)
    }

    pub fn request_refresh(&self) {
        self.refresh.store(true, Ordering::Release);
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.refresh.store(true, Ordering::Release);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for Poller {
    fn drop(&mut self) {
        self.stop();
    }
}

fn poll_loop(
    options: Options,
    sender: SyncSender<PollResult>,
    stop: Arc<AtomicBool>,
    pause: Arc<AtomicBool>,
    refresh: Arc<AtomicBool>,
) {
    let mut local = LocalSampler::new(options.pid);
    let mut failures = 0u32;
    let mut next_at = Instant::now();
    loop {
        if stop.load(Ordering::Acquire) {
            break;
        }
        if pause.load(Ordering::Acquire) {
            sleep_interruptible(&stop, &refresh, Duration::from_millis(100));
            next_at = Instant::now();
            continue;
        }
        let forced = refresh.swap(false, Ordering::AcqRel);
        if !forced && Instant::now() < next_at {
            let remaining = next_at.saturating_duration_since(Instant::now());
            sleep_interruptible(&stop, &refresh, remaining.min(Duration::from_millis(50)));
            continue;
        }
        let started = Instant::now();
        let fetched = fetch(&options);
        let fetched_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        let mut local_stats = local.sample();
        match fetched {
            Ok((snapshot, source, log_tail)) => {
                let data = poll_data(snapshot, source, fetched_ms, local_stats, log_tail);
                failures = 0;
                if send(&sender, PollResult::Data(Box::new(data))).is_err() {
                    break;
                }
                next_at = Instant::now() + options.interval;
            }
            Err(error) => {
                failures = failures.saturating_add(1);
                local_stats.error = Some(error.clone());
                if send(
                    &sender,
                    PollResult::Failure {
                        error,
                        at: Instant::now(),
                        local: local_stats,
                        failures,
                    },
                )
                .is_err()
                {
                    break;
                }
                // Retry quickly at first, then settle at a five-second backoff. The UI stays
                // interactive throughout and keeps the last good snapshot visible.
                let multiplier = failures.min(5);
                next_at = Instant::now() + options.interval * multiplier;
            }
        }
    }
}

fn poll_data(
    snapshot: Snapshot,
    source: SourceKind,
    fetch_ms: u64,
    local: LocalStats,
    log_tail: Vec<LogEntry>,
) -> PollData {
    // Neither server source binds this frame to the sampled local process.
    // Keep host observations separate even when numeric PIDs coincide.
    PollData {
        snapshot,
        source,
        at: Instant::now(),
        fetch_ms,
        local,
        log_tail,
    }
}

/// Fetches one snapshot without starting the UI. Used by `--check` and tests.
pub fn probe_once(options: &Options) -> Result<PollData, String> {
    let started = Instant::now();
    let (snapshot, source, log_tail) = fetch(options)?;
    let fetch_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let mut local = LocalSampler::new(options.pid);
    Ok(poll_data(
        snapshot,
        source,
        fetch_ms,
        local.sample(),
        log_tail,
    ))
}

fn fetch(options: &Options) -> Result<(Snapshot, SourceKind, Vec<LogEntry>), String> {
    let mut errors = Vec::new();
    let mut result: Option<(Snapshot, SourceKind)> = None;
    if let Some(url) = &options.telemetry_url {
        match fetch_telemetry(url) {
            Ok(snapshot) => result = Some((snapshot, SourceKind::Telemetry)),
            Err(error) => errors.push(format!("telemetry: {error}")),
        }
    }
    if result.is_none()
        && let Some(url) = &options.metrics_url
    {
        match fetch_prometheus(url, &options.server_config) {
            Ok(snapshot) => result = Some((snapshot, SourceKind::Prometheus)),
            Err(error) => errors.push(format!("prometheus: {error}")),
        }
    }
    let (mut snapshot, source) = result.ok_or_else(|| errors.join("; "))?;
    let log_tail = match &options.log_path {
        Some(path) => tail_log(path, 300).unwrap_or_default(),
        None => Vec::new(),
    };
    if snapshot.logs.is_empty() && !log_tail.is_empty() {
        snapshot.logs = log_tail.clone();
    }
    Ok((snapshot, source, log_tail))
}

fn fetch_telemetry(url: &str) -> Result<Snapshot, String> {
    let parsed = http::parse_http_url(url)?;
    let body = http::get(&parsed)?;
    let snapshot: Snapshot = serde_json::from_slice(&body)
        .map_err(|error| format!("invalid telemetry JSON: {error}"))?;
    if snapshot.schema_version > SCHEMA_VERSION {
        return Err(format!(
            "schema version {} is newer than this monitor ({SCHEMA_VERSION}); update sl-monitor",
            snapshot.schema_version
        ));
    }
    Ok(snapshot)
}

fn fetch_prometheus(
    url: &str,
    config: &crate::config::ServerConfigView,
) -> Result<Snapshot, String> {
    let parsed = http::parse_http_url(url)?;
    let body = http::get(&parsed)?;
    let text = String::from_utf8(body)
        .map_err(|_| "the metrics endpoint returned non-UTF-8 data".to_owned())?;
    prometheus::snapshot(&text, config)
}

fn send(sender: &SyncSender<PollResult>, result: PollResult) -> Result<(), ()> {
    match sender.try_send(result) {
        Ok(()) => Ok(()),
        Err(TrySendError::Full(_)) => Ok(()),
        Err(TrySendError::Disconnected(_)) => Err(()),
    }
}

fn sleep_interruptible(stop: &AtomicBool, refresh: &AtomicBool, duration: Duration) {
    let deadline = Instant::now() + duration;
    while Instant::now() < deadline {
        if stop.load(Ordering::Acquire) || refresh.load(Ordering::Acquire) || duration.is_zero() {
            return;
        }
        thread::sleep(Duration::from_millis(25));
    }
}

/// Reads at most the last 128 KiB of a log file and returns the last `max_lines` lines.
fn tail_log(path: &Path, max_lines: usize) -> Result<Vec<LogEntry>, String> {
    const MAX_BYTES: u64 = 128 * 1024;
    let mut file =
        std::fs::File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let length = file
        .metadata()
        .map_err(|error| format!("{}: {error}", path.display()))?
        .len();
    let start = length.saturating_sub(MAX_BYTES);
    file.seek(SeekFrom::Start(start))
        .map_err(|error| format!("{}: {error}", path.display()))?;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    let text = String::from_utf8_lossy(&bytes);
    let mut lines: Vec<&str> = text.lines().collect();
    if start > 0 && !lines.is_empty() {
        // The first line is likely a partial read.
        lines.remove(0);
    }
    let lines = &lines[lines.len().saturating_sub(max_lines)..];
    Ok(lines
        .iter()
        .enumerate()
        .map(|(index, line)| LogEntry {
            seq: (index + 1) as u64,
            unix_ms: None,
            level: classify_line(line),
            text: truncate(line, 512),
        })
        .collect())
}

fn classify_line(line: &str) -> String {
    let lower = line.trim_start().to_ascii_lowercase();
    if lower.starts_with("error") || lower.starts_with("err") {
        "ERROR".into()
    } else if lower.starts_with("warn") {
        "WARN".into()
    } else if lower.starts_with("info") {
        "INFO".into()
    } else {
        "RAW".into()
    }
}

fn truncate(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.to_owned();
    }
    let mut end = limit;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    // PIDs are inert M2b reference labels. Frame times and OS samples are synthetic.
    fn synthetic_process(pid: u32, start_unix_secs: u64, cpu: f64, rss: u64) -> LocalStats {
        LocalStats {
            process: Some(crate::local::LocalProcess {
                pid,
                start_unix_secs,
                cpu_percent: cpu,
                rss_bytes: rss,
            }),
            ..Default::default()
        }
    }

    #[test]
    fn historical_pid_attribution_reports_all_unverified_metric_locations() {
        let mut snapshot = Snapshot::empty();
        snapshot.server.pid = Some(381);
        snapshot.server.started_unix_ms = Some(100_123);
        snapshot.generated_unix_ms = Some(200_124);
        let data = poll_data(
            snapshot,
            SourceKind::Telemetry,
            1,
            synthetic_process(381, 201, 87.5, 8192),
            Vec::new(),
        );
        let snapshot = data.snapshot;

        let actual = (
            snapshot
                .overview
                .cpu
                .as_ref()
                .and_then(|v| v.process_percent),
            snapshot.overview.memory.as_ref().and_then(|v| v.rss_bytes),
            snapshot.memory.as_ref().and_then(|v| v.rss_bytes),
            snapshot.server.uptime_secs,
        );
        // One assertion prints all four locations. Do not ignore a location when another fails.
        assert_eq!(
            actual,
            (None, None, None, None),
            "unverified CPU, overview RSS, detailed RSS, uptime (in order)",
        );
    }

    #[test]
    fn historical_pid_sample_leaves_neighbor_server_measurements_unchanged() {
        let mut b = Snapshot::empty();
        b.server.pid = Some(386);
        b.server.started_unix_ms = Some(101_500);
        b.generated_unix_ms = Some(201_500);
        b.server.uptime_secs = Some(100.0);
        b.overview.cpu = Some(sl_telemetry::ProcessCpuSection {
            process_percent: Some(12.5),
            ..Default::default()
        });
        b.overview.memory = Some(sl_telemetry::MemorySummary {
            rss_bytes: Some(4096),
            working_set_bytes: None,
        });
        b.memory.get_or_insert_with(Default::default).rss_bytes = Some(4096);
        let unchanged = b.clone();

        // Neighbor CPU/RSS/uptime are genuine frame values in this fixture, not an
        // assumption that numeric PID 386 authorizes attaching local observations.
        let data = poll_data(
            b,
            SourceKind::Telemetry,
            1,
            synthetic_process(381, 201, 87.5, 8192),
            Vec::new(),
        );
        assert_eq!(data.snapshot, unchanged);
    }

    #[test]
    fn replayed_same_pid_frame_keeps_finite_local_cpu_separate_and_preserves_measured_zeroes() {
        let mut frame = Snapshot::empty();
        frame.server.pid = Some(381);
        frame.server.started_unix_ms = Some(100_123);
        frame.generated_unix_ms = Some(200_124);

        let assert_local = |data: &PollData, start, cpu: f64, rss| {
            let process = data.local.process.as_ref().expect("local sample survives");
            assert_eq!(process.pid, 381);
            assert_eq!(process.start_unix_secs, start);
            assert!(process.cpu_percent.is_finite());
            assert_eq!(process.cpu_percent, cpu);
            assert_eq!(process.rss_bytes, rss);
        };
        let first = poll_data(
            frame.clone(),
            SourceKind::Telemetry,
            1,
            synthetic_process(381, 100, 12.5, 4096),
            Vec::new(),
        );
        assert_local(&first, 100, 12.5, 4096);
        assert_eq!(first.snapshot, frame);

        // A replay of the same encoded fields meets a reused PID and a second finite
        // injected CPU sample. It cannot inherit CPU, either RSS field, or uptime.
        let replay = poll_data(
            frame.clone(),
            SourceKind::Telemetry,
            1,
            synthetic_process(381, 201, 87.5, 8192),
            Vec::new(),
        );
        assert_local(&replay, 201, 87.5, 8192);
        assert_eq!(replay.snapshot, frame);

        frame.server.uptime_secs = Some(0.0);
        frame.overview.cpu = Some(sl_telemetry::ProcessCpuSection {
            process_percent: Some(0.0),
            ..Default::default()
        });
        frame.overview.memory = Some(sl_telemetry::MemorySummary {
            rss_bytes: Some(0),
            working_set_bytes: None,
        });
        frame.memory.get_or_insert_with(Default::default).rss_bytes = Some(0);
        let measured = poll_data(
            frame.clone(),
            SourceKind::Telemetry,
            1,
            synthetic_process(381, 201, 87.5, 8192),
            Vec::new(),
        );
        assert_local(&measured, 201, 87.5, 8192);
        assert_eq!(measured.snapshot, frame);
    }

    #[test]
    fn local_process_fallback_never_uses_another_pid() {
        let mut snapshot = Snapshot::empty();
        snapshot.server.pid = Some(22);
        let local = LocalStats {
            process: Some(crate::local::LocalProcess {
                pid: 11,
                cpu_percent: 70.0,
                rss_bytes: 4096,
                start_unix_secs: 1,
            }),
            ..Default::default()
        };
        let snapshot = poll_data(snapshot, SourceKind::Telemetry, 1, local, Vec::new()).snapshot;
        assert!(snapshot.overview.cpu.is_none());
        assert!(snapshot.overview.memory.is_none());
        assert!(snapshot.server.uptime_secs.is_none());
    }

    #[test]
    fn prometheus_without_frame_identity_keeps_explicit_local_sample_separate() {
        let snapshot = Snapshot::empty();
        let data = poll_data(
            snapshot.clone(),
            SourceKind::Prometheus,
            1,
            synthetic_process(381, 201, 87.5, 8192),
            Vec::new(),
        );

        assert_eq!(data.snapshot, snapshot);
        assert!(data.snapshot.server.pid.is_none());
        assert!(data.snapshot.server.started_unix_ms.is_none());
        assert!(data.snapshot.memory.is_none());
        assert_eq!(
            data.local.process.as_ref().map(|process| process.pid),
            Some(381),
        );
    }

    #[test]
    fn tails_only_the_requested_number_of_lines() {
        let path = std::env::temp_dir().join("sl-monitor-tail-test.log");
        let content: String = (0..50).map(|index| format!("line {index}\n")).collect();
        std::fs::write(&path, content).unwrap();
        let entries = tail_log(&path, 10).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(entries.len(), 10);
        assert_eq!(entries[9].text, "line 49");
    }

    #[test]
    fn probe_reads_a_live_snapshot_and_reports_a_lost_server() {
        use crate::config::{Options, ServerConfigView};
        use sl_telemetry::{Snapshot, TelemetryServer};
        let server = TelemetryServer::start("127.0.0.1:0".parse().unwrap()).unwrap();
        let mut published = Snapshot::empty();
        let local_pid = std::process::id();
        published.server.pid = Some(local_pid);
        published.server.started_unix_ms = Some(100_123);
        published.server.name = Some("test server".into());
        server.publish(published);
        let options = Options {
            language: crate::locale::Language::English,
            telemetry_url: Some(format!("http://{}/v1/snapshot", server.address())),
            metrics_url: None,
            config_path: None,
            interval: Duration::from_millis(1000),
            export_dir: std::env::temp_dir(),
            pid: Some(local_pid),
            log_path: None,
            server_config: ServerConfigView::default(),
            check: true,
            json: false,
        };
        let data = probe_once(&options).unwrap();
        assert_unenriched_server_frame(&data, local_pid);

        let (sender, receiver) = std::sync::mpsc::sync_channel(2);
        let mut poller = Poller::spawn(options.clone(), sender);
        match receiver.recv_timeout(Duration::from_secs(5)).unwrap() {
            PollResult::Data(data) => assert_unenriched_server_frame(&data, local_pid),
            PollResult::Failure { error, .. } => panic!("unexpected fetch failure: {error}"),
        }
        poller.stop();
        drop(server);
        let error = probe_once(&options).unwrap_err();
        assert!(error.contains("telemetry"), "{error}");
    }

    #[test]
    fn loopback_poller_and_app_recover_fresh_telemetry_at_same_endpoint() {
        use std::io::{BufRead, BufReader, Write};
        use std::net::TcpListener;

        use crate::app::App;
        use crate::config::ServerConfigView;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = listener.local_addr().unwrap();
        let options = Options {
            language: crate::locale::Language::English,
            telemetry_url: Some(format!("http://{address}/v1/snapshot")),
            metrics_url: None,
            config_path: None,
            interval: Duration::from_secs(60),
            export_dir: std::env::temp_dir(),
            pid: Some(std::process::id()),
            log_path: None,
            server_config: ServerConfigView::default(),
            check: false,
            json: false,
        };
        let mut app = App::new(options.clone());
        let (sender, receiver) = std::sync::mpsc::sync_channel(2);
        let mut poller = Poller::spawn(options, sender);
        let respond = |snapshot: Option<&Snapshot>| {
            let deadline = Instant::now() + Duration::from_secs(5);
            let mut socket = loop {
                match listener.accept() {
                    Ok((socket, peer)) => {
                        assert!(peer.ip().is_loopback());
                        assert_eq!(socket.local_addr().unwrap(), address);
                        break socket;
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        assert!(Instant::now() < deadline, "Monitor did not connect");
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(error) => panic!("unexpected local accept failure: {error}"),
                }
            };
            let timeout = Some(Duration::from_secs(2));
            socket.set_nonblocking(false).unwrap();
            socket.set_read_timeout(timeout).unwrap();
            socket.set_write_timeout(timeout).unwrap();
            let mut request = BufReader::new((&mut socket).take(1024));
            let mut line = Vec::new();
            request.read_until(b'\n', &mut line).unwrap();
            assert_eq!(line, b"GET /v1/snapshot HTTP/1.1\r\n");
            let mut matched_host = false;
            loop {
                line.clear();
                assert_ne!(request.read_until(b'\n', &mut line).unwrap(), 0);
                if line == b"\r\n" {
                    break;
                }
                matched_host |= line == format!("Host: {address}\r\n").as_bytes();
            }
            assert!(matched_host);
            drop(request);
            if let Some(snapshot) = snapshot {
                let body = serde_json::to_vec(snapshot).unwrap();
                write!(
                    socket,
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                )
                .unwrap();
                socket.write_all(&body).unwrap();
            }
            // None closes a real accepted connection without a response. The
            // listener stays owned so the next connection uses the same address.
        };
        let mut older = Snapshot::empty();
        older.server.pid = Some(std::process::id());
        older.server.started_unix_ms = Some(100_123);
        older.generated_unix_ms = Some(101_000);
        older.server.actual_tps = Some(40.0);
        respond(Some(&older));
        let result = receiver.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(
            matches!(&result, PollResult::Data(data) if data.source == SourceKind::Telemetry
            && data.snapshot == older)
        );
        app.apply(result);
        assert_eq!(app.snapshot().server.actual_tps, Some(40.0));
        let first = app.telemetry.received_at.expect("first poll receipt");
        assert!(app.last_error.is_none());

        poller.request_refresh();
        respond(None);
        let result = receiver.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(
            matches!(&result, PollResult::Failure { error, failures: 1, .. }
            if error.contains("telemetry:"))
        );
        app.apply(result);
        assert_eq!(app.telemetry.received_at, Some(first));
        assert_eq!(app.snapshot().server.actual_tps, Some(40.0));
        assert!(app.last_error.is_some());
        assert_eq!(app.snapshot().server.uptime_secs, None);

        let mut newer = older;
        newer.server.started_unix_ms = Some(200_123);
        newer.generated_unix_ms = Some(201_000);
        newer.server.actual_tps = Some(55.0);
        poller.request_refresh();
        respond(Some(&newer));
        let result = receiver.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(
            matches!(&result, PollResult::Data(data) if data.source == SourceKind::Telemetry
            && data.snapshot == newer)
        );
        app.apply(result);
        assert!(app.telemetry.received_at.is_some_and(|at| at > first));
        assert_eq!(app.identity, Some((std::process::id(), 200_123)));
        assert_eq!(app.restarts, 1);
        assert_eq!(app.snapshot().server.actual_tps, Some(55.0));
        assert_eq!(app.snapshot().server.uptime_secs, None);
        assert!(app.last_error.is_none());
        poller.stop();
    }

    fn assert_unenriched_server_frame(data: &PollData, pid: u32) {
        assert_eq!(data.source, SourceKind::Telemetry);
        assert_eq!(data.snapshot.server.pid, Some(pid));
        assert_eq!(
            data.local.process.as_ref().map(|process| process.pid),
            Some(pid)
        );
        assert_eq!(data.snapshot.server.started_unix_ms, Some(100_123));
        assert!(data.snapshot.server.uptime_secs.is_none());
        assert!(data.snapshot.overview.cpu.is_none());
        assert!(data.snapshot.overview.memory.is_none());
        assert!(data.snapshot.memory.is_none());
    }

    #[test]
    fn missing_log_is_an_error_not_a_panic() {
        assert!(tail_log(Path::new("definitely-missing.log"), 10).is_err());
    }
}
