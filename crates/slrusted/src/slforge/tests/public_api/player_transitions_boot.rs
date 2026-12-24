use super::*;

const FLAG: &str = "SLFORGE_PRIVATE_PLAYER_TRANSITIONS";

pub(super) fn case_delivers(case: &str) -> bool {
    assert!(
        matches!(case, "green" | "green-idle" | "green-off"),
        "unknown installed case {case}"
    );
    case == "green"
}

#[test]
#[ignore = "requires pinned pre-480 SDK 2 Host.Game and an exact witness"]
fn old_player_transitions_offer_is_refused() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    assert_eq!(std::env::var(FLAG).ok().as_deref(), Some("1"));
    let path = |name| PathBuf::from(std::env::var_os(name).expect(name));
    let log = path("SLFORGE_PLAYER_ESCAPED_NAMED_LOG");
    assert!(log.is_absolute() && log.parent().unwrap().is_dir() && !log.exists());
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
        plugins: scope.plugins.clone(),

        host: path("SLFORGE_GAMEPLAY_HOST").canonicalize().unwrap(),
        nethost: path("SLFORGE_NETHOST").canonicalize().unwrap(),
    };
    let mut server = MirrorServer::new(Default::default());
    assert!(Runtime::start(&settings, vec![scope], &mut server).is_none());
    assert_eq!(std::fs::read_to_string(log).unwrap(), "enable\ndisable\n");
    // External scorer must also require the exact unsupported diagnostic and
    // shutdown acknowledgement; code/load/bootstrap failures are not a pass.
    println!("PLAYER_TRANSITIONS_OLD_REFUSED_AND_RETIRED");
}
