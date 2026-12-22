//! Stock Medkit start boundary in the real Session, without sockets or CoreCLR.
use super::{Fixture, fixture, item};
use mirror_proto::{NetworkReader, message_id, unbatch, unpack};
use sl_game::inventory::item_event::REMOVED_CONSUMED;
use sl_game::medicines;
use sl_game::roles::role;
use sl_game::slforge_sdk::{
    Game, MedkitStartAdmission, MedkitStartDecision, MedkitStartPolicyError, Plugin, Plugins,
    Registration, Result as PluginResult,
};
use sl_net::ConnectionId;
use sl_plugin_api::{
    ItemRemoved, ItemUseActivated, ItemUseCancelled, ItemUseCompleted, ItemUseStarted, PlayerHealed,
};
use std::sync::{Arc, Mutex};

const PATIENT: ConnectionId = 1;
const BLEEDING: &str = "CustomPlayerEffects.Bleeding";
const BURNED: &str = "CustomPlayerEffects.Burned";
const BOTH_STARTS: [(ConnectionId, bool); 2] = [(1, true), (2, true)];

#[derive(Default)]
struct Journal {
    started: Vec<u32>,
    activated: Vec<u32>,
    cancelled: Vec<u32>,
    completed: Vec<ItemUseCompleted>,
    removed: Vec<(u32, i32)>,
    healed: Vec<f32>,
}

type Trace = Arc<Mutex<Journal>>;
type Calls = Arc<Mutex<Vec<MedkitStartAdmission>>>;

fn watch(f: &mut Fixture) -> Trace {
    let events = Trace::default();
    let bus = f.server.plugin_events();
    macro_rules! watch_serial {
        ($event:ty, $field:ident) => {
            let tape = events.clone();
            bus.subscribe::<$event>(move |e| {
                if e.connection_id == PATIENT {
                    tape.lock().unwrap().$field.push(e.serial);
                }
            })
            .unwrap();
        };
    }
    watch_serial!(ItemUseStarted, started);
    watch_serial!(ItemUseActivated, activated);
    watch_serial!(ItemUseCancelled, cancelled);
    let tape = events.clone();
    bus.subscribe::<ItemUseCompleted>(move |e| {
        if e.connection_id == PATIENT {
            tape.lock().unwrap().completed.push(e.clone());
        }
    })
    .unwrap();
    let tape = events.clone();
    bus.subscribe::<ItemRemoved>(move |e| {
        if e.connection_id == PATIENT {
            tape.lock().unwrap().removed.push((e.serial, e.cause));
        }
    })
    .unwrap();
    let tape = events.clone();
    bus.subscribe::<PlayerHealed>(move |e| {
        if e.connection_id == PATIENT {
            tape.lock().unwrap().healed.push(e.amount);
        }
    })
    .unwrap();
    events
}

fn game(f: &mut Fixture) -> Game<'_> {
    Game::new(
        &mut f.session,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
    )
}

struct SourceRule {
    life: u64,
    calls: Calls,
    fail: bool,
}

impl Plugin for SourceRule {
    const ID: &'static str = "fixture.medkit-start";

    fn register(&self, cx: &mut Registration<'_>) -> PluginResult {
        let (life, tape, fail) = (self.life, self.calls.clone(), self.fail);
        cx.medkit_start_admission(move |request| {
            tape.lock().unwrap().push(request);
            if fail {
                return Err(MedkitStartPolicyError::Handler);
            }
            // Only the directly adjacent stock branch from the source plugin.
            // Neither this threshold nor the plugin's life cache lives in core.
            if request.player_incarnation == life && request.bleeding_intensity > 50 {
                Ok(MedkitStartDecision::DenyStart)
            } else {
                Ok(MedkitStartDecision::UseVanilla)
            }
        })
    }
}

fn effect(f: &mut Fixture, script: &str, intensity: u8) {
    assert!(f.session.set_effect_state_for_test(
        PATIENT,
        script,
        intensity,
        120.,
        f.now,
        &f.players,
        &mut f.world,
    ));
    assert_eq!(
        f.session.effect_intensity_for_test(PATIENT, script),
        intensity
    );
}

fn prepare(f: &mut Fixture, trace: &Trace, hp: f32) {
    assert!(
        f.session
            .set_health(PATIENT, hp, &f.players, &mut f.server, f.now)
    );
    *trace.lock().unwrap() = Journal::default();
}

fn give(f: &mut Fixture, item_type: i32) -> u16 {
    f.session
        .plugin_give_item(
            PATIENT,
            item_type,
            0,
            &f.players,
            &mut f.world,
            &mut f.server,
            f.now,
        )
        .expect("fixture item")
}

fn using(f: &mut Fixture, serial: u16, start: bool) {
    let [lo, hi] = serial.to_le_bytes();
    assert!(
        f.session
            .on_usable(PATIENT, &[u8::from(!start), lo, hi], &mut f.server, f.now)
    );
}

fn statuses(f: &mut Fixture, serial: u16) -> Vec<(ConnectionId, bool)> {
    f.server.flush(f.now);
    let mut matched = Vec::new();
    while let Some(transmit) = f.server.poll_transmit() {
        for bytes in unbatch(&transmit.data).unwrap().1 {
            let (id, payload) = unpack(bytes).unwrap();
            if id == message_id(medicines::STATUS) {
                let mut reader = NetworkReader::new(payload);
                let state = reader.read_u8().unwrap();
                let seen = reader.read_u16().unwrap();
                assert!(state <= 1 && reader.remaining() == 0);
                if seen == serial {
                    matched.push((transmit.conn, state == 0));
                }
            }
        }
    }
    matched.sort_unstable();
    matched
}

fn advance(f: &mut Fixture, item_type: i32) {
    let config = &f.items_data.medicines[&item_type];
    let elapsed = config.activation.max(config.use_time) + 0.3;
    f.step(elapsed);
    f.step(0.1);
}

fn assert_finished(
    f: &Fixture,
    trace: &Trace,
    serial: u16,
    item_type: i32,
    heals: &[f32],
) -> ItemUseCompleted {
    assert!(
        !f.session
            .inventory_items(PATIENT)
            .contains(&(serial, item_type))
    );
    let serial = u32::from(serial);
    let row = trace.lock().unwrap();
    assert_eq!(row.started, [serial]);
    assert_eq!(row.activated, [serial]);
    assert!(row.cancelled.is_empty());
    assert_eq!(row.removed, [(serial, REMOVED_CONSUMED)]);
    assert_eq!(row.healed.as_slice(), heals);
    let [ev] = row.completed.as_slice() else {
        panic!("native completion count {:?}", row.completed);
    };
    assert_eq!((ev.serial, ev.item_type), (serial, item_type));
    assert_eq!(
        ev.player_incarnation,
        f.session.plugin_player_incarnation(PATIENT)
    );
    ev.clone()
}

fn allow_and_finish(
    f: &mut Fixture,
    trace: &Trace,
    serial: u16,
    item_type: i32,
    heals: &[f32],
) -> ItemUseCompleted {
    f.select(PATIENT, serial);
    using(f, serial, true);
    assert_eq!(statuses(f, serial), BOTH_STARTS);
    // Keep actual bleed at >50 for the admission snapshot but do not let an
    // unrelated bleed tick mask this fixture's native treatment assertion.
    effect(f, BLEEDING, 0);
    advance(f, item_type);
    assert_finished(f, trace, serial, item_type, heals)
}

#[test]
#[ignore = "opt in with verified extracted data and SLRUSTED_STRICT_FIXTURES=1"]
fn same_stock_medkit_can_retry_after_pre_start_deny() {
    let mut f = fixture().expect("required extracted data for Medkit start admission");
    let trace = watch(&mut f);
    let mut plugins = Plugins::default();
    let calls = Calls::default();
    let life = f.session.plugin_player_incarnation(PATIENT);
    assert_ne!(life, 0);
    plugins
        .load(
            &mut game(&mut f),
            SourceRule {
                life,
                calls: calls.clone(),
                fail: false,
            },
        )
        .unwrap();
    assert!(f.server.plugin_events().active_medkit_policy().is_none());

    prepare(&mut f, &trace, 85.);
    effect(&mut f, BLEEDING, 51);
    let a = give(&mut f, item::MEDKIT);
    f.select(PATIENT, a);
    let before = f.session.inventory_items(PATIENT);
    assert!(statuses(&mut f, a).is_empty());
    using(&mut f, u16::MAX, true); // not the authoritative held serial
    using(&mut f, a, false); // there is no use to cancel
    assert!(calls.lock().unwrap().is_empty());

    using(&mut f, a, true);
    assert_eq!(
        *calls.lock().unwrap(),
        [MedkitStartAdmission {
            connection_id: PATIENT,
            serial: a,
            player_incarnation: life,
            bleeding_intensity: 51,
        }]
    );
    assert!(f.session.inventories().unwrap().allow_holster(a));
    assert!(
        statuses(&mut f, a).is_empty(),
        "start acknowledged despite veto"
    );
    advance(&mut f, item::MEDKIT);
    assert_eq!(f.session.inventory_items(PATIENT), before);
    assert_eq!(
        f.session.inventories().unwrap().current(PATIENT),
        Some((a, item::MEDKIT))
    );
    assert_eq!(f.session.effect_intensity_for_test(PATIENT, BLEEDING), 51);
    assert!(statuses(&mut f, a).is_empty());
    {
        let row = trace.lock().unwrap();
        assert!(row.started.is_empty() && row.activated.is_empty() && row.cancelled.is_empty());
        assert!(row.completed.is_empty() && row.removed.is_empty() && row.healed.is_empty());
    }

    // Lower only the source predicate and retry the original item and life.
    effect(&mut f, BLEEDING, 50);
    prepare(&mut f, &trace, 20.);
    effect(&mut f, BURNED, 1);
    using(&mut f, a, true);
    assert_eq!(
        calls.lock().unwrap()[1],
        MedkitStartAdmission {
            connection_id: PATIENT,
            serial: a,
            player_incarnation: life,
            bleeding_intensity: 50,
        }
    );
    assert!(!f.session.inventories().unwrap().allow_holster(a));
    assert_eq!(statuses(&mut f, a), BOTH_STARTS);
    using(&mut f, a, true);
    assert!(statuses(&mut f, a).is_empty());
    assert_eq!(
        calls.lock().unwrap().len(),
        2,
        "duplicate start consulted policy"
    );
    effect(&mut f, BLEEDING, 0);
    advance(&mut f, item::MEDKIT);
    assert!(
        assert_finished(&f, &trace, a, item::MEDKIT, &[65.])
            .custom
            .is_none()
    );
    assert_eq!(f.session.health(PATIENT).unwrap().health, 85.);
    assert_eq!(f.session.effect_intensity_for_test(PATIENT, BURNED), 0);

    // A real custom Medkit-looking item and an unrelated medicine don't
    // consult the policy even when the source's held stock would be vetoed.
    prepare(&mut f, &trace, 20.);
    effect(&mut f, BLEEDING, 51);
    let kind = "fixture.medkit-start.custom";
    let type_gen = f
        .session
        .register_custom_item_type(kind, item::MEDKIT, "fixture")
        .unwrap();
    let (custom, instance_gen) = f
        .session
        .spawn_custom_item_to_player(
            PATIENT,
            kind,
            &f.players,
            &mut f.world,
            &mut f.server,
            f.now,
        )
        .unwrap();
    let completion = allow_and_finish(&mut f, &trace, custom, item::MEDKIT, &[65.]);
    let snapshot = completion.custom.unwrap();
    assert_eq!(
        (
            snapshot.type_id.as_str(),
            snapshot.type_generation,
            snapshot.generation
        ),
        (kind, type_gen, instance_gen)
    );

    prepare(&mut f, &trace, 20.);
    effect(&mut f, BLEEDING, 51);
    let adrenaline = give(&mut f, item::ADRENALINE);
    assert!(
        allow_and_finish(&mut f, &trace, adrenaline, item::ADRENALINE, &[])
            .custom
            .is_none()
    );
    assert_eq!(calls.lock().unwrap().len(), 2);
    assert_eq!(
        f.session
            .effect_intensity_for_test(PATIENT, "CustomPlayerEffects.Invigorated"),
        1
    );

    // Same role, new life; the input must carry the new incarnation, not an
    // old denial. A fresh registration then fails once and native use continues.
    f.session.set_role(
        PATIENT,
        role::SCIENTIST,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
        &mut rand::thread_rng(),
    );
    f.step(0.1);
    let new_life = f.session.plugin_player_incarnation(PATIENT);
    assert_ne!(life, new_life);
    prepare(&mut f, &trace, 20.);
    effect(&mut f, BLEEDING, 51);
    let next = give(&mut f, item::MEDKIT);
    assert!(
        allow_and_finish(&mut f, &trace, next, item::MEDKIT, &[65.])
            .custom
            .is_none()
    );
    assert_eq!(calls.lock().unwrap()[2].player_incarnation, new_life);
    plugins.unload::<SourceRule>(&mut game(&mut f)).unwrap();
    assert!(
        f.server
            .plugin_events()
            .active_medkit_start_policy()
            .is_none()
    );

    let fresh_calls = Calls::default();
    plugins
        .load(
            &mut game(&mut f),
            SourceRule {
                life: new_life,
                calls: fresh_calls.clone(),
                fail: true,
            },
        )
        .unwrap();
    prepare(&mut f, &trace, 20.);
    effect(&mut f, BLEEDING, 51);
    let failed = give(&mut f, item::MEDKIT);
    assert!(
        allow_and_finish(&mut f, &trace, failed, item::MEDKIT, &[65.])
            .custom
            .is_none()
    );
    assert_eq!(fresh_calls.lock().unwrap().len(), 1);
    assert_eq!(calls.lock().unwrap().len(), 3, "retired generation ran");
    plugins.shutdown(&mut game(&mut f));
    assert!(
        f.server
            .plugin_events()
            .active_medkit_start_policy()
            .is_none()
    );
    println!("SLFORGE_MEDKIT_START_ADMISSION=ok");
}

// Deliberately uses the same real Session and two independently Ready peers as
// the Rust-only boundary check. The decisions below come from the loaded CLR.
