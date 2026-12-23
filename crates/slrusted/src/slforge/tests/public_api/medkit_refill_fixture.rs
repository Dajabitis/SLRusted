//! Two-use stock Medkit inventory slice through the real managed host and Session.
use super::*;
use sl_game::inventory::item_event::REMOVED_CONSUMED;
use sl_plugin_api::{ItemRemoved, ItemUseCancelled, ItemUseCompleted, PlayerHealed};

#[derive(Default)]
struct Journal {
    removed: Vec<(u32, i32)>,
    completed: Vec<ItemUseCompleted>,
    cancelled: Vec<u32>,
    healed: Vec<f32>,
}

type Trace = Arc<Mutex<Journal>>;

fn watch(f: &mut Harness) -> Trace {
    let events = Trace::default();
    let trace = events.clone();
    f.server
        .plugin_events()
        .subscribe::<ItemRemoved>(move |e| {
            if e.connection_id == PLAYER && e.item_type == item::MEDKIT {
                trace.lock().unwrap().removed.push((e.serial, e.cause));
            }
        })
        .unwrap();
    let trace = events.clone();
    f.server
        .plugin_events()
        .subscribe::<ItemUseCompleted>(move |e| {
            if e.connection_id == PLAYER {
                trace.lock().unwrap().completed.push(e.clone());
            }
        })
        .unwrap();
    let trace = events.clone();
    f.server
        .plugin_events()
        .subscribe::<ItemUseCancelled>(move |e| {
            if e.connection_id == PLAYER {
                trace.lock().unwrap().cancelled.push(e.serial);
            }
        })
        .unwrap();
    let trace = events.clone();
    f.server
        .plugin_events()
        .subscribe::<PlayerHealed>(move |e| {
            if e.connection_id == PLAYER {
                trace.lock().unwrap().healed.push(e.amount);
            }
        })
        .unwrap();
    events
}

fn medkits(f: &Harness) -> Vec<u16> {
    f.session
        .inventory_items(PLAYER)
        .into_iter()
        .filter_map(|(serial, ty)| (ty == item::MEDKIT).then_some(serial))
        .collect()
}

fn new_life(f: &mut Harness) {
    f.session.set_role(
        PLAYER,
        role::CLASS_D,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
        &mut rand::thread_rng(),
    );
    assert!(f.session.role(PLAYER).unwrap().is_alive());
    assert_eq!(f.session.max_health(PLAYER), Some(100.));
    assert!(medkits(f).is_empty(), "expected no Medkit in the loadout");
}

fn ordinary(f: &mut Harness) -> u16 {
    assert!(medkits(f).is_empty());
    f.session
        .plugin_give_item(
            PLAYER,
            item::MEDKIT,
            0,
            &f.players,
            &mut f.world,
            &mut f.server,
            f.now,
        )
        .expect("stock Medkit")
}

fn prepare(f: &mut Harness, trace: &Trace) {
    assert!(
        f.session
            .set_health(PLAYER, 20., &f.players, &mut f.server, f.now)
    );
    assert_eq!(f.health(), 20.);
    *trace.lock().unwrap() = Journal::default();
}

fn held(f: &Harness) -> Option<(u16, i32)> {
    f.session.inventories().unwrap().current(PLAYER)
}

fn select(f: &mut Harness, serial: u16) {
    if held(f) != Some((serial, item::MEDKIT)) {
        assert!(
            f.session
                .on_select_item(
                    PLAYER,
                    &serial.to_le_bytes(),
                    &f.players,
                    &mut f.world,
                    &mut f.server,
                    f.now,
                )
                .is_some()
        );
    }
    assert_eq!(held(f), Some((serial, item::MEDKIT)));
}

fn enroll(f: &mut Harness, serial: u16) {
    select(f, serial);
    assert_eq!(
        f.command(Sender::Player(PLAYER), "medkit-refill"),
        "Medkit refill enrollment queued."
    );
    f.drain();
}

fn usable(f: &mut Harness, serial: u16, start: bool) {
    let [a, b] = serial.to_le_bytes();
    assert!(
        f.session
            .on_usable(PLAYER, &[u8::from(!start), a, b], &mut f.server, f.now)
    );
}

fn start(f: &mut Harness, serial: u16) {
    select(f, serial);
    usable(f, serial, true);
    f.tick(0.125);
}

// Drain the native activation and consumption, not the managed owner queue.
fn finish(f: &mut Harness, serial: u16, trace: &Trace) -> ItemUseCompleted {
    let mut before = f.session.inventory_items(PLAYER);
    assert!(before.contains(&(serial, item::MEDKIT)));
    before.retain(|(s, _)| *s != serial);
    f.tick(4.25);
    f.tick(0.125);
    assert_eq!(f.session.inventory_items(PLAYER), before);
    assert_eq!(f.health(), 85., "native +65 HP must remain in effect");
    let row = trace.lock().unwrap();
    assert_eq!(row.removed, [(u32::from(serial), REMOVED_CONSUMED)]);
    assert!(row.cancelled.is_empty());
    assert_eq!(row.healed, [65.]);
    let [ev] = row.completed.as_slice() else {
        panic!(
            "expected exactly one native completion, got {:?}",
            row.completed
        );
    };
    assert_eq!((ev.serial, ev.item_type), (u32::from(serial), item::MEDKIT));
    assert_ne!(ev.player_incarnation, 0);
    assert_eq!(
        ev.player_incarnation,
        f.session.plugin_player_incarnation(PLAYER)
    );
    ev.clone()
}

fn no_refill(f: &mut Harness, trace: &Trace) {
    f.drain();
    assert!(medkits(f).is_empty(), "unexpected replacement Medkit");
    assert_eq!(f.health(), 85., "owner task changed native treatment");
    assert_eq!(trace.lock().unwrap().healed, [65.]);
}

#[test]
#[ignore = "run slforge/tests/run-medkit-refill.ps1 against trusted local extracted data and .NET 10"]
fn csharp_medkit_refill_reissues_one_stock_serial() {
    assert_eq!(
        std::fs::canonicalize(env!("CARGO_MANIFEST_DIR")).unwrap(),
        std::fs::canonicalize(".").unwrap(),
        "stale shared-target checkout"
    );
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let (mut f, _) = Harness::with_map();
    f.connect();
    f.tick(0.0);
    assert!(f.session.force_start(&mut f.world, f.now));
    f.tick(1.0);
    new_life(&mut f);
    f.drain();
    let trace = watch(&mut f);

    // Nothing happens unless a player explicitly enrolled an eligible item.
    let untracked = ordinary(&mut f);
    prepare(&mut f, &trace);
    start(&mut f, untracked);
    assert!(finish(&mut f, untracked, &trace).custom.is_none());
    no_refill(&mut f, &trace);

    let a = ordinary(&mut f);
    prepare(&mut f, &trace);
    enroll(&mut f, a);
    start(&mut f, a);
    usable(&mut f, a, false);
    f.tick(4.25);
    f.drain();
    assert_eq!(medkits(&f), [a]);
    assert_eq!(held(&f), Some((a, item::MEDKIT)));
    assert_eq!(f.health(), 20.);
    {
        let row = trace.lock().unwrap();
        assert_eq!(row.cancelled, [u32::from(a)]);
        assert!(row.completed.is_empty() && row.removed.is_empty() && row.healed.is_empty());
    }

    // The same enrollment still works after cancelling. Only the owner drain
    // can grant a replacement after native consumption of A.
    prepare(&mut f, &trace);
    start(&mut f, a);
    let mut replay = finish(&mut f, a, &trace);
    assert!(replay.custom.is_none());
    assert!(medkits(&f).is_empty());
    assert!(f.runtime.has_pending_work(), "refill was never queued");
    f.server.plugin_events().dispatch(&mut replay);
    f.drain();
    let replacements = medkits(&f);
    let [replacement] = replacements.as_slice() else {
        panic!("expected one replacement, got {replacements:?}");
    };
    let b = *replacement;
    assert_ne!(a, b);
    assert_eq!(held(&f), Some((b, item::MEDKIT)));
    assert_eq!(f.health(), 85.);
    assert_eq!(trace.lock().unwrap().healed, [65.]);

    // Replayed A cannot grant again after B is already present either.
    f.server.plugin_events().dispatch(&mut replay);
    f.drain();
    assert_eq!(medkits(&f), [b]);

    // A re-enrollment attempt cannot turn the remaining use into two.
    prepare(&mut f, &trace);
    enroll(&mut f, b);
    start(&mut f, b);
    assert!(finish(&mut f, b, &trace).custom.is_none());
    no_refill(&mut f, &trace);

    // Custom instance with the same vanilla appearance: copied metadata is
    // authoritative even though that item is already gone.
    prepare(&mut f, &trace);
    let kind = "fixture.medkit-refill.custom";
    let type_generation = f
        .session
        .register_custom_item_type(kind, item::MEDKIT, "fixture")
        .unwrap();
    let (custom, generation) = f
        .session
        .spawn_custom_item_to_player(PLAYER, kind, &f.players, &mut f.world, &mut f.server, f.now)
        .unwrap();
    enroll(&mut f, custom);
    start(&mut f, custom);
    let copied = finish(&mut f, custom, &trace).custom.unwrap();
    assert_eq!(
        (
            copied.type_id.as_str(),
            copied.generation,
            copied.type_generation
        ),
        (kind, generation, type_generation)
    );
    no_refill(&mut f, &trace);

    // A completion queued for the old life must not give an item to the same
    // connection after its incarnation changes, even when the role is the same.
    let stale = ordinary(&mut f);
    prepare(&mut f, &trace);
    enroll(&mut f, stale);
    start(&mut f, stale);
    let old = finish(&mut f, stale, &trace);
    assert!(f.runtime.has_pending_work());
    new_life(&mut f);
    assert_ne!(
        old.player_incarnation,
        f.session.plugin_player_incarnation(PLAYER)
    );
    let before = f.session.inventory_items(PLAYER);
    let hp = f.health();
    f.drain();
    assert_eq!(f.session.inventory_items(PLAYER), before);
    assert_eq!(f.health(), hp);

    let retiring = ordinary(&mut f);
    prepare(&mut f, &trace);
    enroll(&mut f, retiring);
    start(&mut f, retiring);
    let retired = finish(&mut f, retiring, &trace);
    assert!(f.runtime.has_pending_work());
    f.host("slforge unload example.medkit-refill");
    assert_eq!(
        retired.player_incarnation,
        f.session.plugin_player_incarnation(PLAYER)
    );
    no_refill(&mut f, &trace);
    println!("SLFORGE_MEDKIT_REFILL=ok");
}
