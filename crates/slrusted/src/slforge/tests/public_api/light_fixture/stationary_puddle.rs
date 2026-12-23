//! One stationary CEA-source-derived light through both current optional public APIs.
use super::*;

const NEAR: ConnectionId = 1;
const SPECTATOR: ConnectionId = 2;
const EXACT_EDGE: ConnectionId = 3;
const OUTSIDE: ConnectionId = 4;
const NOT_READY: ConnectionId = 5;
const OBJECT_WATCHER: ConnectionId = 6;
const LIT: [ConnectionId; 3] = [NEAR, SPECTATOR, EXACT_EDGE];
const STATION: [f32; 3] = [90.0, 2.0, 5.0];
const NEAR_POSITION: [f32; 3] = [100.0, 2.0, 5.0];
const FAR_POSITION: [f32; 3] = [160.125, 2.0, 5.0];
const TRACE: &str = "stationary-puddle-probe/trace.txt";

fn move_to(f: &mut Harness, conn: ConnectionId, point: [f32; 3]) {
    assert!(f.session.teleport(conn, point, &mut f.server, f.now));
    assert_eq!(f.session.role(conn).unwrap().position, point);
}

fn select(f: &mut Harness, conn: ConnectionId, target: u32) {
    let own = [180.0, 2.0, 5.0];
    move_to(f, conn, own);
    assert!(f.session.set_role_with_flags(
        conn,
        role::SPECTATOR,
        0,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
        &mut rand::thread_rng(),
    ));
    assert_eq!(f.session.role(conn).unwrap().position, own);
    assert!(f.session.on_spectated_net_id(
        conn,
        &target.to_le_bytes(),
        &f.players,
        &mut f.server,
        f.now,
    ));
}

fn act(f: &mut Harness, phase: &str, expected: &str) {
    let before = f.root.join("data").join(TRACE);
    let count = if before.is_file() {
        f.read(TRACE).lines().count()
    } else {
        0
    };
    assert_eq!(
        f.command(
            Sender::Player(NEAR),
            &format!("stationary-puddle-probe {phase}"),
        ),
        "Puddle light probe queued."
    );
    assert!(f.runtime.has_pending_work());
    f.drain();
    let trace = f.read(TRACE);
    assert_eq!(trace.lines().count(), count + 1);
    assert_eq!(trace.lines().last(), Some(expected));
}

fn copies(f: &Harness, asset: u32) -> Vec<u32> {
    let mut recipients = Vec::new();
    for (id, object) in f.world.objects() {
        if object.asset_id != asset || object.position != STATION {
            continue;
        }
        let viewer = f
            .world
            .private_visual_recipient(id)
            .expect("a station light must never be broadcast");
        assert_eq!(object.observers().collect::<Vec<_>>(), [viewer]);
        assert!(!f.session.admin_toy_handles(id));
        recipients.push((viewer, id));
    }
    recipients.sort_unstable();
    assert_eq!(
        recipients
            .iter()
            .map(|(viewer, _)| *viewer)
            .collect::<Vec<_>>(),
        LIT
    );
    recipients.into_iter().map(|(_, id)| id).collect()
}

fn collision_counts(f: &Harness) -> (usize, usize, usize, Option<usize>) {
    let physics = f.session.physics().unwrap();
    (
        f.session.physics_collider_count(),
        physics.instances().len(),
        physics.dynamic_count(),
        physics.dynamics().map(|solver| solver.collider_count()),
    )
}

fn packets(f: &mut Harness, ids: &[u32], asset: u32) -> Vec<(ConnectionId, Message)> {
    let mut messages = light_envelopes(f, ids, Some(asset));
    messages.sort_by_key(|(viewer, _)| *viewer);
    messages
}

fn assert_spawns(f: &mut Harness, ids: &[u32], asset: u32) {
    let messages = packets(f, ids, asset);
    assert_eq!(messages.len(), LIT.len(), "{messages:?}");
    for ((viewer, message), (expected_viewer, id)) in
        messages.into_iter().zip(LIT.into_iter().zip(ids))
    {
        let Message::Spawn(s) = message else {
            panic!("expected configured spawn, got {message:?}")
        };
        assert_eq!(
            (viewer, s.net_id, s.asset_id, s.position),
            (expected_viewer, *id, asset, STATION)
        );
        assert!(!s.is_owner && !s.is_local_player);
        let mut r = component(s.payload.as_deref().unwrap());
        assert_eq!(r.read_vector3().unwrap(), STATION);
        assert_eq!(r.read_quaternion().unwrap(), [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(r.read_vector3().unwrap(), [1.0; 3]);
        assert_eq!(r.read_u8().unwrap(), 60);
        assert!(!r.read_bool().unwrap(), "dynamic light");
        assert_eq!(r.read_f32().unwrap(), 3.5);
        assert_eq!(r.read_f32().unwrap(), 6.0, "illumination, not 70m delivery");
        assert_eq!(r.read_quaternion().unwrap(), [1.0, 0.45, 0.1, 1.0]);
        assert_eq!(r.read_i32().unwrap(), 0, "no shadows");
        let _strength = r.read_f32().unwrap();
        assert_eq!(r.read_i32().unwrap(), 2, "point light");
    }
}

fn assert_deltas(f: &mut Harness, ids: &[u32], asset: u32) {
    let messages = packets(f, ids, asset);
    assert_eq!(messages.len(), LIT.len(), "{messages:?}");
    for ((viewer, message), (expected_viewer, id)) in
        messages.into_iter().zip(LIT.into_iter().zip(ids))
    {
        let Message::EntityState { net_id, payload } = message else {
            panic!("expected intensity-only delta, got {message:?}")
        };
        assert_eq!((viewer, net_id), (expected_viewer, *id));
        let mut r = component(&payload);
        assert_eq!(r.read_u64().unwrap(), 0);
        let dirty = 1 << 5; // intensity only; the fixed pose and audience do not move.
        assert_eq!(r.read_u64().unwrap(), dirty);
        assert_eq!(r.read_u64().unwrap(), dirty);
        assert!((r.read_f32().unwrap() - 3.5 * (0.65 + 0.25 * 0.7)).abs() < 0.000_001);
        assert_eq!(r.remaining(), 0);
    }
}

fn assert_destroyed(f: &mut Harness, ids: &[u32], asset: u32) {
    let expected: Vec<_> = LIT
        .into_iter()
        .zip(ids.iter().map(|id| Message::ObjectDestroy { net_id: *id }))
        .collect();
    assert_eq!(packets(f, ids, asset), expected);
    assert!(ids.iter().all(|id| f.world.get(*id).is_none()));
}

#[test]
#[ignore = "run slforge/tests/run-private-point-light.ps1 -StationaryPuddle with .NET 10 nethost"]
fn source_stationary_puddle_round_trip() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let (mut f, non_player) = Harness::with_map_options(true);
    let data = PathBuf::from(std::env::var_os("SLRUSTED_TEST_DATA").unwrap());
    let templates =
        sl_proto::Templates::load(&f.schema, &data.join("world/identities.json")).unwrap();
    let asset = templates
        .prefabs
        .values()
        .find(|t| t.object == "LightSourceToy")
        .unwrap()
        .asset_id;
    for conn in [
        NEAR,
        SPECTATOR,
        EXACT_EDGE,
        OUTSIDE,
        NOT_READY,
        OBJECT_WATCHER,
    ] {
        f.connect_at(conn);
        alive(&mut f, conn);
    }
    move_to(&mut f, NEAR, NEAR_POSITION);
    move_to(&mut f, EXACT_EDGE, [160.0, 2.0, 5.0]);
    move_to(&mut f, OUTSIDE, FAR_POSITION);
    move_to(&mut f, NOT_READY, STATION);
    let accepted = Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen = accepted.clone();
    f.server
        .plugin_events()
        .subscribe(move |e: &mut sl_plugin_api::SpectatingTargetChanged| {
            seen.lock()
                .unwrap()
                .push((e.connection_id, e.new_target_net_id));
        })
        .unwrap();
    let player_target = f.players.get(NEAR).unwrap().net_id;
    select(&mut f, SPECTATOR, player_target);
    // Original CEA accepts a spawned nonplayer target's transform; the player-only
    // SDK must fall back to the observer's own far pose and not deliver to this peer.
    f.world.get_mut(non_player).unwrap().position = [92.0, 2.0, 5.0];
    select(&mut f, OBJECT_WATCHER, non_player);
    f.tick(0.0); // settle the selections before the managed port is even loaded.
    assert_eq!(
        *accepted.lock().unwrap(),
        [(SPECTATOR, player_target), (OBJECT_WATCHER, non_player)],
        "both actual selections must be accepted before startup"
    );

    let plugin_dir = f.root.join("plugins/stationary-puddle-probe");
    let manifest = plugin_dir.join("plugin.json");
    assert!(!manifest.exists());
    std::fs::copy(plugin_dir.join("plugin.pending.json"), manifest).unwrap();
    f.host("slforge load stationary-puddle-probe");

    // Five eligible viewers exceed the demo cap; neither a light nor a rent escapes.
    move_to(&mut f, OUTSIDE, [150.0, 2.0, 5.0]);
    act(&mut f, "start", "start:AudienceLimit:0:0");
    assert!(packets(&mut f, &[], asset).is_empty());
    move_to(&mut f, OUTSIDE, FAR_POSITION);
    f.server.set_not_ready(NOT_READY, f.now);

    act(&mut f, "empty", "empty:StartedEmpty:1:0");
    act(&mut f, "start", "start:AlreadyActive:1:0");
    act(&mut f, "stop", "stop:0:0");
    assert!(packets(&mut f, &[], asset).is_empty());

    let colliders = collision_counts(&f);
    act(&mut f, "start", "start:Started:1:3");
    let ids = copies(&f, asset);
    assert_spawns(&mut f, &ids, asset);
    assert_eq!(collision_counts(&f), colliders);
    act(&mut f, "start", "start:AlreadyActive:1:3");
    assert!(packets(&mut f, &ids, asset).is_empty());

    // Walking across the boundary does not implicitly resubscribe anyone.
    // The test light itself never moves.
    move_to(&mut f, NEAR, [180.0, 2.0, 5.0]);
    move_to(&mut f, OUTSIDE, [150.0, 2.0, 5.0]);
    act(&mut f, "sample", "sample:3:1:3");
    assert_eq!(copies(&f, asset), ids);
    assert_deltas(&mut f, &ids, asset);
    act(&mut f, "stop", "stop:0:0");
    assert_destroyed(&mut f, &ids, asset);
    assert_eq!(collision_counts(&f), colliders);

    // Independent scope remains active during our unload. This also proves a
    // subsequent start after returning the rent, not merely a one-use guard.
    run(&mut f, OUTSIDE, "fire-light-control start");
    let control = find_light(&f, OUTSIDE, [105.0, 2.0, 5.0]);
    spawn(
        &mut f,
        &[control],
        OUTSIDE,
        control,
        [105.0, 2.0, 5.0],
        asset,
    );
    move_to(&mut f, NEAR, NEAR_POSITION);
    move_to(&mut f, OUTSIDE, FAR_POSITION);
    act(&mut f, "start", "start:Started:1:3");
    let fresh = copies(&f, asset);
    assert!(fresh.iter().all(|id| !ids.contains(id)));
    assert_spawns(&mut f, &fresh, asset);
    f.host("slforge unload stationary-puddle-probe");
    f.drain();
    assert_destroyed(&mut f, &fresh, asset);
    assert_eq!(f.read(TRACE).lines().last(), Some("disabled:1:0:0"));
    run(&mut f, OUTSIDE, "fire-light-control move");
    update(&mut f, &[control], OUTSIDE, control, [105.0, 2.0, 7.0]);
    f.host("slforge unload fire-light-control");
    destroy(&mut f, &[control], OUTSIDE, control);
    assert_eq!(collision_counts(&f), colliders);
    f.runtime.shutdown();
    assert!(f.runtime.shutdown);
    println!("SLFORGE_STATIONARY_PUDDLE_LIGHT_VERIFIED=1");
}
