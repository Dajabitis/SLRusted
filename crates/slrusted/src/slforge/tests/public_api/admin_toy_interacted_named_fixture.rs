//! Installed Named and Greenfield reference for after-only #41, no sockets or injected facts.
use super::*;
use super::facility_prop_installed_case::FacilityPropCase;
use sl_config::slforge::ManagedBackend;
use sl_game::admin_toys::{Interact, ToyKind};
use sl_game::geometry::{add, rotate};
use sl_plugin_api::{AdminToyInteracted, PlayerJoined};

const WITNESS: &str = "witness.local.admin-toy-interacted";
const OP: &str = "admin_toy_interacted";
const CASE: &str = "SLFORGE_ADMIN_TOY_41_CASE";
const LOG: &str = "SLFORGE_ADMIN_TOY_41_LOG";
const ASSEMBLY: &str = "AdminToyInteractedNamedWitness.dll";
const ACTIVE: &str = "AdminToyInteractedActiveProbe";
// Stock sport target's Remove interaction (not a general prefab facility).
const REMOVE: u8 = 5;
const GLOBAL_RESULTS: u8 = 6;

fn row(actor: &PlayerJoined, toy: u32, collider: u8, permitted: bool, destroyed: bool) -> String {
    format!(
        "41;{};{};{};{};{toy};{collider};{};{}",
        actor.connection_id,
        actor.net_id,
        actor.player_id,
        actor.player_incarnation,
        u8::from(permitted),
        u8::from(destroyed)
    )
}

struct Trace {
    native: Arc<Mutex<Vec<String>>>,
    log: PathBuf,
    managed: Vec<String>,
    delivers: bool,
    native_count: u64,
    typed_cost: u64,
}

impl Trace {
    fn trace(&self) {
        let observed = std::fs::read_to_string(&self.log).expect("real SDK2 witness log");
        assert_eq!(observed, format!("{}\n", self.managed.join("\n")));
    }

    fn stage(&mut self, f: &mut Harness, name: &str, expected: &[String]) {
        assert!(
            self.native.lock().unwrap().is_empty(),
            "{name}: delivery before owner drain"
        );
        self.trace();
        assert!(
            !f.runtime
                .take_cost_snapshot()
                .iter()
                .any(|entry| entry.operation == OP),
            "{name}: charge before owner drain"
        );
        f.session.drain_pending_events(&mut f.server, &f.players);
        let actual = std::mem::take(&mut *self.native.lock().unwrap());
        assert_eq!(actual.as_slice(), expected, "{name}: native facts");
        self.native_count += actual.len() as u64;
        if self.delivers {
            self.managed
                .extend(actual.iter().map(|value| format!("typed;{value}")));
        }
        self.trace();
        let costs: Vec<_> = f
            .runtime
            .take_cost_snapshot()
            .into_iter()
            .filter(|entry| entry.operation == OP)
            .collect();
        if self.delivers && !actual.is_empty() {
            assert_eq!(costs.len(), 1, "{name}: one matching plugin cost row");
            let cost = &costs[0];
            assert_eq!(cost.plugin_id, WITNESS);
            assert_eq!(
                (cost.calls, cost.rejections, cost.dropped_records),
                (actual.len() as u64, 0, 0)
            );
            self.typed_cost += cost.calls;
        } else {
            assert!(costs.is_empty(), "{name}: unexpected charge");
        }
        println!("ADMIN_TOY_41_PHASE {name}");
        for value in actual {
            println!("ADMIN_TOY_41_NATIVE {value}");
        }
        f.session.drain_pending_events(&mut f.server, &f.players);
        assert!(
            self.native.lock().unwrap().is_empty(),
            "{name}: redrain duplicated fact"
        );
        self.trace();
        assert!(
            !f.runtime
                .take_cost_snapshot()
                .iter()
                .any(|entry| entry.operation == OP)
        );
    }

    fn stop(&mut self, f: &mut Harness) {
        f.runtime.shutdown_with_bus(f.server.plugin_events());
        assert!(f.runtime.shutdown && f.runtime.host.is_none() && f.runtime.greenfield.is_none());
        self.managed.push("disable".into());
        self.delivers = false;
        self.trace();
    }
}

fn join(f: &mut Harness) -> PlayerJoined {
    let mut actor = f.connect();
    assert!(actor.net_id > 0 && actor.player_id > 0 && actor.player_incarnation > 0);
    f.session.set_role(
        PLAYER,
        role::CLASS_D,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
        &mut rand::thread_rng(),
    );
    assert!(f.session.role(PLAYER).expect("live role").is_alive());
    let live = f.players.get(PLAYER).expect("same player after role assignment");
    assert_eq!(actor.connection_id, PLAYER);
    assert_eq!((live.net_id, live.player_id), (actor.net_id, actor.player_id));
    // Role assignment advances the incarnation. The AdminToy owner drain reads
    // this current value, not the pre-role connection snapshot.
    let incarnation = f.session.plugin_player_incarnation(PLAYER);
    assert!(incarnation > actor.player_incarnation, "role must refresh actor incarnation");
    actor.player_incarnation = incarnation;
    actor
}

fn spawn(f: &mut Harness) -> u32 {
    let id = f
        .session
        .spawn_admin_toy(
            PLAYER,
            ToyKind::SportTarget,
            &["TargetSport"],
            &mut f.world,
            &mut f.server,
            f.now,
        )
        .expect("accepted PB1 stock sport target");
    assert!(id > 0 && f.session.admin_toy_handles(id) && f.world.get(id).is_some());
    id
}

fn place(f: &mut Harness, at: [f32; 3]) {
    assert!(at.iter().all(|v| v.is_finite()));
    assert!(f.session.teleport(PLAYER, at, &mut f.server, f.now));
    assert_eq!(f.session.role(PLAYER).unwrap().position, at);
}

fn place_at_collider(f: &mut Harness, toy: u32, point: [f32; 3]) {
    let object = f.world.get(toy).expect("live stock toy");
    let at = add(object.position, rotate(object.rotation, point));
    place(f, at);
}

fn interact(f: &mut Harness, toy: u32, button: u8, permissions: u64) -> Option<Interact> {
    // Exact permission predicate at the dedicated routing boundary. The fixture
    // supplies explicit local permission masks, not a Remote Admin auth result.
    let permitted = sl_admin::PermissionsHandler::is_permitted(
        permissions,
        sl_admin::permissions::perm::FACILITY_MANAGEMENT,
    );
    f.session.interact_admin_toy(
        PLAYER,
        toy,
        button,
        permitted,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
    )
}

#[test]
#[ignore = "requires pinned PB1 assets and exact installed SDK2 test witness"]
fn installed_admin_toy_interaction_is_committed() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let case = FacilityPropCase::read(CASE, WITNESS, ASSEMBLY, ACTIVE, "AdminToyInteractedIdleProbe", None);
    let path = |name| PathBuf::from(std::env::var_os(name).expect(name));
    let log = path(LOG);
    let data = path("SLRUSTED_TEST_DATA");
    assert!(log.is_absolute() && log.parent().unwrap().is_dir() && !log.exists());
    assert!(data.is_absolute() && data.is_dir());
    let mut trace = Trace {
        native: Default::default(),
        log,
        managed: vec!["enable".into()],
        delivers: case.deliver,
        native_count: 0,
        typed_cost: 0,
    };
    let (mut f, _) = Harness::with_managed_backend(true, case.backend);
    assert_eq!(f.runtime.host.as_ref().is_some_and(|host| host.is_active()),
        case.backend == ManagedBackend::Named);
    assert_eq!(f.runtime.greenfield.is_some(), case.backend == ManagedBackend::Greenfield);
    trace.trace();
    if case.retire_before_stimulus {
        trace.stop(&mut f);
    }

    let templates =
        sl_proto::Templates::load(&f.schema, &data.join("world/identities.json")).unwrap();
    let matches: Vec<_> = templates
        .prefabs
        .values()
        .filter(|t| t.object == "sportTargetPrefab")
        .collect();
    assert_eq!(matches.len(), 1, "one stock sport target in pinned PB1");
    let template = matches[0];
    let button = template
        .colliders
        .iter()
        .find(|c| c.collider_id == REMOVE)
        .expect("stock Remove collider");
    let absent = (0..=u8::MAX)
        .find(|id| template.colliders.iter().all(|c| c.collider_id != *id))
        .unwrap();
    let point = button.point;
    let global_point = template
        .colliders
        .iter()
        .find(|c| c.collider_id == GLOBAL_RESULTS)
        .expect("stock GlobalResults collider")
        .point;
    let permission = sl_admin::permissions::perm::FACILITY_MANAGEMENT;

    let queued = trace.native.clone();
    let observer = f
        .server
        .plugin_events()
        .subscribe::<AdminToyInteracted>(move |fact| {
            queued.lock().unwrap().push(format!(
                "41;{};{};{};{};{};{};{};{}",
                fact.connection_id,
                fact.net_id,
                fact.player_id,
                fact.player_incarnation,
                fact.toy_net_id,
                fact.collider_id,
                u8::from(fact.permitted),
                u8::from(fact.destroyed)
            ));
        })
        .unwrap();
    let old = join(&mut f);
    let id = spawn(&mut f);
    let far = add(f.world.get(id).unwrap().position, [100.0, 0.0, 0.0]);
    place(&mut f, far);
    assert!(interact(&mut f, id, REMOVE, permission).is_none());
    trace.stage(&mut f, "outside-reach", &[]);
    place_at_collider(&mut f, id, point);
    assert!(interact(&mut f, id, absent, permission).is_none());
    trace.stage(&mut f, "unknown-collider", &[]);

    assert_eq!(interact(&mut f, id, REMOVE, 0), Some(Interact::Handled));
    assert!(f.world.get(id).is_some() && f.session.admin_toy_handles(id));
    trace.stage(
        &mut f,
        "denied-handled-without-destroy",
        &[row(&old, id, REMOVE, false, false)],
    );
    // A real permission-granted operation need not destroy the live target.
    place_at_collider(&mut f, id, global_point);
    assert_eq!(
        interact(&mut f, id, GLOBAL_RESULTS, permission),
        Some(Interact::Handled)
    );
    assert!(f.world.get(id).is_some() && f.session.admin_toy_handles(id));
    trace.stage(
        &mut f,
        "permitted-handled-without-destroy",
        &[row(&old, id, GLOBAL_RESULTS, true, false)],
    );
    place_at_collider(&mut f, id, point);
    assert_eq!(
        interact(&mut f, id, REMOVE, permission),
        Some(Interact::Destroyed)
    );
    assert!(f.world.get(id).is_none() && !f.session.admin_toy_handles(id));
    trace.stage(
        &mut f,
        "permitted-committed-destroy",
        &[row(&old, id, REMOVE, true, true)],
    );
    assert!(interact(&mut f, id, REMOVE, permission).is_none());
    trace.stage(&mut f, "destroyed-id-silent", &[]);

    let stale = spawn(&mut f);
    place_at_collider(&mut f, stale, point);
    assert_eq!(interact(&mut f, stale, REMOVE, 0), Some(Interact::Handled));
    f.session.on_disconnected(PLAYER, Some(old.net_id));
    f.players
        .on_disconnected(&mut f.world, &mut f.server, PLAYER, f.now);
    f.server.on_disconnected(PLAYER);
    f.runtime.note_player_removed(PLAYER);
    let fresh = join(&mut f);
    assert_eq!(fresh.connection_id, old.connection_id);
    assert_ne!(fresh.net_id, old.net_id);
    assert_ne!(fresh.player_incarnation, old.player_incarnation);
    trace.stage(&mut f, "replacement-before-drain", &[]);

    let fresh_id = spawn(&mut f);
    assert_ne!(fresh_id, stale);
    place_at_collider(&mut f, fresh_id, point);
    assert_eq!(
        interact(&mut f, fresh_id, REMOVE, permission),
        Some(Interact::Destroyed)
    );
    assert!(f.world.get(fresh_id).is_none());
    trace.stage(
        &mut f,
        "fresh-actor-destroy",
        &[row(&fresh, fresh_id, REMOVE, true, true)],
    );

    if !case.retire_before_stimulus {
        trace.stop(&mut f);
    }
    let retired_id = spawn(&mut f);
    place_at_collider(&mut f, retired_id, point);
    assert_eq!(
        interact(&mut f, retired_id, REMOVE, permission),
        Some(Interact::Destroyed)
    );
    assert!(f.world.get(retired_id).is_none());
    trace.stage(
        &mut f,
        "retired-native-only",
        &[row(&fresh, retired_id, REMOVE, true, true)],
    );
    assert!(f.server.plugin_events().unsubscribe(observer));
    assert_eq!(trace.native_count, 5);
    assert_eq!(trace.typed_cost, if case.deliver { 4 } else { 0 });
    println!(
        "ADMIN_TOY_41_664_PASS case={} native={} typed_cost={}",
        case.name, trace.native_count, trace.typed_cost
    );
}
