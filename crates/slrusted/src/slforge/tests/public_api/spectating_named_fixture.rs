//! Named/Greenfield #54 post-commit witnesses; actual offline Session transitions.
use super::*;
use sl_config::slforge::ManagedBackend;
use sl_plugin_api::SpectatingTargetChanged;
use std::sync::Mutex;

const SECOND: ConnectionId = 2;

struct Trace {
    case: &'static str,
    backend: ManagedBackend,
    active: bool,
    native_total: u64,
    typed_cost: u64,
    log: PathBuf,
    native: Arc<Mutex<Vec<String>>>,
    expected: Vec<String>,
    id: &'static str,
    operation: &'static str,
}

impl Trace {
    fn new(id: &'static str, operation: &'static str) -> Self {
        let (case, backend, active, installs_active, flag) =
            match std::env::var("SLFORGE_LOCAL_OBSERVATIONS_CASE").as_deref() {
                Ok("active") => ("active", ManagedBackend::Named, true, true, None),
                Ok("idle") => ("idle", ManagedBackend::Named, false, false, None),
                Ok("green") => ("green", ManagedBackend::Greenfield, true, true, Some("1")),
                Ok("green-idle") => (
                    "green-idle",
                    ManagedBackend::Greenfield,
                    false,
                    false,
                    Some("1"),
                ),
                Ok("green-off") => ("green-off", ManagedBackend::Greenfield, false, true, None),
                _ => panic!("explicit local observations case required"),
            };
        let requested = std::env::var_os("SLFORGE_PRIVATE_LOCAL_OBSERVATIONS_POST");
        assert_eq!(requested.as_deref(), flag.map(std::ffi::OsStr::new));
        let root = PathBuf::from(std::env::var_os("SLFORGE_PUBLIC_API_FIXTURE").unwrap());
        let manifest = root.join("plugins").join(id).join("plugin.json");
        let manifest: serde_json::Value =
            serde_json::from_slice(&std::fs::read(manifest).unwrap()).unwrap();
        assert_eq!(manifest["id"].as_str(), Some(id));
        assert_eq!(manifest["apiVersion"].as_u64(), Some(2));
        assert_eq!(
            manifest["entryAssembly"].as_str(),
            Some("LocalObservationNamedWitness.dll")
        );
        assert_eq!(
            manifest["entryType"].as_str(),
            Some(if installs_active {
                "SpectatingObservationProbe"
            } else {
                "IdleObservationProbe"
            })
        );
        let log = PathBuf::from(
            std::env::var_os("SLFORGE_LOCAL_OBSERVATIONS_LOG").expect("absolute witness log"),
        );
        assert!(log.is_absolute() && log.parent().unwrap().is_dir() && !log.exists());
        Self {
            case,
            backend,
            active,
            native_total: 0,
            typed_cost: 0,
            log,
            native: Default::default(),
            expected: vec!["enable".into()],
            id,
            operation,
        }
    }

    fn start(&self) -> (Harness, u32) {
        #[cfg(not(all(
            feature = "greenfield-game-interop",
            target_arch = "x86_64",
            target_endian = "little"
        )))]
        assert_eq!(
            self.backend,
            ManagedBackend::Named,
            "Greenfield is not built on this platform"
        );
        let (fixture, pickup) = Harness::with_managed_backend(false, self.backend);
        assert_eq!(
            fixture.runtime.host.is_some(),
            self.backend == ManagedBackend::Named
        );
        #[cfg(all(
            feature = "greenfield-game-interop",
            target_arch = "x86_64",
            target_endian = "little"
        ))]
        assert_eq!(
            fixture.runtime.greenfield.is_some(),
            self.backend == ManagedBackend::Greenfield
        );
        self.assert_managed();
        (fixture, pickup)
    }

    fn assert_managed(&self) {
        let actual = std::fs::read_to_string(&self.log).unwrap();
        assert_eq!(actual, format!("{}\n", self.expected.join("\n")));
    }

    fn assert_pending(&self) {
        assert!(
            self.native.lock().unwrap().is_empty(),
            "post fact crossed before drain"
        );
        self.assert_managed();
    }

    fn stage(&mut self, f: &mut Harness, facts: &[String], retired: bool) {
        f.session.drain_pending_events(&mut f.server, &f.players);
        let actual = std::mem::take(&mut *self.native.lock().unwrap());
        assert_eq!(actual.as_slice(), facts);
        self.native_total += actual.len() as u64;
        println!(
            "LOCAL_OBSERVATION_STAGE route={} native={} retired={retired}",
            self.operation,
            actual.len()
        );
        for row in &actual {
            println!("LOCAL_OBSERVATION_NATIVE {row}");
        }
        if self.active && !retired {
            self.expected
                .extend(facts.iter().map(|row| format!("typed;{row}")));
        }
        self.assert_managed();
        let costs = f.runtime.take_cost_snapshot();
        let route = costs
            .iter()
            .filter(|row| row.operation == self.operation)
            .collect::<Vec<_>>();
        if self.active && !retired && !facts.is_empty() {
            assert_eq!(route.len(), 1);
            let row = route[0];
            assert_eq!(row.plugin_id, self.id);
            assert_eq!(
                (row.calls, row.rejections, row.dropped_records),
                (actual.len() as u64, 0, 0)
            );
            self.typed_cost += row.calls;
        } else {
            assert!(route.is_empty(), "inactive or retired route charged");
        }
    }

    fn retire(&mut self, f: &mut Harness) {
        f.runtime.shutdown_with_bus(f.server.plugin_events());
        assert!(f.runtime.shutdown && f.runtime.host.is_none());
        #[cfg(all(
            feature = "greenfield-game-interop",
            target_arch = "x86_64",
            target_endian = "little"
        ))]
        assert!(f.runtime.greenfield.is_none());
        self.expected.push("disable".into());
        self.assert_managed();
    }

    fn report(&self, arm: &str, native: u64, active_typed: u64) {
        assert_eq!(self.native_total, native);
        assert_eq!(self.typed_cost, if self.active { active_typed } else { 0 });
        println!(
            "LOCAL_{arm}_PASS case={} native={} managed={}",
            self.case, self.native_total, self.typed_cost
        );
    }
}

fn identity(conn: i32, net: u32, player: i32, incarnation: u64) -> String {
    format!("{conn};{net};{player};{incarnation}")
}

fn live_identity(f: &Harness, conn: ConnectionId) -> String {
    let actor = f.players.get(conn).expect("live in-memory actor");
    let incarnation = f.session.plugin_player_incarnation(conn);
    assert!(actor.net_id != 0 && incarnation != 0);
    identity(conn, actor.net_id, actor.player_id, incarnation)
}

fn optional_identity(conn: i32, net: u32, player: i32, incarnation: u64) -> String {
    if conn == -1 {
        assert_eq!((player, incarnation), (0, 0));
        "-".into()
    } else {
        assert!(conn >= 0);
        identity(conn, net, player, incarnation)
    }
}

fn assign_role(f: &mut Harness, conn: ConnectionId, id: i8) {
    assert!(f.session.set_role_with_flags(
        conn,
        id,
        0,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
        &mut rand::thread_rng(),
    ));
}

fn place(f: &mut Harness, conn: ConnectionId, location: [f32; 3]) {
    assert!(f.session.teleport(conn, location, &mut f.server, f.now));
    assert_eq!(f.session.role(conn).unwrap().position, location);
}

fn select_target(f: &mut Harness, target: u32) {
    assert!(f.session.on_spectated_net_id(
        SECOND,
        &target.to_le_bytes(),
        &f.players,
        &mut f.server,
        f.now,
    ));
}

fn view(f: &Harness) -> Option<[f32; 3]> {
    f.session
        .ready_effective_player_view_position(SECOND, &f.players, &f.world, &f.server)
}

fn watch_spectating(f: &mut Harness, trace: &Trace) -> sl_plugin_api::SubscriptionId {
    let native = trace.native.clone();
    f.server
        .plugin_events()
        .subscribe::<SpectatingTargetChanged>(move |v| {
            let actor = identity(v.connection_id, v.net_id, v.player_id, v.player_incarnation);
            let old = optional_identity(
                v.previous_target_connection_id,
                v.previous_target_net_id,
                v.previous_target_player_id,
                v.previous_target_incarnation,
            );
            let new = optional_identity(
                v.new_target_connection_id,
                v.new_target_net_id,
                v.new_target_player_id,
                v.new_target_incarnation,
            );
            native.lock().unwrap().push(format!(
                "54;{actor};{};{};{old};{new}",
                v.previous_target_net_id, v.new_target_net_id
            ));
        })
        .unwrap()
}

#[test]
#[ignore = "requires pinned local PB1 and exact Named/Greenfield SDK2 spectating witness"]
fn installed_named_spectating_delivers_accepted_selection_after_view_commit() {
    const TARGET: [f32; 3] = [3.0, 4.0, 5.0];
    const MOVED: [f32; 3] = [8.0, 9.0, 10.0];
    const OWN: [f32; 3] = [23.0, 24.0, 25.0];
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let mut trace = Trace::new(
        "witness.local.spectating-named",
        "spectating_target_changed",
    );
    let (mut f, pickup) = trace.start();
    let target = f.connect();
    f.connect_at(SECOND);
    assign_role(&mut f, PLAYER, role::CLASS_D);
    assign_role(&mut f, SECOND, role::CLASS_D);
    place(&mut f, PLAYER, TARGET);
    place(&mut f, SECOND, OWN);
    assert!(f.world.get(pickup).is_some());
    let target_id = target.net_id;
    assert_ne!(pickup, target_id);
    let watch = watch_spectating(&mut f, &trace);

    assert_eq!(view(&f), Some(OWN));
    select_target(&mut f, target_id); // Alive observer cannot select.
    assert_eq!(view(&f), Some(OWN));
    trace.stage(&mut f, &[], false);

    assign_role(&mut f, SECOND, role::SPECTATOR);
    let viewer = live_identity(&f, SECOND);
    let known = live_identity(&f, PLAYER);
    f.server.set_not_ready(SECOND, f.now);
    select_target(&mut f, target_id);
    assert_eq!(view(&f), None);
    trace.stage(&mut f, &[], false);
    f.server.set_ready(SECOND);
    assert_eq!(view(&f), Some(OWN));

    select_target(&mut f, target_id);
    assert_eq!(view(&f), Some(TARGET));
    trace.assert_pending();
    trace.stage(
        &mut f,
        &[format!("54;{viewer};0;{target_id};-;{known}")],
        false,
    );

    select_target(&mut f, target_id);
    assert_eq!(view(&f), Some(TARGET));
    trace.stage(&mut f, &[], false);

    place(&mut f, PLAYER, MOVED);
    assert_eq!(view(&f), Some(MOVED));
    trace.stage(&mut f, &[], false);

    select_target(&mut f, pickup);
    assert_eq!(view(&f), Some(OWN));
    trace.assert_pending();
    trace.stage(
        &mut f,
        &[format!("54;{viewer};{target_id};{pickup};{known};-")],
        false,
    );

    select_target(&mut f, 0);
    assert_eq!(view(&f), Some(OWN));
    trace.assert_pending();
    trace.stage(&mut f, &[format!("54;{viewer};{pickup};0;-;-")], false);
    trace.stage(&mut f, &[], false);

    trace.retire(&mut f);
    select_target(&mut f, target_id);
    assert_eq!(view(&f), Some(MOVED));
    trace.assert_pending();
    trace.stage(
        &mut f,
        &[format!("54;{viewer};0;{target_id};-;{known}")],
        true,
    );
    trace.stage(&mut f, &[], true);
    assert!(f.server.plugin_events().unsubscribe(watch));
    trace.report("SPECTATING_POST", 4, 3);
}

#[test]
#[ignore = "requires pinned local PB1 and exact Named/Greenfield SDK2 spectating witness"]
fn installed_named_spectating_detaches_reconnected_target_before_drain() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let mut trace = Trace::new(
        "witness.local.spectating-named",
        "spectating_target_changed",
    );
    let (mut f, pickup) = trace.start();
    let original = f.connect_at(PLAYER);
    f.connect_at(SECOND);
    assign_role(&mut f, PLAYER, role::CLASS_D);
    assign_role(&mut f, SECOND, role::SPECTATOR);
    let viewer = live_identity(&f, SECOND);
    let old = original.net_id;
    assert_ne!(old, pickup);
    let watch = watch_spectating(&mut f, &trace);

    select_target(&mut f, old);
    select_target(&mut f, pickup);
    trace.assert_pending();

    // Two accepted selections still await the owner drain. Removing the
    // target must detach both optional identity fields, not erase raw IDs.
    f.runtime.note_player_removed(PLAYER);
    f.session
        .on_disconnect_kill(PLAYER, &f.players, &mut f.world, &mut f.server, f.now);
    f.session.on_disconnected(PLAYER, Some(old));
    f.players
        .on_disconnected(&mut f.world, &mut f.server, PLAYER, f.now);
    f.server.on_disconnected(PLAYER);
    let replacement = f.connect_at(PLAYER);
    assign_role(&mut f, PLAYER, role::CLASS_D);
    let fresh = replacement.net_id;
    assert_ne!(fresh, old);
    assert_eq!(replacement.connection_id, original.connection_id);
    assert_ne!(replacement.player_incarnation, original.player_incarnation);
    assert!(f.server.is_ready(PLAYER));
    assert_eq!(f.world.player(PLAYER), Some(fresh));
    let fresh_identity = live_identity(&f, PLAYER);

    trace.assert_pending();
    trace.stage(
        &mut f,
        &[
            format!("54;{viewer};0;{old};-;-"),
            format!("54;{viewer};{old};{pickup};-;-"),
        ],
        false,
    );
    select_target(&mut f, fresh);
    trace.assert_pending();
    trace.stage(
        &mut f,
        &[format!("54;{viewer};{pickup};{fresh};-;{fresh_identity}")],
        false,
    );
    trace.stage(&mut f, &[], false);
    trace.retire(&mut f);
    assert!(f.server.plugin_events().unsubscribe(watch));
    trace.report("SPECTATING_RECONNECT", 3, 3);
}
