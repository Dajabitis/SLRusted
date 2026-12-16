//! Passive NVD enrollment and real committed ADS events through embedded CoreCLR.
use super::*;
use sl_game::firearms::{FirearmTemplates, write_autosync};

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

#[test]
#[ignore = "run slforge/tests/run-nvd-ads-pilot.ps1 with the local .NET 8 nethost"]
fn csharp_nvd_ads_pilot_observes_committed_edges_and_retires() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let (mut f, _) = Harness::with_map();
    assert!(f.runtime.host.as_ref().is_some_and(|host| host.is_active()));
    let data = PathBuf::from(std::env::var_os("SLRUSTED_TEST_DATA").expect("pinned PB1 fixtures"));
    let items = std::fs::read_to_string(data.join("world/items.json")).expect("PB1 items");
    let firearms = FirearmTemplates::parse(&items).unwrap();
    let ads_module = firearms
        .get(item::GUN_COM18)
        .and_then(|template| template.ads_sync_id())
        .expect("PB1 COM18 ADS module");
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
    let host = f.runtime.host.as_ref().unwrap();
    assert_eq!(host.command_text(7, PILOT), Err("not found".to_owned()));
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
