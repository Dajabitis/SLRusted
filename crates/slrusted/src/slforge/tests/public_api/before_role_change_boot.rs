//! Installed role-decision acceptance through the real Session, with no synthetic dispatch.
use super::*;
use sl_plugin_api::{BeforeRoleChange, Cancellable, RoleChangeCompleted};

type Observed = (i8, u8, bool);

fn input_path(name: &str) -> PathBuf {
    PathBuf::from(std::env::var_os(name).unwrap_or_else(|| panic!("missing {name}")))
}

fn expected_witness(root: &Path, idle: bool) -> (String, String) {
    const ID: &str = "witness.local.before-role-change";
    const ACTIVE: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../slforge/tests/BeforeRoleChangeWitness/plugin.json"
    ));
    const IDLE: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../slforge/tests/BeforeRoleChangeWitness/plugin-idle.json"
    ));
    let plugins = root.join("plugins");
    let mut entries = std::fs::read_dir(&plugins).expect("exact fixture plugins root");
    let package = entries.next().expect("role witness package").unwrap();
    assert_eq!(package.file_name().to_str(), Some(ID));
    assert!(
        package.file_type().unwrap().is_dir() && entries.next().is_none(),
        "exactly one real witness directory"
    );
    let staged =
        std::fs::read_to_string(package.path().join("plugin.json")).expect("role witness manifest");
    let expected_manifest = if idle { IDLE } else { ACTIVE };
    assert_eq!(
        staged.trim_end_matches(['\r', '\n']),
        expected_manifest.trim_end_matches(['\r', '\n']),
        "wrong staged role witness entry (OFF must load the active subscriber)"
    );
    assert!(
        package.path().join("BeforeRoleChangeWitness.dll").is_file(),
        "missing exact role witness assembly"
    );
    let entry = if idle {
        "IdleBeforeRoleChangeWitness"
    } else {
        "BeforeRoleChangeWitness"
    };
    let mvid = std::env::var("SLFORGE_BEFORE_ROLE_CHANGE_WITNESS_MVID")
        .expect("independently pinned role witness MVID");
    assert!(
        mvid.len() == 36
            && mvid.bytes().enumerate().all(|(i, b)| {
                if matches!(i, 8 | 13 | 18 | 23) {
                    b == b'-'
                } else {
                    b.is_ascii_digit() || matches!(b, b'a'..=b'f')
                }
            })
            && mvid != "00000000-0000-0000-0000-000000000000",
        "expected canonical witness MVID"
    );
    let loaded = format!("{entry};{mvid};2.0.0.0");
    (format!("enable;{loaded}"), format!("disable;{loaded}"))
}

fn assign(f: &mut Harness, requested: i8) -> bool {
    f.session.set_role_with_flags(
        PLAYER,
        requested,
        255,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
        &mut rand::thread_rng(),
    )
}

#[test]
#[ignore = "one process per exact installed product and pinned PB1"]
fn installed_before_role_change_preserves_real_veto_flags_and_death() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let case = std::env::var("SLFORGE_BEFORE_ROLE_CHANGE_CASE").expect("arm");
    assert!(matches!(case.as_str(), "green" | "idle" | "off"));
    let requested = matches!(case.as_str(), "green" | "idle");
    let active = matches!(case.as_str(), "green");
    assert_eq!(
        std::env::var("SLFORGE_PRIVATE_BEFORE_ROLE_CHANGE")
            .ok()
            .as_deref(),
        requested.then_some("1")
    );
    let root = input_path("SLFORGE_PUBLIC_API_FIXTURE")
        .canonicalize()
        .unwrap();
    let (enable, disable) = expected_witness(&root, case == "idle");
    let log = input_path("SLFORGE_BEFORE_ROLE_CHANGE_LOG");
    assert!(log.is_absolute() && !log.exists() && log.parent().unwrap().is_dir());
    let read = || std::fs::read_to_string(&log).unwrap();

    let (mut f, _) = Harness::with_map_options(false);
    let offer = f
        .runtime
        .greenfield
        .as_ref()
        .and_then(|owner| owner.before_role_change_test_offer());
    assert_eq!(
        offer,
        match case.as_str() {
            "green" | "idle" => Some((584, true)),
            _ => Some((56, false)),
        }
    );
    let actor = f.connect();
    assert_eq!(read().lines().collect::<Vec<_>>(), [enable.as_str()]);
    assert_ne!(actor.net_id, 0);
    assert_ne!(actor.player_incarnation, 0);
    f.session.config.spawn_protect.enabled = false;

    let veto = f
        .server
        .plugin_events()
        .subscribe_with_priority(None, 10, |e: &mut BeforeRoleChange| {
            if e.new_role() == role::CHAOS_RIFLEMAN {
                e.cancel();
            }
        })
        .unwrap();
    let decisions = Arc::new(Mutex::new(Vec::<Observed>::new()));
    let record = decisions.clone();
    let observed = f
        .server
        .plugin_events()
        .subscribe_with_priority(None, -10, move |e: &mut BeforeRoleChange| {
            record
                .lock()
                .unwrap()
                .push((e.new_role(), e.spawn_flags(), e.is_cancelled()));
        })
        .unwrap();
    let committed = Arc::new(Mutex::new(Vec::<RoleChangeCompleted>::new()));
    let record = committed.clone();
    let post = f
        .server
        .plugin_events()
        .subscribe(move |e: &mut RoleChangeCompleted| {
            record.lock().unwrap().push(e.clone());
        })
        .unwrap();

    let mut expected = vec![enable];
    for target in [
        role::CLASS_D,
        role::NTF_PRIVATE,
        role::CHAOS_CONSCRIPT,
        role::CHAOS_RIFLEMAN,
        role::SCIENTIST,
    ] {
        let before_role = f.session.role(PLAYER).map_or(role::NONE, |r| r.role);
        let before_incarnation = f.session.plugin_player_incarnation(PLAYER);
        let before_health = f.session.health(PLAYER).map(|h| h.health);
        let before_items = f.session.inventory_items(PLAYER);
        let before_posts = committed.lock().unwrap().len();
        let native_veto = target == role::CHAOS_RIFLEMAN;
        let (role, flags, cancelled) = match target {
            role::NTF_PRIVATE if active => (target, 255, true),
            role::CHAOS_CONSCRIPT if active => (127, 255, false),
            role::SCIENTIST if active => (role::FACILITY_GUARD, 0, false),
            _ => (target, 255, native_veto),
        };
        let approved = !cancelled && role != 127;
        assert_eq!(
            assign(&mut f, target),
            approved,
            "native role decision for {target}"
        );
        assert_eq!(
            decisions.lock().unwrap().last().copied(),
            Some((role, flags, cancelled))
        );
        let after_role = f.session.role(PLAYER).unwrap().role;
        let after_incarnation = f.session.plugin_player_incarnation(PLAYER);
        if approved {
            assert_eq!(after_role, role);
            assert_ne!(after_incarnation, before_incarnation);
            let posts = committed.lock().unwrap();
            assert_eq!(posts.len(), before_posts + 1);
            let new = posts.last().unwrap();
            assert_eq!(
                (
                    new.connection_id,
                    new.net_id,
                    new.player_id,
                    new.previous_role,
                    new.new_role,
                    new.spawn_flags,
                    new.player_incarnation,
                    new.change_reason.as_str()
                ),
                (
                    PLAYER,
                    actor.net_id,
                    actor.player_id,
                    before_role,
                    role,
                    flags,
                    after_incarnation,
                    "direct"
                )
            );
            if target == role::SCIENTIST && active {
                assert!(before_items.iter().any(|&(_, kind)| kind == item::COIN));
                assert_eq!(
                    f.session.inventory_items(PLAYER),
                    before_items,
                    "flags=0 must keep old inventory"
                );
            }
        } else {
            assert_eq!(
                (after_role, after_incarnation),
                (before_role, before_incarnation),
                "cancellation tore down prior role"
            );
            assert_eq!(f.session.health(PLAYER).map(|h| h.health), before_health);
            assert_eq!(f.session.inventory_items(PLAYER), before_items);
            assert_eq!(committed.lock().unwrap().len(), before_posts);
        }
        if active {
            expected.push(format!("before;{PLAYER};{};{};{before_incarnation};{before_role};{target};255;direct;{native_veto}",
                actor.net_id, actor.player_id));
            if target == role::SCIENTIST {
                expected.push("resolve;try;ContextRejected".into());
                expected.push("resolve;get;ContextRejected".into());
            }
            expected.push(format!("after;{role};{flags};{cancelled}"));
        }
        if target == role::CLASS_D {
            assert!(
                f.session
                    .plugin_give_item(
                        PLAYER,
                        item::COIN,
                        0,
                        &f.players,
                        &mut f.world,
                        &mut f.server,
                        f.now
                    )
                    .is_some()
            );
        }
    }
    assert_eq!(decisions.lock().unwrap().len(), 5);
    assert_eq!(
        read().lines().collect::<Vec<_>>(),
        expected.iter().map(String::as_str).collect::<Vec<_>>()
    );

    let post_count = committed.lock().unwrap().len();
    assert_eq!(
        f.session.plugin_damage(
            PLAYER,
            -1.0,
            None,
            16,
            &f.players,
            &mut f.world,
            &mut f.server,
            f.now
        ),
        Some(true)
    );
    assert_eq!(f.session.role(PLAYER).unwrap().role, role::SPECTATOR);
    let posts = committed.lock().unwrap();
    assert_eq!(posts.len(), post_count + 1);
    assert_eq!(posts.last().unwrap().new_role, role::SPECTATOR);
    drop(posts);
    assert_eq!(
        decisions.lock().unwrap().len(),
        5,
        "death-to-Spectator must bypass BeforeRoleChange"
    );
    assert_eq!(
        read().lines().collect::<Vec<_>>(),
        expected.iter().map(String::as_str).collect::<Vec<_>>()
    );

    let costs: Vec<_> = f
        .runtime
        .take_cost_snapshot()
        .into_iter()
        .filter(|cost| cost.operation == "before_role_change")
        .collect();
    if active {
        assert_eq!(costs.len(), 1);
        assert_eq!(
            (
                costs[0].plugin_id.as_str(),
                costs[0].calls,
                costs[0].rejections,
                costs[0].dropped_records
            ),
            ("witness.local.before-role-change", 5, 0, 0)
        );
    } else {
        assert!(
            costs.is_empty(),
            "idle/disabled owner ran a managed plugin handler"
        );
    }

    f.runtime.shutdown_with_bus(f.server.plugin_events());
    assert!(f.runtime.shutdown && f.runtime.greenfield.is_none());
    expected.push(disable);
    assert!(
        assign(&mut f, role::NTF_PRIVATE),
        "retired plugin still vetoed native assignment"
    );
    assert_eq!(f.session.role(PLAYER).unwrap().role, role::NTF_PRIVATE);
    assert_eq!(
        decisions.lock().unwrap().len(),
        6,
        "native observer must still see ordinary assignment"
    );
    assert!(f.runtime.take_cost_snapshot().is_empty());
    assert_eq!(
        read().lines().collect::<Vec<_>>(),
        expected.iter().map(String::as_str).collect::<Vec<_>>()
    );
    for id in [veto, observed, post] {
        assert!(f.server.plugin_events().unsubscribe(id));
    }
    println!(
        "BEFORE_ROLE_CHANGE_PASS case={case} native_decisions=5 death_bypass=1 managed_decisions={}",
        if active { 5 } else { 0 }
    );
}

// Sole test process; use an actual separately verified full-576 GameHost closure.
// Runtime::start returns None for unrelated failures too, so credit requires the
// ordered raw startup/refusal/shutdown diagnostics in the witness README.
#[test]
#[ignore = "requires exact older full-576 GameHost, pinned SDK2 witness and offline guard"]
fn installed_old_576_before_role_change_gate() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let case = std::env::var("SLFORGE_BEFORE_ROLE_CHANGE_CASE").expect("old provider arm");
    assert!(matches!(case.as_str(), "old-on" | "old-off"));
    let requested = case == "old-on";
    assert_eq!(
        std::env::var("SLFORGE_PRIVATE_BEFORE_ROLE_CHANGE")
            .ok()
            .as_deref(),
        requested.then_some("1")
    );
    assert_eq!(
        std::env::var("SLFORGE_PRIVATE_LOCAL_OBSERVATIONS_POST").as_deref(),
        Ok("1")
    );
    let root = input_path("SLFORGE_PUBLIC_API_FIXTURE")
        .canonicalize()
        .unwrap();
    let (enable, disable) = expected_witness(&root, false);
    let log = input_path("SLFORGE_BEFORE_ROLE_CHANGE_LOG");
    assert!(log.is_absolute() && !log.exists() && log.parent().unwrap().is_dir());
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

        host: input_path("SLFORGE_GAMEPLAY_HOST").canonicalize().unwrap(),
        nethost: input_path("SLFORGE_NETHOST").canonicalize().unwrap(),
        plugins: scope.plugins.clone(),
    };
    let mut server = MirrorServer::new(Default::default());
    println!("BEFORE_ROLE_CHANGE_OLD_576_ATTEMPT case={case}");
    let runtime = Runtime::start(&settings, vec![scope], &mut server);
    if requested {
        assert!(
            runtime.is_none(),
            "old 576 must never silently install a requested role-decision bridge"
        );
    } else {
        let mut running =
            runtime.expect("old full-576 must still start with role decision disabled");
        let facts = running
            .greenfield
            .as_ref()
            .and_then(|owner| owner.before_role_change_test_offer());
        assert_eq!(
            facts,
            Some((576, false)),
            "wrong old prefix or an unexpected role slot"
        );
        println!("BEFORE_ROLE_CHANGE_OLD_576_BOUND bytes=576 decision=false");
        running.shutdown_with_bus(server.plugin_events());
        assert!(running.shutdown && running.greenfield.is_none());
    }
    assert_eq!(
        std::fs::read_to_string(log).unwrap(),
        format!("{enable}\n{disable}\n"),
        "active SDK2 witness did not cleanly enable and disable once"
    );
    println!("BEFORE_ROLE_CHANGE_OLD_576_PASS case={case}");
}
