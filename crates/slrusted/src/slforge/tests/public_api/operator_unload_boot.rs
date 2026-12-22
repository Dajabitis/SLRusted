//! Installed Rust -> Greenfield Loader lifetime contract. Reuses the ordinary SDK2 witness.
use super::*;
use std::rc::Rc;

const WITNESS: &str = "witness.local.round-post";
const REQUEST: &str = "slforge unload witness.local.round-post";

#[test]
#[ignore = "requires installed full Greenfield, CarriedItemsWitness and PB1 fixtures"]
fn installed_greenfield_carried_inventory_and_operator_load() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let trace = round_witness_trace("CarriedItemsWitness");
    let root = PathBuf::from(std::env::var_os("SLFORGE_PUBLIC_API_FIXTURE").unwrap());
    let bundle = root.join("plugins").join(WITNESS);
    let staged = root.join(WITNESS);
    std::fs::rename(&bundle, &staged).unwrap();
    let (mut game, _) = Harness::with_map_options(false);
    std::fs::rename(&staged, &bundle).unwrap();
    let roster = |game: &Harness, id| game.runtime.greenfield.as_ref().unwrap().plugin_roster(id);
    assert!(!roster(&game, None).unwrap().contains(WITNESS));
    game.host("slforge load witness.local.round-post");
    assert!(roster(&game, None).unwrap().contains(WITNESS));
    game.host(REQUEST);
    assert!(!roster(&game, None).unwrap().contains(WITNESS));
    assert!(roster(&game, Some(WITNESS)).is_err());
    assert!(
        game.runtime
            .command("slforge load witness.local.round-post")
    );
    assert!(!roster(&game, None).unwrap().contains(WITNESS));
    game.host("slforge load witness.local.round-post");
    assert!(
        roster(&game, Some(WITNESS))
            .unwrap()
            .contains("generation=2")
    );
    game.connect();
    game.session.set_role(
        PLAYER,
        role::CLASS_D,
        &game.players,
        &mut game.world,
        &mut game.server,
        game.now,
        &mut rand::thread_rng(),
    );
    game.drain();
    assert_eq!(
        std::fs::read_to_string(&trace).unwrap(),
        "enable\ndisable\nenable\ninventory-verified\n"
    );
    game.host(REQUEST);
}

#[test]
#[ignore = "requires installed Greenfield, RoundPostWitness and PB1 fixtures"]
fn installed_greenfield_local_unload_needs_publication_and_retires_once() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let case = "current";
    let trace = round_witness_trace("RoundPostWitness");
    let seen = |expected: &str| assert_eq!(std::fs::read_to_string(&trace).unwrap(), expected);

    let (mut game, _) = Harness::with_map_options(false);
    assert!(game.runtime.greenfield.is_some());
    seen("enable\n");

    println!("OPERATOR_UNLOAD_PHASE case={case} general");
    assert!(
        game.runtime.command(REQUEST),
        "generic parser should claim the SLForge namespace"
    );
    seen("enable\n");

    println!("OPERATOR_UNLOAD_PHASE case={case} unpublished");
    let api = Rc::clone(
        game.runtime
            .game_api
            .as_ref()
            .expect("actual owner Game API"),
    );
    let busy = api.borrow(); // Existing RefCell gate refuses mutable publication, no scope spoof.
    game.host(REQUEST);
    drop(busy);
    drop(api);
    seen("enable\n");

    println!("OPERATOR_UNLOAD_PHASE case={case} malformed");
    game.host("slforge unload witness.local.round-post extra");
    seen("enable\n");

    println!("OPERATOR_UNLOAD_PHASE case={case} wrong-case-id");
    game.host("slforge unload WITNESS.LOCAL.ROUND-POST");
    seen("enable\n");
    println!("OPERATOR_UNLOAD_PHASE case={case} published");
    game.host(REQUEST);
    seen("enable\ndisable\n");
    game.host(REQUEST);
    seen("enable\ndisable\n");
    assert!(
        game.runtime.greenfield.is_some(),
        "one plugin command must neither retire the Host nor fall back"
    );
    println!("OPERATOR_UNLOAD_PHASE case={case} stop");
    game.runtime.shutdown_with_bus(game.server.plugin_events());
    assert!(game.runtime.shutdown && game.runtime.greenfield.is_none());
    seen("enable\ndisable\n");
    println!("OPERATOR_UNLOAD_INSTALLED_PASS case={case}");
}

fn round_witness_trace(entry: &str) -> PathBuf {
    let root = PathBuf::from(std::env::var_os("SLFORGE_PUBLIC_API_FIXTURE").expect("fixture root"))
        .canonicalize()
        .unwrap();
    let mut bundles = std::fs::read_dir(root.join("plugins")).unwrap();
    let bundle = bundles
        .next()
        .expect("only RoundPostWitness package")
        .unwrap();
    assert_eq!(bundle.file_name().to_str(), Some(WITNESS));
    assert!(bundle.file_type().unwrap().is_dir() && bundles.next().is_none());
    let staged = std::fs::read_to_string(bundle.path().join("plugin.json"))
        .expect("pinned RoundPost sidecar");
    let expected = format!(
        r#"{{"id":"witness.local.round-post","entryAssembly":"RoundPostWitness.dll","entryType":"{entry}","apiVersion":2,"dependencies":[]}}"#,
    );
    assert_eq!(staged.trim_end_matches(['\r', '\n']), expected);
    assert!(bundle.path().join("RoundPostWitness.dll").is_file());
    let trace =
        PathBuf::from(std::env::var_os("SLFORGE_ROUND_POST_LOG").expect("witness lifecycle trace"));
    assert!(trace.is_absolute() && !trace.exists() && trace.parent().unwrap().is_dir());
    trace
}

#[test]
#[ignore = "requires installed Rust + Greenfield, exact SDK2 RoundPostWitness and fresh private PB1 fixtures"]
fn installed_greenfield_local_reload_preserves_scope_and_replaces_the_generation_once() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let trace = round_witness_trace("RoundPostWitness");
    let seen = |expected: &str| assert_eq!(std::fs::read_to_string(&trace).unwrap(), expected);
    let request = "slforge reload witness.local.round-post";
    let (mut game, _) = Harness::with_map_options(false);
    assert!(game.runtime.greenfield.is_some());
    seen("enable\n");

    println!("OPERATOR_RELOAD_PHASE general");
    assert!(game.runtime.command(request));
    seen("enable\n");

    println!("OPERATOR_RELOAD_PHASE unpublished");
    let api = Rc::clone(game.runtime.game_api.as_ref().unwrap());
    let busy = api.borrow();
    game.host(request);
    drop(busy);
    drop(api);
    seen("enable\n");

    println!("OPERATOR_RELOAD_PHASE absent");
    game.host("slforge reload WITNESS.LOCAL.ROUND-POST");
    seen("enable\n");

    println!("OPERATOR_RELOAD_PHASE published");
    game.host(request);
    assert!(game.runtime.greenfield.is_some());
    seen("enable\ndisable\nenable\n");
    println!("OPERATOR_RELOAD_PHASE stop");
    game.runtime.shutdown_with_bus(game.server.plugin_events());
    assert!(game.runtime.shutdown && game.runtime.greenfield.is_none());
    seen("enable\ndisable\nenable\ndisable\n");
    println!("OPERATOR_RELOAD_INSTALLED_PASS");
}

#[test]
#[ignore = "requires installed Greenfield, CapabilityRetirementWitness and PB1 fixtures"]
fn installed_greenfield_services_and_pickup_retire_with_generation() {
    use sl_plugin_api::{
        damage_patch::DamageArguments,
        medkit_activation::{MedkitActivation, MedkitDecision},
        medkit_start_admission::{MedkitStartAdmission, MedkitStartDecision},
    };

    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let trace = round_witness_trace("CapabilityRetirementWitness");
    let (mut game, original) = Harness::with_map_options(false);
    let read_trace = || std::fs::read_to_string(&trace).unwrap();
    assert_eq!(read_trace(), "enable\nnative-service;0\n");
    let mut previous = None;
    for generation in 0..2 {
        let bus = game.server.plugin_events();
        let damage = bus
            .active_damage_patches()
            .expect("damage policy registered");
        assert_eq!(
            damage.evaluate(DamageArguments {
                amount: 10.0,
                multiplier: 1.0
            }),
            20.0
        );
        let medkit = bus
            .active_medkit_policy()
            .expect("medkit activation policy registered");
        assert_eq!(
            medkit.evaluate(MedkitActivation {
                connection_id: PLAYER,
                player_incarnation: 1,
                serial: 1,
                vanilla_instant_heal: 50.0,
                vanilla_cleanses: true,
            }),
            MedkitDecision::SuppressVanillaPayload
        );
        let gate = bus
            .active_medkit_start_policy()
            .expect("medkit start policy registered");
        assert_eq!(
            gate.evaluate(MedkitStartAdmission {
                connection_id: PLAYER,
                player_incarnation: 1,
                serial: 1,
                bleeding_intensity: 3,
            }),
            MedkitStartDecision::DenyStart
        );
        game.runtime.drain_owner_work_in_command_phase(
            &mut game.session,
            &mut game.world,
            &mut game.doors,
            &mut game.server,
            &game.players,
            game.now,
        );
        let contents = read_trace();
        assert_eq!(
            contents
                .lines()
                .filter(|line| *line == "managed-service")
                .count(),
            generation + 1
        );
        let pickup: u32 = contents
            .lines()
            .filter_map(|line| line.strip_prefix("pickup;"))
            .next_back()
            .expect("plugin did not spawn a pickup")
            .parse()
            .unwrap();
        assert_ne!(pickup, original);
        assert_ne!(Some(pickup), previous);
        assert!(game.world.get(pickup).is_some());
        if generation == 0 {
            game.host("slforge reload witness.local.round-post");
        } else {
            game.runtime.shutdown_with_game_api(
                &mut game.session,
                &mut game.world,
                &mut game.doors,
                &mut game.server,
                &game.players,
                game.now,
            );
            assert!(game.runtime.shutdown);
        }
        assert!(game.world.get(pickup).is_none());
        assert!(game.world.get(original).is_some());
        previous = Some(pickup);
    }
    let result = read_trace();
    let shutdowns: Vec<_> = result
        .lines()
        .filter(|line| ["scene-destroyed", "disable"].contains(line))
        .collect();
    assert_eq!(
        shutdowns,
        ["scene-destroyed", "disable", "scene-destroyed", "disable"]
    );
    let bus = game.server.plugin_events();
    assert!(bus.active_damage_patches().is_none());
    assert!(bus.active_medkit_policy().is_none());
    assert!(bus.active_medkit_start_policy().is_none());
}
