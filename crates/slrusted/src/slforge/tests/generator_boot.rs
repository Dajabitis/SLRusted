//! Runtime parity for the canonical queue-reviewed stock generator Session sequence.
//! Donor stimuli: generator_session_routes.rs from 7cbc519db8528b7e7bfe24d820e5030fd1122d12.
//! No gameplay, native or managed callback entry is faked.

use super::*;
use sl_config::slforge::ManagedBackend;
use std::sync::{Arc, Mutex};

use sl_game::{
    generators::{Interaction, collider},
    objects::instantiate,
    player::{PlayerConfig, PlayerFactory},
    players::Players,
    roles::role,
    session::{Session, admin::admin_flag},
    spawnpoints::{HumanRoleData, RoleSpawnpoints},
    waypoints::Waypoints,
};
use sl_net::{MirrorServer, world::World};

const CONN: i32 = 1;
const ROTATION: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
const SCRIPT: &str = "MapGeneration.Distributors.Scp079Generator";
type Actor = (i32, u32, i32, u64);
type Payload = (u8, u32, Actor, Option<bool>);
const NO_ACTOR: Actor = (-1, 0, 0, 0);

struct Fixture {
    session: Session,
    world: World,
    server: MirrorServer,
    players: Players,
    rows: Arc<Mutex<Vec<Payload>>>,
    trace: Vec<serde_json::Value>,
    witness: Option<Witness>,
    now: f64,
}

impl Fixture {
    fn new(root: std::path::PathBuf) -> (Self, sl_proto::Templates) {
        let schema = Arc::new(sl_proto::Schema::load(&root.join("schema/schema.json")).unwrap());
        let templates =
            sl_proto::Templates::load(&schema, &root.join("world/identities.json")).unwrap();
        let roles: Vec<HumanRoleData> =
            serde_json::from_slice(&std::fs::read(root.join("world/roles.json")).unwrap()).unwrap();
        use rand::SeedableRng;
        let mut rng = rand::rngs::StdRng::seed_from_u64(35);
        let mut session = Session::new(
            Default::default(),
            schema.clone(),
            RoleSpawnpoints::new(&roles, &sl_mapgen::Facility::default(), &mut rng),
            Waypoints::from_net_ids(vec![(1, [0.0; 3])]),
            None,
            20,
        );
        let mut players = Players::new(
            PlayerFactory::new(schema, &templates, PlayerConfig::default(), 0).unwrap(),
            "generator-parity".into(),
        );
        let mut world = World::new();
        let mut server = MirrorServer::new(Default::default());
        server.on_connected(CONN, 0.0);
        players
            .on_add_player(&mut world, &mut server, CONN, 0.0)
            .unwrap()
            .unwrap();
        session.on_player_added(CONN);
        session.set_role(
            CONN,
            role::CLASS_D,
            &players,
            &mut world,
            &mut server,
            0.0,
            &mut rng,
        );
        assert!(session.can_interact(CONN));
        let rows = Arc::new(Mutex::new(Vec::new()));
        macro_rules! watch {
            ($kind:ident, $id:literal, $detail:expr) => {{
                let rows = rows.clone();
                server
                    .plugin_events()
                    .subscribe::<sl_plugin_api::$kind>(move |event| {
                        let actor = (
                            event.connection_id,
                            event.net_id,
                            event.player_id,
                            event.player_incarnation,
                        );
                        rows.lock().unwrap().push((
                            $id,
                            event.generator_net_id,
                            actor,
                            ($detail)(event),
                        ));
                    })
                    .unwrap();
            }};
        }
        watch!(GeneratorStarted, 35, |_| None);
        watch!(GeneratorEngaged, 36, |_| None);
        watch!(GeneratorUnlocked, 57, |_| None);
        watch!(
            GeneratorDoorToggled,
            58,
            |event: &sl_plugin_api::GeneratorDoorToggled| Some(event.opened)
        );
        watch!(
            GeneratorActivationStopped,
            59,
            |event: &sl_plugin_api::GeneratorActivationStopped| Some(event.via_cancel_button)
        );
        (
            Self {
                session,
                world,
                server,
                players,
                rows,
                trace: Vec::new(),
                witness: None,
                now: 0.0,
            },
            templates,
        )
    }

    fn actor(&self) -> Actor {
        let player = self.players.get(CONN).unwrap();
        (
            CONN,
            player.net_id,
            player.player_id,
            self.session.plugin_player_incarnation(CONN),
        )
    }

    fn spawn(&mut self, template: &sl_proto::ObjectTemplate) -> u32 {
        let id = self
            .world
            .spawn(&mut self.server, instantiate(template), None, self.now);
        assert!(
            self.session
                .add_generator(id, template, [0.0; 3], ROTATION, self.now)
        );
        id
    }

    fn interact(
        &mut self,
        template: &sl_proto::ObjectTemplate,
        id: u32,
        button: u8,
        gap: f64,
    ) -> Interaction {
        self.now += gap;
        let point = template
            .colliders
            .iter()
            .find(|c| c.collider_id == button)
            .unwrap()
            .point;
        assert!(
            self.session
                .teleport(CONN, point, &mut self.server, self.now)
        );
        self.session.interact_generator(
            CONN,
            id,
            button,
            &self.players,
            &mut self.world,
            &mut self.server,
            self.now,
        )
    }

    fn tick(&mut self, dt: f64) {
        self.session.update_with_simulation(
            &self.players,
            &mut self.world,
            &mut self.server,
            &[],
            self.now,
            self.now,
            dt,
        );
    }

    fn collect_step(&mut self, step: &str, expected: &[Payload]) {
        let rows = std::mem::take(&mut *self.rows.lock().unwrap());
        assert_eq!(rows, expected, "{step}");
        if let Some(witness) = self.witness.as_mut() {
            witness.assert_step(step, &rows);
        }
        for (edge, (route, generator, raw_actor, detail)) in rows.into_iter().enumerate() {
            let actor = (raw_actor != NO_ACTOR).then_some(raw_actor);
            self.trace.push(serde_json::json!({
                "step": step, "edge": edge, "route": route, "stage": "native",
                "generator": generator, "actor": actor, "detail": detail
            }));
        }
        self.tick(0.0);
        assert!(
            self.rows.lock().unwrap().is_empty(),
            "{step}: duplicate after second drain"
        );
        if let Some(witness) = self.witness.as_mut() {
            witness.assert_step(&format!("{step}.redrain"), &[]);
        }
        println!("GENERATOR_NATIVE_STEP {step} rows={}", expected.len());
    }

    fn step(&mut self, step: &str, expected: &[Payload]) {
        assert!(
            self.rows.lock().unwrap().is_empty(),
            "{step}: callback before Session update"
        );
        self.tick(0.0);
        self.collect_step(step, expected);
    }
}

fn generator_template(templates: &sl_proto::Templates) -> (&sl_proto::ObjectTemplate, f64) {
    let mut matching = templates
        .prefabs
        .values()
        .filter(|t| t.behaviour_index(SCRIPT).is_some());
    let template = matching
        .next()
        .expect("pinned identities missing generator prefab");
    assert!(matching.next().is_none(), "ambiguous generator prefab");
    let settings = &template.behaviours[template.behaviour_index(SCRIPT).unwrap()].settings;
    let get = |name: &str| settings[name].as_f64().expect("missing generator timing");
    let gap = [
        get("_doorToggleCooldownTime"),
        get("_unlockCooldownTime"),
        get("_leverDelay"),
    ]
    .into_iter()
    .fold(0.0_f64, f64::max)
        + 1.0;
    assert!((1.0..30.0).contains(&gap));
    (template, gap)
}


#[test]
#[ignore = "requires pinned data, nethost, actual host products and neutral generator witness package"]
fn committed_generator_group_routes_once_in_owner_order() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let case = std::env::var("SLFORGE_GENERATOR_CASE").expect("private generator case");
    let (backend, delivers) = match case.as_str() {
        "named" => (ManagedBackend::Named, true),
        "green" => (ManagedBackend::Greenfield, true),
        "green-off" => (ManagedBackend::Greenfield, false),
        _ => panic!("unknown generator case: {case}"),
    };
    assert_eq!(
        std::env::var("SLFORGE_PRIVATE_GENERATOR_COHORT").as_deref().ok(),
        (case == "green").then_some("1"),
        "set the exact private cohort mode explicitly"
    );
    let (mut f, templates) = Fixture::new(required_path("SLRUSTED_TEST_DATA"));
    f.witness = Some(Witness::start(&mut f.server, backend, delivers));
    let (template, gap) = generator_template(&templates);
    let g = f.spawn(template);
    let p = f.actor();
    assert!(p.1 > 0 && p.3 > 0);
    assert_eq!(
        f.interact(template, g, collider::DOOR, gap),
        Interaction::Denied(g)
    );
    f.step("permission_denied", &[]);
    assert_eq!(
        f.interact(template, u32::MAX, collider::DOOR, gap),
        Interaction::Ignored,
    );
    f.step("unknown_target", &[]);
    f.session.set_admin_flag(
        CONN,
        admin_flag::BYPASS_MODE,
        true,
        &f.players,
        &mut f.server,
        f.now,
    );
    for (name, button, route, detail) in [
        ("unlock", collider::DOOR, 57, None),
        ("open", collider::DOOR, 58, Some(true)),
        ("close", collider::DOOR, 58, Some(false)),
        ("reopen", collider::DOOR, 58, Some(true)),
        ("start", collider::SWITCH, 35, None),
        ("stop_switch", collider::SWITCH, 59, Some(false)),
        ("start_for_timed_engagement", collider::SWITCH, 35, None),
    ] {
        assert_eq!(
            f.interact(template, g, button, gap),
            Interaction::Changed(g),
            "{name}"
        );
        f.step(name, &[(route, g, p, detail)]);
    }
    // Genuine progression through the production Session tick, with deterministic
    // wall delta and simulation delta. No physics, SyncVar, or controller injection.
    for _ in 0..800 {
        f.now += 0.25;
        f.tick(0.25);
        if !f.rows.lock().unwrap().is_empty() {
            break;
        }
    }
    f.collect_step("timed_engagement", &[(36, g, p, None)]);

    let second = f.spawn(template);
    assert_eq!(
        f.interact(template, second, collider::DOOR, gap),
        Interaction::Changed(second)
    );
    f.step("second_unlock", &[(57, second, p, None)]);
    assert_eq!(
        f.interact(template, second, collider::DOOR, gap),
        Interaction::Changed(second)
    );
    f.step("second_open", &[(58, second, p, Some(true))]);
    assert_eq!(
        f.interact(template, second, collider::SWITCH, gap),
        Interaction::Changed(second)
    );
    // The undrained actor-required Started is removed; only the real forced world
    // outcome survives. This does not claim timed completion after a disconnect.
    f.session.on_disconnected(CONN, Some(p.1));
    f.players
        .on_disconnected(&mut f.world, &mut f.server, CONN, f.now);
    f.server.on_disconnected(CONN);
    assert!(f.session.engage_all_generators(&mut f.world));
    f.step(
        "actorless_force_after_disconnect",
        &[(36, second, NO_ACTOR, None)],
    );
    assert!(f.session.engage_all_generators(&mut f.world));
    f.step("repeat_force", &[]);

    f.witness.as_mut().unwrap().stop(&mut f.server);
    let after_stop = f.spawn(template);
    assert!(f.session.engage_all_generators(&mut f.world));
    f.step("actorless_after_stop", &[(36, after_stop, NO_ACTOR, None)]);
    println!(
        "GENERATOR_PARITY_RESULT {}",
        serde_json::json!({"case": case, "native": f.trace, "runtime_calls": if delivers {11} else {0}})
    );
}

const WITNESS_ID: &str = "witness.local.generator-route";

fn required_path(key: &str) -> PathBuf {
    PathBuf::from(std::env::var_os(key).expect(key))
}

struct Witness {
    runtime: Runtime,
    delivers: bool,
    log: PathBuf,
    consumed: Vec<String>,
}

impl Witness {
    fn start(server: &mut MirrorServer, backend: ManagedBackend, delivers: bool) -> Self {
        let log = required_path("SLFORGE_GENERATOR_NAMED_LOG");
        assert!(log.is_absolute() && !log.exists() && log.parent().unwrap().is_dir());
        let root = required_path("SLFORGE_PUBLIC_API_FIXTURE").canonicalize().unwrap();
        let scope = ManagedScope {
            plugins: root.join("plugins"),
            dependencies: vec![],
            configs: root.join("configs"),
            data: root.join("data"),
            embedded_root: None,
        };
        let settings = SlForgeSettings {
            managed_backend: backend,
            enabled: true,
            mode: Default::default(),
            host: required_path("SLFORGE_GAMEPLAY_HOST").canonicalize().unwrap(),
            nethost: required_path("SLFORGE_NETHOST").canonicalize().unwrap(),
            plugins: scope.plugins.clone(),
        };
        let runtime = Runtime::start(&settings, vec![scope], server).expect("actual managed runtime");
        assert_eq!(runtime.host.is_some(), backend == ManagedBackend::Named);
        assert_eq!(runtime.greenfield.is_some(), backend == ManagedBackend::Greenfield);
        let mut witness = Self { runtime, delivers, log, consumed: Vec::new() };
        witness.consume("enable", &["enable".into()]);
        let _ = witness.runtime.take_cost_snapshot();
        witness
    }

    fn assert_step(&mut self, step: &str, events: &[Payload]) {
        let mut expected = Vec::new();
        let mut operations = std::collections::BTreeMap::new();
        for &(route, target, actor, detail) in events.iter().filter(|_| self.delivers) {
            let identity = if actor == NO_ACTOR { "-".into() } else {
                format!("{},{},{},{}", actor.0, actor.1, actor.2, actor.3)
            };
            let collider = if route == 35 { "1" } else { "-" };
            let flag = detail.map_or("-", |b| if b { "1" } else { "0" });
            for stage in ["typed", "virtual"] {
                expected.push(format!("{stage};{route};{target};{identity};{collider};{flag}"));
            }
            *operations.entry(operation(route).to_string()).or_insert(0_u64) += 1;
        }
        let observed = self.consume(step, &expected);
        let mut actual = std::collections::BTreeMap::new();
        for row in self.runtime.take_cost_snapshot() {
            assert_eq!(row.plugin_id, WITNESS_ID, "{step}: foreign generation");
            assert_eq!((row.rejections, row.dropped_records), (0, 0), "{step}: cost loss");
            assert!(actual.insert(row.operation, row.calls).is_none());
        }
        assert_eq!(actual, operations, "{step}: callback cost/generation mismatch");
        println!(
            "GENERATOR_PARITY_STEP {}",
            serde_json::json!({"step": step, "callbacks": observed, "costs": actual})
        );
    }

    fn consume(&mut self, label: &str, expected: &[String]) -> Vec<String> {
        let log = std::fs::read_to_string(&self.log).unwrap();
        let rows: Vec<_> = log.lines().map(str::to_owned).collect();
        let tail = rows.strip_prefix(self.consumed.as_slice()).expect("witness log rewritten");
        assert_eq!(tail, expected, "{label}: managed callback sequence");
        let observed = tail.to_vec();
        self.consumed = rows;
        observed
    }

    fn stop(&mut self, server: &mut MirrorServer) {
        self.runtime.shutdown_with_bus(server.plugin_events());
        assert!(self.runtime.shutdown && self.runtime.host.is_none() && self.runtime.greenfield.is_none());
        assert!(!RUNTIME_ACTIVE.load(Ordering::Acquire));
        self.consume("disable", &["disable".into()]);
        self.delivers = false;
    }
}

fn operation(route: u8) -> &'static str {
    match route {
        35 => "generator_started",
        36 => "generator_engaged",
        57 => "generator_unlocked",
        58 => "generator_door_toggled",
        59 => "generator_activation_stopped",
        _ => panic!("unexpected route {route}"),
    }
}
