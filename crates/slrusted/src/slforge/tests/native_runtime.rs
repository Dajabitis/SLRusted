//! Embedded tests use MirrorServer directly; no driver, sockets or game executable.
use super::*;
use sl_config::slforge::Mode;
use slforge_modules::{
    CounterModule, GameModule, ModuleContext, counter_contract, scene::SceneModule,
};

fn settings(mode: Mode) -> SlForgeSettings {
    SlForgeSettings {
        enabled: true,
        mode,
        nethost: PathBuf::from("nonexistent-native-runtime-test/nethost"),
        host: PathBuf::from("nonexistent-native-runtime-test/host.dll"),
        ..Default::default()
    }
}

fn assert_inactive() {
    assert!(!RUNTIME_ACTIVE.load(Ordering::Acquire));
    assert!(lock(&RUNTIME_OWNER).is_none());
    TOKENS.with(|tokens| assert!(tokens.borrow().is_empty()));
}

#[cfg(windows)]
fn assert_no_clr_loaded() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(name: *const u16) -> *mut std::ffi::c_void;
    }
    let loaded = |file: &str| {
        let name: Vec<_> = file.encode_utf16().chain([0]).collect();
        // SAFETY: NUL-terminated UTF-16 lives through this query. The non-owning
        // handle to our own loaded library is checked for null, never used or freed.
        unsafe { !GetModuleHandleW(name.as_ptr()).is_null() }
    };
    assert!(loaded("kernel32.dll"));
    for file in ["coreclr.dll", "hostfxr.dll", "nethost.dll"] {
        assert!(!loaded(file), "{file} loaded by Rust-only host");
    }
}

#[cfg(target_os = "linux")]
fn assert_no_clr_loaded() {
    let maps = std::fs::read_to_string("/proc/self/maps").unwrap();
    assert!(!maps.is_empty());
    for name in ["libcoreclr.so", "libhostfxr.so", "libnethost.so"] {
        assert!(!maps.contains(name), "{name} loaded by Rust-only host");
    }
}

#[cfg(any(windows, target_os = "linux"))]
#[test]
fn production_rust_only_without_coreclr() {
    // CoreCLR is process-wide. Other embedded tests load it permanently; use
    // this same test executable with only this exact test in a fresh process.
    const CHILD: &str = "SLFORGE_NATIVE_RUNTIME_TEST_CHILD";
    const MARKER: &str = "SLFORGE-NATIVE-ONLY: no CLR, linked counter, retired, restarted";
    if std::env::var_os(CHILD).is_none() {
        let module = module_path!().split_once("::").unwrap().1;
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .env(CHILD, "1")
            .arg("--exact")
            .arg(format!("{module}::production_rust_only_without_coreclr"))
            .arg("--nocapture")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success()
                && stdout.contains(MARKER)
                && stdout.contains("SLForge: Rust-only; modules:")
                && stdout.contains("counter=17"),
            "{stdout}\n{stderr}"
        );
        print!("{stdout}");
        return;
    }
    let _guard = lock(&TEST_RUNTIME_LOCK);
    assert_inactive();
    assert_no_clr_loaded();
    let mut server = MirrorServer::new(Default::default());
    let cfg = settings(Mode::RustOnly);
    let token_id = NEXT_TOKEN_ID.load(Ordering::Acquire);
    let mut rt = Runtime::start(&cfg, Vec::new(), &mut server).expect("native startup");
    assert!(rt.host.is_none() && rt.game_api.is_none());
    assert_eq!(*lock(&RUNTIME_OWNER), Some(std::thread::current().id()));
    assert!(!rt.has_pending_work());
    assert!(rt.take_cost_snapshot().is_empty());
    TOKENS.with(|tokens| assert!(tokens.borrow().is_empty()));
    assert_no_clr_loaded();
    let services = Rc::clone(rt.service_ctx.as_ref().unwrap());
    let contract = counter_contract();
    let binding = {
        let mut ctx = services.borrow_mut();
        assert!(ctx.host.is_none());
        let provider = ctx
            .app
            .bind_service(&contract.service_id, 1, contract.fingerprint().unwrap())
            .unwrap();
        let mut w = abi::Writer::default();
        w.i64(17);
        ctx.app
            .call_bound(&provider, "increment", w.bytes())
            .unwrap();
        let report = rt.linked.as_ref().unwrap().report(&mut ctx.app).unwrap();
        assert!(report.contains("slforge.example.counter, slforge.example.counter-status"));
        assert!(report.ends_with("counter=17"));
        assert!(!ctx.app.unregister_module(&contract.service_id));
        provider
    };
    assert!(rt.command("slforge status"));
    assert!(Runtime::start(&cfg, Vec::new(), &mut server).is_none());
    rt.shutdown_with_bus(server.plugin_events());
    rt.shutdown_with_bus(server.plugin_events());
    assert_inactive();
    assert!(rt.service_ctx.is_none());
    assert!(services.borrow().app.contracts().is_empty());
    assert_eq!(
        services
            .borrow()
            .app
            .check_binding(&binding)
            .unwrap_err()
            .code,
        "stale_binding"
    );
    let restarted = Runtime::start(&cfg, Vec::new(), &mut server).unwrap();
    {
        let mut ctx = restarted.service_ctx.as_ref().unwrap().borrow_mut();
        assert_eq!(
            ctx.app.call_bound(&binding, "get", &[]).unwrap_err().code,
            "stale_binding"
        );
        assert!(
            restarted
                .linked
                .as_ref()
                .unwrap()
                .report(&mut ctx.app)
                .unwrap()
                .ends_with("counter=0")
        );
    }
    drop(restarted);
    assert_inactive();
    assert_eq!(NEXT_TOKEN_ID.load(Ordering::Acquire), token_id);
    assert_no_clr_loaded();
    println!("{MARKER}");
}

type Trace = Arc<Mutex<Vec<(&'static str, &'static str)>>>;
struct Probe {
    id: &'static str,
    deps: &'static [(&'static str, u32)],
    trace: Trace,
    fail: bool,
}
struct Listener(&'static str, Trace);
impl Drop for Listener {
    fn drop(&mut self) {
        lock(&self.1).push(("retire", self.0));
    }
}
struct Tick(usize);
impl GameModule for Probe {
    fn id(&self) -> &str {
        self.id
    }
    fn version(&self) -> u32 {
        1
    }
    fn dependencies(&self) -> &[(&str, u32)] {
        self.deps
    }
    fn register(&self, cx: &mut ModuleContext<'_>) -> Result<(), String> {
        lock(&self.trace).push(("start", self.id));
        let listener = Listener(self.id, self.trace.clone());
        cx.subscribe::<Tick>(move |event| {
            let _keep_alive = &listener;
            event.0 += 1;
        })?;
        if self.fail {
            let mut contract = counter_contract();
            contract.service_id = self.id.into();
            cx.register_service(contract, slforge_modules::CounterService::default())?;
            return Err("failed after registering hook and service".into());
        }
        Ok(())
    }
}

fn probe(id: &'static str, deps: &'static [(&'static str, u32)], trace: &Trace) -> Probe {
    Probe {
        id,
        deps,
        trace: trace.clone(),
        fail: false,
    }
}

#[test]
fn manifests_fail_closed_before_activation() {
    let _guard = lock(&TEST_RUNTIME_LOCK);
    let mut server = MirrorServer::new(Default::default());
    let trace = Trace::default();
    let cfg = settings(Mode::RustOnly);
    let provider = probe("z", &[], &trace);
    let dependent = probe("a", &[("z", 1)], &trace);
    let cycle = probe("z", &[("a", 1)], &trace);
    let wrong = probe("a", &[("z", 2)], &trace);
    let duplicate = probe("a", &[("z", 1), ("z", 1)], &trace);
    let invalid = probe("bad/id", &[], &trace);
    for modules in [
        vec![&invalid],
        vec![&provider, &provider],
        vec![&dependent],
        vec![&dependent, &cycle],
        vec![&wrong, &provider],
        vec![&duplicate, &provider],
    ] {
        let mut supplied: Vec<&dyn GameModule> = vec![&CounterModule];
        supplied.extend(modules.into_iter().map(|p| p as &dyn GameModule));
        assert!(Runtime::start_with_modules(&cfg, vec![], &mut server, &supplied).is_none());
        assert_inactive();
        assert!(!server.plugin_events().has_handlers::<Tick>());
    }
    assert!(lock(&trace).is_empty());
}

#[test]
fn activation_rolls_back_subscriptions_and_services_then_retires_in_reverse_order() {
    let _guard = lock(&TEST_RUNTIME_LOCK);
    let mut server = MirrorServer::new(Default::default());
    let trace = Trace::default();
    let provider = probe("z", &[], &trace);
    let mut dependent = probe("a", &[("z", 1), ("slforge.scene.lifecycle", 1)], &trace);
    dependent.fail = true;
    let mut app = GameApp::default();
    let expected = [
        ("start", "z"),
        ("start", "a"),
        ("retire", "a"),
        ("retire", "z"),
    ];
    assert!(
        native::Linked::start(
            &mut app,
            server.plugin_events(),
            &[&dependent, &CounterModule, &provider, &SceneModule]
        )
        .is_err()
    );
    assert_eq!(*lock(&trace), expected);
    assert!(app.contracts().is_empty());
    assert!(!server.plugin_events().has_handlers::<Tick>());
    // The failed hybrid startup must retire linked modules registered before host lookup.
    lock(&trace).clear();
    dependent.fail = false;
    let modules: &[&dyn GameModule] = &[&dependent, &CounterModule, &provider, &SceneModule];
    assert!(
        Runtime::start_with_modules(&settings(Mode::Hybrid), vec![], &mut server, modules)
            .is_none()
    );
    assert_eq!(*lock(&trace), expected);
    assert_inactive();
    assert!(!server.plugin_events().has_handlers::<Tick>());
    lock(&trace).clear();
    let mut runtime =
        Runtime::start_with_modules(&settings(Mode::RustOnly), vec![], &mut server, modules)
            .unwrap();
    let mut tick = Tick(0);
    assert_eq!(server.plugin_events().dispatch(&mut tick), 2);
    assert_eq!(tick.0, 2);
    runtime.shutdown_with_bus(server.plugin_events());
    assert_eq!(*lock(&trace), expected);
    assert!(!server.plugin_events().has_handlers::<Tick>());
    assert_inactive();

    // Drop without the server expires the leases. Actual storage is pruned on dispatch.
    let dropped =
        Runtime::start_with_modules(&settings(Mode::RustOnly), vec![], &mut server, modules)
            .unwrap();
    drop(dropped);
    assert_eq!(server.plugin_events().dispatch(&mut tick), 0);
    assert_eq!(tick.0, 2);
    assert!(!server.plugin_events().has_handlers::<Tick>());
    assert_inactive();
}

#[test]
fn core_and_managed_only_do_not_start_linked_modules() {
    let _guard = lock(&TEST_RUNTIME_LOCK);
    let trace = Trace::default();
    let provider = probe("z", &[], &trace);
    let mut server = MirrorServer::new(Default::default());
    let mut disabled = settings(Mode::RustOnly);
    disabled.enabled = false;
    for cfg in [
        disabled,
        settings(Mode::CoreOnly),
        settings(Mode::ManagedOnly),
    ] {
        // The managed-only installation has intentionally absent host files;
        // it must not fall back to activating linked native modules.
        assert!(
            Runtime::start_with_modules(&cfg, vec![], &mut server, &[&CounterModule, &provider])
                .is_none()
        );
        assert!(lock(&trace).is_empty());
        assert_inactive();
    }
}
