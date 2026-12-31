//! Lockers of a generated facility: the distributors' structures and locker contents spawned,
//! SCP pedestals opened only with their permissions (their item unlocked on the first opening),
//! wall medkits opened by anyone, and what waits for a named door spawned when it opens. Needs
//! the extracted data (skipped otherwise).

#[path = "locker_fixtures/mod.rs"]
mod locker_fixtures;

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use mirror_proto::NetworkWriter;
use sl_game::collision::{DuplicateOwners, Extras, SourceOwners, build_collisions};
use sl_game::distribution::{Distribution, door_names};
use sl_game::doors::{Doors, permission};
use sl_game::inventory::{Inventories, ItemData, item};
use sl_game::lockers::{LockerAnimations, LockerInteraction, LockerPanelSet};
use sl_game::map::{apply_spawn_state, map_objects};
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_game::roles::role;
use sl_game::session::{Session, SessionConfig};
use sl_game::spawnpoints::{HumanRoleData, RoleSpawnpoints};
use sl_game::waypoints::Waypoints;
use sl_mapgen::pickups::{Deferral, LockerRef, PickupSource};
use sl_mapgen::{DotNetRandom, MapGenData, MapGenerator, SpawnedStructure};
use sl_net::world::World;
use sl_net::{MirrorServer, ServerConfig};
use sl_physics::data::ColliderFile;
use sl_proto::Templates;

/// `PickupSyncInfo.Locked` of a pickup.
fn locked(world: &World, templates: &Templates, pickup: u32) -> bool {
    let o = world.get(pickup).unwrap();
    let t = &templates.prefabs[&o.asset_id];
    let (c, i) = t
        .behaviours
        .iter()
        .enumerate()
        .find_map(|(c, b)| b.sync_var_index("Info").map(|i| (c, i)))
        .unwrap();
    o.components[c].state().sync_vars.get(i)[7] & 1 != 0
}

fn select(session: &mut Session, serial: u16, players: &Players, world: &mut World) {
    let mut w = NetworkWriter::new();
    w.write_u16(serial);
    session
        .inventories_mut()
        .unwrap()
        .select(1, w.as_bytes(), players, world);
}

#[test]
fn lockers_pedestals_and_door_spawns() {
    observe_locker_route(false, |_, _, _| {});
}

#[test]
fn pb2_lower_drawer_actual_two_pickup_motion_after_owner_tick() {
    observe_locker_fixture(false, |_, _, _| {}, true, false, false, false);
}

#[test]
fn pb2_scp127_container_accepts_normal_keycard_interaction() {
    observe_locker_fixture(false, |_, _, _| {}, false, true, false, false);
}

#[test]
#[ignore = "requires explicit admitted PB2 data with personnel-locker overlay"]
fn pb2_surface_personnel_lockers_open_drawer_door_and_spawn_native_bundles_once() {
    observe_locker_fixture(false, |_, _, _| {}, false, false, true, false);
}

#[test]
#[ignore = "requires explicit admitted PB2 data"]
fn pb2_microhid_pedestal_collection_sets_native_unplug_and_pickup_sound_markers() {
    observe_locker_fixture(false, |_, _, _| {}, false, false, false, true);
}

pub fn observe_locker_route(
    paired: bool,
    hook: impl FnMut(&mut MirrorServer, &str, Option<sl_plugin_api::LockerToggled>),
) {
    observe_locker_fixture(paired, hook, false, false, false, false);
}

fn observe_locker_fixture(
    paired: bool,
    mut hook: impl FnMut(&mut MirrorServer, &str, Option<sl_plugin_api::LockerToggled>),
    lower_drawer: bool,
    scp127_only: bool,
    personnel_only: bool,
    microhid_only: bool,
) {
    let pinned = std::env::var_os("SLRUSTED_FACILITY_ROUTE_TEST_DATA");
    if lower_drawer || scp127_only || personnel_only || microhid_only {
        assert!(
            pinned.as_ref().is_some_and(|p| !p.is_empty()),
            "explicit PB2 data required"
        );
    }
    let root = pinned
        .as_ref()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"));
    let needed = [
        "schema/schema.json",
        "world/identities.json",
        "world/mapgen.json",
        "world/locker_anim.json",
        "world/colliders.json",
        "world/roles.json",
        "world/items.json",
    ];
    if !locker_fixtures::available(needed.map(|p| root.join(p)).iter().map(|p| p.as_path())) {
        assert!(
            pinned.is_none(),
            "required facility route test data missing from {}",
            root.display()
        );
        return;
    }
    if lower_drawer {
        assert!(root.is_absolute(), "PB2 fixture root must be absolute");
        assert!(
            root.join("world/colliders.json").is_file(),
            "PB2 colliders required"
        );
    }
    let schema = Arc::new(sl_proto::Schema::load(&root.join("schema/schema.json")).unwrap());
    let templates = Templates::load(&schema, &root.join("world/identities.json")).unwrap();
    let mapgen = MapGenData::load(root.join("world/mapgen.json")).unwrap();
    let seed = if lower_drawer { 210010996 } else { 12345 };
    let facility = MapGenerator::new(&mapgen).unwrap().generate(seed);
    let mut server = MirrorServer::new(ServerConfig::default());
    let mut world = World::new();
    let (mut map, _) = map_objects(&facility, &templates);
    let mut clock = 0;
    apply_spawn_state(&schema, &mut map, &mut clock).unwrap();
    let mut doors = Doors::new(schema.clone());
    let mut owners = HashMap::new();
    let mut source_owners = SourceOwners::new();
    let mut duplicate_owners = DuplicateOwners::new();
    let mut anchors = Vec::new();
    for o in map {
        let key = (o.instance, o.path.clone());
        let anchor = o.template.net_id_waypoint.then_some(o.world_position);
        let (t, p, r) = (o.template.clone(), o.world_position, o.world_rotation);
        let net_id = world.spawn(&mut server, o.object, None, 0.0);
        doors.add(net_id, &t, p, r);
        if let Some(source) = o.source_key {
            source_owners.insert((o.instance, source), net_id);
        }
        duplicate_owners
            .entry(key.clone())
            .or_default()
            .push((net_id, p));
        doors.set_object_path(net_id, o.path.clone());
        owners.insert(key, net_id);
        if let Some(p) = anchor {
            anchors.push((net_id, p));
        }
    }

    let roles: Vec<HumanRoleData> =
        serde_json::from_str(&std::fs::read_to_string(root.join("world/roles.json")).unwrap())
            .unwrap();
    let mut rng = rand::thread_rng();
    let ordinary_waypoints = Waypoints::from_net_ids(anchors.clone());
    let mut session = Session::new(
        SessionConfig::default(),
        schema.clone(),
        RoleSpawnpoints::new(&roles, &facility, &mut rng),
        Waypoints::from_net_ids(anchors),
        None,
        20,
    );
    let items_json = std::fs::read_to_string(root.join("world/items.json")).unwrap();
    session.set_inventories(Inventories::new(ItemData::parse(&items_json).unwrap()));
    let db = sl_world::ItemDatabase::load(
        root.join("world/items.json"),
        root.join("schema/schema.json"),
    )
    .unwrap();
    let available = db.available(0);
    for (&item_type, i) in &available {
        if let Some(t) = i
            .pickup
            .as_ref()
            .and_then(|p| p.asset_id)
            .and_then(|a| templates.prefabs.get(&a))
        {
            session.add_pickup_template(item_type, t.clone(), Some(i.weight.kg()));
        }
    }

    // The distributors, as the server runs them.
    let mut dist_rng = DotNetRandom::new(7);
    let mut structures =
        sl_mapgen::distribute_structures(&mapgen, &facility, &mut dist_rng).unwrap();
    let ewl_fixture = if lower_drawer || scp127_only || personnel_only || microhid_only {
        None
    } else {
        let (template, ewl) = mapgen
            .structures
            .templates
            .iter()
            .enumerate()
            .find(|(_, t)| t.prefab == "Experimental Weapon Locker")
            .unwrap();
        structures.retain(|s| s.template != template);
        let ewl_index = structures.len();
        for x in [1000.0, 1010.0] {
            structures.push(SpawnedStructure {
                template,
                prefab: ewl.prefab.clone(),
                asset_id: ewl.asset_id,
                structure_type: ewl.structure_type,
                position: [x, 100.0, 1000.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                spawnpoint: String::new(),
                deferred_until_door: None,
            });
        }
        Some((ewl_index, ewl))
    };
    let contents = sl_mapgen::fill_lockers(
        &sl_mapgen::locker_instances(&mapgen, &facility, &structures),
        &available,
        &mut dist_rng,
    );
    let personnel = personnel_only.then(|| {
        let authored: Vec<_> = mapgen.structures.templates.iter()
            .filter(|t| t.script == "MapGeneration.Distributors.PersonnelLocker")
            .collect();
        assert_eq!(authored.len(), 5);
        let mut owners: Vec<_> = authored.iter().map(|t| {
            let locker = t.locker.as_ref().expect("authored PersonnelLocker");
            assert_eq!(locker.chambers.len(), 2);
            assert!(locker.chambers.iter().all(|c| c.has_animator
                && c.spawn_on_first_opening && c.required_permissions == 0
                && c.animation_time == 1.0));
            locker.personnel.as_ref().expect("personnel bundle table").owner
        }).collect();
        owners.sort_unstable();
        assert_eq!(owners, [0,1,2,3,4]);
        let placed: Vec<_> = structures.iter().enumerate()
            .filter(|(_, s)| s.structure_type == 8).collect();
        assert_eq!(placed.len(), 21, "all stock ordinary Surface personnel placements");
        let (index, _) = placed.into_iter().find(|(_, s)| s.prefab == "FacilityGuardPersonnelLocker")
            .expect("stock guard locker placed");
        let reference = LockerRef::Structure(index);
        let expected = [0_usize, 1].map(|chamber| {
            contents.iter().filter(|p| matches!(
                p.source, PickupSource::Locker { locker, chamber:c, .. }
                    if locker == reference && c == chamber
            )).cloned().collect::<Vec<_>>()
        });
        assert!(expected.iter().all(|bundle| !bundle.is_empty()
            && bundle.iter().all(|p| p.deferred == Some(Deferral::ChamberOpening))));
        assert!(expected.iter().flatten().any(|p| matches!(
            p.source, PickupSource::Locker { ammo_amount: Some(_), .. }
        )));
        (reference, expected)
    });
    let drawer = lower_drawer.then(|| {
        let placements = structures.iter().filter(|s| s.prefab == "LargeGunLockerStructure").count();
        eprintln!("PB2 drawer stock qualification: placements={placements}");
        assert_eq!(placements, 1, "same actual stock locker count as V5 required");
        structures
            .iter()
            .enumerate()
            .find_map(|(index, structure)| {
                if structure.prefab != "LargeGunLockerStructure" {
                    return None;
                }
                if structure.deferred_until_door.is_some() {
                    eprintln!("PB2 drawer stock qualification: index={index} deferred placement");
                    return None;
                }
                let reference = LockerRef::Structure(index);
                let pickups: Vec<_> = contents
                    .iter()
                    .filter(|p| {
                        p.source
                            == (PickupSource::Locker {
                                locker: reference,
                                chamber: 9,
                                ammo_amount: None,
                            })
                    })
                    .collect();
                eprintln!(
                    "PB2 drawer stock qualification: index={index} chamber_pickups={} chamber_deferred={}",
                    pickups.len(),
                    pickups.iter().filter(|p| p.deferred == Some(Deferral::ChamberOpening)).count()
                );
                let [first, second] = pickups.as_slice() else {
                    return None;
                };
                if [first, second].iter().any(|p| p.deferred != Some(Deferral::ChamberOpening)) {
                    return None;
                }
                assert_eq!(index, 4, "same actual stock placement index as V5 required");
                let chamber = &mapgen.structures.templates[structure.template]
                    .locker
                    .as_ref()
                    .expect("drawer locker")
                    .chambers[9];
                assert_eq!(chamber.path, "LargeGunLockerStructure/LockerGFX/Chamber 9");
                assert_eq!(
                    chamber.spawnpoint.as_ref().expect("drawer spawnpoint").path,
                    "LargeGunLockerStructure/LockerGFX/Chamber 9/Drawer/Spawnpoint (9)"
                );
                Some((index, [(**first).clone(), (**second).clone()]))
            })
            .expect("stock placement with exactly two deferred lower-drawer items required")
    });
    let floor = sl_mapgen::distribute_items(&mapgen, &facility, &available, &mut dist_rng);
    // The extracted chamber clips, and the collision groups they need this round.
    let animations = LockerAnimations::load(&root.join("world/locker_anim.json")).unwrap();
    let locker_panels = LockerPanelSet::build(&mapgen, &facility, &structures, &animations);
    let drawer = drawer.map(|(index, pickup)| {
        let panel = locker_panels
            .panels()
            .iter()
            .find(|p| {
                p.key == "structure:LargeGunLockerStructure"
                    && p.placement == sl_game::lockers::STRUCTURE_PLACEMENT_BASE + index
                    && p.path == "LargeGunLockerStructure/LockerGFX/Chamber 9/Drawer"
            })
            .expect("exact placed lower drawer panel");
        let (group, delta) = (panel.group, panel.motion.delta);
        eprintln!(
            "PB2 drawer placement: seed={seed} structure_index={index} position={:?} rotation={:?} group={group} stock_item_types={:?}",
            structures[index].position, structures[index].rotation, pickup.each_ref().map(|p| p.item_type)
        );
        (index, pickup, group, delta)
    });
    // Both fixture routes must exercise the same strict interaction verifier as production.
    let data = ColliderFile::load(&root.join("world/colliders.json")).unwrap();
    if lower_drawer {
        assert!(data.dynamics.is_some(), "exact PB2 dynamics required");
    }
    doors.initialize_airlocks(&mut world, &owners);
    let door_panels = doors.panel_motions();
    let (physics, missing) = build_collisions(
        &data,
        &facility,
        &owners,
        Extras {
            structures: &structures,
            door_panels: Some(&door_panels),
            source_owners: Some(&source_owners),
            duplicate_owners: Some(&duplicate_owners),
            locker_panels: Some(locker_panels.panels()),
            ..Extras::default()
        },
    )
    .unwrap();
    assert!(missing.is_empty(), "{missing:?}");
    if lower_drawer {
        assert!(
            physics.dynamics().is_some(),
            "ordinary rigid world required"
        );
    }
    session.set_locker_panels(locker_panels);
    session.set_physics(physics, &world);
    let names = door_names(&mapgen, &facility, &owners);
    assert!(
        names.values().any(|n| n.starts_with("CHECKPOINT")),
        "{names:?}"
    );
    let mut distribution = Distribution::new(structures, contents, names.clone());
    let in_rooms = distribution.add_room_lockers(
        &mapgen,
        &facility,
        &templates,
        &owners,
        &mut session,
        &mut world,
        &mut server,
        0.0,
    );
    let placed = distribution.spawn(
        &mapgen,
        &schema,
        &templates,
        floor,
        &mut session,
        &mut world,
        &mut server,
        0.0,
    );
    assert!(
        distribution.warnings.is_empty(),
        "{:?}",
        distribution.warnings
    );
    if !lower_drawer && !scp127_only && !personnel_only && !microhid_only {
        assert!(in_rooms.lockers > 0, "lockers built into rooms");
        assert!(placed.structures > 10 && placed.lockers > 5, "{placed:?}");
        assert!(placed.pickups > 50 && placed.waiting > 0, "{placed:?}");

        // `MicroHIDPedestal.ServerFillChambers` calls `ServerRegisterSerial`: the client needs the
        // serial before the pickup is taken so the equip RPC plays the pickup animation.
        let draw_sync = session
            .inventories()
            .unwrap()
            .microhids
            .template
            .as_ref()
            .unwrap()
            .draw_sync;
        let registered = session
            .inventories_mut()
            .unwrap()
            .take_outbox()
            .into_iter()
            .any(|o| {
                o.item_type == item::MICRO_HID
                    && matches!(&o.effect,
                        sl_game::firearms::Effect::SerialRpc { payload, .. }
                            if payload.len() == 4 && payload[0] == draw_sync && payload[1] == 0)
            });
        assert!(
            registered,
            "the Micro-HID pedestal must register its serial for the pickup animation"
        );
    }

    // A player with nothing in hand.
    let mut players = Players::new(
        PlayerFactory::new(schema.clone(), &templates, PlayerConfig::default(), 0).unwrap(),
        "salt".into(),
    );
    players.spawn_host(&mut world, &mut server, 0.0).unwrap();
    server.on_connected(1, 0.0);
    players
        .on_add_player(&mut world, &mut server, 1, 0.0)
        .unwrap()
        .unwrap();
    session.on_player_added(1);
    session.set_role(
        1,
        role::CLASS_D,
        &players,
        &mut world,
        &mut server,
        0.0,
        &mut rng,
    );

    if microhid_only {
        let (reference, door_id) = facility.rooms.iter().enumerate().find_map(|(room, placed)| {
            mapgen.room(&placed.room).lockers.iter().enumerate().find_map(|(locker, entry)| {
                if !entry.active || !entry.locker.is_micro_hid_pedestal() {return None;}
                let door = owners.get(&(room, entry.locker.hid_door.as_ref()?.clone())).copied()?;
                Some((LockerRef::Room {room, locker}, door))
            })
        }).expect("stock MicroHID pedestal and linked room door");
        let pedestal=session.lockers().net_id(reference).expect("registered MicroHID pedestal");
        let chambers=session.lockers().chambers(pedestal);
        assert_eq!(chambers.len(),1);
        let [pickup]=chambers[0].2.as_slice() else {panic!("one stock MicroHID pickup")};
        let pickup=*pickup;
        let view=session.pickup_views(&world).into_iter().find(|p|p.net_id==pickup).unwrap();
        assert_eq!(view.item_type,item::MICRO_HID);
        assert_eq!(session.lockers().opened(&world,pedestal),Some(0));
        assert!(locked(&world,&templates,pickup));
        let serial=view.serial;
        let draw_sync=session.inventories().unwrap().microhids.template.as_ref().unwrap().draw_sync;
        let draw = |outbox: Vec<sl_game::inventory::Outgoing>| {
            outbox.into_iter().filter_map(|o|match o.effect {
                sl_game::firearms::Effect::SerialRpc {serial,item_type,payload,..}
                    if item_type==item::MICRO_HID && payload.first()==Some(&draw_sync)=>Some((serial,payload)),
                _=>None,
            }).collect::<Vec<_>>()
        };
        let mut preference=vec![draw_sync,0];preference.extend_from_slice(&serial.to_le_bytes());
        assert!(draw(session.inventories_mut().unwrap().take_outbox()).contains(&(0,preference.clone())),
            "native template-scoped marker before collecting");
        // Use the ordinary room-door-open notification to unlock the pedestal, then send
        // an ordinary pickup search. This is not a permission or door-action regression.
        session.on_door_opened(door_id,&mut world);
        assert!(!locked(&world,&templates,pickup));
        assert_eq!(session.lockers().opened(&world,pedestal),Some(0),"unlock is not unplug");
        session.teleport(1,view.position,&mut server,10.0);
        let mut search=NetworkWriter::new();
        search.write_u8(1).write_u32(pickup).write_f64(10.0).write_f64(10.0);
        assert!(session.on_search(1,mirror_proto::message_id(sl_game::pickups::SEARCH_REQUEST),search.as_bytes(),
            &mut world,&mut server,10.0));
        // Complete after the normal heavy-item search duration, not a bypassed search.
        session.update(&players,&mut world,&mut server,&[],15.5);
        assert!(world.get(pickup).is_none(),"pickup was normally collected");
        assert_eq!(session.lockers().opened(&world,pedestal),Some(1),
            "native BaseLocker.Update drives the unplug animation AND authored open clip from this bit");
        assert!(session.lockers().chambers(pedestal)[0].2.is_empty());
        let inv=session.inventories_mut().unwrap();
        assert!(inv.items(1).contains(&(serial,item::MICRO_HID)));
        assert!(inv.current(1).is_none(),"unplug state is delivered before selecting the item");
        inv.take_outbox();
        assert_eq!(inv.select_serial(1,serial,&players,&mut world),Some((serial,item::MICRO_HID)));
        assert_eq!(draw(inv.take_outbox()),vec![(0,preference),(serial,vec![draw_sync,1])],
            "first equip selects stock pedestal pickup sound; no unrelated audio RPC");
        return;
    }

    if let Some((reference, expected)) = personnel {
        use sl_game::geometry::{add, length, normalized, sub};
        let id = session.lockers().net_id(reference).expect("registered guard locker");
        assert_eq!(world.get(id).unwrap().asset_id, 3354554057);
        assert_eq!(session.lockers().opened(&world, id), Some(0));
        assert!(session.lockers().chambers(id).iter().all(|(permissions, has_door, contents)|
            *permissions == 0 && *has_door && contents.is_empty()));
        let camera_height = RoleSpawnpoints::new(&roles, &facility, &mut rng)
            .stats(role::CLASS_D as i32).expect("Class-D geometry").camera_height();
        let mut now = 1.0;
        // Approach the actual chamber contact from a visible position using
        // the production collision world and ordinary Session verification.
        let approach = |session: &mut Session, chamber: u8, world: &mut World,
                        server: &mut MirrorServer, now: f64| {
            let point = session.lockers().chamber_point(id, chamber).expect("stock chamber");
            let group = session.lockers().panel_group(id, chamber).expect("animated chamber");
            let physics = session.physics().unwrap();
            let filter = sl_physics::Filter::solid(physics.layers().mask(&[
                "Default","Glass","Door","InteractableNoPlayerCollision",
            ]));
            let mut candidates = Vec::new();
            for height in [0.0, 0.35, 0.6, 0.9, 1.2] {
                for i in 0..24 {
                    let yaw = i as f32 * std::f32::consts::TAU / 24.0;
                    let camera = add(point, [yaw.cos()*0.9,height,yaw.sin()*0.9]);
                    let delta = sub(point,camera);
                    if physics.raycast(camera,normalized(delta),length(delta),filter)
                        .is_none_or(|hit| hit.group == group || hit.group == id)
                    {
                        candidates.push(sub(camera,[0.0,camera_height,0.0]));
                    }
                }
            }
            for position in candidates {
                session.teleport(1, position, server, now);
                if session.verify_locker(1,id,point,&players,world) {
                    return;
                }
            }
            panic!("no visible normal interaction on guard chamber {chamber}");
        };
        select(&mut session, 0, &players, &mut world);
        for chamber in [0_u8,1] {
            let group = session.lockers().panel_group(id, chamber).unwrap();
            let closed: Vec<_> = session.physics().unwrap().group_panel_poses(group)
                .into_iter().map(|(index, position, rotation, _)| (index, position, rotation)).collect();
            assert!(!closed.is_empty(), "actual personnel collider");
            approach(&mut session,chamber,&mut world,&mut server,now);
            let result = session.locker_interact(1,id,chamber,&players,&mut world,&mut server,now);
            let LockerInteraction::Toggled {open:true,spawn,..} = result else {
                panic!("normal personnel first open: {result:?}");
            };
            assert_eq!(spawn,expected[usize::from(chamber)]);
            let mask = if chamber == 0 {1} else {3};
            assert_eq!(session.lockers().opened(&world,id),Some(mask));
            let content = session.lockers().chambers(id)[usize::from(chamber)].2.clone();
            assert_eq!(content.len(),spawn.len());
            for (p, net_id) in spawn.iter().zip(&content) {
                assert!(!locked(&world,&templates,*net_id));
                let object = world.get(*net_id).unwrap();
                let t = &templates.prefabs[&object.asset_id];
                if let PickupSource::Locker {ammo_amount:Some(amount),..} = p.source {
                    let (c,i) = t.behaviours.iter().enumerate()
                        .find_map(|(c,b)| b.sync_var_index("SavedAmmo").map(|i|(c,i))).unwrap();
                    let raw = object.components[c].state().sync_vars.get(i);
                    assert_eq!(u16::from_le_bytes(raw[..2].try_into().unwrap()),amount);
                }
            }
            assert_eq!(session.locker_interact(1,id,chamber,&players,&mut world,&mut server,now+0.2),
                LockerInteraction::Ignored,"authored one-second chamber lock");
            // The first Animator update only starts the transition; advance
            // ordinary owner frames rather than one giant synthetic elapsed step.
            for _ in 0..132 {
                session.lockers_mut().update(1.0 / 120.0);
                session.sync_locker_physics();
            }
            let moved = session.physics().unwrap().group_panel_poses(group);
            assert!(closed.iter().zip(&moved).any(|(a,b)| {
                let rotation_dot = a.2.iter().zip(b.2).map(|(x,y)| x*y).sum::<f32>().abs();
                a.0 == b.0 && (length(sub(a.1,b.1)) > 1e-3 || rotation_dot < 0.99999)
            }), "actual door/drawer geometry moves: chamber={chamber} from={closed:?} to={moved:?}");
            now += 1.2;
            approach(&mut session,chamber,&mut world,&mut server,now);
            assert!(matches!(session.locker_interact(1,id,chamber,&players,&mut world,&mut server,now),
                LockerInteraction::Toggled{open:false,..}));
            for _ in 0..132 {
                session.lockers_mut().update(1.0 / 120.0);
                session.sync_locker_physics();
            }
            now += 1.2;
            approach(&mut session,chamber,&mut world,&mut server,now);
            let reopened = session.locker_interact(1,id,chamber,&players,&mut world,&mut server,now);
            assert!(matches!(&reopened, LockerInteraction::Toggled{open:true,spawn,..} if spawn.is_empty()));
            assert_eq!(session.lockers().chambers(id)[usize::from(chamber)].2,content,
                "same world pickup identities after reopening");
            for _ in 0..132 {
                session.lockers_mut().update(1.0 / 120.0);
                session.sync_locker_physics();
            }
            now += 1.2;
        }
        assert_eq!(session.lockers().opened(&world,id),Some(3));
        return;
    }

    if scp127_only {
        use sl_game::geometry::{add, length, normalized, sub};
        let reference = facility.rooms.iter().enumerate().find_map(|(room, placed)| {
            mapgen.room(&placed.room).lockers.iter().enumerate().find_map(|(locker, entry)| {
                (entry.active && entry.path.ends_with("/SCP_127_Container"))
                    .then_some(LockerRef::Room { room, locker })
            })
        }).expect("stock SCP-127 room container");
        let id = session.lockers().net_id(reference).expect("registered SCP-127 locker");
        let chambers = session.lockers().chambers(id);
        assert_eq!(chambers.len(), 1);
        assert_eq!(chambers[0].0, 64, "native SCP-127 card requirement");
        assert!(chambers[0].1);
        assert_eq!(session.lockers().opened(&world, id), Some(0));
        let group = session.lockers().panel_group(id, 0).expect("animated lid");
        let point = session.lockers().chamber_point(id, 0).expect("lid collider");
        let camera_height = RoleSpawnpoints::new(&roles, &facility, &mut rng)
            .stats(role::CLASS_D as i32).expect("Class-D role geometry").camera_height();
        let physics = session.physics().expect("stock PB2 collision world");
        let closed: Vec<_> = physics.group_panel_positions(group).into_iter().map(|(i, p, _)| (i, p)).collect();
        assert!(!closed.is_empty(), "the real lid's collider must be posed");
        let filter = sl_physics::Filter::solid(physics.layers().mask(&[
            "Default", "Glass", "Door", "InteractableNoPlayerCollision",
        ]));
        // Select a normal viewpoint a short way outside the container, looking at
        // the real lid. The line must hit this identity, not an unrelated room mesh.
        let mut candidate = None;
        for height in [0.35, 0.6, 0.9, 1.2] {
            for i in 0..16 {
                let yaw = i as f32 * std::f32::consts::TAU / 16.0;
                let camera = add(point, [yaw.cos() * 0.9, height, yaw.sin() * 0.9]);
                let delta = sub(point, camera);
                let ray = physics.raycast(camera, normalized(delta), length(delta), filter);
                if ray.is_some_and(|hit| (hit.group == group || hit.group == id) && hit.owner != id) {
                    candidate = Some(sub(camera, [0.0, camera_height, 0.0]));
                    break;
                }
            }
            if candidate.is_some() { break; }
        }
        let near = candidate.expect("visible stock lid self-hit at ordinary interaction distance");
        session.teleport(1, near, &mut server, 1.0);
        select(&mut session, 0, &players, &mut world);
        assert!(session.verify_locker(1, id, point, &players, &mut world));
        assert_eq!(session.locker_interact(1, id, 0, &players, &mut world, &mut server, 1.0), LockerInteraction::Denied);
        assert_eq!(session.lockers().opened(&world, id), Some(0));
        let serial = session.inventories_mut().unwrap()
            .give(1, item::KEYCARD_O5, 1, &players, &mut world, &mut server, 2.0).unwrap();
        select(&mut session, serial, &players, &mut world);
        let opened = session.locker_interact(1, id, 0, &players, &mut world, &mut server, 3.0);
        assert!(matches!(opened, LockerInteraction::Toggled { chamber: 0, open: true, .. }), "{opened:?}");
        assert_eq!(session.lockers().opened(&world, id), Some(1));
        session.lockers_mut().update(1.0 / 120.0);
        session.lockers_mut().update(2.0);
        session.sync_locker_physics();
        let moved = session.physics().unwrap().group_panel_positions(group);
        assert!(closed.iter().zip(&moved).any(|(a, b)| a.0 == b.0 && length(sub(a.1, b.1)) > 1e-3),
            "the actual SCP-127 lid must move");
        return;
    }

    if let Some((index, expected, group, delta)) = drawer {
        let id = session
            .lockers()
            .net_id(LockerRef::Structure(index))
            .expect("placed drawer");
        assert_eq!(session.lockers().panel_group(id, 9), Some(group));
        assert!(
            session.lockers().chambers(id)[9].2.is_empty(),
            "deferred item must not be spawned yet"
        );
        let distance =
            |a: [f32; 3], b: [f32; 3]| (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>().sqrt();
        let displacement =
            |a: [f32; 3], b: [f32; 3]| std::array::from_fn::<_, 3, _>(|k| a[k] - b[k]);
        let travel = distance(delta, [0.0; 3]);
        assert!((travel - 0.5031547).abs() < 1e-3);
        type PanelPositions = (Vec<(usize, [f32; 3])>, Vec<[f32; 3]>);
        let panel_positions = |session: &Session| -> PanelPositions {
            let physics = session.physics().expect("exact collider world");
            let query = physics
                .group_panel_positions(group)
                .into_iter()
                .map(|(i, p, path)| {
                    assert_eq!(path, "LargeGunLockerStructure/LockerGFX/Chamber 9/Drawer");
                    (i, p)
                })
                .collect::<Vec<_>>();
            let dynamic = physics.dynamics().unwrap().group_panel_positions(group);
            assert_eq!(query.len(), 3);
            assert_eq!(dynamic.len(), 3);
            (query, dynamic)
        };
        let closed = panel_positions(&session);
        let log_panels = |session: &Session,
                          phase: &str,
                          state: &PanelPositions,
                          fraction: Option<f32>| {
            let progress = session
                .lockers()
                .physics_states()
                .iter()
                .find_map(|(id, progress)| (*id == group).then_some(*progress))
                .expect("ordinary drawer group progress");
            assert!(progress.is_finite());
            eprintln!(
                "PB2 drawer panels: phase={phase} group={group} actual_progress={progress:?} observed_translation_fraction={fraction:?} query={:?} dynamic={:?}",
                state.0, state.1
            );
        };
        log_panels(&session, "closed", &closed, None);
        let verify_motion = |state: &PanelPositions, expected: [f32; 3]| {
            for ((i, p), (original_id, original_p)) in state.0.iter().zip(&closed.0) {
                assert_eq!(i, original_id);
                assert!(distance(displacement(*p, *original_p), expected) < 1e-3);
            }
            for (p, original_p) in state.1.iter().zip(&closed.1) {
                assert!(distance(displacement(*p, *original_p), expected) < 1e-3);
            }
        };
        let place_actor = |session: &mut Session, server: &mut MirrorServer, now: f64| {
            let point = session
                .lockers()
                .chamber_point(id, 9)
                .expect("ordinary drawer interaction point");
            // Stand a short distance outward along the real drawer translation, not inside it.
            let near = std::array::from_fn(|k| point[k] + delta[k] * (0.75 / travel));
            session.teleport(1, near, server, now);
        };
        place_actor(&mut session, &mut server, 1.0);
        let result = session.locker_interact(1, id, 9, &players, &mut world, &mut server, 1.0);
        let LockerInteraction::Toggled {
            chamber: 9,
            open: true,
            spawn,
            ..
        } = result
        else {
            panic!("ordinary drawer activation not accepted; fixture unqualified: {result:?}");
        };
        assert_eq!(spawn.as_slice(), expected.as_slice());
        let ids = session.lockers().chambers(id)[9].2.clone();
        assert_eq!(ids.len(), 2);
        assert_ne!(ids[0], ids[1], "two distinct ordinary pickup identities");
        type ItemObservation = (
            sl_game::pickups::PickupView,
            sl_physics::dynamics::Motion,
            usize,
        );
        let observe_views =
            |session: &Session, world: &World| -> [sl_game::pickups::PickupView; 2] {
                assert_eq!(session.lockers().chambers(id)[9].2, ids);
                let views = session.pickup_views(world);
                std::array::from_fn(|i| {
                    let pickup = ids[i];
                    assert!(
                        world.get(pickup).is_some(),
                        "pickup removed during drawer motion"
                    );
                    let view = *views
                        .iter()
                        .find(|p| p.net_id == pickup)
                        .expect("same ordinary pickup remains");
                    assert!(
                        view.position
                            .iter()
                            .chain(view.rotation.iter())
                            .all(|v| v.is_finite())
                    );
                    assert_eq!(view.item_type, expected[i].item_type);
                    view
                })
            };
        let initial = observe_views(&session, &world);
        assert_ne!(
            initial[0].serial, initial[1].serial,
            "two distinct pickup serials"
        );
        for (sample, stock) in initial.iter().zip(&expected) {
            assert!(distance(sample.position, stock.position) < 1e-3);
            let body_present = session
                .physics()
                .unwrap()
                .dynamics()
                .unwrap()
                .motion(sample.net_id)
                .is_some();
            eprintln!(
                "PB2 drawer pre-owner-tick: pickup={} type={} serial={} position={:?} rotation={:?} body_present={body_present}",
                sample.net_id, sample.item_type, sample.serial, sample.position, sample.rotation
            );
        }
        let observe = |session: &Session, world: &World| -> [ItemObservation; 2] {
            let views = observe_views(session, world);
            let dynamics = session.physics().unwrap().dynamics().unwrap();
            std::array::from_fn(|i| {
                let view = views[i];
                let body = dynamics
                    .motion(view.net_id)
                    .expect("actual pickup physics body after owner tick");
                assert!(
                    body.position
                        .iter()
                        .chain(body.rotation.iter())
                        .all(|v| v.is_finite())
                );
                (view, body, dynamics.item_contacts(view.net_id).len())
            })
        };
        let log_items = |phase: &str, observed: &[ItemObservation; 2], anchor: [f32; 3]| {
            for ((view, body, contacts), baseline) in observed.iter().zip(&initial) {
                assert_eq!(view.serial, baseline.serial);
                let relative_delta = displacement(
                    displacement(view.position, anchor),
                    displacement(baseline.position, closed.0[0].1),
                );
                eprintln!(
                    "PB2 drawer observation: phase={phase} pickup={} type={} serial={} position={:?} rotation={:?} body_position={:?} body_rotation={:?} all_contact_count={contacts} relative_delta={relative_delta:?}",
                    view.net_id,
                    view.item_type,
                    view.serial,
                    view.position,
                    view.rotation,
                    body.position,
                    body.rotation
                );
            }
        };
        verify_motion(&panel_positions(&session), [0.0; 3]);
        let advance = |session: &mut Session,
                       world: &mut World,
                       server: &mut MirrorServer,
                       first: usize,
                       last: usize,
                       start: f64| {
            let dt = 1.0 / 60.0;
            for frame in first..=last {
                let now = start + frame as f64 * dt;
                session.update_with_simulation(&players, world, server, &[], now, now, dt);
                for (current, baseline) in observe(session, world).iter().zip(&initial) {
                    assert_eq!(current.0.serial, baseline.serial);
                }
            }
        };
        // Pickup bodies are registered on the owner tick, before physics advancement.
        advance(&mut session, &mut world, &mut server, 1, 1, 1.0);
        let first = panel_positions(&session);
        log_items("first_owner_tick", &observe(&session, &world), first.0[0].1);
        // Observe an actual intermediate translation, including the first tick if applicable.
        let middle_step = (1..=120)
            .find(|&frame| {
                if frame > 1 {
                    advance(&mut session, &mut world, &mut server, frame, frame, 1.0);
                }
                let middle = panel_positions(&session);
                let q = displacement(middle.0[0].1, closed.0[0].1);
                let fraction = q.iter().zip(delta).map(|(a, b)| a * b).sum::<f32>()
                    / delta.iter().map(|a| a * a).sum::<f32>();
                if fraction <= 0.0
                    || fraction >= 1.0
                    || distance(q, [0.0; 3]) <= 1e-3
                    || distance(q, delta) <= 1e-3
                {
                    return false;
                }
                verify_motion(&middle, delta.map(|v| v * fraction));
                log_panels(&session, "intermediate", &middle, Some(fraction));
                log_items("intermediate", &observe(&session, &world), middle.0[0].1);
                true
            })
            .expect("witnessed intermediate drawer movement required");
        advance(
            &mut session,
            &mut world,
            &mut server,
            middle_step + 1,
            120,
            1.0,
        );
        verify_motion(&panel_positions(&session), delta);
        advance(&mut session, &mut world, &mut server, 121, 150, 1.0);
        let settled = panel_positions(&session);
        verify_motion(&settled, delta);
        log_panels(&session, "open_settled", &settled, None);
        log_items("open_settled", &observe(&session, &world), settled.0[0].1);
        place_actor(&mut session, &mut server, 3.6);
        let result = session.locker_interact(1, id, 9, &players, &mut world, &mut server, 3.6);
        assert!(
            matches!(
                result,
                LockerInteraction::Toggled {
                    chamber: 9,
                    open: false,
                    ..
                }
            ),
            "ordinary drawer close not accepted: {result:?}"
        );
        advance(&mut session, &mut world, &mut server, 1, 150, 3.6);
        let restored = panel_positions(&session);
        verify_motion(&restored, [0.0; 3]);
        log_panels(&session, "reclosed", &restored, None);
        log_items("reclosed", &observe(&session, &world), restored.0[0].1);
        return;
    }
    let (ewl_index, ewl) = ewl_fixture.expect("ordinary existing EWL fixture placement");

    // An SCP pedestal: Checkpoints and ContainmentLevelTwo, both needed.
    let pedestal_permissions = permission::CHECKPOINTS | permission::CONTAINMENT_LEVEL_TWO;
    let lockers = session.lockers().ids();
    let (pedestal, item) = lockers
        .iter()
        .find_map(|&id| {
            let chambers = session.lockers().chambers(id);
            (chambers.len() == 1
                && chambers[0].0 == pedestal_permissions
                && !chambers[0].2.is_empty())
            .then(|| (id, chambers[0].2[0]))
        })
        .expect("a filled SCP pedestal");
    assert!(
        locked(&world, &templates, item),
        "pedestal items start locked"
    );
    let at = session.lockers().chamber_point(pedestal, 0).unwrap();
    session.teleport(1, at, &mut server, 1.0);
    // Too far, then without a keycard.
    session.teleport(1, [at[0] + 10.0, at[1], at[2]], &mut server, 1.0);
    let far = session.locker_interact(1, pedestal, 0, &players, &mut world, &mut server, 1.0);
    assert_eq!(far, LockerInteraction::Ignored);
    session.teleport(1, at, &mut server, 1.0);
    let here = session.role(1).unwrap().position;
    assert!(
        (0..3).all(|k| (here[k] - at[k]).abs() < 0.1),
        "{here:?} {at:?}"
    );
    let denied = session.locker_interact(1, pedestal, 0, &players, &mut world, &mut server, 1.0);
    assert_eq!(denied, LockerInteraction::Denied);
    assert!(locked(&world, &templates, item));
    // A scientist keycard lacks ContainmentLevelTwo; the O5 card has everything.
    let mut o5_serial = 0;
    for (card, opens) in [(item::KEYCARD_SCIENTIST, false), (item::KEYCARD_O5, true)] {
        let serial = session
            .inventories_mut()
            .unwrap()
            .give(1, card, 1, &players, &mut world, &mut server, 2.0)
            .unwrap();
        if opens {
            o5_serial = serial;
        }
        select(&mut session, serial, &players, &mut world);
        session.inventories_mut().unwrap().take_outbox();
        let result = session.locker_interact(1, pedestal, 0, &players, &mut world, &mut server, 3.0);
        assert_eq!(
            matches!(result, LockerInteraction::Toggled { open: true, .. }),
            opens,
            "card {card}: {result:?}"
        );
        assert!(
            session
                .inventories_mut()
                .unwrap()
                .take_outbox()
                .iter()
                .any(|message| {
                    message.serial == serial
                        && matches!(&message.effect,
                sl_game::firearms::Effect::Rpc { payload, .. }
                    if payload == &[sl_game::keycards::autosync::ON_KEYCARD_USED, u8::from(opens)])
                }),
            "the selected keycard receives the locker result"
        );
    }
    assert!(
        !locked(&world, &templates, item),
        "opening unlocks the item"
    );
    // The flap animates: its collision group advances with the clip and the chamber's interact
    // point rides the moving collider instead of staying at the authored closed pose.
    let group = session
        .lockers()
        .panel_group(pedestal, 0)
        .expect("the pedestal chamber is animated");
    let closed_point = session.lockers().chamber_point(pedestal, 0).unwrap();
    // The Animator's first update after `isOpen` changes still shows the source state (Unity's
    // transition only starts on the next frame), so feed one real tick before the large step.
    session.lockers_mut().update(1.0 / 120.0);
    session.lockers_mut().update(0.4);
    let progress = session
        .lockers()
        .physics_states()
        .into_iter()
        .find(|(g, _)| *g == group)
        .map(|(_, p)| p)
        .expect("the chamber's progress");
    assert!(
        (0.0..1.0).contains(&progress),
        "half-way progress {progress}"
    );
    let moving = session.lockers().chamber_point(pedestal, 0).unwrap();
    // 15.0 pedestals: the interactable sits on the Door object at the hinge
    // (`VerificationOffset` 0), so its point does not ride the swing the way the
    // 14.2.9 Cube.001 point did; the flap's collision panel still advances with
    // `progress` above. The riding case is asserted on the medkit below.
    assert!(
        (0..3).all(|k| (moving[k] - closed_point[k]).abs() < 1e-3),
        "the pedestal hinge point stays put: {closed_point:?} -> {moving:?}"
    );
    session.lockers_mut().update(2.0);
    let progress = session
        .lockers()
        .physics_states()
        .into_iter()
        .find(|(g, _)| *g == group)
        .map(|(_, p)| p)
        .expect("the chamber's progress");
    assert!(
        (progress - 1.0).abs() < 1e-6,
        "fully open progress {progress}"
    );
    // `Inventories::can_collect` is the gate between an unlocked pickup and the inventory. Its
    // hand-written list of supported SCP items omitted SCP-268 and most other pedestal loot, so a
    // pedestal opened, its pickup unlocked, and every search was cancelled without a message.
    let pedestal_loot: Vec<i32> = mapgen
        .structures
        .templates
        .iter()
        .filter(|t| t.script == "MapGeneration.Distributors.PedestalScpLocker")
        .filter_map(|t| t.locker.as_ref())
        .flat_map(|locker| locker.loot.iter().map(|loot| loot.item))
        .collect();
    assert!(
        pedestal_loot.contains(&item::SCP268),
        "the pedestal templates no longer include SCP-268: {pedestal_loot:?}"
    );
    for item_type in pedestal_loot {
        assert!(
            session.inventories().unwrap().can_collect(1, item_type),
            "SCP item {item_type} from a pedestal cannot be collected"
        );
    }
    assert_eq!(session.lockers().opened(&world, pedestal), Some(1));
    // The door is still moving; then it closes, and the item stays unlocked.
    let busy = session.locker_interact(1, pedestal, 0, &players, &mut world, &mut server, 3.2);
    assert_eq!(busy, LockerInteraction::Ignored);
    let closed = session.locker_interact(1, pedestal, 0, &players, &mut world, &mut server, 10.0);
    assert!(matches!(
        closed,
        LockerInteraction::Toggled { open: false, .. }
    ));
    assert_eq!(session.lockers().opened(&world, pedestal), Some(0));
    assert!(!locked(&world, &templates, item));
    // Closing runs the clip back: the flap and its interact point return to the closed pose.
    session.lockers_mut().update(1.0 / 120.0);
    session.lockers_mut().update(2.0);
    let progress = session
        .lockers()
        .physics_states()
        .into_iter()
        .find(|(g, _)| *g == group)
        .map(|(_, p)| p)
        .expect("the chamber's progress");
    assert!(progress.abs() < 1e-6, "closed progress {progress}");
    let back = session.lockers().chamber_point(pedestal, 0).unwrap();
    assert!(
        (0..3)
            .map(|k| (back[k] - closed_point[k]).abs())
            .all(|d| d < 1e-4),
        "the interact point returned to {back:?}, closed pose {closed_point:?}"
    );

    // Both items use overrides on the same PrecisionLockerChamber, not separate prefabs.
    let mut item_types = Vec::new();
    let dt = 1.0 / 120.0;
    for (index, start) in [(ewl_index, 10.0), (ewl_index + 1, 20.0)] {
        let id = session
            .lockers()
            .net_id(LockerRef::Structure(index))
            .unwrap();
        let at = session.lockers().chamber_point(id, 0).unwrap();
        select(&mut session, 0, &players, &mut world);
        session.teleport(1, at, &mut server, start);
        assert_eq!(
            session.locker_interact(1, id, 0, &players, &mut world, &mut server, start),
            LockerInteraction::Denied
        );
        select(&mut session, o5_serial, &players, &mut world);
        assert!(session.lockers().chambers(id)[0].2.is_empty());
        let first = session.locker_interact(1, id, 0, &players, &mut world, &mut server, start + 0.1);
        let LockerInteraction::Toggled {
            open: true, spawn, ..
        } = first
        else {
            panic!("{first:?}");
        };
        let [expected] = spawn.as_slice() else {
            panic!("expected one item per EWL, got {spawn:?}");
        };
        item_types.push(expected.item_type);
        let ids = session.lockers().chambers(id)[0].2.clone();
        assert_eq!(ids.len(), 1);
        let view = session
            .pickup_views(&world)
            .into_iter()
            .find(|p| p.net_id == ids[0])
            .unwrap();
        assert_eq!(view.item_type, expected.item_type);
        assert_eq!(view.position, expected.position);
        assert!(!view.locked);
        let chamber = &ewl.locker.as_ref().unwrap().chambers[0];
        let spawnpoint = &chamber
            .spawnpoint_overrides
            .iter()
            .find(|o| o.items.contains(&view.item_type))
            .unwrap()
            .spawnpoint;
        let origin = world.get(id).unwrap().position;
        assert_eq!(
            view.position,
            std::array::from_fn(|i| origin[i] + spawnpoint.local_position[i])
        );
        let object = world.get(view.net_id).unwrap();
        let spawn_waypoint = object
            .components
            .iter()
            .find_map(|component| {
                let list = component.state().lists.first()?;
                (list.items().len() >= 11).then(|| list.items()[1][0])
            })
            .expect("pickup spawn physics snapshot");
        assert_eq!(
            spawn_waypoint,
            ordinary_waypoints.relative(view.position).waypoint,
            "the pickup spawns using the ordinary waypoint before the locker assignment"
        );
        let ordinary = session
            .pickup_views(&world)
            .into_iter()
            .find(|p| p.net_id != view.net_id)
            .expect("an ordinary pickup");
        let advance = |session: &mut Session,
                       world: &mut World,
                       server: &mut MirrorServer,
                       first: usize,
                       last: usize,
                       at: f64| {
            for frame in first..=last {
                let now = at + frame as f64 * dt;
                session.update_with_simulation(&players, world, server, &[], now, now, dt);
            }
        };
        let closed_door = session.lockers().pickup_waypoint_pose(id, 0).unwrap();
        let closed_item = sl_physics::math::Affine::from_pose(
            view.position,
            world.get(view.net_id).unwrap().rotation,
        );
        advance(&mut session, &mut world, &mut server, 1, 96, start + 0.1);
        let still_door = session.lockers().pickup_waypoint_pose(id, 0).unwrap();
        let still_item = world.get(view.net_id).unwrap();
        assert_eq!(
            still_door, closed_door,
            "Oracle: central door is stationary at 0.8 s"
        );
        assert_eq!(
            still_item.position, view.position,
            "pickup is stationary before the central door moves"
        );
        assert_eq!(
            sl_physics::math::Affine::from_pose(still_item.position, still_item.rotation),
            closed_item,
            "pickup rotation is stationary before the central door moves"
        );
        advance(&mut session, &mut world, &mut server, 97, 150, start + 0.1);
        let moving_door = session.lockers().pickup_waypoint_pose(id, 0).unwrap();
        let moving_item = world.get(view.net_id).unwrap();
        let expected_item = moving_door
            .then(&closed_door.inverse().unwrap())
            .then(&closed_item);
        assert_ne!(
            moving_door, closed_door,
            "Oracle: central door has moved by 1.25 s"
        );
        for i in 0..3 {
            assert!(
                (moving_item.position[i] - expected_item.0[i][3]).abs() < 0.002,
                "pickup must retain its position relative to the door"
            );
        }
        let expected_rotation = sl_physics::math::q_from_affine(&expected_item);
        let dot = moving_item
            .rotation
            .iter()
            .zip(expected_rotation)
            .map(|(a, b)| a * b)
            .sum::<f32>()
            .abs();
        assert!(
            dot > 0.99999,
            "pickup must retain its rotation relative to the door: {dot}"
        );
        assert_eq!(
            world.get(ordinary.net_id).unwrap().position,
            ordinary.position
        );
        assert_eq!(
            session.locker_interact(1, id, 0, &players, &mut world, &mut server, start + 0.6),
            LockerInteraction::Ignored
        );
        advance(&mut session, &mut world, &mut server, 151, 394, start + 0.1);
        let settled = world.get(view.net_id).unwrap().position;
        advance(&mut session, &mut world, &mut server, 395, 395, start + 0.1);
        assert_eq!(world.get(view.net_id).unwrap().position, settled);
        for (offset, open) in [(3.4, false), (6.7, true)] {
            let now = start + offset;
            let point = session.lockers().chamber_point(id, 0).unwrap();
            session.teleport(1, point, &mut server, now);
            let toggled = session.locker_interact(1, id, 0, &players, &mut world, &mut server, now);
            assert!(
                matches!(toggled, LockerInteraction::Toggled { open: state, unlock, spawn, .. } if state == open && unlock.is_empty() && spawn.is_empty())
            );
            assert_eq!(session.lockers().opened(&world, id), Some(u16::from(open)));
            assert_eq!(session.lockers().chambers(id)[0].2, ids);
            advance(&mut session, &mut world, &mut server, 1, 391, now);
        }
    }
    item_types.sort_unstable();
    assert_eq!(item_types, [item::PARTICLE_DISRUPTOR, item::JAILBIRD]);

    // A chamber without permissions (a wall medkit's door) opens with an empty hand.
    let (medkit, chamber) = lockers
        .iter()
        .find_map(|&id| {
            session
                .lockers()
                .chambers(id)
                .iter()
                .position(|c| c.0 == 0 && c.1)
                .map(|c| (id, c as u8))
        })
        .expect("a chamber anyone can open");
    select(&mut session, 0, &players, &mut world);
    let at = session.lockers().chamber_point(medkit, chamber).unwrap();
    session.teleport(1, at, &mut server, 31.0);
    // Previous cabinet cases are unrelated to the selected stock medkit. Drain
    // them before installing the paired managed owner; do not score them as a toggle.
    if paired {
        session.update_with_simulation(&players, &mut world, &mut server, &[], 31.0, 31.0, 0.0);
    }
    hook(&mut server, "start", None);
    let observed = Arc::new(std::sync::Mutex::new(Vec::new()));
    let output = observed.clone();
    server
        .plugin_events()
        .subscribe::<sl_plugin_api::LockerToggled>(move |event| {
            if event.locker_net_id == medkit {
                output.lock().unwrap().push(*event);
            }
        })
        .unwrap();
    // Reject a collider that does not exist on this stock locker.
    assert!(matches!(
        session.locker_interact(1, medkit, u8::MAX, &players, &mut world, &mut server, 31.0),
        LockerInteraction::Ignored
    ));
    let opened = session.locker_interact(1, medkit, chamber, &players, &mut world, &mut server, 31.0);
    assert!(
        observed.lock().unwrap().is_empty(),
        "before the first owner drain"
    );
    hook(&mut server, "before", None);
    assert!(
        matches!(opened, LockerInteraction::Toggled { open: true, .. }),
        "{opened:?}"
    );
    // The medkit's interact point (`Cube.001`, offset from the hinge) rides the
    // opening flap instead of staying at the authored closed pose.
    session.lockers_mut().update(1.0 / 120.0);
    session.lockers_mut().update(0.4);
    let riding = session.lockers().chamber_point(medkit, chamber).unwrap();
    assert!(
        (0..3).map(|k| (riding[k] - at[k]).powi(2)).sum::<f32>() > 1e-4,
        "the medkit interact point must ride the opening flap: {at:?} -> {riding:?}"
    );

    // Opening every named door spawns everything that waited for one.
    let before = world.objects().count();
    let mut spawned = 0;
    for &door in names.keys() {
        let s = distribution.on_door_opened(
            door,
            &mapgen,
            &schema,
            &templates,
            &mut session,
            &mut world,
            &mut server,
            32.0,
        );
        spawned += s.pickups + s.structures;
    }
    assert!(
        distribution.warnings.is_empty(),
        "{:?}",
        distribution.warnings
    );
    assert!(spawned > 0 && world.objects().count() > before);
    // A door opens only once for the distributors.
    let again: usize = names
        .keys()
        .map(|&door| {
            let s = distribution.on_door_opened(
                door,
                &mapgen,
                &schema,
                &templates,
                &mut session,
                &mut world,
                &mut server,
                13.0,
            );
            s.pickups + s.structures
        })
        .sum();
    assert_eq!(again, 0);
    let player = players.get(1).unwrap();
    let expected = sl_plugin_api::LockerToggled {
        connection_id: 1,
        net_id: player.net_id,
        player_id: player.player_id,
        player_incarnation: session.plugin_player_incarnation(1),
        locker_net_id: medkit,
        chamber: u32::from(chamber),
        collider_id: i32::from(chamber),
        opened: true,
    };
    assert!(expected.net_id != 0 && expected.player_incarnation != 0);
    for now in [32.0, 32.125] {
        session.update_with_simulation(&players, &mut world, &mut server, &[], now, now, 0.125);
        assert_eq!(observed.lock().unwrap().as_slice(), &[expected]);
        if now == 32.0 {
            hook(&mut server, "first", Some(expected));
        } else {
            hook(&mut server, "repeat", None);
        }
    }
    println!("FACILITY_NATIVE_ROUTE kind=28 first_owner_tick=32 payload={expected:?}");
    hook(&mut server, "stop", None);
}
