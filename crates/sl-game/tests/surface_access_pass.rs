//! `SingleUseKeycardItem` on the Surface Access Pass: the extracted permission, the one-shot
//! use, the destroy timer and the absence of a pickup after a used pass is dropped.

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
use std::path::Path;
use std::sync::Arc;

use sl_game::doors::{PermissionFeedback, permission};
use sl_game::firearms::DropAction;
use sl_game::inventory::{Inventories, ItemData, SingleUseKeycard, item};
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_net::world::World;
use sl_net::{MirrorServer, ServerConfig};

struct Fixture {
    inv: Inventories,
    players: Players,
    world: World,
    server: MirrorServer,
    card: SingleUseKeycard,
}

fn fixture() -> Option<Fixture> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let names = [
        "schema/schema.json",
        "world/identities.json",
        "world/items.json",
    ];
    let paths: Vec<_> = names.iter().map(|n| root.join(n)).collect();
    if paths.iter().any(|p| !p.exists()) {
        eprintln!("skipped: extracted data missing");
        return None;
    }
    let schema = Arc::new(sl_proto::Schema::load(&paths[0]).unwrap());
    let templates = sl_proto::Templates::load(&schema, &paths[1]).unwrap();
    let data = ItemData::parse(&std::fs::read_to_string(&paths[2]).unwrap()).unwrap();
    let card = *data
        .single_use_keycards
        .get(&item::SURFACE_ACCESS_PASS)
        .expect("regenerate items.json");
    let mut server = MirrorServer::new(ServerConfig::default());
    let mut world = World::new();
    let factory = PlayerFactory::new(schema, &templates, PlayerConfig::default(), 0).unwrap();
    let mut players = Players::new(factory, "salt".into());
    players.spawn_host(&mut world, &mut server, 0.0).unwrap();
    server.on_connected(1, 0.0);
    players
        .on_add_player(&mut world, &mut server, 1, 0.0)
        .unwrap()
        .unwrap();
    server.set_ready(1);
    Some(Fixture {
        inv: Inventories::new(data),
        players,
        world,
        server,
        card,
    })
}

fn feedback(success: bool) -> PermissionFeedback {
    PermissionFeedback {
        required: permission::EXIT_GATES,
        success,
        requester: Some("Door_Surface".into()),
    }
}

#[test]
fn surface_access_pass_grants_exit_gates_from_the_extracted_prefab() {
    let Some(Fixture {
        mut inv,
        players,
        mut world,
        mut server,
        card,
    }) = fixture()
    else {
        strict_fixture_missing!();
        return;
    };
    assert_eq!(card.permissions, permission::EXIT_GATES);
    assert!(!card.allow_closing_doors);
    assert!(
        (card.time_to_destroy - 2.38).abs() < 0.01,
        "regenerate items.json"
    );

    let serial = inv
        .give(
            1,
            item::SURFACE_ACCESS_PASS,
            1,
            &players,
            &mut world,
            &mut server,
            0.0,
        )
        .unwrap();
    inv.select_serial(1, serial, &players, &mut world);
    // `DoorVariant.TargetState == false`: the player is opening a closed exit gate.
    assert_eq!(
        inv.held_permissions_for(1, Some(false)),
        permission::EXIT_GATES
    );
    // `TargetState: not false`: the player is closing an open gate, which this pass denies.
    assert_eq!(inv.held_permissions_for(1, Some(true)), 0);
    // A non-door requester (generator, locker chamber) has no `TargetState` to deny.
    assert_eq!(inv.held_permissions_for(1, None), permission::EXIT_GATES);
    assert_eq!(
        inv.on_before_drop(serial, item::SURFACE_ACCESS_PASS),
        DropAction::SpawnPickup
    );
}

#[test]
fn a_used_pass_grants_nothing_and_is_destroyed_instead_of_dropped() {
    let Some(Fixture {
        mut inv,
        players,
        mut world,
        mut server,
        card,
    }) = fixture()
    else {
        strict_fixture_missing!();
        return;
    };
    let serial = inv
        .give(
            1,
            item::SURFACE_ACCESS_PASS,
            1,
            &players,
            &mut world,
            &mut server,
            0.0,
        )
        .unwrap();
    inv.select_serial(1, serial, &players, &mut world);

    // A denied interaction does not consume the card.
    inv.on_keycard_permission_used(1, &feedback(false));
    assert_eq!(
        inv.held_permissions_for(1, Some(false)),
        permission::EXIT_GATES
    );

    inv.on_keycard_permission_used(1, &feedback(true));
    assert_eq!(inv.held_permissions_for(1, Some(false)), 0);
    assert_eq!(inv.held_permissions_for(1, None), 0);
    assert_eq!(
        inv.on_before_drop(serial, item::SURFACE_ACCESS_PASS),
        DropAction::Destroy
    );

    // `AlwaysUpdate`: the pass stays until the prefab's timer runs out, then leaves inventory.
    inv.expire_single_use_keycards(
        card.time_to_destroy - 0.01,
        &players,
        &mut world,
        &mut server,
        2.0,
    );
    assert!(inv.has_item(1, item::SURFACE_ACCESS_PASS));
    inv.expire_single_use_keycards(0.02, &players, &mut world, &mut server, 2.1);
    assert!(!inv.has_item(1, item::SURFACE_ACCESS_PASS));
}

#[test]
fn a_used_pass_holstered_before_the_timer_is_removed_immediately() {
    let Some(Fixture {
        mut inv,
        players,
        mut world,
        mut server,
        ..
    }) = fixture()
    else {
        strict_fixture_missing!();
        return;
    };
    let serial = inv
        .give(
            1,
            item::SURFACE_ACCESS_PASS,
            1,
            &players,
            &mut world,
            &mut server,
            0.0,
        )
        .unwrap();
    inv.select_serial(1, serial, &players, &mut world);
    inv.on_keycard_permission_used(1, &feedback(true));
    inv.select_serial(1, 0, &players, &mut world);
    inv.expire_single_use_keycards(0.1, &players, &mut world, &mut server, 0.2);
    assert!(!inv.has_item(1, item::SURFACE_ACCESS_PASS));
}
