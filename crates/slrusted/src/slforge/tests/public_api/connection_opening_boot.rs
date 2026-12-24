//! True stock Mirror admission with installed C#; no sockets or manual event dispatch.
use super::*;
use sl_net::ServerEvent;
use sl_plugin_api::{Cancellable, ConnectionOpened, ConnectionOpening};
use std::io::Write;

#[test]
#[ignore = "isolated, exact host and compiled connection-opening probe"]
fn installed_connection_opening_decides_before_registration() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let case = std::env::var("SLFORGE_CONNECTION_OPENING_CASE").expect("arm");
    assert!(matches!(
        case.as_str(),
        "green" | "green-pocket" | "idle" | "fault" | "off"
    ));
    assert_eq!(
        std::env::var("SLFORGE_PRIVATE_POCKET_POST").ok().as_deref(),
        (case == "green-pocket").then_some("1")
    );
    assert_eq!(
        crate::slforge::greenfield::take_connection_opening_injections(),
        0
    );
    let requested = matches!(case.as_str(), "green" | "green-pocket" | "idle" | "fault");
    assert_eq!(
        std::env::var("SLFORGE_PRIVATE_CONNECTION_OPENING")
            .ok()
            .as_deref(),
        requested.then_some("1")
    );
    let root = PathBuf::from(std::env::var_os("SLFORGE_PUBLIC_API_FIXTURE").unwrap())
        .canonicalize()
        .unwrap();
    let log = PathBuf::from(std::env::var_os("SLFORGE_CONNECTION_OPENING_LOG").unwrap());
    assert!(log.is_absolute() && !log.exists() && log.parent().unwrap().is_dir());
    let read = || std::fs::read_to_string(&log).unwrap();
    let scope = ManagedScope {
        plugins: root.join("plugins"),
        dependencies: vec![],
        configs: root.join("configs"),
        data: root.join("data"),
        embedded_root: None,
    };
    let settings = SlForgeSettings {
        dotnet_root: None,
        enabled: true,
        mode: Default::default(),
        plugins: scope.plugins.clone(),

        host: PathBuf::from(std::env::var_os("SLFORGE_GAMEPLAY_HOST").unwrap())
            .canonicalize()
            .unwrap(),
        nethost: PathBuf::from(std::env::var_os("SLFORGE_NETHOST").unwrap())
            .canonicalize()
            .unwrap(),
    };
    let mut server = MirrorServer::new(Default::default());
    let runtime = Runtime::start(&settings, vec![scope], &mut server);
    let mut runtime = runtime.expect("installed managed runtime");
    let offer = runtime
        .greenfield
        .as_ref()
        .and_then(|owner| owner.connection_opening_test_offer());
    assert_eq!(
        offer,
        match case.as_str() {
            "green-pocket" => Some((264, true, true)),
            "green" | "idle" | "fault" => Some((264, true, false)),
            _ => Some((56, false, false)),
        }
    );
    let managed_decides = matches!(case.as_str(), "green" | "green-pocket" | "fault");
    let veto = server
        .plugin_events()
        .subscribe_with_priority(None, 10, |e: &mut ConnectionOpening| {
            if e.connection_id() == 44 {
                e.cancel();
            }
        })
        .unwrap();
    let obs = Arc::new(Mutex::new(Vec::new()));
    let staging = obs.clone();
    let observed = server
        .plugin_events()
        .subscribe_with_priority(None, -10, move |e: &mut ConnectionOpening| {
            staging
                .lock()
                .unwrap()
                .push((e.connection_id(), e.is_cancelled()));
        })
        .unwrap();
    let done = Arc::new(Mutex::new(Vec::new()));
    let recorded = done.clone();
    let completed = server
        .plugin_events()
        .subscribe::<ConnectionOpened>(move |e| {
            recorded.lock().unwrap().push(e.connection_id);
        })
        .unwrap();

    fn attempt(server: &mut MirrorServer, conn: i32, now: f64, allowed: bool, already: bool) {
        server.on_connected(conn, now);
        assert_eq!(
            server.has_connection(conn),
            allowed || already,
            "registration {conn}"
        );
        if allowed {
            assert!(matches!(server.poll_event(), Some(ServerEvent::Connected(id)) if id == conn));
            assert!(server.poll_disconnect().is_none());
        } else {
            assert_eq!(server.poll_disconnect(), Some((conn, None)));
        }
        assert!(server.poll_event().is_none()); // no duplicate Connected
        assert!(server.poll_disconnect().is_none()); // no replayed refusal
    }

    assert_eq!(read().lines().collect::<Vec<_>>(), ["enable"]);
    server.set_live_config(60, 16);
    attempt(&mut server, 0, 0.0, false, false);
    attempt(&mut server, 41, 0.1, true, false);
    attempt(&mut server, 41, 0.2, false, true);
    server.set_live_config(60, 1);
    attempt(&mut server, 45, 0.3, false, false);
    server.set_live_config(60, 16);
    attempt(&mut server, 42, 0.4, !managed_decides, false);
    attempt(&mut server, 42, 0.5, managed_decides, !managed_decides);
    if case == "fault" {
        attempt(&mut server, 43, 0.55, true, false);
    }
    attempt(&mut server, 44, 0.6, false, false);
    let mut expected = vec![(41, false), (42, managed_decides)];
    if managed_decides {
        expected.push((42, false));
    }
    if case == "fault" {
        expected.push((43, false));
    }
    expected.push((44, true));
    assert_eq!(&*obs.lock().unwrap(), &expected);
    assert_eq!(
        &*done.lock().unwrap(),
        if case == "fault" {
            &[41, 42, 43][..]
        } else {
            &[41, 42][..]
        }
    );
    assert_eq!(
        crate::slforge::greenfield::take_connection_opening_injections(),
        if case == "fault" { 2 } else { 0 }
    );
    let costs = runtime
        .take_cost_snapshot()
        .into_iter()
        .filter(|row| row.operation == "connection_opening")
        .collect::<Vec<_>>();
    if managed_decides {
        assert_eq!(costs.len(), 1);
        assert_eq!(
            (
                costs[0].plugin_id.as_str(),
                costs[0].calls,
                costs[0].rejections,
                costs[0].dropped_records
            ),
            (
                "witness.local.connection-opening",
                expected.len() as u64,
                0,
                0
            )
        );
    } else {
        assert!(costs.is_empty());
    }

    let mut trace = vec!["enable".to_owned()];
    if managed_decides {
        trace.extend(
            [
                "typed:41:false",
                "after:41:false",
                "typed:42:false",
                "after:42:true",
                "typed:42:false",
                "after:42:false",
            ]
            .map(str::to_owned),
        );
        if case == "fault" {
            trace.extend(["typed:43:false", "after:43:false"].map(str::to_owned));
        }
        trace.extend(["typed:44:true", "after:44:true"].map(str::to_owned));
    }
    assert_eq!(
        read().lines().collect::<Vec<_>>(),
        trace.iter().map(String::as_str).collect::<Vec<_>>()
    );
    runtime.shutdown_with_bus(server.plugin_events());
    assert!(!RUNTIME_ACTIVE.load(Ordering::Acquire));
    TOKENS.with(|tokens| assert!(tokens.borrow().is_empty()));
    trace.push("disable".to_owned());
    attempt(&mut server, 46, 0.7, true, false);
    assert_eq!(obs.lock().unwrap().last(), Some(&(46, false)));
    assert_eq!(done.lock().unwrap().last(), Some(&46));
    assert!(runtime.take_cost_snapshot().is_empty());
    assert_eq!(
        read().lines().collect::<Vec<_>>(),
        trace.iter().map(String::as_str).collect::<Vec<_>>()
    );
    for id in [veto, observed, completed] {
        assert!(server.plugin_events().unsubscribe(id));
    }
    std::io::stdout().flush().unwrap();
    println!("CONNECTION_OPENING_PASS case={case} crossed-policy={managed_decides}");
}
