//! Stock #53 queue reference through Named and the new passive Greenfield cohort.
//! Real stock console dispatcher and Session enqueue, owner drain, clear generation,
//! playback without duplicate acceptance, and the final native-only fact after retirement.
use super::*;
use super::cassie_radio_installed_case::{self, CassieRadioCase};
use mirror_proto::{NetworkReader, message_id, unbatch};
use sl_config::slforge::ManagedBackend;
use sl_game::announcements::Payload;
use sl_game::cassie::{self, Database};
use sl_plugin_api::CassieAnnouncementQueued;

const WITNESS: &str = "witness.local.cassie-queue-named";
const OPERATION: &str = "cassie_announcement_queued";
const ASSEMBLY: &str = "CassieQueueNamedWitness.dll";
const ACTIVE: &str = "CassieQueueActiveProbe";
const CASE: &str = "SLFORGE_CASSIE_QUEUE_CASE";
const LOG: &str = "SLFORGE_CASSIE_QUEUE_LOG";
const CASSIE_TTS_PAYLOAD: &str = "Cassie.CassieTtsPayload";

fn mode_name(subtitles_mode: i32) -> &'static str {
    match subtitles_mode {
        0 => "None",
        1 => "Automatic",
        2 => "Custom",
        3 => "Translation",
        other => panic!("unexpected CASSIE subtitle mode {other}"),
    }
}

/// Canonical native fact shared by the Rust EventBus observer and the C# witness row.
/// Priority is compared by exact IEEE-754 bits, not formatted text.
fn fact(content: &str, background: bool, subtitles_mode: i32, priority: f32) -> String {
    format!(
        "53;{content}|{}|{subtitles_mode}|{}|{:08x}",
        i32::from(background),
        mode_name(subtitles_mode),
        priority.to_bits()
    )
}

struct Trace {
    active: bool,
    native_total: usize,
    log: PathBuf,
    native: Arc<Mutex<Vec<String>>>,
    expected: Vec<String>,
}

impl Trace {
    fn new(active: bool, log: PathBuf) -> Self {
        assert!(log.is_absolute() && log.parent().unwrap().is_dir() && !log.exists());
        Self {
            active,
            native_total: 0,
            log,
            native: Default::default(),
            expected: vec!["enable".into()],
        }
    }

    fn managed(&self) -> Vec<String> {
        std::fs::read_to_string(&self.log)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    fn assert_managed(&self) {
        assert_eq!(self.managed(), self.expected);
    }

    fn assert_enabled(&self) {
        let enabled = vec!["enable".to_owned()];
        assert_eq!(
            self.managed(),
            enabled,
            "the real witness must log exactly its OnEnabled row after managed start"
        );
    }

    fn assert_pending(&self, f: &Harness, pending: usize) {
        assert!(
            self.native.lock().unwrap().is_empty(),
            "post fact crossed before the owner drain"
        );
        assert_eq!(f.session.cassie_pending(), pending);
        self.assert_managed();
    }

    fn stage(&mut self, f: &mut Harness, facts: &[String], retired: bool) {
        // Drain the real Session owner queue at the same tick (not a synthetic EventBus send).
        f.session.drain_pending_events(&mut f.server, &f.players);
        assert_eq!(std::mem::take(&mut *self.native.lock().unwrap()), facts);
        self.native_total += facts.len();
        if self.active && !retired {
            self.expected
                .extend(facts.iter().map(|row| format!("typed;{row}")));
        }
        self.assert_managed();
        let routes = f
            .runtime
            .take_cost_snapshot()
            .into_iter()
            .filter(|row| row.operation == OPERATION)
            .collect::<Vec<_>>();
        if self.active && !retired && !facts.is_empty() {
            assert_eq!(routes.len(), 1, "expected one measured route row");
            let row = &routes[0];
            assert_eq!(row.plugin_id, WITNESS);
            assert_eq!(
                (row.calls, row.rejections, row.dropped_records),
                (facts.len() as u64, 0, 0)
            );
        } else {
            assert!(
                routes.is_empty(),
                "inactive, stale or retired route charged"
            );
        }
    }

    fn retire(&mut self, f: &mut Harness) {
        f.runtime.shutdown_with_bus(f.server.plugin_events());
        assert!(f.runtime.shutdown && f.runtime.host.is_none() && f.runtime.greenfield.is_none());
        self.expected.push("disable".into());
        self.assert_managed();
    }
}

fn payload_duration(f: &Harness, content: &str, background: bool) -> f64 {
    let payload = Payload::tts(content, true, background);
    cassie::total_duration(
        f.session
            .cassie_database()
            .expect("registered PB1 CASSIE database"),
        &payload,
    )
}

fn advance_to(f: &mut Harness, target: f64) {
    assert!(target >= f.now, "time must not move backwards");
    f.tick(target - f.now);
}

/// Every `Cassie.CassieTtsPayload` sent to `conn` since the last poll: `(content, mode byte)`.
fn cassie_payloads(f: &mut Harness, conn: ConnectionId) -> Vec<(String, u8)> {
    f.server.flush(f.now);
    let wanted = message_id(CASSIE_TTS_PAYLOAD);
    let mut out = Vec::new();
    while let Some(transmit) = f.server.poll_transmit() {
        if transmit.conn != conn {
            continue;
        }
        for message in unbatch(&transmit.data).unwrap().1 {
            if let Ok((id, payload)) = mirror_proto::unpack(message)
                && id == wanted
            {
                let mut reader = NetworkReader::new(payload);
                let content = reader.read_string().unwrap().unwrap();
                let mode = reader.read_u8().unwrap();
                out.push((content, mode));
            }
        }
    }
    out
}

#[test]
#[ignore = "requires pinned local PB1 data, exact installed SDK2 witness and one process per case"]
fn installed_cassie_queue_reports_only_accepted_enqueue() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let case = CassieRadioCase::read(CASE, WITNESS, ASSEMBLY, ACTIVE, "CassieQueueIdleProbe");
    let log = PathBuf::from(std::env::var_os(LOG).expect("fresh managed log"));
    // Runtime::start synchronously writes OnEnabled; the log must be fresh before boot.
    let mut trace = Trace::new(case.deliver, log);
    let data = PathBuf::from(std::env::var_os("SLRUSTED_TEST_DATA").expect("pinned PB1 data"));
    assert!(data.is_absolute() && data.is_dir());

    let (mut f, _) = Harness::with_managed_backend(false, case.backend);
    assert_eq!(f.runtime.host.is_some(), case.backend == ManagedBackend::Named);
    assert_eq!(f.runtime.greenfield.is_some(), case.backend == ManagedBackend::Greenfield);
    trace.assert_enabled();
    let stopped = case.retire_before_stimulus;
    if stopped {
        // This is the historical Named retired-before-stimulus control only.
        trace.retire(&mut f);
    }

    // Real extracted CASSIE clip database: the words are asserted by the existing
    // cassie_commands test, and playback duration is computed from the same stock data.
    let db = Database::load(&data.join("world/cassie.json")).expect("pinned PB1 cassie.json");
    for word in ["ATTENTIONALLPERSONNEL", "SCPSUBJECTS"] {
        assert!(db.get(word).is_some(), "missing CASSIE line {word}");
    }
    f.session.set_cassie_database(db);

    let _joined = f.connect();
    f.server.set_ready(PLAYER);
    // Read the session/world setup transmissions first so later checks only see CASSIE.
    let _ = cassie_payloads(&mut f, PLAYER);

    let record = trace.native.clone();
    let watch = f
        .server
        .plugin_events()
        .subscribe::<CassieAnnouncementQueued>(move |value| {
            record.lock().unwrap().push(fact(
                &value.content,
                value.background,
                value.subtitles_mode,
                value.priority,
            ));
        })
        .unwrap();

    // --- A: ordinary `cassie` command: background + automatic subtitles, priority 0.
    // It is accepted into the queue at the command, reported on the owner drain while
    // still pending, and never re-reported at playback or word boundaries.
    const MAIN: &str = "ATTENTIONALLPERSONNEL SCPSUBJECTS ";
    let main_duration = payload_duration(&f, MAIN, true);
    assert!(main_duration > 2.5, "background lead-in plus spoken words");
    assert_eq!(
        f.command(Sender::Console, "cassie attentionallpersonnel scpsubjects"),
        "Announcement sent!"
    );
    trace.assert_pending(&f, 1);
    trace.stage(&mut f, &[fact(MAIN, true, 1, 0.0)], stopped);
    assert_eq!(
        f.session.cassie_pending(),
        1,
        "drain must not play the queue"
    );
    let start = f.now;
    f.tick(0.0);
    assert_eq!(
        f.session.cassie_pending(),
        0,
        "first tick plays the queue entry"
    );
    assert_eq!(cassie_payloads(&mut f, PLAYER), [(MAIN.to_owned(), 128)]);
    // Starting playback is not another queue acceptance.
    trace.stage(&mut f, &[], stopped);
    for fraction in [0.25, 0.5, 0.75] {
        advance_to(&mut f, start + main_duration * fraction);
        assert_eq!(f.session.cassie_pending(), 0);
        assert!(
            cassie_payloads(&mut f, PLAYER).is_empty(),
            "word boundary replay"
        );
        trace.stage(&mut f, &[], stopped);
    }
    advance_to(&mut f, start + main_duration + 0.05);
    assert!(cassie_payloads(&mut f, PLAYER).is_empty());
    trace.stage(&mut f, &[], stopped);
    advance_to(&mut f, start + main_duration + 3.1 + 0.05);
    assert!(cassie_payloads(&mut f, PLAYER).is_empty());
    trace.stage(&mut f, &[], stopped);

    // --- B: `cassie_sl` alias: automatic subtitles, no background, priority 0.
    const SILENT: &str = "ATTENTIONALLPERSONNEL ";
    let silent_duration = payload_duration(&f, SILENT, false);
    let start = f.now;
    assert_eq!(
        f.command(Sender::Console, "cassie_sl attentionallpersonnel"),
        "Silent announcement sent!"
    );
    trace.assert_pending(&f, 1);
    trace.stage(&mut f, &[fact(SILENT, false, 1, 0.0)], stopped);
    f.tick(0.0);
    assert_eq!(f.session.cassie_pending(), 0);
    assert_eq!(cassie_payloads(&mut f, PLAYER), [(SILENT.to_owned(), 1)]);
    trace.stage(&mut f, &[], stopped);
    advance_to(&mut f, start + silent_duration + 1.0 + 0.05);
    assert!(cassie_payloads(&mut f, PLAYER).is_empty());
    trace.stage(&mut f, &[], stopped);

    // --- C: `cassieadvanced None false`: no subtitles, no background.
    let start = f.now;
    assert_eq!(
        f.command(
            Sender::Console,
            "cassieadvanced None false ATTENTIONALLPERSONNEL"
        ),
        "Announcement sent!"
    );
    trace.assert_pending(&f, 1);
    trace.stage(&mut f, &[fact(SILENT, false, 0, 0.0)], stopped);
    f.tick(0.0);
    assert_eq!(f.session.cassie_pending(), 0);
    assert_eq!(cassie_payloads(&mut f, PLAYER), [(SILENT.to_owned(), 0)]);
    trace.stage(&mut f, &[], stopped);
    advance_to(&mut f, start + silent_duration + 1.0 + 0.05);
    assert!(cassie_payloads(&mut f, PLAYER).is_empty());
    trace.stage(&mut f, &[], stopped);

    // --- D: `cassieadvanced Custom true 2 ...`: custom subtitles, background.
    let start = f.now;
    assert_eq!(
        f.command(
            Sender::Console,
            "cassieadvanced custom true 2 custom subtitle attentionallpersonnel scpsubjects",
        ),
        "Announcement sent!"
    );
    trace.assert_pending(&f, 1);
    trace.stage(&mut f, &[fact(MAIN, true, 2, 0.0)], stopped);
    f.tick(0.0);
    assert_eq!(f.session.cassie_pending(), 0);
    assert_eq!(cassie_payloads(&mut f, PLAYER), [(MAIN.to_owned(), 129)]);
    trace.stage(&mut f, &[], stopped);
    advance_to(&mut f, start + main_duration + 3.1 + 0.05);
    assert!(cassie_payloads(&mut f, PLAYER).is_empty());
    trace.stage(&mut f, &[], stopped);

    // --- E: two accepted enqueues before one drain preserve FIFO and one cost each.
    const SUBJECTS: &str = "SCPSUBJECTS ";
    let subjects_duration = payload_duration(&f, SUBJECTS, false);
    assert_eq!(
        f.command(Sender::Console, "cassie_sl attentionallpersonnel"),
        "Silent announcement sent!"
    );
    assert_eq!(
        f.command(Sender::Console, "cassie_sl scpsubjects"),
        "Silent announcement sent!"
    );
    trace.assert_pending(&f, 2);
    trace.stage(
        &mut f,
        &[fact(SILENT, false, 1, 0.0), fact(SUBJECTS, false, 1, 0.0)],
        stopped,
    );
    let start = f.now;
    f.tick(0.0);
    assert_eq!(f.session.cassie_pending(), 1);
    assert_eq!(cassie_payloads(&mut f, PLAYER), [(SILENT.to_owned(), 1)]);
    trace.stage(&mut f, &[], stopped);
    advance_to(&mut f, start + silent_duration + 1.0 + 0.05);
    assert_eq!(f.session.cassie_pending(), 0);
    assert_eq!(cassie_payloads(&mut f, PLAYER), [(SUBJECTS.to_owned(), 1)]);
    trace.stage(&mut f, &[], stopped);
    let second_start = f.now;
    advance_to(&mut f, second_start + subjects_duration + 1.0 + 0.05);
    assert!(cassie_payloads(&mut f, PLAYER).is_empty());
    trace.stage(&mut f, &[], stopped);

    // --- F: stale control. `clearcassie` bumps the native generation and drops the
    // undrained acceptance; the clear packet is broadcast but no queue event is emitted.
    assert_eq!(
        f.command(Sender::Console, "cassie attentionallpersonnel"),
        "Announcement sent!"
    );
    trace.assert_pending(&f, 1);
    assert_eq!(
        f.command(Sender::Console, "cassieclear"),
        "Cleared Cassie word queue!"
    );
    trace.assert_pending(&f, 0);
    trace.stage(&mut f, &[], stopped);
    assert_eq!(cassie_payloads(&mut f, PLAYER), [(String::new(), 2)]);
    f.tick(0.0);
    assert_eq!(f.session.cassie_pending(), 0);
    assert!(cassie_payloads(&mut f, PLAYER).is_empty());
    trace.stage(&mut f, &[], stopped);

    // --- G: a fresh queue acceptance after the clear uses the new generation.
    let start = f.now;
    assert_eq!(
        f.command(Sender::Console, "cassie_sl scpsubjects"),
        "Silent announcement sent!"
    );
    trace.assert_pending(&f, 1);
    trace.stage(&mut f, &[fact(SUBJECTS, false, 1, 0.0)], stopped);
    f.tick(0.0);
    assert_eq!(f.session.cassie_pending(), 0);
    assert_eq!(cassie_payloads(&mut f, PLAYER), [(SUBJECTS.to_owned(), 1)]);
    trace.stage(&mut f, &[], stopped);
    advance_to(&mut f, start + subjects_duration + 1.0 + 0.05);
    assert!(cassie_payloads(&mut f, PLAYER).is_empty());
    trace.stage(&mut f, &[], stopped);

    // --- H: denied player command, missing arguments and an unsupported advanced mode
    // never reach the queue and never emit a fact or charge a callback.
    let denied =
        f.command_with_permissions(Sender::Player(PLAYER), "cassie attentionallpersonnel", 0);
    assert!(denied.contains("You don't have permissions"), "{denied}");
    assert!(denied.contains("Announcer"), "{denied}");
    trace.assert_pending(&f, 0);
    trace.stage(&mut f, &[], stopped);
    let usage = f.command(Sender::Console, "cassie");
    assert!(usage.contains("provide at least 1 argument"), "{usage}");
    trace.assert_pending(&f, 0);
    trace.stage(&mut f, &[], stopped);
    let bad_mode = f.command(
        Sender::Console,
        "cassieadvanced FromTranslation true attentionallpersonnel",
    );
    assert!(
        bad_mode.starts_with("First argument should specify"),
        "{bad_mode}"
    );
    trace.assert_pending(&f, 0);
    trace.stage(&mut f, &[], stopped);

    // --- I: retire and prove native-only after stop. The console still accepts the
    // real stock command and native observers still see the queue fact; the retired
    // managed generation records nothing and is not charged.
    if !stopped {
        trace.retire(&mut f);
    }
    let start = f.now;
    assert_eq!(
        f.command(Sender::Console, "cassie_sl attentionallpersonnel"),
        "Silent announcement sent!"
    );
    trace.assert_pending(&f, 1);
    trace.stage(&mut f, &[fact(SILENT, false, 1, 0.0)], true);
    f.tick(0.0);
    assert_eq!(f.session.cassie_pending(), 0);
    assert_eq!(cassie_payloads(&mut f, PLAYER), [(SILENT.to_owned(), 1)]);
    trace.stage(&mut f, &[], true);
    advance_to(&mut f, start + silent_duration + 1.0 + 0.05);
    assert!(cassie_payloads(&mut f, PLAYER).is_empty());
    trace.stage(&mut f, &[], true);
    assert!(f.server.plugin_events().unsubscribe(watch));
    let typed = trace.expected.iter().filter(|row| row.starts_with("typed;")).count();
    assert_eq!(trace.native_total, 8);
    assert_eq!(typed, if case.deliver { 7 } else { 0 });
    println!("CASSIE_QUEUE_632_PASS case={} native={} managed={typed}", case.name, trace.native_total);
}

#[test]
#[ignore = "requires genuine prior 616 managed provider, pinned SDK2 witness and offline guard"]
fn installed_old_616_cassie_radio_gate() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let arm = std::env::var(CASE).expect("explicit old-provider arm");
    assert!(matches!(arm.as_str(), "old-on" | "old-off"));
    assert_eq!(
        std::env::var_os(cassie_radio_installed_case::GATE).as_deref(),
        (arm == "old-on").then_some(std::ffi::OsStr::new("1")),
    );
    assert_eq!(std::env::var("SLFORGE_PRIVATE_STOCK_ITEM_POST").as_deref(), Ok("1"));
    let root = cassie_radio_installed_case::assert_manifest(WITNESS, ASSEMBLY, ACTIVE)
        .canonicalize().unwrap();
    let path = |name| PathBuf::from(std::env::var_os(name).expect(name));
    let log = path(LOG);
    assert!(log.is_absolute() && log.parent().unwrap().is_dir() && !log.exists());
    let scope = ManagedScope {
        plugins: root.join("plugins"),
        dependencies: vec![],
        configs: root.join("configs"),
        data: root.join("data"),
        embedded_root: None,
    };
    let settings = SlForgeSettings {
        enabled: true,
        mode: Default::default(),
        managed_backend: ManagedBackend::Greenfield,
        host: path("SLFORGE_GAMEPLAY_HOST").canonicalize().unwrap(),
        nethost: path("SLFORGE_NETHOST").canonicalize().unwrap(),
        plugins: scope.plugins.clone(),
    };
    let mut server = MirrorServer::new(Default::default());
    let runtime = Runtime::start(&settings, vec![scope], &mut server);
    if arm == "old-on" {
        assert!(runtime.is_none(), "prior provider must not silently start requested 632");
    } else {
        let mut runtime = runtime.expect("prior provider still starts with 632 off");
        assert!(runtime.greenfield.is_some() && runtime.host.is_none());
        runtime.shutdown_with_bus(server.plugin_events());
        assert!(runtime.shutdown && runtime.greenfield.is_none());
    }
    assert_eq!(std::fs::read_to_string(log).unwrap(), "enable\ndisable\n");
    println!("CASSIE_RADIO_OLD_616_PASS case={arm}");
}
