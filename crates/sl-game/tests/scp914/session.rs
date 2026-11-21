use std::{path::Path, sync::Arc};

use super::*;
use crate::firearms::Effect;
use crate::inventory::{Inventories, ItemData, item};
use crate::player::{PlayerConfig, PlayerFactory};
use crate::roles::role;
use crate::scp914::{Config, Instance, Recipes, interact, knob, mode};
use crate::spawnpoints::{HumanRoleData, RoleSpawnpoints};
use crate::waypoints::Waypoints;
use sl_physics::data::{ColliderFile, WorldBuilder};

const OWNER: ConnectionId = 1;
const ROTATION: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

fn assert_output_position(actual: [f32; 3], expected: [f32; 3]) {
    // The player path uses the serialized RelativePosition before spawning overflow.
    assert!(
        sqr_distance(actual, expected) < 0.01f32.powi(2),
        "{actual:?} vs {expected:?}"
    );
}

struct Fixture {
    session: Session,
    players: Players,
    server: MirrorServer,
    world: World,
    doors: Doors,
    config: Config,
}

impl Fixture {
    fn new(physics: bool) -> Option<Self> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let [schema, identities, roles, items, colliders] = [
            "schema/schema.json",
            "world/identities.json",
            "world/roles.json",
            "world/items.json",
            "world/colliders.json",
        ]
        .map(|path| root.join(path));
        if [&schema, &identities, &roles, &items]
            .iter()
            .any(|path| !path.exists())
            || (physics && !colliders.exists())
        {
            eprintln!("skipped: need extracted SCP-914 and pickup fixtures");
            return None;
        }
        let templates_schema = Arc::new(sl_proto::Schema::load(&schema).unwrap());
        let templates = sl_proto::Templates::load(&templates_schema, &identities).unwrap();
        let items_json = std::fs::read_to_string(&items).unwrap();
        let roles: Vec<HumanRoleData> =
            serde_json::from_slice(&std::fs::read(roles).unwrap()).unwrap();
        let mut rng = rand::thread_rng();
        let mut session = Session::new(
            Default::default(),
            templates_schema.clone(),
            RoleSpawnpoints::new(&roles, &sl_mapgen::Facility::default(), &mut rng),
            Waypoints::from_net_ids(vec![(1, [0.0; 3])]),
            None,
            20,
        );
        session.set_inventories(Inventories::new(ItemData::parse(&items_json).unwrap()));
        session.set_scp914_recipes(
            Recipes::from_items_value(&serde_json::from_str(&items_json).unwrap()).unwrap(),
        );
        let database = sl_world::ItemDatabase::load(&items, &schema).unwrap();
        for (item_type, item) in database.available(0) {
            if let Some(template) = item
                .pickup
                .as_ref()
                .and_then(|p| p.asset_id)
                .and_then(|id| templates.prefabs.get(&id))
            {
                session.add_pickup_template(item_type, template.clone(), Some(item.weight.kg()));
            }
        }
        if physics {
            let colliders = ColliderFile::load(&colliders).unwrap();
            session.set_physics(WorldBuilder::new(&colliders).build_with_dynamics().unwrap());
            assert!(
                session
                    .physics()
                    .and_then(sl_physics::PhysicsWorld::dynamics)
                    .is_some()
            );
        }
        let template = templates
            .scene
            .iter()
            .chain(templates.prefabs.values())
            .chain(templates.nested.values())
            .find(|template| template.behaviour_index(SCRIPT).is_some())
            .expect("regenerate identities.json with SCP-914");
        let mut world = World::new();
        let mut server = MirrorServer::new(Default::default());
        let station_id = world.spawn(
            &mut server,
            crate::objects::instantiate(template),
            None,
            0.0,
        );
        let station =
            Instance::from_template(station_id, template, [0.0; 3], ROTATION, Vec::new(), true)
                .unwrap();
        let config = Config::from_template(template).unwrap().0;
        session.scp914 = Some(station);
        let mut players = Players::new(
            PlayerFactory::new(
                templates_schema.clone(),
                &templates,
                PlayerConfig::default(),
                0,
            )
            .unwrap(),
            "salt".into(),
        );
        server.on_connected(OWNER, 0.0);
        players
            .on_add_player(&mut world, &mut server, OWNER, 0.0)
            .unwrap();
        session.on_player_added(OWNER);
        session.set_role(
            OWNER,
            role::CLASS_D,
            &players,
            &mut world,
            &mut server,
            0.0,
            &mut rng,
        );
        Some(Self {
            session,
            players,
            world,
            server,
            doors: Doors::new(templates_schema),
            config,
        })
    }

    fn station(&self) -> &Instance {
        self.session.scp914.as_ref().unwrap()
    }

    fn pickup(&mut self, item_type: i32, position: [f32; 3], locked: bool) -> u32 {
        let weight = self.session.searches.template(item_type).unwrap().1;
        self.session
            .place_pickup(
                &SpawnedPickup {
                    item_type,
                    position,
                    rotation: ROTATION,
                    weight,
                    locked,
                    source: PickupSource::Spawnpoint("test".into()),
                    deferred: None,
                },
                &mut self.world,
                &mut self.server,
                0.0,
            )
            .unwrap()
    }

    fn give(&mut self, item_type: i32) -> u16 {
        self.session
            .inventories_mut()
            .unwrap()
            .give(
                OWNER,
                item_type,
                1,
                &self.players,
                &mut self.world,
                &mut self.server,
                0.0,
            )
            .unwrap()
    }

    fn cycle(&mut self, setting: u8, mode: u8) {
        let config = Config {
            mode,
            ..self.config
        };
        let controller = &mut self.session.scp914.as_mut().unwrap().controller;
        *controller = crate::scp914::Controller::new(config, setting, true).unwrap();
        assert_eq!(
            controller.interact(interact::ACTIVATE, None),
            Some(crate::scp914::Event::BeginCycle)
        );
        let mut previous = 0.0;
        for time in [
            config.door_close_time,
            config.item_upgrade_time,
            config.door_open_time,
            config.total_sequence_time,
        ] {
            self.session.update_scp914(
                &self.players,
                &mut self.world,
                &mut self.server,
                &mut self.doors,
                time,
                time - previous,
            );
            previous = time;
        }
        assert!(!self.station().controller.upgrading());
    }
}

#[test]
fn scp914_converts_loaded_weapon_at_chamber_boundary_without_leaking_the_old_body() {
    let Some(mut f) = Fixture::new(true) else {
        return;
    };
    let center = f.station().intake_position;
    let offset = f.station().intake_half_extents()[0];
    let edge = add(center, [offset + 0.001, 0.0, 0.0]);
    assert!(!f.station().contains(edge));
    let original = f.pickup(item::GUN_FSP9, edge, false);
    let outside = f.pickup(item::GUN_FSP9, add(center, [offset + 1.0, 0.0, 0.0]), false);
    let locked = f.pickup(item::GUN_FSP9, center, true);
    let serial = f.session.searches.pickup_serial(original).unwrap();
    let rounds = f
        .session
        .inventories
        .as_ref()
        .unwrap()
        .firearms
        .scp914_ammo(serial)
        .unwrap()
        .1;
    assert!(rounds > 0);
    f.cycle(knob::FINE, mode::DROPPED);
    assert!(f.world.get(original).is_none());
    assert!(f.world.get(outside).is_some() && f.world.get(locked).is_some());
    let output = f.session.searches.pickup_views(&f.world);
    let gun = output
        .iter()
        .find(|p| p.item_type == item::GUN_CROSSVEC)
        .unwrap();
    let ammo = output.iter().find(|p| p.item_type == item::AMMO_9).unwrap();
    assert_eq!(ammo.saved_ammo, Some(rounds));
    assert_eq!(gun.position, f.station().move_to_output(edge));
    let inv = f.session.inventories.as_ref().unwrap();
    assert!(inv.firearms.get(serial).is_none());
    assert_eq!(inv.firearms.get(gun.serial).unwrap().magazine_ammo(), 0);
    f.session.update_pickup_dynamics(
        &mut f.world,
        &mut f.server,
        f.config.total_sequence_time,
        0.0,
    );
    let sim = f.session.physics().unwrap().dynamics().unwrap();
    assert!(sim.motion(original).is_none());
    assert!(sim.motion(gun.net_id).is_some());
    assert!(sim.motion(ammo.net_id).is_some());
    assert!(sim.motion(outside).is_some());
    assert!(output.iter().all(|p| p.serial != serial));
}

#[test]
fn scp914_recharges_the_same_disruptor_serial_on_the_ground_and_in_inventory() {
    let Some(mut f) = Fixture::new(false) else {
        return;
    };
    let intake = f.station().intake_position;
    assert!(f.session.teleport(OWNER, intake, &mut f.server, 0.0));
    let ground = f.pickup(item::PARTICLE_DISRUPTOR, intake, false);
    let ground_serial = f.session.searches.pickup_serial(ground).unwrap();
    let held = f.give(item::PARTICLE_DISRUPTOR);
    let inv = f.session.inventories_mut().unwrap();
    for serial in [held, ground_serial] {
        inv.initialize_pickup(serial, item::PARTICLE_DISRUPTOR, AddReason::StartingItem);
        assert_eq!(inv.firearms.get(serial).unwrap().magazine_ammo(), 0);
    }
    inv.take_outbox();
    f.cycle(knob::FINE, mode::DROPPED_AND_INVENTORY);
    assert_eq!(
        f.session.searches.pickup_serial(ground),
        Some(ground_serial)
    );
    assert_output_position(
        f.world.get(ground).unwrap().position,
        f.station().output_position,
    );
    let inv = f.session.inventories_mut().unwrap();
    assert!(inv.contains_serial(held));
    let max = inv
        .firearms
        .templates
        .get(item::PARTICLE_DISRUPTOR)
        .unwrap()
        .ammo_max(0);
    assert!(max > 0);
    let messages = inv.take_outbox();
    for serial in [held, ground_serial] {
        assert_eq!(inv.firearms.get(serial).unwrap().magazine_ammo(), max);
        assert!(messages.iter().any(|out| out.serial == serial && matches!(&out.effect,
            Effect::Rpc { payload, .. } if payload.len() == 7 && payload[1..3] == serial.to_le_bytes() && payload[3..] == (max + 1).to_le_bytes())));
    }
}

#[test]
fn scp914_places_upgrade_overflow_near_the_player() {
    let Some(mut f) = Fixture::new(false) else {
        return;
    };
    let intake = f.station().intake_position;
    assert!(f.session.teleport(OWNER, intake, &mut f.server, 0.0));
    let source = f.give(item::SCP1344);
    while f
        .session
        .inventories_mut()
        .unwrap()
        .give(
            OWNER,
            item::COIN,
            1,
            &f.players,
            &mut f.world,
            &mut f.server,
            0.0,
        )
        .is_some()
    {}
    f.cycle(knob::ONE_TO_ONE, mode::DROPPED_AND_INVENTORY);
    let inventory = f.session.inventories.as_ref().unwrap();
    assert!(!inventory.contains_serial(source));
    assert!(
        inventory
            .items(OWNER)
            .iter()
            .any(|&(_, kind)| kind == item::GRENADE_FLASH)
    );
    let pickups = f.session.searches.pickup_views(&f.world);
    assert_eq!(pickups.len(), 1);
    assert_eq!(pickups[0].item_type, item::ADRENALINE);
    assert_output_position(pickups[0].position, f.station().output_position);
}

#[test]
fn scp914_rerolls_the_same_weapon_without_unloading_or_replacing_it() {
    let Some(mut f) = Fixture::new(false) else {
        return;
    };
    let id = f.pickup(item::GUN_FSP9, f.station().intake_position, false);
    let serial = f.session.searches.pickup_serial(id).unwrap();
    let inv = f.session.inventories_mut().unwrap();
    let ammo = inv.firearms.scp914_ammo(serial).unwrap();
    inv.take_outbox();
    f.cycle(knob::ONE_TO_ONE, mode::DROPPED);
    assert_eq!(f.session.searches.pickup_serial(id), Some(serial));
    assert_output_position(
        f.world.get(id).unwrap().position,
        f.station().output_position,
    );
    assert_eq!(f.session.searches.pickup_views(&f.world).len(), 1);
    let inv = f.session.inventories_mut().unwrap();
    assert_eq!(inv.firearms.scp914_ammo(serial), Some(ammo));
    let code = inv.firearms.attachment_code(serial).unwrap();
    assert!(inv.take_outbox().iter().any(|out| out.serial == serial
        && matches!(out.effect, Effect::AttachmentCode(sent_code) if sent_code == code)));
}

#[test]
fn scp914_adds_armor_results_even_when_another_armor_is_carried() {
    let Some(mut f) = Fixture::new(false) else {
        return;
    };
    let intake = f.station().intake_position;
    assert!(f.session.teleport(OWNER, intake, &mut f.server, 0.0));
    let light = f.give(item::ARMOR_LIGHT);
    let combat = f.give(item::ARMOR_COMBAT);
    f.cycle(knob::FINE, mode::DROPPED_AND_INVENTORY);
    let inv = f.session.inventories.as_ref().unwrap();
    assert!(!inv.contains_serial(light));
    assert!(!inv.contains_serial(combat));
    let armor: Vec<_> = inv
        .items(OWNER)
        .into_iter()
        .filter_map(|(_, kind)| inv.is_armor(kind).then_some(kind))
        .collect();
    assert_eq!(armor, [item::ARMOR_COMBAT, item::ARMOR_HEAVY]);
    assert!(f.session.searches.pickup_views(&f.world).is_empty());
}
