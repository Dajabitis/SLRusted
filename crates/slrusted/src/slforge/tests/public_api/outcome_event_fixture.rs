//! The scoped Rust SDK and real CoreCLR share one in-memory game EventBus, never sockets.
use super::*;
use sl_game::slforge_sdk::{Game, Plugin, Plugins, Registration, Result as PluginResult};
use sl_plugin_api::{AudioLogPlaybackStarted, ResurrectionPlayer, Scp049ResurrectionCompleted};

type NativeOutcomes = Arc<Mutex<Vec<Scp049ResurrectionCompleted>>>;

struct NativeOutcomeProbe(NativeOutcomes);

impl Plugin for NativeOutcomeProbe {
    const ID: &'static str = "scp049-native-outcome-probe";

    fn register(&self, cx: &mut Registration<'_>) -> PluginResult {
        let captured = self.0.clone();
        cx.on_scp049_resurrection_completed(move |_game, value| {
            captured.lock().unwrap().push(value);
            Ok(())
        })
    }
}

fn game(f: &mut Harness) -> Game<'_> {
    Game::new(
        &mut f.session,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
    )
}

fn identity(f: &Harness, conn: ConnectionId) -> ResurrectionPlayer {
    let player = f.players.get(conn).expect("current fixture player");
    let incarnation = f.session.plugin_player_incarnation(conn);
    assert_ne!(incarnation, 0);
    ResurrectionPlayer {
        connection_id: conn,
        net_id: player.net_id,
        player_id: player.player_id,
        incarnation,
    }
}

fn identity_row(p: ResurrectionPlayer) -> String {
    format!(
        "{}\t{}\t{}\t{}",
        p.connection_id, p.net_id, p.player_id, p.incarnation
    )
}

fn local_audio_log(f: &mut Harness) -> u32 {
    // Stock PB1 fixture identity only; no media is opened, no audio source registered.
    const PB1_AUDIO_LOG_ASSET: u32 = 3_172_166_739;
    let data = PathBuf::from(std::env::var_os("SLRUSTED_TEST_DATA").expect("pinned PB1 fixtures"));
    let templates = sl_proto::Templates::load(&f.schema, &data.join("world/identities.json"))
        .expect("pinned PB1 identities");
    let template = &templates.prefabs[&PB1_AUDIO_LOG_ASSET];
    assert!(
        template
            .behaviour_index("MapGeneration.Spawnables.AudioLog")
            .is_some()
    );
    f.world.spawn(
        &mut f.server,
        sl_game::objects::instantiate(template),
        None,
        f.now,
    )
}

fn emit(
    f: &mut Harness,
    mut resurrection: Scp049ResurrectionCompleted,
    mut audio: AudioLogPlaybackStarted,
) {
    // These are typed EventBus messages to exercise both bridges. The gameplay producer
    // tests separately cover actual resurrection/activation and no AudioLog replay event.
    let bus = f.server.plugin_events();
    bus.dispatch(&mut resurrection);
    bus.dispatch(&mut audio);
}

#[test]
#[ignore = "run slforge/tests/run-scene.ps1 -Scp049OutcomeProbe with the local .NET 8 nethost"]
fn scp049_outcome_event_reaches_coreclr_and_retires() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let (mut f, _) = Harness::with_map();
    assert!(f.runtime.host.as_ref().is_some_and(|host| host.is_active()));
    const REPORT: &str = "scp049-outcome-probe/resurrection.tsv";
    const AUDIO_REPORT: &str = "scp049-outcome-probe/audio-log.tsv";
    let log = f.root.join("data").join(REPORT);
    let audio_log = f.root.join("data").join(AUDIO_REPORT);
    assert!(
        !log.exists() && !audio_log.exists(),
        "use an empty local evidence directory"
    );

    // SCP-049 uses the public Rust plugin queue. AudioLog has a scoped typed
    // Rust EventBus listener and an optional managed export, not a Game facade here.
    let mut native = Plugins::default();
    let native_trace = NativeOutcomes::default();
    native
        .load(&mut game(&mut f), NativeOutcomeProbe(native_trace.clone()))
        .unwrap();
    let native_audio = Arc::new(Mutex::new(Vec::new()));
    let audio_lease = Arc::new(());
    let bus = f.server.plugin_events();
    let audio_group = bus.new_group().unwrap();
    let observed = native_audio.clone();
    bus.subscribe_scoped::<AudioLogPlaybackStarted>(
        Some(audio_group),
        0,
        Arc::downgrade(&audio_lease),
        move |value| {
            observed.lock().unwrap().push(*value);
        },
    )
    .unwrap();

    let audio = AudioLogPlaybackStarted {
        audio_log_net_id: local_audio_log(&mut f),
    };
    for (conn, role) in [(1, role::SCP_049), (2, role::SCP_049_2)] {
        f.connect_at(conn);
        f.session.set_role(
            conn,
            role,
            &f.players,
            &mut f.world,
            &mut f.server,
            f.now,
            &mut rand::thread_rng(),
        );
        assert_eq!(f.session.role(conn).unwrap().role, role);
    }
    f.drain();
    assert!(!native.has_pending() && native_audio.lock().unwrap().is_empty());
    assert!(
        !log.exists() && !audio_log.exists(),
        "ordinary role assignment is not an outcome"
    );

    let resurrection = Scp049ResurrectionCompleted {
        doctor: identity(&f, 1),
        revived: identity(&f, 2),
    };
    let row = format!(
        "scp049\t{}\t{}\n",
        identity_row(resurrection.doctor),
        identity_row(resurrection.revived)
    );
    let audio_row = format!("audio-log\t{}\n", audio.audio_log_net_id);

    emit(&mut f, resurrection, audio);
    assert_eq!(native_audio.lock().unwrap().as_slice(), &[audio; 1]);
    assert!(native.has_pending() && f.runtime.has_pending_work());
    assert!(native_trace.lock().unwrap().is_empty());
    assert!(
        !log.exists() && !audio_log.exists(),
        "no deferred work ran inside dispatch"
    );
    assert_eq!(native.drain(&mut game(&mut f)), Ok(1));
    f.drain();
    assert_eq!(f.read(REPORT), row);
    assert_eq!(f.read(AUDIO_REPORT), audio_row);

    // Replacing a managed generation discards its pending callback, not either Rust subscription.
    emit(&mut f, resurrection, audio);
    assert_eq!(native_audio.lock().unwrap().as_slice(), &[audio; 2]);
    assert!(native.has_pending() && f.runtime.has_pending_work());
    f.host("slforge reload scp049-outcome-probe");
    assert_eq!(native.drain(&mut game(&mut f)), Ok(1));
    f.drain();
    assert_eq!(
        f.read(REPORT),
        row,
        "retired generation ran a queued report"
    );
    assert_eq!(f.read(AUDIO_REPORT), audio_row);

    emit(&mut f, resurrection, audio);
    assert_eq!(native_audio.lock().unwrap().as_slice(), &[audio; 3]);
    assert!(
        native.has_pending() && f.runtime.has_pending_work(),
        "new generation is subscribed"
    );
    assert_eq!(native.drain(&mut game(&mut f)), Ok(1));
    f.drain();
    assert_eq!(f.read(REPORT), row.repeat(2));
    assert_eq!(f.read(AUDIO_REPORT), audio_row.repeat(2));

    f.host("slforge unload scp049-outcome-probe");
    emit(&mut f, resurrection, audio);
    assert_eq!(native_audio.lock().unwrap().as_slice(), &[audio; 4]);
    assert!(
        native.has_pending(),
        "managed unload removed the Rust subscriber"
    );
    assert!(
        !f.runtime.has_pending_work(),
        "retired managed subscriber received an outcome"
    );
    assert_eq!(native.drain(&mut game(&mut f)), Ok(1));
    f.drain();
    assert_eq!(f.read(REPORT), row.repeat(2));
    assert_eq!(f.read(AUDIO_REPORT), audio_row.repeat(2));
    assert_eq!(native_trace.lock().unwrap().as_slice(), &[resurrection; 4]);

    native.shutdown(&mut game(&mut f));
    drop(audio_lease);
    f.server.plugin_events().unsubscribe_group(audio_group);
    f.runtime.shutdown_with_bus(f.server.plugin_events());
    assert!(f.runtime.shutdown);
    println!("SLFORGE_SCP049_REAL_OUTCOME_VERIFIED=1");
    println!("SLFORGE_MIXED_OUTCOME_CONTRACT_VERIFIED=1");
}
