//! Public managed Ready-view read through the real no-socket owner context.
use super::*;

const TARGET: ConnectionId = 1;
const VIEWER: ConnectionId = 2;
const START: [f32; 3] = [3.0, 4.0, 5.0];
const MOVED: [f32; 3] = [8.0, 9.0, 10.0];
const OWN: [f32; 3] = [23.0, 24.0, 25.0];
const FRESH: [f32; 3] = [30.0, 31.0, 32.0];
const LOG: &str = "player-view-probe/viewpoints.tsv";

fn set_test_role(f: &mut Harness, conn: ConnectionId, id: i8) {
    assert!(f.session.set_role_with_flags(
        conn,
        id,
        0,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
        &mut rand::thread_rng(),
    ));
}

fn move_player(f: &mut Harness, conn: ConnectionId, point: [f32; 3]) {
    assert!(f.session.teleport(conn, point, &mut f.server, f.now));
    assert_eq!(f.session.role(conn).unwrap().position, point);
}

fn select(f: &mut Harness, target: u32) {
    assert!(f.session.on_spectated_net_id(
        VIEWER,
        &target.to_le_bytes(),
        &f.players,
        &mut f.server,
        f.now,
    ));
    f.tick(0.0); // Dispatch all queued target-selection events now.
}

fn disconnect(f: &mut Harness, conn: ConnectionId) {
    let h = f.players.get(conn).expect("live in-memory peer");
    f.session.on_disconnected(conn, Some(h.net_id));
    f.players
        .on_disconnected(&mut f.world, &mut f.server, conn, f.now);
    f.server.on_disconnected(conn);
    f.runtime.note_player_removed(conn);
    f.tick(0.0);
}

fn read(f: &mut Harness, phase: &str, conn: ConnectionId, expected: Option<[f32; 3]>) {
    let before = f.root.join("data").join(LOG);
    let count = if before.is_file() {
        f.read(LOG).lines().count()
    } else {
        0
    };
    assert_eq!(
        f.command(
            Sender::Console,
            &format!("player-view-probe {phase} {conn}")
        ),
        "View fixture queued.",
    );
    assert!(f.runtime.has_pending_work(), "view read was not deferred");
    f.drain();
    let text = f.read(LOG);
    assert_eq!(
        text.lines().count(),
        count + 1,
        "{phase} did not add one read"
    );
    let last = text.lines().last().unwrap();
    if let Some(position) = expected {
        let actual: Vec<f32> = last
            .split('\t')
            .map(|value| value.parse().unwrap())
            .collect();
        assert_eq!(actual, position, "{phase} for {conn}");
    } else {
        assert_eq!(last, "unavailable", "{phase} for {conn}");
    }
}

#[test]
#[ignore = "run slforge/tests/run-scene.ps1 -PlayerViewProbe with the .NET 10 nethost"]
fn ready_preselected_view_position_round_trip() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let (mut f, non_player) = Harness::with_map_options(false);
    exercise_preselected_view(
        &mut f,
        non_player,
        |f| {
            let plugin = f.root.join("plugins/player-view-probe");
            let active = plugin.join("plugin.json");
            assert!(!active.exists());
            assert!(!f.root.join("data").join(LOG).exists());
            std::fs::copy(plugin.join("plugin.pending.json"), active).unwrap();
            f.host("slforge load player-view-probe");
        },
        read,
    );
    f.runtime.shutdown();
    assert!(f.runtime.shutdown);
    println!("SLFORGE_READY_PLAYER_VIEW_VERIFIED=1");
}

pub(super) fn exercise_preselected_view(
    f: &mut Harness,
    non_player: u32,
    activate: impl FnOnce(&mut Harness),
    mut read: impl FnMut(&mut Harness, &str, ConnectionId, Option<[f32; 3]>),
) {
    let target = f.connect_at(TARGET);
    let viewer = f.connect_at(VIEWER);
    set_test_role(f, TARGET, role::CLASS_D);
    set_test_role(f, VIEWER, role::CLASS_D);
    move_player(f, TARGET, START);
    move_player(f, VIEWER, OWN);
    set_test_role(f, VIEWER, role::SPECTATOR);
    assert_eq!(f.session.role(VIEWER).unwrap().position, OWN);

    let changes = Arc::new(AtomicUsize::new(0));
    let seen = changes.clone();
    f.server
        .plugin_events()
        .subscribe(move |e: &mut sl_plugin_api::SpectatingTargetChanged| {
            if e.connection_id == VIEWER {
                seen.fetch_add(1, Ordering::Relaxed);
            }
        })
        .unwrap();
    select(f, target.net_id);
    assert_eq!(changes.load(Ordering::Relaxed), 1);

    // The target was selected and its event delivered before activating this probe.
    // The probe never subscribes to target events or caches a target.
    activate(f);
    read(f, "current", TARGET, Some(START));
    read(f, "capture", VIEWER, Some(START));

    move_player(f, TARGET, MOVED);
    f.tick(0.0);
    assert_eq!(changes.load(Ordering::Relaxed), 1);
    read(f, "retained", VIEWER, Some(MOVED));

    // The target loses its spectatable role. No new selection event is sent.
    set_test_role(f, TARGET, role::SPECTATOR);
    f.tick(0.0);
    assert_eq!(changes.load(Ordering::Relaxed), 1);
    read(f, "retained", VIEWER, Some(OWN));

    // The native selection handler can record a live non-player object net id.
    // This player-only API must never return that object's position.
    let object = f
        .world
        .get_mut(non_player)
        .expect("existing fixture pickup");
    object.position = [900.0, 901.0, 902.0];
    select(f, non_player);
    assert_eq!(changes.load(Ordering::Relaxed), 2);
    read(f, "retained", VIEWER, Some(OWN));

    set_test_role(f, VIEWER, role::OVERWATCH);
    set_test_role(f, TARGET, role::CLASS_D);
    move_player(f, TARGET, MOVED);
    select(f, target.net_id);
    assert_eq!(changes.load(Ordering::Relaxed), 3);
    read(f, "retained", VIEWER, Some(MOVED));
    disconnect(f, TARGET);
    assert_eq!(changes.load(Ordering::Relaxed), 3);
    read(f, "retained", VIEWER, Some(OWN));

    f.server.set_not_ready(VIEWER, f.now);
    read(f, "retained", VIEWER, None);
    f.server.set_ready(VIEWER);
    read(f, "retained", VIEWER, Some(OWN));

    disconnect(f, VIEWER);
    let new_viewer = f.connect_at(VIEWER);
    assert_ne!(new_viewer.player_incarnation, viewer.player_incarnation);
    assert_ne!(new_viewer.net_id, viewer.net_id);
    set_test_role(f, VIEWER, role::CLASS_D);
    move_player(f, VIEWER, FRESH);
    read(f, "retained", VIEWER, None);
    read(f, "current", VIEWER, Some(FRESH));
}

#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod player_teleported_named_fixture;
