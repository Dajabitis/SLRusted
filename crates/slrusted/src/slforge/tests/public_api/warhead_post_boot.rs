//! Installed C# witness through actual fictional game countdown/panel state; no sockets.
use super::*;
use sl_game::warhead::{self, Config};
use sl_proto::ObjectTemplate;
use std::collections::BTreeMap;
use std::sync::Mutex;

const WITNESS: &str = "witness.local.warhead-post";
const FLAG: &str = "SLFORGE_PRIVATE_WARHEAD_POST";
const OPS: [&str; 5] = [
    "warhead_started",
    "warhead_detonated",
    "warhead_cancelled",
    "warhead_lever_toggled",
    "warhead_panel_unlocked",
];
const ROT: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

fn path(k: &str) -> PathBuf {
    std::env::var_os(k).expect(k).into()
}

fn check_log(path: &Path, rows: &[String]) {
    let log = std::fs::read_to_string(path).expect("actual witness output");
    assert_eq!(
        log.lines().collect::<Vec<_>>(),
        rows.iter().map(String::as_str).collect::<Vec<_>>()
    );
}

struct Trace {
    native: Arc<Mutex<Vec<String>>>,
    rows: Vec<String>,
    log: PathBuf,
    costs: BTreeMap<String, u64>,
    delivers: bool,
}
impl Trace {
    fn check(&mut self, f: &mut Harness, phase: &str, expected: &[String]) {
        f.tick(0.0);
        let got = std::mem::take(&mut *self.native.lock().unwrap());
        assert_eq!(got.as_slice(), expected, "{phase}: real native changes");
        let mut wanted = BTreeMap::<String, u64>::new();
        if self.delivers {
            for row in &got {
                let op = match row.split(';').next().unwrap() {
                    "32" => OPS[0],
                    "33" => OPS[1],
                    "50" => OPS[2],
                    "56" => OPS[3],
                    "69" => OPS[4],
                    n => panic!("unexpected route {n}"),
                };
                *wanted.entry(op.into()).or_default() += 1;
                self.rows.push(format!("typed;{row}"));
            }
        }
        check_log(&self.log, &self.rows);
        let mut actual = BTreeMap::new();
        for row in f.runtime.take_cost_snapshot() {
            if !OPS.contains(&row.operation.as_str()) {
                continue;
            }
            assert_eq!(row.plugin_id, WITNESS);
            assert_eq!((row.rejections, row.dropped_records), (0, 0));
            *self.costs.entry(row.operation.clone()).or_default() += row.calls;
            assert!(actual.insert(row.operation, row.calls).is_none());
        }
        assert_eq!(actual, wanted, "{phase}: real owner costs");
        println!("WARHEAD_POST_PHASE {phase}");
        for row in got {
            println!("WARHEAD_POST_NATIVE {row}");
        }
        f.tick(0.0);
        assert!(
            self.native.lock().unwrap().is_empty(),
            "{phase}: duplicate on redrain"
        );
        check_log(&self.log, &self.rows);
        assert!(
            !f.runtime
                .take_cost_snapshot()
                .iter()
                .any(|c| OPS.contains(&c.operation.as_str()))
        );
    }
}

fn interact(
    f: &mut Harness,
    template: &ObjectTemplate,
    script: &str,
    panel: u32,
    origin: [f32; 3],
    collider: u8,
    distant: bool,
) {
    let point = template
        .colliders
        .iter()
        .find(|c| {
            c.collider_id == collider && c.target.as_ref().is_some_and(|t| t.script == script)
        })
        .expect("exact authored panel collider")
        .point;
    let pos = [
        origin[0] + point[0] + if distant { 50.0 } else { 0.0 },
        origin[1] + point[1],
        origin[2] + point[2],
    ];
    assert!(f.session.teleport(PLAYER, pos, &mut f.server, f.now));
    f.session
        .interact_warhead(PLAYER, panel, collider, &mut f.world, &mut f.server, f.now);
}

fn map(f: &mut Harness, dt: f64) {
    f.now += dt;
    f.session.update_map(&mut f.world, &mut f.doors, f.now);
}

fn panel_bool(
    f: &Harness,
    template: &ObjectTemplate,
    panel: u32,
    script: &str,
    name: &str,
) -> bool {
    let index = template.behaviour_index(script).unwrap();
    let slot = template.behaviours[index].sync_var_index(name).unwrap();
    f.world.get(panel).unwrap().components[index]
        .state()
        .sync_vars
        .get(slot)[0]
        != 0
}

#[test]
#[ignore = "one process per explicitly pinned no-socket installed fictional state arm"]
fn installed_stock_warhead_post_cohort() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let case = std::env::var("SLFORGE_WARHEAD_POST_CASE").expect("explicit case");
    assert_eq!(
        std::env::var(FLAG).ok().as_deref(),
        matches!(case.as_str(), "green" | "green-idle").then_some("1")
    );
    let log = path("SLFORGE_WARHEAD_POST_LOG");
    assert!(log.is_absolute() && log.parent().unwrap().is_dir() && !log.exists());
    assert!(
        matches!(case.as_str(), "green" | "green-off" | "green-idle"),
        "unknown installed case {case}"
    );
    let (mut f, _) = Harness::with_map_options(false);
    assert!(f.runtime.greenfield.is_some());
    let mut tr = Trace {
        native: Default::default(),
        rows: vec!["enable".into()],
        log,
        costs: BTreeMap::new(),
        delivers: matches!(case.as_str(), "green"),
    };
    check_log(&tr.log, &tr.rows);
    let player = f.connect();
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
    let inc = f.session.plugin_player_incarnation(PLAYER);
    assert!(player.net_id > 0 && inc != 0);
    let actor = format!("{PLAYER};{};{};{inc}", player.net_id, player.player_id);
    let assets = sl_proto::Templates::load(
        &f.schema,
        &path("SLRUSTED_TEST_DATA").join("world/identities.json"),
    )
    .unwrap();
    let controller = assets
        .scene
        .iter()
        .find(|t| t.asset_id == 180257209 && t.behaviour_index(warhead::COMPONENT).is_some())
        .expect("pinned countdown controller");
    let internal = assets
        .nested
        .values()
        .find(|t| t.asset_id == 3347789903 && t.behaviour_index(warhead::INTERNAL_PANEL).is_some())
        .expect("pinned internal panel");
    let activation = assets
        .nested
        .values()
        .find(|t| {
            t.asset_id == 3408553921 && t.behaviour_index(warhead::ACTIVATION_PANEL).is_some()
        })
        .expect("pinned activation panel");
    let caps = &activation.behaviours[activation
        .behaviour_index(warhead::ACTIVATION_PANEL)
        .unwrap()]
    .settings;
    let scanner = u8::try_from(caps["_keycardColliderId"].as_u64().unwrap()).unwrap();
    let button = u8::try_from(caps["_activatorColliderId"].as_u64().unwrap()).unwrap();
    let origin = f.session.role(PLAYER).unwrap().position;
    let core = f.world.spawn(
        &mut f.server,
        sl_game::objects::instantiate(controller),
        None,
        f.now,
    );
    let lever = f.world.spawn(
        &mut f.server,
        sl_game::objects::instantiate(internal),
        None,
        f.now,
    );
    let panel = f.world.spawn(
        &mut f.server,
        sl_game::objects::instantiate(activation),
        None,
        f.now,
    );
    assert!(
        f.session
            .set_warhead(core, controller, Config::default(), &mut f.world)
    );
    f.session
        .add_warhead_object(lever, internal, origin, ROT, f.now);
    f.session
        .add_warhead_object(panel, activation, origin, ROT, f.now);
    assert!(!panel_bool(
        &f,
        internal,
        lever,
        warhead::INTERNAL_PANEL,
        "enabled"
    ));
    assert!(!panel_bool(
        &f,
        activation,
        panel,
        warhead::ACTIVATION_PANEL,
        "_unlocked"
    ));
    macro_rules! watch {
        ($event:ident, $render:expr) => {{
            let tr = tr.native.clone();
            f.server
                .plugin_events()
                .subscribe::<sl_plugin_api::$event>(move |v| {
                    tr.lock().unwrap().push(($render)(v));
                })
                .unwrap()
        }};
    }
    let subs = [
        watch!(WarheadStarted, |v: &sl_plugin_api::WarheadStarted| format!(
            "32;{}",
            u8::from(v.automatic)
        )),
        watch!(WarheadDetonated, |_: &sl_plugin_api::WarheadDetonated| "33"
            .into()),
        watch!(
            WarheadCancelled,
            |v: &sl_plugin_api::WarheadCancelled| format!(
                "50;{};{};{};{}",
                v.connection_id, v.net_id, v.player_id, v.player_incarnation
            )
        ),
        watch!(
            WarheadLeverToggled,
            |v: &sl_plugin_api::WarheadLeverToggled| format!(
                "56;{};{};{};{};{};{}",
                v.connection_id,
                v.net_id,
                v.player_id,
                v.player_incarnation,
                v.panel_net_id,
                u8::from(v.enabled)
            )
        ),
        watch!(
            WarheadPanelUnlocked,
            |v: &sl_plugin_api::WarheadPanelUnlocked| format!(
                "69;{};{};{};{};{}",
                v.connection_id, v.net_id, v.player_id, v.player_incarnation, v.panel_net_id
            )
        ),
    ];
    let lever_input = |f: &mut Harness, id, distant| {
        interact(
            f,
            internal,
            warhead::INTERNAL_PANEL,
            lever,
            origin,
            id,
            distant,
        )
    };
    let activation_input = |f: &mut Harness, id, distant| {
        interact(
            f,
            activation,
            warhead::ACTIVATION_PANEL,
            panel,
            origin,
            id,
            distant,
        )
    };
    let in_progress = |f: &Harness| f.session.warhead().unwrap().in_progress();

    assert_eq!(
        f.session.door_permissions(PLAYER) & sl_game::doors::permission::ALPHA_WARHEAD,
        0
    );
    lever_input(&mut f, 2, true);
    activation_input(&mut f, scanner, false);
    activation_input(&mut f, button, false);
    assert!(!f.session.warhead_enabled() && !in_progress(&f));
    tr.check(&mut f, "unprivileged-or-out-of-range", &[]);
    lever_input(&mut f, 2, false);
    assert!(f.session.warhead_enabled());
    assert!(panel_bool(
        &f,
        internal,
        lever,
        warhead::INTERNAL_PANEL,
        "enabled"
    ));
    assert!(
        tr.native.lock().unwrap().is_empty(),
        "panel event escaped owner FIFO"
    );
    tr.check(&mut f, "lever-enabled", &[format!("56;{actor};{lever};1")]);
    for _ in 0..26 {
        map(&mut f, 0.02);
    }
    let inv = f.session.inventories_mut().unwrap();
    let key = inv
        .give(
            PLAYER,
            item::KEYCARD_O5,
            1,
            &f.players,
            &mut f.world,
            &mut f.server,
            f.now,
        )
        .unwrap();
    inv.select_serial(PLAYER, key, &f.players, &mut f.world)
        .unwrap();
    assert_ne!(
        f.session.door_permissions(PLAYER) & sl_game::doors::permission::ALPHA_WARHEAD,
        0
    );
    activation_input(&mut f, scanner, false);
    assert!(panel_bool(
        &f,
        activation,
        panel,
        warhead::ACTIVATION_PANEL,
        "_unlocked"
    ));
    tr.check(&mut f, "panel-unlocked", &[format!("69;{actor};{panel}")]);
    activation_input(&mut f, scanner, false);
    activation_input(&mut f, button, true);
    assert!(!in_progress(&f));
    tr.check(&mut f, "duplicate-unlock-distant-button", &[]);
    activation_input(&mut f, button, false);
    assert!(in_progress(&f));
    tr.check(&mut f, "panel-started", &["32;0".into()]);
    lever_input(&mut f, 1, false);
    assert!(!in_progress(&f));
    tr.check(&mut f, "panel-cancelled", &[format!("50;{actor}")]);
    assert!(!f.session.start_warhead(&mut f.world, f.now));
    assert!(!f.session.cancel_warhead(&mut f.world, f.now));
    tr.check(&mut f, "cooldown-and-inactive-cancel", &[]);
    map(&mut f, Config::default().cooldown + 0.1);
    assert!(f.session.start_warhead(&mut f.world, f.now));
    tr.check(&mut f, "admin-started", &["32;0".into()]);
    assert!(f.session.cancel_warhead(&mut f.world, f.now));
    tr.check(&mut f, "admin-cancelled", &["50;-1;0;0;0".into()]);
    map(&mut f, Config::default().cooldown + 0.1);
    assert!(f.session.start_warhead(&mut f.world, f.now));
    tr.check(&mut f, "final-countdown-started", &["32;0".into()]);

    // Aim at the real countdown threshold; do not force detonation or inject a fact.
    let remaining = f.session.warhead().unwrap().remaining(f.now);
    assert!(remaining > 1.0);
    map(&mut f, remaining - 0.1);
    assert!(!f.session.warhead().unwrap().detonated());
    tr.check(&mut f, "before-countdown-expiry", &[]);
    map(&mut f, 0.2);
    assert!(f.session.warhead().unwrap().detonated());
    assert!(
        tr.native.lock().unwrap().is_empty(),
        "detonation escaped deferred owner phase"
    );
    tr.check(&mut f, "detonation-owner-update", &["33".into()]);
    map(&mut f, 1.0);
    tr.check(&mut f, "detonation-no-repeat", &[]);
    assert!(f.session.warhead().unwrap().kills().is_some());
    f.runtime.shutdown_with_bus(f.server.plugin_events());
    assert!(f.runtime.shutdown && f.runtime.greenfield.is_none());
    tr.rows.push("disable".into());
    tr.delivers = false;
    // The local actor may die at the finalized map phase. The independent stock
    // countdown remains terminal after retirement; no synthetic event is generated.
    map(&mut f, 1.0);
    tr.check(&mut f, "after-stop-terminal-no-repeat", &[]);
    for sub in subs {
        assert!(f.server.plugin_events().unsubscribe(sub));
    }
    println!("WARHEAD_POST_COSTS {}", serde_json::json!(tr.costs));
    println!("WARHEAD_POST_INSTALLED case={case}");
}
