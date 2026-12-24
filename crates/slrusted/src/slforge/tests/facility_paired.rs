//! Paired managed witness reusing the actual stock Session fixture (no callback injection).
use super::*;

#[path = "../../../../sl-game/tests/elevators.rs"]
mod elevator_fixture;
#[path = "../../../../sl-game/tests/lockers.rs"]
mod locker_fixture;

#[test]
#[ignore = "requires pinned stock assets and exact named/greenfield products; one process per case"]
fn real_stock_elevator_and_locker_managed_pair() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let fixture = std::env::var("SLFORGE_FACILITY_FIXTURE").expect("elevator or locker");
    let case = std::env::var("SLFORGE_FACILITY_CASE").expect("named, green or green-off");
    let delivers = match case.as_str() {
        "green" => true,
        "green-off" => false,
        _ => panic!("unexpected case: {case}"),
    };
    assert_eq!(
        std::env::var("SLFORGE_PRIVATE_FACILITY_COHORT")
            .ok()
            .as_deref(),
        (case == "green").then_some("1")
    );
    let path = |key| PathBuf::from(std::env::var_os(key).expect(key));
    assert!(path("SLRUSTED_FACILITY_ROUTE_TEST_DATA").is_dir());
    let log = path("SLFORGE_FACILITY_PAIR_LOG");
    assert!(log.is_absolute() && !log.exists() && log.parent().unwrap().is_dir());
    let root = path("SLFORGE_PUBLIC_API_FIXTURE").canonicalize().unwrap();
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
        host: path("SLFORGE_GAMEPLAY_HOST").canonicalize().unwrap(),
        nethost: path("SLFORGE_NETHOST").canonicalize().unwrap(),
        plugins: scope.plugins.clone(),
    };
    let mut runtime = None;
    let mut rows = Vec::<String>::new();
    let mut calls = 0;
    let mut observe = |server: &mut MirrorServer, phase: &str, payload: Option<(String, &str)>| {
        let start = rows.len();
        match phase {
            "start" => {
                let run_scope = ManagedScope {
                    plugins: scope.plugins.clone(),
                    dependencies: vec![],
                    configs: scope.configs.clone(),
                    data: scope.data.clone(),
                    embedded_root: None,
                };
                let active =
                    Runtime::start(&settings, vec![run_scope], server).expect("actual backend");
                assert!(active.greenfield.is_some());
                let _ = active.take_cost_snapshot();
                runtime = Some(active);
                rows.push("enable".into());
            }
            "stop" => {
                let mut active = runtime.take().unwrap();
                active.shutdown_with_bus(server.plugin_events());
                assert!(active.shutdown && active.greenfield.is_none());
                rows.push("disable".into());
            }
            _ => {
                let wanted = payload.as_ref().filter(|_| delivers);
                if let Some((payload, _)) = wanted {
                    rows.push(format!("typed;{payload}"));
                    calls += 1;
                }
                let costs: Vec<_> = runtime
                    .as_ref()
                    .unwrap()
                    .take_cost_snapshot()
                    .into_iter()
                    .filter(|row| {
                        matches!(row.operation.as_str(), "elevator_used" | "locker_toggled")
                    })
                    .collect();
                if let Some((_, operation)) = wanted {
                    assert_eq!(costs.len(), 1);
                    assert_eq!(costs[0].plugin_id, "witness.local.ordinary-door-route");
                    assert_eq!(costs[0].operation, *operation);
                    assert_eq!(
                        (
                            costs[0].calls,
                            costs[0].rejections,
                            costs[0].dropped_records
                        ),
                        (1, 0, 0)
                    );
                } else {
                    assert!(costs.is_empty());
                }
            }
        }
        let text = std::fs::read_to_string(&log).unwrap();
        assert_eq!(
            text.lines().collect::<Vec<_>>(),
            rows.iter().map(String::as_str).collect::<Vec<_>>(),
            "{phase}"
        );
        if phase != "repeat" {
            println!(
                "FACILITY_PAIRED_STEP phase={phase} managed_rows={}",
                rows.len() - start
            );
        }
    };
    let native_count = match fixture.as_str() {
        "elevator" => {
            elevator_fixture::observe_elevator_routes(|server, phase, event| {
                observe(
                    server,
                    phase,
                    event.map(|v| {
                        (
                            format!(
                                "27;{};{};{};{};{};{}",
                                v.elevator_net_id,
                                v.collider_id,
                                v.connection_id,
                                v.net_id,
                                v.player_id,
                                v.player_incarnation
                            ),
                            "elevator_used",
                        )
                    }),
                )
            });
            3
        }
        "locker" => {
            locker_fixture::observe_locker_route(true, |server, phase, event| {
                observe(
                    server,
                    phase,
                    event.map(|v| {
                        (
                            format!(
                                "28;{};{};{};{};{};{};{};{}",
                                v.locker_net_id,
                                v.chamber,
                                v.collider_id,
                                i32::from(v.opened),
                                v.connection_id,
                                v.net_id,
                                v.player_id,
                                v.player_incarnation
                            ),
                            "locker_toggled",
                        )
                    }),
                )
            });
            1
        }
        _ => panic!("unknown facility fixture: {fixture}"),
    };
    assert!(runtime.is_none());
    assert_eq!(calls, if delivers { native_count } else { 0 });
    println!(
        "FACILITY_PAIRED_RESULT fixture={fixture} backend={case} native={native_count} typed={calls} costs={calls}"
    );
}
