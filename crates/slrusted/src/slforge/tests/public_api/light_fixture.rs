//! Managed private light proof on a real owner context with no sockets.
use super::*;
use mirror_proto::NetworkReader;

mod stationary_puddle;

const A: ConnectionId = 1;
const B: ConnectionId = 2;
const START: [f32; 3] = [90.0, 2.0, 5.0];
const MOVED: [f32; 3] = [91.0, 2.0, 7.0];
const INITIAL_COLOR: [f32; 4] = [0.25, 0.5, 0.75, 1.0];
const MOVED_COLOR: [f32; 4] = [0.5, 0.25, 0.125, 1.0];

fn envelopes(f: &mut Harness, tracked: &[u32]) -> Vec<(ConnectionId, Message)> {
    light_envelopes(f, tracked, None)
}

fn light_envelopes(
    f: &mut Harness,
    tracked: &[u32],
    light_asset: Option<u32>,
) -> Vec<(ConnectionId, Message)> {
    f.now += 0.125;
    let (now, world) = (f.now, &mut f.world);
    assert!(f.server.broadcast_packed(now, |conn, emit| {
        world.entity_states_packed(conn, now, emit)
    }));
    let mut messages = Vec::new();
    while let Some(transmit) = f.server.poll_transmit() {
        for bytes in unbatch(&transmit.data).unwrap().1 {
            let Some(message) = Message::decode(bytes).unwrap() else {
                continue;
            };
            let id = match &message {
                Message::Spawn(s) => s.net_id,
                Message::EntityState { net_id, .. }
                | Message::ObjectDestroy { net_id }
                | Message::ObjectHide { net_id }
                | Message::ChangeOwner { net_id, .. } => *net_id,
                Message::Rpc(call) => call.net_id,
                _ => continue,
            };
            if tracked.contains(&id)
                || matches!(&message, Message::Spawn(s) if light_asset == Some(s.asset_id))
            {
                messages.push((transmit.conn, message));
            }
        }
    }
    messages
}

fn find_light(f: &Harness, viewer: ConnectionId, position: [f32; 3]) -> u32 {
    let ids = f
        .world
        .objects()
        .filter_map(|(id, obj)| {
            (f.world.private_visual_recipient(id) == Some(viewer) && obj.position == position)
                .then_some(id)
        })
        .collect::<Vec<_>>();
    assert_eq!(ids.len(), 1);
    let id = ids[0];
    assert_eq!(
        f.world.get(id).unwrap().observers().collect::<Vec<_>>(),
        [viewer]
    );
    assert!(!f.session.admin_toy_handles(id));
    let [x, y, z] = position;
    assert!(
        f.session
            .physics()
            .unwrap()
            .raycast([x, y, z - 2.0], [0.0, 0.0, 1.0], 4.0, 1)
            .is_none(),
        "private light gained a collider"
    );
    id
}

fn component(payload: &[u8]) -> NetworkReader<'_> {
    let mut r = NetworkReader::new(payload);
    assert_eq!(r.read_var_u64().unwrap(), 1);
    assert_eq!(usize::from(r.read_u8().unwrap()), r.remaining());
    r
}

fn spawn(f: &mut Harness, ids: &[u32], viewer: ConnectionId, id: u32, at: [f32; 3], asset: u32) {
    let messages = envelopes(f, ids);
    let [(target, Message::Spawn(s))] = messages.as_slice() else {
        panic!("expected exactly one private light spawn: {messages:?}")
    };
    assert_eq!(
        (*target, s.net_id, s.asset_id, s.position),
        (viewer, id, asset, at)
    );
    assert!(!s.is_owner && !s.is_local_player);
    assert_eq!(s.scene_id, 0);
    let mut r = component(s.payload.as_deref().unwrap());
    assert_eq!(r.read_vector3().unwrap(), at);
    assert_eq!(r.read_quaternion().unwrap(), [0.0, 0.0, 0.0, 1.0]);
    assert_eq!(r.read_vector3().unwrap(), [1.0; 3]);
    assert_eq!(r.read_u8().unwrap(), 60);
    assert!(!r.read_bool().unwrap(), "dynamic light");
    assert_eq!(r.read_f32().unwrap(), 32.0);
    assert_eq!(r.read_f32().unwrap(), 8.0);
    assert_eq!(r.read_quaternion().unwrap(), INITIAL_COLOR);
    assert_eq!(r.read_i32().unwrap(), 0, "no shadows");
    let _strength = r.read_f32().unwrap();
    assert_eq!(r.read_i32().unwrap(), 2, "point light");
}

fn update(f: &mut Harness, ids: &[u32], viewer: ConnectionId, id: u32, at: [f32; 3]) {
    let messages = envelopes(f, ids);
    let [(target, Message::EntityState { net_id, payload })] = messages.as_slice() else {
        panic!("expected one private light delta: {messages:?}")
    };
    assert_eq!((*target, *net_id), (viewer, id));
    let mut r = component(payload);
    assert_eq!(r.read_u64().unwrap(), 0);
    let dirty = 1 | (1 << 5) | (1 << 7); // position, intensity and color; range unchanged.
    assert_eq!(r.read_u64().unwrap(), dirty);
    assert_eq!(r.read_vector3().unwrap(), at);
    assert_eq!(r.read_u64().unwrap(), dirty);
    assert_eq!(r.read_f32().unwrap(), 24.0);
    assert_eq!(r.read_quaternion().unwrap(), MOVED_COLOR);
    assert_eq!(r.remaining(), 0);
}

fn destroy(f: &mut Harness, ids: &[u32], viewer: ConnectionId, id: u32) {
    assert_eq!(
        envelopes(f, ids),
        [(viewer, Message::ObjectDestroy { net_id: id })]
    );
    assert!(f.world.get(id).is_none());
}

fn alive(f: &mut Harness, conn: ConnectionId) {
    f.session.set_role(
        conn,
        role::SCIENTIST,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
        &mut rand::thread_rng(),
    );
}

fn run(f: &mut Harness, viewer: ConnectionId, command: &str) {
    assert_eq!(
        f.command(Sender::Player(viewer), command),
        "Light probe queued."
    );
    assert!(f.runtime.has_pending_work());
    f.drain();
}

#[test]
#[ignore = "run slforge/tests/run-private-point-light.ps1 with the .NET 10 nethost"]
fn private_point_light_managed_round_trip() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let (mut f, _) = Harness::with_map_options(true);
    let data = PathBuf::from(std::env::var_os("SLRUSTED_TEST_DATA").unwrap());
    let templates =
        sl_proto::Templates::load(&f.schema, &data.join("world/identities.json")).unwrap();
    let asset = templates
        .prefabs
        .values()
        .find(|t| t.object == "LightSourceToy")
        .expect("exact light prefab")
        .asset_id;
    for conn in [A, B] {
        f.connect_at(conn);
        alive(&mut f, conn);
    }
    assert!(envelopes(&mut f, &[]).is_empty());

    run(&mut f, A, "fire-light-probe start");
    let n1 = find_light(&f, A, START);
    let mut ids = vec![n1];
    spawn(&mut f, &ids, A, n1, START, asset);
    f.connect_at(3);
    assert!(envelopes(&mut f, &ids).is_empty());
    run(&mut f, A, "fire-light-probe invalid");
    assert_eq!(find_light(&f, A, START), n1);
    assert!(envelopes(&mut f, &ids).is_empty());
    run(&mut f, A, "fire-light-probe move");
    assert_eq!(find_light(&f, A, MOVED), n1);
    update(&mut f, &ids, A, n1, MOVED);

    let net = f.players.get(A).unwrap().net_id;
    let life = f.session.plugin_player_incarnation(A);
    alive(&mut f, A); // same role, same connection and net id, different life.
    assert_eq!(f.players.get(A).unwrap().net_id, net);
    assert_ne!(f.session.plugin_player_incarnation(A), life);
    run(&mut f, A, "fire-light-probe stale-life");
    assert_eq!(find_light(&f, A, MOVED), n1);
    assert!(envelopes(&mut f, &ids).is_empty());
    run(&mut f, A, "fire-light-probe stop");
    destroy(&mut f, &ids, A, n1);

    run(&mut f, A, "fire-light-probe start");
    let n2 = find_light(&f, A, START);
    assert!(!ids.contains(&n2));
    ids.push(n2);
    spawn(&mut f, &ids, A, n2, START, asset);
    let hub = f.players.get(A).unwrap();
    f.server
        .plugin_events()
        .dispatch(&mut sl_plugin_api::PlayerLeaving {
            connection_id: A,
            net_id: hub.net_id,
            player_id: hub.player_id,
            player_incarnation: f.session.plugin_player_incarnation(A),
        });
    f.runtime.note_player_removed(A);
    f.session.on_disconnected(A, Some(net));
    f.players
        .on_disconnected(&mut f.world, &mut f.server, A, f.now);
    f.server.on_disconnected(A);
    let again = f.connect_at(A);
    assert_ne!(again.net_id, net);
    alive(&mut f, A);
    run(&mut f, A, "fire-light-probe stale-connection");
    assert!(f.world.get(n2).is_none());
    assert!(
        envelopes(&mut f, &ids).is_empty(),
        "reused slot got a light packet"
    );

    run(&mut f, B, "fire-light-control start");
    let control = find_light(&f, B, [105.0, 2.0, 5.0]);
    ids.push(control);
    spawn(&mut f, &ids, B, control, [105.0, 2.0, 5.0], asset);
    run(&mut f, A, "fire-light-probe start");
    let n3 = find_light(&f, A, START);
    assert!(!ids.contains(&n3));
    ids.push(n3);
    spawn(&mut f, &ids, A, n3, START, asset);
    assert_eq!(
        f.command(Sender::Player(A), "fire-light-probe queue-before-unload"),
        "Light probe queued."
    );
    assert!(f.runtime.has_pending_work());
    f.host("slforge unload fire-light-probe");
    f.drain();
    destroy(&mut f, &ids, A, n3);
    assert!(
        f.world
            .objects()
            .all(|(id, _)| id == control || f.world.private_visual_recipient(id).is_none()),
        "retired scope allocated a new private visual"
    );
    assert_eq!(
        f.read("fire-light-probe/light.txt"),
        "created\ninvalid-rejected\nmoved\nold-life-rejected\ndestroyed-once\ncreated\nold-viewer-rejected\ncreated\nrevoked-before-disabled\n"
    );
    run(&mut f, B, "fire-light-control move");
    assert_eq!(find_light(&f, B, [105.0, 2.0, 7.0]), control);
    update(&mut f, &ids, B, control, [105.0, 2.0, 7.0]);
    f.host("slforge unload fire-light-control");
    destroy(&mut f, &ids, B, control);
    f.runtime.shutdown();
    assert!(f.runtime.shutdown);
    println!("SLFORGE_MANAGED_PRIVATE_POINT_LIGHT_VERIFIED=1");
}
