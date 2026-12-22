use super::*;
use sl_config::slforge::Mode;
use slforge_modules::{
    Contract, CounterModule, GameModule, ModuleContext, Service, ServiceBinding, ServiceError,
    counter_contract,
};
use std::any::Any;

const STRICT_ID: &str = "test.slforge.exporter.strict";
const AFTER_CLEANUP_CALLBACK: [&str; 6] = [
    "ok:cost sink",
    "ok:interest sink",
    "ok:interest mask sink",
    "ok:legacy service SDK",
    "ok:negotiated service SDK",
    "ok:game SDK",
];

struct StrictModule(Contract);

impl GameModule for StrictModule {
    fn id(&self) -> &str {
        &self.0.service_id
    }

    fn version(&self) -> u32 {
        self.0.version
    }

    fn register(&self, cx: &mut ModuleContext<'_>) -> Result<(), String> {
        cx.register_service(self.0.clone(), StrictService::default())
    }
}

#[derive(Default)]
struct StrictService {
    calls: usize,
}

impl Service for StrictService {
    fn call(&mut self, method: &str, args: &[u8]) -> Result<Vec<u8>, ServiceError> {
        let mut reader = abi::Reader::new(args);
        let pair = (reader.i32()?, reader.i32()?);
        reader.finish()?;
        if method != "read" || pair != (41, 7) {
            return Err(ServiceError::new(
                "invalid_argument",
                "Unexpected fixture call",
            ));
        }
        let mut reply = abi::Writer::default();
        reply.string(&"x".repeat(5000))?;
        self.calls += 1;
        Ok(reply.into_bytes())
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

fn bind(app: &GameApp, contract: &Contract) -> ServiceBinding {
    app.bind_service(
        &contract.service_id,
        contract.version,
        contract.fingerprint().unwrap(),
    )
    .unwrap()
}

fn counter(app: &mut GameApp, binding: &ServiceBinding, method: &str, args: &[u8]) -> i64 {
    let reply = app.call_bound(binding, method, args).unwrap();
    let mut reader = abi::Reader::new(&reply);
    let value = reader.i64().unwrap();
    reader.finish().unwrap();
    value
}

fn assert_trace(file: &Path, expected: &[&str]) {
    let text = std::fs::read_to_string(file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
    assert_eq!(text.lines().collect::<Vec<_>>().as_slice(), expected);
}

fn assert_stopped(runtime: &Runtime, host: &Host) {
    assert!(runtime.shutdown, "Rust must observe terminal success");
    assert!(!host.is_active());
    assert!(runtime.host.is_none() && runtime.game_api.is_none());
    assert!(runtime.service_ctx.is_none() && runtime.linked.is_none());
    assert!(!RUNTIME_ACTIVE.load(Ordering::Acquire));
    assert!(lock(&RUNTIME_OWNER).is_none());
    TOKENS.with(|tokens| assert!(tokens.borrow().is_empty()));
}

#[test]
#[ignore = "requires pinned local .NET 8 HostCase and the ordinary typed lifecycle probe"]
fn hybrid_terminal_stop_continues_after_local_cleanup_error() {
    let _guard = lock(&TEST_RUNTIME_LOCK);
    let path =
        |name| PathBuf::from(std::env::var_os(name).unwrap_or_else(|| panic!("missing {name}")));
    let root = path("SLFORGE_TERMINAL_STOP_HYBRID_ROOT");
    assert!(root.is_absolute() && root.is_dir());
    let stages = path("SLFORGE_TERMINAL_STOP_TRACE");
    let lifecycle = path("SLFORGE_NEGOTIATION_FIXTURE_LOG");
    assert_eq!(stages, root.join("terminal-stages.log"));
    assert_eq!(lifecycle, root.join("lifecycle.log"));
    assert!(!stages.exists() && !lifecycle.exists(), "use a fresh stage");
    assert!(std::env::var_os("SLFORGE_NEGOTIATION_WRONG_HASH_FILE").is_none());
    let plugins = root.join("plugins");
    assert!(plugins.join("negotiation/plugin.json").is_file());
    let cfg = SlForgeSettings {
        managed_backend: sl_config::slforge::ManagedBackend::Named,
        enabled: true,
        mode: Mode::Hybrid,
        host: root.join("host/SLForge.InProcess.dll"),
        nethost: path("SLFORGE_NETHOST"),
        plugins: plugins.clone(),
    };
    let scope = || ManagedScope {
        plugins: plugins.clone(),
        dependencies: Vec::new(),
        configs: root.join("configs"),
        data: root.join("data"),
        embedded_root: None,
    };
    let strict = StrictModule(
        serde_json::from_str(include_str!(
            "../../../../../slforge/tests/negotiated-fixtures/methods.json"
        ))
        .unwrap(),
    );
    assert_eq!(strict.id(), STRICT_ID);
    let counter_contract = counter_contract();
    let modules: &[&dyn GameModule] = &[&CounterModule, &strict];
    let mut pair = abi::Writer::default();
    pair.i32(41);
    pair.i32(7);
    let mut addition = abi::Writer::default();
    addition.i64(7);

    // In-memory owner/thread, event bus and real CoreCLR only. No driver or sockets.
    let mut server = MirrorServer::new(Default::default());
    let mut old = Runtime::start_with_modules(&cfg, vec![scope()], &mut server, modules).unwrap();
    assert_eq!(*lock(&RUNTIME_OWNER), Some(std::thread::current().id()));
    let old_host = Arc::clone(old.host.as_ref().unwrap());
    assert!(old_host.is_active());
    let old_ctx = Rc::clone(old.service_ctx.as_ref().unwrap());
    assert_trace(&lifecycle, &["strict-ok"]);
    let (old_strict, old_counter) = {
        let mut ctx = old_ctx.borrow_mut();
        let first = bind(&ctx.app, &strict.0);
        let second = bind(&ctx.app, &counter_contract);
        assert_eq!(
            ctx.app
                .service_mut::<StrictService>(STRICT_ID)
                .unwrap()
                .calls,
            1
        );
        assert_eq!(
            counter(&mut ctx.app, &second, "increment", addition.bytes()),
            7
        );
        (first, second)
    };

    old.shutdown_with_bus(server.plugin_events());
    old.shutdown_with_bus(server.plugin_events());
    assert_stopped(&old, &old_host);
    assert_trace(&lifecycle, &["strict-ok", "stale_epoch"]);
    let mut expected = vec!["ok:plugin unload", "failed:fixture ordinary cleanup"];
    expected.extend(AFTER_CLEANUP_CALLBACK);
    assert_trace(&stages, &expected);
    {
        let mut ctx = old_ctx.borrow_mut();
        assert!(ctx.app.contracts().is_empty());
        assert_eq!(
            ctx.app
                .call_bound(&old_strict, "read", pair.bytes())
                .unwrap_err()
                .code,
            "stale_binding"
        );
    }
    let old_weak = Arc::downgrade(&old_host);
    drop(old_ctx);
    drop(old_host);
    assert!(old_weak.upgrade().is_none());

    let mut fresh = Runtime::start_with_modules(&cfg, vec![scope()], &mut server, modules).unwrap();
    assert_eq!(*lock(&RUNTIME_OWNER), Some(std::thread::current().id()));
    assert_trace(&lifecycle, &["strict-ok", "stale_epoch", "strict-ok"]);
    {
        let mut ctx = fresh.service_ctx.as_ref().unwrap().borrow_mut();
        assert_eq!(
            ctx.app
                .call_bound(&old_strict, "read", pair.bytes())
                .unwrap_err()
                .code,
            "stale_binding"
        );
        assert_eq!(
            ctx.app
                .call_bound(&old_counter, "get", &[])
                .unwrap_err()
                .code,
            "stale_binding"
        );
        let fresh_counter = bind(&ctx.app, &counter_contract);
        assert_eq!(counter(&mut ctx.app, &fresh_counter, "get", &[]), 0);
        assert_eq!(
            counter(&mut ctx.app, &fresh_counter, "increment", addition.bytes()),
            7
        );
        assert_eq!(
            ctx.app
                .service_mut::<StrictService>(STRICT_ID)
                .unwrap()
                .calls,
            1
        );
    }
    let fresh_host = Arc::clone(fresh.host.as_ref().unwrap());
    assert!(fresh_host.is_active());
    fresh.shutdown_with_bus(server.plugin_events());
    assert_stopped(&fresh, &fresh_host);
    expected.extend(["ok:plugin unload", "ok:fixture ordinary cleanup"]);
    expected.extend(AFTER_CLEANUP_CALLBACK);
    assert_trace(&stages, &expected);
    assert_trace(
        &lifecycle,
        &["strict-ok", "stale_epoch", "strict-ok", "stale_epoch"],
    );
    println!("SLFORGE_HYBRID_TERMINAL_STOP=ok");
}
