//! Installed Named/Greenfield fixture for distinct Micro-HID overcharge (#72) and wind-down (#73)
//! transitions through ordinary stock Session mechanics; no synthetic events or sockets.
use super::*;
use mirror_proto::NetworkWriter;
use sl_config::slforge::ManagedBackend;
use sl_game::firearms::write_autosync;
use sl_game::microhid::{self, input, phase};
use sl_plugin_api::{MicroHidExploded, MicroHidWindDown, PlayerDied, RoleChangeCompleted};

const WITNESS: &str = "witness.local.microhid-named";
const SECOND: ConnectionId = 2;
const THIRD: ConnectionId = 3;
type NativeTrace = Arc<Mutex<Vec<String>>>;

#[derive(Debug, PartialEq, Eq)]
enum LethalStep {
    Died(u64),
    SpectatorRole(u64),
    ExplosionFact(u64),
}

fn read_log(path: &Path) -> Vec<String> {
    std::fs::read_to_string(path)
        .expect("actual C# witness trace")
        .lines()
        .map(str::to_owned)
        .collect()
}

fn take_route_costs(f: &mut Harness) -> Vec<(String, u64)> {
    let mut rows = f
        .runtime
        .take_cost_snapshot()
        .into_iter()
        .filter(|row| {
            matches!(
                row.operation.as_str(),
                "microhid_exploded" | "microhid_wind_down"
            )
        })
        .map(|row| {
            assert_eq!(row.plugin_id, WITNESS);
            assert_eq!((row.rejections, row.dropped_records), (0, 0));
            (row.operation, row.calls)
        })
        .collect::<Vec<_>>();
    rows.sort();
    rows
}

struct Trace {
    native: NativeTrace,
    log: PathBuf,
    log_rows: Vec<String>,
    consumed: usize,
    deliver: bool,
    retired: bool,
}

impl Trace {
    fn check(
        &mut self,
        f: &mut Harness,
        phase: &str,
        expected_native: &[String],
        costs: &[(&str, u64)],
    ) {
        let actual = self.native.lock().unwrap().clone();
        assert_eq!(actual, expected_native, "{phase}: native event rows");
        let start = self.consumed;
        assert!(start <= expected_native.len());
        if self.deliver && !self.retired {
            for row in &expected_native[start..] {
                self.log_rows.push(format!("typed;{row}"));
            }
        }
        self.consumed = expected_native.len();
        assert_eq!(read_log(&self.log), self.log_rows, "{phase}: managed trace");
        let got = take_route_costs(f);
        let want = if self.deliver && !self.retired {
            costs
                .iter()
                .map(|(operation, calls)| ((*operation).to_owned(), *calls))
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        assert_eq!(got, want, "{phase}: route costs");
        println!("MICROHID_NAMED_PHASE {phase}");
        for row in &actual[start..] {
            println!("MICROHID_NAMED_NATIVE {row}");
        }
        for (operation, calls) in &got {
            println!("MICROHID_NAMED_COST {phase} {operation} {calls}");
        }
    }

    fn retire(&mut self, f: &mut Harness) {
        f.runtime.shutdown_with_bus(f.server.plugin_events());
        assert!(f.runtime.shutdown && f.runtime.host.is_none() && f.runtime.greenfield.is_none());
        self.retired = true;
        self.log_rows.push("disable".into());
        assert_eq!(read_log(&self.log), self.log_rows, "retire: managed trace");
        assert!(take_route_costs(f).is_empty(), "retire: route charged");
        println!("MICROHID_NAMED_PHASE retired");
    }
}

fn assign_role(f: &mut Harness, conn: ConnectionId, id: i8) {
    f.session.set_role(
        conn,
        id,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
        &mut rand::thread_rng(),
    );
    let role = f.session.role(conn).expect("role state");
    assert_eq!(role.role, id);
    assert!(role.is_alive());
}

fn give(f: &mut Harness, conn: ConnectionId, kind: i32) -> u16 {
    f.session
        .plugin_give_item(
            conn,
            kind,
            0,
            &f.players,
            &mut f.world,
            &mut f.server,
            f.now,
        )
        .expect("stock item")
}

fn select(f: &mut Harness, conn: ConnectionId, serial: u16) -> (u16, i32) {
    let payload = serial.to_le_bytes();
    f.session
        .on_select_item(
            conn,
            &payload,
            &f.players,
            &mut f.world,
            &mut f.server,
            f.now,
        )
        .expect("stock item selection")
}

fn autosync(serial: u16, input_sync: u8, flags: u8) -> Vec<u8> {
    let mut w = NetworkWriter::new();
    write_autosync(&mut w, serial, item::MICRO_HID, &[input_sync, flags]);
    w.into_bytes()
}

fn press(f: &mut Harness, conn: ConnectionId, serial: u16, input_sync: u8, flags: u8) {
    assert!(
        f.session
            .on_autosync(conn, &autosync(serial, input_sync, flags), f.now)
    );
}

fn hid_state(f: &Harness, serial: u16) -> (u8, f32, f32, bool, u8) {
    let inst = f
        .session
        .inventories()
        .expect("inventories")
        .microhids
        .get(serial)
        .expect("live MicroHID instance");
    (
        inst.phase,
        inst.windup,
        inst.energy,
        inst.broken,
        inst.input,
    )
}

fn hid_phase(f: &Harness, serial: u16) -> u8 {
    hid_state(f, serial).0
}

fn hid_windup(f: &Harness, serial: u16) -> f32 {
    hid_state(f, serial).1
}

fn hid_input(f: &Harness, serial: u16) -> u8 {
    hid_state(f, serial).4
}

fn hid_broken(f: &Harness, serial: u16) -> bool {
    hid_state(f, serial).3
}

fn ticks(f: &mut Harness, count: usize) {
    for _ in 0..count {
        f.tick(0.05);
    }
}

fn wait_phase(f: &mut Harness, serial: u16, want: u8, limit: usize) -> usize {
    for count in 1..=limit {
        f.tick(0.05);
        if hid_phase(f, serial) == want {
            return count;
        }
    }
    panic!("MicroHID serial {serial} did not reach phase {want}");
}

fn wait_broken(f: &mut Harness, serial: u16, limit: usize) -> usize {
    for count in 1..=limit {
        f.tick(0.05);
        if hid_broken(f, serial) {
            return count;
        }
    }
    panic!("MicroHID serial {serial} did not break");
}

#[test]
#[ignore = "requires exact Named/Greenfield Host, SDK2 witness and pinned PB1 game data"]
fn installed_named_microhid_explosion_and_winddown_are_distinct() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let case = std::env::var("SLFORGE_MICROHID_NAMED_CASE").expect("explicit stock item case");
    let (backend, deliver, install_active, requested) = match case.as_str() {
        "active" => (ManagedBackend::Named, true, true, false),
        "idle" => (ManagedBackend::Named, false, false, false),
        "green" => (ManagedBackend::Greenfield, true, true, true),
        "green-idle" => (ManagedBackend::Greenfield, false, false, true),
        "green-off" => (ManagedBackend::Greenfield, false, true, false),
        _ => panic!("unknown MicroHID case {case}"),
    };
    assert_eq!(
        std::env::var_os("SLFORGE_PRIVATE_STOCK_ITEM_POST").as_deref(),
        requested.then_some(std::ffi::OsStr::new("1")),
        "only live enabled Greenfield may request full 616",
    );
    let log = PathBuf::from(
        std::env::var_os("SLFORGE_MICROHID_NAMED_LOG").expect("fresh absolute managed log"),
    );
    assert!(log.is_absolute() && log.parent().unwrap().is_dir() && !log.exists());
    let root = PathBuf::from(std::env::var_os("SLFORGE_PUBLIC_API_FIXTURE").expect("exact fixture"));
    assert!(root.is_absolute() && root.is_dir());
    let package = root.join("plugins").join(WITNESS);
    let manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(package.join("plugin.json")).unwrap()).unwrap();
    assert_eq!(manifest["id"].as_str(), Some(WITNESS));
    assert_eq!(manifest["apiVersion"].as_u64(), Some(2));
    assert_eq!(manifest["entryAssembly"].as_str(), Some("MicroHidNamedWitness.dll"));
    assert_eq!(
        manifest["entryType"].as_str(),
        Some(if install_active { "MicroHidNamedProbe" } else { "MicroHidNamedIdleProbe" }),
    );
    assert!(package.join("MicroHidNamedWitness.dll").is_file(), "missing exact SDK2 witness");
    let (mut f, _) = Harness::with_managed_backend(false, backend);
    assert_eq!(f.runtime.host.is_some(), backend == ManagedBackend::Named);
    assert_eq!(f.runtime.greenfield.is_some(), backend == ManagedBackend::Greenfield);
    let mut trace = Trace {
        native: Default::default(),
        log,
        log_rows: vec!["enable".into()],
        consumed: 0,
        deliver,
        retired: false,
    };
    assert_eq!(read_log(&trace.log), ["enable"]);
    // The common Harness registers only Medkit drops. Use the actual PB1 HID pickup
    // so the lethal inventory assertion is not satisfied by a missing catalog entry.
    let data = PathBuf::from(std::env::var_os("SLRUSTED_TEST_DATA").expect("pinned PB1 root"));
    let items: serde_json::Value =
        serde_json::from_slice(&std::fs::read(data.join("world/items.json")).unwrap()).unwrap();
    let hid_item = items["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|it| it["item_type"].as_i64() == Some(i64::from(item::MICRO_HID)))
        .expect("PB1 MicroHID item");
    let pickup_asset = hid_item["pickup"]["asset_id"].as_u64().unwrap();
    assert_eq!(
        pickup_asset, 2_974_277_164,
        "exact PB1 MicroHidPickup asset"
    );
    let templates = sl_proto::Templates::load(&f.schema, &data.join("world/identities.json"))
        .expect("PB1 pickup templates");
    f.session.add_pickup_template(
        item::MICRO_HID,
        templates.prefabs[&(pickup_asset as u32)].clone(),
        hid_item["fields"]["_weight"]
            .as_f64()
            .map(|value| value as f32),
    );

    let lethal_order = Arc::new(Mutex::new(Vec::<LethalStep>::new()));
    let record = lethal_order.clone();
    let watch_died = f
        .server
        .plugin_events()
        .subscribe::<PlayerDied>(move |event| {
            if event.connection_id == THIRD {
                assert_eq!(event.attacker, Some(THIRD), "stock overcharge self-damage");
                assert_eq!(event.kind_tag, 12, "MicroHid damage handler tag");
                assert_eq!(event.damage, microhid::MicroHids::explosion_player_damage());
                record
                    .lock()
                    .unwrap()
                    .push(LethalStep::Died(event.player_incarnation));
            }
        })
        .unwrap();
    let record = lethal_order.clone();
    let watch_spectator = f
        .server
        .plugin_events()
        .subscribe::<RoleChangeCompleted>(move |event| {
            if event.connection_id == THIRD && event.change_reason == "death" {
                assert_eq!(
                    (event.previous_role, event.new_role),
                    (role::CLASS_D, role::SPECTATOR)
                );
                record
                    .lock()
                    .unwrap()
                    .push(LethalStep::SpectatorRole(event.player_incarnation));
            }
        })
        .unwrap();
    let record = trace.native.clone();
    let record_lethal = lethal_order.clone();
    let watch_exploded = f
        .server
        .plugin_events()
        .subscribe::<MicroHidExploded>(move |value| {
            if value.connection_id == THIRD {
                record_lethal
                    .lock()
                    .unwrap()
                    .push(LethalStep::ExplosionFact(value.player_incarnation));
            }
            record.lock().unwrap().push(format!(
                "72;{};{};{};{};{}",
                value.connection_id,
                value.net_id,
                value.player_id,
                value.player_incarnation,
                value.serial
            ));
        })
        .unwrap();
    let record = trace.native.clone();
    let watch_winddown = f
        .server
        .plugin_events()
        .subscribe::<MicroHidWindDown>(move |value| {
            record.lock().unwrap().push(format!(
                "73;{};{};{};{};{};{}",
                value.connection_id,
                value.net_id,
                value.player_id,
                value.player_incarnation,
                value.serial,
                value.readiness.to_bits()
            ));
        })
        .unwrap();

    f.connect();
    f.connect_at(SECOND);
    f.connect_at(THIRD);
    // Stock SCP-049-2 has more than the 125 overcharge self-damage, so the same real
    // cycle continues with the HID owned by the same player instead of dying and dropping.
    assign_role(&mut f, PLAYER, role::SCP_049_2);
    assign_role(&mut f, SECOND, role::SCP_049_2);
    assign_role(&mut f, THIRD, role::CLASS_D);
    let player_handle = f.players.get(PLAYER).expect("player handle");
    let player_inc = f.session.plugin_player_incarnation(PLAYER);
    assert!(player_handle.net_id > 0 && player_handle.player_id != 0 && player_inc > 0);
    let actor_player = format!(
        "{PLAYER};{};{};{player_inc}",
        player_handle.net_id, player_handle.player_id
    );
    let input_sync = f
        .session
        .inventories()
        .expect("inventories")
        .microhids
        .template
        .as_ref()
        .expect("pinned stock MicroHID template")
        .input_sync;
    let serial = give(&mut f, PLAYER, item::MICRO_HID);
    assert_eq!(select(&mut f, PLAYER, serial), (serial, item::MICRO_HID));
    assert_eq!(f.session.inventory_current(PLAYER), serial);
    let stock_health = f.session.health(PLAYER).expect("living stock holder");
    assert!(stock_health.max_health > microhid::MicroHids::explosion_player_damage());
    assert_eq!(stock_health.health, stock_health.max_health);
    let mut expected = Vec::<String>::new();
    f.tick(0.0);
    trace.check(&mut f, "setup-prime-no-fact", &expected, &[]);

    // 1. Release during charge winding-up: regular CycleController transition into WindingDown.
    press(&mut f, PLAYER, serial, input_sync, input::SECONDARY);
    let started = wait_phase(&mut f, serial, phase::WINDING_UP, 120);
    assert!(
        (30..=32).contains(&started),
        "1.5 s idle cooldown gate: {started}"
    );
    trace.check(&mut f, "winding-up-no-fact", &expected, &[]);
    ticks(&mut f, 60);
    assert_eq!(hid_phase(&f, serial), phase::WINDING_UP);
    let held = hid_windup(&f, serial);
    assert!(
        (0.42..0.44).contains(&held),
        "charge wind-up progress {held}"
    );
    trace.check(&mut f, "winding-up-held-no-fact", &expected, &[]);
    let before_forged = hid_state(&f, serial);
    press(&mut f, SECOND, serial, input_sync, 0);
    assert_eq!(
        hid_state(&f, serial),
        before_forged,
        "non-owner release ignored"
    );
    trace.check(&mut f, "forged-release-ignored-no-fact", &expected, &[]);
    press(&mut f, PLAYER, serial, input_sync, 0);
    assert_eq!(hid_input(&f, serial), 0);
    f.tick(0.05);
    assert_eq!(hid_phase(&f, serial), phase::WINDING_DOWN);
    let released = hid_windup(&f, serial);
    assert!(
        (0.43..0.45).contains(&released),
        "released wind-up progress {released}"
    );
    expected.push(format!("73;{actor_player};{serial};{}", released.to_bits()));
    trace.check(
        &mut f,
        "released-winding-up-winds-down-once",
        &expected,
        &[("microhid_wind_down", 1)],
    );
    f.tick(0.0);
    trace.check(&mut f, "same-tick-no-duplicate", &expected, &[]);
    press(&mut f, PLAYER, serial, input_sync, 0);
    ticks(&mut f, 3);
    trace.check(
        &mut f,
        "repeated-release-winding-down-quiet",
        &expected,
        &[],
    );
    wait_phase(&mut f, serial, phase::STANDBY, 120);
    trace.check(&mut f, "release-wind-down-standby-quiet", &expected, &[]);

    // 2. Disconnect/reconnect control: disconnect destroys the carried HID cycle before any
    //    pending Micro-HID world event exists, so no completion/wind-down fact is fabricated.
    //    The reused connection is first made a valid selected replacement actor (role, new
    //    HID given and selected) before the old serial and fresh-incarnation facts are tested.
    let old_handle = f.players.get(THIRD).expect("old handle");
    let old_inc = f.session.plugin_player_incarnation(THIRD);
    let old_actor = format!(
        "{THIRD};{};{};{old_inc}",
        old_handle.net_id, old_handle.player_id
    );
    let stale_serial = give(&mut f, THIRD, item::MICRO_HID);
    assert_eq!(
        select(&mut f, THIRD, stale_serial),
        (stale_serial, item::MICRO_HID)
    );
    press(&mut f, THIRD, stale_serial, input_sync, input::PRIMARY);
    let stale_started = wait_phase(&mut f, stale_serial, phase::WINDING_UP, 120);
    assert!((30..=32).contains(&stale_started));
    ticks(&mut f, 20);
    assert_eq!(hid_phase(&f, stale_serial), phase::WINDING_UP);
    assert!(hid_windup(&f, stale_serial) > 0.0);
    trace.check(
        &mut f,
        "stale-pre-disconnect-winding-up-quiet",
        &expected,
        &[],
    );
    f.session.on_disconnected(THIRD, Some(old_handle.net_id));
    f.players
        .on_disconnected(&mut f.world, &mut f.server, THIRD, f.now);
    f.server.on_disconnected(THIRD);
    f.runtime.note_player_removed(THIRD);
    assert!(
        f.session
            .inventories()
            .unwrap()
            .microhids
            .get(stale_serial)
            .is_none(),
        "stock disconnect destroys the carried HID cycle before any event is queued"
    );
    ticks(&mut f, 80);
    trace.check(
        &mut f,
        "stale-disconnect-destroys-carried-hid-no-fact",
        &expected,
        &[],
    );
    let rejoined = f.connect_at(THIRD);
    assert_ne!(rejoined.player_incarnation, old_inc);
    assert!(
        f.session
            .inventories()
            .unwrap()
            .microhids
            .get(stale_serial)
            .is_none()
    );
    assign_role(&mut f, THIRD, role::CLASS_D);
    let new_handle = f.players.get(THIRD).expect("fresh handle");
    let new_inc = f.session.plugin_player_incarnation(THIRD);
    assert_ne!(new_inc, old_inc);
    assert_ne!(new_handle.net_id, old_handle.net_id);
    assert_eq!(new_handle.net_id, rejoined.net_id);
    let actor_third = format!(
        "{THIRD};{};{};{new_inc}",
        new_handle.net_id, new_handle.player_id
    );
    let live_serial = give(&mut f, THIRD, item::MICRO_HID);
    assert_ne!(live_serial, stale_serial);
    assert_eq!(
        select(&mut f, THIRD, live_serial),
        (live_serial, item::MICRO_HID)
    );
    assert_eq!(f.session.inventory_current(THIRD), live_serial);
    let selected_before_old = hid_state(&f, live_serial);
    assert_eq!(selected_before_old.0, phase::STANDBY);
    assert_eq!(selected_before_old.4, 0);
    // A nonzero press would alter the replacement's input if incorrectly retargeted.
    press(&mut f, THIRD, stale_serial, input_sync, input::PRIMARY);
    assert_eq!(
        hid_state(&f, live_serial),
        selected_before_old,
        "old serial input must not touch the validly selected replacement HID"
    );
    ticks(&mut f, 2);
    assert_eq!(f.session.role(THIRD).unwrap().role, role::CLASS_D);
    assert_eq!(f.session.inventory_current(THIRD), live_serial);
    assert_eq!(hid_state(&f, live_serial), selected_before_old);
    trace.check(
        &mut f,
        "replacement-selected-old-serial-ignored",
        &expected,
        &[],
    );
    press(&mut f, THIRD, live_serial, input_sync, input::PRIMARY);
    wait_phase(&mut f, live_serial, phase::WINDING_UP, 120);
    ticks(&mut f, 20);
    let third_held = hid_windup(&f, live_serial);
    assert!(
        (0.32..0.34).contains(&third_held),
        "primary wind-up progress {third_held}"
    );
    press(&mut f, THIRD, live_serial, input_sync, 0);
    f.tick(0.05);
    assert_eq!(hid_phase(&f, live_serial), phase::WINDING_DOWN);
    let third_released = hid_windup(&f, live_serial);
    assert!((0.34..0.37).contains(&third_released));
    expected.push(format!(
        "73;{actor_third};{live_serial};{}",
        third_released.to_bits()
    ));
    trace.check(
        &mut f,
        "replacement-fresh-incarnation-winds-down-once",
        &expected,
        &[("microhid_wind_down", 1)],
    );
    wait_phase(&mut f, live_serial, phase::STANDBY, 120);
    trace.check(
        &mut f,
        "replacement-fresh-incarnation-standby-quiet",
        &expected,
        &[],
    );
    assert!(!expected.iter().any(|row| row.contains(old_actor.as_str())));

    // 3. Actual queued world event before disposal/replacement: a stock human (Class-D)
    //    holder overcharges. `microhid_explode` queues PendingWorldEvent::MicroHidExploded
    //    before the 125 self-damage kills the owner; death disposes the carried HID and the
    //    role commit touches incarnation before the same-tick drain. The native row is built
    //    from that replacement spectator incarnation at drain time, exactly once, and the
    //    destroyed HID cannot emit a later wind-down.
    let before_lethal = hid_state(&f, live_serial);
    assert_eq!(before_lethal.0, phase::STANDBY);
    assert!(!before_lethal.3);
    assert_eq!(before_lethal.4, 0);
    assert!(lethal_order.lock().unwrap().is_empty());
    let third_health = f.session.health(THIRD).expect("living stock Class-D");
    assert!(
        third_health.health > 0.0
            && third_health.health < microhid::MicroHids::explosion_player_damage()
    );
    assert_eq!(third_health.hume_shield, 0.0);
    press(&mut f, THIRD, live_serial, input_sync, input::SECONDARY);
    let lethal_start = wait_phase(&mut f, live_serial, phase::WINDING_UP, 120);
    assert!(
        (30..=32).contains(&lethal_start),
        "lethal charge idle cooldown gate: {lethal_start}"
    );
    trace.check(&mut f, "lethal-charge-winding-up-no-fact", &expected, &[]);
    let mut lethal_windup_ticks = 0;
    while hid_phase(&f, live_serial) == phase::WINDING_UP {
        f.tick(0.05);
        lethal_windup_ticks += 1;
        assert!(
            lethal_windup_ticks <= 160,
            "lethal charge wind-up must complete in 7 s"
        );
    }
    assert_eq!(hid_phase(&f, live_serial), phase::WOUND_UP_SUSTAIN);
    assert_eq!(hid_windup(&f, live_serial), 1.0);
    assert!(
        (138..=143).contains(&lethal_windup_ticks),
        "lethal charge wind-up ticks {lethal_windup_ticks}"
    );
    trace.check(
        &mut f,
        "lethal-charge-wound-up-sustain-no-fact",
        &expected,
        &[],
    );
    let mut lethal_sustain_ticks = 0;
    loop {
        f.tick(0.05);
        lethal_sustain_ticks += 1;
        assert!(
            lethal_sustain_ticks <= 175,
            "lethal charge sustain must explode at 8 s"
        );
        if f.session.role(THIRD).expect("role state").role == role::SPECTATOR {
            break;
        }
        assert_eq!(
            f.session.role(THIRD).expect("role state").role,
            role::CLASS_D
        );
        assert!(
            f.session
                .inventories()
                .expect("inventories")
                .microhids
                .get(live_serial)
                .is_some(),
            "HID remains live until lethal overcharge commits"
        );
    }
    assert!(
        (158..=163).contains(&lethal_sustain_ticks),
        "lethal charge sustain ticks {lethal_sustain_ticks}"
    );
    assert!(
        f.session
            .inventories()
            .expect("inventories")
            .microhids
            .get(live_serial)
            .is_none(),
        "lethal overcharge death disposed the carried HID before drain"
    );
    assert!(
        !f.session
            .inventory_items(THIRD)
            .iter()
            .any(|(s, _)| *s == live_serial)
    );
    assert!(
        f.session
            .pickup_views(&f.world)
            .iter()
            .all(|pickup| pickup.serial != live_serial),
        "current SLRusted active-HID release guard plus spectator loadout leaves no pickup",
    );
    assert_ne!(f.session.inventory_current(THIRD), live_serial);
    assert!(
        f.session.health(THIRD).is_none(),
        "spectator has no living health stat"
    );
    let third_after_death_inc = f.session.plugin_player_incarnation(THIRD);
    assert_ne!(
        third_after_death_inc, new_inc,
        "death role commit touched incarnation before event drain"
    );
    assert_eq!(
        *lethal_order.lock().unwrap(),
        [
            LethalStep::Died(new_inc),
            LethalStep::SpectatorRole(third_after_death_inc),
            LethalStep::ExplosionFact(third_after_death_inc),
        ],
        "stock self-death, spectator role commit and queued #72 drain are distinct ordered facts",
    );
    println!(
        "MICROHID_STOCK_LETHAL_ORDER died_life={new_inc} spectator_life={third_after_death_inc}"
    );
    let third_after_handle = f
        .players
        .get(THIRD)
        .expect("connected handle survives death");
    assert_eq!(third_after_handle.net_id, new_handle.net_id);
    assert_eq!(third_after_handle.player_id, new_handle.player_id);
    let actor_third_after_death = format!(
        "{THIRD};{};{};{third_after_death_inc}",
        third_after_handle.net_id, third_after_handle.player_id
    );
    expected.push(format!("72;{actor_third_after_death};{live_serial}"));
    trace.check(
        &mut f,
        "lethal-overcharge-queues-before-disposal-drains-replacement-identity",
        &expected,
        &[("microhid_exploded", 1)],
    );
    ticks(&mut f, 1);
    trace.check(
        &mut f,
        "destroyed-hid-no-wind-down-after-lethal-overcharge",
        &expected,
        &[],
    );
    assert_eq!(lethal_order.lock().unwrap().len(), 3);

    // 4. Charge overcharge: 7 s wind-up, 8 s sustain, one explosion, then the broken weapon
    //    leaves the sustain phase on the next owner update and reports full readiness once.
    let before_explosion = hid_state(&f, serial);
    assert_eq!(before_explosion.0, phase::STANDBY);
    assert!(!before_explosion.3);
    assert!(
        before_explosion.2 > 0.5,
        "surviving charge energy {}",
        before_explosion.2
    );
    let health_before = f.session.health(PLAYER).expect("living holder").health;
    press(&mut f, PLAYER, serial, input_sync, input::SECONDARY);
    let charge_start = wait_phase(&mut f, serial, phase::WINDING_UP, 120);
    assert_eq!(
        charge_start, 1,
        "idle cooldown had elapsed while standing by"
    );
    trace.check(&mut f, "charge-winding-up-no-fact", &expected, &[]);
    let mut windup_ticks = 0;
    while hid_phase(&f, serial) == phase::WINDING_UP {
        f.tick(0.05);
        windup_ticks += 1;
        assert!(windup_ticks <= 160, "charge wind-up must complete in 7 s");
    }
    assert_eq!(hid_phase(&f, serial), phase::WOUND_UP_SUSTAIN);
    assert_eq!(hid_windup(&f, serial), 1.0);
    assert!(
        (138..=143).contains(&windup_ticks),
        "charge wind-up ticks {windup_ticks}"
    );
    trace.check(&mut f, "charge-wound-up-sustain-no-fact", &expected, &[]);
    let sustain_start = hid_state(&f, serial);
    let sustain_ticks = wait_broken(&mut f, serial, 175);
    assert!(
        (158..=163).contains(&sustain_ticks),
        "charge sustain ticks {sustain_ticks}"
    );
    let exploded_state = hid_state(&f, serial);
    assert_eq!(exploded_state.0, phase::WOUND_UP_SUSTAIN);
    assert!(exploded_state.3, "overcharge breaks the HID");
    let energy_loss = sustain_start.2 - exploded_state.2;
    assert!(
        (0.25..=0.40).contains(&energy_loss),
        "explosion energy penalty plus sustain drain: {energy_loss}"
    );
    let health_after = f.session.health(PLAYER).expect("surviving holder");
    assert_eq!(
        health_after.health,
        health_before - microhid::MicroHids::explosion_player_damage()
    );
    assert!(health_after.health > 0.0);
    assert_eq!(f.session.role(PLAYER).unwrap().role, role::SCP_049_2);
    expected.push(format!("72;{actor_player};{serial}"));
    trace.check(
        &mut f,
        "overcharge-explodes-once-owner-survives",
        &expected,
        &[("microhid_exploded", 1)],
    );
    f.tick(0.05);
    let forced = hid_state(&f, serial);
    assert_eq!(forced.0, phase::WINDING_DOWN);
    assert_eq!(forced.1, 1.0);
    expected.push(format!("73;{actor_player};{serial};{}", 1.0f32.to_bits()));
    trace.check(
        &mut f,
        "broken-cycle-winds-down-once-with-full-readiness",
        &expected,
        &[("microhid_wind_down", 1)],
    );
    press(&mut f, PLAYER, serial, input_sync, 0);
    f.tick(0.0);
    ticks(&mut f, 3);
    trace.check(&mut f, "post-explosion-wind-down-no-repeat", &expected, &[]);
    wait_phase(&mut f, serial, phase::STANDBY, 160);
    trace.check(&mut f, "post-explosion-standby-quiet", &expected, &[]);
    let broken_standby = hid_state(&f, serial);
    assert!(broken_standby.3 && broken_standby.0 == phase::STANDBY && broken_standby.1 == 0.0);
    ticks(&mut f, 10);
    trace.check(&mut f, "broken-standby-idle-no-duplicate", &expected, &[]);

    // 5. Retire the selected host; the same stock Session still publishes both native facts.
    trace.retire(&mut f);
    let second_handle = f.players.get(SECOND).expect("second handle");
    let second_inc = f.session.plugin_player_incarnation(SECOND);
    let actor_second = format!(
        "{SECOND};{};{};{second_inc}",
        second_handle.net_id, second_handle.player_id
    );
    let post_serial = give(&mut f, SECOND, item::MICRO_HID);
    assert_eq!(
        select(&mut f, SECOND, post_serial),
        (post_serial, item::MICRO_HID)
    );
    press(&mut f, SECOND, post_serial, input_sync, input::SECONDARY);
    let post_started = wait_phase(&mut f, post_serial, phase::WINDING_UP, 120);
    assert!((30..=32).contains(&post_started));
    ticks(&mut f, 31);
    let post_held = hid_windup(&f, post_serial);
    assert!(
        (0.21..0.24).contains(&post_held),
        "post-stop wind-up progress {post_held}"
    );
    press(&mut f, SECOND, post_serial, input_sync, 0);
    f.tick(0.05);
    assert_eq!(hid_phase(&f, post_serial), phase::WINDING_DOWN);
    let post_released = hid_windup(&f, post_serial);
    assert!((0.22..0.25).contains(&post_released));
    expected.push(format!(
        "73;{actor_second};{post_serial};{}",
        post_released.to_bits()
    ));
    trace.check(
        &mut f,
        "post-stop-native-wind-down-without-managed",
        &expected,
        &[],
    );
    wait_phase(&mut f, post_serial, phase::STANDBY, 120);
    trace.check(&mut f, "post-stop-wind-down-standby-quiet", &expected, &[]);
    let second_health = f.session.health(SECOND).expect("living second holder");
    assert!(second_health.max_health > microhid::MicroHids::explosion_player_damage());
    assert_eq!(second_health.health, second_health.max_health);
    let second_health_before = second_health.health;
    press(&mut f, SECOND, post_serial, input_sync, input::SECONDARY);
    let boom_start = wait_phase(&mut f, post_serial, phase::WINDING_UP, 120);
    assert!((30..=32).contains(&boom_start));
    let boom_ticks = wait_broken(&mut f, post_serial, 400);
    assert!(
        boom_ticks > 250,
        "post-stop full charge cycle ticks {boom_ticks}"
    );
    let post_exploded = hid_state(&f, post_serial);
    assert_eq!(post_exploded.0, phase::WOUND_UP_SUSTAIN);
    assert!(post_exploded.3);
    assert_eq!(
        f.session
            .health(SECOND)
            .expect("surviving post-stop holder")
            .health,
        second_health_before - microhid::MicroHids::explosion_player_damage()
    );
    assert_eq!(f.session.role(SECOND).unwrap().role, role::SCP_049_2);
    expected.push(format!("72;{actor_second};{post_serial}"));
    trace.check(
        &mut f,
        "post-stop-native-overcharge-without-managed",
        &expected,
        &[],
    );
    assert!(f.server.plugin_events().unsubscribe(watch_died));
    assert!(f.server.plugin_events().unsubscribe(watch_spectator));
    assert!(f.server.plugin_events().unsubscribe(watch_exploded));
    assert!(f.server.plugin_events().unsubscribe(watch_winddown));
    assert_eq!(trace.consumed, 7, "exact scored native MicroHID facts");
    let typed = trace.log_rows.iter().filter(|row| row.starts_with("typed;")).count();
    assert_eq!(typed, if deliver { 5 } else { 0 });
    println!("MICROHID_NAMED_INSTALLED case={case}");
    println!("MICROHID_616_POST_PASS case={case} native={} typed={typed}", trace.consumed);
}
