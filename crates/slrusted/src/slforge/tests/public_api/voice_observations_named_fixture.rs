//! Paired installed SDK 2 witness for ordinary voice-state observations; no sockets.
use super::*;
use mirror_proto::{NetworkWriter, message_id, unbatch, unpack};
use sl_game::fpc::write_player_id;
use sl_game::session::admin::{SYNC_MUTE_MESSAGE, mute_flag};
use sl_game::voice::Channel;
use sl_plugin_api::{MuteFlagsChanged, VoiceChannelChanged, VoiceStartedTransmitting};

const WITNESS: &str = "witness.local.voice-observations";
const OPERATIONS: [(&str, &str); 3] = [
    ("60;", "voice_channel_changed"),
    ("61;", "mute_flags_changed"),
    ("70;", "voice_started_transmitting"),
];

type Trace = Arc<Mutex<Vec<String>>>;

struct Evidence {
    log: PathBuf,
    native: Trace,
    managed: Vec<String>,
    subscribed: bool,
}

impl Evidence {
    fn check_managed(&self) {
        let text = std::fs::read_to_string(&self.log).expect("actual managed witness log");
        assert_eq!(text, format!("{}\n", self.managed.join("\n")));
    }

    fn phase(&mut self, f: &mut Harness, name: &str, expected: &[String]) {
        assert!(
            self.native.lock().unwrap().is_empty(),
            "native dispatch before drain: {name}"
        );
        self.check_managed();
        f.session.drain_pending_events(&mut f.server, &f.players);
        let native = std::mem::take(&mut *self.native.lock().unwrap());
        assert_eq!(native.as_slice(), expected, "native rows at {name}");
        println!("VOICE_OBSERVATIONS_PHASE {name}");
        for row in &native {
            println!("VOICE_OBSERVATIONS_NATIVE {row}");
            if self.subscribed {
                self.managed.push(format!("typed;{row}"));
            }
        }
        self.check_managed();

        let costs = f.runtime.take_cost_snapshot();
        let mut actual = costs
            .iter()
            .filter(|row| {
                OPERATIONS
                    .iter()
                    .any(|(_, operation)| row.operation.as_str() == *operation)
            })
            .map(|row| {
                assert_eq!(row.plugin_id, WITNESS);
                assert_eq!((row.rejections, row.dropped_records), (0, 0));
                (row.operation.as_str(), row.calls)
            })
            .collect::<Vec<_>>();
        let mut want = OPERATIONS
            .into_iter()
            .filter_map(|(prefix, operation)| {
                let count = expected.iter().filter(|s| s.starts_with(prefix)).count() as u64;
                (self.subscribed && count != 0).then_some((operation, count))
            })
            .collect::<Vec<_>>();
        actual.sort_unstable();
        want.sort_unstable();
        assert_eq!(actual, want, "per-route charges at {name}");
    }
}

fn send_proximity(f: &mut Harness, payload: &[u8], verified: bool) {
    assert!(
        f.session.on_voice(
            PLAYER,
            payload,
            &f.players,
            &mut f.server,
            f.now,
            |conn| verified && conn == PLAYER
        ),
        "stock voice frame was not decoded"
    );
}

fn proximity_frame(player_id: i32) -> Vec<u8> {
    let mut writer = NetworkWriter::new();
    write_player_id(&mut writer, player_id);
    writer
        .write_u8(Channel::Proximity as u8)
        .write_u16(3)
        .write_bytes(&[1, 2, 3]);
    writer.as_bytes().to_vec()
}

fn mute_sync_bytes(f: &mut Harness) -> Vec<u8> {
    let mut flags = Vec::new();
    f.server.flush(f.now);
    while let Some(packet) = f.server.poll_transmit() {
        if packet.conn != PLAYER {
            continue;
        }
        for message in unbatch(&packet.data).expect("stock Mirror frame").1 {
            let (id, body) = unpack(message).expect("stock Mirror message");
            if id == message_id(SYNC_MUTE_MESSAGE) {
                assert_eq!(body.len(), 1);
                flags.push(body[0]);
            }
        }
    }
    flags
}

#[test]
#[ignore = "requires current Named/Greenfield Host, SDK 2 witness, local nethost and pinned PB1 assets"]
fn installed_voice_observes_accepted_bursts_and_mute_changes() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let data = PathBuf::from(std::env::var_os("SLRUSTED_TEST_DATA").expect("pinned PB1 assets"));
    assert!(data.is_absolute() && data.is_dir());
    let log = PathBuf::from(
        std::env::var_os("SLFORGE_VOICE_OBSERVATIONS_LOG").expect("fresh witness log"),
    );
    assert!(log.is_absolute() && !log.exists() && log.parent().unwrap().is_dir());
    let case = std::env::var("SLFORGE_VOICE_OBSERVATIONS_CASE").expect("explicit paired case");
    assert!(
        matches!(case.as_str(), "green" | "green-idle" | "green-off"),
        "unknown installed case {case}"
    );
    assert_eq!(
        std::env::var("SLFORGE_PRIVATE_VOICE_OBSERVATIONS")
            .ok()
            .as_deref(),
        matches!(case.as_str(), "green" | "green-idle").then_some("1"),
    );

    let (mut f, _) = Harness::with_map_options(false);
    assert!(f.runtime.greenfield.is_some());
    let joined = f.connect();
    assert!(joined.net_id != 0 && joined.player_incarnation != 0);
    f.session.set_role(
        PLAYER,
        role::CLASS_D,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
        &mut rand::thread_rng(),
    );
    assert_eq!(f.session.role(PLAYER).unwrap().role, role::CLASS_D);
    let id = f.session.plugin_player_incarnation(PLAYER);
    assert_ne!(id, 0);
    let actor = format!("{PLAYER};{};{};{id}", joined.net_id, joined.player_id);
    let payload = proximity_frame(joined.player_id);

    let native: Trace = Arc::default();
    let trace = native.clone();
    let channel = f
        .server
        .plugin_events()
        .subscribe(move |v: &mut VoiceChannelChanged| {
            trace.lock().unwrap().push(format!(
                "60;{};{};{};{};{}",
                v.connection_id, v.net_id, v.player_id, v.player_incarnation, v.channel
            ));
        })
        .unwrap();
    let trace = native.clone();
    let muting = f
        .server
        .plugin_events()
        .subscribe(move |v: &mut MuteFlagsChanged| {
            trace.lock().unwrap().push(format!(
                "61;{};{};{};{};{}",
                v.connection_id, v.net_id, v.player_id, v.player_incarnation, v.flags
            ));
        })
        .unwrap();
    let trace = native.clone();
    let speaking = f
        .server
        .plugin_events()
        .subscribe(move |v: &mut VoiceStartedTransmitting| {
            trace.lock().unwrap().push(format!(
                "70;{};{};{};{}",
                v.connection_id, v.net_id, v.player_id, v.player_incarnation
            ));
        })
        .unwrap();
    let mut evidence = Evidence {
        log,
        native,
        managed: vec!["enable".into()],
        subscribed: matches!(case.as_str(), "active" | "green"),
    };
    evidence.check_managed();
    let started = [
        format!("60;{actor};{}", Channel::Proximity as i32),
        format!("70;{actor}"),
    ];
    let regular = mute_flag::LOCAL_REGULAR;
    let muted = [format!("61;{actor};{regular}")];
    let unmuted = [format!("61;{actor};0")];

    f.now += 1.0;
    f.server.set_not_ready(PLAYER, f.now);
    assert!(!f.server.is_ready(PLAYER));
    send_proximity(&mut f, &payload, true);
    evidence.phase(&mut f, "not-ready", &[]);
    f.server.set_ready(PLAYER);
    f.world.on_ready(&mut f.server, PLAYER, f.now);
    assert!(f.server.is_ready(PLAYER));
    assert!(!f.session.is_muted(PLAYER));
    send_proximity(&mut f, &payload, false);
    evidence.phase(&mut f, "fixture-verification-denied", &[]);

    f.now += 0.02;
    send_proximity(&mut f, &payload, true);
    evidence.phase(&mut f, "initial-accepted", &started);
    f.now += 0.02;
    send_proximity(&mut f, &payload, true);
    evidence.phase(&mut f, "same-burst-repeat", &[]);
    f.now += 0.2;
    send_proximity(&mut f, &payload, true);
    evidence.phase(&mut f, "same-channel-after-silence", &started);

    mute_sync_bytes(&mut f);
    f.session
        .set_mute_flags(PLAYER, regular, &mut f.server, f.now);
    assert!(f.session.is_muted(PLAYER));
    assert_eq!(f.session.mute_flags(PLAYER), regular);
    assert_eq!(mute_sync_bytes(&mut f), [regular]);
    evidence.phase(&mut f, "regular-mute-committed", &muted);
    f.session
        .set_mute_flags(PLAYER, regular | 0x80, &mut f.server, f.now);
    assert_eq!(f.session.mute_flags(PLAYER), regular);
    assert_eq!(mute_sync_bytes(&mut f), [regular]);
    evidence.phase(&mut f, "same-normalized-mute", &[]);
    f.now += 0.2;
    send_proximity(&mut f, &payload, true);
    evidence.phase(&mut f, "regular-muted-frame", &[]);

    f.session.set_mute_flags(PLAYER, 0, &mut f.server, f.now);
    assert!(!f.session.is_muted(PLAYER));
    assert_eq!(f.session.mute_flags(PLAYER), 0);
    assert_eq!(mute_sync_bytes(&mut f), [0]);
    evidence.phase(&mut f, "regular-unmute-committed", &unmuted);
    f.now += 0.2;
    send_proximity(&mut f, &payload, true);
    evidence.phase(&mut f, "accepted-after-unmute", &started);

    f.runtime.shutdown_with_bus(f.server.plugin_events());
    assert!(f.runtime.shutdown);
    evidence.subscribed = false;
    evidence.managed.push("disable".into());
    evidence.check_managed();
    f.now += 0.2;
    send_proximity(&mut f, &payload, true);
    evidence.phase(&mut f, "retired-native-burst", &started);
    f.session
        .set_mute_flags(PLAYER, regular, &mut f.server, f.now);
    assert_eq!(f.session.mute_flags(PLAYER), regular);
    evidence.phase(&mut f, "retired-native-mute", &muted);

    for key in [channel, muting, speaking] {
        assert!(f.server.plugin_events().unsubscribe(key));
    }
    println!("VOICE_OBSERVATIONS_PASS case={case} actor={actor}");
}

#[test]
#[ignore = "requires pinned pre-528 SDK 2 Host.Game and exact voice witness"]
fn old_voice_observations_offer_is_refused() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    assert_eq!(
        std::env::var("SLFORGE_PRIVATE_VOICE_OBSERVATIONS").as_deref(),
        Ok("1")
    );
    let path = |name| PathBuf::from(std::env::var_os(name).expect(name));
    let log = path("SLFORGE_VOICE_OBSERVATIONS_LOG");
    assert!(log.is_absolute() && log.parent().unwrap().is_dir() && !log.exists());
    let root = path("SLFORGE_PUBLIC_API_FIXTURE").canonicalize().unwrap();
    let scope = ManagedScope {
        plugins: root.join("plugins"),
        dependencies: vec![],
        configs: root.join("configs"),
        data: root.join("data"),
        embedded_root: None,
    };
    let settings = SlForgeSettings {
        dotnet_root: None,
        enabled: true,
        mode: Default::default(),
        plugins: scope.plugins.clone(),

        host: path("SLFORGE_GAMEPLAY_HOST").canonicalize().unwrap(),
        nethost: path("SLFORGE_NETHOST").canonicalize().unwrap(),
    };
    let mut server = MirrorServer::new(Default::default());
    assert!(Runtime::start(&settings, vec![scope], &mut server).is_none());
    assert_eq!(std::fs::read_to_string(log).unwrap(), "enable\ndisable\n");
    // Score the specific capability diagnostic and shutdown ACK as well.
    println!("VOICE_OBSERVATIONS_OLD_REFUSED_AND_RETIRED");
}

fn confirmed_local_relay(f: &mut Harness, listener: ConnectionId, speaker_id: i32) {
    use sl_game::voice::{Frame, MESSAGE};

    let payload = proximity_frame(speaker_id);
    assert!(f.session.on_voice(
        PLAYER,
        &payload,
        &f.players,
        &mut f.server,
        f.now,
        |conn| conn == PLAYER || conn == listener
    ));
    f.server.flush(f.now);
    let mut heard = Vec::new();
    while let Some(packet) = f.server.poll_transmit() {
        if packet.conn != listener {
            continue;
        }
        for message in unbatch(&packet.data).expect("stock Mirror frame").1 {
            let Ok((id, body)) = unpack(message) else {
                continue;
            };
            if id == message_id(MESSAGE) {
                let frame = Frame::read(body).expect("stock relayed voice frame");
                heard.push((frame.speaker, frame.channel, frame.opus.to_vec()));
            }
        }
    }
    assert_eq!(
        heard,
        [(speaker_id, Some(Channel::Proximity), vec![1, 2, 3])],
        "the valid local frame must be accepted and queued to the ready fixture listener before any event drain"
    );
}

fn prepare_local_voice_role(f: &mut Harness, conn: ConnectionId, role_id: i8) {
    f.session.set_role(
        conn,
        role_id,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
        &mut rand::thread_rng(),
    );
    f.world.on_ready(&mut f.server, conn, f.now);
    assert!(f.server.is_ready(conn));
    assert_eq!(f.session.role(conn).unwrap().role, role_id);
}

fn place_near_listener(f: &mut Harness, listener: ConnectionId) {
    let point = f
        .session
        .role(listener)
        .expect("registered listener")
        .position;
    if f.session.role(PLAYER).expect("registered speaker").position != point {
        assert!(f.session.teleport(PLAYER, point, &mut f.server, f.now));
    }
    let speaker = f.session.role(PLAYER).unwrap().position;
    assert!((0..3).all(|axis| (speaker[axis] - point[axis]).abs() < 1.0));
}

#[test]
#[ignore = "requires current Named/Greenfield Host, SDK 2 voice witness and pinned local PB1"]
fn installed_voice_pending_rows_do_not_follow_reused_connection() {
    const LISTENER: ConnectionId = 2;

    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let data = PathBuf::from(std::env::var_os("SLRUSTED_TEST_DATA").expect("pinned PB1 assets"));
    assert!(data.is_absolute() && data.is_dir());
    let log = PathBuf::from(
        std::env::var_os("SLFORGE_VOICE_OBSERVATIONS_LOG").expect("fresh witness log"),
    );
    assert!(log.is_absolute() && !log.exists() && log.parent().unwrap().is_dir());
    let case =
        std::env::var("SLFORGE_VOICE_OBSERVATIONS_CASE").expect("explicit active actor-reuse case");
    assert!(
        matches!(case.as_str(), "green"),
        "unknown installed case {case}"
    );
    assert_eq!(
        std::env::var("SLFORGE_PRIVATE_VOICE_OBSERVATIONS")
            .ok()
            .as_deref(),
        Some("1"),
    );
    let (mut f, _) = Harness::with_map_options(false);
    assert!(f.runtime.greenfield.is_some());
    let old = f.connect();
    f.connect_at(LISTENER);
    f.now += 1.0;
    prepare_local_voice_role(&mut f, PLAYER, role::CLASS_D);
    prepare_local_voice_role(&mut f, LISTENER, role::SCIENTIST);
    place_near_listener(&mut f, LISTENER);
    let old_incarnation = f.session.plugin_player_incarnation(PLAYER);
    assert!(old.connection_id == PLAYER && old.net_id != 0 && old_incarnation != 0);
    assert_eq!(f.session.mute_flags(PLAYER), 0);

    let native: Trace = Arc::default();
    let trace = native.clone();
    let channel = f
        .server
        .plugin_events()
        .subscribe(move |v: &mut VoiceChannelChanged| {
            trace.lock().unwrap().push(format!(
                "60;{};{};{};{};{}",
                v.connection_id, v.net_id, v.player_id, v.player_incarnation, v.channel
            ));
        })
        .unwrap();
    let trace = native.clone();
    let muting = f
        .server
        .plugin_events()
        .subscribe(move |v: &mut MuteFlagsChanged| {
            trace.lock().unwrap().push(format!(
                "61;{};{};{};{};{}",
                v.connection_id, v.net_id, v.player_id, v.player_incarnation, v.flags
            ));
        })
        .unwrap();
    let trace = native.clone();
    let speaking = f
        .server
        .plugin_events()
        .subscribe(move |v: &mut VoiceStartedTransmitting| {
            trace.lock().unwrap().push(format!(
                "70;{};{};{};{}",
                v.connection_id, v.net_id, v.player_id, v.player_incarnation
            ));
        })
        .unwrap();
    let mut evidence = Evidence {
        log,
        native,
        managed: vec!["enable".into()],
        subscribed: true,
    };
    evidence.check_managed();

    // The local outgoing Mirror frame is an independent proof of admission.
    // on_voice's boolean alone would also be true for a consumed, denied frame.
    mute_sync_bytes(&mut f);
    let accepted_old_at = f.now;
    confirmed_local_relay(&mut f, LISTENER, old.player_id);
    let regular = mute_flag::LOCAL_REGULAR;
    f.session
        .set_mute_flags(PLAYER, regular, &mut f.server, f.now);
    assert_eq!(f.session.mute_flags(PLAYER), regular);
    assert_eq!(mute_sync_bytes(&mut f), [regular]);
    assert!(
        evidence.native.lock().unwrap().is_empty(),
        "old voice facts were not pending"
    );
    evidence.check_managed();
    println!(
        "VOICE_OBSERVATIONS_OLD_ACCEPTED_AND_MUTED_PENDING conn={PLAYER} net={} incarnation={old_incarnation}",
        old.net_id
    );

    // Normal subsystem disconnect order, deliberately without a helper tick.
    f.session.on_disconnected(PLAYER, Some(old.net_id));
    f.players
        .on_disconnected(&mut f.world, &mut f.server, PLAYER, f.now);
    f.server.on_disconnected(PLAYER);
    f.runtime.note_player_removed(PLAYER);
    assert!(f.players.get(PLAYER).is_none());
    assert!(!f.server.is_ready(PLAYER));

    let replaced = f.connect();
    prepare_local_voice_role(&mut f, PLAYER, role::CLASS_D);
    place_near_listener(&mut f, LISTENER);
    let new_incarnation = f.session.plugin_player_incarnation(PLAYER);
    assert_eq!(replaced.connection_id, old.connection_id);
    assert_ne!(replaced.net_id, old.net_id);
    assert_ne!(new_incarnation, 0);
    assert_ne!(new_incarnation, old_incarnation);
    assert_eq!(
        f.session.mute_flags(PLAYER),
        0,
        "old mute migrated to the replacement"
    );
    evidence.phase(&mut f, "old-facts-drained-after-reuse", &[]);

    f.now += 0.02;
    assert!(
        f.now - accepted_old_at < 0.1,
        "new onset must test old last-accepted cleanup"
    );
    confirmed_local_relay(&mut f, LISTENER, replaced.player_id);
    f.session
        .set_mute_flags(PLAYER, regular, &mut f.server, f.now);
    assert_eq!(f.session.mute_flags(PLAYER), regular);
    assert_eq!(mute_sync_bytes(&mut f), [regular]);
    let actor = format!(
        "{PLAYER};{};{};{new_incarnation}",
        replaced.net_id, replaced.player_id
    );
    evidence.phase(
        &mut f,
        "new-facts-after-reuse",
        &[
            format!("60;{actor};{}", Channel::Proximity as i32),
            format!("70;{actor}"),
            format!("61;{actor};{regular}"),
        ],
    );

    f.runtime.shutdown_with_bus(f.server.plugin_events());
    assert!(f.runtime.shutdown);
    evidence.managed.push("disable".into());
    evidence.check_managed();
    for key in [channel, muting, speaking] {
        assert!(f.server.plugin_events().unsubscribe(key));
    }
    println!(
        "VOICE_OBSERVATIONS_REUSED_ACTOR_PASS case={case} old_net={} old_incarnation={old_incarnation} new={actor}",
        old.net_id
    );
}
