use std::{path::PathBuf, sync::Arc};

use sl_game::{
    objects::instantiate, respawn::Wave, session::Session, spawnpoints::RoleSpawnpoints,
    waypoints::Waypoints,
};
use sl_net::{MirrorServer, ServerConfig, world::World};
use sl_proto::{Schema, Templates};

#[test]
fn only_primary_ntf_updates_flight_time() {
    let root = std::env::var_os("SLRUSTED_TEST_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"));
    let schema = root.join("schema/schema.json");
    let identities = root.join("world/identities.json");
    if !schema.exists() || !identities.exists() {
        return;
    }
    let schema = Arc::new(Schema::load(&schema).unwrap());
    let script = "PlayerRoles.FirstPersonControl.Spawnpoints.SpawnSequences.NtfHelicopter.HelicopterSequenceAnimator";
    if !schema.behaviours.iter().any(|b| b.name == script) {
        return;
    }
    let templates = Templates::load(&schema, &identities).unwrap();
    let (template, index) = templates
        .nested
        .values()
        .find_map(|t| t.behaviour_index(script).map(|i| (t, i)))
        .expect("regenerate identities.json for the NTF helicopter");
    let field = template.behaviours[index]
        .sync_var_index("_syncTime")
        .unwrap();
    let mut server = MirrorServer::new(ServerConfig::default());
    let mut world = World::new();
    let id = world.spawn(&mut server, instantiate(template), None, 0.0);
    let players = sl_game::players::Players::new(
        sl_game::player::PlayerFactory::new(schema.clone(), &templates, Default::default(), 0)
            .unwrap(),
        "flight-test".into(),
    );
    let mut session = Session::new(
        Default::default(),
        schema,
        RoleSpawnpoints::new(&[], &Default::default(), &mut rand::thread_rng()),
        Waypoints::from_net_ids(Vec::new()),
        None,
        20,
    );
    session.register_facility_object(
        id,
        template,
        [0.0; 3],
        template.local_rotation,
        None,
        &mut world,
    );
    session.trigger_wave_animation(Wave::Ntf, &mut world, &mut server, 42.25);
    session.trigger_wave_animation(Wave::NtfMini, &mut world, &mut server, 55.0);
    session.trigger_wave_animation(Wave::Chaos, &mut world, &mut server, 56.0);
    let state = world.get(id).unwrap().components[index].state();
    assert_eq!(state.sync_vars.get(field), 42.25_f64.to_le_bytes());
    let settings = &template.behaviours[index].settings;
    let deadline = 42.25
        + settings["arrival_duration"].as_f64().unwrap()
        + settings["_serverAutoReturnTime"].as_f64().unwrap();
    session.update(&players, &mut world, &mut server, &[], deadline);
    let state = world.get(id).unwrap().components[index].state();
    assert_eq!(state.sync_vars.get(field), 42.25_f64.to_le_bytes());
    let now = deadline + 1.0 / 120.0;
    session.update(&players, &mut world, &mut server, &[], now);
    let state = world.get(id).unwrap().components[index].state();
    assert_eq!(state.sync_vars.get(field), (-now).to_le_bytes());
}
