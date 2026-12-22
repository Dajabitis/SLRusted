//! Ordinary typed-event bridge fixture; synthetic outcome values, not a recipe test.
use super::*;
use sl_game::slforge_sdk::{Game, Plugin, Plugins, Registration, Result as PluginResult};
use sl_plugin_api::{Scp914ItemOutcome, Scp914ItemOutput, Scp914ItemSetting, Scp914ItemSource};

type Trace = Arc<Mutex<Vec<Scp914ItemOutcome>>>;
struct NativeProbe(Trace);

impl Plugin for NativeProbe {
    const ID: &'static str = "scp914-native-outcome-probe";

    fn register(&self, reg: &mut Registration<'_>) -> PluginResult {
        let trace = self.0.clone();
        reg.on_scp914_item_outcome(move |_game, value| {
            trace.lock().unwrap().push(value);
            Ok(())
        })
    }
}

fn game(f: &mut Harness) -> Game<'_> {
    Game::new(
        &mut f.session,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
    )
}

fn fixtures(scene: u64, seed: u16) -> [(Scp914ItemOutcome, String); 3] {
    use Scp914ItemOutput as Output;
    use Scp914ItemSetting as Setting;
    use Scp914ItemSource as Source;

    let (a, b, c, d, e) = (seed, seed + 1, seed + 2, seed + 3, seed + 4);
    let world = |serial| u32::from(serial) + 100_000;
    let (na, nb, nd) = (world(a), world(b), world(d));
    [
        (
            Scp914ItemOutcome::new(
                scene,
                Setting::Rough,
                Source::WorldPickup {
                    item_type: 8,
                    serial: a,
                    net_id: na,
                },
                vec![],
            ),
            format!("{scene}\t0\tWorldPickup,8,{a},{na},-\t0\n"),
        ),
        (
            Scp914ItemOutcome::new(
                scene,
                Setting::OneToOne,
                Source::WorldPickup {
                    item_type: 7,
                    serial: b,
                    net_id: nb,
                },
                vec![Output::WorldPickup {
                    item_type: 7,
                    serial: b,
                    net_id: nb,
                    position: Some([1.5, 2.25, -3.5]),
                    ammo_rounds: None,
                }],
            ),
            format!(
                "{scene}\t2\tWorldPickup,7,{b},{nb},-\t1\tWorldPickup,7,{b},{nb},1.5:2.25:-3.5,-,-\n"
            ),
        ),
        (
            Scp914ItemOutcome::new(
                scene,
                Setting::VeryFine,
                Source::InventoryItem {
                    item_type: 16,
                    serial: c,
                    was_held: true,
                },
                vec![
                    Output::WorldPickup {
                        item_type: 20,
                        serial: d,
                        net_id: nd,
                        position: None,
                        ammo_rounds: Some(2),
                    },
                    Output::InventoryItem {
                        item_type: 20,
                        serial: e,
                    },
                    Output::ReserveAmmo {
                        item_type: 20,
                        rounds: 3,
                    },
                ],
            ),
            format!(
                "{scene}\t4\tInventoryItem,16,{c},-,1\t3\tWorldPickup,20,{d},{nd},-,2,-\tInventoryItem,20,{e},-,-,-,-\tReserveAmmo,20,-,-,-,-,3\n"
            ),
        ),
    ]
}

fn emit(f: &mut Harness, batch: &[(Scp914ItemOutcome, String)]) {
    for (outcome, _) in batch {
        f.server.plugin_events().dispatch(&mut outcome.clone());
    }
}

fn rows(batch: &[(Scp914ItemOutcome, String)]) -> String {
    batch.iter().map(|(_, row)| row.as_str()).collect()
}

#[test]
#[ignore = "stage the local Scp914OutcomeProbe with the exact Host/SDK and PB1 fixtures"]
fn scp914_item_outcomes_match_across_coreclr_and_rust_generations() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let (mut f, unrelated) = Harness::with_map();
    assert!(f.runtime.greenfield.is_some());
    let unrelated_pos = f
        .world
        .get(unrelated)
        .expect("ordinary map pickup")
        .position;
    let scene = f.session.world_id();
    let first = fixtures(scene, 101);
    let retiring = fixtures(scene, 201);
    let reloaded = fixtures(scene, 301);
    let unloaded = fixtures(scene, 401);

    let mut native = Plugins::default();
    let trace = Trace::default();
    native
        .load(&mut game(&mut f), NativeProbe(trace.clone()))
        .unwrap();
    const REPORT: &str = "scp914-outcome-probe/outcome.tsv";
    let log = f.root.join("data").join(REPORT);
    assert!(!log.exists(), "use a fresh probe data directory");

    emit(&mut f, &first);
    assert!(native.has_pending() && f.runtime.has_pending_work());
    assert!(trace.lock().unwrap().is_empty() && !log.exists());
    assert_eq!(native.drain(&mut game(&mut f)), Ok(3));
    f.drain();
    assert_eq!(f.read(REPORT), rows(&first));

    emit(&mut f, &retiring);
    assert!(native.has_pending() && f.runtime.has_pending_work());
    f.host("slforge reload scp914-outcome-probe");
    assert_eq!(native.drain(&mut game(&mut f)), Ok(3));
    f.drain();
    assert_eq!(f.read(REPORT), rows(&first), "retired managed work leaked");

    emit(&mut f, &reloaded);
    assert!(native.has_pending() && f.runtime.has_pending_work());
    assert_eq!(native.drain(&mut game(&mut f)), Ok(3));
    f.drain();
    let expected = rows(&first) + &rows(&reloaded);
    assert_eq!(f.read(REPORT), expected);

    f.host("slforge unload scp914-outcome-probe");
    emit(&mut f, &unloaded);
    assert!(
        native.has_pending(),
        "managed unload removed the Rust subscriber"
    );
    assert!(
        !f.runtime.has_pending_work(),
        "unloaded managed subscriber received an outcome"
    );
    assert_eq!(native.drain(&mut game(&mut f)), Ok(3));
    f.drain();
    assert_eq!(f.read(REPORT), expected);

    let all: Vec<_> = [&first, &retiring, &reloaded, &unloaded]
        .into_iter()
        .flat_map(|batch| batch.iter().map(|(outcome, _)| outcome.clone()))
        .collect();
    assert_eq!(
        *trace.lock().unwrap(),
        all,
        "duplicated, lost or reordered Rust delivery"
    );
    assert_eq!(
        f.world
            .get(unrelated)
            .expect("unrelated pickup kept")
            .position,
        unrelated_pos
    );
    assert_eq!(
        f.session.pickup_views(&f.world).len(),
        1,
        "bridge must not create game items"
    );

    native.shutdown(&mut game(&mut f));
    f.runtime.shutdown_with_bus(f.server.plugin_events());
    assert!(f.runtime.shutdown);
    println!("SLFORGE_SCP914_MIXED_OUTCOME_BRIDGE_VERIFIED=1");
}

pub(super) struct StockStation {
    pub(super) station_id: u32,
    pub(super) config: sl_game::scp914::Config,
    pub(super) pose: sl_game::scp914::Instance,
    pub(super) knob: [f32; 3],
    pub(super) key: [f32; 3],
    pub(super) doors: Vec<u32>,
}

// Reused by the existing Named recipe proof and the paired private post-fact driver.
pub(super) fn install_stock_station(
    f: &mut Harness,
    original_pos: [f32; 3],
    kinds: &[i32],
) -> StockStation {
    use sl_game::geometry::{add, rotate};
    use sl_game::scp914::{Config, Instance, Recipes, interact};
    let data = std::env::var_os("SLRUSTED_TEST_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"));
    let templates =
        sl_proto::Templates::load(&f.schema, &data.join("world/identities.json")).unwrap();
    let facility = MapGenerator::new(&MapGenData::load(data.join("world/mapgen.json")).unwrap())
        .unwrap()
        .generate(12345);
    let (objects, _) = sl_game::map::map_objects(&facility, &templates);
    const SCRIPT: &str = "Scp914.Scp914Controller";
    let station = objects
        .iter()
        .find(|entry| entry.template.behaviour_index(SCRIPT).is_some())
        .expect("generated PB1 map must have SCP-914");
    let cfg = Config::from_template(&station.template).unwrap().0;
    let transform = |point| {
        add(
            station.world_position,
            rotate(station.world_rotation, point),
        )
    };
    let collider = |id| {
        transform(
            station
                .template
                .colliders
                .iter()
                .find(|c| {
                    c.collider_id == id && c.target.as_ref().is_some_and(|t| t.script == SCRIPT)
                })
                .expect("stock SCP-914 control collider")
                .point,
        )
    };
    let door_names = station.template.behaviours[station.template.behaviour_index(SCRIPT).unwrap()]
        .settings["Doors"]
        .as_array()
        .unwrap();
    let mut doors = Vec::new();
    for door in objects.iter().filter(|o| {
        o.instance == station.instance
            && door_names
                .iter()
                .any(|name| name.as_str() == Some(o.template.object.as_str()))
    }) {
        let id = f.world.spawn(
            &mut f.server,
            sl_game::objects::instantiate(&door.template),
            None,
            0.0,
        );
        doors.push(id);
        f.doors
            .add(id, &door.template, door.world_position, door.world_rotation);
        f.session.register_facility_object(
            id,
            &door.template,
            door.world_position,
            door.world_rotation,
            Some(door.instance),
            &mut f.world,
        );
    }
    let station_id = f.world.spawn(
        &mut f.server,
        sl_game::objects::instantiate(&station.template),
        None,
        0.0,
    );
    f.session.register_facility_object(
        station_id,
        &station.template,
        station.world_position,
        station.world_rotation,
        Some(station.instance),
        &mut f.world,
    );
    f.session
        .add_scp914(
            station_id,
            &station.template,
            station.world_position,
            station.world_rotation,
        )
        .unwrap();
    let pose = Instance::from_template(
        station_id,
        &station.template,
        station.world_position,
        station.world_rotation,
        vec![],
        true,
    )
    .unwrap();
    assert!(pose.contains(pose.intake_position));
    assert!(!doors.is_empty(), "stock SCP-914 chamber doors missing");
    assert!(
        !pose.contains(original_pos),
        "neighbor pickup must be outside the intake"
    );

    let items: serde_json::Value =
        serde_json::from_slice(&std::fs::read(data.join("world/items.json")).unwrap()).unwrap();
    f.session
        .set_scp914_recipes(Recipes::from_items_value(&items).unwrap());
    for &kind in kinds {
        let asset = items["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["item_type"].as_i64() == Some(i64::from(kind)))
            .unwrap()["pickup"]["asset_id"]
            .as_u64()
            .unwrap() as u32;
        f.session
            .add_pickup_template(kind, templates.prefabs[&asset].clone(), Some(1.0));
    }
    let knob = collider(interact::CHANGE_MODE);
    let key = collider(interact::ACTIVATE);
    StockStation {
        station_id,
        config: cfg,
        pose,
        knob,
        key,
        doors,
    }
}

#[test]
#[ignore = "stage the local Scp914OutcomeProbe with the exact Host/SDK and PB1 fixtures"]
fn stock_scp914_recipe_reaches_coreclr_and_rust_from_session() {
    use sl_game::scp914::interact;

    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let (mut f, unrelated) = Harness::with_map();
    let original_pos = f.world.get(unrelated).unwrap().position;
    let StockStation {
        station_id,
        config: cfg,
        pose,
        knob,
        key,
        ..
    } = install_stock_station(&mut f, original_pos, &[item::SCP2176, item::COIN]);
    let collider = |control| {
        if control == interact::CHANGE_MODE {
            knob
        } else {
            key
        }
    };
    let source_id = f
        .session
        .plugin_spawn_pickup(
            item::SCP2176,
            pose.intake_position,
            [0., 0., 0., 1.],
            &mut f.world,
            &mut f.server,
            0.0,
        )
        .unwrap();
    let input = f
        .session
        .pickup_views(&f.world)
        .into_iter()
        .find(|p| p.net_id == source_id)
        .unwrap();
    f.connect();
    f.session.set_role(
        PLAYER,
        role::CLASS_D,
        &f.players,
        &mut f.world,
        &mut f.server,
        0.0,
        &mut rand::thread_rng(),
    );
    let mut native = Plugins::default();
    let trace = Trace::default();
    native
        .load(&mut game(&mut f), NativeProbe(trace.clone()))
        .unwrap();
    let activate = |fixture: &mut Harness, control| {
        assert!(fixture.session.teleport(
            PLAYER,
            collider(control),
            &mut fixture.server,
            fixture.now
        ));
        assert!(fixture.session.interact_scp914(
            PLAYER,
            station_id,
            control,
            &fixture.players,
            &mut fixture.world,
            &mut fixture.server,
            fixture.now,
        ));
    };
    for _ in 0..2 {
        activate(&mut f, interact::CHANGE_MODE);
        let dt = cfg.knob_change_cooldown + 0.1;
        f.now += dt;
        f.session.update_scp914(
            &f.players,
            &mut f.world,
            &mut f.server,
            &mut f.doors,
            f.now,
            dt,
        );
    }
    activate(&mut f, interact::ACTIVATE);

    const REPORT: &str = "scp914-outcome-probe/outcome.tsv";
    assert!(
        !f.root.join("data").join(REPORT).exists(),
        "fresh probe data required"
    );
    // One ordinary station cycle followed by the owner-frame world-event drain.
    // No direct dispatch, packet, mocked recipe, socket, or external process.
    let dt = 0.05;
    for _ in 0..((cfg.total_sequence_time + 0.25) / dt).ceil() as usize {
        f.now += dt;
        f.session.update_scp914(
            &f.players,
            &mut f.world,
            &mut f.server,
            &mut f.doors,
            f.now,
            dt,
        );
    }
    assert!(
        f.world.get(source_id).is_none(),
        "stock recipe consumed the source"
    );
    assert!(
        !native.has_pending(),
        "game state commits before delivering outcomes"
    );
    f.tick(0.0);
    assert_eq!(native.drain(&mut game(&mut f)), Ok(1));
    f.drain();
    let outcomes = trace.lock().unwrap();
    assert_eq!(outcomes.len(), 1);
    let outcome = &outcomes[0];
    assert_eq!(outcome.setting(), Scp914ItemSetting::OneToOne);
    assert_eq!(
        outcome.source(),
        Scp914ItemSource::WorldPickup {
            item_type: item::SCP2176,
            serial: input.serial,
            net_id: source_id,
        }
    );
    assert_eq!(outcome.outputs().len(), 12);
    let receipt = f.read(REPORT);
    assert_eq!(receipt.lines().count(), 1);
    let cells: Vec<_> = receipt.trim_end().split('\t').collect();
    assert_eq!(cells.len(), 16);
    assert_eq!(cells[0], outcome.scene().to_string());
    assert_eq!(cells[1], "2");
    assert_eq!(
        cells[2],
        format!(
            "WorldPickup,{},{},{},-",
            item::SCP2176,
            input.serial,
            source_id
        )
    );
    assert_eq!(cells[3], "12");
    let mut distinct = std::collections::BTreeSet::new();
    for (&output, cell) in outcome.outputs().iter().zip(&cells[4..]) {
        let Scp914ItemOutput::WorldPickup {
            item_type: item::COIN,
            serial,
            net_id,
            position: Some(pos),
            ammo_rounds: None,
        } = output
        else {
            panic!("stock outcome must contain twelve actual coin pickups: {output:?}");
        };
        assert!(distinct.insert(serial));
        assert_eq!(f.world.get(net_id).unwrap().position, pos);
        let row: Vec<_> = cell.split(',').collect();
        assert_eq!(row.len(), 7);
        assert_eq!(row[0], "WorldPickup");
        assert_eq!(row[1], item::COIN.to_string());
        assert_eq!(row[2], serial.to_string());
        assert_eq!(row[3], net_id.to_string());
        let projected: Vec<_> = row[4]
            .split(':')
            .map(|n| n.parse::<f32>().unwrap())
            .collect();
        assert_eq!(projected, pos);
        assert_eq!(row[5..], ["-", "-"]);
    }
    assert_eq!(f.world.get(unrelated).unwrap().position, original_pos);
    drop(outcomes);
    native.shutdown(&mut game(&mut f));
    f.runtime.shutdown_with_bus(f.server.plugin_events());
    assert!(f.runtime.shutdown);
    println!("SLFORGE_SCP914_MIXED_STOCK_RECIPE_VERIFIED=1");
}
