//! Real managed per-viewer public SDK proof, through the in-memory send path.
use super::*;

const A: ConnectionId = 1;
const B: ConnectionId = 2;
const C: ConnectionId = 3;
const QUEUED: &str = "Cosmetic fixture work queued.";

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Kind {
    Spawn,
    Update,
    Destroy,
    Hide,
    OwnerChange,
    Rpc,
}

type Envelope = (ConnectionId, Kind, u32);

fn expect_envelopes(f: &mut Harness, tracked: &[u32], expected: &[Envelope]) {
    f.now += 0.125;
    let now = f.now;
    let world = &mut f.world;
    assert!(f.server.broadcast_packed(now, |conn, emit| {
        world.entity_states_packed(conn, now, emit)
    }));
    let mut actual = Vec::new();
    while let Some(transmit) = f.server.poll_transmit() {
        for bytes in unbatch(&transmit.data).unwrap().1 {
            let Some(message) = Message::decode(bytes).unwrap() else {
                continue;
            };
            let (kind, id) = match &message {
                Message::Spawn(spawn) => (Kind::Spawn, spawn.net_id),
                Message::EntityState { net_id, .. } => (Kind::Update, *net_id),
                Message::ObjectDestroy { net_id } => (Kind::Destroy, *net_id),
                Message::ObjectHide { net_id } => (Kind::Hide, *net_id),
                Message::ChangeOwner { net_id, .. } => (Kind::OwnerChange, *net_id),
                Message::Rpc(call) => (Kind::Rpc, call.net_id),
                _ => continue,
            };
            if !tracked.contains(&id) {
                continue;
            }
            if let Message::Spawn(spawn) = &message {
                assert!(!spawn.is_local_player && !spawn.is_owner);
                assert_eq!(spawn.scene_id, 0);
                assert_ne!(spawn.asset_id, 0);
                assert_eq!(spawn.position, f.world.get(id).unwrap().position);
            }
            if let Message::EntityState { payload, .. } = message {
                assert!(!payload.is_empty(), "empty state for marker {id}");
            }
            actual.push((transmit.conn, kind, id));
        }
    }
    actual.sort_unstable();
    let mut expected = expected.to_vec();
    expected.sort_unstable();
    assert_eq!(actual, expected, "private marker envelopes at {now}");
}

fn queue(f: &mut Harness, command: &str) {
    assert_eq!(f.command(Sender::Console, command), QUEUED);
    assert!(
        f.runtime.has_pending_work(),
        "{command} did not queue owner work"
    );
}

fn run(f: &mut Harness, command: &str) {
    queue(f, command);
    f.drain();
}

fn marker(f: &Harness, conn: ConnectionId, lane: i32, except: &[u32], z: f32) -> u32 {
    let ids = f
        .world
        .objects()
        .filter_map(|(id, _)| {
            (f.world.private_visual_recipient(id) == Some(conn) && !except.contains(&id))
                .then_some(id)
        })
        .collect::<Vec<_>>();
    assert_eq!(ids.len(), 1, "expected exactly one marker for {conn}");
    let id = ids[0];
    let object = f.world.get(id).unwrap();
    assert_eq!(object.position, [10.0 * lane as f32, 2.0, z]);
    assert_eq!(object.observers().collect::<Vec<_>>(), vec![conn]);
    assert!(
        !f.session.admin_toy_handles(id),
        "private marker registered as a toy"
    );
    id
}

fn disconnect(f: &mut Harness, conn: ConnectionId) {
    let net_id = f.players.get(conn).expect("live in-memory peer").net_id;
    f.session.on_disconnected(conn, Some(net_id));
    f.players
        .on_disconnected(&mut f.world, &mut f.server, conn, f.now);
    f.server.on_disconnected(conn);
    f.runtime.note_player_removed(conn);
}

fn control_collider(f: &Harness) -> Option<u32> {
    f.session
        .physics()
        .unwrap()
        .raycast([50.0, 2.0, 0.0], [0.0, 0.0, 1.0], 9.0, 1)
        .map(|hit| hit.owner)
}

#[test]
#[ignore = "run slforge/tests/run-scene.ps1 -CosmeticProbe with the .NET 10 nethost"]
fn cosmetic_delivery_round_trip() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let (mut f, _) = Harness::with_map_options(true);
    f.connect_at(A);
    let b1 = f.connect_at(B);
    expect_envelopes(&mut f, &[], &[]);

    run(&mut f, "cosmetic-probe start");
    let a = marker(&f, A, 1, &[], 5.0);
    let b = marker(&f, B, 2, &[], 5.0);
    let mut tracked = vec![a, b];
    expect_envelopes(
        &mut f,
        &tracked,
        &[(A, Kind::Spawn, a), (B, Kind::Spawn, b)],
    );
    run(&mut f, "cosmetic-probe move");
    assert_eq!(marker(&f, A, 1, &[], 7.0), a);
    assert_eq!(marker(&f, B, 2, &[], 7.0), b);
    expect_envelopes(
        &mut f,
        &tracked,
        &[(A, Kind::Update, a), (B, Kind::Update, b)],
    );

    f.connect_at(C);
    expect_envelopes(&mut f, &tracked, &[]); // A later unrelated peer sees no private marker.
    run(&mut f, "cosmetic-control start");
    let q = marker(&f, C, 4, &[], 5.0);
    let collider = control_collider(&f).expect("independent plugin's real collider");
    assert!(f.session.admin_toy_handles(collider));
    tracked.push(q);
    expect_envelopes(&mut f, &tracked, &[(C, Kind::Spawn, q)]);

    queue(&mut f, "cosmetic-probe stale-b");
    disconnect(&mut f, B);
    assert!(
        f.world.get(b).is_none(),
        "disconnected peer kept its marker"
    );
    // The real PlayerIds FIFO reuses its first released ID at a queue length of 16.
    // B released the first one; age it with 15 short-lived in-memory connections.
    // Do not drain the queued B1 callback until the replacement really connects.
    for transient in 4..=18 {
        f.connect_at(transient);
        disconnect(&mut f, transient);
    }
    let b2 = f.connect_at(B);
    assert_eq!(b2.connection_id, b1.connection_id);
    assert_eq!(
        b2.player_id, b1.player_id,
        "fixture did not recycle the player ID"
    );
    assert_ne!(b2.net_id, b1.net_id);
    assert_ne!(b2.player_incarnation, b1.player_incarnation);
    expect_envelopes(&mut f, &tracked, &[]); // Reconnect alone cannot restore the retired object.
    assert!(f.runtime.has_pending_work());
    f.drain();
    expect_envelopes(&mut f, &tracked, &[]); // Executed stale update emits nothing.

    run(&mut f, "cosmetic-probe swap");
    let c = marker(&f, C, 3, &[q], 5.0);
    assert!(!tracked.contains(&c));
    tracked.push(c);
    assert!(f.world.get(a).is_none());
    expect_envelopes(
        &mut f,
        &tracked,
        &[(A, Kind::Destroy, a), (C, Kind::Spawn, c)],
    );
    run(&mut f, "cosmetic-probe move-c");
    assert_eq!(marker(&f, C, 3, &[q], 7.0), c);
    expect_envelopes(&mut f, &tracked, &[(C, Kind::Update, c)]);

    // The negative assertion is meaningful: this replacement can explicitly subscribe and
    // receive its own distinct marker while the fixture's owner budget stays at two.
    run(&mut f, "cosmetic-probe subscribe-b");
    let b_new = marker(&f, B, 2, &[], 5.0);
    assert!(!tracked.contains(&b_new));
    tracked.push(b_new);
    expect_envelopes(&mut f, &tracked, &[(B, Kind::Spawn, b_new)]);
    run(&mut f, "cosmetic-probe move-b");
    assert_eq!(marker(&f, B, 2, &[], 7.0), b_new);
    expect_envelopes(&mut f, &tracked, &[(B, Kind::Update, b_new)]);

    queue(&mut f, "cosmetic-probe queue-c");
    f.host("slforge unload cosmetic-probe");
    f.drain();
    expect_envelopes(
        &mut f,
        &tracked,
        &[(B, Kind::Destroy, b_new), (C, Kind::Destroy, c)],
    );
    assert!(
        [a, b, b_new, c]
            .into_iter()
            .all(|id| f.world.get(id).is_none())
    );
    assert_eq!(
        f.read("cosmetic-probe/cosmetic.log"),
        "started\nmoved\nstale-b-rejected\nswapped\nmoved-c\nsubscribed-b\nmoved-b\nretired\n"
    );
    assert_eq!(control_collider(&f), Some(collider));
    run(&mut f, "cosmetic-control check");
    assert_eq!(marker(&f, C, 4, &[], 7.0), q);
    expect_envelopes(&mut f, &tracked, &[(C, Kind::Update, q)]);
    assert_eq!(
        f.read("cosmetic-control/cosmetic.log"),
        "control-started\ncontrol-intact\n"
    );

    f.host("slforge unload cosmetic-control");
    expect_envelopes(&mut f, &tracked, &[(C, Kind::Destroy, q)]);
    assert!(control_collider(&f).is_none());
    f.runtime.shutdown();
    assert!(f.runtime.shutdown);
    println!("SLFORGE_COSMETIC_OWNER_ENVELOPES=1");
}
