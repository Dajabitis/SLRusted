//! Passive NVD enrollment and real committed ADS events through embedded CoreCLR.
use super::*;
use sl_game::firearms::{FirearmTemplates, write_autosync};

#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod ads_empty_boot;

const PILOT: &str = "example.nvd-ads-pilot";
const WAITING: &str = "NVD ADS: waiting (0).";
const NOT_ENROLLED: &str = "NVD ADS: not enrolled.";

struct Com18 {
    serial: u16,
    ads_module: u8,
}

impl Com18 {
    fn equip(f: &mut Harness, ads_module: u8) -> Self {
        let inventory = f.session.inventories_mut().unwrap();
        let serial = inventory
            .give(
                PLAYER,
                item::GUN_COM18,
                1,
                &f.players,
                &mut f.world,
                &mut f.server,
                f.now,
            )
            .expect("fixture COM18 grant");
        let equipped = Self { serial, ads_module };
        equipped.select(f);
        equipped
    }

    fn select(&self, f: &mut Harness) {
        f.session
            .inventories_mut()
            .unwrap()
            .select_serial(PLAYER, self.serial, &f.players, &mut f.world)
            .unwrap();
        f.tick(0.01);
        for _ in 0..20 {
            f.tick(0.1); // Let the normal draw phase settle.
        }
        self.assert_held(f);
        assert!(!self.aimed(f), "newly selected firearm starts un-aimed");
    }

    fn assert_held(&self, f: &Harness) {
        assert_eq!(
            f.session.inventories().unwrap().current(PLAYER),
            Some((self.serial, item::GUN_COM18))
        );
    }

    fn aimed(&self, f: &Harness) -> bool {
        f.session
            .inventories()
            .unwrap()
            .firearms
            .get(self.serial)
            .unwrap()
            .inaccuracy
            .ads_target()
    }

    fn request(&self, f: &mut Harness, aim: bool) {
        self.assert_held(f);
        let mut input = mirror_proto::NetworkWriter::new();
        write_autosync(
            &mut input,
            self.serial,
            item::GUN_COM18,
            &[self.ads_module, u8::from(aim)],
        );
        assert!(f.session.on_autosync(PLAYER, input.as_bytes(), f.now));
    }

    fn commit(&self, f: &mut Harness, aim: bool) {
        self.request(f, aim);
        f.tick(0.1);
        assert_eq!(self.aimed(f), aim, "native aim state did not commit");
    }
}

fn status(f: &mut Harness) -> String {
    f.command(Sender::Player(PLAYER), "nvd-ads-pilot status")
}

fn enroll(f: &mut Harness) {
    assert_eq!(
        f.command(Sender::Player(PLAYER), "nvd-ads-pilot enroll"),
        "NVD ADS enrollment queued."
    );
    assert_eq!(
        status(f),
        NOT_ENROLLED,
        "enrollment must wait for the owner drain"
    );
    f.drain();
    assert_eq!(status(f), WAITING, "no synthetic ADS state at enrollment");
}

fn assign(f: &mut Harness, role: i8) {
    f.session.set_role(
        PLAYER,
        role,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
        &mut rand::thread_rng(),
    );
    assert_eq!(f.session.role(PLAYER).unwrap().role, role);
    f.tick(0.01);
}

fn pb1_com18_ads_module() -> u8 {
    let data = PathBuf::from(std::env::var_os("SLRUSTED_TEST_DATA").expect("pinned PB1 fixtures"));
    let items = std::fs::read_to_string(data.join("world/items.json")).expect("PB1 items");
    let firearms = FirearmTemplates::parse(&items).unwrap();
    firearms
        .get(item::GUN_COM18)
        .and_then(|template| template.ads_sync_id())
        .expect("PB1 COM18 ADS module")
}

#[test]
#[ignore = "run slforge/tests/run-nvd-ads-pilot.ps1 with the local .NET 10 nethost"]
fn csharp_nvd_ads_pilot_observes_committed_edges_and_retires() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let (mut f, _) = Harness::with_map();
    assert!(f.runtime.greenfield.is_some());
    let ads_module = pb1_com18_ads_module();
    f.connect();
    assign(&mut f, role::SCIENTIST);

    let first = Com18::equip(&mut f, ads_module);
    assert_eq!(status(&mut f), NOT_ENROLLED);
    first.commit(&mut f, true); // Same appearance alone is not this pilot's explicit binding.
    assert_eq!(status(&mut f), NOT_ENROLLED);
    first.commit(&mut f, false);
    enroll(&mut f);
    first.request(&mut f, true);
    assert_eq!(
        status(&mut f),
        WAITING,
        "input alone is not a committed edge"
    );
    f.tick(0.1);
    assert!(first.aimed(&f));
    assert_eq!(status(&mut f), "NVD ADS: on (1).");
    first.commit(&mut f, true);
    assert_eq!(
        status(&mut f),
        "NVD ADS: on (1).",
        "held input repeated the edge"
    );
    first.commit(&mut f, false);
    assert_eq!(status(&mut f), "NVD ADS: off (2).");
    first.commit(&mut f, true);
    assert_eq!(status(&mut f), "NVD ADS: on (3).");

    let _ = f
        .session
        .inventories_mut()
        .unwrap()
        .select_serial(PLAYER, 0, &f.players, &mut f.world);
    f.tick(0.1);
    assert!(f.session.inventories().unwrap().current(PLAYER).is_none());
    assert_eq!(
        status(&mut f),
        NOT_ENROLLED,
        "holster must retire the binding"
    );

    first.select(&mut f);
    enroll(&mut f);
    first.commit(&mut f, true);
    assert_eq!(status(&mut f), "NVD ADS: on (1).");
    let previous_life = f.session.plugin_player_incarnation(PLAYER);
    assign(&mut f, role::CLASS_D);
    assert_ne!(f.session.plugin_player_incarnation(PLAYER), previous_life);
    assert_eq!(
        status(&mut f),
        NOT_ENROLLED,
        "role change leaked the old pilot state"
    );

    let replacement = Com18::equip(&mut f, ads_module);
    enroll(&mut f);
    replacement.commit(&mut f, true);
    assert_eq!(status(&mut f), "NVD ADS: on (1).");
    f.host("slforge reload example.nvd-ads-pilot");
    f.drain();
    assert_eq!(
        status(&mut f),
        NOT_ENROLLED,
        "new generation inherited pilot state"
    );
    assert!(replacement.aimed(&f), "pilot or reload changed native ADS");
    enroll(&mut f);
    replacement.commit(&mut f, false); // Enrollment while already aimed waits for the real falling edge.
    assert_eq!(status(&mut f), "NVD ADS: off (1).");

    f.host("slforge unload example.nvd-ads-pilot");
    f.drain();
    assert!(
        f.runtime
            .greenfield
            .as_ref()
            .unwrap()
            .plugin_roster(Some(PILOT))
            .is_err()
    );
    replacement.commit(&mut f, true);
    replacement.assert_held(&f);
    assert!(
        !f.runtime.has_pending_work(),
        "a retired generation queued work"
    );
    f.runtime.shutdown_with_bus(f.server.plugin_events());
    assert!(f.runtime.shutdown);
    println!("SLFORGE_NVD_ADS_PILOT_VERIFIED=1");
}

#[cfg(feature = "greenfield-game-interop")]
#[test]
#[ignore = "requires pinned no-socket game inputs and a single assembled Host.GameContracts component"]
fn greenfield_committed_ads_reaches_collectible_subscriber() {
    use sl_plugin_api::FirearmAdsChanged;

    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let (mut f, _) = Harness::with_map_options(false);
    let joined = f.connect();
    assign(&mut f, role::SCIENTIST);
    let gun = Com18::equip(&mut f, pb1_com18_ads_module());
    let owner = super::greenfield_view_fixture::attach_real_probe(&f);
    let captured = Arc::new(std::sync::Mutex::new(Vec::new()));
    let observations = Arc::clone(&captured);
    let observer = f.server.plugin_events().subscribe(move |event: &mut FirearmAdsChanged| {
        let mut entries = observations.lock().unwrap();
        entries.push(*event);
        println!(
            "GREENFIELD_ADS_NATIVE conn={} net={} player={} inc={} item_type={} serial={} aimed={} count={}",
            event.connection_id, event.net_id, event.player_id, event.player_incarnation,
            event.item_type, event.serial, u8::from(event.aimed), entries.len()
        );
    }).unwrap();
    let callbacks = Arc::clone(&f.runtime.game_api.as_ref().unwrap().borrow().callbacks);
    let route = owner.subscribe_ads(f.server.plugin_events(), &callbacks);
    gun.request(&mut f, true);
    assert!(
        captured.lock().unwrap().is_empty(),
        "raw input is not a committed ADS edge"
    );
    f.tick(0.1);
    assert!(gun.aimed(&f));
    gun.commit(&mut f, true);
    assert_eq!(
        captured.lock().unwrap().len(),
        1,
        "duplicate input repeated a native edge"
    );
    gun.commit(&mut f, false);
    let expected = FirearmAdsChanged {
        connection_id: PLAYER,
        net_id: joined.net_id,
        player_id: joined.player_id,
        player_incarnation: f.session.plugin_player_incarnation(PLAYER),
        serial: gun.serial,
        item_type: item::GUN_COM18,
        aimed: true,
    };
    assert_eq!(
        &*captured.lock().unwrap(),
        &[
            expected,
            FirearmAdsChanged {
                aimed: false,
                ..expected
            }
        ]
    );
    owner.finish();
    gun.commit(&mut f, true);
    assert_eq!(
        captured.lock().unwrap()[2..],
        [expected],
        "native state must still advance after retire"
    );
    assert!(
        !f.server.plugin_events().unsubscribe(route),
        "the first post-retirement dispatch must prune the scoped route"
    );
    assert!(f.server.plugin_events().unsubscribe(observer));
    f.runtime.shutdown_with_bus(f.server.plugin_events());
    assert!(f.runtime.shutdown);
    println!("GREENFIELD_ADS_RETIRED expected_managed=2 native=3");
}

#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
#[test]
#[ignore = "requires pinned production GameHost, AdsOwnerWitness and private plugin scope"]
fn greenfield_runtime_starts_and_stops_a_single_committed_ads_owner() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let (mut game, _) = Harness::with_map_options(false);
    assert!(game.runtime.greenfield.is_some());
    assert!(
        game.runtime.take_cost_snapshot().is_empty(),
        "startup is not the price of an ADS event"
    );

    let joined = game.connect();
    assign(&mut game, role::SCIENTIST);
    let gun = Com18::equip(&mut game, pb1_com18_ads_module());
    let committed = Arc::new(std::sync::Mutex::new(Vec::new()));
    let observations = Arc::clone(&committed);
    let observer = game.server.plugin_events().subscribe(move |value: &mut sl_plugin_api::FirearmAdsChanged| {
        observations.lock().unwrap().push(*value);
        println!("GREENFIELD_BOOT_NATIVE conn={} net={} player={} inc={} item_type={} serial={} aimed={}",
            value.connection_id, value.net_id, value.player_id, value.player_incarnation,
            value.item_type, value.serial, u8::from(value.aimed));
    }).unwrap();

    gun.request(&mut game, true);
    assert!(committed.lock().unwrap().is_empty());
    game.tick(0.1);
    assert!(gun.aimed(&game));
    gun.commit(&mut game, true);
    gun.commit(&mut game, false);
    let expected = sl_plugin_api::FirearmAdsChanged {
        connection_id: PLAYER,
        net_id: joined.net_id,
        player_id: joined.player_id,
        player_incarnation: game.session.plugin_player_incarnation(PLAYER),
        serial: gun.serial,
        item_type: item::GUN_COM18,
        aimed: true,
    };
    assert_eq!(
        &*committed.lock().unwrap(),
        &[
            expected,
            sl_plugin_api::FirearmAdsChanged {
                aimed: false,
                ..expected
            }
        ]
    );

    let costs = game.runtime.take_cost_snapshot();
    let [cost] = costs.as_slice() else {
        panic!("expected exactly one plugin/operation accounting entry")
    };
    assert_eq!(
        (cost.plugin_id.as_str(), cost.operation.as_str(), cost.calls),
        ("witness.ads", "firearm_ads_changed", 2)
    );
    assert!(cost.total_ns >= cost.max_ns && cost.max_ns > 0);
    assert_eq!((cost.rejections, cost.dropped_records), (0, 0));
    println!(
        "GREENFIELD_BOOT_COST plugin={} operation={} calls={} total_ns={} max_ns={}",
        cost.plugin_id, cost.operation, cost.calls, cost.total_ns, cost.max_ns
    );

    game.runtime.shutdown_with_bus(game.server.plugin_events());
    assert!(game.runtime.shutdown && game.runtime.greenfield.is_none());
    assert!(!RUNTIME_ACTIVE.load(Ordering::Acquire));
    TOKENS.with(|tokens| assert!(tokens.borrow().is_empty()));
    gun.commit(&mut game, true);
    assert_eq!(&committed.lock().unwrap()[2..], &[expected]);
    assert!(game.server.plugin_events().unsubscribe(observer));
    println!("GREENFIELD_BOOT_STOP owner_released=1 native_edges=3 charged_before_stop=2");
}
