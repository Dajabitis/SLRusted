use super::*;
use sl_plugin_api::{
    PluginCommandAttempt, StickyCommandClaim, StickyCommandError, StickyCommandOffer,
};
use std::sync::Mutex;

#[test]
#[ignore = "requires pinned extracted gameplay assets; real native command ingress"]
fn sticky_commands_use_native_permissions_and_never_fall_through_after_claim() {
    let root = std::path::PathBuf::from(
        std::env::var_os("SLRUSTED_TEST_DATA").expect("explicit pinned SLRUSTED_TEST_DATA"),
    );
    let mut f = fixture_at(true, &root).expect("required extracted gameplay fixture");
    let lease = Arc::new(());
    let audit = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&audit);
    f.server
        .plugin_events()
        .subscribe_sticky_command(Arc::downgrade(&lease), move |query| {
            let (key, permission) = match query.name.as_str() {
                "sticky-items" => ("items", Some("GivingItems")),
                "sticky-custom" => ("custom", Some("fixture.StickyPermission")),
                "sticky-empty" => ("empty", Some("")),
                "sticky-retired" => ("retired", Some("GivingItems")),
                _ => return StickyCommandOffer::Unclaimed,
            };
            assert!(query.permission_query);
            assert!(query.connection_id.is_some());
            assert_ne!(query.player_incarnation, 0);
            let log = Arc::clone(&log);
            StickyCommandOffer::Claimed(StickyCommandClaim::new(
                permission.map(str::to_owned),
                move |allowed| {
                    log.lock().unwrap().push((key, allowed));
                    if key == "retired" && allowed {
                        return Err(StickyCommandError::StaleClaim);
                    }
                    Ok("sticky allowed".into())
                },
            ))
        })
        .unwrap();

    let fallback = Arc::new(Mutex::new(Vec::new()));
    let lower = Arc::clone(&fallback);
    f.server
        .plugin_events()
        .subscribe::<PluginCommandAttempt>(move |event| {
            if event.name.starts_with("sticky-") {
                lower.lock().unwrap().push(event.permission_query);
                event.handled = true;
                event.response = (!event.permission_query).then(|| "legacy allowed".into());
            }
        })
        .unwrap();

    let denied = "You do not have permission to execute this command.";
    assert_eq!(
        f.run(&Sender::Player(2), "sticky-items no", 3.0).as_deref(),
        Some(denied)
    );
    assert_eq!(
        f.run(&Sender::Player(1), "sticky-items yes", 3.1)
            .as_deref(),
        Some("sticky allowed")
    );
    assert_eq!(
        f.run(&Sender::Player(1), "sticky-custom no", 3.2)
            .as_deref(),
        Some(denied)
    );
    let custom_bit = f
        .data
        .permissions
        .permissions()
        .iter()
        .find(|(name, _)| name == "fixture.StickyPermission")
        .unwrap()
        .1;
    assert_ne!(custom_bit, 0);
    f.roles.get_mut(1).unwrap().permissions |= custom_bit;
    assert_eq!(
        f.run(&Sender::Player(1), "sticky-custom yes", 3.3)
            .as_deref(),
        Some("sticky allowed")
    );
    assert_eq!(
        f.run(&Sender::Player(1), "sticky-empty no", 3.4).as_deref(),
        Some(denied)
    );
    assert_eq!(
        f.run(&Sender::Player(1), "sticky-retired late", 3.5)
            .as_deref(),
        Some("Plugin command is unavailable.")
    );
    assert!(
        fallback.lock().unwrap().is_empty(),
        "a sticky claim was routed to a lower handler"
    );
    assert_eq!(
        *audit.lock().unwrap(),
        [
            ("items", false),
            ("items", true),
            ("custom", false),
            ("custom", true),
            ("empty", false),
            ("retired", true),
        ]
    );

    // A genuinely new invocation after the scoped registration retires may
    // use the ordinary first-claim route; this is not fallback for old authority.
    drop(lease);
    assert_eq!(
        f.run(&Sender::Player(2), "sticky-items new", 3.6)
            .as_deref(),
        Some("legacy allowed")
    );
    assert_eq!(*fallback.lock().unwrap(), [true, false]);
    println!(
        "PASS native sticky command: built-in grants, custom grants, malformed policy and stale claim"
    );
}
