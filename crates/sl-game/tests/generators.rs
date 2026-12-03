use std::{path::Path, sync::Arc};

use mirror_proto::NetworkReader;
use sl_game::{
    doors::Interactor,
    generators::{Generators, Interaction},
    objectives::HubFootprint,
    objects::instantiate,
    roles::role,
};
use sl_net::{MirrorServer, ServerConfig, world::World};
use sl_proto::{Schema, Templates};

fn generator_sync_time(world: &World, template: &sl_proto::ObjectTemplate, net_id: u32) -> i16 {
    let behavior = template
        .behaviours
        .iter()
        .find(|b| b.script == "MapGeneration.Distributors.Scp079Generator")
        .unwrap();
    let component = template.behaviour_index(behavior.script.as_str()).unwrap();
    let index = behavior.sync_var_index("_syncTime").unwrap();
    NetworkReader::new(
        world.get(net_id).unwrap().components[component]
            .state()
            .sync_vars
            .get(index),
    )
    .read_i16()
    .unwrap()
}

#[test]
fn generator_native_collider_sequence_unlocks_opens_and_engages() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let schema_path = root.join("schema/schema.json");
    let identities_path = root.join("world/identities.json");
    if !schema_path.exists() || !identities_path.exists() {
        return;
    }
    let schema = Arc::new(Schema::load(&schema_path).unwrap());
    let templates = Templates::load(&schema, &identities_path).unwrap();
    let template = templates
        .prefabs
        .values()
        .find(|t| {
            t.behaviours
                .iter()
                .any(|b| b.script == "MapGeneration.Distributors.Scp079Generator")
        })
        .expect("identities.json must contain the generator prefab");
    let position = [0.0; 3];
    let rotation = [0.0, 0.0, 0.0, 1.0];
    let mut server = MirrorServer::new(ServerConfig::default());
    let mut world = World::new();
    let net_id = world.spawn(&mut server, instantiate(template), None, 0.0);
    let mut generators = Generators::default();
    assert!(generators.add(net_id, template, position, rotation, 0.0));

    let point = |id: u8| {
        template
            .colliders
            .iter()
            .find(|c| c.collider_id == id)
            .unwrap()
            .point
    };
    let required_permission = template
        .behaviours
        .iter()
        .find(|b| b.script == "MapGeneration.Distributors.Scp079Generator")
        .unwrap()
        .settings["_requiredPermission"]
        .as_u64()
        .unwrap() as u16;
    let interactor = |id: u8| Interactor {
        position: point(id),
        alive: true,
        permissions: required_permission,
        bypass: false,
    };
    let denied = Interactor {
        permissions: 0,
        ..interactor(sl_game::generators::collider::DOOR)
    };
    let (result, feedback) = generators.interact_with_feedback(
        net_id,
        sl_game::generators::collider::DOOR,
        denied,
        false,
        4,
        HubFootprint::new("D-9341", role::CLASS_D),
        0.1,
        &mut world,
        &mut server,
    );
    assert_eq!(result, Interaction::Denied(net_id));
    assert!(
        feedback
            .is_some_and(|feedback| !feedback.success && feedback.required == required_permission)
    );
    let (result, feedback) = generators.interact_with_feedback(
        net_id,
        sl_game::generators::collider::DOOR,
        denied,
        false,
        4,
        HubFootprint::new("D-9341", role::CLASS_D),
        0.2,
        &mut world,
        &mut server,
    );
    assert_eq!(result, Interaction::Ignored);
    assert!(feedback.is_none());
    let (result, feedback) = generators.interact_with_feedback(
        net_id,
        sl_game::generators::collider::DOOR,
        interactor(sl_game::generators::collider::DOOR),
        false,
        4,
        HubFootprint::new("D-9341", role::CLASS_D),
        1.0,
        &mut world,
        &mut server,
    );
    assert_eq!(result, Interaction::Changed(net_id));
    assert!(
        feedback
            .is_some_and(|feedback| feedback.success && feedback.required == required_permission)
    );
    assert_eq!(
        generators.interact(
            net_id,
            sl_game::generators::collider::DOOR,
            interactor(sl_game::generators::collider::DOOR),
            false,
            4,
            HubFootprint::new("D-9341", role::CLASS_D),
            1.2,
            &mut world,
            &mut server,
        ),
        Interaction::Changed(net_id),
    );
    assert_eq!(
        generators.interact(
            net_id,
            sl_game::generators::collider::SWITCH,
            interactor(sl_game::generators::collider::SWITCH),
            false,
            4,
            HubFootprint::new("D-9341", role::CLASS_D),
            2.2,
            &mut world,
            &mut server,
        ),
        Interaction::Changed(net_id),
    );
    assert!(generators.update(&mut world, 5.0).is_empty());
    assert_eq!(
        generator_sync_time(&world, template, net_id),
        125,
        "SyncTime is published before progress advances"
    );
    assert_eq!(
        generators.interact(
            net_id,
            sl_game::generators::collider::SWITCH,
            interactor(sl_game::generators::collider::SWITCH),
            false,
            4,
            HubFootprint::new("D-9341", role::CLASS_D),
            5.1,
            &mut world,
            &mut server,
        ),
        Interaction::Changed(net_id),
    );
    assert!(generators.update(&mut world, 6.1).is_empty());
    assert_eq!(
        generator_sync_time(&world, template, net_id),
        122,
        "deactivation decays partial progress"
    );
    assert_eq!(
        generators.interact(
            net_id,
            sl_game::generators::collider::SWITCH,
            interactor(sl_game::generators::collider::SWITCH),
            false,
            4,
            HubFootprint::new("D-9341", role::CLASS_D),
            6.2,
            &mut world,
            &mut server,
        ),
        Interaction::Changed(net_id),
    );
    assert!(generators.update(&mut world, 6.6).is_empty());
    assert_eq!(
        generator_sync_time(&world, template, net_id),
        123,
        "partial progress decays during the lever delay"
    );
    assert!(generators.update(&mut world, 6.8).is_empty());
    assert!(generators.update(&mut world, 131.6).is_empty());
    let engaged = generators.update(&mut world, 131.8);
    assert_eq!(engaged.len(), 1);
    assert_eq!(engaged[0].net_id, net_id);
    assert_eq!(
        engaged[0].actor,
        Some((4, HubFootprint::new("D-9341", role::CLASS_D)))
    );

    let admin_case = world.spawn(&mut server, instantiate(template), None, 132.0);
    assert!(generators.add(admin_case, template, position, rotation, 132.0));
    let (result, feedback) = generators.interact_with_feedback(
        admin_case,
        sl_game::generators::collider::DOOR,
        Interactor {
            bypass: true,
            ..denied
        },
        false,
        4,
        HubFootprint::new("D-9341", role::CLASS_D),
        132.1,
        &mut world,
        &mut server,
    );
    assert_eq!(result, Interaction::Changed(admin_case));
    assert!(feedback.is_none(), "admin bypass uses no keycard callback");
}
