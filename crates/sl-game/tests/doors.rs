//! Door interactions on a generated facility (skipped without the extracted data).

mod fixture_guard;

use std::path::Path;
use std::sync::Arc;

use mirror_proto::{Message, NetworkWriter, function_hash, unbatch};
use sl_game::doors::{Doors, Interaction, Interactor};
use sl_game::inventory::level_permissions;
use sl_game::map::{apply_spawn_state, map_objects};
use sl_mapgen::{MapGenData, MapGenerator};
use sl_net::world::{NetObject, World};
use sl_net::{MirrorServer, ServerConfig};

fn command(net_id: u32, collider: u8) -> Vec<u8> {
    let mut w = NetworkWriter::new();
    w.write_u32(net_id).write_u8(collider);
    w.into_bytes()
}

#[test]
fn breakable_door_damage_honors_ignored_sources_and_repairs() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let identities = root.join("world/identities.json");
    if !identities.exists() {
        fixture_guard::missing(identities.display());
        return;
    }
    let schema = Arc::new(sl_proto::Schema::load(&root.join("schema/schema.json")).unwrap());
    let templates = sl_proto::Templates::load(&schema, &identities).unwrap();
    let eligible_sources = [
        sl_game::doors::damage_type::GRENADE,
        sl_game::doors::damage_type::WEAPON,
        sl_game::doors::damage_type::PARTICLE_DISRUPTOR,
    ];
    let template = templates
        .nested
        .values()
        .find(|t| {
            t.behaviours.iter().any(|b| {
                b.door.as_ref().is_some_and(|d| {
                    d.damageable
                        && d.max_health.is_some()
                        && eligible_sources
                            .iter()
                            .any(|source| d.ignored_damage_sources & u32::from(*source) == 0)
                })
            })
        })
        .expect("no extracted damageable doors; regenerate data/world/identities.json");
    let door_component = template
        .behaviours
        .iter()
        .position(|b| {
            b.door
                .as_ref()
                .is_some_and(|d| d.damageable && d.max_health.is_some())
        })
        .unwrap();
    let data = template.behaviours[door_component].door.as_ref().unwrap();
    let damage_source = eligible_sources
        .into_iter()
        .find(|source| data.ignored_damage_sources & u32::from(*source) == 0);
    let damage_source = damage_source
        .expect("no allowed grenade/weapon damage source; regenerate data/world/identities.json");
    let ignored_source = (0..8).find(|bit| data.ignored_damage_sources & (1 << bit) != 0);
    let mut server = MirrorServer::new(ServerConfig::default());
    let mut world = World::new();
    let id = world.spawn(
        &mut server,
        sl_game::objects::instantiate(template),
        None,
        0.0,
    );
    let mut doors = Doors::new(schema);
    doors.add(id, template, [0.0; 3], [0.0, 0.0, 0.0, 1.0]);
    if let Some(bit) = ignored_source {
        assert_eq!(
            doors.apply_damage(&mut world, id, door_component, 1.0, 1 << bit),
            sl_game::doors::DoorDamageResult::Ignored
        );
    }
    assert_eq!(
        doors.apply_damage(
            &mut world,
            id,
            door_component,
            data.max_health.unwrap(),
            damage_source,
        ),
        sl_game::doors::DoorDamageResult::Destroyed
    );
    assert_eq!(
        doors
            .open_states(&world)
            .iter()
            .find(|(door, _)| *door == id),
        Some(&(id, true))
    );
    assert_eq!(doors.take_changed(&world), vec![(id, true)]);
    assert!(doors.repair(&mut world, id, door_component));
    assert_eq!(
        doors
            .open_states(&world)
            .iter()
            .find(|(door, _)| *door == id),
        Some(&(id, false))
    );
    assert_eq!(doors.take_changed(&world), vec![(id, false)]);
    assert!(!doors.repair(&mut world, id, door_component));
    let info = doors
        .ra_doors(&world)
        .into_iter()
        .find(|d| d.net_id == id && d.component == door_component)
        .expect("registered door");
    assert!(info.damageable);
}

#[test]
fn interaction_target_state_reads_the_door_for_requester_specific_permissions() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let identities = root.join("world/identities.json");
    if !identities.exists() {
        fixture_guard::missing(identities.display());
        return;
    }
    let schema = Arc::new(sl_proto::Schema::load(&root.join("schema/schema.json")).unwrap());
    let templates = sl_proto::Templates::load(&schema, &identities).unwrap();
    let template = templates
        .nested
        .values()
        .find(|t| {
            t.behaviours
                .iter()
                .any(|b| b.door.is_some() && !b.path.contains('/'))
        })
        .expect("no extracted door; regenerate data/world/identities.json");
    let mut server = MirrorServer::new(ServerConfig::default());
    let mut world = World::new();
    let id = world.spawn(
        &mut server,
        sl_game::objects::instantiate(template),
        None,
        0.0,
    );
    let mut doors = Doors::new(schema);
    doors.add(id, template, [0.0; 3], [0.0, 0.0, 0.0, 1.0]);
    // Extracted door templates can start open; HashMap iteration does not select a fixed one.
    doors.set_open(&mut world, id, true);
    assert_eq!(
        doors.interaction_target_state(&world, &command(id, 0)),
        Some(true)
    );
    doors.set_open(&mut world, id, false);
    assert_eq!(
        doors.interaction_target_state(&world, &command(id, 0)),
        Some(false)
    );
    doors.set_open(&mut world, id, true);
    assert_eq!(
        doors.interaction_target_state(&world, &command(id, 0)),
        Some(true)
    );
    assert_eq!(doors.interaction_target_state(&world, &[1, 2, 3]), None);
}

struct AirlockFixture {
    doors: Doors,
    world: World,
    server: MirrorServer,
    parent_id: u32,
    leaves: [u32; 2],
}

fn airlock_fixture(timing: Option<(f32, f32)>) -> Option<AirlockFixture> {
    let root = std::env::var_os("SLRUSTED_TEST_DATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"));
    if !root.join("world/identities.json").exists() {
        fixture_guard::missing(root.join("world/identities.json").display());
        return None;
    }
    let schema = Arc::new(sl_proto::Schema::load(&root.join("schema/schema.json")).unwrap());
    let mut templates =
        sl_proto::Templates::load(&schema, &root.join("world/identities.json")).unwrap();
    let parent_key = ("LCZ_Airlock".into(), "LCZ_Airlock/Airlock Doors".into());
    let parent = templates.nested.get_mut(&parent_key).unwrap();
    let data = parent
        .behaviours
        .iter_mut()
        .find_map(|b| b.airlock.as_mut())
        .unwrap();
    if let Some((duration, cooldown)) = timing {
        data.lockdown_duration = Some(duration);
        data.lockdown_cooldown = Some(cooldown);
    }
    let parent = &templates.nested[&parent_key];
    let data = parent
        .behaviours
        .iter()
        .find_map(|b| b.airlock.as_ref())
        .unwrap();
    let mut server = MirrorServer::new(ServerConfig::default());
    let mut world = World::new();
    let mut doors = Doors::new(schema);
    let path = "LCZ_Airlock/Airlock Doors";
    let mut owners = std::collections::HashMap::new();
    let parent_id = world.spawn(
        &mut server,
        sl_game::objects::instantiate(parent),
        None,
        0.0,
    );
    doors.add(parent_id, parent, [0.0; 3], [0.0, 0.0, 0.0, 1.0]);
    owners.insert((0, path.to_owned()), parent_id);
    let mut leaves = Vec::new();
    for name in &data.doors {
        let path = format!("{path}/{name}");
        let t = &templates.nested[&("LCZ_Airlock".into(), path.clone())];
        let id = world.spawn(&mut server, sl_game::objects::instantiate(t), None, 0.0);
        doors.add(id, t, [0.0; 3], [0.0, 0.0, 0.0, 1.0]);
        owners.insert((0, path), id);
        leaves.push(id);
    }
    doors.initialize_airlocks(&mut world, &owners);
    assert_eq!(doors.target_states(&world, leaves[0]), vec![true]);
    assert_eq!(doors.target_states(&world, leaves[1]), vec![false]);
    Some(AirlockFixture {
        doors,
        world,
        server,
        parent_id,
        leaves: leaves.try_into().unwrap(),
    })
}

#[test]
fn airlock_switches_both_leaf_identities_and_parent_copies() {
    let (duration, cooldown) = (1.0, 2.0);
    let Some(AirlockFixture {
        mut doors,
        mut world,
        mut server,
        parent_id,
        leaves,
    }) = airlock_fixture(Some((duration, cooldown)))
    else {
        return;
    };
    doors.update(&mut world, cooldown + 0.1);
    let result = doors.trigger_airlock_lockdown(&mut world, &mut server, parent_id, 0.0);
    assert_eq!(result, Interaction::AirlockAlarm(parent_id));
    assert_eq!(doors.target_states(&world, leaves[0]), vec![false]);
    assert_eq!(doors.target_states(&world, leaves[1]), vec![false]);
    assert_ne!(
        doors.locks(&world, leaves[0]) & sl_game::doors::lock::SPECIAL_DOOR_FEATURE,
        0
    );
    doors.update(&mut world, duration + 0.1);
    assert_eq!(doors.target_states(&world, leaves[0]), vec![false]);
    assert_eq!(doors.target_states(&world, leaves[1]), vec![true]);
    assert_eq!(
        doors.locks(&world, leaves[0]) & sl_game::doors::lock::SPECIAL_DOOR_FEATURE,
        0
    );
    for turn in 0..4 {
        doors.update(&mut world, 2.0);
        let id = leaves[turn % 2];
        let (_, collider, point) = doors
            .interaction_points(0)
            .into_iter()
            .find(|p| p.0 == id)
            .unwrap();
        assert!(matches!(
            doors.interact(
                &mut world,
                &mut server,
                &command(id, collider),
                Interactor {
                    position: point,
                    alive: true,
                    permissions: 0,
                    bypass: false,
                },
                turn as f64 * 2.0
            ),
            Interaction::Opened(_) | Interaction::Closed(_)
        ));
        let a = turn % 2 == 0;
        assert_eq!(doors.target_states(&world, leaves[0]), vec![a]);
        assert_eq!(doors.target_states(&world, leaves[1]), vec![!a]);
        assert_eq!(doors.target_states(&world, parent_id), vec![a, !a]);
    }
    doors.warhead_event(&mut world, true, false, false, |_| 0);
    assert_eq!(doors.target_states(&world, leaves[0]), vec![true]);
    assert_eq!(doors.target_states(&world, leaves[1]), vec![true]);
    assert_ne!(
        doors.locks(&world, leaves[0]) & sl_game::doors::lock::WARHEAD,
        0
    );
    doors.warhead_event(&mut world, false, false, false, |_| 0);
    assert_eq!(doors.target_states(&world, leaves[0]), vec![false]);
    assert_eq!(doors.target_states(&world, leaves[1]), vec![true]);
    assert_eq!(
        doors.locks(&world, leaves[0]) & sl_game::doors::lock::WARHEAD,
        0
    );
}

#[test]
fn broken_airlock_keeps_the_surviving_leaf_independent() {
    let Some(AirlockFixture {
        mut doors,
        mut world,
        mut server,
        parent_id,
        leaves,
    }) = airlock_fixture(None)
    else {
        return;
    };

    // PB1 AirlockController.OnDoorAction: destruction disables the controller, not the
    // surviving leaf. Opening B must not change A's TargetState on either identity.
    doors.update(&mut world, 2.0);
    assert_eq!(
        doors.damage_by_net_id(
            &mut world,
            leaves[0],
            f32::MAX,
            sl_game::doors::damage_type::SERVER_COMMAND,
        ),
        sl_game::doors::DoorDamageResult::Destroyed
    );
    let (_, collider, position) = doors
        .interaction_points(0)
        .into_iter()
        .find(|p| p.0 == leaves[1])
        .unwrap();
    assert_eq!(
        doors.interact(
            &mut world,
            &mut server,
            &command(leaves[1], collider),
            Interactor {
                position,
                alive: true,
                permissions: 0,
                bypass: false,
            },
            2.0,
        ),
        Interaction::Opened(leaves[1])
    );
    assert_eq!(doors.target_states(&world, leaves[0]), vec![true]);
    assert_eq!(doors.target_states(&world, leaves[1]), vec![true]);
    assert_eq!(doors.target_states(&world, parent_id), vec![true, true]);
    assert_eq!(
        doors.trigger_airlock_lockdown(&mut world, &mut server, parent_id, 2.1),
        Interaction::Ignored
    );
}

#[test]
fn pb1_airlock_controller_stays_disabled_after_leaf_repair_until_new_scene() {
    let Some(AirlockFixture {
        mut doors,
        mut world,
        mut server,
        parent_id,
        leaves,
    }) = airlock_fixture(None)
    else {
        return;
    };

    doors.update(&mut world, 4.0);
    let component = doors
        .ra_doors(&world)
        .into_iter()
        .find(|d| d.net_id == leaves[0] && d.damageable)
        .expect("first airlock leaf")
        .component;
    assert_eq!(
        doors.damage_by_net_id(
            &mut world,
            leaves[0],
            f32::MAX,
            sl_game::doors::damage_type::SERVER_COMMAND,
        ),
        sl_game::doors::DoorDamageResult::Destroyed
    );
    assert!(doors.repair(&mut world, leaves[0], component));
    assert!(!doors.repair(&mut world, leaves[0], component));
    doors.update(&mut world, 2.0);

    // Repair restores the leaf; it does not reset AirlockDisabled.
    let (_, collider, position) = doors
        .interaction_points(0)
        .into_iter()
        .find(|p| p.0 == leaves[1])
        .unwrap();
    assert_eq!(
        doors.interact(
            &mut world,
            &mut server,
            &command(leaves[1], collider),
            Interactor {
                position,
                alive: true,
                permissions: 0,
                bypass: false,
            },
            6.0,
        ),
        Interaction::Opened(leaves[1])
    );
    assert_eq!(doors.target_states(&world, leaves[0]), vec![true]);
    assert_eq!(doors.target_states(&world, leaves[1]), vec![true]);
    assert_eq!(doors.target_states(&world, parent_id), vec![true, true]);
    assert_eq!(
        doors.trigger_airlock_lockdown(&mut world, &mut server, parent_id, 6.1),
        Interaction::Ignored
    );

    let mut next = airlock_fixture(None).expect("same stock fixture for the next scene");
    next.doors.update(&mut next.world, 4.0);
    assert_eq!(
        next.doors
            .trigger_airlock_lockdown(&mut next.world, &mut next.server, next.parent_id, 4.0),
        Interaction::AirlockAlarm(next.parent_id)
    );
}

#[test]
fn doors_open_close_and_deny() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let paths = [
        root.join("schema/schema.json"),
        root.join("world/identities.json"),
        root.join("world/mapgen.json"),
    ];
    if let Some(path) = paths.iter().find(|p| !p.exists()) {
        fixture_guard::missing(path.display());
        return;
    }
    let schema = Arc::new(sl_proto::Schema::load(&paths[0]).unwrap());
    let templates = sl_proto::Templates::load(&schema, &paths[1]).unwrap();
    let facility = MapGenerator::new(&MapGenData::load(&paths[2]).unwrap())
        .unwrap()
        .generate(12345);
    let (mut map, _) = map_objects(&facility, &templates);
    apply_spawn_state(&schema, &mut map, &mut 0).unwrap();

    let mut server = MirrorServer::new(ServerConfig::default());
    let mut world = World::new();
    // A ready observer, to see the RPCs.
    server.on_connected(1, 0.0);
    world.add_player(&mut server, 1, NetObject::new(0, 1, vec![]), 0.0);
    let mut doors = Doors::new(schema);
    for o in map {
        let net_id = world.spawn(&mut server, o.object, None, 0.0);
        doors.add(net_id, &o.template, o.world_position, o.world_rotation);
    }
    while server.poll_transmit().is_some() {}
    assert!(doors.len() > 100);

    let free = doors.interaction_points(0);
    let (door, collider, point) = free[0];
    let near = [point[0], point[1], point[2] + 1.0];
    assert_eq!(
        doors.interact(
            &mut world,
            &mut server,
            &command(door, collider),
            Interactor {
                position: near,
                alive: true,
                permissions: 0,
                bypass: false,
            },
            1.0
        ),
        Interaction::Opened(door)
    );
    // Busy while the animation's cooldown runs, then it closes.
    assert_eq!(
        doors.interact(
            &mut world,
            &mut server,
            &command(door, collider),
            Interactor {
                position: near,
                alive: true,
                permissions: 0,
                bypass: false,
            },
            1.1
        ),
        Interaction::Ignored
    );
    doors.update(&mut world, 2.0);
    assert_eq!(
        doors.interact(
            &mut world,
            &mut server,
            &command(door, collider),
            Interactor {
                position: near,
                alive: true,
                permissions: 0,
                bypass: false,
            },
            3.0
        ),
        Interaction::Closed(door)
    );
    // Out of reach, or dead.
    let far = [point[0] + 10.0, point[1], point[2]];
    doors.update(&mut world, 2.0);
    assert_eq!(
        doors.interact(
            &mut world,
            &mut server,
            &command(door, collider),
            Interactor {
                position: far,
                alive: true,
                permissions: 0,
                bypass: false,
            },
            5.0
        ),
        Interaction::Ignored
    );
    assert_eq!(
        doors.interact(
            &mut world,
            &mut server,
            &command(door, collider),
            Interactor {
                position: near,
                alive: false,
                permissions: 0,
                bypass: false,
            },
            5.0
        ),
        Interaction::Ignored
    );
    // The open state reaches observers as entity state.
    let states = world.entity_states(1, 6.0);
    assert!(
        states
            .iter()
            .any(|m| matches!(m, Message::EntityState { net_id, .. } if *net_id == door)),
        "door state sent"
    );

    // A keycard door (Containment Level One) denies with a beep.
    let (locked, collider, point) = doors.interaction_points(16)[0];
    while server.poll_transmit().is_some() {}
    let (denied, feedback) = doors.interact_with_feedback(
        &mut world,
        &mut server,
        &command(locked, collider),
        Interactor {
            position: point,
            alive: true,
            permissions: 0,
            bypass: false,
        },
        7.0,
    );
    assert_eq!(denied, Interaction::Denied(locked));
    let feedback = feedback.expect("the permission provider gets denial feedback");
    assert_eq!(
        feedback.required,
        sl_game::doors::permission::CONTAINMENT_LEVEL_ONE
    );
    assert!(!feedback.success);
    let (again, feedback) = doors.interact_with_feedback(
        &mut world,
        &mut server,
        &command(locked, collider),
        Interactor {
            position: point,
            alive: true,
            permissions: 0,
            bypass: false,
        },
        7.1,
    );
    assert_eq!(again, Interaction::Denied(locked));
    assert!(
        feedback.is_none(),
        "denial cooldown also suppresses the card callback"
    );
    server.broadcast(7.1, |_| vec![]);
    let mut rpcs = Vec::new();
    while let Some(t) = server.poll_transmit() {
        for m in unbatch(&t.data).unwrap().1 {
            if let Ok(Some(Message::Rpc(call))) = Message::decode(m) {
                rpcs.push((call.net_id, call.function_hash));
            }
        }
    }
    assert!(
        rpcs.contains(&(
            locked,
            function_hash("System.Void Interactables.Interobjects.BasicDoor::RpcPlayBeepSound()")
        )),
        "{rpcs:?}"
    );

    // With the guard's keycard in hand (containment level one) the same door opens.
    let guard = level_permissions(1, 1, 1);
    let (opened, feedback) = doors.interact_with_feedback(
        &mut world,
        &mut server,
        &command(locked, collider),
        Interactor {
            position: point,
            alive: true,
            permissions: guard,
            bypass: false,
        },
        9.0,
    );
    assert_eq!(opened, Interaction::Opened(locked));
    assert!(feedback.is_some_and(|feedback| feedback.success
        && feedback.required == sl_game::doors::permission::CONTAINMENT_LEVEL_ONE));

    // A checkpoint (Checkpoints | ScpOverride) with the guard's keycard: the gate and its sub
    // doors open, stay open, warn, then close.
    let (gate, collider, point) = doors.interaction_points(1 | 1024)[0];
    let guard_card = Interactor {
        position: point,
        alive: true,
        permissions: guard,
        bypass: false,
    };
    assert_eq!(
        doors.interact(
            &mut world,
            &mut server,
            &command(gate, collider),
            guard_card,
            10.0
        ),
        Interaction::Opened(gate)
    );
    doors.update(&mut world, 0.02);
    assert_eq!(doors.checkpoint_sequence(gate), Some(1), "Granted");
    assert!(
        doors.target_states(&world, gate).iter().all(|s| *s),
        "every sub door opens"
    );
    // Busy while the sequence runs.
    assert_eq!(
        doors.interact(
            &mut world,
            &mut server,
            &command(gate, collider),
            guard_card,
            10.1
        ),
        Interaction::Ignored
    );
    let mut t = 0.0;
    let mut seen = vec![1];
    while t < 12.0 {
        doors.update(&mut world, 0.1);
        t += 0.1;
        let s = doors.checkpoint_sequence(gate).unwrap();
        if seen.last() != Some(&s) {
            seen.push(s);
        }
    }
    assert_eq!(
        seen,
        vec![1, 2, 3, 0],
        "Granted, OpenLoop, ClosingWarning, Idle"
    );
    assert!(
        doors.target_states(&world, gate).iter().all(|s| !*s),
        "everything closes again"
    );

    // The `lock` Remote Admin command: the door refuses everyone but bypass mode
    // (DoorVariant.TryResolveLock), which also grants every permission.
    let (admin_locked, collider, point) = doors.interaction_points(16)[1];
    doors.change_lock(
        &mut world,
        admin_locked,
        sl_game::doors::lock::ADMIN_COMMAND,
        true,
    );
    let player = |bypass| Interactor {
        position: point,
        alive: true,
        permissions: if bypass {
            sl_game::doors::permission::ALL
        } else {
            guard
        },
        bypass,
    };
    let (locked_result, feedback) = doors.interact_with_feedback(
        &mut world,
        &mut server,
        &command(admin_locked, collider),
        player(false),
        30.0,
    );
    assert_eq!(locked_result, Interaction::Locked(admin_locked));
    assert!(feedback.is_some_and(|feedback| !feedback.success));
    let (opened, feedback) = doors.interact_with_feedback(
        &mut world,
        &mut server,
        &command(admin_locked, collider),
        player(true),
        31.0,
    );
    assert_eq!(opened, Interaction::Opened(admin_locked));
    assert!(feedback.is_none(), "bypass does not use the held card");
}
