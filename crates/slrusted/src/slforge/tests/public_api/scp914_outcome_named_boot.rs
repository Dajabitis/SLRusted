//! Installed named/greenfield fixture for committed stock SCP-914 item outcomes.
//!
//! Uses the real stock SCP-914 station, control colliders, recipe table, cycle timing gates,
//! inventory insertion order, Session world-event FIFO and the typed SDK2 CoreCLR witness.
//! No production code, wire slot, flag or Greenfield route is added here.
use super::scp914_outcome_fixture::{StockStation, install_stock_station};
use super::*;
use sl_config::slforge::ManagedBackend;
use sl_game::geometry::sqr_distance;
use sl_game::pickups::PickupView;
use sl_game::scp914::{interact, knob, mode};
use sl_game::session::SessionConfig;
use sl_mapgen::pickups::{PickupSource, SpawnedPickup};
use sl_plugin_api::{
    Scp914CycleCompleted, Scp914ItemOutcome, Scp914ItemOutput, Scp914ItemSetting, Scp914ItemSource,
    SubscriptionId,
};
use std::sync::Mutex;

const WITNESS: &str = "witness.local.scp914-outcome";
const OP: &str = "scp914_item_outcome";
const ROTATION: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

fn render_setting(setting: Scp914ItemSetting) -> u8 {
    match setting {
        Scp914ItemSetting::Rough => 0,
        Scp914ItemSetting::Coarse => 1,
        Scp914ItemSetting::OneToOne => 2,
        Scp914ItemSetting::Fine => 3,
        Scp914ItemSetting::VeryFine => 4,
        _ => panic!("unrepresentable SCP-914 setting"),
    }
}

fn position_bits(position: Option<[f32; 3]>) -> String {
    position.map_or_else(
        || "-".to_owned(),
        |p| {
            format!(
                "{:08x}:{:08x}:{:08x}",
                p[0].to_bits(),
                p[1].to_bits(),
                p[2].to_bits()
            )
        },
    )
}

fn optional_u16(value: Option<u16>) -> String {
    value.map_or_else(|| "-".to_owned(), |v| v.to_string())
}

// Must stay byte-identical to Scp914OutcomeWitness.Body in
// slforge/tests/Scp914OutcomeWitness/Scp914OutcomeWitness.cs.
fn render(outcome: &Scp914ItemOutcome) -> String {
    let source = match outcome.source() {
        Scp914ItemSource::WorldPickup {
            item_type,
            serial,
            net_id,
        } => format!("WorldPickup,{item_type},{serial},{net_id},-"),
        Scp914ItemSource::InventoryItem {
            item_type,
            serial,
            was_held,
        } => format!(
            "InventoryItem,{item_type},{serial},-,{}",
            u8::from(was_held)
        ),
        _ => panic!("unrepresentable SCP-914 source"),
    };
    let mut body = format!(
        "{}\t{}\t{}\t{}",
        outcome.scene(),
        render_setting(outcome.setting()),
        source,
        outcome.outputs().len()
    );
    for output in outcome.outputs() {
        let row = match *output {
            Scp914ItemOutput::WorldPickup {
                item_type,
                serial,
                net_id,
                position,
                ammo_rounds,
                ..
            } => format!(
                "WorldPickup,{item_type},{serial},{net_id},{},{},-",
                position_bits(position),
                optional_u16(ammo_rounds)
            ),
            Scp914ItemOutput::InventoryItem {
                item_type, serial, ..
            } => format!("InventoryItem,{item_type},{serial},-,-,-,-"),
            Scp914ItemOutput::ReserveAmmo {
                item_type, rounds, ..
            } => format!("ReserveAmmo,{item_type},-,-,-,-,{rounds}"),
            _ => panic!("unrepresentable SCP-914 output"),
        };
        body.push('\t');
        body.push_str(&row);
    }
    body
}

struct Trace {
    native: Arc<Mutex<Vec<Scp914ItemOutcome>>>,
    order: Arc<Mutex<Vec<String>>>,
    log: PathBuf,
    lines: Vec<String>,
    total_native: usize,
    total_rows: usize,
    total_costs: u64,
    delivers: bool,
}

impl Trace {
    fn new(case: &str, log: PathBuf, delivers: bool) -> Self {
        let lines = match case {
            "named" | "named-idle" | "green" | "green-idle" | "green-off" => {
                vec!["enable".to_owned()]
            }
            "named-off" => vec!["enable".to_owned(), "off".to_owned()],
            _ => panic!("unknown SCP-914 outcome case: {case}"),
        };
        Self {
            native: Arc::default(),
            order: Arc::default(),
            log,
            lines,
            total_native: 0,
            total_rows: 0,
            total_costs: 0,
            delivers,
        }
    }

    fn subscribe(&self, f: &mut Harness) -> [SubscriptionId; 2] {
        let native = self.native.clone();
        let order = self.order.clone();
        let outcome = f
            .server
            .plugin_events()
            .subscribe::<Scp914ItemOutcome>(move |value| {
                native.lock().unwrap().push((*value).clone());
                order.lock().unwrap().push("item_outcome".to_owned());
            })
            .unwrap();
        let order = self.order.clone();
        let cycle = f
            .server
            .plugin_events()
            .subscribe::<Scp914CycleCompleted>(move |value| {
                order
                    .lock()
                    .unwrap()
                    .push(format!("cycle_completed;{};{}", value.setting, value.mode));
            })
            .unwrap();
        [outcome, cycle]
    }

    fn read_log(&self) -> Vec<String> {
        std::fs::read_to_string(&self.log)
            .expect("actual managed SCP-914 outcome witness log")
            .lines()
            .map(str::to_owned)
            .collect()
    }

    fn assert_log(&self, label: &str) {
        assert_eq!(self.read_log(), self.lines, "{label}: managed witness log");
    }

    fn take_native(&self) -> Vec<Scp914ItemOutcome> {
        std::mem::take(&mut *self.native.lock().unwrap())
    }

    fn take_order(&self) -> Vec<String> {
        std::mem::take(&mut *self.order.lock().unwrap())
    }

    fn take_route_cost(
        f: &mut Harness,
        label: &str,
        expected_calls: u64,
        allow_charge: bool,
    ) -> u64 {
        let mut observed = 0u64;
        let mut seen = false;
        for row in f.runtime.take_cost_snapshot() {
            if row.operation != OP {
                continue;
            }
            assert!(allow_charge, "{label}: unexpected SCP-914 outcome charge");
            assert!(!seen, "{label}: duplicate SCP-914 outcome cost rows");
            assert_eq!(
                row.plugin_id, WITNESS,
                "{label}: wrong plugin generation charged"
            );
            assert_eq!(
                (row.rejections, row.dropped_records),
                (0, 0),
                "{label}: lost route cost"
            );
            assert_eq!(row.calls, expected_calls, "{label}: route cost cardinality");
            seen = true;
            observed = row.calls;
        }
        if expected_calls > 0 {
            assert!(seen, "{label}: missing SCP-914 outcome charge");
        } else {
            assert!(!seen, "{label}: unexpected SCP-914 outcome charge");
        }
        observed
    }

    fn assert_no_route_cost(&mut self, f: &mut Harness, label: &str) {
        let _ = Self::take_route_cost(f, label, 0, false);
    }

    fn assert_silent_before_drain(&mut self, f: &mut Harness, label: &str) {
        assert!(
            self.native.lock().unwrap().is_empty(),
            "{label}: native outcome dispatched before owner drain"
        );
        assert!(
            self.order.lock().unwrap().is_empty(),
            "{label}: FIFO event dispatched before owner drain"
        );
        self.assert_log(label);
        self.assert_no_route_cost(f, label);
    }

    fn check_committed_phase(
        &mut self,
        f: &mut Harness,
        label: &str,
        expected: &[Scp914ItemOutcome],
        setting: u8,
        mode_value: u8,
    ) {
        self.assert_silent_before_drain(f, label);
        f.tick(0.0);
        let native = self.take_native();
        assert_eq!(
            native.as_slice(),
            expected,
            "{label}: native outcome payload/order"
        );
        let mut order: Vec<String> = expected.iter().map(|_| "item_outcome".to_owned()).collect();
        order.push(format!("cycle_completed;{setting};{mode_value}"));
        assert_eq!(
            self.take_order(),
            order,
            "{label}: item outcomes must precede cycle completion"
        );
        let expected_charges = if self.delivers {
            expected.len() as u64
        } else {
            0
        };
        let calls = Self::take_route_cost(f, label, expected_charges, self.delivers);
        self.total_costs += calls;
        // The managed witness deliberately formats on its owner queue, after the native callback.
        self.assert_log(label);
        if self.delivers && !expected.is_empty() {
            assert!(
                f.runtime.has_pending_work(),
                "{label}: delivered outcome did not queue owner work"
            );
        }
        drain_outcome_owner(f);
        if self.delivers {
            for outcome in expected {
                self.lines.push(format!("typed;{}", render(outcome)));
            }
            self.total_rows += expected.len();
        }
        self.assert_log(label);
        assert!(
            !f.runtime.has_pending_work(),
            "{label}: owner work remained after drain"
        );
        // Owner re-drain must not replay the native outcome, managed row or cost.
        f.tick(0.0);
        drain_outcome_owner(f);
        assert!(
            self.take_native().is_empty(),
            "{label}: outcome replayed on redrain"
        );
        assert!(
            self.take_order().is_empty(),
            "{label}: FIFO event replayed on redrain"
        );
        self.assert_log(label);
        self.assert_no_route_cost(f, label);
        self.total_native += expected.len();
        for outcome in expected {
            println!("SCP914_OUTCOME_NATIVE {label} {}", render(outcome));
        }
        println!(
            "SCP914_OUTCOME_PHASE {label} native={} rows={} costs={calls}",
            expected.len(),
            if self.delivers { expected.len() } else { 0 }
        );
    }

    fn check_native_only_phase(
        &mut self,
        f: &mut Harness,
        label: &str,
        expected: &[Scp914ItemOutcome],
        setting: u8,
        mode_value: u8,
    ) {
        self.assert_silent_before_drain(f, label);
        f.tick(0.0);
        let native = self.take_native();
        assert_eq!(native.as_slice(), expected, "{label}: native payload/order");
        let mut order: Vec<String> = expected.iter().map(|_| "item_outcome".to_owned()).collect();
        order.push(format!("cycle_completed;{setting};{mode_value}"));
        assert_eq!(self.take_order(), order, "{label}: FIFO order");
        self.assert_no_route_cost(f, label);
        self.assert_log(label);
        assert!(
            !f.runtime.has_pending_work(),
            "{label}: unloaded/stopped host queued owner work"
        );
        if !f.runtime.shutdown {
            drain_outcome_owner(f);
        }
        self.assert_log(label);
        self.assert_no_route_cost(f, label);
        f.tick(0.0);
        assert!(
            self.take_native().is_empty(),
            "{label}: native outcome replayed on redrain"
        );
        assert!(
            self.take_order().is_empty(),
            "{label}: FIFO event replayed on redrain"
        );
        self.total_native += expected.len();
        for outcome in expected {
            println!("SCP914_OUTCOME_NATIVE {label} {}", render(outcome));
        }
        println!(
            "SCP914_OUTCOME_PHASE {label} native={} rows=0 costs=0",
            expected.len()
        );
    }
}

/// Use the actual runtime's command-phase pump, not the Named text
/// command: Greenfield deliberately does not expose a manual drain command.
fn drain_outcome_owner(f: &mut Harness) {
    for _ in 0..32 {
        if !f.runtime.has_pending_work() {
            return;
        }
        f.runtime.drain_owner_work_in_command_phase(
            &mut f.session,
            &mut f.world,
            &mut f.doors,
            &mut f.server,
            &f.players,
            f.now,
        );
    }
    panic!("SCP-914 outcome owner queue did not converge");
}

fn view_by_id(f: &Harness, net_id: u32) -> PickupView {
    f.session
        .pickup_views(&f.world)
        .into_iter()
        .find(|view| view.net_id == net_id)
        .unwrap_or_else(|| panic!("missing pickup {net_id}"))
}

fn non_unrelated_views(f: &Harness, unrelated: u32) -> Vec<PickupView> {
    f.session
        .pickup_views(&f.world)
        .into_iter()
        .filter(|view| view.net_id != unrelated)
        .collect()
}

fn press(f: &mut Harness, station: &StockStation, control: u8) -> bool {
    let point = if control == interact::CHANGE_MODE {
        station.knob
    } else {
        station.key
    };
    assert!(f.session.teleport(PLAYER, point, &mut f.server, f.now));
    f.session.interact_scp914(
        PLAYER,
        station.station_id,
        control,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
    )
}

fn advance(f: &mut Harness, dt: f64) {
    let frames = (dt * 120.0).ceil() as u32;
    assert!(
        (1..10_000).contains(&frames),
        "unexpected SCP-914 advance {dt}"
    );
    let frame = dt / f64::from(frames);
    for _ in 0..frames {
        f.now += frame;
        f.doors.update(&mut f.world, frame as f32);
        f.session.update_scp914(
            &f.players,
            &mut f.world,
            &mut f.server,
            &mut f.doors,
            f.now,
            frame,
        );
    }
}

fn set_mode(f: &mut Harness, mode_value: u8) {
    f.session.reload_gameplay_config(SessionConfig {
        scp914_mode: mode_value,
        late_join_time: 60.0,
        ..Default::default()
    });
}

fn turn_to(f: &mut Harness, station: &StockStation, setting: &mut u8, target: u8) {
    let mut steps = 0usize;
    while *setting != target {
        assert!(
            press(f, station, interact::CHANGE_MODE),
            "knob interaction at {setting} must be accepted"
        );
        *setting = (*setting + 1) % knob::COUNT;
        advance(f, station.config.knob_change_cooldown + 0.05);
        steps += 1;
        assert!(
            steps <= usize::from(knob::COUNT),
            "knob cycle did not reach {target}"
        );
    }
    // Flush knob transitions before activation so the observed batch only carries cycle facts.
    f.tick(0.0);
}

fn begin_cycle(f: &mut Harness, station: &StockStation, to_intake: bool) {
    assert!(
        press(f, station, interact::ACTIVATE),
        "activation must be accepted"
    );
    // A second accepted interaction during the cycle cooldown starts no second cycle.
    assert!(
        press(f, station, interact::ACTIVATE),
        "duplicate activation interaction must still be in range"
    );
    if to_intake {
        assert!(
            f.session
                .teleport(PLAYER, station.pose.intake_position, &mut f.server, f.now)
        );
    }
    advance(f, station.config.item_upgrade_time - 0.05);
}

fn reach_commit(f: &mut Harness, station: &StockStation) {
    advance(f, 0.10); // item_upgrade_time - 0.05 -> item_upgrade_time + 0.05
}

fn finish_cycle(f: &mut Harness, station: &StockStation) {
    let after = station.config.item_upgrade_time + 0.05;
    let done = station.config.total_sequence_time + 0.25;
    assert!(done > after);
    advance(f, done - after);
}

fn reset_inputs(f: &mut Harness, unrelated: u32, trace: &mut Trace, label: &str) {
    f.session.inventories_mut().unwrap().clear(
        PLAYER,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
    );
    let ids: Vec<u32> = f
        .session
        .pickup_views(&f.world)
        .into_iter()
        .map(|view| view.net_id)
        .filter(|id| *id != unrelated)
        .collect();
    for id in ids {
        assert!(
            f.session
                .plugin_destroy_pickup(id, &mut f.world, &mut f.server, f.now),
            "{label}: could not destroy SCP-914 test pickup {id}"
        );
    }
    f.tick(0.0);
    drain_outcome_owner(f);
    assert!(
        trace.take_native().is_empty(),
        "{label}: reset emitted an outcome"
    );
    assert!(
        trace.take_order().is_empty(),
        "{label}: reset emitted a FIFO event"
    );
    trace.assert_log(label);
    trace.assert_no_route_cost(f, label);
}

fn stage_scp2176_commit(
    f: &mut Harness,
    station: &StockStation,
    unrelated: u32,
    scene: u64,
    label: &str,
) -> Scp914ItemOutcome {
    let source = f
        .session
        .plugin_spawn_pickup(
            item::SCP2176,
            station.pose.intake_position,
            ROTATION,
            &mut f.world,
            &mut f.server,
            f.now,
        )
        .expect("spawn SCP-2176");
    let source_view = view_by_id(f, source);
    assert_eq!(source_view.item_type, item::SCP2176);
    begin_cycle(f, station, false);
    reach_commit(f, station);
    assert!(
        f.world.get(source).is_none(),
        "{label}: SCP-2176 source was not consumed"
    );
    let mut views = non_unrelated_views(f, unrelated);
    assert_eq!(
        views.len(),
        12,
        "{label}: OneToOne must commit twelve coin pickups"
    );
    assert!(
        views
            .iter()
            .all(|view| view.item_type == item::COIN && !view.locked && view.saved_ammo.is_none()),
        "{label}: unexpected SCP-2176 OneToOne result"
    );
    assert!(
        views
            .iter()
            .all(|view| sqr_distance(view.position, station.pose.output_position) < 0.01),
        "{label}: output pickup outside the output chamber"
    );
    views.sort_by_key(|view| view.serial);
    assert!(
        views.windows(2).all(|pair| pair[0].serial < pair[1].serial),
        "{label}: committed coin serials must be unique"
    );
    let outputs = views
        .iter()
        .map(|view| Scp914ItemOutput::WorldPickup {
            item_type: view.item_type,
            serial: view.serial,
            net_id: view.net_id,
            position: Some(view.position),
            ammo_rounds: None,
        })
        .collect();
    Scp914ItemOutcome::new(
        scene,
        Scp914ItemSetting::OneToOne,
        Scp914ItemSource::WorldPickup {
            item_type: item::SCP2176,
            serial: source_view.serial,
            net_id: source,
        },
        outputs,
    )
}

#[test]
#[ignore = "requires exact host/SDK products, staged Scp914OutcomeWitness and pinned PB1 data; no sockets"]
fn installed_scp914_item_outcome_controls() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let case = std::env::var("SLFORGE_SCP914_OUTCOME_CASE").expect("explicit SCP-914 outcome case");
    let (backend, entry, delivers, expected_gate) = match case.as_str() {
        "named" => (ManagedBackend::Named, "Scp914OutcomeWitness", true, None),
        "named-idle" => (
            ManagedBackend::Named,
            "Scp914OutcomeIdleWitness",
            false,
            None,
        ),
        "named-off" => (
            ManagedBackend::Named,
            "Scp914OutcomeOffWitness",
            false,
            None,
        ),
        "green" => (
            ManagedBackend::Greenfield,
            "Scp914OutcomeWitness",
            true,
            Some("1"),
        ),
        "green-idle" => (
            ManagedBackend::Greenfield,
            "Scp914OutcomeIdleWitness",
            false,
            Some("1"),
        ),
        "green-off" => (
            ManagedBackend::Greenfield,
            "Scp914OutcomeWitness",
            false,
            None,
        ),
        _ => panic!("unknown SCP-914 outcome case: {case}"),
    };
    let named_active = delivers && backend == ManagedBackend::Named;
    let green_active = delivers && backend == ManagedBackend::Greenfield;
    assert_eq!(
        std::env::var_os("SLFORGE_PRIVATE_SCP914_ITEM_OUTCOME").as_deref(),
        expected_gate.map(std::ffi::OsStr::new),
        "SCP-914 native/managed gate or OFF scope"
    );
    let log = PathBuf::from(
        std::env::var_os("SLFORGE_SCP914_OUTCOME_LOG").expect("fresh absolute witness log path"),
    );
    assert!(
        log.is_absolute() && !log.exists() && log.parent().unwrap().is_dir(),
        "a fresh absolute witness log in an existing directory is required"
    );
    let data =
        PathBuf::from(std::env::var_os("SLRUSTED_TEST_DATA").expect("pinned PB1 fixture root"));
    assert!(
        data.is_dir(),
        "pinned PB1 fixture root missing: {}",
        data.display()
    );
    super::cassie_radio_installed_case::assert_manifest(WITNESS, "Scp914OutcomeWitness.dll", entry);

    let (mut f, unrelated) = Harness::with_managed_backend_and_mode(
        false,
        backend,
        SessionConfig {
            scp914_mode: mode::DROPPED_AND_HELD,
            late_join_time: 60.0,
            ..Default::default()
        },
    );
    match backend {
        ManagedBackend::Named => {
            assert!(f.runtime.host.as_ref().is_some_and(|host| host.is_active()));
            assert!(f.runtime.greenfield.is_none());
        }
        ManagedBackend::Greenfield => {
            assert!(
                f.runtime.greenfield.is_some(),
                "installed Greenfield, not Named fallback"
            );
            assert!(f.runtime.host.is_none());
        }
    }
    let mut trace = Trace::new(&case, log, delivers);
    trace.assert_log("startup");
    let subscriptions = trace.subscribe(&mut f);
    let original_pos = f
        .world
        .get(unrelated)
        .expect("ordinary map pickup")
        .position;
    let station = install_stock_station(
        &mut f,
        original_pos,
        &[
            item::FLASHLIGHT,
            item::SCP2176,
            item::COIN,
            item::ADRENALINE,
            item::AMMO_9,
        ],
    );
    assert!(station.config.door_close_time < station.config.item_upgrade_time);
    assert!(station.config.item_upgrade_time > 0.05);
    assert!(station.config.item_upgrade_time + 0.1 < station.config.door_open_time);
    assert!(station.config.door_open_time < station.config.total_sequence_time);
    f.connect();
    f.session.set_role(
        PLAYER,
        role::CLASS_D,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
        &mut rand::thread_rng(),
    );
    f.tick(0.01);
    reset_inputs(&mut f, unrelated, &mut trace, "setup");
    assert_eq!(
        f.world
            .get(unrelated)
            .expect("unrelated pickup kept")
            .position,
        original_pos
    );
    let scene = f.session.world_id();
    let intake = station.pose.intake_position;
    let output_pos = station.pose.output_position;
    let mut setting = knob::ROUGH;

    // 1. Empty cycle: cycle completion is a different route from any item outcome.
    set_mode(&mut f, mode::DROPPED_AND_INVENTORY);
    turn_to(&mut f, &station, &mut setting, knob::ROUGH);
    begin_cycle(&mut f, &station, false);
    trace.assert_silent_before_drain(&mut f, "empty-cycle-before-upgrade");
    reach_commit(&mut f, &station);
    trace.check_committed_phase(
        &mut f,
        "empty-cycle",
        &[],
        knob::ROUGH,
        mode::DROPPED_AND_INVENTORY,
    );
    finish_cycle(&mut f, &station);
    reset_inputs(&mut f, unrelated, &mut trace, "empty-cycle-cleanup");

    // 2. Held firearm at Fine: ReserveAmmo, spilled WorldPickup, InventoryItem, in order.
    set_mode(&mut f, mode::DROPPED_AND_HELD);
    turn_to(&mut f, &station, &mut setting, knob::FINE);
    let gun = f
        .session
        .inventories_mut()
        .unwrap()
        .give(
            PLAYER,
            item::GUN_FSP9,
            1,
            &f.players,
            &mut f.world,
            &mut f.server,
            f.now,
        )
        .expect("stock GUN_FSP9");
    let limit = {
        let inv = f.session.inventories_mut().unwrap();
        let limit = inv.ammo_limit(PLAYER, item::AMMO_9);
        assert!(
            limit > 1,
            "fixture needs a stock reserve ammo limit above one"
        );
        inv.give(
            PLAYER,
            item::AMMO_9,
            limit - 1,
            &f.players,
            &mut f.world,
            &mut f.server,
            f.now,
        )
        .expect("reserve ammo grant");
        limit
    };
    assert_eq!(
        f.session.on_select_item(
            PLAYER,
            &gun.to_le_bytes(),
            &f.players,
            &mut f.world,
            &mut f.server,
            f.now,
        ),
        Some((gun, item::GUN_FSP9))
    );
    let (loaded_before, reserve_before) = {
        let inv = f.session.inventories().unwrap();
        let firearm = inv.firearms.get(gun).expect("live source FSP9");
        assert_eq!(inv.firearms.reserve_ammo_type(gun), Some(item::AMMO_9));
        let rounds = firearm.magazine_ammo() + firearm.chambered();
        assert!(rounds > 1, "stock held input needs more than one 9mm round");
        let reserve = inv.reserve_ammo(PLAYER, item::AMMO_9);
        assert_eq!(reserve, limit - 1);
        (rounds, reserve)
    };
    begin_cycle(&mut f, &station, true);
    {
        let inv = f.session.inventories().unwrap();
        assert!(
            inv.contains_serial(gun),
            "held firearm changed before the upgrade gate"
        );
        let firearm = inv.firearms.get(gun).expect("source firearm before commit");
        assert_eq!(firearm.magazine_ammo() + firearm.chambered(), loaded_before);
        assert_eq!(inv.reserve_ammo(PLAYER, item::AMMO_9), reserve_before);
    }
    trace.assert_silent_before_drain(&mut f, "held-firearm-before-upgrade");
    reach_commit(&mut f, &station);
    {
        let inv = f.session.inventories().unwrap();
        assert!(!inv.contains_serial(gun), "source firearm was not consumed");
        assert_eq!(
            inv.reserve_ammo(PLAYER, item::AMMO_9),
            limit,
            "reserve fill must collect exactly one round"
        );
    }
    let new_gun = f
        .session
        .inventories()
        .unwrap()
        .items(PLAYER)
        .into_iter()
        .find_map(|(serial, item_type)| (item_type == item::GUN_CROSSVEC).then_some(serial))
        .expect("converted GUN_CROSSVEC in inventory");
    let spilled = non_unrelated_views(&f, unrelated);
    assert_eq!(spilled.len(), 1, "one spilled ammo pickup expected");
    let spilled = spilled[0];
    assert_eq!(spilled.item_type, item::AMMO_9);
    let dropped = spilled
        .saved_ammo
        .expect("spilled ammo pickup must carry its saved rounds");
    assert!(
        dropped > 0,
        "spilled ammo stack must contain the remaining rounds"
    );
    assert!(sqr_distance(spilled.position, output_pos) < 0.01);
    let (loaded_after, reserve_after) = {
        let inv = f.session.inventories().unwrap();
        let firearm = inv.firearms.get(new_gun).expect("live converted Crossvec");
        assert_eq!(inv.firearms.reserve_ammo_type(new_gun), Some(item::AMMO_9));
        (
            firearm.magazine_ammo() + firearm.chambered(),
            inv.reserve_ammo(PLAYER, item::AMMO_9),
        )
    };
    assert_eq!(
        loaded_after, 0,
        "SCP-914 result is empty; it does not mint stored rounds"
    );
    assert_eq!(reserve_after - reserve_before, 1, "exact collected 9mm");
    assert_eq!(
        loaded_before + i32::from(reserve_before),
        loaded_after + i32::from(reserve_after) + i32::from(dropped),
        "same-ammo FSP9 → Crossvec must conserve all rounds for this held recipe",
    );
    println!(
        "SCP914_STOCK_HELD_AMMO loaded_before={loaded_before} reserve_before={reserve_before} loaded_after={loaded_after} reserve_after={reserve_after} spill={dropped}"
    );
    let held_expected = Scp914ItemOutcome::new(
        scene,
        Scp914ItemSetting::Fine,
        Scp914ItemSource::InventoryItem {
            item_type: item::GUN_FSP9,
            serial: gun,
            was_held: true,
        },
        vec![
            Scp914ItemOutput::ReserveAmmo {
                item_type: item::AMMO_9,
                rounds: 1,
            },
            Scp914ItemOutput::WorldPickup {
                item_type: item::AMMO_9,
                serial: spilled.serial,
                net_id: spilled.net_id,
                position: Some(spilled.position),
                ammo_rounds: Some(dropped),
            },
            Scp914ItemOutput::InventoryItem {
                item_type: item::GUN_CROSSVEC,
                serial: new_gun,
            },
        ],
    );
    trace.check_committed_phase(
        &mut f,
        "held-firearm-fine",
        &[held_expected],
        knob::FINE,
        mode::DROPPED_AND_HELD,
    );
    finish_cycle(&mut f, &station);
    reset_inputs(&mut f, unrelated, &mut trace, "held-firearm-cleanup");

    // 3. World SCP-2176 at OneToOne: twelve ordered coin rows; locked neighbor skipped.
    set_mode(&mut f, mode::DROPPED);
    turn_to(&mut f, &station, &mut setting, knob::ONE_TO_ONE);
    let source = f
        .session
        .plugin_spawn_pickup(
            item::SCP2176,
            intake,
            ROTATION,
            &mut f.world,
            &mut f.server,
            f.now,
        )
        .expect("spawn world SCP-2176");
    let source_serial = view_by_id(&f, source).serial;
    let locked = f
        .session
        .place_pickup(
            &SpawnedPickup {
                item_type: item::FLASHLIGHT,
                position: intake,
                rotation: ROTATION,
                weight: Some(1.0),
                locked: true,
                source: PickupSource::Spawnpoint("scp914-outcome-locked".into()),
                deferred: None,
            },
            &mut f.world,
            &mut f.server,
            f.now,
        )
        .expect("locked neighbor pickup");
    begin_cycle(&mut f, &station, false);
    trace.assert_silent_before_drain(&mut f, "world-scp2176-before-upgrade");
    reach_commit(&mut f, &station);
    let locked_view = view_by_id(&f, locked);
    assert_eq!(locked_view.item_type, item::FLASHLIGHT);
    assert!(locked_view.locked);
    assert_eq!(
        locked_view.position, intake,
        "locked pickup must stay where it started"
    );
    assert!(
        f.world.get(source).is_none(),
        "SCP-2176 source was not consumed"
    );
    let mut coins = non_unrelated_views(&f, unrelated);
    coins.retain(|view| view.net_id != locked);
    assert_eq!(coins.len(), 12, "OneToOne must commit twelve coin pickups");
    assert!(
        coins
            .iter()
            .all(|view| view.item_type == item::COIN && !view.locked && view.saved_ammo.is_none())
    );
    assert!(
        coins
            .iter()
            .all(|view| sqr_distance(view.position, output_pos) < 0.01)
    );
    coins.sort_by_key(|view| view.serial);
    assert!(
        coins.windows(2).all(|pair| pair[0].serial < pair[1].serial),
        "real committed coin serials must be unique"
    );
    let outputs = coins
        .iter()
        .map(|view| Scp914ItemOutput::WorldPickup {
            item_type: view.item_type,
            serial: view.serial,
            net_id: view.net_id,
            position: Some(view.position),
            ammo_rounds: None,
        })
        .collect();
    let potato_expected = Scp914ItemOutcome::new(
        scene,
        Scp914ItemSetting::OneToOne,
        Scp914ItemSource::WorldPickup {
            item_type: item::SCP2176,
            serial: source_serial,
            net_id: source,
        },
        outputs,
    );
    trace.check_committed_phase(
        &mut f,
        "world-scp2176-one-to-one",
        &[potato_expected],
        knob::ONE_TO_ONE,
        mode::DROPPED,
    );
    finish_cycle(&mut f, &station);
    reset_inputs(&mut f, unrelated, &mut trace, "world-scp2176-cleanup");

    // 4. Retained world flashlight at OneToOne (empty player inventory).
    set_mode(&mut f, mode::DROPPED_AND_INVENTORY);
    turn_to(&mut f, &station, &mut setting, knob::ONE_TO_ONE);
    let flash = f
        .session
        .plugin_spawn_pickup(
            item::FLASHLIGHT,
            intake,
            ROTATION,
            &mut f.world,
            &mut f.server,
            f.now,
        )
        .expect("spawn world flashlight");
    let flash_before = view_by_id(&f, flash);
    begin_cycle(&mut f, &station, true);
    trace.assert_silent_before_drain(&mut f, "retained-flashlight-before-upgrade");
    reach_commit(&mut f, &station);
    let flash_after = view_by_id(&f, flash);
    assert_eq!(flash_after.item_type, item::FLASHLIGHT);
    assert_eq!(flash_after.serial, flash_before.serial);
    assert!(
        sqr_distance(flash_after.position, output_pos) < 0.01,
        "retained pickup must move to the output chamber"
    );
    assert!(
        sqr_distance(flash_after.position, flash_before.position) > 0.0,
        "retained pickup must actually move"
    );
    let retained_expected = Scp914ItemOutcome::new(
        scene,
        Scp914ItemSetting::OneToOne,
        Scp914ItemSource::WorldPickup {
            item_type: item::FLASHLIGHT,
            serial: flash_before.serial,
            net_id: flash,
        },
        vec![Scp914ItemOutput::WorldPickup {
            item_type: item::FLASHLIGHT,
            serial: flash_before.serial,
            net_id: flash,
            position: Some(flash_after.position),
            ammo_rounds: None,
        }],
    );
    trace.check_committed_phase(
        &mut f,
        "retained-flashlight",
        &[retained_expected],
        knob::ONE_TO_ONE,
        mode::DROPPED_AND_INVENTORY,
    );
    finish_cycle(&mut f, &station);
    reset_inputs(&mut f, unrelated, &mut trace, "retained-flashlight-cleanup");

    // 5. Inventory SCP-1344 at OneToOne: carried result then overflow world pickup.
    set_mode(&mut f, mode::DROPPED_AND_INVENTORY);
    turn_to(&mut f, &station, &mut setting, knob::ONE_TO_ONE);
    let source1344 = f
        .session
        .inventories_mut()
        .unwrap()
        .give(
            PLAYER,
            item::SCP1344,
            1,
            &f.players,
            &mut f.world,
            &mut f.server,
            f.now,
        )
        .expect("stock SCP-1344");
    while f
        .session
        .inventories_mut()
        .unwrap()
        .give(
            PLAYER,
            item::COIN,
            1,
            &f.players,
            &mut f.world,
            &mut f.server,
            f.now,
        )
        .is_some()
    {}
    assert_ne!(
        f.session
            .inventories()
            .unwrap()
            .current(PLAYER)
            .map(|(serial, _)| serial),
        Some(source1344),
        "source SCP-1344 must not be held"
    );
    begin_cycle(&mut f, &station, true);
    trace.assert_silent_before_drain(&mut f, "inventory-overflow-before-upgrade");
    reach_commit(&mut f, &station);
    let flash_serial = {
        let inv = f.session.inventories().unwrap();
        assert!(
            !inv.contains_serial(source1344),
            "SCP-1344 source was not consumed"
        );
        inv.items(PLAYER)
            .into_iter()
            .find_map(|(serial, item_type)| (item_type == item::GRENADE_FLASH).then_some(serial))
            .expect("GRENADE_FLASH inventory result")
    };
    let overflow_views = non_unrelated_views(&f, unrelated);
    assert_eq!(overflow_views.len(), 1, "one overflow pickup expected");
    let overflow = overflow_views[0];
    assert_eq!(overflow.item_type, item::ADRENALINE);
    assert!(sqr_distance(overflow.position, output_pos) < 0.01);
    let overflow_expected = Scp914ItemOutcome::new(
        scene,
        Scp914ItemSetting::OneToOne,
        Scp914ItemSource::InventoryItem {
            item_type: item::SCP1344,
            serial: source1344,
            was_held: false,
        },
        vec![
            Scp914ItemOutput::InventoryItem {
                item_type: item::GRENADE_FLASH,
                serial: flash_serial,
            },
            Scp914ItemOutput::WorldPickup {
                item_type: item::ADRENALINE,
                serial: overflow.serial,
                net_id: overflow.net_id,
                position: Some(overflow.position),
                ammo_rounds: None,
            },
        ],
    );
    trace.check_committed_phase(
        &mut f,
        "inventory-scp1344-overflow",
        &[overflow_expected],
        knob::ONE_TO_ONE,
        mode::DROPPED_AND_INVENTORY,
    );
    finish_cycle(&mut f, &station);
    reset_inputs(&mut f, unrelated, &mut trace, "inventory-overflow-cleanup");

    // 6. Rough consumes two identical carried jars: two separate zero-output outcomes.
    set_mode(&mut f, mode::DROPPED_AND_INVENTORY);
    turn_to(&mut f, &station, &mut setting, knob::ROUGH);
    let first_jar = f
        .session
        .inventories_mut()
        .unwrap()
        .give(
            PLAYER,
            item::SCP244A,
            1,
            &f.players,
            &mut f.world,
            &mut f.server,
            f.now,
        )
        .expect("first SCP-244-A jar");
    let second_jar = f
        .session
        .inventories_mut()
        .unwrap()
        .give(
            PLAYER,
            item::SCP244A,
            1,
            &f.players,
            &mut f.world,
            &mut f.server,
            f.now,
        )
        .expect("second SCP-244-A jar");
    assert_ne!(first_jar, second_jar);
    begin_cycle(&mut f, &station, true);
    trace.assert_silent_before_drain(&mut f, "consumed-jars-before-upgrade");
    reach_commit(&mut f, &station);
    {
        let inv = f.session.inventories().unwrap();
        assert!(!inv.contains_serial(first_jar) && !inv.contains_serial(second_jar));
    }
    assert!(
        non_unrelated_views(&f, unrelated).is_empty(),
        "Rough jars must not create world results"
    );
    let jars_expected = [
        Scp914ItemOutcome::new(
            scene,
            Scp914ItemSetting::Rough,
            Scp914ItemSource::InventoryItem {
                item_type: item::SCP244A,
                serial: first_jar,
                was_held: false,
            },
            vec![],
        ),
        Scp914ItemOutcome::new(
            scene,
            Scp914ItemSetting::Rough,
            Scp914ItemSource::InventoryItem {
                item_type: item::SCP244A,
                serial: second_jar,
                was_held: false,
            },
            vec![],
        ),
    ];
    trace.check_committed_phase(
        &mut f,
        "rough-consumes-two-jars",
        &jars_expected,
        knob::ROUGH,
        mode::DROPPED_AND_INVENTORY,
    );
    finish_cycle(&mut f, &station);
    reset_inputs(&mut f, unrelated, &mut trace, "consumed-jars-cleanup");

    // Common final setting/mode for the stale/unload/post-stop controls.
    set_mode(&mut f, mode::DROPPED);
    turn_to(&mut f, &station, &mut setting, knob::ONE_TO_ONE);

    if named_active {
        // 7. The Named reload control is deliberately not applied to Greenfield.
        let stale_expected = stage_scp2176_commit(&mut f, &station, unrelated, scene, "stale");
        trace.assert_silent_before_drain(&mut f, "stale-committed-before-drain");
        f.tick(0.0);
        let stale_native = trace.take_native();
        assert_eq!(stale_native, vec![stale_expected], "stale native outcome");
        assert_eq!(
            trace.take_order(),
            vec![
                "item_outcome".to_owned(),
                format!("cycle_completed;{};{}", knob::ONE_TO_ONE, mode::DROPPED),
            ],
            "stale FIFO order"
        );
        trace.total_native += 1;
        trace.total_costs += Trace::take_route_cost(&mut f, "stale-dispatch", 1, true);
        trace.assert_log("stale-before-reload");
        assert!(
            f.runtime.has_pending_work(),
            "stale dispatched outcome should queue old-generation work"
        );
        f.host("slforge reload witness.local.scp914-outcome");
        trace.lines.push("disable".into());
        trace.lines.push("enable".into());
        trace.assert_log("stale-after-reload");
        assert!(
            !f.runtime.has_pending_work(),
            "reload must cancel retired generation work"
        );
        drain_outcome_owner(&mut f);
        trace.assert_log("stale-after-drain");
        trace.assert_no_route_cost(&mut f, "stale-after-reload");
        finish_cycle(&mut f, &station);
        reset_inputs(&mut f, unrelated, &mut trace, "stale-cleanup");

        let fresh_expected = stage_scp2176_commit(&mut f, &station, unrelated, scene, "reloaded");
        trace.assert_silent_before_drain(&mut f, "reloaded-before-drain");
        trace.check_committed_phase(
            &mut f,
            "reloaded-fresh",
            &[fresh_expected],
            knob::ONE_TO_ONE,
            mode::DROPPED,
        );
        finish_cycle(&mut f, &station);
        reset_inputs(&mut f, unrelated, &mut trace, "reloaded-cleanup");

        // 8. Unloaded generation: real committed native outcome without a managed subscriber.
        f.host("slforge unload witness.local.scp914-outcome");
        trace.lines.push("disable".into());
        trace.assert_log("unloaded");
        let unloaded_expected =
            stage_scp2176_commit(&mut f, &station, unrelated, scene, "unloaded");
        trace.check_native_only_phase(
            &mut f,
            "unloaded-native-only",
            &[unloaded_expected],
            knob::ONE_TO_ONE,
            mode::DROPPED,
        );
        finish_cycle(&mut f, &station);
        reset_inputs(&mut f, unrelated, &mut trace, "unloaded-cleanup");
    }

    // Greenfield has no Named reload/unload console controls. Prove retirement on
    // the real owner instead: deliver one stock fact into its queue, stop before
    // owner work can run, then verify the separately committed native-only fact.
    if green_active {
        let expected =
            stage_scp2176_commit(&mut f, &station, unrelated, scene, "green-stop-staged");
        trace.assert_silent_before_drain(&mut f, "green-stop-before-event");
        f.tick(0.0);
        assert_eq!(trace.take_native(), [expected]);
        assert_eq!(
            trace.take_order(),
            [
                "item_outcome".to_owned(),
                format!("cycle_completed;{};{}", knob::ONE_TO_ONE, mode::DROPPED),
            ]
        );
        trace.total_native += 1;
        trace.total_costs += Trace::take_route_cost(&mut f, "green-stop-staged-event", 1, true);
        trace.assert_log("green-stop-pending-managed");
        assert!(
            f.runtime.has_pending_work(),
            "green owner must have posted undispatched SDK2 work"
        );
        f.runtime.shutdown_with_bus(f.server.plugin_events());
        assert!(
            !f.runtime.has_pending_work(),
            "retired Greenfield owner retains deferred work"
        );
        trace.lines.push("disable".into());
        trace.assert_log("green-stop-old-work-dropped");
        finish_cycle(&mut f, &station);
        reset_inputs(&mut f, unrelated, &mut trace, "green-stop-cleanup");
    } else {
        f.runtime.shutdown_with_bus(f.server.plugin_events());
    }
    // Host shutdown: native observation continues, managed delivery and costs do not.
    assert!(f.runtime.shutdown && f.runtime.host.is_none() && f.runtime.greenfield.is_none());
    if !delivers {
        trace.lines.push("disable".into());
    }
    trace.assert_log("stopped");
    let stopped_expected = stage_scp2176_commit(&mut f, &station, unrelated, scene, "stopped");
    trace.check_native_only_phase(
        &mut f,
        "post-stop-native-only",
        &[stopped_expected],
        knob::ONE_TO_ONE,
        mode::DROPPED,
    );
    finish_cycle(&mut f, &station);

    for subscription in subscriptions {
        assert!(f.server.plugin_events().unsubscribe(subscription));
    }
    assert_eq!(
        f.world
            .get(unrelated)
            .expect("unrelated pickup kept")
            .position,
        original_pos
    );
    if named_active {
        assert_eq!(
            trace.total_rows, 7,
            "unexpected active Named managed row count"
        );
        assert_eq!(
            trace.total_costs, 8,
            "unexpected active charge count (the cancelled stale dispatch is still charged)"
        );
        assert_eq!(
            trace.total_native, 10,
            "unexpected active native outcome count"
        );
    } else if green_active {
        assert_eq!(
            trace.total_rows, 6,
            "six committed cases drained before retirement"
        );
        assert_eq!(
            trace.total_costs, 7,
            "includes the pending call charged before retirement"
        );
        assert_eq!(
            trace.total_native, 8,
            "stock phases, queued-before-stop and post-stop"
        );
    } else {
        assert_eq!(
            trace.total_rows, 0,
            "{case}: idle/off must not deliver typed rows"
        );
        assert_eq!(
            trace.total_costs, 0,
            "{case}: idle/off must not charge the route"
        );
        assert_eq!(
            trace.total_native, 7,
            "{case}: native outcomes must still exist"
        );
    }
    println!(
        "SCP914_OUTCOME_COSTS case={case} native={} rows={} charges={}",
        trace.total_native, trace.total_rows, trace.total_costs
    );
    println!(
        "SCP914_OUTCOME_INSTALLED case={case} native={}",
        trace.total_native
    );
}
