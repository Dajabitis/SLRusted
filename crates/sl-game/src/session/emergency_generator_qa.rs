use super::*;
use crate::generators::{Interaction, collider, emergency_tests::surface_template};
use crate::objects::instantiate;

struct Fixture {
    session: Session,
    players: Players,
    world: World,
    server: MirrorServer,
    generator: u32,
}

impl Fixture {
    fn new() -> Self {
        let waypoints = Waypoints::from_net_ids(Vec::new());
        let schema = Arc::new(
            serde_json::from_value(serde_json::json!({
                "messages": [], "behaviours": [], "writers": {}, "generated_writers": {}
            }))
            .unwrap(),
        );
        let role_data = [
            (role::FACILITY_GUARD, team::FOUNDATION_FORCES),
            (role::SCP_079, team::SCPS),
            (role::SCP_173, team::SCPS),
        ]
        .map(|(role, team)| {
            serde_json::from_value(serde_json::json!({
                "role": role, "team": team, "object": "TestRole", "active": true
            }))
            .unwrap()
        });
        let roles = crate::spawnpoints::RoleSpawnpoints::new(
            &role_data,
            &Default::default(),
            &mut rand::thread_rng(),
        );
        let mut session = Session::new(Default::default(), schema, roles, waypoints, None, 20);
        let players = Players::test_roster(&[(1, 101), (2, 102)]);
        let mut world = World::new();
        let mut server = MirrorServer::new(sl_net::ServerConfig::default());
        let template = surface_template();
        let generator = world.spawn(&mut server, instantiate(&template), None, 0.0);
        session.register_facility_object(
            generator,
            &template,
            [0.0; 3],
            [0.0, 0.0, 0.0, 1.0],
            None,
            &mut world,
        );
        assert!(session.generator_handles(generator));
        for (conn, role) in [(1, role::FACILITY_GUARD), (2, role::SCP_079)] {
            session.on_player_added(conn);
            session.roles.insert(
                conn,
                PlayerRole {
                    role,
                    ..Default::default()
                },
            );
        }
        session.fpc.insert(1, Default::default());
        Self {
            session,
            players,
            world,
            server,
            generator,
        }
    }

    fn detonate(&mut self, now: f64) {
        self.session
            .warhead_events
            .push(crate::warhead::Event::Detonate);
        self.session
            .update_warhead(&self.players, &mut self.world, &mut self.server, now);
    }

    fn tick(&mut self, now: f64, dt: f32) {
        self.session
            .update_generators(&mut self.world, &mut self.server, now, dt);
    }

    fn interact(&mut self, id: u32, control: u8, now: f64) -> Interaction {
        self.session.interact_generator(
            1,
            id,
            control,
            &self.players,
            &mut self.world,
            &mut self.server,
            now,
        )
    }
}

#[test]
fn pb2_emergency_qa_samples_after_warhead_victim_role_commit() {
    let mut f = Fixture::new();
    // A real victim in the Session damage path, not an already removed role.
    f.session.health.insert(
        2,
        Health {
            health: 100.0,
            max_health: 100.0,
            ..Default::default()
        },
    );
    assert_eq!(f.session.roles[&2].role, role::SCP_079);
    f.detonate(10.0);
    assert_eq!(f.session.roles[&2].role, role::SPECTATOR);
    assert!(f.session.generators.is_unlocked(f.generator));
    f.session.roles.get_mut(&2).unwrap().role = role::SCP_079;
    f.tick(30.0, 20.0);
    assert!(!f.session.generators.is_activating(f.generator));
}

#[test]
fn pb2_emergency_qa_first_elapsed_tick_is_after_blast_and_forced_edge_is_inclusive() {
    let mut f = Fixture::new();
    // Keep the SCP-079 role through damage in this synthetic session.
    f.session.set_admin_flag(
        2,
        admin::admin_flag::GOD_MODE,
        true,
        &f.players,
        &mut f.server,
        0.0,
    );
    // The full Session executes the generator update before draining the detonation event.
    f.tick(10.0, 1.0);
    f.detonate(10.0);
    assert_eq!(
        f.session.generators.state_flags(f.generator),
        (false, true, false)
    );
    f.tick(20.0, 0.0);
    f.tick(27.875, 7.875);
    assert!(!f.session.generators.is_activating(f.generator));
    f.tick(28.0, 0.125);
    assert!(f.session.generators.is_activating(f.generator));
}

#[test]
fn pb2_emergency_qa_session_switch_checks_team_at_start_and_stop() {
    let mut f = Fixture::new();
    f.detonate(0.0);
    assert_eq!(
        f.interact(f.generator, collider::DOOR, 0.0),
        Interaction::Changed(f.generator)
    );
    f.session.roles.get_mut(&1).unwrap().role = role::SCP_173;
    assert_eq!(
        f.interact(f.generator, collider::SWITCH, 0.0),
        Interaction::Ignored
    );
    f.session.roles.get_mut(&1).unwrap().role = role::FACILITY_GUARD;
    assert_eq!(
        f.interact(f.generator, collider::SWITCH, 1.0),
        Interaction::Changed(f.generator)
    );
    f.tick(1.5, 0.5);
    assert_eq!(
        f.interact(f.generator, collider::SWITCH, 1.5),
        Interaction::Ignored
    );
    f.session.roles.get_mut(&1).unwrap().role = role::SCP_173;
    assert_eq!(
        f.interact(f.generator, collider::SWITCH, 1.5),
        Interaction::Changed(f.generator)
    );
    assert!(!f.session.generators.is_activating(f.generator));
    assert!(!f.session.pending_world_events.iter().any(|e| matches!(
        e,
        admin::PendingWorldEvent::GeneratorStarted { .. }
            | admin::PendingWorldEvent::GeneratorActivationStopped { .. }
    )));
}

#[test]
fn pb2_emergency_qa_does_not_dispatch_hcz_notifications_or_reward_while_hcz_still_does() {
    let mut f = Fixture::new();
    let mut hcz = surface_template();
    let hcz_script = "MapGeneration.Distributors.Scp079Generator";
    hcz.behaviours[0].script = hcz_script.into();
    hcz.behaviours[0].state.sync_vars.set(0, vec![2]);
    hcz.colliders.remove(0);
    for c in &mut hcz.colliders {
        c.target.as_mut().unwrap().script = hcz_script.into();
    }
    let hcz_id = f.world.spawn(&mut f.server, instantiate(&hcz), None, 0.0);
    assert!(
        f.session
            .add_generator(hcz_id, &hcz, [0.0; 3], [0.0, 0.0, 0.0, 1.0], 0.0)
    );
    f.detonate(0.0);
    f.session.pending_world_events.clear();
    let wave = crate::respawn::Wave::Ntf;
    let before = f.session.wave_debug(wave, 0.0);
    assert_eq!(
        f.interact(f.generator, collider::DOOR, 0.0),
        Interaction::Changed(f.generator)
    );
    assert_eq!(
        f.interact(f.generator, collider::SWITCH, 0.0),
        Interaction::Changed(f.generator)
    );
    f.tick(1.0, 5.0);
    f.tick(1.0, 0.0);
    assert!(!f.session.generators.is_activating(f.generator));
    assert!(f.session.pending_world_events.is_empty());
    assert_eq!(f.session.wave_debug(wave, 1.0).influence, before.influence);
    assert_eq!(f.session.generators.engaged_count(), (0, 1));
    assert_eq!(
        f.interact(hcz_id, collider::DOOR, 1.0),
        Interaction::Changed(hcz_id)
    );
    assert_eq!(
        f.interact(hcz_id, collider::SWITCH, 1.0),
        Interaction::Changed(hcz_id)
    );
    f.tick(2.0, 5.0);
    f.tick(2.0, 0.0);
    assert!(f.session.pending_world_events.iter().any(|e| matches!(e, admin::PendingWorldEvent::GeneratorEngaged { generator_net_id, .. } if *generator_net_id == hcz_id)));
    assert_eq!(
        f.session.wave_debug(wave, 2.0).influence,
        before.influence + 3.0
    );
}
