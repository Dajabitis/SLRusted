//! Real stock/custom medicine via Session; trusted custom setup is not a custom SDK feature test.
use super::*;
use sl_game::inventory::item_event::REMOVED_CONSUMED;
use sl_plugin_api::{ConsumedCustomItem, ItemRemoved, ItemUseCompleted};
use std::sync::Mutex;

const WITNESS: &str = "witness.local.item-completed";
const FLAG: &str = "SLFORGE_PRIVATE_ITEM_USE_COMPLETED";
const TYPE_ID: &str = "fixture.item-completed.medkit";
const STATE: &str = "ПЂ\0и–¬";

fn path(k: &str) -> PathBuf {
    std::env::var_os(k).expect(k).into()
}

fn check_log(path: &Path, rows: &[String]) {
    let log = std::fs::read_to_string(path).expect("actual C# witness");
    assert_eq!(
        log.lines().collect::<Vec<_>>(),
        rows.iter().map(String::as_str).collect::<Vec<_>>()
    );
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Fact {
    Removed(u32),
    Completed(ItemUseCompleted),
}

fn repr(event: &ItemUseCompleted) -> String {
    fn hex(s: &str) -> String {
        use std::fmt::Write;
        s.bytes().fold(String::new(), |mut out, b| {
            write!(&mut out, "{b:02X}").unwrap();
            out
        })
    }
    let base = format!(
        "{};{};{};{};{};{}",
        event.connection_id,
        event.net_id,
        event.player_id,
        event.player_incarnation,
        event.serial,
        event.item_type
    );
    match &event.custom {
        None => format!("{base};0;0;-;-"),
        Some(c) => format!(
            "{base};{};{};{};{}",
            c.generation,
            c.type_generation,
            hex(&c.type_id),
            hex(&c.state)
        ),
    }
}
fn use_item(f: &mut Harness, serial: u16, start: bool) {
    let [a, b] = serial.to_le_bytes();
    assert!(
        f.session
            .on_usable(PLAYER, &[u8::from(!start), a, b], &mut f.server, f.now)
    );
}
fn cost(f: &Harness, calls: u64) {
    let rows: Vec<_> = f
        .runtime
        .take_cost_snapshot()
        .into_iter()
        .filter(|r| r.operation == "item_use_completed")
        .collect();
    if calls == 0 {
        assert!(rows.is_empty());
        return;
    }
    let [row] = rows.as_slice() else {
        panic!("expected exactly one completion charge");
    };
    assert_eq!(
        (
            row.plugin_id.as_str(),
            row.calls,
            row.rejections,
            row.dropped_records
        ),
        (WITNESS, calls, 0, 0)
    );
}

#[test]
#[ignore = "one process for each pinned installed completion profile; no sockets"]
fn installed_item_completion_preserves_owned_snapshots() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let case = std::env::var("SLFORGE_ITEM_COMPLETED_CASE").expect("explicit case");
    assert_eq!(
        std::env::var(FLAG).ok().as_deref(),
        matches!(case.as_str(), "green" | "green-idle").then_some("1")
    );
    let log = path("SLFORGE_ITEM_COMPLETED_LOG");
    assert!(log.is_absolute() && log.parent().unwrap().is_dir() && !log.exists());
    assert!(
        matches!(case.as_str(), "green" | "green-off" | "green-idle"),
        "unknown installed case {case}"
    );
    let delivers = matches!(case.as_str(), "green");
    let (mut f, _) = Harness::with_map_options(false);
    assert!(f.runtime.greenfield.is_some());
    let player = f.connect();
    f.session.set_role(
        PLAYER,
        role::CLASS_D,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
        &mut rand::thread_rng(),
    );
    f.tick(0.01);
    let incarnation = f.session.plugin_player_incarnation(PLAYER);
    assert!(player.net_id > 0 && incarnation != 0);

    let trace = Arc::new(Mutex::new(Vec::new()));
    let removed = {
        let trace = trace.clone();
        f.server
            .plugin_events()
            .subscribe::<ItemRemoved>(move |v| {
                assert_eq!(v.cause, REMOVED_CONSUMED);
                assert_eq!(v.item_type, item::MEDKIT);
                trace.lock().unwrap().push(Fact::Removed(v.serial));
            })
            .unwrap()
    };
    let completed = {
        let trace = trace.clone();
        f.server
            .plugin_events()
            .subscribe::<ItemUseCompleted>(move |v| {
                trace.lock().unwrap().push(Fact::Completed(v.clone()));
            })
            .unwrap()
    };
    let type_generation = f
        .session
        .register_custom_item_type(TYPE_ID, item::MEDKIT, "fixture")
        .unwrap();
    assert_ne!(type_generation, 0);
    let mut managed = vec!["enable".to_owned()];
    let mut retained = Vec::new();
    let mut observed = 0;
    for (phase, state) in [
        ("stock", None),
        ("unicode", Some(STATE)),
        ("empty", Some("")),
        ("post-stop", None),
    ] {
        let live = phase != "post-stop";
        if !live {
            f.runtime.shutdown_with_bus(f.server.plugin_events());
            assert!(f.runtime.shutdown && f.runtime.greenfield.is_none());
            managed.extend(retained.iter().map(|row| format!("retained;{row}")));
            managed.push("disable".to_owned());
            check_log(&log, &managed);
        }
        let (serial, custom) = if let Some(state) = state {
            let (serial, generation) = f
                .session
                .spawn_custom_item_to_player(
                    PLAYER,
                    TYPE_ID,
                    &f.players,
                    &mut f.world,
                    &mut f.server,
                    f.now,
                )
                .unwrap();
            assert!(f.session.set_custom_item_state(serial, generation, state));
            assert_eq!(
                f.session.custom_item_info(serial, generation),
                Some((TYPE_ID.into(), state.into()))
            );
            (
                serial,
                Some(ConsumedCustomItem {
                    type_id: TYPE_ID.into(),
                    state: state.into(),
                    generation,
                    type_generation,
                }),
            )
        } else {
            (
                f.session
                    .plugin_give_item(
                        PLAYER,
                        item::MEDKIT,
                        0,
                        &f.players,
                        &mut f.world,
                        &mut f.server,
                        f.now,
                    )
                    .unwrap(),
                None,
            )
        };
        assert!(
            f.session
                .set_health(PLAYER, 20.0, &f.players, &mut f.server, f.now)
        );
        assert_eq!(
            f.session.on_select_item(
                PLAYER,
                &serial.to_le_bytes(),
                &f.players,
                &mut f.world,
                &mut f.server,
                f.now
            ),
            Some((serial, item::MEDKIT))
        );
        let mut inventory = f.session.inventory_items(PLAYER);
        assert!(inventory.contains(&(serial, item::MEDKIT)));
        inventory.retain(|(s, _)| *s != serial);
        assert!(trace.lock().unwrap().is_empty());
        use_item(&mut f, serial, true);
        f.tick(0.125);
        use_item(&mut f, serial, false);
        f.tick(4.25);
        assert!(
            trace.lock().unwrap().is_empty(),
            "{phase}: cancellation became completion"
        );
        assert_eq!(f.health(), 20.0);
        check_log(&log, &managed);
        cost(&f, 0);
        use_item(&mut f, serial, true);
        f.tick(0.125);
        f.tick(4.25);
        f.tick(0.125);
        assert_eq!(f.health(), 85.0, "{phase}: stock medkit effect changed");
        assert_eq!(
            f.session.inventory_items(PLAYER),
            inventory,
            "{phase}: consumed once"
        );
        if let Some(instance) = &custom {
            assert!(
                f.session
                    .custom_item_info(serial, instance.generation)
                    .is_none()
            );
        }
        let exp = ItemUseCompleted {
            connection_id: PLAYER,
            net_id: player.net_id,
            player_id: player.player_id,
            player_incarnation: incarnation,
            serial: u32::from(serial),
            item_type: item::MEDKIT,
            custom,
        };
        assert_eq!(
            std::mem::take(&mut *trace.lock().unwrap()),
            [
                Fact::Removed(u32::from(serial)),
                Fact::Completed(exp.clone())
            ],
            "{phase}: owner FIFO"
        );
        let row = repr(&exp);
        if live && delivers {
            managed.push(format!("typed;{row}"));
            retained.push(row.clone());
            observed += 1;
        }
        cost(&f, if live && delivers { 1 } else { 0 });
        check_log(&log, &managed);
        f.tick(0.0);
        assert!(
            trace.lock().unwrap().is_empty(),
            "{phase}: duplicate on redrain"
        );
        cost(&f, 0);
        println!("ITEM_COMPLETED_NATIVE {phase};{row}");
    }
    assert!(f.server.plugin_events().unsubscribe(removed));
    assert!(f.server.plugin_events().unsubscribe(completed));
    println!("ITEM_COMPLETED_COSTS {observed}");
    println!("ITEM_COMPLETED_INSTALLED case={case}");
}
