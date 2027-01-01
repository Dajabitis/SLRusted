//! One continuous, ordinary local PB2 gameplay trace. Nothing connects to a server.
//! Exact asset data and native 15.0 order are the oracle; the wire replica below is
//! intentionally NOT a real Unity HUD. The zero-RTT owner prediction approximation
//! is kept separate from replicated values and compared at normal input checkpoints.
use sha2::{Digest, Sha256};
use sl_game::firearms::{AddReason, AmmoBank, Effect, FirearmTemplates, Firearms, ShotKind, To};
use sl_game::inventory::item;
use std::path::PathBuf;

const SERIAL: u16 = 92;
const CAPACITY: i32 = 14;
const INITIAL_RESERVE: i32 = 20;
const INITIAL_TOTAL: i32 = CAPACITY + INITIAL_RESERVE;
const HZ: f64 = 120.0;
const ACTION: u8 = 0;
const RELOADER: u8 = 1;
const MAGAZINE: u8 = 11;
const CLUTTER: u8 = 6;

#[derive(Default)]
struct Bank(i32);
impl AmmoBank for Bank {
    fn ammo(&self, t: i32) -> u16 {
        assert_eq!(t, item::AMMO_12GAUGE);
        self.0 as u16
    }
    fn add_ammo(&mut self, t: i32, delta: i32) {
        assert_eq!(t, item::AMMO_12GAUGE);
        self.0 += delta;
        assert!(self.0 >= 0);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Counts {
    tube: i32,
    chamber: i32,
    hammers: i32,
}
impl Counts {
    // Native DisplayAmmoValues.Total = Magazines + Chambered (not hammers).
    fn total(self) -> i32 {
        self.tube + self.chamber
    }
}

#[derive(Default)]
struct Wire {
    counts: Counts,
    loadable: Option<i32>,
    reload_active: bool,
    reload_flag: bool,
}

// Native ClientPredictedValue<T> fetches synced values after ClientRequestTimer
// expires (RTT + 0.25 s); use RTT=0 in this local approximation. No renderer.
#[derive(Default)]
struct Prediction {
    tube: Option<(i32, f64)>,
    chamber: Option<(i32, f64)>,
    hammers: Option<(i32, f64)>,
    pump_at: Option<f64>,
}
impl Prediction {
    fn value(pred: Option<(i32, f64)>, synced: i32, now: f64) -> i32 {
        pred.filter(|&(_, until)| now <= until)
            .map_or(synced, |(v, _)| v)
    }
    fn display(&self, wire: Counts, now: f64) -> Counts {
        Counts {
            tube: Self::value(self.tube, wire.tube, now),
            chamber: Self::value(self.chamber, wire.chamber, now),
            hammers: Self::value(self.hammers, wire.hammers, now),
        }
    }
    fn shoot(&mut self, wire: Counts, now: f64) {
        let current = self.display(wire, now);
        assert!(current.chamber > 0 && current.hammers > 0);
        self.chamber = Some((current.chamber - 1, now + 0.25));
        self.hammers = Some((current.hammers - 1, now + 0.25));
    }
    fn tick(&mut self, wire: &Wire, now: f64) {
        if self.pump_at.is_some_and(|at| now >= at) {
            self.pump_at = None;
            // PumpActionModule.Pump suppresses client prediction during reload.
            if !wire.reload_active {
                let c = self.display(wire.counts, now);
                let chamber = c.tube.min(2);
                self.tube = Some((c.tube - chamber, now + 0.25));
                self.chamber = Some((chamber, now + 0.25));
                self.hammers = Some((2, now + 0.25));
            }
        }
    }
}

struct Trace {
    fa: Firearms,
    bank: Bank,
    shot_cmd: Vec<u8>,
    tick: u32,
    wire: Wire,
    prediction: Prediction,
    fired: i32,
    observer_shots: i32,
    last_observer_barrel: Option<u8>,
    shell_clutter: i32,
    schedules: Vec<(u32, u8)>,
    pumps: Vec<u32>,
    insertions: Vec<u32>,
    stops: Vec<u32>,
    reloads_started: i32,
    reloads_finished: i32,
    reloads_cancelled: i32,
    rejected: i32,
}
impl Trace {
    fn now(&self) -> f64 {
        f64::from(self.tick) / HZ
    }
    fn counts(&self) -> (i32, i32, bool, i32) {
        let gun = self.fa.get(SERIAL).unwrap();
        (
            gun.magazine_ammo(),
            gun.chambered(),
            gun.cocked(),
            self.bank.0,
        )
    }
    fn print(&self, label: &str, before: Counts, reserve_before: i32, events: &[String]) {
        let ui = self.prediction.display(self.wire.counts, self.now());
        eprintln!(
            "t={:8.3} tick={:5} {label}: wire {:?} -> {:?} (total {}), predicted0 {:?} (total {}), reserve {} -> {}, spent={}, effects={:?}",
            self.now(),
            self.tick,
            before,
            self.wire.counts,
            self.wire.counts.total(),
            ui,
            ui.total(),
            reserve_before,
            self.bank.0,
            self.fired,
            events
        );
    }
    fn rpc(&mut self, to: To, data: &[u8], events: &mut Vec<String>) {
        match data {
            [ACTION, 0, c, h] => {
                assert_eq!(to, To::All);
                self.wire.counts.chamber = i32::from(*c);
                self.wire.counts.hammers = i32::from(*h);
                events.push(format!("chambers/hammers={c}/{h}"));
            }
            [ACTION, 2, ids @ ..] => {
                assert_eq!(to, To::AllButOwner);
                assert_eq!(ids.len(), 1, "default stock single barrel");
                self.observer_shots += ids.len() as i32;
                self.last_observer_barrel = ids.first().copied();
                events.push(format!("observer-shot {ids:?}"));
            }
            [ACTION, 3, n] => {
                assert_eq!(to, if *n > 0 { To::AllButOwner } else { To::All });
                self.schedules.push((self.tick, *n));
                // Positive-delay live input already predicted the local pump.
                // Only an authoritative recovery schedule reaches the owner.
                if to == To::All {
                    self.prediction.pump_at =
                        Some(self.now() + f64::from(*n) * 0.167 + 5.0 / 25.0 / 1.5);
                }
                events.push(format!("schedule-pump {n} to {to:?}"));
            }
            [MAGAZINE, lo, hi, a, b, c, d] => {
                assert_eq!(to, To::All);
                assert_eq!(u16::from_le_bytes([*lo, *hi]), SERIAL);
                let raw = i32::from_le_bytes([*a, *b, *c, *d]);
                assert!(raw > 0, "fixed tube must stay installed");
                self.wire.counts.tube = raw - 1;
                events.push(format!("tube={} (raw={raw})", raw - 1));
            }
            [RELOADER, 0] => {
                assert_eq!(to, To::All);
                self.wire.reload_active = true;
                self.wire.reload_flag = true;
                events.push("reload-start".into());
            }
            [RELOADER, 2] => {
                assert_eq!(to, To::All);
                self.wire.reload_active = false;
                self.wire.reload_flag = false;
                self.stops.push(self.tick);
                events.push("reload-stop".into());
            }
            [RELOADER, 3] => {
                assert_eq!(to, To::Owner);
                self.rejected += 1;
                events.push("reload-rejected-owner".into());
            }
            [RELOADER, 4, 0, n] => {
                assert_eq!(to, To::All);
                self.wire.loadable = Some(i32::from(*n));
                events.push(format!("loadable={n}"));
            }
            [RELOADER, 4, 1] => {
                assert_eq!(to, To::All);
                self.wire.reload_flag = false;
                events.push("cancel-animation-flag".into());
            }
            [id, ..] if [ACTION, RELOADER, MAGAZINE].contains(id) => {
                panic!("unexpected stock PB2 shotgun RPC {data:?} to {to:?}");
            }
            _ => {}
        }
    }
    fn observe(&mut self, label: &str, reserve_before: i32, effects: Vec<Effect>, input: bool) {
        let before = self.wire.counts;
        let old_fired = self.fired;
        let old_clutter = self.shell_clutter;
        let old_observer = self.observer_shots;
        let mut events = Vec::new();
        let mut chamber_pos = None;
        let mut tube_pos = None;
        let mut clutter_positions = Vec::new();
        let mut reserve_changed = false;
        for (index, effect) in effects.iter().enumerate() {
            match effect {
                Effect::Rpc { to, payload } => {
                    if matches!(payload.as_slice(), [ACTION, 0, ..]) {
                        chamber_pos = Some(index);
                    }
                    if matches!(payload.as_slice(), [MAGAZINE, ..]) {
                        tube_pos = Some(index);
                    }
                    self.rpc(*to, payload, &mut events);
                }
                Effect::SerialRpc {
                    serial,
                    item_type,
                    to,
                    payload,
                } if *serial == SERIAL => {
                    assert_eq!(*item_type, item::GUN_SHOTGUN);
                    self.rpc(*to, payload, &mut events);
                }
                Effect::DropMagazineClutter { sync_id } => {
                    assert_eq!(*sync_id, CLUTTER);
                    self.shell_clutter += 1;
                    clutter_positions.push(index);
                    events.push("spent-shell-clutter".into());
                }
                Effect::Shot(shot) => {
                    assert_eq!(shot.serial, SERIAL);
                    assert_eq!(shot.item_type, item::GUN_SHOTGUN);
                    assert_eq!(shot.ammo_type, item::AMMO_12GAUGE);
                    assert_eq!(shot.bullets, 1);
                    assert!(matches!(&shot.kind, ShotKind::Buckshot(_)));
                    self.fired += shot.bullets;
                    events.push("accepted-live-shot".into());
                }
                Effect::DryFired => {
                    panic!("dry fire in this all-live-round scenario t={}", self.now())
                }
                Effect::AmmoChanged => {
                    reserve_changed = true;
                    events.push("reserve-sync-intent".into());
                }
                Effect::ReloadPhase {
                    phase,
                    unloading: false,
                } => {
                    match phase {
                        0 => self.reloads_started += 1,
                        1 => self.reloads_finished += 1,
                        2 => self.reloads_cancelled += 1,
                        _ => panic!("unknown reload phase {phase}"),
                    }
                    events.push(format!("reload-phase={phase}"));
                }
                Effect::ReloadPhase {
                    unloading: true, ..
                } => panic!("ordinary short R must not unload"),
                Effect::Audio(a) => events.push(format!(
                    "audio {}/{} range={} speed={}",
                    a.sync_id, a.clip_index, a.range, a.pitch
                )),
                _ => {}
            }
        }
        if input
            || !events.is_empty()
            || before != self.wire.counts
            || reserve_before != self.bank.0
        {
            self.print(label, before, reserve_before, &events);
        }
        let after = self.wire.counts;
        let (tube, chamber, cocked, reserve) = self.counts();
        assert_eq!(
            (after.tube, after.chamber, after.hammers != 0),
            (tube, chamber, cocked),
            "server/decoded replica t={}",
            self.now()
        );
        assert_eq!(
            after.total() + reserve + self.fired,
            INITIAL_TOTAL,
            "all live rounds conserved t={}",
            self.now()
        );
        assert_eq!(
            self.fired - old_fired,
            self.observer_shots - old_observer,
            "one observer animation per committed live round"
        );
        assert_eq!(
            reserve_before != reserve,
            reserve_changed,
            "reserve data change must request synchronization"
        );
        assert!(
            self.shell_clutter <= self.fired,
            "clutter is spent shells only"
        );
        // Independent stock Pump() order: shell callbacks, ServerResync, Magazine.ServerModifyAmmo.
        if after.chamber > before.chamber && after.tube < before.tube {
            self.pumps.push(self.tick);
            let chamber_pos = chamber_pos.expect("pump chamber RPC");
            let tube_pos = tube_pos.expect("pump tube RPC");
            assert!(
                chamber_pos < tube_pos,
                "pump chamber update precedes tube update"
            );
            assert!(clutter_positions.iter().all(|&p| p < chamber_pos));
            assert_eq!(
                self.shell_clutter - old_clutter,
                old_fired - old_clutter,
                "all pending spent shells emitted once at pump"
            );
        } else {
            assert!(
                clutter_positions.is_empty(),
                "shell callbacks outside a pump"
            );
        }
        if label != "admin-give" && after.tube > before.tube {
            assert_eq!(
                after.tube - before.tube,
                1,
                "authored insertion events load one shell each"
            );
            assert_eq!(
                reserve_before - reserve,
                1,
                "one reserve shell consumed per insertion event"
            );
            self.insertions.push(self.tick);
        }
        if label == "tick" {
            assert_eq!(
                self.wire.loadable,
                Some((CAPACITY - tube).min(reserve)),
                "LoadableAmmo RPC must keep the owner's animation branch current"
            );
        }
    }
    fn step(&mut self) {
        let previous_display = self.prediction.display(self.wire.counts, self.now());
        self.tick += 1;
        let now = self.now();
        self.prediction.tick(&self.wire, now);
        let reserve = self.bank.0;
        let effects = self.fa.update(SERIAL, &mut self.bank, now);
        self.observe("tick", reserve, effects, false);
        let display = self.prediction.display(self.wire.counts, now);
        if display != previous_display {
            eprintln!(
                "t={now:8.3} predicted0 {:?} -> {:?} (not actual Unity observation)",
                previous_display, display
            );
        }
    }
    fn advance(&mut self, n: u32) {
        for _ in 0..n {
            self.step();
        }
    }
    fn cmd(&mut self, label: &str, data: &[u8]) {
        let reserve = self.bank.0;
        let now = self.now();
        let effects = self
            .fa
            .on_command(SERIAL, data, &mut self.bank, now)
            .unwrap();
        self.observe(label, reserve, effects, true);
    }
    fn expect(&self, tube: i32, chamber: i32, hammers: i32, reserve: i32) {
        let expect = Counts {
            tube,
            chamber,
            hammers,
        };
        assert_eq!(
            self.wire.counts,
            expect,
            "independent authored count checkpoint t={}",
            self.now()
        );
        assert_eq!(
            self.prediction.display(self.wire.counts, self.now()),
            expect,
            "zero-RTT owner prediction at normal user checkpoint t={}",
            self.now()
        );
        assert_eq!(self.bank.0, reserve);
    }
    fn shoot(&mut self, tube: i32, chamber_before: i32, reserve: i32) {
        assert!(!self.fa.get(SERIAL).unwrap().busy());
        self.expect(tube, chamber_before, chamber_before, reserve);
        let old_fired = self.fired;
        let now = self.now();
        self.prediction.shoot(self.wire.counts, now);
        // Native PullTrigger locally schedules on the last cocked barrel
        // when tube ammo is present. DBB_pump event frame5/25 at speed1.5.
        if chamber_before == 1 && tube > 0 {
            self.prediction.pump_at = Some(now + 0.167 + 5.0 / 25.0 / 1.5);
        }
        let cmd = self.shot_cmd.clone();
        self.cmd("LMB normal pull", &cmd);
        self.step();
        assert_eq!(
            self.fired,
            old_fired + 1,
            "ordinary ready trigger must commit exactly one round"
        );
        assert_eq!(
            self.last_observer_barrel,
            Some((chamber_before - 1) as u8),
            "native single-barrel observer order is remaining chamber index"
        );
        self.expect(tube, chamber_before - 1, chamber_before - 1, reserve);
    }
    fn pair(&mut self, tube: i32, reserve: i32) {
        let schedules = self.schedules.len();
        let pumps = self.pumps.len();
        let clutter = self.shell_clutter;
        self.shoot(tube, 2, reserve);
        self.advance(24); // normal second pull after stock .167s cooldown
        self.shoot(tube, 1, reserve);
        self.advance(80); // allow stock scheduled pump + .4s timer at 120 Hz
        if tube > 0 {
            assert_eq!(self.schedules.len(), schedules + 1);
            assert_eq!(self.schedules.last().unwrap().1, 1);
            assert_eq!(self.pumps.len(), pumps + 1);
            // Stock delay .167 + frame 5/25 / 1.5 = .300333s from schedule.
            let delta = self.pumps[pumps] - self.schedules[schedules].0;
            assert!(
                (36..=39).contains(&delta),
                "pump animation event tick delta {delta}"
            );
            assert_eq!(self.shell_clutter, clutter + 2);
            self.expect(tube - 2, 2, 2, reserve);
        } else {
            assert_eq!(self.schedules.len(), schedules);
            assert_eq!(self.pumps.len(), pumps);
            assert_eq!(self.shell_clutter, clutter);
            self.expect(0, 0, 0, reserve);
        }
    }
    fn start_reload(&mut self) -> (u32, usize, usize) {
        let start = (self.tick, self.insertions.len(), self.stops.len());
        let starts = self.reloads_started;
        self.cmd("short R release", &[RELOADER, 0]);
        assert_eq!(self.reloads_started, starts + 1);
        assert!(self.wire.reload_active && self.wire.reload_flag);
        start
    }
    fn wait_insertions(&mut self, count: usize) {
        for _ in 0..(20 * 120) {
            if self.insertions.len() >= count {
                return;
            }
            self.step();
        }
        panic!("did not reach insertion count {count}");
    }
    fn finish_reload(&mut self, start: (u32, usize, usize), expected: usize) {
        for _ in 0..(20 * 120) {
            if self.stops.len() > start.2 {
                break;
            }
            self.step();
        }
        assert_eq!(self.stops.len(), start.2 + 1, "one actual animation STOP");
        assert!(!self.wire.reload_active);
        assert!(!self.fa.get(SERIAL).unwrap().busy());
        let loaded = &self.insertions[start.1..];
        assert_eq!(loaded.len(), expected);
        // PB2 Reload/DBB_reloadStart length .56 at 1.2, LoadTwo first
        // insertion frame12/25 at 1.2, second frame22/25 at 1.2, loop length
        // 1.36/1.2. Verify each insertion from authored time, allowing one
        // quantization tick per transition plus up to two owner ticks.
        for (i, &at) in loaded.iter().enumerate() {
            let cycle = i / 2;
            let native = 0.56 / 1.2
                + cycle as f64 * 1.36 / 1.2
                + if i % 2 == 0 { 0.48 / 1.2 } else { 0.88 / 1.2 };
            let actual = f64::from(at - start.0) / HZ;
            let tolerance = (cycle as f64 + 4.0) / HZ;
            assert!(
                (native - actual).abs() <= tolerance,
                "insertion #{} expected stock {native:.4}s, observed {actual:.4}s",
                i + 1
            );
        }
    }
}

#[test]
#[ignore = "requires exact privately admitted PB2 items fixture"]
fn pb2_shotgun_continuous_normal_play_trace() {
    let data =
        PathBuf::from(std::env::var_os("SLRUSTED_TEST_DATA").expect("set exact PB2 data root"));
    let raw = std::fs::read(data.join("world/items.json")).expect("PB2 items fixture");
    // Exact admitted projection (all 70 items); no silent fallback/skips.
    assert_eq!(
        format!("{:x}", Sha256::digest(&raw)),
        "9fdb83c39c0cfb86b82ee192623f10110bca158a77bb5ad28f4c0296a1e83640"
    );
    let json: serde_json::Value = serde_json::from_slice(&raw).unwrap();
    let shotgun = json["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["prefab"] == "GunShotgun")
        .unwrap();
    let modules = shotgun["firearm"]["subcomponents"].as_array().unwrap();
    assert!(
        modules[ACTION as usize]["script"]
            .as_str()
            .unwrap()
            .ends_with(".PumpActionModule")
    );
    assert!(
        modules[RELOADER as usize]["script"]
            .as_str()
            .unwrap()
            .ends_with(".AnimationToggleableReloaderModule")
    );
    assert_eq!(
        modules[MAGAZINE as usize]["fields"]["_defaultCapacity"],
        CAPACITY
    );
    assert_eq!(
        modules[ACTION as usize]["fields"]["_baseShotsPerTriggerPull"],
        1
    );
    assert_eq!(
        modules[ACTION as usize]["fields"]["server_shell_clutter"],
        serde_json::json!([[6], [6]])
    );
    let templates = FirearmTemplates::parse(std::str::from_utf8(&raw).unwrap()).unwrap();
    let template = templates
        .get(item::GUN_SHOTGUN)
        .expect("PB2 shotgun template");
    assert_eq!(template.action_sync_id(), ACTION);
    assert_eq!(template.reloader_sync_id(), RELOADER);
    let shot_cmd = template.trigger_command();
    let mut trace = Trace {
        fa: Firearms::new(templates),
        bank: Bank(INITIAL_RESERVE),
        shot_cmd,
        tick: 0,
        wire: Wire::default(),
        prediction: Prediction::default(),
        fired: 0,
        observer_shots: 0,
        last_observer_barrel: None,
        shell_clutter: 0,
        schedules: Vec::new(),
        pumps: Vec::new(),
        insertions: Vec::new(),
        stops: Vec::new(),
        reloads_started: 0,
        reloads_finished: 0,
        reloads_cancelled: 0,
        rejected: 0,
    };
    let effects = trace.fa.on_added(
        SERIAL,
        item::GUN_SHOTGUN,
        AddReason::AdminCommand,
        0,
        &mut trace.bank,
    );
    trace.observe("admin-give", INITIAL_RESERVE, effects, true);
    trace.expect(14, 0, 0, 20);
    let effects = trace.fa.on_equipped(SERIAL, 0.0);
    trace.observe("draw", INITIAL_RESERVE, effects, true);
    trace.prediction.pump_at = Some(0.8); // Handling/DBB_pickup Pump frame20/25
    trace.advance(300);
    trace.expect(12, 2, 2, 20);
    assert_eq!(trace.pumps.len(), 1);
    assert!((96..=98).contains(&trace.pumps[0]));

    // Two ordinary live pulls, automatic pump; top up and cancel while the
    // two-shell clip is still playing. Rapid short R releases do not restart it.
    trace.pair(12, 20);
    trace.expect(10, 2, 2, 20);
    let partial = trace.start_reload();
    let rejected = trace.rejected;
    trace.advance(3);
    trace.cmd("rapid R release #2", &[RELOADER, 0]);
    trace.advance(3);
    trace.cmd("rapid R release #3", &[RELOADER, 0]);
    assert_eq!(trace.rejected, rejected + 2);
    assert_eq!(trace.stops.len(), partial.2);
    trace.wait_insertions(partial.1 + 1);
    trace.expect(11, 2, 2, 19);
    trace.step();
    trace.cmd("Zoom on reload (ordinary cancel)", &[RELOADER, 2]);
    assert_eq!(trace.reloads_cancelled, 1);
    assert!(trace.wire.reload_active && !trace.wire.reload_flag);
    trace.finish_reload(partial, 2);
    trace.expect(12, 2, 2, 18);

    // The .7s limiter starts on actual STOP, not the cancel input. A user
    // quickly tries R; then retries after the normal request timer elapsed.
    trace.advance(12);
    let starts = trace.reloads_started;
    let rejected = trace.rejected;
    trace.cmd("R shortly after actual STOP", &[RELOADER, 0]);
    assert_eq!(trace.reloads_started, starts);
    assert_eq!(trace.rejected, rejected); // native limiter silently ignores
    trace.advance(75);
    let topup = trace.start_reload();
    trace.finish_reload(topup, 2);
    trace.expect(14, 2, 2, 16);

    // Every one of the sixteen rounds is committed and reconciled with the
    // wire-side counter, then the tube reaches zero with no invented pump.
    for tube in (0..=14).rev().step_by(2) {
        trace.pair(tube, 16);
    }
    assert_eq!(trace.fired, 18);
    trace.expect(0, 0, 0, 16);
    assert_eq!(
        trace.shell_clutter, 16,
        "last two shells remain until a real pump"
    );
    let empty = trace.start_reload();
    let pumps = trace.pumps.len();
    trace.finish_reload(empty, 14);
    trace.expect(12, 2, 2, 2);
    assert_eq!(trace.pumps.len(), pumps + 1);
    assert_eq!(trace.shell_clutter, 18);
    // Reload/DBB_pickup Pump frame20 then Stop frame36 /25 /1.2.
    let pump_to_stop = *trace.stops.last().unwrap() - trace.pumps[pumps];
    assert!(
        (63..=66).contains(&pump_to_stop),
        "empty-reload chamber before actual STOP, delta={pump_to_stop}"
    );

    trace.advance(87);
    let last_topup = trace.start_reload();
    trace.finish_reload(last_topup, 2);
    trace.expect(14, 2, 2, 0);
    trace.pair(14, 0);
    trace.expect(12, 2, 2, 0);
    assert_eq!(trace.fired, 20);
    assert_eq!(trace.observer_shots, 20);
    assert_eq!(trace.shell_clutter, 20);
    assert_eq!(trace.reloads_started, 4);
    assert_eq!(trace.reloads_finished, 3);
    assert_eq!(trace.reloads_cancelled, 1);
    eprintln!(
        "CONTINUOUS TRACE PASS: 20 live rounds, 20 cosmetic spent shells, 4 reloads incl. cancel, wire counts and conservation; not original Unity client acceptance"
    );
}

// Independent stock client projection, fed the real Rust server's ordinary
// owner RPCs in FIFO order. No socket, loss, reordering or game process. This
// does not execute the Unity renderer; it models its exact HUD integer and
// shared prediction logic (also present in the 14.2.8 client decompilation).
mod client_delivery {
    use super::*;
    use sl_game::firearms::attachments::param;
    use std::collections::VecDeque;

    #[derive(Clone, Copy, Debug)]
    struct Mode {
        pulls: i32,
        rate: f32,
    }
    impl Mode {
        fn cooldown(self) -> f32 {
            0.167 / self.rate
        }
        fn pump_duration(self) -> f32 {
            0.4 / self.rate
        }
        fn event_ticks(self) -> u32 {
            (5.0 / 25.0 / (1.5 * self.rate) * HZ as f32).ceil() as u32
        }
    }
    #[derive(Clone, Copy, Debug)]
    enum FrameOrder {
        MessagesFirst,
        AnimationFirst,
    }

    // Exact 15.0 FullAutoRateLimiter (also identical in 14.2.8): triggering
    // while active ADDS the cooldown; it does not restart the existing timer.
    #[derive(Default)]
    struct Rate {
        remaining: f32,
        last_was_ready: bool,
    }
    impl Rate {
        fn ready(&self) -> bool {
            self.remaining <= 0.0
        }
        fn update(&mut self) {
            if self.ready() {
                self.last_was_ready = true;
            } else {
                self.last_was_ready = false;
                self.remaining -= 1.0 / HZ as f32;
            }
        }
        fn trigger(&mut self, cooldown: f32) {
            if self.last_was_ready {
                self.remaining = cooldown;
            } else {
                self.remaining += cooldown;
            }
        }
    }

    #[derive(Debug)]
    struct DoublePrediction {
        tick: u32,
        auth: Counts,
        projected: Counts,
    }
    #[derive(Default)]
    struct Owner {
        wire: Wire,
        // Per-field native ClientPredictedValue, timer = RTT+.25, expiry is
        // strict greater-than (ClientRequestTimer.TimedOut).
        tube: Option<(i32, u32)>,
        chamber: Option<(i32, u32)>,
        hammers: Option<(i32, u32)>,
        draw_ready: u32,
        delay_timer: Rate,
        pump_timer: Rate,
        pump_scheduled: bool,
        pump_event: Option<u32>,
        fire_ready: u32,
        local_pumps: u32,
        last_pull: Option<u32>,
        last_auth_pump: Option<u32>,
        local_fire_events: i32,
        local_dry_clicks: i32,
        schedule_receipts: i32,
        double_predictions: Vec<DoublePrediction>,
    }
    impl Owner {
        fn value(predicted: Option<(i32, u32)>, synced: i32, tick: u32) -> i32 {
            predicted
                .filter(|(_, deadline)| tick <= *deadline)
                .map_or(synced, |(value, _)| value)
        }
        fn projected(&self, tick: u32) -> Counts {
            Counts {
                tube: Self::value(self.tube, self.wire.counts.tube, tick),
                chamber: Self::value(self.chamber, self.wire.counts.chamber, tick),
                hammers: Self::value(self.hammers, self.wire.counts.hammers, tick),
            }
        }
        fn ttl(delay: u32) -> u32 {
            30 + 2 * delay
        }
        fn can_fire(&self, tick: u32) -> bool {
            tick >= self.draw_ready
                && self.pump_timer.ready()
                && !self.pump_scheduled
                && tick >= self.fire_ready
                && !self.wire.reload_active
                && self.projected(tick).hammers != 0
        }
        fn schedule(&mut self, tick: u32, mode: Mode, shots: u8, source: &str) {
            let before = self.delay_timer.remaining;
            self.pump_scheduled = true;
            self.delay_timer.trigger(f32::from(shots) * mode.cooldown());
            eprintln!(
                "  {source} SchedulePumping tick={tick} shots={shots} remaining={before:.4}->{:.4}",
                self.delay_timer.remaining
            );
        }
        fn local_frame(&mut self, tick: u32, delay: u32, mode: Mode) {
            self.delay_timer.update();
            self.pump_timer.update();
            if self.pump_scheduled && self.delay_timer.ready() {
                self.pump_scheduled = false;
                self.pump_timer.trigger(mode.pump_duration());
                self.pump_event = Some(tick + mode.event_ticks());
            }
            if self.pump_event != Some(tick) {
                return;
            }
            self.pump_event = None;
            if self.wire.reload_active {
                return;
            } // stock local Pump guard
            self.local_pumps += 1;
            let before = self.projected(tick);
            let chamber = before.tube.min(2);
            let deadline = tick + Self::ttl(delay);
            // Exact stock Pump: cock both, set predicted chamber from current
            // predicted magazine, subtract that chamber count from same magazine.
            self.hammers = Some((2, deadline));
            self.chamber = Some((chamber, deadline));
            self.tube = Some((before.tube - chamber, deadline));
            let after = self.projected(tick);
            if self
                .last_pull
                .zip(self.last_auth_pump)
                .is_some_and(|(pull, auth)| auth >= pull)
                && before == self.wire.counts
                && before.chamber == 2
                && before.hammers == 2
                && after.total() < before.total()
            {
                self.double_predictions.push(DoublePrediction {
                    tick,
                    auth: before,
                    projected: after,
                });
                eprintln!(
                    "  EXTRA HUD DROP at actual local Pump tick={tick}: synced={:?}, HUD {} -> {}",
                    before,
                    before.total(),
                    after.total()
                );
            }
            eprintln!(
                "  owner Pump tick={tick}: projected {:?}->{:?}, authoritative {:?}",
                before, after, self.wire.counts
            );
        }
        fn pull(&mut self, tick: u32, delay: u32, mode: Mode) -> i32 {
            assert!(self.can_fire(tick));
            let before = self.projected(tick);
            self.last_pull = Some(tick);
            let pulls = before.hammers.min(mode.pulls);
            let live = before.chamber.min(pulls);
            let deadline = tick + Self::ttl(delay);
            self.hammers = Some((before.hammers - pulls, deadline));
            self.chamber = Some((before.chamber - live, deadline));
            self.fire_ready = tick + (mode.cooldown() * HZ as f32).ceil() as u32;
            // Native ShootOneBarrel: Fire trigger/BulletShotEvent ONLY for
            // each locally predicted live chamber; dry still sends shot command.
            self.local_fire_events += live;
            self.local_dry_clicks += pulls - live;
            if before.hammers == pulls && self.wire.counts.tube > 0 {
                self.schedule(tick, mode, live as u8, "owner predicted");
                // Native UpdateClient precedes _pumpingDelayTimer.Update in
                // this same EquipUpdate, even on the zero-delay path.
                self.delay_timer.update();
            }
            eprintln!(
                "  owner LMB tick={tick} predicted_live={live} dry={} HUD {} -> {}",
                pulls - live,
                before.total(),
                self.projected(tick).total()
            );
            live
        }
        fn receive(&mut self, tick: u32, mode: Mode, payload: &[u8]) {
            let before_sync = self.wire.counts;
            let before_display = self.projected(tick);
            match payload {
                [ACTION, 0, c, h] => {
                    self.wire.counts.chamber = i32::from(*c);
                    self.wire.counts.hammers = i32::from(*h);
                }
                [ACTION, 3, n] => {
                    self.schedule_receipts += 1;
                    self.schedule(tick, mode, *n, "server RPC");
                }
                [MAGAZINE, lo, hi, a, b, c, d] => {
                    assert_eq!(u16::from_le_bytes([*lo, *hi]), SERIAL);
                    let raw = i32::from_le_bytes([*a, *b, *c, *d]);
                    assert!(raw > 0);
                    self.wire.counts.tube = raw - 1;
                }
                [RELOADER, 0] => {
                    self.wire.reload_active = true;
                    self.wire.reload_flag = true;
                }
                [RELOADER, 2] => {
                    self.wire.reload_active = false;
                    self.wire.reload_flag = false;
                }
                [RELOADER, 3] => {}
                [RELOADER, 4, 0, n] => self.wire.loadable = Some(i32::from(*n)),
                [RELOADER, 4, 1] => self.wire.reload_flag = false,
                _ => panic!("unexpected modeled owner payload {payload:?}"),
            }
            // Per RPC callback: log transient split tuple, not a rendered frame.
            eprintln!(
                "  recv tick={tick} {payload:?}: sync {:?}->{:?}, projected {:?}->{:?}",
                before_sync,
                self.wire.counts,
                before_display,
                self.projected(tick)
            );
        }
    }
    struct Batch {
        sent: u32,
        received: u32,
        counts: (i32, i32, bool),
        pump: bool,
        messages: Vec<Vec<u8>>,
    }
    struct Input {
        received: u32,
        data: Vec<u8>,
    }
    struct Replay {
        fa: Firearms,
        bank: Bank,
        owner: Owner,
        tick: u32,
        delay: u32,
        order: FrameOrder,
        mode: Mode,
        out: VecDeque<Batch>,
        input: VecDeque<Input>,
        shot_cmd: Vec<u8>,
        fired: i32,
        observer_events: i32,
        observer_schedules: i32,
        actual_dry: i32,
        predicted_dry_on_live: i32,
        last_hud: Option<i32>,
        hud_samples: Vec<(u32, i32)>,
    }
    impl Replay {
        fn now(&self) -> f64 {
            f64::from(self.tick) / HZ
        }
        fn server_counts(&self) -> (i32, i32, bool) {
            let gun = self.fa.get(SERIAL).unwrap();
            (gun.magazine_ammo(), gun.chambered(), gun.cocked())
        }
        fn emit(&mut self, effects: Vec<Effect>, before: (i32, i32, bool)) {
            let mut messages = Vec::new();
            for effect in effects {
                match effect {
                    Effect::Rpc {
                        to: To::All | To::Owner,
                        payload,
                    } => {
                        if payload
                            .first()
                            .is_some_and(|id| [ACTION, RELOADER, MAGAZINE].contains(id))
                        {
                            messages.push(payload);
                        }
                    }
                    Effect::Rpc {
                        to: To::AllButOwner,
                        payload,
                    } if matches!(payload.as_slice(), [ACTION, 3, _]) => {
                        assert_eq!(payload[2], self.mode.pulls as u8);
                        self.observer_schedules += 1;
                        eprintln!(
                            "  observer-only schedule tick={} shots={}",
                            self.tick, payload[2]
                        );
                    }
                    Effect::Rpc {
                        to: To::AllButOwner,
                        payload,
                    } if matches!(payload.as_slice(), [ACTION, 2, ..]) => {
                        let expected: &[u8] = if self.mode.pulls == 2 {
                            &[1, 0]
                        } else {
                            if before.1 == 2 { &[1] } else { &[0] }
                        };
                        assert_eq!(&payload[2..], expected, "stock observer barrel sequence");
                        self.observer_events += (payload.len() - 2) as i32;
                    }
                    Effect::Shot(shot) => {
                        assert_eq!(shot.bullets, self.mode.pulls);
                        self.fired += shot.bullets;
                        eprintln!(
                            "  server accepted live tick={} rounds={} committed={}",
                            self.tick, shot.bullets, self.fired
                        );
                    }
                    Effect::DryFired => self.actual_dry += 1,
                    _ => {}
                }
            }
            let counts = self.server_counts();
            assert_eq!(
                counts.0 + counts.1 + self.bank.0 + self.fired,
                INITIAL_TOTAL
            );
            assert_eq!(self.fired, self.observer_events);
            if !messages.is_empty() {
                self.out.push_back(Batch {
                    sent: self.tick,
                    received: self.tick + self.delay,
                    counts,
                    pump: counts.1 > before.1 && counts.0 < before.0,
                    messages,
                });
            }
        }
        fn receive_due(&mut self) {
            while self.out.front().is_some_and(|b| b.received <= self.tick) {
                let batch = self.out.pop_front().unwrap();
                for message in &batch.messages {
                    self.owner.receive(self.tick, self.mode, message);
                }
                let c = self.owner.wire.counts;
                assert_eq!(
                    (c.tube, c.chamber, c.hammers != 0),
                    batch.counts,
                    "FIFO reconciliation send={} receive={}",
                    batch.sent,
                    self.tick
                );
                if batch.pump {
                    self.owner.last_auth_pump = Some(self.tick);
                }
            }
        }
        fn step(&mut self) {
            self.tick += 1;
            let now = self.now();
            while self.input.front().is_some_and(|i| i.received <= self.tick) {
                let input = self.input.pop_front().unwrap();
                let before = self.server_counts();
                let effects = self
                    .fa
                    .on_command(SERIAL, &input.data, &mut self.bank, now)
                    .unwrap();
                self.emit(effects, before);
            }
            let before = self.server_counts();
            let effects = self.fa.update(SERIAL, &mut self.bank, now);
            self.emit(effects, before);
            match self.order {
                FrameOrder::MessagesFirst => {
                    self.receive_due();
                    self.owner.local_frame(self.tick, self.delay, self.mode);
                }
                FrameOrder::AnimationFirst => {
                    self.owner.local_frame(self.tick, self.delay, self.mode);
                    self.receive_due();
                }
            }
            // Actual stock AmmoCounterExtension.LateUpdate reads combined
            // provider.Total = predicted tube + chamber; MagazineModule own
            // PredictedDisplayAmmo is default. It writes only changed integers.
            let hud = self.owner.projected(self.tick).total();
            self.hud_samples.push((self.tick, hud));
            if self.last_hud != Some(hud) {
                eprintln!(
                    "  HUD frame tick={} {:?}->{hud}, sync={:?}, server={:?}",
                    self.tick,
                    self.last_hud,
                    self.owner.wire.counts,
                    self.server_counts()
                );
                self.last_hud = Some(hud);
            }
        }
        fn advance(&mut self, n: u32) {
            for _ in 0..n {
                self.step();
            }
        }
        fn until(&mut self, mut pred: impl FnMut(&Self) -> bool, max: u32, label: &str) {
            for _ in 0..max {
                if pred(self) {
                    return;
                }
                self.step();
            }
            assert!(pred(self), "timed out {label} at tick {}", self.tick);
        }
        fn pull(&mut self) {
            self.until(|r| r.owner.can_fire(r.tick), 300, "normal local LMB ready");
            let expected = self.fired + self.mode.pulls;
            let predicted = self.owner.pull(self.tick, self.delay, self.mode);
            // Input happens after prior server frame, with ordinary FIFO delay.
            self.input.push_back(Input {
                received: self.tick + self.delay.max(1),
                data: self.shot_cmd.clone(),
            });
            self.until(
                |r| r.fired >= expected || r.actual_dry > 0,
                80,
                "normal accepted LMB",
            );
            assert_eq!(self.fired, expected);
            assert_eq!(self.actual_dry, 0);
            if predicted < self.mode.pulls {
                self.predicted_dry_on_live += self.mode.pulls - predicted;
                eprintln!(
                    "  OWNER LOCAL DRY without Fire/BulletShotEvent but server accepted {} live round(s)",
                    self.mode.pulls
                );
            }
        }
        fn pair(&mut self) {
            for _ in 0..(2 / self.mode.pulls) {
                self.pull();
            }
        }
        fn wait_pump(&mut self, old: u32) {
            self.until(
                |r| r.owner.local_pumps > old,
                300,
                "local animation Pump callback",
            );
            assert_eq!(self.owner.local_pumps, old + 1);
        }
        fn settle(&mut self, expected: i32) {
            self.advance(Owner::ttl(self.delay) + self.delay + 2);
            assert!(self.input.is_empty() && self.out.is_empty());
            assert_eq!(
                self.owner.projected(self.tick).total(),
                expected,
                "HUD must recover after native TTL"
            );
            assert_eq!(self.owner.wire.counts.total(), expected);
            assert_eq!(self.server_counts().0 + self.server_counts().1, expected);
        }
    }
    fn fixture() -> FirearmTemplates {
        let data =
            PathBuf::from(std::env::var_os("SLRUSTED_TEST_DATA").expect("set exact PB2 data root"));
        let raw = std::fs::read(data.join("world/items.json")).expect("PB2 items fixture");
        assert_eq!(
            format!("{:x}", Sha256::digest(&raw)),
            "9fdb83c39c0cfb86b82ee192623f10110bca158a77bb5ad28f4c0296a1e83640"
        );
        // The admitted exporter stores Attachment.Name as `_name`, rather
        // than `Name` or its auto-property backing field. Verify identity
        // against the raw prefab, then use runtime sync-id/unique-id mapping.
        let json: serde_json::Value = serde_json::from_slice(&raw).unwrap();
        let shotgun = json["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["prefab"] == "GunShotgun")
            .unwrap();
        let modules = shotgun["firearm"]["subcomponents"].as_array().unwrap();
        for (sync, name, unique) in [(26usize, 44, 91588), (27, 45, 91530)] {
            let fields = &modules[sync]["fields"];
            assert_eq!(fields["_name"], name);
            assert_eq!(fields["_slot"], 7);
            assert_eq!(fields["<UniqueComponentId>k__BackingField"], unique);
        }
        FirearmTemplates::parse(std::str::from_utf8(&raw).unwrap()).unwrap()
    }
    fn scenario(pulls: i32, delay: u32, order: FrameOrder, fast_last: bool) -> (usize, i32) {
        let templates = fixture();
        let shotgun = templates.get(item::GUN_SHOTGUN).unwrap();
        // Raw attachment name (verified above) plus exact sync/unique ID.
        // Runtime Attachment.name_id currently parses missing `Name` as 0;
        // that is a separate metadata issue, not this HUD test's subject.
        let (sync, unique) = if pulls == 2 { (27, 91530) } else { (26, 91588) };
        let index = shotgun
            .attachment_table
            .attachment_sync_ids
            .iter()
            .position(|&id| id == sync)
            .expect("PB2 shot-mode sync ID");
        let attachment = &shotgun.attachment_table.attachments[index];
        assert_eq!(attachment.id, unique);
        assert_eq!(attachment.slot, 7);
        let code = shotgun.validate_code(1 << index);
        assert_ne!(code & (1 << index), 0);
        let rate = shotgun
            .attachment_table
            .value(code, param::FIRE_RATE_MULTIPLIER, 0);
        assert_eq!(rate, if pulls == 2 { 0.75 } else { 1.0 });
        assert_eq!(
            shotgun
                .attachment_table
                .value(code, param::AMMO_CONSUMPTION_MULTIPLIER, 0),
            pulls as f32
        );
        let shot_cmd = shotgun.trigger_command();
        let mode = Mode { pulls, rate };
        eprintln!(
            "SCENARIO mode={mode:?} delay_ticks={delay} RTT_ms={:.1} order={order:?} fast_last={fast_last}",
            2.0 * f64::from(delay) / HZ * 1000.0
        );
        let mut r = Replay {
            fa: Firearms::new(templates),
            bank: Bank(INITIAL_RESERVE),
            owner: Owner::default(),
            tick: 0,
            delay,
            order,
            mode,
            out: VecDeque::new(),
            input: VecDeque::new(),
            shot_cmd,
            fired: 0,
            observer_events: 0,
            observer_schedules: 0,
            actual_dry: 0,
            predicted_dry_on_live: 0,
            last_hud: None,
            hud_samples: Vec::new(),
        };
        let effects = r.fa.on_added(
            SERIAL,
            item::GUN_SHOTGUN,
            AddReason::AdminCommand,
            code,
            &mut r.bank,
        );
        r.emit(effects, (0, 0, false));
        r.advance(delay.max(1)); // item already in inventory before normal draw
        assert_eq!(r.owner.wire.counts.tube, 14);
        let before = r.server_counts();
        let now = r.now();
        let effects = r.fa.on_equipped(SERIAL, now);
        r.emit(effects, before);
        r.owner.draw_ready = r.tick + 173; // initial Equip frame36/25
        r.owner.pump_event = Some(r.tick + 96); // initial Pump frame20/25
        r.advance(300);
        assert_eq!(r.owner.projected(r.tick).total(), 14);
        // Six live pairs take the authoritatively loaded count 14→12→...→2.
        // Each physical pump transfers two from tube without changing total.
        for expected in [12, 10, 8, 6, 4, 2] {
            let old = r.owner.local_pumps;
            r.pair();
            r.wait_pump(old);
            assert_eq!(r.owner.wire.counts.total(), expected);
            if expected != 2 || !fast_last {
                let local_tick = r.tick;
                r.settle(expected);
                // Log exact rendered integer samples surrounding Pump and TTL.
                let changed: Vec<_> = r
                    .hud_samples
                    .iter()
                    .copied()
                    .filter(|(t, _)| *t >= local_tick && *t <= r.tick)
                    .fold(Vec::new(), |mut v, x| {
                        if v.last().is_none_or(|(_, last)| *last != x.1) {
                            v.push(x);
                        }
                        v
                    });
                eprintln!("  expected stable HUD={expected}, observed model sequence={changed:?}");
            }
        }
        // In the fast variant pull at the actual owner PumpIdle edge, not at
        // an arbitrary server time. For a stale chamber=0 prediction this is
        // a native dry click with no local Fire/BulletShotEvent, but live server.
        r.pair();
        r.settle(0);
        assert_eq!(r.fired, 14);
        assert_eq!(r.observer_events, 14);
        // The six actual pump cycles retain their original observer schedule
        // and never echo a positive delay to the predicting owner.
        assert_eq!(r.observer_schedules, 6);
        assert_eq!(r.owner.schedule_receipts, 0);
        assert_eq!(r.actual_dry, 0);
        assert_eq!(r.server_counts(), (0, 0, false));
        for v in &r.owner.double_predictions {
            eprintln!(
                "  modeled extra HUD drop tick={} {}→{} auth={:?} predicted={:?}",
                v.tick,
                v.auth.total(),
                v.projected.total(),
                v.auth,
                v.projected
            );
        }
        eprintln!(
            "SUMMARY mode={mode:?} delay={delay} order={order:?} fast_last={fast_last}: owner schedule RPCs={} extra HUD drops={} dry-predicted live={} local Fire={} actual rounds={}",
            r.owner.schedule_receipts,
            r.owner.double_predictions.len(),
            r.predicted_dry_on_live,
            r.owner.local_fire_events,
            r.fired
        );
        (r.owner.double_predictions.len(), r.predicted_dry_on_live)
    }

    #[test]
    #[ignore = "requires exact privately admitted PB2 items fixture"]
    fn pb2_shotgun_owner_hud_pump_replay() {
        let mut failures = Vec::new();
        for pulls in [1, 2] {
            for delay in [0, 4, 9] {
                for order in [FrameOrder::MessagesFirst, FrameOrder::AnimationFirst] {
                    for fast_last in [false, true] {
                        let (drops, dry) = scenario(pulls, delay, order, fast_last);
                        if drops != 0 || dry != 0 {
                            failures.push((pulls, delay, order, fast_last, drops, dry));
                        }
                    }
                }
            }
        }
        // RED on stock-like duplicate owner scheduling was recorded before
        // the compatibility correction. This is still only a local modeled
        // HUD/animation contract, never original Unity acceptance.
        assert!(
            failures.is_empty(),
            "owner HUD/predicted Fire divergence: {failures:?}"
        );
    }
}
