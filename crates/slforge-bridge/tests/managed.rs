use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::json;
use sl_plugin_api::{
    BeforeDamage, Cancellable, EventBus, PlayerAdded, PlayerJoined, PlayerLeaving,
};
use slforge_bridge::{Bridge, attach};

#[test]
fn managed_lifecycle_events_reload_and_timeout_are_bounded() {
    let (Some(host), Some(plugin), Some(log)) = (
        std::env::var_os("SLFORGE_TEST_HOST"),
        std::env::var_os("SLFORGE_TEST_PLUGIN"),
        std::env::var_os("SLFORGE_TEST_LOG"),
    ) else {
        eprintln!(
            "skipped: build the host and fixture and set SLFORGE_TEST_HOST, SLFORGE_TEST_PLUGIN, SLFORGE_TEST_LOG"
        );
        return;
    };
    let plugin = PathBuf::from(plugin);
    let log = PathBuf::from(log);
    std::fs::write(&log, "").unwrap();
    let bridge = Bridge::start(
        &PathBuf::from(host),
        Duration::from_millis(500),
        // Loading the .NET runtime can take longer under concurrent workspace builds.
        Duration::from_secs(30),
    )
    .unwrap();
    let bridge = Arc::new(Mutex::new(bridge));
    bridge
        .lock()
        .unwrap()
        .lifecycle(json!({"command":"load", "directory":plugin}))
        .unwrap();
    assert!(
        bridge
            .lock()
            .unwrap()
            .lifecycle(json!({"command":"load", "directory":plugin}))
            .is_err()
    );
    assert!(
        bridge
            .lock()
            .unwrap()
            .lifecycle(json!({"command":"list"}))
            .is_ok()
    );
    let mut bus = EventBus::default();
    attach(&mut bus, &bridge).unwrap();
    {
        let _busy = bridge.lock().unwrap();
        let start = Instant::now();
        let mut event = BeforeDamage::new(7, None, 10.0);
        bus.dispatch(&mut event);
        assert_eq!(event.damage(), 10.0);
        assert!(start.elapsed() < Duration::from_millis(250));
    }
    bus.dispatch(&mut PlayerAdded {
        connection_id: 7,
        net_id: 12,
        player_id: 3,
    });
    bus.dispatch(&mut PlayerJoined {
        connection_id: 7,
        net_id: 12,
        player_id: 3,
    });
    let mut modified = BeforeDamage::new(7, None, 10.0);
    bus.dispatch(&mut modified);
    assert_eq!(modified.damage(), 5.0);
    let mut cancelled = BeforeDamage::new(7, None, 20.0);
    bus.dispatch(&mut cancelled);
    assert!(cancelled.is_cancelled());
    let mut invalid = BeforeDamage::new(7, None, 40.0);
    bus.dispatch(&mut invalid);
    assert_eq!(invalid.damage(), 40.0);
    bus.dispatch(&mut PlayerLeaving {
        connection_id: 7,
        net_id: 12,
        player_id: 3,
    });
    bridge
        .lock()
        .unwrap()
        .lifecycle(json!({"command":"reload", "id":"fixture"}))
        .unwrap();
    let start = Instant::now();
    let mut slow = BeforeDamage::new(7, None, 30.0);
    bus.dispatch(&mut slow);
    assert!(start.elapsed() < Duration::from_millis(1200));
    assert_eq!(slow.damage(), 30.0);
    assert!(!slow.is_cancelled());
    // Once the finite slow callback returns, EOF shuts the retired host down without killing it.
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let contents = std::fs::read_to_string(&log).unwrap_or_default();
        if contents.matches("disabled").count() >= 2 {
            assert!(contents.contains("added:7"));
            assert!(contents.contains("joined:7"));
            assert!(contents.contains("leaving:7"));
            break;
        }
        assert!(
            Instant::now() < deadline,
            "host did not disable the plugin after EOF"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}
