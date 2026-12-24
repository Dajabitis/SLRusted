// Strict fixture mode (REV-0601): a missing fixture must fail instead of
// reporting a silent PASS; the default developer run still records the skip.
macro_rules! strict_fixture_missing {
    () => {{
        assert_ne!(
            std::env::var("SLRUSTED_STRICT_FIXTURES").as_deref(),
            Ok("1"),
            "missing fixture under SLRUSTED_STRICT_FIXTURES=1"
        );
        eprintln!("skipped: missing fixture");
    }};
}
use std::{path::Path, sync::Arc};

use mirror_proto::{NetworkReader, NetworkWriter};
use sl_game::{
    firearms::{Effect, To, write_autosync},
    inventory::{Inventories, ItemData, item},
    keycards::autosync,
    player::{PlayerConfig, PlayerFactory},
    players::Players,
    roles::role,
};
use sl_net::{MirrorServer, ServerConfig, world::World};

fn command(serial: u16, item_type: i32, payload: &[u8]) -> Vec<u8> {
    let mut w = NetworkWriter::new();
    write_autosync(&mut w, serial, item_type, payload);
    w.into_bytes()
}

fn inspect_effects(inventories: &mut Inventories) -> Vec<(u16, i32, Vec<u8>)> {
    inventories
        .take_outbox()
        .into_iter()
        .filter_map(|o| match o.effect {
            Effect::Rpc {
                to: To::All,
                payload,
            } if payload.first() == Some(&autosync::INSPECT) => {
                Some((o.serial, o.item_type, payload))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn keycard_inspection_tracks_selection_transfer_and_late_join() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    if [
        "world/items.json",
        "world/identities.json",
        "schema/schema.json",
    ]
    .iter()
    .any(|path| !root.join(path).exists())
    {
        strict_fixture_missing!();
        return;
    }
    let schema = Arc::new(sl_proto::Schema::load(&root.join("schema/schema.json")).unwrap());
    let templates =
        sl_proto::Templates::load(&schema, &root.join("world/identities.json")).unwrap();
    let data =
        ItemData::parse(&std::fs::read_to_string(root.join("world/items.json")).unwrap()).unwrap();
    let mut inventories = Inventories::new(data);
    let mut server = MirrorServer::new(ServerConfig::default());
    let mut world = World::new();
    let mut players = Players::new(
        PlayerFactory::new(schema, &templates, PlayerConfig::default(), 0).unwrap(),
        "salt".into(),
    );
    players.spawn_host(&mut world, &mut server, 0.0).unwrap();
    for conn in [1, 2] {
        server.on_connected(conn, 0.0);
        players
            .on_add_player(&mut world, &mut server, conn, 0.0)
            .unwrap()
            .unwrap();
        inventories.grant_loadout(conn, role::CLASS_D, &players, &mut world, &mut server, 0.0);
    }
    let card = inventories
        .give(
            1,
            item::KEYCARD_SCIENTIST,
            1,
            &players,
            &mut world,
            &mut server,
            0.0,
        )
        .unwrap();
    let light = inventories
        .give(
            1,
            item::FLASHLIGHT,
            1,
            &players,
            &mut world,
            &mut server,
            0.0,
        )
        .unwrap();
    inventories
        .select_serial(1, card, &players, &mut world)
        .unwrap();
    inventories.take_outbox();

    let start = command(card, item::KEYCARD_SCIENTIST, &[autosync::INSPECT, 1]);
    assert!(inventories.on_autosync(1, &start, 12.5).is_ok());
    assert_eq!(
        inspect_effects(&mut inventories),
        [(card, item::KEYCARD_SCIENTIST, vec![autosync::INSPECT, 1])]
    );
    let (serial, item_type, snapshot) = inventories.keycard_inspect_snapshot().unwrap();
    assert_eq!((serial, item_type), (0, item::KEYCARD_SCIENTIST));
    let mut reader = NetworkReader::new(&snapshot);
    assert_eq!(reader.read_u8().unwrap(), autosync::NEW_PLAYER_FULL_RESYNC);
    assert_eq!(reader.read_u16().unwrap(), card);
    assert_eq!(reader.read_f64().unwrap(), 12.5);
    assert_eq!(reader.remaining(), 0);

    // Repeated starts cannot reset another spectator's animation timer.
    inventories.on_autosync(1, &start, 13.0).unwrap();
    assert!(inspect_effects(&mut inventories).is_empty());
    let stop = command(card, item::KEYCARD_SCIENTIST, &[autosync::INSPECT, 0]);
    inventories.on_autosync(1, &stop, 14.0).unwrap();
    assert_eq!(
        inspect_effects(&mut inventories)[0].2,
        [autosync::INSPECT, 0]
    );
    inventories.on_autosync(1, &start, 15.0).unwrap();
    assert_eq!(
        inspect_effects(&mut inventories)[0].2,
        [autosync::INSPECT, 1]
    );
    inventories
        .select_serial(1, light, &players, &mut world)
        .unwrap();
    assert_eq!(
        inspect_effects(&mut inventories)[0].2,
        [autosync::INSPECT, 0]
    );
    assert!(inventories.keycard_inspect_snapshot().is_none());
    inventories.on_autosync(1, &start, 16.0).unwrap();
    assert!(
        inspect_effects(&mut inventories).is_empty(),
        "delayed requests cannot inspect a holstered card"
    );
    assert!(inventories.on_autosync(2, &start, 16.0).is_err());
    for bad in [
        &[autosync::INSPECT][..],
        &[autosync::INSPECT, 2],
        &[autosync::INSPECT, 1, 0],
    ] {
        assert!(
            inventories
                .on_autosync(1, &command(card, item::KEYCARD_SCIENTIST, bad), 16.0)
                .is_err()
        );
    }

    assert_eq!(
        inventories.release_item(
            1,
            card,
            &players,
            &mut world,
            &mut server,
            17.0,
            sl_game::inventory::item_event::DROP_OTHER,
        ),
        Some(item::KEYCARD_SCIENTIST)
    );
    assert!(inventories.collect(
        2,
        card,
        item::KEYCARD_SCIENTIST,
        &players,
        &world,
        &mut server,
        17.0
    ));
    inventories
        .select_serial(2, card, &players, &mut world)
        .unwrap();
    inventories.take_outbox();
    inventories.on_autosync(2, &start, 18.0).unwrap();
    assert_eq!(
        inspect_effects(&mut inventories)[0].2,
        [autosync::INSPECT, 1]
    );
    inventories.on_autosync(2, &stop, 18.5).unwrap();
    inventories.take_outbox();
    let pass = inventories
        .give(
            1,
            item::SURFACE_ACCESS_PASS,
            1,
            &players,
            &mut world,
            &mut server,
            19.0,
        )
        .unwrap();
    inventories
        .select_serial(1, pass, &players, &mut world)
        .unwrap();
    inventories.take_outbox();
    inventories
        .on_autosync(
            1,
            &command(pass, item::SURFACE_ACCESS_PASS, &[autosync::INSPECT, 1]),
            20.0,
        )
        .unwrap();
    assert!(
        inventories.keycard_inspect_snapshot().is_none(),
        "the Surface Access Pass prefab does not permit inspect"
    );
}

#[test]
fn firearm_inspection_starts_finishes_repeats_and_holsters() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    if [
        "world/items.json",
        "world/identities.json",
        "schema/schema.json",
    ]
    .iter()
    .any(|path| !root.join(path).exists())
    {
        strict_fixture_missing!();
        return;
    }
    let schema = Arc::new(sl_proto::Schema::load(&root.join("schema/schema.json")).unwrap());
    let templates =
        sl_proto::Templates::load(&schema, &root.join("world/identities.json")).unwrap();
    let data =
        ItemData::parse(&std::fs::read_to_string(root.join("world/items.json")).unwrap()).unwrap();
    let mut inventories = Inventories::new(data);
    let inspector = inventories
        .firearms
        .templates
        .get(item::GUN_FSP9)
        .unwrap()
        .inspector_sync_id()
        .expect("FSP-9 inspector; regenerate items.json");
    let mut server = MirrorServer::new(ServerConfig::default());
    let mut world = World::new();
    let mut players = Players::new(
        PlayerFactory::new(schema, &templates, PlayerConfig::default(), 0).unwrap(),
        "salt".into(),
    );
    players.spawn_host(&mut world, &mut server, 0.0).unwrap();
    server.on_connected(1, 0.0);
    players
        .on_add_player(&mut world, &mut server, 1, 0.0)
        .unwrap()
        .unwrap();
    inventories.grant_loadout(1, role::CLASS_D, &players, &mut world, &mut server, 0.0);
    let gun = inventories
        .give(1, item::GUN_FSP9, 1, &players, &mut world, &mut server, 0.0)
        .unwrap();
    let light = inventories
        .give(
            1,
            item::FLASHLIGHT,
            1,
            &players,
            &mut world,
            &mut server,
            0.0,
        )
        .unwrap();
    inventories
        .select_serial(1, gun, &players, &mut world)
        .unwrap();
    for frame in 0..100 {
        inventories.update(f64::from(frame) / 10.0);
    }
    inventories.take_outbox();
    let start = command(gun, item::GUN_FSP9, &[inspector]);
    inventories.on_autosync(1, &start, 10.0).unwrap();
    assert!(inventories.take_outbox().iter().any(
        |o| matches!(&o.effect, Effect::Rpc { to: To::All, payload } if payload == &[inspector, 1])
    ));
    for frame in 100..200 {
        inventories.update(f64::from(frame) / 10.0);
    }
    assert!(inventories.take_outbox().iter().any(|o| matches!(&o.effect, Effect::Rpc { to: To::All, payload } if payload == &[inspector, 0])), "the exported animation ends the inspection");
    inventories.on_autosync(1, &start, 20.0).unwrap();
    assert!(
        inventories.take_outbox().iter().any(
            |o| matches!(&o.effect, Effect::Rpc { payload, .. } if payload == &[inspector, 1])
        )
    );
    inventories
        .select_serial(1, light, &players, &mut world)
        .unwrap();
    assert!(
        inventories.take_outbox().iter().any(
            |o| matches!(&o.effect, Effect::Rpc { payload, .. } if payload == &[inspector, 0])
        )
    );
    inventories.on_autosync(1, &start, 21.0).unwrap();
    assert!(
        !inventories.take_outbox().iter().any(
            |o| matches!(&o.effect, Effect::Rpc { payload, .. } if payload == &[inspector, 1])
        )
    );
    inventories
        .select_serial(1, gun, &players, &mut world)
        .unwrap();
    assert!(
        inventories
            .on_autosync(1, &command(gun, item::GUN_FSP9, &[inspector, 0]), 21.0)
            .is_err()
    );
}
