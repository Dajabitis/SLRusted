//! Pooled marker lease acceptance through the real CoreCLR host and Mirror send path.
use super::*;

const A: ConnectionId = 1;
const B: ConnectionId = 2;
const C: ConnectionId = 3;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Kind {
    Spawn,
    Update,
    Destroy,
    Hide,
    OwnerChange,
    Rpc,
}

fn expect(f: &mut Harness, ids: &[u32], expected: &[(ConnectionId, Kind, u32)]) {
    f.now += 0.125;
    let (now, world) = (f.now, &mut f.world);
    assert!(f.server.broadcast_packed(now, |conn, emit| {
        world.entity_states_packed(conn, now, emit)
    }));
    let mut actual = Vec::new();
    while let Some(transmit) = f.server.poll_transmit() {
        for bytes in unbatch(&transmit.data).unwrap().1 {
            let Some(message) = Message::decode(bytes).unwrap() else {
                continue;
            };
            let (kind, id) = match message {
                Message::Spawn(spawn) => {
                    if ids.contains(&spawn.net_id) {
                        assert!(!spawn.is_local_player && !spawn.is_owner);
                        assert_eq!(spawn.scene_id, 0);
                        assert_ne!(spawn.asset_id, 0);
                    }
                    (Kind::Spawn, spawn.net_id)
                }
                Message::EntityState { net_id, .. } => (Kind::Update, net_id),
                Message::ObjectDestroy { net_id } => (Kind::Destroy, net_id),
                Message::ObjectHide { net_id } => (Kind::Hide, net_id),
                Message::ChangeOwner { net_id, .. } => (Kind::OwnerChange, net_id),
                Message::Rpc(call) => (Kind::Rpc, call.net_id),
                _ => continue,
            };
            if ids.contains(&id) {
                actual.push((transmit.conn, kind, id));
            }
        }
    }
    actual.sort_unstable();
    let mut expected = expected.to_vec();
    expected.sort_unstable();
    assert_eq!(actual, expected);
}

fn mark(f: &Harness, conn: ConnectionId, x: f32, z: f32) -> u32 {
    let markers = f
        .world
        .objects()
        .filter_map(|(id, obj)| {
            (f.world.private_visual_recipient(id) == Some(conn)).then_some((id, obj))
        })
        .collect::<Vec<_>>();
    assert_eq!(markers.len(), 1);
    let (id, obj) = markers[0];
    assert_eq!(obj.position, [x, 2.0, z]);
    assert_eq!(obj.observers().collect::<Vec<_>>(), vec![conn]);
    assert!(!f.session.admin_toy_handles(id), "unexpected admin toy");
    assert!(
        f.session
            .physics()
            .unwrap()
            .raycast([x, 2.0, 0.0], [0.0, 0.0, 1.0], 9.0, 1)
            .is_none(),
        "visual marker became a collider"
    );
    id
}

fn run(f: &mut Harness, sender: ConnectionId, command: &str) {
    assert_eq!(
        f.command(Sender::Player(sender), command),
        "Marker probe queued."
    );
    assert!(f.runtime.has_pending_work());
    f.drain();
}

#[test]
#[ignore = "run slforge/tests/run-pooled-marker.ps1 with the .NET 10 nethost"]
fn pooled_marker_owner_round_trip() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let (mut f, _) = Harness::with_map_options(true);
    for conn in [A, B, C] {
        f.connect_at(conn);
        f.session.set_role(
            conn,
            role::SCIENTIST,
            &f.players,
            &mut f.world,
            &mut f.server,
            f.now,
            &mut rand::thread_rng(),
        );
        assert!(f.session.role(conn).unwrap().is_alive());
    }
    expect(&mut f, &[], &[]);

    run(&mut f, A, "marker-probe rent");
    let n1 = mark(&f, A, 90.0, 5.0);
    let mut ids = vec![n1];
    expect(&mut f, &ids, &[(A, Kind::Spawn, n1)]);
    assert_eq!(
        f.command(Sender::Console, "marker-probe arm-old"),
        "Expiry armed."
    );
    run(&mut f, A, "marker-probe return");
    expect(&mut f, &ids, &[(A, Kind::Destroy, n1)]);
    assert!(f.world.get(n1).is_none());
    run(&mut f, B, "marker-probe rent-and-replay");
    let n2 = mark(&f, B, 100.0, 5.0);
    assert!(!ids.contains(&n2));
    ids.push(n2);
    expect(&mut f, &ids, &[(B, Kind::Spawn, n2)]);
    assert_eq!(
        f.read("pooled-marker-probe/leases.txt"),
        "rented:1\nreturned:1\nrented:2\nold-expiry-invoked\n"
    );
    run(&mut f, B, "marker-probe return");
    expect(&mut f, &ids, &[(B, Kind::Destroy, n2)]);

    run(&mut f, A, "marker-probe rent");
    let n3 = mark(&f, A, 90.0, 5.0);
    assert!(!ids.contains(&n3));
    ids.push(n3);
    expect(&mut f, &ids, &[(A, Kind::Spawn, n3)]);
    assert_eq!(
        f.command(Sender::Console, "marker-probe arm-now"),
        "Expiry armed."
    );
    assert!(f.runtime.has_pending_work());
    f.drain();
    expect(&mut f, &ids, &[(A, Kind::Destroy, n3)]);
    f.drain();
    expect(&mut f, &ids, &[]);
    assert!(
        f.world
            .objects()
            .all(|(id, _)| f.world.private_visual_recipient(id).is_none()),
        "expiry must not create another marker"
    );
    assert_eq!(
        f.read("pooled-marker-probe/leases.txt"),
        "rented:1\nreturned:1\nrented:2\nold-expiry-invoked\nreturned:2\nrented:3\nexpired:3\n"
    );

    run(&mut f, C, "marker-control rent");
    let control = mark(&f, C, 115.0, 5.0);
    ids.push(control);
    expect(&mut f, &ids, &[(C, Kind::Spawn, control)]);
    run(&mut f, A, "marker-probe rent");
    let n4 = mark(&f, A, 90.0, 5.0);
    assert!(!ids.contains(&n4));
    ids.push(n4);
    expect(&mut f, &ids, &[(A, Kind::Spawn, n4)]);
    assert_eq!(
        f.command(Sender::Console, "marker-probe arm-now"),
        "Expiry armed."
    );
    assert!(
        f.runtime.has_pending_work(),
        "expiry must be queued before unload"
    );
    f.host("slforge unload pooled-marker-probe");
    f.drain();
    expect(&mut f, &ids, &[(A, Kind::Destroy, n4)]);
    assert!(f.world.get(n4).is_none());
    assert_eq!(
        f.read("pooled-marker-probe/leases.txt"),
        "rented:1\nreturned:1\nrented:2\nold-expiry-invoked\nreturned:2\nrented:3\nexpired:3\nrented:4\nretired\n"
    );
    run(&mut f, C, "marker-control move");
    assert_eq!(mark(&f, C, 115.0, 7.0), control);
    expect(&mut f, &ids, &[(C, Kind::Update, control)]);

    f.host("slforge unload pooled-marker-control");
    expect(&mut f, &ids, &[(C, Kind::Destroy, control)]);
    f.runtime.shutdown();
    assert!(f.runtime.shutdown);
    println!("SLFORGE_POOLED_MARKER_LEASES=3");
}
