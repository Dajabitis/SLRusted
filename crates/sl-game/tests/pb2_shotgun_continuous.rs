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
                assert_eq!(to, To::All);
                self.schedules.push((self.tick, *n));
                // DBB_pump event Pump is frame 5/25, speed 1.5; stock delay
                // uses the number actually fired times 0.167s.
                self.prediction.pump_at =
                    Some(self.now() + f64::from(*n) * 0.167 + 5.0 / 25.0 / 1.5);
                events.push(format!("schedule-pump {n}"));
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
