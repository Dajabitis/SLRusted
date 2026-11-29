//! In-process managed plugin lifecycle; game state remains owned by Rust.
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use sl_config::SlForgeSettings;
use sl_game::players::Players;
use sl_game::session::Session;
use sl_net::MirrorServer;
use sl_net::world::World;
use slforge_inprocess::production::{
    ApiGate, GameApi, Handle, Host, PlayerInfo, ServiceCallFn, ServiceDrainFn, attach,
};
use slforge_modules::{GameApp, abi};

/// ABI status codes shared with `SLForge.SDK.SlForgeGame.Check`.
const STATUS_OK: i32 = 0;
const STATUS_UNAVAILABLE: i32 = 1;
const STATUS_STALE: i32 = 2;
const STATUS_BAD_ARG: i32 = 3;

/// Bounds used by the managed SDK; Rust must enforce them before building slices.
const MAX_TEXT_LEN: i32 = 32 * 1024;
const MAX_ARGS_LEN: i32 = 1024 * 1024;
const MAX_OUT_LEN: i32 = 1024 * 1024;

/// The single host owns exactly one context of each kind. Managed statics can retain the
/// pointers after shutdown, so addresses are checked before dereferencing and the contexts
/// stay allocated for the process lifetime.
static GAME_API_CTX: AtomicUsize = AtomicUsize::new(0);
static SERVICE_CTX: AtomicUsize = AtomicUsize::new(0);

#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum ApiState {
    Unavailable = 0,
    Ready = 1,
}

/// Prevents a nested FFI call from creating a second mutable borrow of the same context.
#[derive(Default)]
struct CallSlot(Cell<bool>);

impl CallSlot {
    fn enter(&self) -> Option<CallGuard<'_>> {
        if self.0.replace(true) {
            None
        } else {
            Some(CallGuard(self))
        }
    }
}

struct CallGuard<'a>(&'a CallSlot);

impl Drop for CallGuard<'_> {
    fn drop(&mut self) {
        (self.0).0.set(false);
    }
}

/// Generational entity handles. Extracted from the context so the staleness rules are testable
/// without starting a CLR host.
#[derive(Default)]
struct HandleRegistry {
    players: HashMap<u32, u32>,
    objects: HashMap<u32, u32>,
}

impl HandleRegistry {
    fn player_generation(&mut self, conn: i32) -> u32 {
        *self.players.entry(conn as u32).or_insert(1)
    }

    fn bump_player(&mut self, conn: i32) {
        let entry = self.players.entry(conn as u32).or_insert(1);
        *entry = entry.saturating_add(1).max(1);
    }

    fn player_handle(&self, conn: i32) -> Option<Handle> {
        let id = u32::try_from(conn).ok()?;
        self.players
            .get(&id)
            .map(|&generation| Handle { id, generation })
    }

    fn validate_player(&self, handle: Handle) -> bool {
        self.players
            .get(&handle.id)
            .is_some_and(|&generation| generation == handle.generation)
    }

    fn object_handle(&mut self, net_id: u32) -> Handle {
        let generation = *self.objects.entry(net_id).or_insert(1);
        Handle {
            id: net_id,
            generation,
        }
    }

    fn validate_object(&self, handle: Handle) -> bool {
        self.objects
            .get(&handle.id)
            .is_some_and(|&generation| generation == handle.generation)
    }

    /// Retire a handle after the object is observed missing. Net ids are monotonic today, but
    /// the generation still prevents an old handle from aliasing an id after a wrap or reuse.
    fn retire_object(&mut self, net_id: u32) {
        if let Some(generation) = self.objects.get_mut(&net_id) {
            *generation = generation.saturating_add(1).max(1);
        }
    }
}

pub struct GameApiContext {
    gate: Arc<ApiGate>,
    state: Cell<ApiState>,
    session: Cell<*mut Session>,
    world: Cell<*mut World>,
    server: Cell<*mut MirrorServer>,
    players: Cell<*const Players>,
    now: Cell<f64>,
    handles: RefCell<HandleRegistry>,
    call: CallSlot,
}

// Deliberately neither Send nor Sync. The raw pointers are only dereferenced on the gate's
// owner thread after `check_ready`, and `Cell`/`RefCell` make that thread affinity visible to
// the type system. The previous `unsafe impl Send/Sync` only asserted the invariant.
impl GameApiContext {
    fn new(host: &Host) -> Self {
        Self {
            gate: Arc::clone(host.gate()),
            state: Cell::new(ApiState::Unavailable),
            session: Cell::new(std::ptr::null_mut()),
            world: Cell::new(std::ptr::null_mut()),
            server: Cell::new(std::ptr::null_mut()),
            players: Cell::new(std::ptr::null()),
            now: Cell::new(0.0),
            handles: RefCell::default(),
            call: CallSlot::default(),
        }
    }

    fn set(
        &self,
        session: &mut Session,
        world: &mut World,
        server: &mut MirrorServer,
        players: &Players,
        now: f64,
    ) {
        assert!(
            self.gate.is_owner_thread(),
            "SLForge game API on foreign thread"
        );
        self.session.set(session);
        self.world.set(world);
        self.server.set(server);
        self.players.set(players);
        self.now.set(now);
        self.state.set(ApiState::Ready);
    }

    fn clear(&self) {
        assert!(
            self.gate.is_owner_thread(),
            "SLForge game API on foreign thread"
        );
        self.state.set(ApiState::Unavailable);
        self.session.set(std::ptr::null_mut());
        self.world.set(std::ptr::null_mut());
        self.server.set(std::ptr::null_mut());
        self.players.set(std::ptr::null());
        self.now.set(0.0);
    }

    fn note_player_added(&self, conn: i32) -> u32 {
        self.handles.borrow_mut().player_generation(conn)
    }

    fn note_player_removed(&self, conn: i32) {
        self.handles.borrow_mut().bump_player(conn);
    }
}

/// Validate the installed address before dereferencing a pointer managed code may have cached.
unsafe fn game_ctx<'a>(ctx: *mut ()) -> Option<&'a GameApiContext> {
    if ctx.is_null() || ctx as usize != GAME_API_CTX.load(Ordering::Acquire) {
        return None;
    }
    // SAFETY: the address was installed by Runtime::start and the context is never freed.
    Some(unsafe { &*(ctx.cast::<GameApiContext>()) })
}

/// Validate the installed address before dereferencing a service dispatch context.
unsafe fn service_ctx<'a>(ctx: *mut ()) -> Option<&'a ServiceContext> {
    if ctx.is_null() || ctx as usize != SERVICE_CTX.load(Ordering::Acquire) {
        return None;
    }
    // SAFETY: the address was installed by Runtime::start and the context is never freed.
    Some(unsafe { &*(ctx.cast::<ServiceContext>()) })
}

fn check_ready(api: &GameApiContext) -> i32 {
    if api.gate.check().is_err() || !api.gate.game_state_allowed() {
        return STATUS_UNAVAILABLE;
    }
    if api.state.get() != ApiState::Ready {
        return STATUS_UNAVAILABLE;
    }
    0
}

/// Resolve a validated player handle to a connection id.
fn player_conn(api: &GameApiContext, handle: Handle) -> Option<i32> {
    if !api.handles.borrow().validate_player(handle) {
        return None;
    }
    i32::try_from(handle.id).ok()
}

/// Validate a pointer/length pair before constructing a slice from managed input.
///
/// # Safety
/// `ptr` must be either null with `len == 0` or a readable buffer of `len` bytes for the
/// duration of the synchronous call.
unsafe fn read_input<'a>(ptr: *const u8, len: i32, max: i32) -> Result<&'a [u8], i32> {
    if ptr.is_null() || len < 0 || len > max {
        return Err(STATUS_BAD_ARG);
    }
    if len == 0 {
        return Ok(&[]);
    }
    // SAFETY: checked by the caller's ABI contract and the bounds above.
    Ok(unsafe { std::slice::from_raw_parts(ptr, len as usize) })
}

unsafe extern "C" fn player_info(ctx: *mut (), handle: Handle, out: *mut PlayerInfo) -> i32 {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        let Some(api) = game_ctx(ctx) else {
            return STATUS_STALE;
        };
        let rc = check_ready(api);
        if rc != STATUS_OK {
            return rc;
        }
        let Some(_guard) = api.call.enter() else {
            return STATUS_UNAVAILABLE;
        };
        if out.is_null() {
            return STATUS_BAD_ARG;
        }
        let Some(conn) = player_conn(api, handle) else {
            return STATUS_STALE;
        };
        let players = &*api.players.get();
        let Some(ph) = players.get(conn) else {
            return STATUS_STALE;
        };
        *out = PlayerInfo {
            connection_id: conn,
            net_id: ph.net_id,
            player_id: ph.player_id,
            exists: 1,
        };
        STATUS_OK
    }))
    .unwrap_or(STATUS_BAD_ARG)
}

unsafe extern "C" fn player_get_health(ctx: *mut (), handle: Handle, out: *mut f32) -> i32 {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        let Some(api) = game_ctx(ctx) else {
            return STATUS_STALE;
        };
        let rc = check_ready(api);
        if rc != STATUS_OK {
            return rc;
        }
        let Some(_guard) = api.call.enter() else {
            return STATUS_UNAVAILABLE;
        };
        if out.is_null() {
            return STATUS_BAD_ARG;
        }
        let Some(conn) = player_conn(api, handle) else {
            return STATUS_STALE;
        };
        let session = &*api.session.get();
        let Some(stats) = session.health(conn) else {
            return STATUS_STALE;
        };
        *out = stats.health;
        STATUS_OK
    }))
    .unwrap_or(STATUS_BAD_ARG)
}

unsafe extern "C" fn player_set_health(ctx: *mut (), handle: Handle, value: f32) -> i32 {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        let Some(api) = game_ctx(ctx) else {
            return STATUS_STALE;
        };
        let rc = check_ready(api);
        if rc != STATUS_OK {
            return rc;
        }
        let Some(_guard) = api.call.enter() else {
            return STATUS_UNAVAILABLE;
        };
        if !value.is_finite() || value < 0.0 {
            return STATUS_BAD_ARG;
        }
        let Some(conn) = player_conn(api, handle) else {
            return STATUS_STALE;
        };
        let session = &mut *api.session.get();
        let server = &mut *api.server.get();
        let players = &*api.players.get();
        let now = api.now.get();
        if !session.set_health(conn, value, players, server, now) {
            return STATUS_STALE;
        }
        STATUS_OK
    }))
    .unwrap_or(STATUS_BAD_ARG)
}

unsafe extern "C" fn object_exists(ctx: *mut (), handle: Handle, out: *mut i32) -> i32 {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        let Some(api) = game_ctx(ctx) else {
            return STATUS_STALE;
        };
        let rc = check_ready(api);
        if rc != STATUS_OK {
            return rc;
        }
        let Some(_guard) = api.call.enter() else {
            return STATUS_UNAVAILABLE;
        };
        if out.is_null() {
            return STATUS_BAD_ARG;
        }
        if !api.handles.borrow().validate_object(handle) {
            *out = 0;
            return STATUS_STALE;
        }
        let world = &*api.world.get();
        if world.get(handle.id).is_none() {
            // Retire on observed absence so a cached handle cannot become valid again.
            api.handles.borrow_mut().retire_object(handle.id);
            *out = 0;
        } else {
            *out = 1;
        }
        STATUS_OK
    }))
    .unwrap_or(STATUS_BAD_ARG)
}

unsafe extern "C" fn player_handle(ctx: *mut (), connection_id: i32, out: *mut Handle) -> i32 {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        let Some(api) = game_ctx(ctx) else {
            return STATUS_STALE;
        };
        let rc = check_ready(api);
        if rc != STATUS_OK {
            return rc;
        }
        let Some(_guard) = api.call.enter() else {
            return STATUS_UNAVAILABLE;
        };
        if out.is_null() || connection_id < 0 {
            return STATUS_BAD_ARG;
        }
        let Some(handle) = api.handles.borrow().player_handle(connection_id) else {
            return STATUS_STALE;
        };
        let players = &*api.players.get();
        if players.get(connection_id).is_none() {
            return STATUS_STALE;
        }
        *out = handle;
        STATUS_OK
    }))
    .unwrap_or(STATUS_BAD_ARG)
}

unsafe extern "C" fn object_handle(ctx: *mut (), net_id: u32, out: *mut Handle) -> i32 {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        let Some(api) = game_ctx(ctx) else {
            return STATUS_STALE;
        };
        let rc = check_ready(api);
        if rc != STATUS_OK {
            return rc;
        }
        let Some(_guard) = api.call.enter() else {
            return STATUS_UNAVAILABLE;
        };
        if out.is_null() || net_id == 0 {
            return STATUS_BAD_ARG;
        }
        let world = &*api.world.get();
        if world.get(net_id).is_none() {
            return STATUS_STALE;
        }
        *out = api.handles.borrow_mut().object_handle(net_id);
        STATUS_OK
    }))
    .unwrap_or(STATUS_BAD_ARG)
}

struct ServiceContext {
    app: &'static RefCell<GameApp>,
    gate: OnceLock<Arc<ApiGate>>,
    host: OnceLock<Arc<Host>>,
    call: CallSlot,
}

/// Check the service gate before touching the context, so a foreign CLR thread never creates
/// an aliasing `&mut GameApp` or dereferences a stale host pointer.
fn service_ready(ctx: &ServiceContext) -> Option<Arc<ApiGate>> {
    let gate = Arc::clone(ctx.gate.get()?);
    gate.check().ok()?;
    Some(gate)
}

#[allow(clippy::too_many_arguments)]
unsafe extern "C" fn service_call(
    ctx: *mut (),
    service_ptr: *const u8,
    service_len: i32,
    version: u32,
    method_ptr: *const u8,
    method_len: i32,
    args_ptr: *const u8,
    args_len: i32,
    out_ptr: *mut u8,
    out_len: i32,
    out_written: *mut i32,
) -> i32 {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        let Some(ctx) = service_ctx(ctx) else {
            return STATUS_STALE;
        };
        let Some(_gate) = service_ready(ctx) else {
            return STATUS_UNAVAILABLE;
        };
        let Some(_guard) = ctx.call.enter() else {
            return STATUS_UNAVAILABLE;
        };
        if out_written.is_null() {
            return STATUS_BAD_ARG;
        }
        *out_written = 0;
        let service = match read_input(service_ptr, service_len, MAX_TEXT_LEN) {
            Ok(bytes) => match std::str::from_utf8(bytes) {
                Ok(value) => value,
                Err(_) => return STATUS_BAD_ARG,
            },
            Err(rc) => return rc,
        };
        let method = match read_input(method_ptr, method_len, MAX_TEXT_LEN) {
            Ok(bytes) => match std::str::from_utf8(bytes) {
                Ok(value) => value,
                Err(_) => return STATUS_BAD_ARG,
            },
            Err(rc) => return rc,
        };
        let args = match read_input(args_ptr, args_len, MAX_ARGS_LEN) {
            Ok(value) => value,
            Err(rc) => return rc,
        };
        let outcome = {
            let mut app = ctx.app.borrow_mut();
            app.call(service, version, method, args)
        };
        match outcome {
            Ok(bytes) => write_out(out_ptr, out_len, out_written, &bytes, STATUS_OK),
            Err(error) if error.code == "not_found" => {
                let Some(host) = ctx.host.get() else {
                    return STATUS_UNAVAILABLE;
                };
                host.call_managed_service(
                    service_ptr,
                    service_len,
                    version,
                    method_ptr,
                    method_len,
                    args_ptr,
                    args_len,
                    out_ptr,
                    out_len,
                    out_written,
                )
            }
            Err(error) => {
                let mut out = abi::Writer::default();
                let _ = out.string(&error.code);
                let _ = out.string(&error.message);
                let bytes = out.into_bytes();
                write_out(out_ptr, out_len, out_written, &bytes, 1)
            }
        }
    }))
    .unwrap_or(STATUS_BAD_ARG)
}

unsafe extern "C" fn service_drain(
    ctx: *mut (),
    out_ptr: *mut u8,
    out_len: i32,
    out_written: *mut i32,
) -> i32 {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        let Some(ctx) = service_ctx(ctx) else {
            return STATUS_STALE;
        };
        let Some(_gate) = service_ready(ctx) else {
            return STATUS_UNAVAILABLE;
        };
        let Some(_guard) = ctx.call.enter() else {
            return STATUS_UNAVAILABLE;
        };
        if out_written.is_null() {
            return STATUS_BAD_ARG;
        }
        *out_written = 0;
        let events = ctx.app.borrow_mut().drain_events();
        let mut out = abi::Writer::default();
        out.u32(events.len() as u32);
        for event in events {
            let _ = out.string(&event.service);
            out.u32(event.version);
            let _ = out.string(&event.name);
            out.u32(event.payload.len() as u32);
            out.bytes_mut_extend(&event.payload);
        }
        write_out(out_ptr, out_len, out_written, &out.into_bytes(), STATUS_OK)
    }))
    .unwrap_or(STATUS_BAD_ARG)
}

unsafe fn write_out(
    out_ptr: *mut u8,
    out_len: i32,
    out_written: *mut i32,
    bytes: &[u8],
    status: i32,
) -> i32 {
    let len = i32::try_from(bytes.len()).unwrap_or(MAX_OUT_LEN + 1);
    if out_ptr.is_null() || !(0..=MAX_OUT_LEN).contains(&out_len) || out_len < len {
        // SAFETY: checked non-null by both callers.
        unsafe { *out_written = len };
        return STATUS_BAD_ARG;
    }
    // SAFETY: the caller guarantees a writable output buffer of out_len bytes.
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), out_ptr, bytes.len()) };
    // SAFETY: checked non-null by both callers.
    unsafe { *out_written = len };
    status
}

pub struct Runtime {
    host: Arc<Host>,
    plugins: PathBuf,
    game_api: &'static GameApiContext,
}

impl Runtime {
    pub fn start(settings: &SlForgeSettings, server: &mut MirrorServer) -> Option<Self> {
        if !settings.enabled {
            return None;
        }
        let mut app = GameApp::default();
        if let Err(error) = slforge_modules::register_builtin_modules(&mut app) {
            crate::log(format!("SLForge disabled: {error}"));
            return None;
        }
        // ABI contexts outlive the Runtime: managed statics may keep their pointers after
        // StopHost and background continuations can still call into them.
        let app: &'static RefCell<GameApp> = Box::leak(Box::new(RefCell::new(app)));
        let service_ctx: &'static ServiceContext = Box::leak(Box::new(ServiceContext {
            app,
            gate: OnceLock::new(),
            host: OnceLock::new(),
            call: CallSlot::default(),
        }));
        SERVICE_CTX.store(
            service_ctx as *const ServiceContext as usize,
            Ordering::Release,
        );
        let dispatch = Some((
            service_call as ServiceCallFn,
            service_drain as ServiceDrainFn,
            service_ctx as *const ServiceContext as *mut (),
        ));
        let start = || -> Result<Arc<Host>, String> {
            let nethost = settings
                .nethost
                .canonicalize()
                .map_err(|e| format!("nethost: {e}"))?;
            let assembly = settings
                .host
                .canonicalize()
                .map_err(|e| format!("managed assembly: {e}"))?;
            let config = assembly.with_file_name("SLForge.InProcess.runtimeconfig.json");
            unsafe { Host::start(&nethost, &assembly, &config, dispatch, None) }
        };
        let host = match start() {
            Ok(host) => host,
            Err(error) => {
                crate::log(format!("SLForge disabled: {error}"));
                return None;
            }
        };
        if service_ctx.gate.set(Arc::clone(host.gate())).is_err()
            || service_ctx.host.set(Arc::clone(&host)).is_err()
        {
            let _ = host.shutdown();
            return None;
        }
        let game_api: &'static GameApiContext = Box::leak(Box::new(GameApiContext::new(&host)));
        GAME_API_CTX.store(
            game_api as *const GameApiContext as usize,
            Ordering::Release,
        );
        let api = GameApi {
            ctx: game_api as *const GameApiContext as *mut (),
            player_info,
            player_get_health,
            player_set_health,
            object_exists,
            player_handle,
            object_handle,
        };
        if let Err(error) = host.set_game_api(api) {
            crate::log(format!("SLForge disabled: {error}"));
            let _ = host.shutdown();
            return None;
        }
        if let Err(error) = attach(server.plugin_events(), &host) {
            crate::log(format!("SLForge disabled: {error}"));
            if let Err(error) = host.shutdown() {
                crate::log(format!("SLForge shutdown: {error}"));
            }
            return None;
        }
        match std::fs::read_dir(&settings.plugins) {
            Ok(entries) => {
                let mut paths: Vec<_> = entries
                    .filter_map(Result::ok)
                    .map(|entry| entry.path())
                    .filter(|path| path.is_dir() && path.join("plugin.json").is_file())
                    .collect();
                paths.sort();
                for path in paths {
                    let result = path
                        .canonicalize()
                        .map_err(|e| e.to_string())
                        .and_then(|path| {
                            let path = path.to_str().ok_or("plugin path is not UTF-8")?;
                            host.command(1, path)
                        });
                    match result {
                        Ok(()) => crate::log(format!("SLForge loaded {}", path.display())),
                        Err(error) => crate::log(format!(
                            "SLForge failed to load {}: {error}",
                            path.display()
                        )),
                    }
                }
            }
            Err(error) => crate::log(format!("SLForge plugin directory: {error}")),
        }
        Some(Self {
            host,
            plugins: settings.plugins.clone(),
            game_api,
        })
    }

    pub fn command(&self, command: &str) -> bool {
        let mut words = command.split_whitespace();
        if words.next() != Some("slforge") {
            return false;
        }
        let request = match (words.next(), words.next(), words.next()) {
            (Some("list"), None, None) => Ok((4, ".".to_string())),
            (Some("reload"), Some(id), None) => Ok((3, id.to_string())),
            (Some("unload"), Some(id), None) => Ok((2, id.to_string())),
            (Some("load"), Some(name), None) => plugin_directory(&self.plugins, name)
                .and_then(|path| path.to_str().map(|s| (1, s.to_string())).ok_or("plugin path is not UTF-8".into())),
            _ => Err("Usage: slforge list | slforge load <directory> | slforge reload <id> | slforge unload <id>".into()),
        };
        match request.and_then(|(operation, arg)| self.host.command(operation, &arg)) {
            Ok(()) => crate::log("SLForge command succeeded"),
            Err(error) => crate::log(format!("SLForge: {error}")),
        }
        true
    }

    pub fn enter_game_api(
        &self,
        session: &mut Session,
        world: &mut World,
        server: &mut MirrorServer,
        players: &Players,
        now: f64,
    ) {
        self.game_api.set(session, world, server, players, now);
    }

    pub fn exit_game_api(&self) {
        self.game_api.clear();
    }

    pub fn note_player_added(&self, conn: i32) -> u32 {
        self.game_api.note_player_added(conn)
    }

    pub fn note_player_removed(&self, conn: i32) {
        self.game_api.note_player_removed(conn);
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        // Close the manual game-state window before managed teardown can reenter Rust.
        self.game_api.clear();
        if let Err(error) = self.host.shutdown() {
            crate::log(format!("SLForge shutdown: {error}"));
        }
    }
}

fn plugin_directory(root: &Path, name: &str) -> Result<PathBuf, String> {
    let mut parts = Path::new(name).components();
    if !matches!(parts.next(), Some(Component::Normal(_))) || parts.next().is_some() {
        return Err("plugin directory must be a single name".into());
    }
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let path = root.join(name).canonicalize().map_err(|e| e.to_string())?;
    if path.parent() != Some(root.as_path()) || !path.join("plugin.json").is_file() {
        return Err("plugin directory must be a direct child with plugin.json".into());
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_load_rejects_paths_instead_of_single_directory_names() {
        let root = Path::new(".");
        assert!(plugin_directory(root, "..").is_err());
        assert!(plugin_directory(root, "a/b").is_err());
        assert!(plugin_directory(root, "").is_err());
    }

    #[test]
    fn player_handles_are_rejected_after_removal() {
        let mut handles = HandleRegistry::default();
        assert_eq!(handles.player_generation(7), 1);
        let handle = handles.player_handle(7).unwrap();
        assert!(handles.validate_player(handle));
        handles.bump_player(7);
        assert!(!handles.validate_player(handle));
        assert_ne!(handles.player_handle(7).unwrap(), handle);
        assert!(handles.player_handle(-1).is_none());
        assert!(!handles.validate_player(Handle {
            id: u32::MAX,
            generation: 1
        }));
    }

    #[test]
    fn object_handles_are_retired_when_the_object_disappears() {
        let mut handles = HandleRegistry::default();
        assert_eq!(handles.object_handle(42), handles.object_handle(42));
        let stale = handles.object_handle(42);
        assert!(handles.validate_object(stale));
        handles.retire_object(42);
        assert!(!handles.validate_object(stale));
        assert_ne!(handles.object_handle(42), stale);
        // Unknown ids never gain a generation, so forged handles stay invalid.
        assert!(!handles.validate_object(Handle {
            id: 99,
            generation: 1
        }));
    }

    #[test]
    fn nested_api_calls_are_rejected_without_aliasing() {
        let slot = CallSlot::default();
        let guard = slot.enter().unwrap();
        assert!(slot.enter().is_none());
        drop(guard);
        assert!(slot.enter().is_some());
    }

    #[test]
    fn game_api_context_is_not_thread_safe_by_type() {
        static_assertions::assert_not_impl_any!(GameApiContext: Send, Sync);
    }
}
