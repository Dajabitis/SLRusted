//! Public owner-thread scene API through real CLR + Rust Session, without sockets.
use super::*;
use sl_plugin_api::damage_patch::DamageArguments;

#[test]
#[ignore = "run slforge/tests/run-scene.ps1 with the .NET 10 nethost"]
fn scene_owner_round_trip() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let (mut f, original) = Harness::with_map_options(true);
    {
        let ctx = f.runtime.service_ctx.as_ref().unwrap().borrow();
        assert!(
            ctx.app.contracts().iter().any(|contract| {
                contract.service_id == "slforge.scene.lifecycle" && contract.version == 1
            }),
            "SceneModule is not linked in production Hybrid"
        );
    }
    let observer_is_live = |f: &mut Harness| {
        assert_eq!(f.read("scene-observer/observer.log"), "enabled\n");
        assert_eq!(
            f.command(Sender::Console, "scene-observer-check"),
            "Observer scene intact."
        );
    };
    let patch_is_live_once = |f: &mut Harness| {
        let patches = f
            .server
            .plugin_events()
            .active_damage_patches()
            .expect("scene owner patch registered through the production bridge");
        assert_eq!(
            patches.evaluate(DamageArguments {
                amount: 1.0,
                multiplier: 1.0,
            }),
            3.0,
            "exactly one live managed prefix"
        );
        assert_eq!(patches.rejected(), 0, "a stale patch was invoked");
    };
    observer_is_live(&mut f); // The linked provider was available in OnEnabled.
    patch_is_live_once(&mut f);
    f.drain();
    let log = |f: &Harness| f.read("scene-probe/scene.log");
    assert_eq!(log(&f), "verified\n");
    let ember_log = |f: &Harness| f.read("scene-probe/sticky-ember.log");
    assert_eq!(ember_log(&f), "expired\n");
    let retained_ids = f.session.admin_toy_ids();
    let [retained_ember] = retained_ids.as_slice() else {
        panic!("one new ember must be present for early retirement");
    };
    let retained_ember = *retained_ember;
    let (position, _, scale) = f
        .session
        .admin_toy_world_pose(retained_ember, &f.world)
        .unwrap();
    assert_eq!(scale, [0.2; 3]);
    assert!(
        f.session
            .physics()
            .unwrap()
            .raycast(
                [position[0] - 1.0, position[1], position[2]],
                [1.0, 0.0, 0.0],
                2.0,
                1,
            )
            .is_none(),
        "visible-only pilot must not acquire a collider"
    );
    let pickups = f.session.pickup_views(&f.world);
    assert_eq!(
        pickups.len(),
        2,
        "probe must leave one extra live medical pickup"
    );
    assert!(pickups.iter().any(|p| p.net_id == original));

    let timer = "scene-probe/timer.log";
    let queue_timer = |f: &mut Harness| {
        assert_eq!(
            f.command(Sender::Console, "scene-probe-queue-timer"),
            "Scene timer queued."
        );
        assert!(
            f.runtime.has_pending_work(),
            "timer is not waiting for owner delivery"
        );
    };
    queue_timer(&mut f);
    assert!(!f.root.join("data").join(timer).exists());
    f.drain();
    assert_eq!(f.read(timer), "delivered\n");

    // Retire while the old timer is still in its owner queue.
    queue_timer(&mut f);
    f.host("slforge reload scene-probe");
    f.drain();
    assert_eq!(log(&f), "verified\nretired\nverified\n");
    assert_eq!(ember_log(&f), "expired\nexpired\n");
    assert!(
        f.world.get(retained_ember).is_none(),
        "reload retained the old ember"
    );
    assert!(
        f.session.admin_toy_ids().is_empty(),
        "old scene recreated an ember"
    );
    observer_is_live(&mut f); // The same old handle resolves after another owner reloads.
    patch_is_live_once(&mut f); // The same patch ID now belongs only to the new generation.
    assert_eq!(f.read(timer), "delivered\n", "a retired timer fired");
    queue_timer(&mut f);
    f.drain();
    assert_eq!(f.read(timer), "delivered\ndelivered\n");
    let pickups = f.session.pickup_views(&f.world);
    assert_eq!(
        pickups.len(),
        1,
        "reload must retire exactly the old component resource"
    );
    assert_eq!(pickups[0].net_id, original);
    f.server
        .plugin_events()
        .dispatch(&mut sl_plugin_api::RoundRestarted);
    f.drain();
    assert_eq!(log(&f), "verified\nretired\nverified\nrestart\n");
    f.host("slforge unload scene-probe");
    assert_eq!(log(&f), "verified\nretired\nverified\nrestart\nretired\n");
    assert_eq!(f.session.pickup_views(&f.world).len(), 1);
    assert!(
        f.server.plugin_events().active_damage_patches().is_none(),
        "the retired scene generation left a live damage patch"
    );
    // RoundRestarted invalidates all scene epochs, not the unrelated plugin itself.
    assert_eq!(f.read("scene-observer/observer.log"), "enabled\n");
    assert_eq!(
        f.command(Sender::Console, "scene-observer-after-restart"),
        "Observer created a fresh scene."
    );
    f.runtime.shutdown();
    assert!(f.runtime.shutdown);
    println!("SLFORGE_SCENE_REAL_OWNER_VERIFIED=1");
    println!("SLFORGE_LINKED_DAMAGE_SCENE_VERIFIED=1");
    println!("SLFORGE_STICKY_EMBER_PILOT_VERIFIED=1");
}
