//! Real stock consumable activation and completion on the Session owner thread.
use super::{Fixture, fixture, fixture_from, item};
use sl_game::slforge_sdk::{
    Error, Game, MedkitActivation, MedkitDecision, MedkitPolicyError, Plugin, Plugins,
    Registration, Result as PluginResult,
};
use sl_plugin_api::{ItemUseActivated, ItemUseCancelled, ItemUseCompleted, PlayerHealed};
use std::path::Path;
use std::sync::{Arc, Mutex};

const PATIENT: i32 = 1;
const VANILLA_CLEANSES: [&str; 2] = ["CustomPlayerEffects.Burned", "CustomPlayerEffects.Bleeding"];
const ADRENALINE_EFFECT: &str = "CustomPlayerEffects.Invigorated";

#[derive(Default)]
struct Events {
    activated: Vec<(u32, i32)>,
    completed: Vec<ItemUseCompleted>,
    cancelled: Vec<u32>,
    heals: Vec<f32>,
}

type Journal = Arc<Mutex<Events>>;
type Calls = Arc<Mutex<Vec<MedkitActivation>>>;

fn local_fixture() -> Option<(Fixture, Journal)> {
    let mut f = match std::env::var_os("SLRUSTED_TEST_DATA") {
        Some(root) => fixture_from(Path::new(&root)),
        None => fixture(),
    }?;
    let events = Journal::default();
    let bus = f.server.plugin_events();
    let record = events.clone();
    bus.subscribe::<ItemUseActivated>(move |e| {
        if e.connection_id == PATIENT {
            record
                .lock()
                .unwrap()
                .activated
                .push((e.serial, e.item_type));
        }
    })
    .unwrap();
    let record = events.clone();
    bus.subscribe::<ItemUseCompleted>(move |e| {
        if e.connection_id == PATIENT {
            record.lock().unwrap().completed.push(e.clone());
        }
    })
    .unwrap();
    let record = events.clone();
    bus.subscribe::<ItemUseCancelled>(move |e| {
        if e.connection_id == PATIENT {
            record.lock().unwrap().cancelled.push(e.serial);
        }
    })
    .unwrap();
    let record = events.clone();
    bus.subscribe::<PlayerHealed>(move |e| {
        if e.connection_id == PATIENT {
            record.lock().unwrap().heals.push(e.amount);
        }
    })
    .unwrap();
    Some((f, events))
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

fn prepare(f: &mut Fixture, value: f32, events: &Journal) {
    assert!(
        f.session
            .set_health(PATIENT, value, &f.players, &mut f.server, f.now)
    );
    *events.lock().unwrap() = Events::default();
}

fn give(f: &mut Fixture, kind: i32) -> u16 {
    f.session
        .plugin_give_item(
            PATIENT,
            kind,
            0,
            &f.players,
            &mut f.world,
            &mut f.server,
            f.now,
        )
        .expect("stock medicine")
}

fn request(f: &mut Fixture, serial: u16, start: bool) {
    let [a, b] = serial.to_le_bytes();
    assert!(
        f.session
            .on_usable(PATIENT, &[u8::from(!start), a, b], &mut f.server, f.now)
    );
}

fn delay_through_completion(f: &mut Fixture, kind: i32) {
    let cfg = &f.items_data.medicines[&kind];
    // One delayed simulation update crossing activation and completion clocks;
    // a later update confirms neither phase is repeated.
    let elapsed = cfg.use_time.max(cfg.activation) + 0.3;
    f.step(elapsed);
    f.step(0.1);
}

fn present(f: &Fixture, serial: u16, kind: i32) -> bool {
    f.session.inventory_items(PATIENT).contains(&(serial, kind))
}

fn use_one(f: &mut Fixture, serial: u16, kind: i32, events: &Journal) {
    assert!(present(f, serial, kind));
    if f.session.inventories().unwrap().current(PATIENT) != Some((serial, kind)) {
        f.select(PATIENT, serial);
    }
    request(f, serial, true);
    delay_through_completion(f, kind);
    assert!(
        !present(f, serial, kind),
        "selected consumable is still present"
    );
    let row = events.lock().unwrap();
    let serial = u32::from(serial);
    assert_eq!(row.activated, [(serial, kind)]);
    assert!(row.cancelled.is_empty());
    assert_eq!(row.completed.len(), 1);
    let completed = &row.completed[0];
    assert_eq!((completed.serial, completed.item_type), (serial, kind));
    assert_eq!(
        completed.player_incarnation,
        f.session.plugin_player_incarnation(PATIENT)
    );
    assert_ne!(completed.player_incarnation, 0);
}

#[test]
fn pb1_cardiac_arrest_outline_is_removed_by_real_adrenaline_activation() {
    let Some((mut f, events)) = local_fixture() else {
        return;
    };
    let victim = f.players.get(PATIENT).unwrap().net_id;
    let add = mirror_proto::message_id("Effects.Outlines.OutlineAddMessage");
    let remove = mirror_proto::message_id("Effects.Outlines.OutlineRemoveMessage");
    let collect = |f: &mut Fixture| {
        f.server.flush(f.now);
        let mut marks = Vec::new();
        while let Some(tx) = f.server.poll_transmit() {
            for msg in mirror_proto::unbatch(&tx.data).unwrap().1 {
                let (kind, body) = mirror_proto::unpack(msg).unwrap();
                let mut reader = mirror_proto::NetworkReader::new(body);
                if kind == add && reader.read_i32() == Ok(0x20b3_dbb0) {
                    let id = reader.read_i32().unwrap();
                    if reader.read_u32() == Ok(victim) {
                        assert_eq!(tx.channel, sl_net::server::RELIABLE);
                        marks.push((tx.conn, kind, id));
                    }
                } else if kind == remove && reader.read_u32() == Ok(victim) {
                    assert_eq!(tx.channel, sl_net::server::RELIABLE);
                    marks.push((tx.conn, kind, reader.read_i32().unwrap()));
                }
            }
        }
        marks.sort_unstable();
        marks
    };
    let doctor = 2;
    let old_man = 3;
    f.session.set_role(
        doctor,
        sl_game::roles::role::SCP_049,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
        &mut rand::thread_rng(),
    );
    f.server.on_connected(old_man, f.now);
    f.players
        .on_add_player(&mut f.world, &mut f.server, old_man, f.now)
        .unwrap()
        .unwrap();
    f.session.on_player_added(old_man);
    f.session.set_role(
        old_man,
        sl_game::roles::role::SCP_106,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
        &mut rand::thread_rng(),
    );
    f.ready.push((old_man, "ID_Offline_3".to_owned()));
    for conn in [PATIENT, doctor, old_man] {
        f.session
            .on_ready_client(conn, &f.players, &mut f.world, &mut f.server, f.now);
    }
    f.step(2.0);
    assert!(collect(&mut f).is_empty());

    assert!(
        f.session
            .enable_effect(PATIENT, "Corroding", 30.0, &f.players, &mut f.world)
    );
    assert!(
        f.session
            .enable_effect(PATIENT, "CardiacArrest", 30.0, &f.players, &mut f.world)
    );
    f.step(0.1);
    let initial = collect(&mut f);
    assert_eq!(initial.len(), 2, "{initial:?}");
    let (to_doctor, addition, cardiac_id) = initial[0];
    let (to_old_man, other_addition, corroding_id) = initial[1];
    assert_eq!((to_doctor, addition), (doctor, add));
    assert_eq!((to_old_man, other_addition), (old_man, add));
    assert_ne!(cardiac_id, corroding_id);
    assert_eq!(f.session.effect_intensity(PATIENT, "CardiacArrest"), 1);

    let adrenaline = give(&mut f, item::ADRENALINE);
    use_one(&mut f, adrenaline, item::ADRENALINE, &events);
    assert_eq!(f.session.effect_intensity(PATIENT, "CardiacArrest"), 0);
    assert_eq!(f.session.effect_intensity(PATIENT, "Corroding"), 1);
    assert_eq!(collect(&mut f), vec![(doctor, remove, cardiac_id)]);
    f.step(0.1);
    assert!(collect(&mut f).is_empty());
}

fn hp(f: &Fixture) -> f32 {
    f.session.health(PATIENT).unwrap().health
}

fn effects(f: &mut Fixture) {
    for effect in VANILLA_CLEANSES {
        assert!(f.session.set_effect_state_for_test(
            PATIENT,
            effect,
            1,
            120.,
            f.now,
            &f.players,
            &mut f.world,
        ));
        assert_eq!(f.session.effect_intensity_for_test(PATIENT, effect), 1);
    }
}

struct Medical {
    calls: Calls,
    decision: Result<MedkitDecision, MedkitPolicyError>,
}

impl Plugin for Medical {
    const ID: &'static str = "fixture.medical";
    fn register(&self, cx: &mut Registration<'_>) -> PluginResult {
        let calls = self.calls.clone();
        let decision = self.decision;
        cx.medkit_activation(move |activation| {
            calls.lock().unwrap().push(activation);
            decision
        })
    }
}

struct Second;
impl Plugin for Second {
    const ID: &'static str = "fixture.medical.second";
    fn register(&self, cx: &mut Registration<'_>) -> PluginResult {
        cx.medkit_activation(|_| Ok(MedkitDecision::UseVanilla))
    }
}

struct BadReady;
impl Plugin for BadReady {
    const ID: &'static str = "fixture.medical.bad-ready";
    fn register(&self, cx: &mut Registration<'_>) -> PluginResult {
        cx.medkit_activation(|_| Ok(MedkitDecision::SuppressVanillaPayload))
    }
    fn on_ready(&self, _game: &mut Game<'_>) -> PluginResult {
        Err(Error::Unavailable)
    }
}

#[test]
fn suppress_stock_hp_and_preserve_single_completion_then_owner_heal() {
    let Some((mut f, events)) = local_fixture() else {
        return;
    };
    let mut plugins = Plugins::default();
    assert!(f.server.plugin_events().active_medkit_policy().is_none());
    prepare(&mut f, 20., &events);
    let original = give(&mut f, item::MEDKIT);
    use_one(&mut f, original, item::MEDKIT, &events);
    assert_eq!(hp(&f), 85.);
    assert_eq!(events.lock().unwrap().heals, [65.]);
    let calls = Calls::default();
    plugins
        .load(
            &mut game(&mut f),
            Medical {
                calls: calls.clone(),
                decision: Ok(MedkitDecision::SuppressVanillaPayload),
            },
        )
        .unwrap();
    prepare(&mut f, 20., &events);
    let used = give(&mut f, item::MEDKIT);
    use_one(&mut f, used, item::MEDKIT, &events);
    assert_eq!(hp(&f), 20.);
    assert!(events.lock().unwrap().heals.is_empty());
    assert_eq!(
        *calls.lock().unwrap(),
        [MedkitActivation {
            connection_id: PATIENT,
            player_incarnation: f.session.plugin_player_incarnation(PATIENT),
            serial: used,
            vanilla_instant_heal: 65.,
            vanilla_cleanses: true,
        }]
    );

    // Demo completion-driven owner work. Its in-memory queue is the journal,
    // not a claim that the source plugin's scheduler or regrant has been ported.
    let queued = events.lock().unwrap().completed.pop().unwrap();
    assert!(queued.custom.is_none());
    let mut owner = game(&mut f);
    let target = owner.player(queued.player_id).unwrap();
    target.heal(&mut owner, 17.).unwrap();
    assert_eq!(hp(&f), 37.);
    assert_eq!(events.lock().unwrap().heals, [17.]);
    f.step(0.2);
    assert!(
        events.lock().unwrap().completed.is_empty(),
        "repeat completion"
    );
    assert_eq!(events.lock().unwrap().heals, [17.]);
    plugins.shutdown(&mut game(&mut f));
}

#[test]
fn cancellation_does_not_run_policy_and_payload_restores_cleanse_after_unload() {
    let Some((mut f, events)) = local_fixture() else {
        return;
    };
    let mut plugins = Plugins::default();
    let calls = Calls::default();
    plugins
        .load(
            &mut game(&mut f),
            Medical {
                calls: calls.clone(),
                decision: Ok(MedkitDecision::SuppressVanillaPayload),
            },
        )
        .unwrap();
    prepare(&mut f, 80., &events);
    let serial = give(&mut f, item::MEDKIT);
    f.select(PATIENT, serial);
    assert!(f.items_data.medicines[&item::MEDKIT].cancel_time > 0.);
    request(&mut f, serial, true);
    request(&mut f, serial, false);
    delay_through_completion(&mut f, item::MEDKIT);
    assert!(present(&f, serial, item::MEDKIT));
    assert_eq!(hp(&f), 80.);
    assert!(calls.lock().unwrap().is_empty());
    {
        let row = events.lock().unwrap();
        assert_eq!(row.cancelled, [u32::from(serial)]);
        assert!(row.activated.is_empty());
        assert!(row.completed.is_empty());
        assert!(row.heals.is_empty());
    }
    prepare(&mut f, 80., &events);
    effects(&mut f);
    use_one(&mut f, serial, item::MEDKIT, &events);
    assert_eq!(calls.lock().unwrap().len(), 1);
    assert!(events.lock().unwrap().heals.is_empty());
    for name in VANILLA_CLEANSES {
        assert_eq!(f.session.effect_intensity_for_test(PATIENT, name), 1);
    }
    plugins.unload::<Medical>(&mut game(&mut f)).unwrap();
    assert!(f.server.plugin_events().active_medkit_policy().is_none());
    prepare(&mut f, 80., &events);
    let fresh = give(&mut f, item::MEDKIT);
    use_one(&mut f, fresh, item::MEDKIT, &events);
    for name in VANILLA_CLEANSES {
        assert_eq!(f.session.effect_intensity_for_test(PATIENT, name), 0);
    }
    assert_eq!(calls.lock().unwrap().len(), 1, "retired policy ran");
    assert_eq!(events.lock().unwrap().heals.len(), 1);
}

#[test]
fn custom_and_other_stock_bypass_and_errors_fall_back_to_one_native_commit() {
    let Some((mut f, events)) = local_fixture() else {
        return;
    };
    let mut plugins = Plugins::default();
    assert_eq!(
        plugins.load(&mut game(&mut f), BadReady),
        Err(Error::Unavailable)
    );
    assert!(f.server.plugin_events().active_medkit_policy().is_none());
    let previous = Calls::default();
    plugins
        .load(
            &mut game(&mut f),
            Medical {
                calls: previous.clone(),
                decision: Ok(MedkitDecision::SuppressVanillaPayload),
            },
        )
        .unwrap();
    assert_eq!(
        plugins.load(&mut game(&mut f), Second),
        Err(Error::Conflict)
    );
    prepare(&mut f, 20., &events);
    let custom_type = "fixture.medical.custom";
    let type_generation = f
        .session
        .register_custom_item_type(custom_type, item::MEDKIT, "fixture.owner")
        .unwrap();
    let (custom_serial, custom_generation) = f
        .session
        .spawn_custom_item_to_player(
            PATIENT,
            custom_type,
            &f.players,
            &mut f.world,
            &mut f.server,
            f.now,
        )
        .unwrap();
    use_one(&mut f, custom_serial, item::MEDKIT, &events);
    assert_eq!(hp(&f), 85.);
    assert_eq!(events.lock().unwrap().heals, [65.]);
    {
        let row = events.lock().unwrap();
        let snapshot = row.completed[0].custom.as_ref().unwrap();
        assert_eq!(snapshot.type_id, custom_type);
        assert_eq!(snapshot.generation, custom_generation);
        assert_eq!(snapshot.type_generation, type_generation);
    }
    prepare(&mut f, 20., &events);
    let adrenaline = give(&mut f, item::ADRENALINE);
    use_one(&mut f, adrenaline, item::ADRENALINE, &events);
    assert_eq!(
        f.session
            .effect_intensity_for_test(PATIENT, ADRENALINE_EFFECT),
        1
    );
    assert_eq!(hp(&f), 20.);
    assert!(previous.lock().unwrap().is_empty());
    // An ordinary Medkit proves conflicting load did not replace the first policy.
    prepare(&mut f, 20., &events);
    let stock = give(&mut f, item::MEDKIT);
    use_one(&mut f, stock, item::MEDKIT, &events);
    assert_eq!(hp(&f), 20.);
    assert_eq!(previous.lock().unwrap().len(), 1);
    plugins.unload::<Medical>(&mut game(&mut f)).unwrap();
    let current = Calls::default();
    plugins
        .load(
            &mut game(&mut f),
            Medical {
                calls: current.clone(),
                decision: Err(MedkitPolicyError::Handler),
            },
        )
        .unwrap();
    prepare(&mut f, 20., &events);
    let stock = give(&mut f, item::MEDKIT);
    use_one(&mut f, stock, item::MEDKIT, &events);
    assert_eq!(hp(&f), 85.);
    assert_eq!(events.lock().unwrap().heals, [65.]);
    assert_eq!(previous.lock().unwrap().len(), 1);
    assert_eq!(current.lock().unwrap().len(), 1);
    plugins.shutdown(&mut game(&mut f));
}

#[test]
#[ignore = "requires trusted local .NET host, Medkit fixture and exact pre-Medkit Damage fixture"]
fn managed_medkit_activation_and_legacy_damage_round_trip() {
    use sl_game::damage::{DamageHandler, Outcome, translation};
    use slforge_inprocess::production::{self, Host};
    use std::path::PathBuf;

    assert_eq!(
        std::fs::canonicalize(env!("CARGO_MANIFEST_DIR")).unwrap(),
        std::fs::canonicalize(".").unwrap(),
        "stale shared-target checkout"
    );
    let (mut f, events) = local_fixture().expect("strict local fixtures");
    let path = |var: &str| PathBuf::from(std::env::var_os(var).expect(var));
    let dir = path("SLFORGE_INPROCESS_DIR");
    // SAFETY: this test is explicitly opted in against matching trusted local
    // assemblies and the installed nethost. No server/listener is started.
    let host = unsafe {
        Host::start(
            &path("SLFORGE_NETHOST"),
            &dir.join("SLForge.InProcess.dll"),
            &dir.join("SLForge.InProcess.runtimeconfig.json"),
            None,
            None,
        )
    }
    .unwrap();
    let cases = path("SLFORGE_MEDKIT_ACTIVATION_CASES");
    let load_case = |id: &str| host.command(1, cases.join(id).to_str().unwrap());
    // It catches NotSupportedException, not arbitrary failure.
    load_case("medkit-expects-unavailable").unwrap();
    host.command(2, "medkit-expects-unavailable").unwrap();
    production::attach(f.server.plugin_events(), &host).unwrap();
    assert!(f.server.plugin_events().active_medkit_policy().is_none());

    let count = |op: &str| {
        host.cost_snapshot()
            .iter()
            .filter(|row| row.operation == op)
            .map(|row| row.calls)
            .sum::<u64>()
    };
    let segment = path("SLFORGE_PRE_MEDKIT_DAMAGE_CASE");
    // The local runner verifies this unrebuilt assembly before the test.
    host.command(1, segment.to_str().unwrap()).unwrap();
    let damaged_before = hp(&f);
    let (outcome, amount) = f.session.deal_damage(
        PATIENT,
        DamageHandler::universal(1., translation::UNKNOWN),
        None,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
    );
    assert_eq!(
        outcome,
        Outcome::Damaged {
            health: 5.,
            hume_shield: 0.
        }
    );
    assert_eq!(amount, 5.);
    assert_eq!(hp(&f), damaged_before - 5.);
    assert_eq!(count("damage_patch"), 3);

    fn stock(f: &mut Fixture, events: &Journal, expect_heal: bool) {
        prepare(f, 20., events);
        let serial = give(f, item::MEDKIT);
        use_one(f, serial, item::MEDKIT, events);
        assert!(events.lock().unwrap().completed[0].custom.is_none());
        assert_eq!(hp(f), if expect_heal { 85. } else { 20. });
        assert_eq!(
            events.lock().unwrap().heals,
            if expect_heal { vec![65.] } else { vec![] }
        );
    }
    stock(&mut f, &events, true);
    assert_eq!(count("medkit_activation"), 0);

    // Registration followed by a failing activation must not strand the lease.
    assert!(load_case("medkit-failed-load").is_err());
    assert!(f.server.plugin_events().active_medkit_policy().is_none());
    load_case("medkit-suppress").unwrap();
    assert!(load_case("medkit-conflict").is_err());
    let mut rust_plugins = Plugins::default();
    assert_eq!(
        rust_plugins.load(&mut game(&mut f), Second),
        Err(Error::Conflict)
    );
    stock(&mut f, &events, false);
    stock(&mut f, &events, true);
    assert_eq!(count("medkit_activation"), 2);

    host.command(3, "medkit-suppress").unwrap();
    stock(&mut f, &events, false);
    assert_eq!(count("medkit_activation"), 3);
    host.command(2, "medkit-suppress").unwrap();
    assert!(f.server.plugin_events().active_medkit_policy().is_none());
    stock(&mut f, &events, true);
    assert_eq!(count("medkit_activation"), 3);

    for (index, id) in ["medkit-invalid", "medkit-throw"].into_iter().enumerate() {
        load_case(id).unwrap();
        stock(&mut f, &events, true);
        host.command(2, id).unwrap();
        assert_eq!(count("medkit_activation"), 4 + index as u64);
    }

    // The old plugin is still loaded and its own gameplay patch still executes.
    let hp_before = hp(&f);
    let (_, amount) = f.session.deal_damage(
        PATIENT,
        DamageHandler::universal(1., translation::UNKNOWN),
        None,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
    );
    assert_eq!(amount, 5.);
    assert_eq!(hp(&f), hp_before - 5.);
    assert_eq!(count("damage_patch"), 6);
    load_case("medkit-suppress").unwrap();
    host.shutdown().unwrap();
    assert!(f.server.plugin_events().active_medkit_policy().is_none());
    assert!(f.server.plugin_events().active_damage_patches().is_none());
    stock(&mut f, &events, true);
    println!(
        "MEDKIT_CORECLR PASS legacy_damage_calls=6 policy_calls=5 unavailable_and_stale_vanilla=1"
    );
}
