//! Installed Named baseline for the stock Mirror open producer; no sockets.
use super::*;
use sl_net::ServerEvent;
use sl_plugin_api::{Cancellable, ConnectionOpened, ConnectionOpening};
use std::io::Write;

#[test]
#[ignore = "isolated, pinned Named host and compiled connection-open witness"]
fn installed_connection_opened_named_control() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let root = PathBuf::from(std::env::var_os("SLFORGE_PUBLIC_API_FIXTURE").unwrap()).canonicalize().unwrap();
    let log = PathBuf::from(std::env::var_os("SLFORGE_CONNECTION_OPENED_LOG").unwrap());
    assert!(log.is_absolute() && !log.exists() && log.parent().unwrap().is_dir());
    let read = || std::fs::read_to_string(&log).unwrap();
    let scope = ManagedScope {
        plugins: root.join("plugins"), dependencies: vec![], configs: root.join("configs"),
        data: root.join("data"), embedded_root: None,
    };
    let settings = SlForgeSettings {
        enabled: true, mode: Default::default(), plugins: scope.plugins.clone(),
        managed_backend: sl_config::slforge::ManagedBackend::Named,
        host: PathBuf::from(std::env::var_os("SLFORGE_GAMEPLAY_HOST").unwrap()).canonicalize().unwrap(),
        nethost: PathBuf::from(std::env::var_os("SLFORGE_NETHOST").unwrap()).canonicalize().unwrap(),
    };
    let mut server = MirrorServer::new(Default::default());
    let mut runtime = Runtime::start(&settings, vec![scope], &mut server).expect("Named");
    assert!(runtime.host.is_some());
    let idle = match std::env::var("SLFORGE_CONNECTION_OPENED_CASE").as_deref() {
        Ok("active") => false,
        Ok("idle") => true,
        _ => panic!("expected active or idle witness"),
    };

    let rows = Arc::new(std::sync::Mutex::new(Vec::new()));
    let recorded = rows.clone();
    let opened = server.plugin_events().subscribe::<ConnectionOpened>(move |v| {
        recorded.lock().unwrap().push(v.connection_id);
    }).unwrap();
    let veto = server.plugin_events().subscribe_with_priority(None, 10, |v: &mut ConnectionOpening| {
        if v.connection_id() == 44 { v.cancel(); }
    }).unwrap();

    let check = |runtime: &Runtime, phase: &str, native: Option<i32>, delivered: usize, delta: u64, stopped: bool| {
        let got = std::mem::take(&mut *rows.lock().unwrap());
        assert_eq!(got, native.into_iter().collect::<Vec<_>>(), "{phase}");
        let mut expected = vec!["enable"];
        for _ in 0..delivered { expected.extend(["typed:41", "virtual:41"]); }
        if stopped { expected.push("disable"); }
        assert_eq!(read().lines().collect::<Vec<_>>(), expected, "{phase}");
        let costs: Vec<_> = runtime.take_cost_snapshot().into_iter()
            .filter(|row| row.operation == "connection_opened").collect();
        assert_eq!(costs.len() as u64, delta, "{phase}");
        if let Some(row) = costs.first() {
            assert_eq!((row.plugin_id.as_str(), row.calls, row.rejections, row.dropped_records),
                ("witness.local.connection-opened", delta, 0, 0));
        }
        let trace = native.map(|id| id.to_string()).unwrap_or_default();
        println!("CONNECTION_OPENED_PHASE {phase};{trace};{delta}");
    };

    let one = usize::from(!idle);
    let admitted_before_poll = |server: &MirrorServer, conn| {
        assert!(server.has_connection(conn));
        assert!(!server.is_ready(conn));
    };
    let poll_connected = |server: &mut MirrorServer, conn| {
        assert_eq!(server.poll_event(), Some(ServerEvent::Connected(conn)));
        assert!(server.poll_event().is_none()); // No implicit Ready/AddPlayer or duplicate Connected.
    };
    let refuse = |server: &mut MirrorServer, conn, now| {
        server.on_connected(conn, now);
        assert_eq!(server.poll_disconnect(), Some((conn, None)));
        assert!(server.poll_disconnect().is_none() && server.poll_event().is_none());
    };

    server.set_live_config(60, 16);
    refuse(&mut server, 0, 0.1);
    assert!(!server.has_connection(0));
    check(&runtime, "zero", None, 0, 0, false);

    server.on_connected(41, 0.2);
    admitted_before_poll(&server, 41);
    check(&runtime, "first-open", Some(41), one, one as u64, false);
    poll_connected(&mut server, 41);
    refuse(&mut server, 41, 0.3);
    admitted_before_poll(&server, 41);
    check(&runtime, "duplicate", None, one, 0, false);

    server.set_live_config(60, 1);
    refuse(&mut server, 45, 0.4);
    assert!(!server.has_connection(45));
    check(&runtime, "capacity", None, one, 0, false);
    server.set_live_config(60, 16);

    refuse(&mut server, 44, 0.5);
    assert!(!server.has_connection(44));
    check(&runtime, "veto", None, one, 0, false);
    server.on_disconnected(41);
    assert!(!server.has_connection(41));
    assert_eq!(server.poll_event(), Some(ServerEvent::Disconnected(41)));
    check(&runtime, "close", None, one, 0, false);

    server.on_connected(41, 0.6);
    admitted_before_poll(&server, 41);
    check(&runtime, "reuse-open", Some(41), 2 * one, one as u64, false);
    poll_connected(&mut server, 41);

    runtime.shutdown_with_bus(server.plugin_events());
    assert!(!RUNTIME_ACTIVE.load(Ordering::Acquire));
    TOKENS.with(|tokens| assert!(tokens.borrow().is_empty()));
    server.on_connected(46, 0.7);
    admitted_before_poll(&server, 46);
    check(&runtime, "post-stop-open", Some(46), 2 * one, 0, true);
    poll_connected(&mut server, 46);
    for id in [veto, opened] { assert!(server.plugin_events().unsubscribe(id)); }
    std::io::stdout().flush().unwrap();
    println!("CONNECTION_OPENED_NAMED_PASS case={}", if idle { "idle" } else { "active" });
}
