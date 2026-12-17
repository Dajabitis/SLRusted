//! SCP-268 and SCP-021-J through `Session`: the hat's use, invisibility window, holster and
//! cooldown, and the Christmas item that replaces the artificial health with the evil process.
//! Needs the extracted data (skipped otherwise).

use std::path::Path;
use std::sync::Arc;

use mirror_proto::{NetworkWriter, message_id, unbatch, unpack};
use sl_game::damage::{Attacker, DamageHandler, Kind};
use sl_game::firearms::{AUTOSYNC_MESSAGE, read_autosync};
use sl_game::inventory::{Inventories, ItemData, item};
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_game::seasonal::holiday;
use sl_game::session::{Session, SessionConfig};
use sl_game::spawnpoints::{HumanRoleData, RoleSpawnpoints};
use sl_game::waypoints::Waypoints;
use sl_mapgen::{MapGenData, MapGenerator};
use sl_net::world::World;
use sl_net::{MirrorServer, ServerConfig};

struct Setup {
    session: Session,
    players: Players,
    world: World,
    server: MirrorServer,
    now: f64,
}

fn request(serial: u16, start: bool) -> Vec<u8> {
    let mut w = NetworkWriter::new();
    w.write_u8(if start { 0 } else { 1 }).write_u16(serial);
    w.into_bytes()
}

fn setup() -> Option<Setup> {
    setup_with_holiday(holiday::NONE)
}

fn setup_with_holiday(active_holiday: i32) -> Option<Setup> {
    let root = std::env::var_os("SLRUSTED_TEST_DATA").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"),
        std::path::PathBuf::from,
    );
    if !root.join("world/items.json").exists() {
        return None;
    }
    let schema = Arc::new(sl_proto::Schema::load(&root.join("schema/schema.json")).unwrap());
    let templates =
        sl_proto::Templates::load(&schema, &root.join("world/identities.json")).unwrap();
    let data =
        ItemData::parse(&std::fs::read_to_string(root.join("world/items.json")).unwrap()).unwrap();
    let map_data = MapGenData::load(root.join("world/mapgen.json")).unwrap();
    let facility = MapGenerator::new(&map_data).unwrap().generate(12345);
    let roles: Vec<HumanRoleData> =
        serde_json::from_str(&std::fs::read_to_string(root.join("world/roles.json")).unwrap())
            .unwrap();
    let mut rng = rand::thread_rng();
    let mut session = Session::new(
        SessionConfig {
            active_holiday,
            ..SessionConfig::default()
        },
        schema.clone(),
        RoleSpawnpoints::new(&roles, &facility, &mut rng),
        Waypoints::from_net_ids(vec![]),
        None,
        20,
    );
    session.set_inventories(Inventories::new(data));
    let mut server = MirrorServer::new(ServerConfig::default());
    let mut world = World::new();
    let mut players = Players::new(
        PlayerFactory::new(schema, &templates, PlayerConfig::default(), active_holiday).unwrap(),
        "salt".into(),
    );
    players.spawn_host(&mut world, &mut server, 0.0).unwrap();
    server.on_connected(1, 0.0);
    players
        .on_add_player(&mut world, &mut server, 1, 0.0)
        .unwrap()
        .unwrap();
    session.on_player_added(1);
    session.set_role(1, 1, &players, &mut world, &mut server, 0.0, &mut rng);
    session.update(&players, &mut world, &mut server, &[], 0.0);
    Some(Setup {
        session,
        players,
        world,
        server,
        now: 0.0,
    })
}

impl Setup {
    fn step(&mut self, now: f64) {
        self.now = now;
        self.session
            .update(&self.players, &mut self.world, &mut self.server, &[], now);
    }

    /// Gives `item_type`, selects it and starts its use.
    fn use_item(&mut self, item_type: i32, now: f64) -> bool {
        self.use_item_with_level_time(item_type, now, now)
    }

    fn use_item_with_level_time(&mut self, item_type: i32, now: f64, level_now: f64) -> bool {
        self.session.inventories_mut().unwrap().give(
            1,
            item_type,
            1,
            &self.players,
            &mut self.world,
            &mut self.server,
            now,
        );
        let serial = self
            .session
            .inventories()
            .unwrap()
            .items(1)
            .iter()
            .rev()
            .find(|(_, held)| *held == item_type)
            .unwrap()
            .0;
        let mut w = NetworkWriter::new();
        w.write_u16(serial);
        assert!(
            self.session
                .inventories_mut()
                .unwrap()
                .select(1, w.as_bytes(), &self.players, &mut self.world)
                .is_some(),
            "the item is selected"
        );
        self.session.on_usable_with_simulation(
            1,
            &request(serial, true),
            &mut self.server,
            now,
            level_now,
        )
    }

    /// `CustomPlayerEffects.<name>`'s intensity on connection 1.
    fn intensity(&self, name: &str) -> u8 {
        let component = self
            .players
            .factory
            .component_index("PlayerEffectsController")
            .unwrap() as usize;
        let index = self.players.factory.effect_index(name).unwrap();
        self.world
            .get(self.players.get(1).unwrap().net_id)
            .unwrap()
            .components[component]
            .state()
            .lists[0]
            .items()[index][0]
    }
}

fn hurt(
    session: &mut Session,
    players: &Players,
    world: &mut World,
    server: &mut MirrorServer,
    now: f64,
    damage: f32,
) {
    let handler = DamageHandler {
        attacker: Some(Attacker {
            net_id: 0,
            player_id: 0,
            nickname: "test".into(),
            role: 0,
            unit_name_id: 0,
        }),
        damage,
        kind: Kind::Scp { translation: 16 },
    };
    session.deal_damage(1, handler, None, players, world, server, now);
}

#[test]
fn scp268_turns_the_owner_invisible_and_holsters_the_hat() {
    let Some(mut s) = setup() else {
        return;
    };
    // `UseTime` 1.3: the use completes at 1.4 and starts the invisibility.
    assert!(s.use_item(item::SCP268, 0.0));
    s.step(1.0);
    assert_eq!(s.intensity("CustomPlayerEffects.Invisible"), 0);
    s.step(1.5);
    assert_eq!(s.intensity("CustomPlayerEffects.Invisible"), 1);
    assert!(
        s.session.inventories().unwrap().current(1).is_some(),
        "the hat stays in the hands while it is worn"
    );

    // The fifteen second stopwatch ends at 16.5: the effect goes and `ServerSelectItem(0)`
    // holsters the hat, which also starts its two minute cooldown.
    s.step(16.4);
    assert_eq!(s.intensity("CustomPlayerEffects.Invisible"), 1);
    s.step(16.6);
    assert_eq!(s.intensity("CustomPlayerEffects.Invisible"), 0);
    assert_eq!(s.session.inventories().unwrap().current(1), None);

    // The hat cannot start again before the cooldown runs out; a later use works.
    assert!(s.use_item(item::SCP268, 20.0));
    s.step(21.5);
    assert_eq!(s.intensity("CustomPlayerEffects.Invisible"), 0);
    assert!(s.use_item(item::SCP268, 137.0));
    s.step(138.5);
    assert_eq!(s.intensity("CustomPlayerEffects.Invisible"), 1);
}

#[test]
fn pb1_scp268_reselect_sends_owner_cooldown_without_use_input() {
    let mut s = setup().expect("required PB1 SCP-268 fixtures");
    s.server.set_ready(1);
    s.server.on_connected(2, 0.0);
    s.server.set_ready(2);
    assert!(s.use_item(item::SCP268, 0.0));
    let serial = s.session.inventories().unwrap().current(1).unwrap().0;
    s.step(1.5);
    s.step(16.6);
    assert_eq!(s.session.inventories().unwrap().current(1), None);

    let select = |s: &mut Setup, serial: u16| {
        s.session.on_select_item(
            1,
            &serial.to_le_bytes(),
            &s.players,
            &mut s.world,
            &mut s.server,
            s.now,
        )
    };
    let cooldowns = |s: &mut Setup| {
        s.server.flush(s.now);
        let mut result = Vec::new();
        while let Some(tx) = s.server.poll_transmit() {
            for msg in unbatch(&tx.data).unwrap().1 {
                let (id, body) = unpack(msg).unwrap();
                if id == message_id(sl_game::scp268::COOLDOWN) {
                    result.push((
                        tx.conn,
                        u16::from_le_bytes(body[..2].try_into().unwrap()),
                        f32::from_le_bytes(body[2..].try_into().unwrap()),
                    ));
                }
            }
        }
        result
    };
    s.step(20.0);
    assert!(cooldowns(&mut s).is_empty());
    assert_eq!(select(&mut s, serial), Some((serial, item::SCP268)));
    assert_eq!(cooldowns(&mut s), [(1, serial, 101.5)]);
    assert_eq!(s.intensity("CustomPlayerEffects.Invisible"), 0);
    assert_eq!(select(&mut s, serial), None);
    assert!(
        cooldowns(&mut s).is_empty(),
        "unchanged selection is not an equip"
    );

    assert_eq!(select(&mut s, 0), Some((0, -1)));
    s.step(137.0);
    assert_eq!(select(&mut s, serial), Some((serial, item::SCP268)));
    assert_eq!(cooldowns(&mut s), [(1, serial, -15.5)]);
}

#[test]
fn pb1_scp268_holster_clears_wear_immediately_without_resetting_cooldown() {
    let mut s = setup().expect("required PB1 SCP-268 fixtures");
    s.server.set_ready(1);
    assert!(s.use_item(item::SCP268, 0.0));
    let hat = s.session.inventories().unwrap().current(1).unwrap().0;
    s.step(1.5);
    let wearable = |s: &Setup| {
        let (_, message) = s
            .session
            .inventories()
            .unwrap()
            .armor_snapshots(&s.players)
            .into_iter()
            .find(|(conn, _)| *conn == 1)
            .unwrap();
        let (_, body) = unpack(&message).unwrap();
        body[4] & 1 != 0
    };
    let select = |s: &mut Setup, serial: u16| {
        s.session.on_select_item(
            1,
            &serial.to_le_bytes(),
            &s.players,
            &mut s.world,
            &mut s.server,
            s.now,
        )
    };
    assert!(wearable(&s));
    assert_eq!(s.intensity("CustomPlayerEffects.Invisible"), 1);
    assert_eq!(select(&mut s, hat), None);
    assert_eq!(select(&mut s, u16::MAX), None);
    assert!(wearable(&s));
    assert_eq!(s.intensity("CustomPlayerEffects.Invisible"), 1);

    s.session.inventories_mut().unwrap().give(
        1,
        item::MEDKIT,
        1,
        &s.players,
        &mut s.world,
        &mut s.server,
        s.now,
    );
    let medkit = s
        .session
        .inventories()
        .unwrap()
        .items(1)
        .iter()
        .find(|(_, ty)| *ty == item::MEDKIT)
        .unwrap()
        .0;
    assert_eq!(select(&mut s, medkit), Some((medkit, item::MEDKIT)));
    assert_eq!(s.intensity("CustomPlayerEffects.Invisible"), 0);
    assert!(!wearable(&s));
    s.step(6.5);
    assert_eq!(
        s.session.inventories().unwrap().current(1),
        Some((medkit, item::MEDKIT))
    );
    assert_eq!(select(&mut s, hat), Some((hat, item::SCP268)));
    s.server.flush(s.now);
    let mut cooldowns = Vec::new();
    while let Some(tx) = s.server.poll_transmit() {
        for msg in unbatch(&tx.data).unwrap().1 {
            let (id, body) = unpack(msg).unwrap();
            if id == message_id(sl_game::scp268::COOLDOWN) {
                cooldowns.push((
                    tx.conn,
                    u16::from_le_bytes(body[..2].try_into().unwrap()),
                    f32::from_le_bytes(body[2..].try_into().unwrap()),
                ));
            }
        }
    }
    assert_eq!(cooldowns, [(1, hat, 115.0)]);
    println!("PB1_SCP268_HOLSTER_VERIFIED=1");
}

#[test]
fn scp268_use_and_cooldown_follow_level_time_but_wear_uses_stopwatch() {
    let mut s = setup().expect("required PB1 SCP-268 fixtures");
    let step = |s: &mut Setup, real, level, dt| {
        s.session.update_with_simulation(
            &s.players,
            &mut s.world,
            &mut s.server,
            &[],
            real,
            level,
            dt,
        );
    };
    let invisible = |s: &Setup| s.intensity("CustomPlayerEffects.Invisible");
    assert!(s.use_item_with_level_time(item::SCP268, 0.0, 0.0));
    let serial = s.session.inventories().unwrap().current(1).unwrap().0;
    step(&mut s, 3.0, 0.2, 0.2);
    assert_eq!(
        invisible(&s),
        0,
        "wall time alone cannot finish using the hat"
    );
    assert!(s.session.on_usable_with_simulation(
        1,
        &request(serial, false),
        &mut s.server,
        3.0,
        0.2,
    ));
    step(&mut s, 4.0, 1.4, 1.2);
    assert_eq!(invisible(&s), 0, "cancel was inside the level-time window");

    assert!(s.session.on_usable_with_simulation(
        1,
        &request(serial, true),
        &mut s.server,
        4.0,
        1.4,
    ));
    step(&mut s, 5.0, 2.8, 1.4);
    assert_eq!(invisible(&s), 1, "using completes in level time");
    step(&mut s, 20.1, 3.0, 0.2);
    assert_eq!(invisible(&s), 0, "the worn Stopwatch still uses wall time");
    assert_eq!(s.session.inventories().unwrap().current(1), None);

    assert!(s.use_item_with_level_time(item::SCP268, 150.0, 3.0));
    step(&mut s, 152.0, 4.5, 1.5);
    assert_eq!(
        invisible(&s),
        0,
        "even elapsed wall time of over 120 seconds cannot clear level cooldown"
    );

    let serial = s.session.inventories().unwrap().current(1).unwrap().0;
    step(&mut s, 270.0, 123.0, 118.5);
    assert!(s.session.on_usable_with_simulation(
        1,
        &request(serial, true),
        &mut s.server,
        270.0,
        123.0,
    ));
    step(&mut s, 272.0, 124.5, 1.5);
    assert_eq!(
        invisible(&s),
        1,
        "the hat becomes usable after 120 level seconds"
    );
}

/// `Scp268.IsWorn` calls `EnableWearables(WearableElements.Scp268Hat)` on the server, so the
/// `WearableSyncMessage` flags carry bit 1 while the hat is worn and lose it afterwards.
#[test]
fn worn_hat_sets_the_scp268_wearable_bit() {
    let Some(mut s) = setup() else {
        return;
    };
    let wearable = |s: &Setup| {
        let snapshots = s.session.inventories().unwrap().armor_snapshots(&s.players);
        let msg = &snapshots.iter().find(|(conn, _)| *conn == 1).unwrap().1;
        let (_, bytes) = unpack(msg).unwrap();
        bytes[4] // WearableSyncMessage.Flags after the packed message id
    };

    assert_eq!(wearable(&s) & 1, 0);
    assert!(s.use_item(item::SCP268, 0.0));
    s.step(1.5);
    assert_eq!(wearable(&s) & 1, 1, "the hat is on the head");

    s.step(16.6);
    assert_eq!(
        wearable(&s) & 1,
        0,
        "the effect and the wearable end together"
    );
}

/// A role change while the hat is worn goes through the same synchronous
/// reset as a disconnect (`Scp268.OnHolstered`): the effect drops at once
/// and the personal cooldown is cleared, so after changing back the hat can
/// be worn again immediately instead of after the remaining ~120 s. The
/// cooldown half is what distinguishes this path: expiry/holster cleanups
/// in `advance` leave the cooldown running.
#[test]
fn role_change_while_worn_clears_the_hat_cooldown() {
    let Some(mut s) = setup() else {
        return;
    };
    let mut rng = rand::thread_rng();
    assert!(s.use_item(item::SCP268, 0.0));
    s.step(1.5);
    assert_eq!(s.intensity("CustomPlayerEffects.Invisible"), 1);

    // 2 = Spectator. No step/update between the role change and the read:
    // the reset runs synchronously inside `set_role`.
    s.session
        .set_role(1, 2, &s.players, &mut s.world, &mut s.server, 1.5, &mut rng);
    assert_eq!(s.intensity("CustomPlayerEffects.Invisible"), 0);

    // 1 = Class-D again, at the same moment. A cleared cooldown lets the
    // fresh hat complete its use; a surviving one would refuse the start
    // until ~121 s and the intensity would stay 0 here.
    s.session
        .set_role(1, 1, &s.players, &mut s.world, &mut s.server, 1.5, &mut rng);
    assert!(s.use_item(item::SCP268, 1.5));
    s.step(3.0);
    assert_eq!(s.intensity("CustomPlayerEffects.Invisible"), 1);
}

#[test]
fn scp021j_replaces_the_artificial_health_with_the_evil_process() {
    let Some(mut s) = setup_with_holiday(holiday::CHRISTMAS) else {
        return;
    };
    hurt(
        &mut s.session,
        &s.players,
        &mut s.world,
        &mut s.server,
        0.0,
        40.0,
    );
    // Adrenaline activates at 0.9 and adds its 40 AHP.
    assert!(s.use_item(item::ADRENALINE, 0.0));
    s.step(1.0);
    assert_eq!(s.session.health(1).unwrap().ahp.value(), 40.0);
    s.step(2.2);

    // SCP-021-J activates at 2.3 + 2.9: every artificial health process is killed and the
    // persistent 450 point one takes their place.
    assert!(s.use_item(item::SCP021J, 2.3));
    s.step(5.3);
    let health = s.session.health(1).unwrap();
    assert_eq!(health.health, 60.0);
    assert_eq!(health.ahp.value(), 450.0);

    // `MarshmallowEffect.GetDamageModifier` runs before AHP absorption (`StandardDamageHandler
    // .ApplyDamage` calls `ProcessDamage` first), so the 300 hit becomes 225; with efficacy 1
    // and no decay the persistent process takes all of it.
    hurt(
        &mut s.session,
        &s.players,
        &mut s.world,
        &mut s.server,
        5.3,
        300.0,
    );
    let health = s.session.health(1).unwrap();
    assert_eq!(health.health, 60.0);
    assert_eq!(health.ahp.value(), 225.0);
}

/// `Scp021J.OnEffectsActivated` walks `AllEffects`: twelve effects are switched off, the
/// Marshmallow Man effect is raised to intensity 1 instead, and every held marshmallow is given
/// the evil process (`ReleaseEvil`, public RPC byte 3).
#[test]
fn scp021j_disables_every_conditional_effect_and_releases_the_marshmallow_evil() {
    let Some(mut s) = setup_with_holiday(holiday::CHRISTMAS) else {
        return;
    };
    const DISABLED: [&str; 12] = [
        "BodyshotReduction",
        "Invigorated",
        "MovementBoost",
        "RainbowTaste",
        "Vitality",
        "Blurred",
        "Burned",
        "Concussed",
        "Deafened",
        "CardiacArrest",
        "Scp207",
        "AntiScp207",
    ];

    // Give the player a marshmallow, then put every effect from the C# whitelist on.
    s.session.inventories_mut().unwrap().give(
        1,
        item::MARSHMALLOW,
        1,
        &s.players,
        &mut s.world,
        &mut s.server,
        2.2,
    );
    let marshmallow = s
        .session
        .inventories()
        .unwrap()
        .items(1)
        .iter()
        .rev()
        .find(|(_, held)| *held == item::MARSHMALLOW)
        .unwrap()
        .0;
    // `StatusEffectBase.Intensity` refuses to raise a negative effect while Vitality is on,
    // so the positive marker goes last, after the negative effects and the disguise.
    for name in DISABLED
        .into_iter()
        .filter(|name| *name != "Vitality")
        .chain(std::iter::once("MarshmallowEffect"))
        .chain(std::iter::once("Vitality"))
    {
        assert!(
            s.session
                .enable_effect(1, name, 100.0, &s.players, &mut s.world),
            "{name} is a known effect"
        );
        assert_ne!(
            s.session.effect_intensity(1, name),
            0,
            "{name} is on before SCP-021-J"
        );
    }

    assert!(s.use_item(item::SCP021J, 2.3));
    s.step(5.3);

    for name in DISABLED {
        assert_eq!(
            s.session.effect_intensity(1, name),
            0,
            "SCP-021-J disables {name}"
        );
    }
    assert_eq!(
        s.session.effect_intensity(1, "MarshmallowEffect"),
        1,
        "the marshmallow effect is escalated, not disabled"
    );

    s.server.broadcast(5.3, |_| vec![]);
    let messages: Vec<Vec<u8>> = std::iter::from_fn(|| s.server.poll_transmit())
        .flat_map(|t| {
            unbatch(&t.data)
                .unwrap()
                .1
                .into_iter()
                .map(|m| m.to_vec())
                .collect::<Vec<_>>()
        })
        .collect();
    let evil = messages
        .iter()
        .filter_map(|m| {
            let (id, body) = unpack(m).ok()?;
            (id == message_id(AUTOSYNC_MESSAGE)).then(|| read_autosync(body).ok())?
        })
        .any(|(serial, item_type, data)| {
            serial == marshmallow && item_type == item::MARSHMALLOW && data == [3]
        });
    assert!(evil, "the held marshmallow receives the evil public RPC");
}
