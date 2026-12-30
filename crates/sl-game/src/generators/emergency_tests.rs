use super::*;
use mirror_proto::component::{ComponentState, SyncVars};
use sl_net::{ServerConfig, world::NetObject};
use sl_proto::templates::{ColliderData, ColliderTarget};

const SURFACE: &str = "MapGeneration.Distributors.EmergencyGenerator";
const ROTATION: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

pub(crate) fn surface_template() -> ObjectTemplate {
    let object = "Surface/EmergencyGenerator".to_owned();
    let state = ComponentState::new(
        SyncVars::new(
            vec![4],
            vec![
                vec![0],
                5i16.to_le_bytes().to_vec(),
                5f32.to_le_bytes().to_vec(),
                1f32.to_le_bytes().to_vec(),
            ],
        ),
        0,
    );
    ObjectTemplate {
        scene_id: 0,
        asset_id: 0,
        server_only: false,
        object: object.clone(),
        local_scale: [1.0; 3],
        local_position: [0.0; 3],
        local_rotation: ROTATION,
        net_id_waypoint: false,
        colliders: [
            (collider::DOOR, [10.0, 0.0, 0.0]),
            (collider::DOOR, [0.0; 3]),
            (collider::SWITCH, [0.0; 3]),
        ]
        .into_iter()
        .enumerate()
        .map(|(index, (collider_id, point))| ColliderData {
            collider_id,
            target: Some(ColliderTarget {
                script: SURFACE.to_owned(),
                same_identity_root: true,
                object: object.clone(),
            }),
            point,
            path: format!("{object}/Control{index}"),
            elevator_panel: None,
        })
        .collect(),
        behaviours: vec![BehaviourTemplate {
            script: SURFACE.to_owned(),
            path: object,
            enabled: true,
            state,
            custom_serialize: None,
            unset: vec![],
            effects: vec![],
            door: None,
            blast: None,
            elevator: None,
            airlock: None,
            decontamination: vec![],
            sync_vars: [
                (FLAGS, "System.Byte"),
                (SYNC_TIME, "System.Int16"),
                (TOTAL_ACTIVATION, "System.Single"),
                (TOTAL_DEACTIVATION, "System.Single"),
            ]
            .map(|(name, ty)| (name.to_owned(), ty.to_owned()))
            .into(),
            settings: [
                ("_requiredPermission", 0.into()),
                ("_deniedCooldownTime", 1.into()),
                ("_doorToggleCooldownTime", 0.into()),
                ("_unlockCooldownTime", 0.into()),
                ("_leverDelay", 0.5.into()),
                ("_postWarheadActivationTimeSeconds", 8.into()),
            ]
            .map(|(name, value)| (name.to_owned(), value))
            .into(),
        }],
    }
}

#[test]
fn pb2_emergency_qa_rejects_foreign_owners_and_ambiguous_controls() {
    let template = surface_template();
    let mut cases = Vec::new();

    let mut foreign_component = template.clone();
    foreign_component.behaviours[0].path.push_str("/Foreign");
    cases.push(foreign_component);

    let mut same_name_foreign_owner = template.clone();
    same_name_foreign_owner.colliders[0]
        .target
        .as_mut()
        .unwrap()
        .same_identity_root = false;
    cases.push(same_name_foreign_owner);

    let mut foreign_path = template.clone();
    foreign_path.colliders[0].path = "Foreign/Control".into();
    cases.push(foreign_path);

    let mut duplicate_component = template.clone();
    duplicate_component
        .behaviours
        .push(template.behaviours[0].clone());
    cases.push(duplicate_component);

    let mut duplicate_path = template.clone();
    duplicate_path.colliders.push(template.colliders[0].clone());
    cases.push(duplicate_path);

    let mut duplicate_switch = template.clone();
    let mut switch = template.colliders[2].clone();
    switch.path.push_str("Duplicate");
    duplicate_switch.colliders.push(switch);
    cases.push(duplicate_switch);

    let mut generators = Generators::default();
    for bad in cases {
        assert!(!generators.add(1, &bad, [0.0; 3], ROTATION, 0.0));
        assert!(!generators.handles(1));
    }
    assert!(generators.add(1, &template, [0.0; 3], ROTATION, 0.0));
    assert!(!generators.add(1, &template, [0.0; 3], ROTATION, 1.0));
}

#[test]
fn pb2_emergency_registers_a_surface_generator_without_adding_a_recontainment_generator() {
    let mut generators = Generators::default();
    assert!(generators.add(1, &surface_template(), [0.0; 3], ROTATION, 0.0));
    assert!(generators.handles(1));
    assert!(!generators.has_any());
    assert_eq!(generators.engaged_count(), (0, 0));
    assert!(generators.engage_all(&mut World::new()).is_empty());
    assert_eq!(generators.state_flags(1), (false, false, false));
    let mut missing_delay = surface_template();
    missing_delay.behaviours[0]
        .settings
        .remove("_postWarheadActivationTimeSeconds");
    assert!(!generators.add(2, &missing_delay, [0.0; 3], ROTATION, 0.0));
    assert!(!generators.handles(2));
}

mod lifecycle {
    use super::*;

    struct Fixture {
        generators: Generators,
        world: World,
        server: MirrorServer,
        id: u32,
    }

    impl Fixture {
        fn new() -> Self {
            Self::with_template(surface_template())
        }

        fn with_template(template: ObjectTemplate) -> Self {
            let mut world = World::new();
            let mut server = MirrorServer::new(ServerConfig::default());
            let id = world.spawn(
                &mut server,
                NetObject::new(0, 0, vec![Box::new(template.behaviours[0].state.clone())]),
                None,
                0.0,
            );
            let mut generators = Generators::default();
            assert!(generators.add(id, &template, [0.0; 3], ROTATION, 0.0));
            Self {
                generators,
                world,
                server,
                id,
            }
        }

        fn interact(&mut self, collider: u8, scp: bool, now: f64) -> Interaction {
            let player = Interactor {
                position: [0.0; 3],
                alive: true,
                permissions: 0,
                bypass: false,
            };
            self.generators.interact(
                self.id,
                collider,
                player,
                scp,
                1,
                HubFootprint::new("Test", 1),
                now,
                &mut self.world,
                &mut self.server,
            )
        }

        fn detonate(&mut self, scp079: bool) {
            self.generators
                .on_warhead_detonated(scp079, &mut self.world);
        }

        fn advance(&mut self, now: f64, dt: f32) -> Vec<Activated> {
            self.generators
                .update_with_simulation(&mut self.world, now, dt)
        }

        fn published(&self) -> (u8, i16) {
            Generators::published_state(&self.generators.entries[&self.id], &self.world, self.id)
                .unwrap()
        }

        fn initial_state(&mut self) -> (u8, i16) {
            let vars = &mut self.world.get_mut(self.id).unwrap().components[0]
                .state_mut()
                .sync_vars;
            vars.clear_dirty();
            let mut writer = NetworkWriter::new();
            vars.serialize(&mut writer, true);
            let mut reader = mirror_proto::NetworkReader::new(writer.as_bytes());
            (reader.read_u8().unwrap(), reader.read_i16().unwrap())
        }
    }

    #[test]
    fn pb2_emergency_final_authored_90_57_lever_and_cooldown_boundaries() {
        // SurfaceZone_ArtPass component 416057, PB2 Dedicated Build 27538155.
        const FORCE_SECONDS: f32 = 90.0;
        const ACTIVATION_SECONDS: f32 = 57.0;
        const LEVER_SECONDS: f32 = 0.4;
        const COOLDOWN_SECONDS: f64 = 3.0;
        let previous = |time: f64| f64::from_bits(time.to_bits() - 1);
        let next = |time: f64| f64::from_bits(time.to_bits() + 1);

        let mut template = surface_template();
        let component = &mut template.behaviours[0];
        component
            .state
            .sync_vars
            .set(1, (ACTIVATION_SECONDS as i16).to_le_bytes().to_vec());
        component
            .state
            .sync_vars
            .set(2, ACTIVATION_SECONDS.to_le_bytes().to_vec());
        component.settings.insert(
            "_postWarheadActivationTimeSeconds".into(),
            FORCE_SECONDS.into(),
        );
        component
            .settings
            .insert("_leverDelay".into(), LEVER_SECONDS.into());
        component
            .settings
            .insert("_doorToggleCooldownTime".into(), COOLDOWN_SECONDS.into());

        let mut forced = Fixture::with_template(template.clone());
        forced.detonate(true);
        assert_eq!(
            forced.interact(collider::DOOR, false, 0.0),
            Interaction::Changed(forced.id)
        );
        assert!(forced.advance(89.875, FORCE_SECONDS - 0.125).is_empty());
        assert!(!forced.generators.is_activating(forced.id));
        assert!(forced.advance(90.0, 0.125).is_empty());
        assert!(forced.generators.is_activating(forced.id));
        assert_eq!(forced.generators.entries[&forced.id].progress, 0.0);
        assert_eq!(
            forced.interact(collider::SWITCH, true, 90.0),
            Interaction::Ignored
        );

        let mut manual = Fixture::with_template(template);
        manual.detonate(false);
        assert_eq!(manual.published(), (UNLOCKED, 57));
        assert_eq!(
            manual.interact(collider::DOOR, false, 0.0),
            Interaction::Changed(manual.id)
        );
        assert_eq!(
            manual.interact(collider::SWITCH, false, previous(COOLDOWN_SECONDS)),
            Interaction::Ignored
        );
        assert_eq!(
            manual.interact(collider::SWITCH, false, COOLDOWN_SECONDS),
            Interaction::Changed(manual.id)
        );

        let lever_edge = COOLDOWN_SECONDS + f64::from(LEVER_SECONDS);
        manual.advance(previous(lever_edge), 0.125);
        manual.advance(lever_edge, 0.125);
        assert_eq!(manual.generators.entries[&manual.id].progress, 0.0);
        manual.advance(next(lever_edge), 1.0);
        assert_eq!(manual.generators.entries[&manual.id].progress, 1.0);

        let stop_edge = COOLDOWN_SECONDS * 2.0;
        assert_eq!(
            manual.interact(collider::SWITCH, true, previous(stop_edge)),
            Interaction::Ignored
        );
        assert_eq!(
            manual.interact(collider::SWITCH, true, stop_edge),
            Interaction::Changed(manual.id)
        );
        manual.advance(8.0, 2.0);
        assert_eq!(manual.published(), (UNLOCKED | OPEN, 56));
        assert_eq!(manual.generators.entries[&manual.id].progress, 1.0);

        let resume_edge = stop_edge + COOLDOWN_SECONDS;
        assert_eq!(
            manual.interact(collider::SWITCH, false, previous(resume_edge)),
            Interaction::Ignored
        );
        assert_eq!(
            manual.interact(collider::SWITCH, false, resume_edge),
            Interaction::Changed(manual.id)
        );
        let resumed_lever_edge = resume_edge + f64::from(LEVER_SECONDS);
        manual.advance(resumed_lever_edge, 0.5);
        assert_eq!(manual.generators.entries[&manual.id].progress, 1.0);
        assert!(manual.advance(65.0, 55.75).is_empty());
        assert_eq!(manual.generators.entries[&manual.id].progress, 56.75);
        assert!(manual.advance(65.25, 0.25).is_empty());
        assert_eq!(
            manual.generators.entries[&manual.id].progress,
            ACTIVATION_SECONDS
        );
        let completion = manual.advance(65.25, 0.0);
        assert_eq!(completion.len(), 1);
        assert_eq!(completion[0].net_id, manual.id);
        assert_eq!(
            manual.published(),
            (UNLOCKED | OPEN | ACTIVATING | ENGAGED, 0)
        );
        assert!(manual.advance(65.5, 0.25).is_empty());
    }

    #[test]
    fn pb2_emergency_final_hcz_still_retracts_and_counts_for_recontainment() {
        let mut template = surface_template();
        template.behaviours[0].script = SCRIPT.into();
        template.behaviours[0]
            .state
            .sync_vars
            .set(0, vec![UNLOCKED]);
        template.colliders.remove(0);
        for collider in &mut template.colliders {
            collider.target.as_mut().unwrap().script = SCRIPT.into();
        }
        let mut hcz = Fixture::with_template(template);
        assert_eq!(hcz.generators.engaged_count(), (0, 1));
        assert_eq!(
            hcz.interact(collider::DOOR, false, 0.0),
            Interaction::Changed(hcz.id)
        );
        assert_eq!(
            hcz.interact(collider::SWITCH, false, 0.0),
            Interaction::Changed(hcz.id)
        );
        hcz.advance(1.0, 1.0);
        assert_eq!(hcz.generators.entries[&hcz.id].progress, 1.0);
        assert_eq!(
            hcz.interact(collider::SWITCH, true, 1.0),
            Interaction::Changed(hcz.id)
        );
        hcz.advance(1.125, 0.125);
        assert_eq!(hcz.generators.entries[&hcz.id].progress, 0.375);
        assert_eq!(hcz.generators.engage_all(&mut hcz.world), [hcz.id]);
        assert_eq!(hcz.generators.engaged_count(), (1, 1));
    }

    #[test]
    fn pb2_emergency_manual_stop_preserves_progress_and_resume_keeps_the_lever_delay() {
        let mut f = Fixture::new();
        assert_eq!(f.interact(collider::DOOR, false, 0.0), Interaction::Ignored);
        f.detonate(false);
        assert_eq!(f.published(), (UNLOCKED, 5));
        assert_eq!(
            f.interact(collider::SWITCH, false, 1.0),
            Interaction::Ignored
        );
        assert_eq!(
            f.interact(collider::DOOR, false, 1.0),
            Interaction::Changed(f.id)
        );
        assert_eq!(
            f.interact(collider::SWITCH, true, 1.0),
            Interaction::Ignored
        );
        assert_eq!(
            f.interact(collider::SWITCH, false, 1.0),
            Interaction::Changed(f.id)
        );
        f.advance(1.5, 0.5);
        assert_eq!(f.generators.entries[&f.id].progress, 0.0);
        f.advance(3.75, 2.25);
        f.advance(3.75, 0.0);
        assert_eq!(f.published(), (UNLOCKED | OPEN | ACTIVATING, 2));
        assert_eq!(f.initial_state(), (UNLOCKED | OPEN | ACTIVATING, 2));
        assert_eq!(
            f.interact(collider::SWITCH, false, 4.0),
            Interaction::Ignored
        );
        assert_eq!(
            f.interact(collider::CANCEL_BUTTON, true, 4.0),
            Interaction::Ignored
        );
        assert_eq!(
            f.interact(collider::SWITCH, true, 5.0),
            Interaction::Changed(f.id)
        );
        f.advance(20.0, 15.0);
        assert_eq!(f.published(), (UNLOCKED | OPEN, 2));
        assert_eq!(f.initial_state(), (UNLOCKED | OPEN, 2));
        assert_eq!(
            f.interact(collider::SWITCH, false, 20.0),
            Interaction::Changed(f.id)
        );
        f.advance(20.5, 0.5);
        assert_eq!(f.generators.entries[&f.id].progress, 2.25);
        assert!(f.advance(23.5, 3.0).is_empty());
        assert_eq!(f.advance(23.5, 0.0).len(), 1);
        assert!(f.advance(24.0, 0.5).is_empty());
        assert_eq!(f.published(), (UNLOCKED | OPEN | ACTIVATING | ENGAGED, 2));
    }

    #[test]
    fn pb2_emergency_forced_uses_scaled_time_is_one_shot_and_restarts_the_lever() {
        let mut f = Fixture::new();
        f.detonate(true);
        f.interact(collider::DOOR, false, 1.0);
        f.advance(7.0, 7.0);
        assert_eq!(f.published(), (UNLOCKED | OPEN, 5));
        f.interact(collider::SWITCH, false, 7.0);
        f.advance(7.75, 0.75);
        f.advance(200.0, 0.0);
        assert_eq!(f.generators.entries[&f.id].activation_started, Some(7.0));
        f.advance(200.25, 0.25);
        let g = &f.generators.entries[&f.id];
        assert_eq!(g.activation_started, Some(200.25));
        assert_eq!(g.progress, 1.0);
        assert!(g.activator.is_some());
        assert_eq!(
            f.interact(collider::SWITCH, true, 201.0),
            Interaction::Ignored
        );
        f.detonate(true);
        assert!(!f.advance(202.0, 8.0).iter().any(|e| e.net_id == f.id));
        assert_eq!(f.advance(202.0, 0.0).len(), 1);
        assert!(f.advance(203.0, 1.0).is_empty());
    }

    #[test]
    fn pb2_emergency_detonation_without_computer_does_not_schedule_and_fresh_round_resets() {
        let mut f = Fixture::new();
        f.detonate(false);
        f.detonate(true);
        f.advance(100.0, 100.0);
        assert_eq!(f.published(), (UNLOCKED, 5));
        let fresh = Fixture::new();
        assert_eq!(fresh.published(), (0, 5));
    }
}
