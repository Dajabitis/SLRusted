//! AudioLog playback witness over the real stock producer on both hosts and the SDK2 typed event.
//! No production source changes; no sockets and no event injection.
use super::*;
use super::facility_prop_installed_case::{self, FacilityPropCase};
use sl_config::slforge::ManagedBackend;
use sl_game::geometry::{add, rotate};
use sl_game::objects::instantiate;
use sl_plugin_api::AudioLogPlaybackStarted;
use std::sync::Mutex;

const WITNESS: &str = "witness.local.audio-log-named";
const ASSEMBLY: &str = "AudioLogNamedWitness.dll";
const ACTIVE: &str = "AudioLogNamedWitness";
const CASE: &str = "SLFORGE_AUDIO_LOG_NAMED_CASE";
const LOG: &str = "SLFORGE_AUDIO_LOG_NAMED_LOG";
const SECOND: ConnectionId = 2;
const THIRD: ConnectionId = 3;
const AUDIO_LOG_SCRIPT: &str = "MapGeneration.Spawnables.AudioLog";
const PLAY_AUDIO_LOG: &str =
    "System.Void MapGeneration.Spawnables.AudioLog::RpcPlayLog(System.Single)";
const AUDIO_LOG_COOLDOWN: f64 = 3.0;
// Stock PB1 Audio Log prefab used by the existing outcome fixture; values are read from data.
const PB1_AUDIO_LOG_ASSET: u32 = 3_172_166_739;

struct StockLog {
    template: sl_proto::ObjectTemplate,
    component: u8,
    collider: u8,
    absent_collider: u8,
    skip: f32,
    duration: f32,
    position: [f32; 3],
    rotation: [f32; 4],
    reach: [f32; 3],
}

fn stock_log(f: &Harness) -> StockLog {
    let data = PathBuf::from(std::env::var_os("SLRUSTED_TEST_DATA").expect("pinned PB1 fixtures"));
    assert!(data.is_absolute() && data.is_dir());
    let templates = sl_proto::Templates::load(&f.schema, &data.join("world/identities.json"))
        .expect("pinned PB1 identities");
    let template = templates
        .prefabs
        .get(&PB1_AUDIO_LOG_ASSET)
        .expect("PB1 stock AudioLog prefab")
        .clone();
    assert!(!template.server_only);
    let component = template
        .behaviours
        .iter()
        .position(|b| {
            b.script == AUDIO_LOG_SCRIPT && b.enabled && b.path == template.object
        })
        .expect("stock enabled AudioLog behaviour on the root object");
    let behaviour = &template.behaviours[component];
    let skip = behaviour
        .settings
        .get("_clipSkipSeconds")
        .and_then(|v| v.as_f64())
        .expect("PB1 AudioLog _clipSkipSeconds; regenerate identities with clip timing") as f32;
    let audio_duration = behaviour
        .settings
        .get("_audioDuration")
        .and_then(|v| v.as_f64())
        .expect("PB1 AudioLog _audioDuration; regenerate identities with clip timing") as f32;
    let duration = audio_duration - skip;
    assert!(skip.is_finite() && skip >= 0.0);
    assert!(duration.is_finite() && duration > 0.0);
    let collider = template
        .colliders
        .iter()
        .find(|c| {
            c.target
                .as_ref()
                .is_some_and(|t| t.script == AUDIO_LOG_SCRIPT && t.object == template.object)
        })
        .expect("stock AudioLog collider");
    let absent_collider = (0..=u8::MAX)
        .find(|id| template.colliders.iter().all(|c| c.collider_id != *id))
        .expect("known absent AudioLog collider id");
    let position = [8.0, 0.0, 8.0];
    let rotation = [0.0, 0.0, 0.0, 1.0];
    let reach = add(position, rotate(rotation, collider.point));
    assert!(reach.iter().all(|v| v.is_finite()));
    StockLog {
        template: template.clone(),
        component: u8::try_from(component).expect("AudioLog component index fits u8"),
        collider: collider.collider_id,
        absent_collider,
        skip,
        duration,
        position,
        rotation,
        reach,
    }
}

fn register_log(f: &mut Harness, stock: &StockLog, now: f64) -> u32 {
    // instantiate leaves dynamic-prefab transforms at defaults. Spawn the same
    // transform that the facility will register, so reach is not a test artifact.
    let mut object = instantiate(&stock.template);
    object.position = stock.position;
    object.rotation = stock.rotation;
    let id = f.world.spawn(&mut f.server, object, None, now);
    assert_ne!(id, 0, "AudioLogPlaybackStarted requires a nonzero net id");
    f.session.register_facility_object(
        id,
        &stock.template,
        stock.position,
        stock.rotation,
        None,
        &mut f.world,
    );
    assert!(
        f.session.audio_log_handles(id),
        "stock timing/collider must register"
    );
    let actual = f.world.get(id).expect("spawned AudioLog");
    assert_eq!((actual.position, actual.rotation), (stock.position, stock.rotation));
    id
}

/// Mirrors the ordinary AddPlayer order: hub registration, AudioLog join sync, then Ready.
fn add_hub(f: &mut Harness, conn: ConnectionId, now: f64) {
    f.now = now;
    f.server.on_connected(conn, now);
    let handle = f
        .players
        .on_add_player(&mut f.world, &mut f.server, conn, now)
        .unwrap()
        .expect("new player");
    assert!(handle.net_id > 0);
    f.session.on_player_added(conn);
    f.session
        .sync_audio_logs_on_player_added(&f.world, &mut f.server, now);
    f.runtime.note_player_added(conn);
    let _ = f
        .session
        .on_ready_client(conn, &f.players, &mut f.world, &mut f.server, now);
}

fn assign_role(f: &mut Harness, conn: ConnectionId, role_id: i8, now: f64) {
    f.now = now;
    f.session.set_role(
        conn,
        role_id,
        &f.players,
        &mut f.world,
        &mut f.server,
        now,
        &mut rand::thread_rng(),
    );
    let state = f.session.role(conn).expect("role state");
    assert_eq!(state.role, role_id);
    assert!(state.is_alive());
}

fn place(f: &mut Harness, conn: ConnectionId, at: [f32; 3], now: f64) {
    f.now = now;
    assert!(f.session.teleport(conn, at, &mut f.server, now));
    assert_eq!(f.session.role(conn).unwrap().position, at);
}

fn interact(f: &mut Harness, conn: ConnectionId, id: u32, collider: u8, now: f64) {
    f.now = now;
    f.session.interact_audio_log(
        conn,
        id,
        collider,
        &f.players,
        &mut f.world,
        &mut f.server,
        now,
    );
}

#[derive(Debug, PartialEq)]
enum Delivery {
    Spawn,
    Play(f32),
}

fn drain_logs(
    server: &mut MirrorServer,
    ids: &[u32],
    component: u8,
    now: f64,
) -> Vec<(u32, ConnectionId, Delivery)> {
    server.flush(now);
    let mut deliveries = Vec::new();
    let hash = function_hash(PLAY_AUDIO_LOG);
    while let Some(tx) = server.poll_transmit() {
        for packet in unbatch(&tx.data).unwrap().1 {
            match Message::decode(packet).unwrap() {
                Some(Message::Spawn(spawn)) if ids.contains(&spawn.net_id) => {
                    deliveries.push((spawn.net_id, tx.conn, Delivery::Spawn));
                }
                Some(Message::Rpc(call)) if ids.contains(&call.net_id) => {
                    assert_eq!(call.function_hash, hash);
                    assert_eq!(call.component_index, component);
                    assert_eq!(tx.channel, sl_net::server::RELIABLE);
                    let value = f32::from_le_bytes(call.payload.as_slice().try_into().unwrap());
                    deliveries.push((call.net_id, tx.conn, Delivery::Play(value)));
                }
                _ => {}
            }
        }
    }
    // Stable sort preserves spawn-before-RPC order on each connection. Callers track every
    // relevant id (including stale ones) so an erroneous old-id RPC cannot be filtered away.
    deliveries.sort_by_key(|(id, conn, _)| (*id, *conn));
    deliveries
}

struct Trace {
    backend: ManagedBackend,
    active: bool,
    native_count: usize,
    log: PathBuf,
    native: Arc<Mutex<Vec<String>>>,
    expected: Vec<String>,
    deliveries: u64,
}

impl Trace {
    fn new(case: &FacilityPropCase) -> Self {
        let log = PathBuf::from(
            std::env::var_os(LOG).expect("absolute witness log"),
        );
        assert!(log.is_absolute() && log.parent().unwrap().is_dir() && !log.exists());
        let mut expected = vec!["enable".to_owned()];
        if case.name == "off" {
            expected.push("disposed".to_owned());
        }
        Self {
            backend: case.backend,
            active: case.deliver,
            native_count: 0,
            log,
            native: Default::default(),
            expected,
            deliveries: 0,
        }
    }

    fn assert_managed(&self, label: &str) {
        let text = std::fs::read_to_string(&self.log)
            .unwrap_or_else(|e| panic!("{label}: missing managed witness log: {e}"));
        assert_eq!(
            text,
            format!("{}\n", self.expected.join("\n")),
            "{label}: managed rows"
        );
    }

    fn stage(&mut self, f: &mut Harness, facts: &[String], label: &str, live: bool) {
        let native = std::mem::take(&mut *self.native.lock().unwrap());
        assert_eq!(native.as_slice(), facts, "{label}: native facts");
        self.native_count += native.len();
        if self.active && live && !facts.is_empty() {
            for fact in facts {
                self.expected.push(format!("typed;{fact}"));
            }
        }
        self.assert_managed(label);
        let costs: Vec<_> = f
            .runtime
            .take_cost_snapshot()
            .into_iter()
            .filter(|row| row.operation == "audio_log_playback_started")
            .collect();
        if self.active && live && !facts.is_empty() {
            assert_eq!(costs.len(), 1, "{label}: exactly one managed cost row");
            let row = &costs[0];
            // CostSnapshot has no generation tag: plugin_id only attributes the witness plugin.
            // Generation evidence is the complete ordered managed witness log (old `disable`,
            // fresh `enable`, then one fresh `typed` row), asserted above and in the phase flow.
            assert_eq!(
                row.plugin_id, WITNESS,
                "{label}: witness plugin id (not a generation identifier)"
            );
            assert_eq!(
                (row.calls, row.rejections, row.dropped_records),
                (facts.len() as u64, 0, 0),
                "{label}: exact callback count"
            );
            self.deliveries += row.calls;
        } else {
            assert!(
                costs.is_empty(),
                "{label}: unexpected audio log playback cost"
            );
        }
        let mode = if self.backend == ManagedBackend::Named { "NAMED" } else { "GREENFIELD" };
        println!("AUDIO_LOG_{mode}_PHASE {label}");
        for fact in facts {
            println!("AUDIO_LOG_{mode}_NATIVE {fact}");
        }
    }
}

#[test]
#[ignore = "requires pinned PB1 AudioLog data and exact SDK2 witness"]
fn installed_audio_log_playback_delivers_only_new_stock_playbacks() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let case = FacilityPropCase::read(CASE, WITNESS, ASSEMBLY, ACTIVE,
        "AudioLogNamedIdleWitness", Some("AudioLogNamedOffWitness"));
    let mut trace = Trace::new(&case);
    let (mut f, _) = Harness::with_managed_backend(false, case.backend);
    assert_eq!(f.runtime.host.as_ref().is_some_and(|host| host.is_active()),
        case.backend == ManagedBackend::Named);
    assert_eq!(f.runtime.greenfield.is_some(), case.backend == ManagedBackend::Greenfield);
    trace.assert_managed("startup");
    let stock = stock_log(&f);
    let id = register_log(&mut f, &stock, 0.0);
    let native = trace.native.clone();
    let watch = f
        .server
        .plugin_events()
        .subscribe::<AudioLogPlaybackStarted>(move |value| {
            native.lock().unwrap().push(value.audio_log_net_id.to_string());
        })
        .unwrap();

    add_hub(&mut f, PLAYER, 0.0);
    assign_role(&mut f, PLAYER, role::CLASS_D, 0.0);
    let actor = f.players.get(PLAYER).expect("live in-memory player");
    assert!(actor.net_id > 0 && f.session.plugin_player_incarnation(PLAYER) > 0);
    place(&mut f, PLAYER, stock.reach, 0.0);
    assert_eq!(
        drain_logs(&mut f.server, &[id], stock.component, 0.0),
        vec![(id, PLAYER, Delivery::Spawn)]
    );
    trace.assert_managed("spawn");

    // Initial stock quiet period: the interaction reaches the log but cannot start it.
    interact(&mut f, PLAYER, id, stock.collider, 2.9);
    assert!(drain_logs(&mut f.server, &[id], stock.component, 2.9).is_empty());
    trace.stage(&mut f, &[], "initial-cooldown", true);

    // The timer is already open for both negatives, so cooldown cannot mask a bad gate.
    let t0 = 3.0;
    place(&mut f, PLAYER, add(stock.reach, [100.0, 0.0, 0.0]), t0);
    interact(&mut f, PLAYER, id, stock.collider, t0);
    assert!(drain_logs(&mut f.server, &[id], stock.component, t0).is_empty());
    trace.stage(&mut f, &[], "outside-reach-open-cooldown", true);

    place(&mut f, PLAYER, stock.reach, t0);
    interact(&mut f, PLAYER, id, stock.absent_collider, t0);
    assert!(drain_logs(&mut f.server, &[id], stock.component, t0).is_empty());
    trace.stage(&mut f, &[], "wrong-collider-open-cooldown", true);

    // Genuine new playback at the very same initial cooldown boundary.
    interact(&mut f, PLAYER, id, stock.collider, t0);
    assert_eq!(
        drain_logs(&mut f.server, &[id], stock.component, t0),
        vec![(id, PLAYER, Delivery::Play(stock.skip))]
    );
    trace.stage(&mut f, &[id.to_string()], "stock-new-playback", true);
    let ends_at = t0 + f64::from(stock.duration);
    let started = ends_at - f64::from(stock.duration);
    let cooldown_end = ends_at + AUDIO_LOG_COOLDOWN;

    // A second press while the clip plays is refused and creates no duplicate fact.
    let during = t0 + f64::from(stock.duration) * 0.25;
    assert!(during < ends_at);
    interact(&mut f, PLAYER, id, stock.collider, during);
    assert!(drain_logs(&mut f.server, &[id], stock.component, during).is_empty());
    trace.stage(&mut f, &[], "during-playback-duplicate", true);

    // A real mid-clip hub join receives only the stock elapsed replay RPC,
    // never a new playback-started notification.
    let mid = t0 + f64::from(stock.duration) * 0.5;
    assert!(mid > during && mid < ends_at);
    add_hub(&mut f, SECOND, mid);
    let elapsed = (mid - started) as f32;
    assert_eq!(
        drain_logs(&mut f.server, &[id], stock.component, mid),
        vec![
            (id, PLAYER, Delivery::Play(elapsed)),
            (id, SECOND, Delivery::Spawn),
            (id, SECOND, Delivery::Play(elapsed)),
        ]
    );
    trace.stage(&mut f, &[], "join-replay-mid-clip", true);

    // The extra observer does not multiply the fact; a repeated press is still refused.
    let after_join = t0 + f64::from(stock.duration) * 0.75;
    assert!(after_join > mid && after_join < ends_at);
    interact(&mut f, PLAYER, id, stock.collider, after_join);
    assert!(drain_logs(&mut f.server, &[id], stock.component, after_join).is_empty());
    trace.stage(&mut f, &[], "post-join-duplicate", true);

    // A join after the clip ended but during cooldown tail gets spawn only:
    // no history replay RPC and no event.
    let ended_join = ends_at + 1.0;
    assert!(ended_join < cooldown_end);
    add_hub(&mut f, THIRD, ended_join);
    assert_eq!(
        drain_logs(&mut f.server, &[id], stock.component, ended_join),
        vec![(id, THIRD, Delivery::Spawn)]
    );
    trace.stage(&mut f, &[], "join-after-playback-no-history", true);

    // Cooldown tail: still not restartable.
    let tail = cooldown_end - 0.1;
    interact(&mut f, PLAYER, id, stock.collider, tail);
    assert!(drain_logs(&mut f.server, &[id], stock.component, tail).is_empty());
    trace.stage(&mut f, &[], "cooldown-tail-duplicate", true);

    // Exact cooldown end starts one new stock playback, delivered once for all observers.
    interact(&mut f, PLAYER, id, stock.collider, cooldown_end);
    assert_eq!(
        drain_logs(&mut f.server, &[id], stock.component, cooldown_end),
        vec![
            (id, PLAYER, Delivery::Play(stock.skip)),
            (id, SECOND, Delivery::Play(stock.skip)),
            (id, THIRD, Delivery::Play(stock.skip)),
        ]
    );
    trace.stage(&mut f, &[id.to_string()], "stock-second-playback", true);

    // An ordinary owner update does not synthesize or duplicate the fact.
    f.now = cooldown_end;
    f.tick(0.0);
    assert!(drain_logs(&mut f.server, &[id], stock.component, f.now).is_empty());
    trace.stage(&mut f, &[], "owner-update-not-duplicate", true);

    let rebuild = trace.active || case.backend == ManagedBackend::Greenfield;
    let (final_id, final_play_at) = if rebuild {
        if case.backend == ManagedBackend::Named {
            // Only Named exposes operator reload on this exact Runtime. Greenfield's
            // command can consume the string without reloading; skip it explicitly.
            f.host(&format!("slforge reload {WITNESS}"));
            trace.expected.push("disable".to_owned());
            trace.expected.push("enable".to_owned());
            trace.assert_managed("reload");
            trace.stage(&mut f, &[], "reload", true);
        }

        // Partial in-process World rebuild on the SAME Session (NOT a server restart).
        // The World identity of the old log is removed while the Session facility registry
        // is retained; a fresh stock log gets a new monotonic net id and reaches only the
        // fresh World identity, independently of any CLR reload.
        let reload_at = cooldown_end + 1.0;
        f.world.begin_scene_reload(&mut f.server, reload_at);
        f.world.clear_scene();
        let new_id = register_log(&mut f, &stock, reload_at);
        assert_ne!(new_id, id);
        assert!(f.session.audio_log_handles(new_id));
        assert!(
            f.session.audio_log_handles(id),
            "same Session retains the old facility registry entry"
        );
        assert!(f.world.get(new_id).is_some());
        assert!(f.world.get(id).is_none());
        f.server.finish_scene_reload(reload_at);
        f.world
            .add_player(
                &mut f.server,
                PLAYER,
                sl_net::world::NetObject::new(0, 100, vec![]),
                reload_at,
            )
            .unwrap();
        // Keep the living Session role/FPC; only the World hub and facility objects
        // were replaced by the partial rebuild.
        assert_eq!(f.session.role(PLAYER).unwrap().role, role::CLASS_D);
        assert!(f.session.role(PLAYER).unwrap().is_alive());
        f.session
            .sync_audio_logs_on_player_added(&f.world, &mut f.server, reload_at);
        place(&mut f, PLAYER, stock.reach, reload_at);
        // Observe both ids together: a stale-id replay RPC at rebuild must not be filtered.
        assert_eq!(
            drain_logs(&mut f.server, &[id, new_id], stock.component, reload_at),
            vec![(new_id, PLAYER, Delivery::Spawn)]
        );
        trace.stage(&mut f, &[], "scene-rebuild-join", true);

        // Stale old id after its OWN reopened cooldown deadline, not while cooling down:
        // the cooldown guard is open, so only the missing World identity rejects playback.
        // Both old and new ids are observed together; no old-id RPC/spawn, native fact,
        // typed row or audio-log cost may occur.
        let old_ends_at = cooldown_end + f64::from(stock.duration);
        let old_available = old_ends_at + AUDIO_LOG_COOLDOWN;
        let stale_at = old_available;
        assert!(f.session.audio_log_handles(id));
        assert!(f.world.get(id).is_none());
        interact(&mut f, PLAYER, id, stock.collider, stale_at);
        assert!(
            drain_logs(&mut f.server, &[id, new_id], stock.component, stale_at).is_empty(),
            "stale old id produced a playback RPC or spawn on a tracked AudioLog id"
        );
        trace.stage(&mut f, &[], "stale-old-log-id", true);

        // Fresh log plays once; both old and new world ids remain under observation.
        let replay_at = stale_at + 0.5;
        interact(&mut f, PLAYER, new_id, stock.collider, replay_at);
        assert_eq!(
            drain_logs(&mut f.server, &[id, new_id], stock.component, replay_at),
            vec![(new_id, PLAYER, Delivery::Play(stock.skip))]
        );
        trace.stage(
            &mut f,
            &[new_id.to_string()],
            if case.backend == ManagedBackend::Named { "fresh-log-new-generation" } else { "fresh-log-new-world-id" },
            true,
        );
        (new_id, replay_at)
    } else {
        (id, cooldown_end)
    };

    // Post-stop: retire the managed generation; later stock playback remains native-only.
    // Active plan totals: 4 native facts and 3 typed deliveries (including native-only post-stop);
    // idle/disposed totals: 3 native facts and 0 typed deliveries.
    f.runtime.shutdown_with_bus(f.server.plugin_events());
    assert!(f.runtime.shutdown && f.runtime.host.is_none() && f.runtime.greenfield.is_none());
    trace.expected.push("disable".to_owned());
    trace.assert_managed("shutdown");
    let _ = f.runtime.take_cost_snapshot();
    place(&mut f, PLAYER, stock.reach, final_play_at);
    let post_stop = final_play_at + f64::from(stock.duration) + AUDIO_LOG_COOLDOWN;
    interact(&mut f, PLAYER, final_id, stock.collider, post_stop);
    let observers: &[ConnectionId] = if rebuild {
        &[PLAYER]
    } else {
        &[PLAYER, SECOND, THIRD]
    };
    let tracked: Vec<u32> = if rebuild {
        vec![id, final_id]
    } else {
        vec![final_id]
    };
    assert_eq!(
        drain_logs(&mut f.server, &tracked, stock.component, post_stop),
        observers
            .iter()
            .map(|&conn| (final_id, conn, Delivery::Play(stock.skip)))
            .collect::<Vec<_>>()
    );
    trace.stage(
        &mut f,
        &[final_id.to_string()],
        "post-stop-native-only",
        false,
    );
    assert!(drain_logs(&mut f.server, &tracked, stock.component, post_stop).is_empty());
    assert!(f.runtime.take_cost_snapshot().is_empty());
    assert!(f.server.plugin_events().unsubscribe(watch));
    assert_eq!(trace.native_count, if rebuild { 4 } else { 3 });
    assert_eq!(trace.deliveries, if case.deliver { 3 } else { 0 });
    if case.backend == ManagedBackend::Named {
        println!("AUDIO_LOG_NAMED_PASS case={} deliveries={}", case.name, trace.deliveries);
    }
    println!("AUDIO_LOG_664_PASS case={} native={} managed={}", case.name, trace.native_count, trace.deliveries);
}

#[test]
#[ignore = "requires genuine prior 648 managed provider, pinned SDK2 witness and offline guard"]
fn installed_old_648_facility_props_gate() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let arm = std::env::var(CASE).expect("explicit old-provider arm");
    assert!(matches!(arm.as_str(), "old-on" | "old-off"));
    assert_eq!(
        std::env::var_os(facility_prop_installed_case::GATE).as_deref(),
        (arm == "old-on").then_some(std::ffi::OsStr::new("1")),
    );
    assert_eq!(std::env::var("SLFORGE_PRIVATE_SCP914_ITEM_OUTCOME").as_deref(), Ok("1"));
    let root = facility_prop_installed_case::assert_manifest(WITNESS, ASSEMBLY, ACTIVE)
        .canonicalize().unwrap();
    let path = |name| PathBuf::from(std::env::var_os(name).expect(name));
    let log = path(LOG);
    assert!(log.is_absolute() && log.parent().unwrap().is_dir() && !log.exists());
    let scope = ManagedScope {
        plugins: root.join("plugins"),
        dependencies: vec![],
        configs: root.join("configs"),
        data: root.join("data"),
        embedded_root: None,
    };
    let settings = SlForgeSettings {
        enabled: true,
        mode: Default::default(),
        managed_backend: ManagedBackend::Greenfield,
        host: path("SLFORGE_GAMEPLAY_HOST").canonicalize().unwrap(),
        nethost: path("SLFORGE_NETHOST").canonicalize().unwrap(),
        plugins: scope.plugins.clone(),
    };
    let mut server = MirrorServer::new(Default::default());
    let runtime = Runtime::start(&settings, vec![scope], &mut server);
    if arm == "old-on" {
        assert!(runtime.is_none(), "prior provider must not silently start requested 664");
    } else {
        let mut runtime = runtime.expect("prior provider still starts with 664 off");
        assert!(runtime.greenfield.is_some() && runtime.host.is_none());
        runtime.shutdown_with_bus(server.plugin_events());
        assert!(runtime.shutdown && runtime.greenfield.is_none());
    }
    assert_eq!(std::fs::read_to_string(log).unwrap(), "enable\ndisable\n");
    println!("FACILITY_PROPS_OLD_648_PASS case={arm}");
}
