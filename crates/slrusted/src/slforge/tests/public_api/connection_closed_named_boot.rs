//! Installed Named baseline for the stock Mirror close producer; no sockets.
use super::*;
use sl_net::ServerEvent;
use sl_plugin_api::{Cancellable, ConnectionClosed, ConnectionOpened, ConnectionOpening};
use std::io::Write;

pub(super) fn start_connection_state_control(
    server: &mut MirrorServer,
    log: &Path,
) -> (String, Option<Runtime>) {
    let backend = std::env::var("SLFORGE_CONNECTION_STATE_BACKEND").unwrap_or_else(|_| "named".into());
    let requested = matches!(backend.as_str(), "green" | "old-requested");
    assert!(matches!(backend.as_str(), "named" | "green" | "off" | "old-off" | "old-requested"));
    assert_eq!(std::env::var("SLFORGE_PRIVATE_CONNECTION_STATE_POST").ok().as_deref(), requested.then_some("1"));
    let root = PathBuf::from(std::env::var_os("SLFORGE_PUBLIC_API_FIXTURE").unwrap()).canonicalize().unwrap();
    let scope = ManagedScope {
        plugins: root.join("plugins"), dependencies: vec![], configs: root.join("configs"),
        data: root.join("data"), embedded_root: None,
    };
    let settings = SlForgeSettings {
        enabled: true, mode: Default::default(), plugins: scope.plugins.clone(),
        managed_backend: if backend == "named" { sl_config::slforge::ManagedBackend::Named }
            else { sl_config::slforge::ManagedBackend::Greenfield },
        host: PathBuf::from(std::env::var_os("SLFORGE_GAMEPLAY_HOST").unwrap()).canonicalize().unwrap(),
        nethost: PathBuf::from(std::env::var_os("SLFORGE_NETHOST").unwrap()).canonicalize().unwrap(),
    };
    let runtime = Runtime::start(&settings, vec![scope], server);
    if backend == "old-requested" {
        assert!(runtime.is_none());
        assert_eq!(std::fs::read_to_string(log).unwrap().lines().collect::<Vec<_>>(), ["enable", "disable"]);
        assert!(!RUNTIME_ACTIVE.load(Ordering::Acquire));
        TOKENS.with(|tokens| assert!(tokens.borrow().is_empty()));
    } else {
        assert_eq!(runtime.as_ref().expect("installed runtime").host.is_some(), backend == "named");
    }
    (backend, runtime)
}

#[test]
#[ignore = "isolated, pinned managed host and compiled connection-close witness"]
fn installed_connection_closed_named_control() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let log = PathBuf::from(std::env::var_os("SLFORGE_CONNECTION_CLOSED_LOG").unwrap());
    assert!(log.is_absolute() && !log.exists() && log.parent().unwrap().is_dir());
    let read = || std::fs::read_to_string(&log).unwrap();
    let mut server = MirrorServer::new(Default::default());
    let (backend, runtime) = start_connection_state_control(&mut server, &log);
    let Some(mut runtime) = runtime else {
        println!("CONNECTION_CLOSED_OLD_REFUSED_AND_RETIRED");
        return;
    };
    let witness_idle = match std::env::var("SLFORGE_CONNECTION_CLOSED_CASE").as_deref() {
        Ok("active") => false,
        Ok("idle") => true,
        _ => panic!("expected active or idle witness"),
    };

    let idle = witness_idle || matches!(backend.as_str(), "off" | "old-off");

    let rows = Arc::new(std::sync::Mutex::new(Vec::new()));
    let bus = server.plugin_events();
    let open_rows = rows.clone();
    let opened = bus.subscribe::<ConnectionOpened>(move |v| open_rows.lock().unwrap().push(("open", v.connection_id))).unwrap();
    let close_rows = rows.clone();
    let closed = bus.subscribe::<ConnectionClosed>(move |v| close_rows.lock().unwrap().push(("close", v.connection_id))).unwrap();
    let veto = bus.subscribe_with_priority(None, 10, |v: &mut ConnectionOpening| {
        if v.connection_id() == 44 { v.cancel(); }
    }).unwrap();

    let check = |runtime: &Runtime, phase: &str, native: &[(&str, i32)], delivered: usize, stopped: bool| {
        assert_eq!(std::mem::take(&mut *rows.lock().unwrap()).as_slice(), native, "{phase}");
        let mut expected = vec!["enable"];
        for _ in 0..delivered { expected.extend(["typed:41", "virtual:41"]); }
        if stopped { expected.push("disable"); }
        assert_eq!(read().lines().collect::<Vec<_>>(), expected, "{phase}");
        let costs: Vec<_> = runtime.take_cost_snapshot().into_iter()
            .filter(|row| row.operation == "connection_closed").collect();
        let delta = usize::from(!idle && matches!(phase, "first-close" | "reuse-close"));
        assert_eq!(costs.len(), delta, "{phase}");
        if let Some(row) = costs.first() {
            assert_eq!((row.plugin_id.as_str(), row.calls, row.rejections, row.dropped_records),
                ("witness.local.connection-closed", 1, 0, 0));
        }
        let trace = native.iter().map(|(kind, id)| format!("{kind}:{id}")).collect::<Vec<_>>().join(",");
        println!("CONNECTION_CLOSED_PHASE {phase};{trace};{delta}");
    };

    server.on_connected(41, 0.1);
    assert_eq!(server.poll_event(), Some(ServerEvent::Connected(41)));
    check(&runtime, "first-open", &[("open", 41)], 0, false);

    server.on_connected(44, 0.2); // Native policy refuses before registration.
    assert!(!server.has_connection(44));
    assert_eq!(server.poll_disconnect(), Some((44, None)));
    server.on_connected(41, 0.3); // Repeating admission cannot reopen the live id.
    assert_eq!(server.poll_disconnect(), Some((41, None)));
    server.on_disconnected(44);
    server.on_disconnected(99);
    assert!(server.poll_event().is_none());
    check(&runtime, "refused-and-unknown", &[], 0, false);

    server.disconnect(41);
    server.disconnect(41);
    assert!(server.has_connection(41));
    assert_eq!(server.poll_disconnect(), Some((41, None)));
    assert!(server.poll_disconnect().is_none() && server.poll_event().is_none());
    check(&runtime, "request-only", &[], 0, false);

    server.on_disconnected(41);
    assert!(!server.has_connection(41));
    let one = usize::from(!idle);
    check(&runtime, "first-close", &[("close", 41)], one, false);
    assert_eq!(server.poll_event(), Some(ServerEvent::Disconnected(41)));
    server.on_disconnected(41);
    server.disconnect(41);
    assert!(server.poll_event().is_none() && server.poll_disconnect().is_none());
    check(&runtime, "repeat-close", &[], one, false);

    server.on_connected(41, 0.4);
    assert!(server.has_connection(41));
    assert_eq!(server.poll_event(), Some(ServerEvent::Connected(41)));
    check(&runtime, "reuse-open", &[("open", 41)], one, false);
    server.on_disconnected(41);
    assert!(!server.has_connection(41));
    check(&runtime, "reuse-close", &[("close", 41)], 2 * one, false);
    assert_eq!(server.poll_event(), Some(ServerEvent::Disconnected(41)));
    assert!(server.poll_event().is_none());

    server.on_connected(46, 0.5);
    assert_eq!(server.poll_event(), Some(ServerEvent::Connected(46)));
    check(&runtime, "pre-stop-open", &[("open", 46)], 2 * one, false);
    runtime.shutdown_with_bus(server.plugin_events());
    assert!(!RUNTIME_ACTIVE.load(Ordering::Acquire));
    TOKENS.with(|tokens| assert!(tokens.borrow().is_empty()));
    server.on_disconnected(46);
    assert!(!server.has_connection(46));
    check(&runtime, "post-stop-close", &[("close", 46)], 2 * one, true);
    assert_eq!(server.poll_event(), Some(ServerEvent::Disconnected(46)));
    assert!(server.poll_event().is_none());
    for id in [veto, opened, closed] { assert!(server.plugin_events().unsubscribe(id)); }
    std::io::stdout().flush().unwrap();
    let case = if witness_idle { "idle" } else { "active" };
    if backend == "named" {
        println!("CONNECTION_CLOSED_NAMED_PASS case={case}");
    } else {
        println!("CONNECTION_CLOSED_PASS backend={backend} case={case}");
    }
}
