use std::{path::PathBuf, sync::Arc};

use mirror_proto::{Message, NetworkReader, unbatch};
use sl_mapgen::{MapGenData, MapGenerator};
use sl_net::world::NetObject;
use sl_proto::Schema;

use super::*;
use crate::{
    geometry::sqr_distance,
    inventory::{Inventories, ItemData, item},
    map::{MapObject, map_objects},
    objects::instantiate,
    player::PlayerFactory,
    spawnpoints::RoleSpawnpoints,
    waypoints::Waypoints,
    zones::Rooms,
};

const ALARM: &str = "MapGeneration.Decoration.EnvironmentalAlarmSync";
const MARKER: &str = "explosion_alarm_trigger";

fn fire(
    session: &mut Session,
    players: &Players,
    world: &mut World,
    server: &mut MirrorServer,
    item: i32,
    center: Vec3,
    now: f64,
) {
    let attacker = Attacker {
        net_id: 0,
        player_id: 0,
        nickname: String::new(),
        role: crate::roles::role::CLASS_D,
        unit_name_id: 0,
    };
    assert!(session.grenades.spawn(
        0,
        attacker,
        item,
        42,
        None,
        center,
        [0.0, 0.0, 0.0, 1.0],
        [0.0; 3],
        [0.0; 3],
        &session.schema,
        &session.waypoints,
        world,
        server,
        now,
        false,
        None,
    ));
    let projectile = session
        .grenades
        .active
        .pop()
        .expect("configured stock projectile");
    projectile.destroy(world, server, now);
    session.explode_grenade(projectile, players, world, server, now, None);
}

fn wire_state(payload: &[u8], initial: bool) -> bool {
    let mut reader = NetworkReader::new(payload);
    assert_eq!(
        reader.read_var_u64().unwrap(),
        1,
        "only the stock alarm component"
    );
    if initial {
        assert_eq!(reader.read_u8().unwrap(), 1, "one bool in Spawn");
    } else {
        // Stock PB1 writes a SyncObject dirty mask even when there are no SyncObjects.
        assert_eq!(reader.read_u8().unwrap(), 17, "two dirty masks and bool");
        assert_eq!(reader.read_u64().unwrap(), 0, "stock SyncObject mask");
        assert_eq!(reader.read_u64().unwrap(), 1, "stock IsEnabled bit");
    }
    let enabled = reader.read_u8().unwrap();
    assert!(matches!(enabled, 0 | 1), "canonical stock IsEnabled bool");
    assert_eq!(reader.remaining(), 0);
    enabled == 1
}

fn deltas(world: &mut World, peer: ConnectionId, now: f64, ids: &[u32]) -> Vec<(u32, bool)> {
    let mut seen = world
        .entity_states(peer, now)
        .into_iter()
        .filter_map(|message| match message {
            Message::EntityState { net_id, payload } if ids.contains(&net_id) => {
                Some((net_id, wire_state(&payload, false)))
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    seen.sort_unstable();
    seen
}

#[test]
#[ignore = "requires stock PB1 fixture plus separately generated exact authored identities overlay"]
fn pb1_authored_explosion_alarm_uses_native_state_and_independent_additive_time() {
    let data =
        PathBuf::from(std::env::var_os("SLRUSTED_PB1_ALARM_TEST_DATA").expect("stock PB1 data"));
    let overlay = PathBuf::from(
        std::env::var_os("SLRUSTED_PB1_ALARM_TEST_IDENTITIES").expect("verified authored overlay"),
    );
    let schema = Arc::new(Schema::load(&data.join("schema/schema.json")).unwrap());
    let templates = Templates::load(&schema, &overlay).unwrap();
    let mapgen = MapGenData::load(data.join("world/mapgen.json")).unwrap();
    let active_sources: std::collections::HashSet<&str> = mapgen
        .rooms
        .values()
        .flat_map(|room| room.identities.iter())
        .filter(|identity| identity.active)
        .filter_map(|identity| identity.source_key.as_deref())
        .collect();
    assert_eq!(
        templates
            .nested_by_source
            .iter()
            .filter(
                |(source, template)| active_sources.contains(source.as_str())
                    && template.behaviours.iter().any(|b| {
                        b.script == ALARM
                            && b.settings.get(MARKER).and_then(serde_json::Value::as_bool)
                                == Some(true)
                    })
            )
            .count(),
        14
    );
    // Selected objects must be reached through the same room/map registration as the server.
    let facility = MapGenerator::new(&mapgen).unwrap().generate(424242);
    let rooms = Rooms::new(&facility);
    let (objects, _) = map_objects(&facility, &templates);
    let valid = |object: &MapObject| {
        let component = object.template.behaviour_index(ALARM)?;
        let b = &object.template.behaviours[component];
        if b.settings.get(MARKER)?.as_bool()? && rooms.room_zone(object.instance) == 2 {
            let idx = rooms.room_at(object.world_position, None)?;
            assert_eq!(
                idx, object.instance,
                "alarm position resolves its authored HCZ room"
            );
            assert_eq!(component, 0);
            assert_eq!(object.template.behaviours.len(), 1);
            rooms.room_position(idx)
        } else {
            None
        }
    };
    let positions = objects.iter().map(valid).collect::<Vec<_>>();
    let (first, second) = positions
        .iter()
        .enumerate()
        .find_map(|(i, &a)| {
            let a = a?;
            positions
                .iter()
                .enumerate()
                .skip(i + 1)
                .find_map(|(j, &b)| {
                    let b = b?;
                    (a[1] == b[1] && sqr_distance(a, b) > 0.0 && sqr_distance(a, b) < 40.0 * 40.0)
                        .then_some((i, j))
                })
        })
        .expect("two nearby distinct authored HCZ alarm rooms on seed 424242");
    let a_origin = positions[first].unwrap();
    let b_origin = positions[second].unwrap();
    let edge = [a_origin[0], a_origin[1] - 20.0, a_origin[2]];
    assert!(sqr_distance(edge, objects[first].world_position) > 400.0);
    let overlap = std::array::from_fn(|i| (a_origin[i] + b_origin[i]) * 0.5);

    let players = Players::new(
        PlayerFactory::new(schema.clone(), &templates, Default::default(), 0).unwrap(),
        "pb1-explosion-alarm-test".into(),
    );
    let mut session = Session::new(
        Default::default(),
        schema.clone(),
        RoleSpawnpoints::new(&[], &facility, &mut rand::thread_rng()),
        Waypoints::default(),
        None,
        20,
    );
    session.set_rooms(rooms);
    let items = std::fs::read_to_string(data.join("world/items.json")).unwrap();
    session.set_inventories(Inventories::new(ItemData::parse(&items).unwrap()));
    assert!(session.set_grenade_templates(&templates) >= 2);
    let mut world = World::new();
    let mut server = MirrorServer::new(Default::default());
    let peer = |world: &mut World, server: &mut MirrorServer, conn, now| {
        server.on_connected(conn, now);
        world
            .add_player(server, conn, NetObject::new(0, 100, vec![]), now)
            .unwrap();
    };
    peer(&mut world, &mut server, 1, 0.0);
    let mut register = |object: MapObject| {
        let id = world.spawn(&mut server, object.object, None, 0.0);
        session.register_facility_object(
            id,
            &object.template,
            object.world_position,
            object.world_rotation,
            Some(object.instance),
            &mut world,
        );
        id
    };
    let first_template = objects[first].template.clone();
    let first_location = objects[first].world_position;
    let first_room = objects[first].instance;
    let mut objects = objects.into_iter();
    let first_id = register(objects.nth(first).unwrap());
    let second_id = register(objects.nth(second - first - 1).unwrap());

    // A real copy from an older extract with no marker cannot opt in by name/asset alone.
    let mut old = first_template.clone();
    old.behaviours[0].settings.remove(MARKER);
    old.behaviours[0].settings.remove("death_alarm_trigger");
    let unmarked_id = world.spawn(&mut server, instantiate(&old), None, 0.0);
    session.register_facility_object(
        unmarked_id,
        &old,
        first_location,
        old.local_rotation,
        Some(first_room),
        &mut world,
    );
    let ids = [first_id, second_id, unmarked_id];

    // DeathAlarmTrigger uses the attacker's current team, not the footprint role.
    // The test fixture is generated from the same PB1 prefab as the explosion trigger.
    assert_eq!(
        first_template.behaviours[0]
            .settings
            .get("death_alarm_trigger")
            .and_then(serde_json::Value::as_bool),
        Some(true)
    );
    let kill = DamageHandler {
        attacker: Some(Attacker {
            net_id: 1,
            player_id: 1,
            nickname: String::new(),
            role: crate::roles::role::SCIENTIST,
            unit_name_id: 0,
        }),
        damage: 100.0,
        kind: Kind::Scp1509 {
            move_direction: [0.0; 3],
        },
    };
    for role in [
        crate::roles::role::SCIENTIST,
        crate::roles::role::FACILITY_GUARD,
    ] {
        session.facility.on_alarm_death(
            crate::roles::role::CLASS_D,
            edge,
            &kill,
            Some(role),
            &session.rooms,
            None,
        );
    }
    session.facility.on_alarm_death(
        crate::roles::role::CLASS_D,
        edge,
        &kill,
        None,
        &session.rooms,
        None,
    );
    session.facility.on_alarm_death(
        crate::roles::role::SCP_079,
        edge,
        &kill,
        Some(crate::roles::role::CLASS_D),
        &session.rooms,
        None,
    );
    let environmental = DamageHandler {
        attacker: Some(kill.attacker.clone().unwrap()),
        damage: 100.0,
        kind: Kind::Warhead,
    };
    session.facility.on_alarm_death(
        crate::roles::role::CLASS_D,
        edge,
        &environmental,
        Some(crate::roles::role::CLASS_D),
        &session.rooms,
        None,
    );
    session.facility.on_alarm_death(
        crate::roles::role::CLASS_D,
        [edge[0], edge[1] - 0.125, edge[2]],
        &kill,
        Some(crate::roles::role::CLASS_D),
        &session.rooms,
        None,
    );
    session.facility.update(&schema, &mut world, 0.0);
    assert!(deltas(&mut world, 1, 0.1, &ids).is_empty());

    session.facility.on_alarm_death(
        crate::roles::role::CLASS_D,
        edge,
        &kill,
        Some(crate::roles::role::CLASS_D),
        &session.rooms,
        None,
    );
    session.facility.update(&schema, &mut world, 0.0);
    assert_eq!(deltas(&mut world, 1, 0.2, &ids), [(first_id, true)]);
    session.facility.on_alarm_death(
        crate::roles::role::CLASS_D,
        edge,
        &kill,
        Some(crate::roles::role::CLASS_D),
        &session.rooms,
        None,
    );
    // Two deaths and a grenade add 20 seconds each to the same timer.
    session
        .facility
        .on_explosion_grenade(edge, &session.rooms, None);
    session.facility.update(&schema, &mut world, 40.0);
    assert!(deltas(&mut world, 1, 0.3, &ids).is_empty());
    session.facility.update(&schema, &mut world, 20.0);
    assert_eq!(deltas(&mut world, 1, 0.4, &ids), [(first_id, false)]);

    let next = |s: &mut Session, w: &mut World, m: &mut MirrorServer, item, center, at, dt| {
        fire(s, &players, w, m, item, center, at);
        s.facility.update(&schema, w, dt);
        deltas(w, 1, at, &ids)
    };
    assert!(
        next(
            &mut session,
            &mut world,
            &mut server,
            item::GRENADE_FLASH,
            edge,
            1.0,
            0.0
        )
        .is_empty()
    );
    assert!(
        next(
            &mut session,
            &mut world,
            &mut server,
            item::GRENADE_HE,
            [edge[0], edge[1] - 0.125, edge[2]],
            2.0,
            0.0
        )
        .is_empty()
    );
    assert_eq!(
        next(
            &mut session,
            &mut world,
            &mut server,
            item::GRENADE_HE,
            edge,
            3.0,
            0.0
        ),
        [(first_id, true)]
    );
    session.facility.update(&schema, &mut world, 8.0);
    assert_eq!(
        next(
            &mut session,
            &mut world,
            &mut server,
            item::GRENADE_HE,
            overlap,
            11.0,
            0.0
        ),
        [(second_id, true)],
        "only the new alarm goes dirty; the existing timer accumulates"
    );

    peer(&mut world, &mut server, 2, 12.0);
    server.flush(12.0);
    let mut recovery = Vec::new();
    while let Some(tx) = server.poll_transmit() {
        if tx.conn != 2 {
            continue;
        }
        for packet in unbatch(&tx.data).unwrap().1 {
            if let Some(Message::Spawn(spawn)) = Message::decode(packet).unwrap()
                && ids.contains(&spawn.net_id)
            {
                let payload = spawn
                    .payload
                    .as_deref()
                    .expect("alarm spawn has initial state");
                recovery.push((spawn.net_id, wire_state(payload, true)));
            }
        }
    }
    recovery.sort_unstable();
    assert_eq!(
        recovery,
        [(first_id, true), (second_id, true), (unmarked_id, false)]
    );

    session.facility.update(&schema, &mut world, 19.0);
    assert!(deltas(&mut world, 1, 30.0, &ids).is_empty());
    session.facility.update(&schema, &mut world, 1.0);
    assert_eq!(deltas(&mut world, 1, 31.0, &ids), [(second_id, false)]);
    session.facility.update(&schema, &mut world, 12.0);
    assert_eq!(deltas(&mut world, 1, 43.0, &ids), [(first_id, false)]);

    assert_eq!(
        next(
            &mut session,
            &mut world,
            &mut server,
            item::GRENADE_HE,
            edge,
            44.0,
            0.0
        ),
        [(first_id, true)]
    );
    world.begin_scene_reload(&mut server, 45.0);
    world.clear_scene();
    session.facility.update(&schema, &mut world, 0.0);
    let new_id = world.spawn(&mut server, instantiate(&first_template), None, 46.0);
    session.register_facility_object(
        new_id,
        &first_template,
        first_location,
        first_template.local_rotation,
        Some(first_room),
        &mut world,
    );
    assert!(new_id > unmarked_id);
    session.facility.update(&schema, &mut world, 0.0);
    assert_eq!(
        world.get(new_id).unwrap().components[0]
            .state()
            .sync_vars
            .get(0),
        [0]
    );

    // An older extract can have the explosion marker without verified death metadata.
    let mut explosion_only = first_template.clone();
    explosion_only.behaviours[0]
        .settings
        .remove("death_alarm_trigger");
    let old_id = world.spawn(&mut server, instantiate(&explosion_only), None, 46.0);
    session.register_facility_object(
        old_id,
        &explosion_only,
        first_location,
        explosion_only.local_rotation,
        Some(first_room),
        &mut world,
    );
    session.facility.on_alarm_death(
        crate::roles::role::CLASS_D,
        edge,
        &kill,
        Some(crate::roles::role::CLASS_D),
        &session.rooms,
        None,
    );
    session.facility.update(&schema, &mut world, 0.0);
    assert_eq!(
        world.get(new_id).unwrap().components[0]
            .state()
            .sync_vars
            .get(0),
        [1]
    );
    assert_eq!(
        world.get(old_id).unwrap().components[0]
            .state()
            .sync_vars
            .get(0),
        [0]
    );

    println!("PB1_EXPLOSION_ALARM_WIRE_LIFECYCLE_VERIFIED=1");
}
