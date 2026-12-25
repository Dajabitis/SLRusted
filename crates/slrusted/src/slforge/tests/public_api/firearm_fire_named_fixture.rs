//! Paired installed SDK 2 witness for stock firearm shots and dry fires; no sockets.
use super::*;
use mirror_proto::NetworkWriter;
use sl_game::firearms::{ArchetypeTemplate, FirearmTemplates, write_autosync};
use sl_game::fpc::write_player_id;
use sl_game::inventory::item;
use sl_game::waypoints::RelativePosition;
use sl_plugin_api::{BeforeDamage, DryFired, ShotFired};

const WITNESS: &str = "witness.local.firearm-fire-named";
const OPERATIONS: [(&str, &str); 2] = [("shot;", "shot_fired"), ("dry;", "dry_fired")];
const SECOND: ConnectionId = 2;
const THIRD: ConnectionId = 3;

type Trace = Arc<Mutex<Vec<String>>>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Counters {
    phases: u64,
    native_shot: u64,
    native_dry: u64,
    native_damage: u64,
    typed_shot: u64,
    typed_dry: u64,
    cost_shot: u64,
    cost_dry: u64,
}

struct Evidence {
    log: PathBuf,
    native: Trace,
    managed: Vec<String>,
    subscribed: bool,
    counts: Counters,
}

impl Evidence {
    fn check_managed(&self) {
        let text = std::fs::read_to_string(&self.log).expect("actual managed witness log");
        assert_eq!(text, format!("{}\n", self.managed.join("\n")));
    }

    fn phase(&mut self, f: &mut Harness, name: &str, expected: &[String]) {
        self.counts.phases += 1;
        let native = std::mem::take(&mut *self.native.lock().unwrap());
        assert_eq!(native.as_slice(), expected, "native rows at {name}");
        println!("FIREARM_FIRE_PHASE {name}");
        for row in &native {
            println!("FIREARM_FIRE_NATIVE {row}");
            if row.starts_with("shot;") {
                self.counts.native_shot += 1;
                if self.subscribed {
                    self.managed.push(format!("typed;{row}"));
                    self.counts.typed_shot += 1;
                }
            } else if row.starts_with("dry;") {
                self.counts.native_dry += 1;
                if self.subscribed {
                    self.managed.push(format!("typed;{row}"));
                    self.counts.typed_dry += 1;
                }
            } else if row.starts_with("damage;") {
                // The witness subscribes only to ShotFired and DryFired; the
                // native BeforeDamage row proves phase order without typed cost.
                self.counts.native_damage += 1;
            } else {
                panic!("unexpected native row at {name}: {row}");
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
        for (operation, calls) in &actual {
            match *operation {
                "shot_fired" => self.counts.cost_shot += *calls,
                "dry_fired" => self.counts.cost_dry += *calls,
                _ => {}
            }
        }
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
    write_autosync(&mut envelope, serial, item::GUN_AK, cmd.as_bytes());
    envelope.into_bytes()
}

fn pull_trigger(f: &mut Harness, conn: ConnectionId, serial: u16, action: u8) {
    assert!(
        f.session
            .on_autosync(conn, &shot_envelope(serial, action), f.now)
    );
    f.tick(0.2);
}

fn held(f: &Harness, serial: u16) -> (i32, i32, bool) {
    let fa = f
        .session
        .inventories()
        .unwrap()
        .firearms
        .get(serial)
        .expect("stock AK instance");
    (fa.chambered(), fa.magazine_ammo(), fa.cocked())
}

fn reserve(f: &Harness, conn: ConnectionId, ammo: i32) -> u16 {
    f.session.inventories().unwrap().reserve_ammo(conn, ammo)
}

fn stock_ak(f: &Harness, conn: ConnectionId) -> u16 {
    let guns = f
        .session
        .inventory_items(conn)
        .into_iter()
        .filter(|(_, ty)| *ty == item::GUN_AK)
        .collect::<Vec<_>>();
    assert_eq!(
        guns.len(),
        1,
        "Chaos Conscript loadout grants one stock GunAK"
    );
    guns[0].0
}

fn place(f: &mut Harness, conn: ConnectionId, location: [f32; 3]) {
    assert!(f.session.teleport(conn, location, &mut f.server, f.now));
    assert_eq!(f.session.role(conn).expect("live role").position, location);
}

// Only the explicitly admitted same-build local diagnostic fixture; no
// ordinary world/authorization, original-client or production admission.
fn verify_pb2_firearm_fixture() {
    use sha2::{Digest, Sha256};
    use std::fs;

    fn sha(bytes: &[u8]) -> String {
        format!("{:x}", Sha256::digest(bytes))
    }
    assert_eq!(
        std::env::var("SLRUSTED_STRICT_FIXTURES").as_deref(),
        Ok("1")
    );
    let root = PathBuf::from(
        std::env::var_os("SLRUSTED_TEST_DATA").expect("explicit scoped PB2 diagnostic root"),
    );
    assert!(root.is_absolute() && root.is_dir());
    let root = root.canonicalize().expect("canonical scoped PB2 root");
    let pins = [
        (
            "schema/schema.json",
            "e058b413aa472839fa7b408e96c0cbd9ed7ec481e7b6ea235fd4f2acd2af7214",
        ),
        (
            "world/cassie.json",
            "c6b057f5c04c454928cd6c3148214e087bfc2d0d2f096f7905b0114873aee7f7",
        ),
        (
            "world/chopper.json",
            "3c45ac1a9fb80cf073d20097b765bc9c121d56451e5f1169f81cb17febb3d987",
        ),
        (
            "world/colliders.json",
            "eec0c81657dafe40b1b9aad9f2ca93badf0f2894a26bb1190f6c62d13862ab8a",
        ),
        (
            "world/disguises.json",
            "d473f74cae94f82a0cbb4f13e2c5e948cafe4609eac9433316c7e6f2671ecace",
        ),
        (
            "world/elevators.json",
            "d17c8be8846e42d6f19208600211442ab4788bef6264952747460e50959b14c9",
        ),
        (
            "world/emergency.json",
            "1d770359ecf9c162aa54c03c4b50eea38d8cb923d274e302d8140a69c19c88e7",
        ),
        (
            "world/identities.json",
            "3f9084fa9f9b201ecfa8ff7b722ca76800c155a2e86abec3418afd8e642c0420",
        ),
        (
            "world/items.json",
            "9f10fa091c5b152bd5b765977602d8afe64509bbe3b38fc62c1c7e97e89279e8",
        ),
        (
            "world/locker_anim.json",
            "41ca8dc2af7a1c412e0ceedf61222b4f99052d9ed1628d0a9ecd9e32fb4ddf67",
        ),
        (
            "world/mapgen.json",
            "9e3eb76017b6a8eceaf08c33faee5523618d06abf0305d309f36b7723b07a39c",
        ),
        (
            "world/roles.json",
            "99c56d6cecf7a888056937663ba627be7a42fbdc40ef0fb7159166ff64ffeb3c",
        ),
        (
            "world/server_roles.json",
            "588e3fb58789e6989bc1e30792d5d7fb344b84300da1d5cbd940f25757bcaf09",
        ),
    ];
    let verify_pins = || {
        for &(rel, pin) in &pins {
            let p = root.join(rel);
            assert!(p.canonicalize().unwrap().starts_with(&root));
            assert_eq!(sha(&fs::read(p).unwrap()), pin, "scoped PB2 file {rel}");
        }
    };
    verify_pins();
}

#[test]
#[ignore = "requires exact local PB2 diagnostic fixture, current Greenfield Host, SDK witness and nethost"]
fn installed_pb2_firearm_fire_delivers_committed_shots_and_dry_fires() {
    installed_firearm_fire_with_fixture(true);
}

#[test]
#[ignore = "requires current Named/Greenfield Host, SDK 2 witness, local nethost and pinned PB1 assets"]
fn installed_firearm_fire_delivers_committed_shots_and_dry_fires() {
    installed_firearm_fire_with_fixture(false);
}

fn installed_firearm_fire_with_fixture(pb2: bool) {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    if pb2 {
        verify_pb2_firearm_fixture();
        println!("FIREARM_FIRE_PB2_SCOPED build=27538155 authority_admitted=false");
    }
    let data = PathBuf::from(std::env::var_os("SLRUSTED_TEST_DATA").expect(if pb2 {
        "explicit pinned PB2 diagnostic fixture"
    } else {
        "pinned PB1 assets"
    }));
    assert!(data.is_absolute() && data.is_dir());
    let log =
        PathBuf::from(std::env::var_os("SLFORGE_FIREARM_FIRE_LOG").expect("fresh witness log"));
    assert!(log.is_absolute() && !log.exists() && log.parent().unwrap().is_dir());
    let case = std::env::var("SLFORGE_FIREARM_FIRE_CASE").expect("explicit paired case");
    assert!(
        matches!(case.as_str(), "green" | "green-idle" | "green-off"),
        "unknown installed case {case}"
    );
    let delivers = matches!(case.as_str(), "active" | "green");
    assert_eq!(
        std::env::var("SLFORGE_PRIVATE_FIREARM_FIRE_POST")
            .ok()
            .as_deref(),
        matches!(case.as_str(), "green" | "green-idle").then_some("1"),
    );

    let (mut f, _) = Harness::with_map_options(false);
    assert!(f.runtime.greenfield.is_some());
    let items = std::fs::read_to_string(data.join("world/items.json")).expect(if pb2 {
        "pinned scoped PB2 items.json"
    } else {
        "pinned PB1 items.json"
    });
    let templates = FirearmTemplates::parse(&items).expect("stock firearm templates");
    let ak = templates.get(item::GUN_AK).expect("stock GunAK template");
    assert_eq!((ak.item_type, ak.ammo_type), (item::GUN_AK, item::AMMO_762));
    match &ak.archetype {
        ArchetypeTemplate::Automatic(t) => {
            // Pinned PB1 world/items.json (SHA-256
            // 184C24D380ACA04ADEC15A1860C9DE0E9899BDF4D21F3963850E9D4A977F8218)
            // item 40 GunAK: AutomaticActionModule slot 0, reloader slot 1,
            // magazine slot 12 capacity 30 / ammo 28, MagLocksBolt=0, OpenBolt=0,
            // ChamberSize=1, BaseFireRate=8.5.
            assert_eq!((t.action, t.reloader, t.magazine), (0, 1, 12));
            assert_eq!(
                (t.capacity, t.ammo_type, t.chamber_size),
                (30, item::AMMO_762, 1)
            );
            assert_eq!(t.fire_rate, 8.5);
            assert!(
                !t.open_bolt && !t.mag_locks_bolt,
                "stock GunAK must reach the empty-trigger DryFired branch without bolt lock"
            );
        }
        other => panic!("stock GunAK is not automatic: {other:?}"),
    }
    let action = ak.action_sync_id();

    let joined1 = f.connect();
    let joined2 = f.connect_at(SECOND);
    let joined3 = f.connect_at(THIRD);
    assert!(joined1.net_id != 0 && joined2.net_id != 0 && joined3.net_id != 0);
    for (conn, role_id) in [
        (PLAYER, role::CHAOS_CONSCRIPT),
        (SECOND, role::SCIENTIST),
        (THIRD, role::CHAOS_CONSCRIPT),
    ] {
        f.session.set_role(
            conn,
            role_id,
            &f.players,
            &mut f.world,
            &mut f.server,
            f.now,
            &mut rand::thread_rng(),
        );
        assert_eq!(f.session.role(conn).expect("role state").role, role_id);
    }
    f.tick(0.1);
    let inc1 = f.session.plugin_player_incarnation(PLAYER);
    let inc2 = f.session.plugin_player_incarnation(SECOND);
    let inc3 = f.session.plugin_player_incarnation(THIRD);
    assert!(inc1 != 0 && inc2 != 0 && inc3 != 0);
    let actor1 = format!("{PLAYER};{};{};{inc1}", joined1.net_id, joined1.player_id);
    let actor3 = format!("{THIRD};{};{};{inc3}", joined3.net_id, joined3.player_id);

    let serial = stock_ak(&f, PLAYER);
    let retired_serial = stock_ak(&f, THIRD);
    assert_ne!(serial, retired_serial);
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
        "stock GunAK selection was refused for the live actor"
    );
    assert!(
        f.session
            .on_select_item(
                THIRD,
                &retired_serial.to_le_bytes(),
                &f.players,
                &mut f.world,
                &mut f.server,
                f.now
            )
            .is_some(),
        "stock GunAK selection was refused for the retired-control actor"
    );
    for _ in 0..60 {
        f.tick(0.05);
    }
    assert_eq!(
        held(&f, serial),
        (1, 29, true),
        "stock GunAK draw chambers one round"
    );
    assert_eq!(reserve(&f, PLAYER, item::AMMO_762), 120);
    assert_eq!(
        f.session.inventories().unwrap().current(PLAYER),
        Some((serial, item::GUN_AK))
    );
    assert_eq!(held(&f, retired_serial), (1, 29, true));
    assert_eq!(reserve(&f, THIRD, item::AMMO_762), 120);
    assert_eq!(
        f.session.inventories().unwrap().current(THIRD),
        Some((retired_serial, item::GUN_AK))
    );
    let live_rounds = held(&f, serial).0 + held(&f, serial).1;
    assert_eq!(live_rounds, 30, "chambered plus stock magazine capacity");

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
    let trace = native.clone();
    let damage_watch = f
        .server
        .plugin_events()
        .subscribe::<BeforeDamage>(move |v| {
            trace.lock().unwrap().push(format!(
                "damage;{};{:?};{};{};{}",
                v.victim(),
                v.attacker(),
                v.victim_role(),
                v.victim_incarnation(),
                v.attacker_incarnation()
            ));
        })
        .unwrap();
    let mut evidence = Evidence {
        log,
        native,
        managed: vec!["enable".into()],
        subscribed: delivers,
        counts: Counters::default(),
    };
    evidence.check_managed();
    evidence.phase(&mut f, "draw-complete", &[]);

    let shooter_pos = f.session.role(PLAYER).expect("live shooter").position;
    assert!(shooter_pos.iter().all(|v| v.is_finite()));
    assert!(!f.session.config.friendly_fire);
    assert!(sl_game::roles::is_enemy(
        f.session.team_of(PLAYER),
        f.session.team_of(SECOND),
    ));
    // The pinned Scientist torso center is about 0.353 above the role origin.
    // Offset it into the standing camera plane, using the ordinary teleport.
    let target_pos = [shooter_pos[0], shooter_pos[1] + 0.275, shooter_pos[2] + 1.0];
    place(&mut f, SECOND, target_pos);
    place(
        &mut f,
        THIRD,
        [shooter_pos[0] + 50.0, shooter_pos[1], shooter_pos[2]],
    );

    let shot_row = format!(
        "shot;{PLAYER};{};{};{inc1};{};{};{};1",
        joined1.net_id,
        joined1.player_id,
        u32::from(serial),
        item::GUN_AK,
        item::AMMO_762
    );
    let dry_row = format!(
        "dry;{PLAYER};{};{};{inc1};{};{}",
        joined1.net_id,
        joined1.player_id,
        u32::from(serial),
        item::GUN_AK
    );
    let damage_row = format!(
        "damage;{SECOND};{:?};{};{inc2};{inc1}",
        Some(PLAYER),
        role::SCIENTIST
    );
    let retired_shot_row = format!(
        "shot;{THIRD};{};{};{inc3};{};{};{};1",
        joined3.net_id,
        joined3.player_id,
        u32::from(retired_serial),
        item::GUN_AK,
        item::AMMO_762
    );
    let retired_dry_row = format!(
        "dry;{THIRD};{};{};{inc3};{};{}",
        joined3.net_id,
        joined3.player_id,
        u32::from(retired_serial),
        item::GUN_AK
    );

    let target_health_before = f.session.health(SECOND).expect("live target health").health;
    assert_eq!(target_health_before, 100.0);
    pull_trigger(&mut f, PLAYER, serial, action);
    assert_eq!(held(&f, serial), (1, 28, true));
    // ShotFired (#21) is dispatched in Session::process_firearms before
    // self.fire() resolves hitscan; the hit's BeforeDamage hook runs afterwards
    // in the same tick. This proves ordering before hit/damage resolution only.
    evidence.phase(
        &mut f,
        "first-shot-before-damage-hook",
        &[shot_row.clone(), damage_row],
    );
    assert!(f.session.role(SECOND).expect("live target").is_alive());
    assert_eq!(f.session.role(SECOND).unwrap().role, role::SCIENTIST);
    let target_health_after = f.session.health(SECOND).expect("live target health").health;
    assert!(
        target_health_after < target_health_before,
        "first shot must resolve damage after the #21 hook"
    );

    place(
        &mut f,
        SECOND,
        [shooter_pos[0] + 100.0, shooter_pos[1], shooter_pos[2]],
    );

    assert!(
        f.session
            .on_autosync(PLAYER, &shot_envelope(serial, action), f.now)
    );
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
    assert!(
        f.session
            .on_autosync(PLAYER, &shot_envelope(foreign, action), f.now)
    );
    f.tick(0.2);
    assert_eq!(
        held(&f, serial),
        (1, 28, true),
        "foreign serial command must not fire"
    );
    evidence.phase(&mut f, "stale-foreign-serial", &[]);

    for index in 2..=live_rounds {
        pull_trigger(&mut f, PLAYER, serial, action);
        evidence.phase(
            &mut f,
            &format!("committed-shot-{index}"),
            std::slice::from_ref(&shot_row),
        );
    }
    assert_eq!(
        held(&f, serial),
        (0, 0, true),
        "all stock live rounds consumed; unlocked AK stays cocked"
    );
    assert_eq!(reserve(&f, PLAYER, item::AMMO_762), 120);

    pull_trigger(&mut f, PLAYER, serial, action);
    assert_eq!(
        held(&f, serial),
        (0, 0, false),
        "empty live trigger commits DryFired and drops the hammer"
    );
    assert_eq!(
        reserve(&f, PLAYER, item::AMMO_762),
        120,
        "DryFired must not change ammunition"
    );
    evidence.phase(
        &mut f,
        "live-empty-dry-fired",
        std::slice::from_ref(&dry_row),
    );

    pull_trigger(&mut f, PLAYER, serial, action);
    assert_eq!(
        held(&f, serial),
        (0, 0, false),
        "uncocked trigger rejection must not commit a second DryFired"
    );
    assert_eq!(reserve(&f, PLAYER, item::AMMO_762), 120);
    evidence.phase(&mut f, "uncocked-empty-trigger-rejected", &[]);

    let live = evidence.counts;
    assert_eq!(live.native_shot, live_rounds as u64);
    assert_eq!(live.native_dry, 1);
    assert_eq!(live.native_damage, 1);
    let typed_live = if delivers { live_rounds as u64 } else { 0 };
    let dry_live = if delivers { 1 } else { 0 };
    assert_eq!((live.typed_shot, live.cost_shot), (typed_live, typed_live));
    assert_eq!((live.typed_dry, live.cost_dry), (dry_live, dry_live));

    f.runtime.shutdown_with_bus(f.server.plugin_events());
    assert!(f.runtime.shutdown);
    assert!(f.runtime.greenfield.is_none());
    evidence.subscribed = false;
    evidence.managed.push("disable".into());
    evidence.check_managed();
    assert!(
        evidence.native.lock().unwrap().is_empty(),
        "shutdown produced a firearm fact"
    );

    assert_eq!(held(&f, retired_serial), (1, 29, true));
    let retired_rounds = held(&f, retired_serial).0 + held(&f, retired_serial).1;
    assert_eq!(retired_rounds, 30);
    let before_retired = evidence.counts;
    for index in 1..=retired_rounds {
        pull_trigger(&mut f, THIRD, retired_serial, action);
        evidence.phase(
            &mut f,
            &format!("retired-native-shot-{index}"),
            std::slice::from_ref(&retired_shot_row),
        );
    }
    assert_eq!(
        held(&f, retired_serial),
        (0, 0, true),
        "retired stock AK remains cocked after its last round"
    );
    assert_eq!(reserve(&f, THIRD, item::AMMO_762), 120);
    pull_trigger(&mut f, THIRD, retired_serial, action);
    assert_eq!(
        held(&f, retired_serial),
        (0, 0, false),
        "retired empty trigger commits native DryFired"
    );
    assert_eq!(reserve(&f, THIRD, item::AMMO_762), 120);
    evidence.phase(
        &mut f,
        "retired-native-dry",
        std::slice::from_ref(&retired_dry_row),
    );
    pull_trigger(&mut f, THIRD, retired_serial, action);
    assert_eq!(held(&f, retired_serial), (0, 0, false));
    evidence.phase(&mut f, "retired-uncocked-trigger-rejected", &[]);
    f.tick(0.2);
    evidence.phase(&mut f, "retired-idle-tick", &[]);

    let after_retired = evidence.counts;
    let retired_shots = after_retired.native_shot - before_retired.native_shot;
    let retired_drys = after_retired.native_dry - before_retired.native_dry;
    assert_eq!(retired_shots, retired_rounds as u64);
    assert_eq!(retired_drys, 1);
    assert_eq!(
        after_retired.native_damage, before_retired.native_damage,
        "retired shots must not hit a target"
    );
    assert_eq!(
        (after_retired.typed_shot, after_retired.typed_dry),
        (before_retired.typed_shot, before_retired.typed_dry),
        "retired facts reached typed delivery"
    );
    assert_eq!(
        (after_retired.cost_shot, after_retired.cost_dry),
        (before_retired.cost_shot, before_retired.cost_dry),
        "retired facts were charged"
    );

    for key in [shot_watch, dry_watch, damage_watch] {
        assert!(f.server.plugin_events().unsubscribe(key));
    }
    if pb2 {
        verify_pb2_firearm_fixture();
    }
    println!(
        "FIREARM_FIRE_PASS case={case} live_actor={actor1} live_serial={serial} \
         live_shots={} live_dry={} live_damage_hooks={} retired_actor={actor3} \
         retired_serial={retired_serial} retired_shots={retired_shots} \
         retired_dry={retired_drys} typed={} costs={} phases={}",
        live.native_shot,
        live.native_dry,
        live.native_damage,
        after_retired.typed_shot + after_retired.typed_dry,
        after_retired.cost_shot + after_retired.cost_dry,
        after_retired.phases,
    );
}

#[test]
#[ignore = "requires genuine pre-544 d153 Greenfield Host with old option gates and exact firearm-fire witness"]
fn old_firearm_fire_post_offer_is_refused() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    assert_eq!(
        std::env::var("SLFORGE_PRIVATE_FIREARM_FIRE_POST").as_deref(),
        Ok("1")
    );
    // A genuine d153 Host offers the full old 528-byte profile only with the
    // old option gates enabled; the refusal must be attributable to the new
    // 544-byte offer request rather than to a shorter old table.
    assert_eq!(
        std::env::var("SLFORGE_PRIVATE_ROUND_OBSERVATIONS").as_deref(),
        Ok("1")
    );
    assert_eq!(
        std::env::var("SLFORGE_PRIVATE_VOICE_OBSERVATIONS").as_deref(),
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
        dotnet_root: None,
        enabled: true,
        mode: Default::default(),
        plugins: scope.plugins.clone(),

        host: path("SLFORGE_GAMEPLAY_HOST").canonicalize().unwrap(),
        nethost: path("SLFORGE_NETHOST").canonicalize().unwrap(),
    };
    let mut server = MirrorServer::new(Default::default());
    println!("FIREARM_FIRE_OLD_ON_ATTEMPT old_gates=round,voice new_flag=1");
    assert!(Runtime::start(&settings, vec![scope], &mut server).is_none());
    assert_eq!(std::fs::read_to_string(log).unwrap(), "enable\ndisable\n");
    println!("FIREARM_FIRE_OLD_REFUSED_AND_RETIRED");
}

#[test]
#[ignore = "requires genuine pre-544 d153 Greenfield Host with old option gates and exact firearm-fire witness"]
fn old_host_off_control_without_firearm_flag_starts() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    assert_ne!(
        std::env::var("SLFORGE_PRIVATE_FIREARM_FIRE_POST")
            .ok()
            .as_deref(),
        Some("1")
    );
    assert_eq!(
        std::env::var("SLFORGE_PRIVATE_ROUND_OBSERVATIONS").as_deref(),
        Ok("1")
    );
    assert_eq!(
        std::env::var("SLFORGE_PRIVATE_VOICE_OBSERVATIONS").as_deref(),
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
        dotnet_root: None,
        enabled: true,
        mode: Default::default(),
        plugins: scope.plugins.clone(),

        host: path("SLFORGE_GAMEPLAY_HOST").canonicalize().unwrap(),
        nethost: path("SLFORGE_NETHOST").canonicalize().unwrap(),
    };
    let mut server = MirrorServer::new(Default::default());
    let mut runtime = Runtime::start(&settings, vec![scope], &mut server)
        .expect("old Host with old gates must start with the new firearm flag off");
    assert!(runtime.greenfield.is_some());
    runtime.shutdown_with_bus(server.plugin_events());
    assert!(runtime.shutdown);
    assert_eq!(std::fs::read_to_string(log).unwrap(), "enable\ndisable\n");
    println!("FIREARM_FIRE_OLD_OFF_CONTROL_PASS");
}
