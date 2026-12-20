//! Installed C# witness through the real inventory FIFO; no sockets or hand-dispatched events.
use super::*;
use mirror_proto::{NetworkWriter, message_id};
use sl_config::slforge::ManagedBackend;
use sl_game::firearms::FirearmTemplates;
use sl_game::inventory::item_event::REMOVED_CONSUMED;
use sl_game::pickups::SEARCH_REQUEST;
use std::collections::BTreeMap;
use std::sync::Mutex;

const WITNESS: &str = "witness.local.inventory-state-post";
const FLAG: &str = "SLFORGE_PRIVATE_INVENTORY_STATE_POST";
const OPS: [&str; 3] = ["item_selected", "item_removed", "attachment_changed"];
const GUN: i32 = item::GUN_COM15;
const STATION: u32 = 1446714706;
const ROT: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

fn path(k: &str) -> PathBuf { std::env::var_os(k).expect(k).into() }

fn check_log(path: &Path, rows: &[String]) {
    let log = std::fs::read_to_string(path).expect("actual witness output");
    assert_eq!(log.lines().collect::<Vec<_>>(), rows.iter().map(String::as_str).collect::<Vec<_>>());
}

fn refused(log: &Path) {
    let p = path("SLFORGE_PUBLIC_API_FIXTURE").canonicalize().unwrap();
    let scope = ManagedScope {
        plugins: p.join("plugins"), dependencies: vec![], configs: p.join("configs"),
        data: p.join("data"), embedded_root: None,
    };
    let settings = SlForgeSettings {
        enabled: true, managed_backend: ManagedBackend::Greenfield, mode: Default::default(),
        host: path("SLFORGE_GAMEPLAY_HOST").canonicalize().unwrap(),
        nethost: path("SLFORGE_NETHOST").canonicalize().unwrap(), plugins: scope.plugins.clone(),
    };
    let mut server = MirrorServer::new(Default::default());
    assert!(Runtime::start(&settings, vec![scope], &mut server).is_none());
    check_log(log, &["enable".into(), "disable".into()]);
    println!("INVENTORY_STATE_OLD_REFUSED_AND_RETIRED");
}

struct Trace {
    native: Arc<Mutex<Vec<String>>>,
    rows: Vec<String>,
    log: PathBuf,
    costs: BTreeMap<String, u64>,
    delivers: bool,
}
impl Trace {
    fn check(&mut self, f: &mut Harness, phase: &str, expected: &[String]) {
        f.tick(0.0);
        let got = std::mem::take(&mut *self.native.lock().unwrap());
        assert_eq!(got.as_slice(), expected, "{phase}: real native changes");
        let mut wanted = BTreeMap::<String, u64>::new();
        if self.delivers {
            for row in &got {
                let op = match row.split_once(';').unwrap().0 {
                    "15" => OPS[0], "16" => OPS[1], "22" => OPS[2], n => panic!("unexpected route {n}"),
                };
                *wanted.entry(op.into()).or_default() += 1;
                self.rows.extend(["typed", "virtual"].map(|stage| format!("{stage};{row}")));
            }
        }
        check_log(&self.log, &self.rows);
        let mut actual = BTreeMap::new();
        for row in f.runtime.take_cost_snapshot() {
            if !OPS.contains(&row.operation.as_str()) { continue; }
            assert_eq!(row.plugin_id, WITNESS);
            assert_eq!((row.rejections, row.dropped_records), (0, 0));
            *self.costs.entry(row.operation.clone()).or_default() += row.calls;
            assert!(actual.insert(row.operation, row.calls).is_none());
        }
        assert_eq!(actual, wanted, "{phase}: real owner costs");
        println!("INVENTORY_STATE_PHASE {phase}");
        for row in got { println!("INVENTORY_STATE_NATIVE {row}"); }
        f.tick(0.0);
        assert!(self.native.lock().unwrap().is_empty(), "{phase}: duplicate on redrain");
        check_log(&self.log, &self.rows);
        assert!(!f.runtime.take_cost_snapshot().iter().any(|c| OPS.contains(&c.operation.as_str())));
    }
}

// Setup puts pinned stock pickup bytes into the scene; only stock player search moves inventory.
fn pickup(f: &mut Harness, kind: i32, request: u8) -> u16 {
    let position = f.session.role(PLAYER).unwrap().position;
    let net = f.session.plugin_spawn_pickup(kind, position, ROT, &mut f.world, &mut f.server, f.now).unwrap();
    let serial = f.session.pickup_views(&f.world).into_iter().find(|p| p.net_id == net).unwrap().serial;
    let mut w = NetworkWriter::new();
    w.write_u8(request).write_u32(net).write_f64(f.now).write_f64(f.now);
    assert!(f.session.on_search(PLAYER, message_id(SEARCH_REQUEST), w.as_bytes(), &mut f.world, &mut f.server, f.now));
    assert!(!f.session.inventory_items(PLAYER).contains(&(serial, kind)));
    for _ in 0..60 {
        f.tick(0.1);
        let committed = f.session.inventory_items(PLAYER).contains(&(serial, kind));
        assert_eq!(committed, f.world.get(net).is_none());
        if committed { return serial; }
    }
    panic!("stock pickup did not commit");
}

fn select(f: &mut Harness, serial: u16) -> Option<(u16, i32)> {
    f.session.on_select_item(PLAYER, &serial.to_le_bytes(), &f.players, &mut f.world, &mut f.server, f.now)
}
fn med(f: &mut Harness, serial: u16, start: bool) {
    let mut w = NetworkWriter::new();
    w.write_u8(u8::from(!start)).write_u16(serial);
    assert!(f.session.on_usable(PLAYER, w.as_bytes(), &mut f.server, f.now));
}
fn attach(f: &mut Harness, serial: u16, code: u32) {
    let mut w = NetworkWriter::new();
    w.write_u16(serial).write_u32(code);
    assert!(f.session.on_attachment_change(PLAYER, w.as_bytes()));
}
fn firearm(f: &Harness, serial: u16) -> (u32, i32, bool) {
    let inv = f.session.inventories().unwrap();
    let item = inv.firearms.get(serial).unwrap();
    (item.code, item.magazine_ammo() + item.chambered() + i32::from(inv.reserve_ammo(PLAYER, item::AMMO_9)), item.busy())
}
fn station_status(f: &Harness, template: &sl_proto::ObjectTemplate, net: u32) -> u8 {
    let script = "InventorySystem.Items.Firearms.Attachments.WorkstationController";
    let c = template.behaviour_index(script).unwrap();
    let slot = template.behaviours[c].sync_var_index("Status").unwrap();
    f.world.get(net).unwrap().components[c].state().sync_vars.get(slot)[0]
}

#[test]
#[ignore = "one process per explicitly pinned no-socket installed inventory arm"]
fn installed_stock_inventory_state_post_cohort() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let case = std::env::var("SLFORGE_INVENTORY_STATE_CASE").expect("explicit case");
    assert_eq!(std::env::var(FLAG).ok().as_deref(),
        matches!(case.as_str(), "green" | "green-idle" | "old-requested").then_some("1"));
    let log = path("SLFORGE_INVENTORY_STATE_LOG");
    assert!(log.is_absolute() && log.parent().unwrap().is_dir() && !log.exists());
    if case == "old-requested" { refused(&log); return; }
    let backend = match case.as_str() {
        "named" => ManagedBackend::Named,
        "green" | "green-off" | "green-idle" | "old-off" => ManagedBackend::Greenfield,
        _ => panic!("unexpected case: {case}"),
    };
    let data = path("SLRUSTED_TEST_DATA");
    let (mut f, _) = Harness::with_managed_backend(false, backend);
    assert_eq!(f.runtime.host.is_some(), backend == ManagedBackend::Named);
    assert_eq!(f.runtime.greenfield.is_some(), backend == ManagedBackend::Greenfield);
    let mut tr = Trace { native: Default::default(), rows: vec!["enable".into()], log,
        costs: BTreeMap::new(), delivers: matches!(case.as_str(), "named" | "green") };
    check_log(&tr.log, &tr.rows);
    let player = f.connect();
    f.session.set_role(PLAYER, role::CLASS_D, &f.players, &mut f.world, &mut f.server, f.now, &mut rand::thread_rng());
    f.tick(0.01);
    assert!(f.session.set_health(PLAYER, 20., &f.players, &mut f.world, &mut f.server, f.now));
    let _ = f.runtime.take_cost_snapshot();
    let incarnation = f.session.plugin_player_incarnation(PLAYER);
    assert!(player.net_id > 0 && incarnation != 0);
    let actor = format!("{PLAYER};{};{};{incarnation}", player.net_id, player.player_id);

    macro_rules! watch {
        ($event:ident, $id:literal, $($field:ident),+) => {{
            let tr = tr.native.clone();
            f.server.plugin_events().subscribe::<sl_plugin_api::$event>(move |v| {
                let mut row = format!("{};{};{};{};{};{};{}", $id, v.connection_id, v.net_id,
                    v.player_id, v.player_incarnation, v.serial, v.item_type);
                $(row.push_str(&format!(";{}", v.$field));)+
                tr.lock().unwrap().push(row);
            }).unwrap()
        }};
    }
    let native_drops = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let drops = native_drops.clone();
    let drop_probe = f.server.plugin_events().subscribe::<sl_plugin_api::ItemDropped>(move |_| {
        drops.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }).unwrap();
    let subs = [watch!(ItemSelected, 15, previous_serial, previous_type),
        watch!(ItemRemoved, 16, cause), watch!(AttachmentChanged, 22, old_code, new_code)];
    let selected = |serial, ty, prev, prev_ty| format!("15;{actor};{serial};{ty};{prev};{prev_ty}");

    let items = std::fs::read_to_string(data.join("world/items.json")).unwrap();
    let item_json: serde_json::Value = serde_json::from_str(&items).unwrap();
    let assets = sl_proto::Templates::load(&f.schema, &data.join("world/identities.json")).unwrap();
    let item_row = item_json["items"].as_array().unwrap().iter().find(|r| r["item_type"].as_i64() == Some(i64::from(GUN))).unwrap();
    let gun_asset = u32::try_from(item_row["pickup"]["asset_id"].as_u64().unwrap()).unwrap();
    f.session.add_pickup_template(GUN, assets.prefabs[&gun_asset].clone(), Some(1.0));
    let gun = pickup(&mut f, GUN, 51);
    let kit = pickup(&mut f, item::MEDKIT, 52);
    tr.check(&mut f, "pickup-not-selection-or-removal", &[]);
    assert_eq!(select(&mut f, gun), Some((gun, GUN)));
    assert!(tr.native.lock().unwrap().is_empty(), "selection escaped owner FIFO");
    tr.check(&mut f, "select-firearm", &[selected(gun, GUN, 0, -1)]);
    assert_eq!(select(&mut f, gun), None);
    assert_eq!(select(&mut f, u16::MAX), None);
    for _ in 0..125 { f.tick(0.02); }
    tr.check(&mut f, "unchanged-or-inaccessible-selection", &[]);

    let template = &assets.prefabs[&STATION];
    let start = f.session.role(PLAYER).unwrap().position;
    let station = f.world.spawn(&mut f.server, sl_game::objects::instantiate(template), None, f.now);
    f.session.register_facility_object(station, template, start, ROT, None, &mut f.world);
    assert!(f.session.workstation_handles(station));
    let (old, ammunition, busy) = firearm(&f, gun);
    assert!(!busy);
    let firearm_templates = FirearmTemplates::parse(&items).unwrap();
    let spec = firearm_templates.get(GUN).unwrap();
    let code = (0..32_u32).map(|bit| spec.validate_code(1_u32 << bit))
        .find(|&c| c != old).expect("pinned COM-15 must author a distinct attachment");
    assert_eq!(spec.validate_code(code), code);
    assert_eq!(station_status(&f, template, station), 0);
    attach(&mut f, gun, code);
    assert_eq!(firearm(&f, gun).0, old);
    let mut w = NetworkWriter::new();
    w.write_u32(station).write_u8(0);
    assert!(f.session.on_workstation_interact(PLAYER, &mut f.world, w.as_bytes(), f.now));
    assert_eq!(station_status(&f, template, station), 1);
    f.tick(1.01);
    assert_eq!(station_status(&f, template, station), 3);
    let away = [start[0] + 8.0, start[1], start[2]];
    assert!(f.session.teleport(PLAYER, away, &mut f.server, f.now));
    attach(&mut f, gun, code);
    assert_eq!(firearm(&f, gun).0, old);
    assert!(f.session.teleport(PLAYER, start, &mut f.server, f.now));
    attach(&mut f, kit, code);
    attach(&mut f, gun, old);
    assert_eq!(firearm(&f, gun).0, old);
    tr.check(&mut f, "offline-distant-wrong-item-no-change", &[]);
    attach(&mut f, gun, code);
    assert_eq!(firearm(&f, gun), (code, ammunition, false));
    assert!(tr.native.lock().unwrap().is_empty(), "attachment escaped owner FIFO");
    tr.check(&mut f, "workstation-change", &[format!("22;{actor};{gun};{GUN};{old};{code}")]);
    attach(&mut f, gun, code);
    tr.check(&mut f, "same-normalized-code", &[]);

    assert_eq!(select(&mut f, 0), Some((0, -1)));
    tr.check(&mut f, "hands-empty", &[selected(0, -1, gun, GUN)]);
    assert_eq!(select(&mut f, kit), Some((kit, item::MEDKIT)));
    tr.check(&mut f, "select-medkit", &[selected(kit, item::MEDKIT, 0, -1)]);
    med(&mut f, kit, true);
    f.tick(1.0);
    med(&mut f, kit, false);
    f.tick(4.1);
    assert_eq!(f.session.health(PLAYER).unwrap().health, 20.0);
    assert!(f.session.inventory_items(PLAYER).contains(&(kit, item::MEDKIT)));
    tr.check(&mut f, "medkit-cancelled", &[]);
    let count = f.session.pickup_views(&f.world).len();
    med(&mut f, kit, true);
    f.tick(4.1);
    assert_eq!(f.session.health(PLAYER).unwrap().health, 85.0);
    assert!(!f.session.inventory_items(PLAYER).contains(&(kit, item::MEDKIT)));
    assert!(f.session.inventories().unwrap().current(PLAYER).is_none());
    assert_eq!(f.session.pickup_views(&f.world).len(), count);
    tr.check(&mut f, "medkit-consumed-without-selection-or-drop", &[format!("16;{actor};{kit};{};{REMOVED_CONSUMED}", item::MEDKIT)]);

    f.runtime.shutdown_with_bus(f.server.plugin_events());
    assert!(f.runtime.shutdown && f.runtime.host.is_none() && f.runtime.greenfield.is_none());
    tr.rows.push("disable".into());
    tr.delivers = false;
    assert_eq!(select(&mut f, gun), Some((gun, GUN)));
    tr.check(&mut f, "after-stop-native-only", &[selected(gun, GUN, 0, -1)]);
    assert_eq!(native_drops.load(std::sync::atomic::Ordering::Relaxed), 0);
    assert!(f.server.plugin_events().unsubscribe(drop_probe));
    for sub in subs { assert!(f.server.plugin_events().unsubscribe(sub)); }
    println!("INVENTORY_STATE_COSTS {}", serde_json::json!(tr.costs));
    println!("INVENTORY_STATE_INSTALLED case={case}");
}
