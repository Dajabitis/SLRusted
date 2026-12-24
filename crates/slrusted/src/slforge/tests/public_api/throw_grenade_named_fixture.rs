//! Installed #49 ThrowableThrown and #65 GrenadeExploded reference witness.
//! Genuine stock PB1 throwable requests and fuse detonations through Session;
//! no event injection and no changes to the native producer. Source-only until the
//! coordinated build/runtime slot.
//!
//! Scope: #49 checks disconnect-before-drain both with no occupant and with a
//! same-connection replacement present. #65 independently checks replacement
//! after #49 already drained and before the projectile detonates.
//! Snowball quiet covers only the observed owner-tick window (completion is not
//! independently proven). Position bits compare the managed event with the same
//! native event; they are not independently compared with projectile state.
//! Flash/invalid/two-player controls live in the native integration fixture
//! only. Strict PB1 pins are required; missing files fail explicitly.
use super::*;
use mirror_proto::NetworkWriter;
use sl_game::waypoints::RelativePosition;
use std::collections::BTreeMap;

const WITNESS: &str = "witness.local.throw-grenade-named";
const OPS: [&str; 2] = ["throwable_thrown", "grenade_exploded"];
const PB1_FILES: [&str; 5] = [
    "schema/schema.json",
    "world/identities.json",
    "world/mapgen.json",
    "world/roles.json",
    "world/items.json",
];

fn require_pinned_pb1(data: &Path) {
    assert_eq!(
        std::env::var("SLRUSTED_STRICT_FIXTURES").as_deref(),
        Ok("1"),
        "Named throw/grenade witness requires SLRUSTED_STRICT_FIXTURES=1"
    );
    assert!(
        data.is_absolute() && data.is_dir(),
        "pinned PB1 root must be an absolute directory: {}",
        data.display()
    );
    for relative in PB1_FILES {
        let file = data.join(relative);
        let metadata = std::fs::metadata(&file).unwrap_or_else(|error| {
            panic!(
                "missing required pinned PB1 file {}: {error}",
                file.display()
            )
        });
        assert!(
            metadata.is_file() && metadata.len() > 0,
            "required pinned PB1 file must be a non-empty file: {}",
            file.display()
        );
    }
}

fn path(key: &str) -> PathBuf {
    std::env::var_os(key).expect(key).into()
}

fn check_log(path: &Path, rows: &[String]) {
    let log = std::fs::read_to_string(path).expect("actual witness output");
    assert_eq!(
        log.lines().collect::<Vec<_>>(),
        rows.iter().map(String::as_str).collect::<Vec<_>>()
    );
}

fn raw_throw(v: &sl_plugin_api::ThrowableThrown) -> String {
    format!(
        "49;{};{};{};{};{};{};{};{};{}",
        v.connection_id,
        v.net_id,
        v.player_id,
        v.player_incarnation,
        v.serial,
        v.item_type,
        v.projectile_net_id,
        i32::from(v.full),
        i32::from(v.cooked)
    )
}

fn raw_boom(v: &sl_plugin_api::GrenadeExploded) -> String {
    let attacker = if v.attacker_connection_id >= 0 {
        format!(
            "{};{};{};{}",
            v.attacker_connection_id,
            v.attacker_net_id,
            v.attacker_player_id,
            v.attacker_incarnation
        )
    } else {
        assert_eq!(
            (
                v.attacker_connection_id,
                v.attacker_net_id,
                v.attacker_player_id,
                v.attacker_incarnation,
            ),
            (-1, 0, 0, 0),
            "absent attacker must have the exact native sentinel before projection",
        );
        "-".to_owned()
    };
    format!(
        "65;{};{};{:08X};{:08X};{:08X}",
        v.attacker_connection_id,
        attacker,
        v.position[0].to_bits(),
        v.position[1].to_bits(),
        v.position[2].to_bits()
    )
}

struct Trace {
    native: Arc<Mutex<Vec<String>>>,
    rows: Vec<String>,
    log: PathBuf,
    costs: BTreeMap<String, u64>,
    delivers: bool,
}

impl Trace {
    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.native.lock().unwrap())
    }

    fn expect(&mut self, f: &mut Harness, phase: &str, native: &[String]) {
        let mut wanted = BTreeMap::<String, u64>::new();
        if self.delivers {
            for row in native {
                let op = match row.split(';').next().unwrap() {
                    "49" => OPS[0],
                    "65" => OPS[1],
                    other => panic!("unexpected route {other}"),
                };
                *wanted.entry(op.to_owned()).or_default() += 1;
                self.rows.push(format!("typed;{row}"));
            }
        }
        check_log(&self.log, &self.rows);
        let mut actual = BTreeMap::new();
        for row in f.runtime.take_cost_snapshot() {
            if !OPS.contains(&row.operation.as_str()) {
                continue;
            }
            assert_eq!(row.plugin_id, WITNESS);
            assert_eq!((row.rejections, row.dropped_records), (0, 0));
            *self.costs.entry(row.operation.clone()).or_default() += row.calls;
            assert!(actual.insert(row.operation, row.calls).is_none());
        }
        assert_eq!(actual, wanted, "{phase}: real owner costs");
        println!("THROW_GRENADE_PHASE {phase}");
        for row in native {
            println!("THROW_GRENADE_NATIVE {row}");
        }
        // Redrain at the same owner tick: no duplicate callbacks, log rows or charges.
        step(f, 0.0);
        assert!(
            self.native.lock().unwrap().is_empty(),
            "{phase}: duplicate on redrain"
        );
        check_log(&self.log, &self.rows);
        assert!(
            !f.runtime
                .take_cost_snapshot()
                .iter()
                .any(|cost| OPS.contains(&cost.operation.as_str()))
        );
    }
}

fn step(f: &mut Harness, dt: f64) {
    f.now += dt;
    f.session
        .update(&f.players, &mut f.world, &mut f.server, &[], f.now);
}

fn request(serial: u16, action: u8) -> Vec<u8> {
    let mut w = NetworkWriter::new();
    w.write_u16(serial).write_u8(action);
    if matches!(action, 1 | 2) {
        w.write_bytes(&[0, 0, 0, 127]);
        RelativePosition::NONE.write(&mut w);
        for _ in 0..3 {
            w.write_f32(0.0);
        }
    }
    w.into_bytes()
}

fn drop_request(serial: u16) -> Vec<u8> {
    let mut w = NetworkWriter::new();
    w.write_u16(serial).write_bool(false);
    w.into_bytes()
}

fn identity(f: &Harness, conn: i32) -> (u32, i32, u64) {
    let player = f.players.get(conn).expect("connected stock player");
    let incarnation = f.session.plugin_player_incarnation(conn);
    assert!(player.net_id > 0 && player.player_id > 0 && incarnation > 0);
    (player.net_id, player.player_id, incarnation)
}

fn give(f: &mut Harness, item_type: i32) -> u16 {
    let inv = f.session.inventories_mut().expect("stock inventories");
    let given = inv
        .give(
            PLAYER,
            item_type,
            1,
            &f.players,
            &mut f.world,
            &mut f.server,
            f.now,
        )
        .expect("stock item serial");
    let serial = inv
        .items(PLAYER)
        .into_iter()
        .find(|&(_, ty)| ty == item_type)
        .expect("given item is in the stock inventory")
        .0;
    assert_eq!(serial, given);
    assert!(
        inv.select(PLAYER, &serial.to_le_bytes(), &f.players, &mut f.world)
            .is_some()
    );
    serial
}

fn throw(f: &mut Harness, serial: u16, action: u8) -> bool {
    f.session.on_throwable(
        PLAYER,
        &request(serial, action),
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
    )
}

fn disconnect(f: &mut Harness) {
    let net = f
        .players
        .get(PLAYER)
        .expect("connected stock player")
        .net_id;
    f.session.on_disconnected(PLAYER, Some(net));
    f.players
        .on_disconnected(&mut f.world, &mut f.server, PLAYER, f.now);
    f.server.on_disconnected(PLAYER);
    f.runtime.note_player_removed(PLAYER);
}

fn reconnect(f: &mut Harness, position: [f32; 3]) -> (u32, i32, u64) {
    let _ = f.connect();
    f.session.set_role(
        PLAYER,
        role::CLASS_D,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
        &mut rand::thread_rng(),
    );
    assert!(f.session.teleport(PLAYER, position, &mut f.server, f.now));
    identity(f, PLAYER)
}

fn tick_until_native(f: &mut Harness, native: &Arc<Mutex<Vec<String>>>) {
    for _ in 0..200 {
        if !native.lock().unwrap().is_empty() {
            return;
        }
        step(f, 0.1);
    }
    panic!("stock fuse did not produce a native event");
}

fn throw_row_prefix(actor: (u32, i32, u64), serial: u16, item_type: i32) -> String {
    format!(
        "49;{PLAYER};{};{};{};{serial};{item_type};",
        actor.0, actor.1, actor.2
    )
}

fn boom_row_prefix(actor: (u32, i32, u64)) -> String {
    format!("65;{PLAYER};{PLAYER};{};{};{};", actor.0, actor.1, actor.2)
}

fn absent_boom_prefix() -> &'static str {
    "65;-1;-;"
}

fn check_position_bits(row: &str, prefix: &str) {
    // Checks the managed event bits against the same native event's bits only.
    // This is a round-trip encoding check, not an independent projectile-state oracle.
    let rest = row
        .strip_prefix(prefix)
        .unwrap_or_else(|| panic!("bad boom row {row}"));
    let bits: Vec<&str> = rest.split(';').collect();
    assert_eq!(bits.len(), 3, "boom row has three position bits: {row}");
    for value in bits {
        let raw = u32::from_str_radix(value, 16).expect("position bits");
        assert!(
            f32::from_bits(raw).is_finite(),
            "position must be finite: {row}"
        );
    }
}

fn parse_full_throw(row: &str, prefix: &str, full: &str, cooked: &str) -> u32 {
    let rest = row
        .strip_prefix(prefix)
        .unwrap_or_else(|| panic!("bad throw row {row}"));
    let parts: Vec<&str> = rest.split(';').collect();
    assert_eq!(parts.len(), 3, "projectile, full and cooked suffix: {row}");
    let projectile: u32 = parts[0].parse().expect("projectile net id");
    assert!(projectile > 0, "spawned projectile net id: {row}");
    assert_eq!((parts[1], parts[2]), (full, cooked), "{row}");
    projectile
}

fn require_witness_entry(root: &Path, entry: &str) {
    let manifest = root.join("plugins").join(WITNESS).join("plugin.json");
    let metadata: serde_json::Value =
        serde_json::from_slice(&std::fs::read(manifest).expect("witness manifest")).unwrap();
    assert_eq!(
        metadata,
        serde_json::json!({
            "id": WITNESS,
            "entryAssembly": "ThrowGrenadeNamedWitness.dll",
            "entryType": entry,
            "apiVersion": 2,
            "dependencies": [],
        }),
        "off must load the active subscriber, not the idle entry point",
    );
}

#[test]
#[ignore = "requires exact Named or Greenfield Host, test package and pinned PB1 scene"]
fn installed_throw_and_grenade_deliver_stock_facts() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let data = path("SLRUSTED_TEST_DATA");
    require_pinned_pb1(&data);
    let log = path("SLFORGE_THROW_GRENADE_NAMED_LOG");
    assert!(log.is_absolute() && !log.exists() && log.parent().unwrap().is_dir());
    let case = std::env::var("SLFORGE_THROW_GRENADE_CASE").expect("explicit installed case");
    assert!(
        matches!(case.as_str(), "green" | "green-idle" | "green-off"),
        "unknown installed case {case}"
    );
    let requested = matches!(case.as_str(), "green" | "green-idle");
    assert_eq!(
        std::env::var("SLFORGE_PRIVATE_THROWN_GRENADE_POST")
            .ok()
            .as_deref(),
        requested.then_some("1"),
        "only Greenfield on cases may request the transport",
    );
    let entry = if matches!(case.as_str(), "idle" | "green-idle") {
        "ThrowGrenadeIdleWitness"
    } else {
        "ThrowGrenadeNamedWitness"
    };
    require_witness_entry(&path("SLFORGE_PUBLIC_API_FIXTURE"), entry);

    let (mut f, _) = Harness::with_map_options(false);
    assert!(f.runtime.greenfield.is_some());
    let mut tr = Trace {
        native: Arc::new(Mutex::new(Vec::new())),
        rows: vec!["enable".into()],
        log: log.clone(),
        costs: BTreeMap::new(),
        delivers: matches!(case.as_str(), "active" | "green"),
    };
    check_log(&tr.log, &tr.rows);
    if case == "off" {
        // Unload the active generation before any stimulus: the witness retires
        // its subscriptions and the host clears its interest bits.
        f.host(&format!("slforge disable {WITNESS}"));
        tr.rows.push("disable".into());
        tr.delivers = false;
        check_log(&tr.log, &tr.rows);
    }

    let assets = sl_proto::Templates::load(&f.schema, &data.join("world/identities.json")).unwrap();
    assert!(f.session.set_grenade_templates(&assets) >= 2);
    let native = tr.native.clone();
    let throw_sub = {
        let native = native.clone();
        f.server
            .plugin_events()
            .subscribe::<sl_plugin_api::ThrowableThrown>(move |value| {
                native.lock().unwrap().push(raw_throw(value));
            })
            .unwrap()
    };
    let boom_sub = {
        let native = native.clone();
        f.server
            .plugin_events()
            .subscribe::<sl_plugin_api::GrenadeExploded>(move |value| {
                native.lock().unwrap().push(raw_boom(value));
            })
            .unwrap()
    };

    let _ = f.connect();
    f.session.set_role(
        PLAYER,
        role::CLASS_D,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
        &mut rand::thread_rng(),
    );
    assert!(
        f.session
            .teleport(PLAYER, [0.0, 1.0, 0.0], &mut f.server, f.now)
    );
    step(&mut f, 0.01);
    let (net, pid, inc) = identity(&f, PLAYER);
    assert!(
        !f.runtime
            .take_cost_snapshot()
            .iter()
            .any(|cost| OPS.contains(&cost.operation.as_str())),
        "setup must not charge the witness"
    );

    // 1. Genuine full HE throw, then genuine fuse detonation.
    let serial = give(&mut f, item::GRENADE_HE);
    assert!(throw(&mut f, serial, 0), "begin");
    assert!(tr.take().is_empty(), "begin is silent");
    step(&mut f, 3.0);
    assert!(tr.take().is_empty(), "wind-up is silent");
    assert!(throw(&mut f, serial, 2), "full throw after wind-up");
    assert!(
        tr.take().is_empty(),
        "producer queues until the owner drain"
    );
    step(&mut f, 0.0);
    let rows = tr.take();
    assert_eq!(rows.len(), 1, "one ThrowableThrown in {rows:?}");
    let prefix = throw_row_prefix((net, pid, inc), serial, item::GRENADE_HE);
    let projectile = parse_full_throw(&rows[0], &prefix, "1", "0");
    tr.expect(&mut f, "actor-full-throw", &rows);
    tick_until_native(&mut f, &native);
    let rows = tr.take();
    assert_eq!(rows.len(), 1, "one GrenadeExploded in {rows:?}");
    let prefix = boom_row_prefix((net, pid, inc));
    assert!(rows[0].starts_with(&prefix), "{rows:?}");
    check_position_bits(&rows[0], &prefix);
    tr.expect(&mut f, "actor-full-explode", &rows);
    assert!(
        f.world.get(projectile).is_none(),
        "projectile left the world"
    );
    for _ in 0..6 {
        step(&mut f, 0.1);
    }
    assert!(
        tr.take().is_empty(),
        "no duplicate after projectile removal"
    );
    tr.expect(&mut f, "actor-after-explode", &[]);

    // 2. Weak throw has full=false on #49 but the same actor on #65.
    let serial = give(&mut f, item::GRENADE_HE);
    assert!(throw(&mut f, serial, 0));
    step(&mut f, 3.0);
    assert!(throw(&mut f, serial, 1), "weak throw");
    step(&mut f, 0.0);
    let rows = tr.take();
    assert_eq!(rows.len(), 1);
    let prefix = throw_row_prefix((net, pid, inc), serial, item::GRENADE_HE);
    parse_full_throw(&rows[0], &prefix, "0", "0");
    tr.expect(&mut f, "actor-weak-throw", &rows);
    tick_until_native(&mut f, &native);
    let rows = tr.take();
    assert_eq!(rows.len(), 1);
    let prefix = boom_row_prefix((net, pid, inc));
    assert!(rows[0].starts_with(&prefix), "{rows:?}");
    check_position_bits(&rows[0], &prefix);
    tr.expect(&mut f, "actor-weak-explode", &rows);

    // 3. Cooked snowball is #49 only: the flyby producer never raises #65.
    let serial = give(&mut f, item::SNOWBALL);
    assert!(throw(&mut f, serial, 0));
    step(&mut f, 4.6);
    assert!(throw(&mut f, serial, 2), "cooked full snowball throw");
    step(&mut f, 0.0);
    let rows = tr.take();
    assert_eq!(rows.len(), 1);
    let prefix = throw_row_prefix((net, pid, inc), serial, item::SNOWBALL);
    parse_full_throw(&rows[0], &prefix, "1", "1");
    tr.expect(&mut f, "actor-cooked-snowball-throw", &rows);
    assert!(
        f.session
            .teleport(PLAYER, [50.0, 1.0, 0.0], &mut f.server, f.now)
    );
    for _ in 0..80 {
        step(&mut f, 0.1);
    }
    assert!(
        tr.take().is_empty(),
        "no GrenadeExploded observed during the window (snowball completion not independently proven)"
    );
    tr.expect(&mut f, "actor-cooked-snowball-observed-quiet", &[]);
    assert!(
        f.session
            .teleport(PLAYER, [0.0, 1.0, 0.0], &mut f.server, f.now)
    );

    // A voluntary drop is ignored while the equipped throwable is locked.
    let serial = give(&mut f, item::GRENADE_HE);
    assert!(throw(&mut f, serial, 0), "prime the newly equipped HE");
    step(&mut f, 3.0);
    let dropped = drop_request(serial);
    assert!(f.session.on_drop(
        PLAYER,
        &dropped,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now
    ));
    assert_eq!(
        f.session.inventories().unwrap().current(PLAYER),
        Some((serial, item::GRENADE_HE)),
        "voluntary drop must leave the primed item equipped"
    );
    step(&mut f, 0.0);
    assert!(
        tr.take().is_empty(),
        "voluntary drop emits no throwable callback"
    );
    tr.expect(&mut f, "actor-primed-voluntary-drop-rejected", &[]);

    // Forced disarm releases the primed projectile without replacing its actor.
    assert!(
        f.session
            .admin_disarm(PLAYER, &f.players, &mut f.world, &mut f.server, f.now)
    );
    assert!(
        f.session
            .inventories()
            .unwrap()
            .items(PLAYER)
            .into_iter()
            .all(|(held_serial, _)| held_serial != serial),
        "forced release consumed the primed inventory serial"
    );
    step(&mut f, 0.0);
    let rows = tr.take();
    assert_eq!(rows.len(), 1, "primed drop is one ThrowableThrown");
    let prefix = throw_row_prefix((net, pid, inc), serial, item::GRENADE_HE);
    parse_full_throw(&rows[0], &prefix, "0", "0");
    tr.expect(&mut f, "actor-primed-drop", &rows);
    tick_until_native(&mut f, &native);
    let rows = tr.take();
    assert_eq!(rows.len(), 1);
    let prefix = boom_row_prefix((net, pid, inc));
    assert!(rows[0].starts_with(&prefix), "{rows:?}");
    check_position_bits(&rows[0], &prefix);
    tr.expect(&mut f, "actor-primed-drop-explode", &rows);
    f.session
        .admin_release(PLAYER, &f.players, &mut f.server, f.now);
    assert!(!f.session.is_disarmed(PLAYER));
    step(&mut f, 0.0);
    assert!(
        tr.take().is_empty(),
        "releasing handcuffs emits neither tested event"
    );
    tr.expect(&mut f, "actor-primed-disarm-cleanup", &[]);

    // 5. Stale queued #49 is dropped on disconnect before drain. This proves
    // disconnect-before-drain removal only; it does not claim current-occupant
    // separation for a reused connection. The later #65 explosion keeps the exact
    // absent sentinel.
    let serial = give(&mut f, item::GRENADE_HE);
    assert!(throw(&mut f, serial, 0));
    step(&mut f, 3.0);
    assert!(throw(&mut f, serial, 2));
    disconnect(&mut f);
    step(&mut f, 0.0);
    assert!(
        tr.take().is_empty(),
        "disconnect before drain dropped pending #49 (no current-occupant separation claimed)"
    );
    tr.expect(&mut f, "stale-queued-throw-dropped", &[]);
    tick_until_native(&mut f, &native);
    let rows = tr.take();
    assert_eq!(rows.len(), 1, "absent-actor explosion in {rows:?}");
    assert!(rows[0].starts_with(absent_boom_prefix()), "{rows:?}");
    check_position_bits(&rows[0], absent_boom_prefix());
    tr.expect(&mut f, "stale-absent-explode", &rows);

    // 6. Reuse an occupied connection before the first drain of a real old throw.
    // This is a separate control from the absent-actor interval above.
    let first = reconnect(&mut f, [0.0, 1.0, 0.0]);
    assert_ne!(first.0, net);
    assert_ne!(first.2, inc);
    let stale = give(&mut f, item::GRENADE_HE);
    assert!(throw(&mut f, stale, 0));
    step(&mut f, 3.0);
    assert!(throw(&mut f, stale, 2));
    assert!(tr.take().is_empty(), "the old throw is still pending");
    disconnect(&mut f);
    let (net, pid, inc) = reconnect(&mut f, [200.0, 1.0, 0.0]);
    assert_ne!(net, first.0);
    assert_ne!(inc, first.2);
    assert_eq!(f.world.player(PLAYER), Some(net));
    assert!(f.server.is_ready(PLAYER));
    step(&mut f, 0.0);
    assert!(
        tr.take().is_empty(),
        "first drain must not attribute queued #49 to the replacement",
    );
    tr.expect(&mut f, "stale-queued-throw-after-reuse", &[]);
    tick_until_native(&mut f, &native);
    let rows = tr.take();
    assert_eq!(rows.len(), 1, "old projectile still detonates once");
    check_position_bits(&rows[0], absent_boom_prefix());
    tr.expect(&mut f, "stale-queued-throw-explode-after-reuse", &rows);
    assert!(
        f.session
            .teleport(PLAYER, [0.0, 1.0, 0.0], &mut f.server, f.now)
    );

    // A genuine new throw must see the replacement. Then disconnect after the
    // throw already drained, but before its fuse, as the independent #65 check.
    let serial = give(&mut f, item::GRENADE_HE);
    assert!(throw(&mut f, serial, 0));
    step(&mut f, 3.0);
    assert!(throw(&mut f, serial, 2));
    step(&mut f, 0.0);
    let rows = tr.take();
    assert_eq!(rows.len(), 1);
    let prefix = throw_row_prefix((net, pid, inc), serial, item::GRENADE_HE);
    parse_full_throw(&rows[0], &prefix, "1", "0");
    tr.expect(&mut f, "fresh-actor-throw", &rows);
    disconnect(&mut f);
    let (net2, pid2, inc2) = reconnect(&mut f, [200.0, 1.0, 0.0]);
    assert_ne!(net2, net);
    assert_ne!(inc2, inc);
    assert!(
        f.players.get(PLAYER).is_some(),
        "same connection is reused by a new actor"
    );
    tick_until_native(&mut f, &native);
    let rows = tr.take();
    assert_eq!(rows.len(), 1);
    assert!(
        rows[0].starts_with(absent_boom_prefix()),
        "old projectile owner net id must not match replacement: {rows:?}"
    );
    check_position_bits(&rows[0], absent_boom_prefix());
    tr.expect(&mut f, "stale-replaced-actor-explode", &rows);
    assert!(
        f.session
            .teleport(PLAYER, [0.0, 1.0, 0.0], &mut f.server, f.now)
    );
    let serial = give(&mut f, item::GRENADE_HE);
    assert!(throw(&mut f, serial, 0));
    step(&mut f, 3.0);
    assert!(throw(&mut f, serial, 2));
    step(&mut f, 0.0);
    let rows = tr.take();
    assert_eq!(rows.len(), 1);
    let prefix = throw_row_prefix((net2, pid2, inc2), serial, item::GRENADE_HE);
    parse_full_throw(&rows[0], &prefix, "1", "0");
    tr.expect(&mut f, "reconnected-actor-throw", &rows);
    tick_until_native(&mut f, &native);
    let rows = tr.take();
    assert_eq!(rows.len(), 1);
    let prefix = boom_row_prefix((net2, pid2, inc2));
    assert!(rows[0].starts_with(&prefix), "{rows:?}");
    check_position_bits(&rows[0], &prefix);
    tr.expect(&mut f, "reconnected-actor-explode", &rows);

    // 7. Post-stop native facts remain visible to the bus, with no managed rows or charges.
    f.runtime.shutdown_with_bus(f.server.plugin_events());
    assert!(f.runtime.shutdown && f.runtime.greenfield.is_none());
    if case != "off" {
        tr.rows.push("disable".into());
        check_log(&tr.log, &tr.rows);
    }
    tr.delivers = false;
    let serial = give(&mut f, item::GRENADE_HE);
    assert!(throw(&mut f, serial, 0));
    step(&mut f, 3.0);
    assert!(throw(&mut f, serial, 2));
    step(&mut f, 0.0);
    let rows = tr.take();
    assert_eq!(rows.len(), 1);
    let prefix = throw_row_prefix((net2, pid2, inc2), serial, item::GRENADE_HE);
    parse_full_throw(&rows[0], &prefix, "1", "0");
    tr.expect(&mut f, "post-stop-throw-native-only", &rows);
    tick_until_native(&mut f, &native);
    let rows = tr.take();
    assert_eq!(rows.len(), 1);
    let prefix = boom_row_prefix((net2, pid2, inc2));
    assert!(rows[0].starts_with(&prefix), "{rows:?}");
    check_position_bits(&rows[0], &prefix);
    tr.expect(&mut f, "post-stop-explode-native-only", &rows);

    assert!(f.server.plugin_events().unsubscribe(throw_sub));
    assert!(f.server.plugin_events().unsubscribe(boom_sub));
    println!(
        "THROW_GRENADE_PASS case={case} costs={}",
        serde_json::json!(tr.costs)
    );
}

#[test]
#[ignore = "requires exact earlier full-544 Greenfield closure and SDK2 throw/grenade witness"]
fn installed_previous_544_thrown_grenade_request_is_attributable() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let case = std::env::var("SLFORGE_THROW_GRENADE_CASE").expect("old provider case");
    assert!(matches!(case.as_str(), "old-on" | "old-off"));
    let requested = case == "old-on";
    assert_eq!(
        std::env::var("SLFORGE_PRIVATE_THROWN_GRENADE_POST")
            .ok()
            .as_deref(),
        requested.then_some("1"),
    );
    for prior_gate in [
        "SLFORGE_PRIVATE_FIREARM_FIRE_POST",
        "SLFORGE_PRIVATE_VOICE_OBSERVATIONS",
        "SLFORGE_PRIVATE_ROUND_OBSERVATIONS",
    ] {
        assert_eq!(
            std::env::var(prior_gate).as_deref(),
            Ok("1"),
            "{prior_gate}"
        );
    }
    let log = path("SLFORGE_THROW_GRENADE_NAMED_LOG");
    assert!(log.is_absolute() && log.parent().unwrap().is_dir() && !log.exists());
    let root = path("SLFORGE_PUBLIC_API_FIXTURE").canonicalize().unwrap();
    require_witness_entry(&root, "ThrowGrenadeNamedWitness");
    let scope = ManagedScope {
        plugins: root.join("plugins"),
        dependencies: vec![],
        configs: root.join("configs"),
        data: root.join("data"),
        embedded_root: None,
    };
    let settings = SlForgeSettings {
        dotnet_root: None,
        enabled: true,
        mode: Default::default(),
        plugins: scope.plugins.clone(),

        host: path("SLFORGE_GAMEPLAY_HOST").canonicalize().unwrap(),
        nethost: path("SLFORGE_NETHOST").canonicalize().unwrap(),
    };
    let mut server = MirrorServer::new(Default::default());
    println!("THROW_GRENADE_OLD_ATTEMPT case={case}");
    let runtime = Runtime::start(&settings, vec![scope], &mut server);
    if requested {
        assert!(
            runtime.is_none(),
            "old Host must refuse specifically the 560 request"
        );
    } else {
        let mut runtime = runtime.expect("old Host must start with the new route flag absent");
        assert!(runtime.greenfield.is_some());
        runtime.shutdown_with_bus(server.plugin_events());
        assert!(runtime.shutdown && runtime.greenfield.is_none());
    }
    check_log(&log, &["enable".into(), "disable".into()]);
    println!("THROW_GRENADE_OLD_PASS case={case}");
}
