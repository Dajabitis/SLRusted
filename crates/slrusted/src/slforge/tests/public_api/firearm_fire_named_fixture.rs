//! Paired installed SDK 2 witness for committed firearm shots and dry fires; no sockets.
use super::*;
use mirror_proto::NetworkWriter;
use sl_config::slforge::ManagedBackend;
use sl_game::firearms::{write_autosync, FirearmTemplates};
use sl_game::fpc::write_player_id;
use sl_game::inventory::item;
use sl_game::waypoints::RelativePosition;
use sl_plugin_api::{DryFired, ShotFired};

const WITNESS: &str = "witness.local.firearm-fire-named";
const OPERATIONS: [(&str, &str); 2] = [("shot;", "shot_fired"), ("dry;", "dry_fired")];

type Trace = Arc<Mutex<Vec<String>>>;

struct Evidence {
    log: PathBuf,
    native: Trace,
    managed: Vec<String>,
    subscribed: bool,
}

impl Evidence {
    fn check_managed(&self) {
        let text = std::fs::read_to_string(&self.log).expect("actual managed witness log");
        assert_eq!(text, format!("{}\n", self.managed.join("\n")));
    }

    fn phase(&mut self, f: &mut Harness, name: &str, expected: &[String]) {
        let native = std::mem::take(&mut *self.native.lock().unwrap());
        assert_eq!(native.as_slice(), expected, "native rows at {name}");
        println!("FIREARM_FIRE_PHASE {name}");
        for row in &native {
            println!("FIREARM_FIRE_NATIVE {row}");
            if self.subscribed {
                self.managed.push(format!("typed;{row}"));
            }
        }
        self.check_managed();

        let costs = f.runtime.take_cost_snapshot();
        let mut actual = costs
            .iter()
            .filter(|row| {
                OPERATIONS
                    .iter()
                    .any(|(_, operation)| row.operation.as_str() == *operation)
            })
            .map(|row| {
                assert_eq!(row.plugin_id, WITNESS);
                assert_eq!((row.rejections, row.dropped_records), (0, 0));
                (row.operation.as_str(), row.calls)
            })
            .collect::<Vec<_>>();
        let mut want = OPERATIONS
            .into_iter()
            .filter_map(|(prefix, operation)| {
                let count = expected.iter().filter(|s| s.starts_with(prefix)).count() as u64;
                (self.subscribed && count != 0).then_some((operation, count))
            })
            .collect::<Vec<_>>();
        actual.sort_unstable();
        want.sort_unstable();
        assert_eq!(actual, want, "per-route charges at {name}");
    }
}

fn at(z: f32) -> RelativePosition {
    RelativePosition {
        waypoint: 32,
        x: 0,
        y: 0,
        z: (z * 256.0) as i16,
        out_of_range: false,
    }
}

fn shot_envelope(serial: u16, action: u8) -> Vec<u8> {
    let mut cmd = NetworkWriter::new();
    cmd.write_u8(action).write_u8(0).write_u8(29).write_u8(0);
    at(0.0).write(&mut cmd);
    for component in [0.0f32, 0.0, 0.0, 1.0] {
        cmd.write_f32(component);
    }
    write_player_id(&mut cmd, 0);
    RelativePosition::NONE.write(&mut cmd);
    let mut envelope = NetworkWriter::new();
    write_autosync(&mut envelope, serial, item::GUN_FSP9, cmd.as_bytes());
    envelope.into_bytes()
}

fn pull_trigger(f: &mut Harness, serial: u16, action: u8) {
    assert!(f
        .session
        .on_autosync(PLAYER, &shot_envelope(serial, action), f.now));
    f.tick(0.2);
}

fn held(f: &Harness, serial: u16) -> (i32, i32, bool) {
    let fa = f
        .session
        .inventories()
        .unwrap()
        .firearms
        .get(serial)
        .expect("stock FSP-9 instance");
    (fa.chambered(), fa.magazine_ammo(), fa.cocked())
}

#[test]
#[ignore = "requires current Named/Greenfield Host, SDK 2 witness, local nethost and pinned PB1 assets"]
fn installed_firearm_fire_delivers_committed_shots_and_dry_fires() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let data = PathBuf::from(std::env::var_os("SLRUSTED_TEST_DATA").expect("pinned PB1 assets"));
    assert!(data.is_absolute() && data.is_dir());
    let log =
        PathBuf::from(std::env::var_os("SLFORGE_FIREARM_FIRE_LOG").expect("fresh witness log"));
    assert!(log.is_absolute() && !log.exists() && log.parent().unwrap().is_dir());
    let case = std::env::var("SLFORGE_FIREARM_FIRE_CASE").expect("explicit paired case");
    let backend = match case.as_str() {
        "active" | "idle" => ManagedBackend::Named,
        "green" | "green-idle" | "green-off" => ManagedBackend::Greenfield,
        _ => panic!("unknown firearm-fire case"),
    };
    assert_eq!(
        std::env::var("SLFORGE_PRIVATE_FIREARM_FIRE_POST")
            .ok()
            .as_deref(),
        matches!(case.as_str(), "green" | "green-idle").then_some("1"),
    );

    let (mut f, _) = Harness::with_managed_backend(false, backend);
    assert_eq!(
        f.runtime.host.as_ref().is_some_and(|host| host.is_active()),
        backend == ManagedBackend::Named
    );
    assert_eq!(
        f.runtime.greenfield.is_some(),
        backend == ManagedBackend::Greenfield
    );
    let templates = FirearmTemplates::parse(
        &std::fs::read_to_string(data.join("world/items.json")).expect("pinned items.json"),
    )
    .expect("stock firearm templates");
    let action = templates
        .get(item::GUN_FSP9)
        .expect("stock FSP-9 template")
        .action_sync_id();

    let joined = f.connect();
    assert!(joined.net_id != 0);
    f.session.set_role(
        PLAYER,
        role::FACILITY_GUARD,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
        &mut rand::thread_rng(),
    );
    f.tick(0.1);
    assert_eq!(f.session.role(PLAYER).unwrap().role, role::FACILITY_GUARD);
    let incarnation = f.session.plugin_player_incarnation(PLAYER);
    assert_ne!(incarnation, 0);
    let actor = format!(
        "{PLAYER};{};{};{incarnation}",
        joined.net_id, joined.player_id
    );
    let guns = f
        .session
        .inventory_items(PLAYER)
        .into_iter()
        .filter(|(_, ty)| *ty == item::GUN_FSP9)
        .collect::<Vec<_>>();
    assert_eq!(
        guns.len(),
        1,
        "Facility Guard loadout grants one stock FSP-9"
    );
    let serial = guns[0].0;
    assert!(
        f.session
            .on_select_item(
                PLAYER,
                &serial.to_le_bytes(),
                &f.players,
                &mut f.world,
                &mut f.server,
                f.now
            )
            .is_some(),
        "stock FSP-9 selection was refused"
    );
    {
        let fa = f
            .session
            .inventories()
            .unwrap()
            .firearms
            .get(serial)
            .expect("selected stock FSP-9");
        assert_eq!((fa.magazine_ammo(), fa.cocked()), (30, false));
    }
    for _ in 0..50 {
        f.tick(0.05);
    }
    assert_eq!(
        held(&f, serial),
        (1, 29, true),
        "stock draw chambers one round"
    );
    assert_eq!(
        f.session.inventories().unwrap().current(PLAYER),
        Some((serial, item::GUN_FSP9))
    );
    assert_eq!(
        f.session
            .inventories()
            .unwrap()
            .reserve_ammo(PLAYER, item::AMMO_9),
        30
    );

    let native: Trace = Arc::default();
    let trace = native.clone();
    let shot_watch = f
        .server
        .plugin_events()
        .subscribe::<ShotFired>(move |v| {
            trace.lock().unwrap().push(format!(
                "shot;{};{};{};{};{};{};{};{}",
                v.connection_id,
                v.net_id,
                v.player_id,
                v.player_incarnation,
                v.serial,
                v.item_type,
                v.ammo_type,
                v.bullets
            ));
        })
        .unwrap();
    let trace = native.clone();
    let dry_watch = f
        .server
        .plugin_events()
        .subscribe::<DryFired>(move |v| {
            trace.lock().unwrap().push(format!(
                "dry;{};{};{};{};{};{}",
                v.connection_id, v.net_id, v.player_id, v.player_incarnation, v.serial, v.item_type
            ));
        })
        .unwrap();
    let mut evidence = Evidence {
        log,
        native,
        managed: vec!["enable".into()],
        subscribed: matches!(case.as_str(), "active" | "green"),
    };
    evidence.check_managed();
    evidence.phase(&mut f, "draw-complete", &[]);

    let shot_row = format!(
        "shot;{PLAYER};{};{};{incarnation};{};{};{};1",
        joined.net_id,
        joined.player_id,
        u32::from(serial),
        item::GUN_FSP9,
        item::AMMO_9
    );
    let dry_row = format!(
        "dry;{PLAYER};{};{};{incarnation};{};{}",
        joined.net_id,
        joined.player_id,
        u32::from(serial),
        item::GUN_FSP9
    );

    pull_trigger(&mut f, serial, action);
    assert_eq!(held(&f, serial), (1, 28, true));
    evidence.phase(
        &mut f,
        "first-committed-shot",
        std::slice::from_ref(&shot_row),
    );

    assert!(f
        .session
        .on_autosync(PLAYER, &shot_envelope(serial, action), f.now));
    f.tick(0.3);
    assert_eq!(
        held(&f, serial),
        (1, 28, true),
        "timed-out shot request must not fire"
    );
    evidence.phase(&mut f, "stale-timed-out-request", &[]);

    f.tick(0.2);
    f.tick(0.5);
    assert_eq!(
        held(&f, serial),
        (1, 28, true),
        "idle ticks must not re-emit a shot"
    );
    evidence.phase(&mut f, "idle-ticks-after-shot", &[]);

    let foreign = (1..=u16::MAX)
        .find(|s| {
            f.session
                .inventory_items(PLAYER)
                .iter()
                .all(|(owned, _)| owned != s)
        })
        .expect("unused serial");
    assert_ne!(foreign, serial);
    assert!(f
        .session
        .on_autosync(PLAYER, &shot_envelope(foreign, action), f.now));
    f.tick(0.2);
    assert_eq!(
        held(&f, serial),
        (1, 28, true),
        "foreign serial command must not fire"
    );
    evidence.phase(&mut f, "stale-foreign-serial", &[]);

    for index in 2..=29 {
        pull_trigger(&mut f, serial, action);
        evidence.phase(
            &mut f,
            &format!("committed-shot-{index}"),
            std::slice::from_ref(&shot_row),
        );
    }
    assert_eq!(
        held(&f, serial),
        (1, 0, true),
        "29 live shots leave one chambered round"
    );
    assert_eq!(
        f.session
            .inventories()
            .unwrap()
            .reserve_ammo(PLAYER, item::AMMO_9),
        30
    );

    f.runtime.shutdown_with_bus(f.server.plugin_events());
    assert!(f.runtime.shutdown);
    assert!(f.runtime.host.is_none() && f.runtime.greenfield.is_none());
    evidence.subscribed = false;
    evidence.managed.push("disable".into());
    evidence.check_managed();

    pull_trigger(&mut f, serial, action);
    assert_eq!(
        held(&f, serial),
        (0, 0, true),
        "retired native shot consumes the last round"
    );
    evidence.phase(
        &mut f,
        "retired-native-shot",
        std::slice::from_ref(&shot_row),
    );

    pull_trigger(&mut f, serial, action);
    assert_eq!(
        held(&f, serial),
        (0, 0, false),
        "retired native dry pull commits no shot"
    );
    evidence.phase(&mut f, "retired-native-dry", std::slice::from_ref(&dry_row));

    f.tick(0.2);
    evidence.phase(&mut f, "retired-idle-tick", &[]);

    for key in [shot_watch, dry_watch] {
        assert!(f.server.plugin_events().unsubscribe(key));
    }
    println!("FIREARM_FIRE_PASS case={case} actor={actor} serial={serial} shots=30 dry=2");
}

#[test]
#[ignore = "requires pinned pre-544 SDK 2 Host.Game and exact firearm-fire witness"]
fn old_firearm_fire_post_offer_is_refused() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    assert_eq!(
        std::env::var("SLFORGE_PRIVATE_FIREARM_FIRE_POST").as_deref(),
        Ok("1")
    );
    let path = |name| PathBuf::from(std::env::var_os(name).expect(name));
    let log = path("SLFORGE_FIREARM_FIRE_LOG");
    assert!(log.is_absolute() && log.parent().unwrap().is_dir() && !log.exists());
    let root = path("SLFORGE_PUBLIC_API_FIXTURE").canonicalize().unwrap();
    let scope = ManagedScope {
        plugins: root.join("plugins"),
        dependencies: vec![],
        configs: root.join("configs"),
        data: root.join("data"),
        embedded_root: None,
    };
    let settings = SlForgeSettings {
        enabled: true,
        mode: Default::default(),
        plugins: scope.plugins.clone(),
        managed_backend: ManagedBackend::Greenfield,
        host: path("SLFORGE_GAMEPLAY_HOST").canonicalize().unwrap(),
        nethost: path("SLFORGE_NETHOST").canonicalize().unwrap(),
    };
    let mut server = MirrorServer::new(Default::default());
    assert!(Runtime::start(&settings, vec![scope], &mut server).is_none());
    assert_eq!(std::fs::read_to_string(log).unwrap(), "enable\ndisable\n");
    println!("FIREARM_FIRE_OLD_REFUSED_AND_RETIRED");
}
