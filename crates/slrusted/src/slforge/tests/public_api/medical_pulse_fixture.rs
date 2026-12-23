//! One source-derived HP-only pulse through the real managed host and Session.
use super::*;
use sl_plugin_api::{ItemUseCancelled, ItemUseCompleted, PlayerHealed};
use std::time::{Duration, Instant};

const A: ConnectionId = 1;
const B: ConnectionId = 2;
const C: ConnectionId = 3;

#[derive(Default)]
struct Journal {
    completed: Vec<ItemUseCompleted>,
    cancelled: Vec<(ConnectionId, u32)>,
    healed: Vec<(ConnectionId, f32)>,
}

type Trace = Arc<Mutex<Journal>>;

fn watch(f: &mut Harness) -> Trace {
    let events = Trace::default();
    let trace = events.clone();
    f.server
        .plugin_events()
        .subscribe::<ItemUseCompleted>(move |e| {
            trace.lock().unwrap().completed.push(e.clone());
        })
        .unwrap();
    let trace = events.clone();
    f.server
        .plugin_events()
        .subscribe::<ItemUseCancelled>(move |e| {
            trace
                .lock()
                .unwrap()
                .cancelled
                .push((e.connection_id, e.serial));
        })
        .unwrap();
    let trace = events.clone();
    f.server
        .plugin_events()
        .subscribe::<PlayerHealed>(move |e| {
            trace
                .lock()
                .unwrap()
                .healed
                .push((e.connection_id, e.amount));
        })
        .unwrap();
    events
}

fn prepare(f: &mut Harness, p: ConnectionId, hp: f32, trace: &Trace) {
    assert!(
        f.session
            .set_health(p, hp, &f.players, &mut f.server, f.now)
    );
    *trace.lock().unwrap() = Journal::default();
}

fn give(f: &mut Harness, p: ConnectionId) -> u16 {
    f.session
        .plugin_give_item(
            p,
            item::MEDKIT,
            0,
            &f.players,
            &mut f.world,
            &mut f.server,
            f.now,
        )
        .expect("stock Medkit")
}

fn health(f: &Harness, p: ConnectionId) -> f32 {
    f.session.health(p).unwrap().health
}

fn arm(f: &mut Harness, p: ConnectionId) {
    assert_eq!(
        f.command(Sender::Player(p), "medkit-pulse"),
        "Medkit pulse arm queued."
    );
    f.drain();
}

fn usable(f: &mut Harness, p: ConnectionId, serial: u16, start: bool) {
    let [a, b] = serial.to_le_bytes();
    assert!(
        f.session
            .on_usable(p, &[u8::from(!start), a, b], &mut f.server, f.now)
    );
}

fn start(f: &mut Harness, p: ConnectionId, serial: u16, admit: bool) {
    if f.session.inventories().unwrap().current(p) != Some((serial, item::MEDKIT)) {
        assert!(
            f.session
                .on_select_item(
                    p,
                    &serial.to_le_bytes(),
                    &f.players,
                    &mut f.world,
                    &mut f.server,
                    f.now,
                )
                .is_some()
        );
    }
    usable(f, p, serial, true);
    // Let the real Session send its after-start record, then choose whether the
    // safe owner phase can run before activation.
    f.tick(0.125);
    if admit {
        f.drain();
    }
}

fn complete(f: &mut Harness, p: ConnectionId, serial: u16, trace: &Trace) -> ItemUseCompleted {
    let mut expected = f.session.inventory_items(p);
    assert!(expected.contains(&(serial, item::MEDKIT)));
    expected.retain(|(s, _)| *s != serial);
    f.tick(4.25); // Data-driven stock activation and completion are at 4s.
    f.tick(0.1);
    assert_eq!(
        f.session.inventory_items(p),
        expected,
        "double consume or item regrant"
    );
    let events = trace.lock().unwrap();
    assert_eq!(events.completed.len(), 1);
    assert!(events.cancelled.is_empty());
    let ev = events.completed[0].clone();
    assert_eq!(
        (ev.connection_id, ev.serial, ev.item_type),
        (p, u32::from(serial), item::MEDKIT)
    );
    assert_ne!(ev.player_incarnation, 0);
    assert_eq!(
        ev.player_incarnation,
        f.session.plugin_player_incarnation(p)
    );
    ev
}

fn consume_stock(f: &mut Harness, p: ConnectionId, trace: &Trace) -> ItemUseCompleted {
    let serial = give(f, p);
    start(f, p, serial, true);
    let ev = complete(f, p, serial, trace);
    assert!(ev.custom.is_none());
    ev
}

fn set_scientist(f: &mut Harness, p: ConnectionId) {
    f.session.set_role(
        p,
        role::SCIENTIST,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
        &mut rand::thread_rng(),
    );
    assert!(f.session.role(p).unwrap().is_alive());
}

fn wait_for_pulse(f: &mut Harness, earliest: Instant) {
    let deadline = Instant::now() + Duration::from_secs(8);
    while !f.runtime.has_pending_work() {
        assert!(
            Instant::now() < deadline,
            "managed owner pulse was never queued"
        );
        // Poll due work instead of assuming a fixed sleep makes a timer runnable.
        std::thread::park_timeout(Duration::from_millis(10));
    }
    assert!(
        earliest.elapsed() >= Duration::from_secs(3),
        "pulse queued before the real source delay"
    );
    f.drain();
}

#[test]
#[ignore = "run slforge/tests/run-medkit-pulse.ps1 against trusted local extracted data and .NET 10"]
fn csharp_medkit_pulse_uses_one_real_owner_heal() {
    assert_eq!(
        std::fs::canonicalize(env!("CARGO_MANIFEST_DIR")).unwrap(),
        std::fs::canonicalize(".").unwrap(),
        "stale shared-target checkout"
    );
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let (mut f, _) = Harness::with_map();
    for p in [A, B, C] {
        f.connect_at(p);
        set_scientist(&mut f, p);
    }
    f.tick(0.0);
    assert!(f.session.force_start(&mut f.world, f.now));
    f.tick(1.0);
    for p in [A, B, C] {
        set_scientist(&mut f, p);
        assert_eq!(f.session.max_health(p), Some(100.));
    }
    f.drain();
    let trace = watch(&mut f);

    // Ineligible even when trying to arm: ordinary use retains +65.
    prepare(&mut f, A, 20., &trace);
    arm(&mut f, A);
    consume_stock(&mut f, A, &trace);
    assert_eq!(health(&f, A), 85.);
    assert_eq!(trace.lock().unwrap().healed, [(A, 65.)]);

    // A real early cancel does not complete, consume or apply the RP treatment.
    prepare(&mut f, A, 99., &trace);
    arm(&mut f, A);
    let interrupted = give(&mut f, A);
    start(&mut f, A, interrupted, true);
    usable(&mut f, A, interrupted, false);
    f.tick(4.25);
    f.drain();
    assert!(
        f.session
            .inventory_items(A)
            .contains(&(interrupted, item::MEDKIT))
    );
    assert_eq!(health(&f, A), 99.);
    {
        let row = trace.lock().unwrap();
        assert_eq!(row.cancelled, [(A, u32::from(interrupted))]);
        assert!(row.completed.is_empty() && row.healed.is_empty());
    }

    // Late owner admission defaults to vanilla, even though a valid start was seen.
    prepare(&mut f, A, 99., &trace);
    arm(&mut f, A);
    start(&mut f, A, interrupted, false);
    complete(&mut f, A, interrupted, &trace);
    assert_eq!(health(&f, A), 100.);
    f.drain();
    assert_eq!(trace.lock().unwrap().healed, [(A, 1.)]);

    // A custom item that merely looks like Medkit remains native.
    prepare(&mut f, A, 99., &trace);
    arm(&mut f, A);
    let kind = "fixture.medkit-pulse.custom";
    let type_generation = f
        .session
        .register_custom_item_type(kind, item::MEDKIT, "fixture")
        .unwrap();
    let (custom, generation) = f
        .session
        .spawn_custom_item_to_player(A, kind, &f.players, &mut f.world, &mut f.server, f.now)
        .unwrap();
    start(&mut f, A, custom, true);
    let ev = complete(&mut f, A, custom, &trace);
    let snap = ev.custom.unwrap();
    assert_eq!(
        (snap.type_id.as_str(), snap.generation, snap.type_generation),
        (kind, generation, type_generation)
    );
    assert_eq!(health(&f, A), 100.);
    assert_eq!(trace.lock().unwrap().healed, [(A, 1.)]);

    // Leave one admitted completion pending, then replace the plugin
    // generation without changing that patient's life.
    prepare(&mut f, A, 99., &trace);
    arm(&mut f, A);
    let before_reload = consume_stock(&mut f, A, &trace);
    assert_eq!(health(&f, A), 99.);
    assert!(trace.lock().unwrap().healed.is_empty());
    // Another alive patient's explicit opt-in cannot steal the pending lease.
    prepare(&mut f, B, 99., &trace);
    arm(&mut f, B);
    consume_stock(&mut f, B, &trace);
    assert_eq!(health(&f, B), 100.);
    assert_eq!(trace.lock().unwrap().healed, [(B, 1.)]);
    assert_eq!(health(&f, A), 99.);
    f.host("slforge reload example.medkit-pulse");
    assert_eq!(
        f.session.plugin_player_incarnation(A),
        before_reload.player_incarnation
    );

    // A new lease is possible, but assigning even the same role retires that life.
    prepare(&mut f, B, 99., &trace);
    arm(&mut f, B);
    let before_reassign = consume_stock(&mut f, B, &trace);
    assert_eq!(health(&f, B), 99.);
    assert!(trace.lock().unwrap().healed.is_empty());
    set_scientist(&mut f, B);
    assert_ne!(
        f.session.plugin_player_incarnation(B),
        before_reassign.player_incarnation
    );
    prepare(&mut f, B, 99., &trace);

    // A lived-in, admitted use completes and consumes at 99 HP; the distinct
    // owner pulse later emits exactly +1. Older A/B timers are already due by
    // the time this newest positive timer is proven to run.
    prepare(&mut f, C, 99., &trace);
    arm(&mut f, C);
    let completed_at = Instant::now();
    let mut replay = consume_stock(&mut f, C, &trace);
    assert_eq!(health(&f, C), 99.);
    assert!(trace.lock().unwrap().healed.is_empty());
    // Replay the exact local completion snapshot; this is not another item use.
    f.server.plugin_events().dispatch(&mut replay);
    wait_for_pulse(&mut f, completed_at);
    assert_eq!(
        (health(&f, A), health(&f, B), health(&f, C)),
        (99., 99., 100.)
    );
    assert_eq!(trace.lock().unwrap().healed, [(C, 1.)]);
    f.drain();
    f.host("slforge unload example.medkit-pulse");
    assert!(f.server.plugin_events().active_medkit_policy().is_none());
    assert_eq!(trace.lock().unwrap().healed, [(C, 1.)]);
    println!("SLFORGE_MEDKIT_PULSE=ok");
}
