//! In-process managed plugin lifecycle; game state remains owned by Rust.
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::ThreadId;

use sl_config::SlForgeSettings;
use sl_game::players::Players;
use sl_game::session::Session;
use sl_net::MirrorServer;
use sl_net::world::World;
use slforge_inprocess::production::{
    GameApi, Handle, Host, PlayerInfo, ServiceCallFn, ServiceDrainFn, attach,
};
use slforge_modules::{GameApp, abi};

#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum ApiState {
    Unavailable = 0,
    Ready = 1,
}

/// A single SLForge runtime may exist per process. A second live `Runtime::start`
/// is rejected instead of replacing borrowed game-state pointers underneath it.
static RUNTIME_ACTIVE: AtomicBool = AtomicBool::new(false);
static RUNTIME_OWNER: Mutex<Option<ThreadId>> = Mutex::new(None);

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

fn claim_runtime() -> bool {
    let mut owner = lock(&RUNTIME_OWNER);
    if RUNTIME_ACTIVE
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return false;
    }
    *owner = Some(std::thread::current().id());
    true
}

fn release_runtime() {
    let mut owner = lock(&RUNTIME_OWNER);
    RUNTIME_ACTIVE.store(false, Ordering::Release);
    *owner = None;
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TokenKind {
    Service,
    Game,
}

/// Small opaque ABI token. It holds no game graph: only a pointer and a generation.
struct ContextToken {
    kind: TokenKind,
    ptr: usize,
    generation: u64,
}

struct TokenRecord {
    ptr: usize,
    context_ptr: usize,
    generation: u64,
    kind: TokenKind,
    valid: bool,
}

static TOKENS: Mutex<Vec<TokenRecord>> = Mutex::new(Vec::new());
static TOKEN_GENERATION: AtomicU64 = AtomicU64::new(1);
const MAX_TOKENS: usize = 16;

fn issue_token(kind: TokenKind, ptr: usize) -> Result<*mut (), String> {
    let mut tokens = lock(&TOKENS);
    if tokens.len() >= MAX_TOKENS {
        return Err("SLForge token table exhausted".into());
    }
    let generation = TOKEN_GENERATION.fetch_add(1, Ordering::AcqRel);
    let token = Box::into_raw(Box::new(ContextToken {
        kind,
        ptr,
        generation,
    }));
    tokens.push(TokenRecord {
        ptr: token as usize,
        context_ptr: ptr,
        generation,
        kind,
        valid: true,
    });
    Ok(token.cast::<()>())
}

/// Resolve a token without dereferencing it first. Stale pointers are rejected by address.
fn resolve_token(token: *mut (), kind: TokenKind) -> Option<usize> {
    if token.is_null() {
        return None;
    }
    let address = token as usize;
    let tokens = lock(&TOKENS);
    let record = tokens
        .iter()
        .find(|entry| entry.ptr == address && entry.valid && entry.kind == kind)?;
    // SAFETY: `issue_token` allocated this address and a valid record keeps it alive.
    let value = unsafe { &*(token as *const ContextToken) };
    (value.kind == kind && value.generation == record.generation && value.ptr == record.context_ptr)
        .then_some(value.ptr)
}

fn invalidate_tokens() {
    let mut tokens = lock(&TOKENS);
    for record in tokens.iter_mut() {
        record.valid = false;
        // SAFETY: every record was allocated by `issue_token` and stays allocated so that a
        // stale managed pointer can be rejected by address instead of being dereferenced.
        let value = unsafe { &mut *(record.ptr as *mut ContextToken) };
        value.ptr = 0;
    }
}

pub struct GameApiContext {
    host: Arc<Host>,
    state: AtomicU8,
    session: *mut Session,
    world: *mut World,
    server: *mut MirrorServer,
    players: *const Players,
    now: f64,
    player_generations: HashMap<u32, u32>,
}

impl GameApiContext {
    fn new(host: Arc<Host>) -> Self {
        Self {
            host,
            state: AtomicU8::new(ApiState::Unavailable as u8),
            session: std::ptr::null_mut(),
            world: std::ptr::null_mut(),
            server: std::ptr::null_mut(),
            players: std::ptr::null(),
            now: 0.0,
            player_generations: HashMap::new(),
        }
    }

    fn set(
        &mut self,
        session: &mut Session,
        world: &mut World,
        server: &mut MirrorServer,
        players: &Players,
        now: f64,
    ) {
        self.session = session as *mut Session;
        self.world = world as *mut World;
        self.server = server as *mut MirrorServer;
        self.players = players as *const Players;
        self.now = now;
        self.state.store(ApiState::Ready as u8, Ordering::Release);
    }

    fn clear(&mut self) {
        self.state
            .store(ApiState::Unavailable as u8, Ordering::Release);
        self.session = std::ptr::null_mut();
        self.world = std::ptr::null_mut();
        self.server = std::ptr::null_mut();
        self.players = std::ptr::null();
        self.now = 0.0;
    }

    /// Combines the world identity epoch with a per-connection disconnect counter.
    fn player_generation(&mut self, conn: i32) -> u32 {
        let epoch = unsafe { self.world_epoch() };
        let bump = *self.player_generations.entry(conn as u32).or_insert(1);
        (epoch as u32).wrapping_add(bump)
    }

    /// # Safety
    /// The owner thread must have published a live `World` via `set`.
    unsafe fn world_epoch(&self) -> u64 {
        if self.world.is_null() {
            return 0;
        }
        // SAFETY: see the function contract.
        unsafe { (*self.world).lifecycle_epoch() }
    }

    fn bump_player(&mut self, conn: i32) {
        let entry = self.player_generations.entry(conn as u32).or_insert(1);
        *entry = entry.saturating_add(1).max(1);
    }
}

/// `ctx` is an opaque token, never a raw game-state pointer.
fn game_ctx<'a>(ctx: *mut ()) -> Option<&'a mut GameApiContext> {
    let ptr = resolve_token(ctx, TokenKind::Game)?;
    if ptr == 0 {
        return None;
    }
    // SAFETY: the token registry proves this pointer belongs to a live GameApiContext.
    Some(unsafe { &mut *(ptr as *mut GameApiContext) })
}

fn check_ready(api: &GameApiContext) -> i32 {
    if api.host.check().is_err() || !api.host.game_state_allowed() {
        return 1;
    }
    if api.state.load(Ordering::Acquire) != ApiState::Ready as u8 {
        return 1;
    }
    0
}

unsafe extern "C" fn player_info(ctx: *mut (), handle: Handle, out: *mut PlayerInfo) -> i32 {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        let Some(api) = game_ctx(ctx) else {
            return 2;
        };
        let rc = check_ready(api);
        if rc != 0 {
            return rc;
        }
        if out.is_null() {
            return 3;
        }
        let conn = handle.id as i32;
        if conn < 0 || api.player_generation(conn) != handle.generation {
            return 2;
        }
        let players = &*api.players;
        let Some(ph) = players.get(conn) else {
            return 2;
        };
        let world = &*api.world;
        if world.player(conn) != Some(ph.net_id) {
            return 2;
        }
        *out = PlayerInfo {
            connection_id: conn,
            net_id: ph.net_id,
            player_id: ph.player_id,
            exists: 1,
        };
        0
    }))
    .unwrap_or(3)
}

unsafe extern "C" fn player_get_health(ctx: *mut (), handle: Handle, out: *mut f32) -> i32 {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        let Some(api) = game_ctx(ctx) else {
            return 2;
        };
        let rc = check_ready(api);
        if rc != 0 {
            return rc;
        }
        if out.is_null() {
            return 3;
        }
        let conn = handle.id as i32;
        if conn < 0 || api.player_generation(conn) != handle.generation {
            return 2;
        }
        let world = &*api.world;
        let players = &*api.players;
        let Some(net_id) = world.player(conn) else {
            return 2;
        };
        if players.get(conn).map(|player| player.net_id) != Some(net_id) {
            return 2;
        }
        let session = &*api.session;
        let Some(stats) = session.health(conn) else {
            return 2;
        };
        *out = stats.health;
        0
    }))
    .unwrap_or(3)
}

unsafe extern "C" fn player_set_health(ctx: *mut (), handle: Handle, value: f32) -> i32 {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        let Some(api) = game_ctx(ctx) else {
            return 2;
        };
        let rc = check_ready(api);
        if rc != 0 {
            return rc;
        }
        if !value.is_finite() || value < 0.0 {
            return 3;
        }
        let conn = handle.id as i32;
        if conn < 0 || api.player_generation(conn) != handle.generation {
            return 2;
        }
        let world = &*api.world;
        let players = &*api.players;
        let Some(net_id) = world.player(conn) else {
            return 2;
        };
        if players.get(conn).map(|player| player.net_id) != Some(net_id) {
            return 2;
        }
        let session = &mut *api.session;
        let server = &mut *api.server;
        let players = &*api.players;
        let now = api.now;
        if !session.set_health(conn, value, players, server, now) {
            return 2;
        }
        0
    }))
    .unwrap_or(3)
}

unsafe extern "C" fn object_exists(ctx: *mut (), handle: Handle, out: *mut i32) -> i32 {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        let Some(api) = game_ctx(ctx) else {
            return 2;
        };
        let rc = check_ready(api);
        if rc != 0 {
            return rc;
        }
        if out.is_null() {
            return 3;
        }
        let world = &*api.world;
        if (world.lifecycle_epoch() as u32) != handle.generation {
            *out = 0;
            return 0;
        }
        *out = i32::from(world.get(handle.id).is_some());
        0
    }))
    .unwrap_or(3)
}

unsafe extern "C" fn player_handle(ctx: *mut (), connection_id: i32, out: *mut Handle) -> i32 {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        let Some(api) = game_ctx(ctx) else {
            return 2;
        };
        let rc = check_ready(api);
        if rc != 0 {
            return rc;
        }
        if out.is_null() || connection_id < 0 {
            return 3;
        }
        let id = connection_id as u32;
        let world = &*api.world;
        let players = &*api.players;
        if world.player(connection_id).is_none() || players.get(connection_id).is_none() {
            return 2;
        }
        let generation = api.player_generation(connection_id);
        *out = Handle { id, generation };
        0
    }))
    .unwrap_or(3)
}

unsafe extern "C" fn object_handle(ctx: *mut (), net_id: u32, out: *mut Handle) -> i32 {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        let Some(api) = game_ctx(ctx) else {
            return 2;
        };
        let rc = check_ready(api);
        if rc != 0 {
            return rc;
        }
        if out.is_null() || net_id == 0 {
            return 3;
        }
        let world = &*api.world;
        if world.get(net_id).is_none() {
            return 2;
        }
        *out = Handle {
            id: net_id,
            generation: world.lifecycle_epoch() as u32,
        };
        0
    }))
    .unwrap_or(3)
}

struct ServiceContext {
    app: *mut GameApp,
    host: Option<Arc<Host>>,
    /// A mutation that returned "output too small". The retry returns these bytes instead of
    /// calling the service again. Keyed by the exact validated input.
    pending: Option<(Vec<u8>, i32, Vec<u8>)>,
}

impl Default for ServiceContext {
    fn default() -> Self {
        Self {
            app: std::ptr::null_mut(),
            host: None,
            pending: None,
        }
    }
}

const MAX_INPUT: usize = 1024 * 1024;
const MANAGED_OUTPUT_MAX: usize = 1024 * 1024;

/// Resolve the opaque service token before touching any raw pointer.
fn service_ctx(token: *mut ()) -> Option<&'static mut ServiceContext> {
    let ptr = resolve_token(token, TokenKind::Service)?;
    if ptr == 0 {
        return None;
    }
    // SAFETY: the token registry proves this pointer belongs to a live ServiceContext.
    Some(unsafe { &mut *(ptr as *mut ServiceContext) })
}

/// Validate a native byte span. Empty spans use a dangling-but-aligned slice, never a null one.
unsafe fn input_bytes<'a>(ptr: *const u8, len: i32) -> Option<&'a [u8]> {
    if !(0..=MAX_INPUT as i32).contains(&len) {
        return None;
    }
    if len == 0 {
        return Some(&[]);
    }
    if ptr.is_null() {
        return None;
    }
    // SAFETY: the caller owns this buffer for the whole synchronous call.
    Some(unsafe { std::slice::from_raw_parts(ptr, len as usize) })
}

fn service_key(service: &str, version: u32, method: &str, args: &[u8]) -> Vec<u8> {
    let mut key = Vec::with_capacity(12 + service.len() + method.len() + args.len());
    key.extend_from_slice(&(service.len() as u32).to_le_bytes());
    key.extend_from_slice(service.as_bytes());
    key.extend_from_slice(&version.to_le_bytes());
    key.extend_from_slice(&(method.len() as u32).to_le_bytes());
    key.extend_from_slice(method.as_bytes());
    key.extend_from_slice(args);
    key
}

/// Copy a response to the managed buffer, or cache it for the retry after status 3.
unsafe fn finish_service(
    ctx: &mut ServiceContext,
    key: Vec<u8>,
    out_ptr: *mut u8,
    out_len: i32,
    out_written: *mut i32,
    bytes: &[u8],
    status: i32,
) -> i32 {
    let required = bytes.len() as i32;
    if out_len < 0 || (!bytes.is_empty() && out_ptr.is_null()) || out_len < required {
        // SAFETY: the caller checked that out_written is a live writable i32.
        unsafe { *out_written = required };
        ctx.pending = Some((key, status, bytes.to_vec()));
        return 3;
    }
    if !bytes.is_empty() {
        // SAFETY: the caller supplies a writable buffer of at least `bytes.len()` bytes.
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), out_ptr, bytes.len()) };
    }
    // SAFETY: the caller checked that out_written is a live writable i32.
    unsafe { *out_written = required };
    ctx.pending = None;
    status
}

unsafe extern "C" fn service_call(
    token: *mut (),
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
        if out_written.is_null() {
            return 2;
        }
        *out_written = 0;
        let Some(ctx) = service_ctx(token) else {
            return 2;
        };
        if ctx
            .host
            .as_ref()
            .map(|host| host.check().is_err())
            .unwrap_or(true)
        {
            return 2;
        }
        // Empty service/method names and null non-empty spans are rejected before any mutation.
        if service_len <= 0 || method_len <= 0 || args_len < 0 {
            return 2;
        }
        let Some(service_bytes) = input_bytes(service_ptr, service_len) else {
            return 2;
        };
        let Some(method_bytes) = input_bytes(method_ptr, method_len) else {
            return 2;
        };
        let Some(args) = input_bytes(args_ptr, args_len) else {
            return 2;
        };
        let Ok(service) = std::str::from_utf8(service_bytes) else {
            return 2;
        };
        let Ok(method) = std::str::from_utf8(method_bytes) else {
            return 2;
        };
        let key = service_key(service, version, method, args);

        // Managed SDK retries status 3 with a larger buffer. Applying the service twice would
        // duplicate mutations, so a retry with the identical input only copies the cached bytes.
        if let Some((pending_key, pending_status, pending_bytes)) = ctx.pending.as_ref() {
            if *pending_key == key {
                let (status, bytes) = (*pending_status, pending_bytes.clone());
                return finish_service(ctx, key, out_ptr, out_len, out_written, &bytes, status);
            }
            ctx.pending = None;
        }

        let app = &mut *ctx.app;
        match app.call(service, version, method, args) {
            Ok(bytes) => finish_service(ctx, key, out_ptr, out_len, out_written, &bytes, 0),
            Err(error) if error.code == "not_found" => {
                let Some(host) = ctx.host.as_ref() else {
                    return 2;
                };
                let mut buffer = vec![0u8; MANAGED_OUTPUT_MAX];
                let mut written = 0i32;
                // SAFETY: the managed host validates its inputs and catches exceptions.
                let status = host.call_managed_service(
                    service_ptr,
                    service_len,
                    version,
                    method_ptr,
                    method_len,
                    args_ptr,
                    args_len,
                    buffer.as_mut_ptr(),
                    buffer.len() as i32,
                    &mut written,
                );
                let len = (written.max(0) as usize).min(buffer.len());
                if status == 0 || status == 1 {
                    finish_service(
                        ctx,
                        key,
                        out_ptr,
                        out_len,
                        out_written,
                        &buffer[..len],
                        status,
                    )
                } else {
                    // A response larger than the managed cap cannot be retried by the SDK.
                    *out_written = written;
                    status
                }
            }
            Err(error) => {
                let mut out = abi::Writer::default();
                let _ = out.string(&error.code);
                let _ = out.string(&error.message);
                let bytes = out.into_bytes();
                finish_service(ctx, key, out_ptr, out_len, out_written, &bytes, 1)
            }
        }
    }))
    .unwrap_or(2)
}

unsafe extern "C" fn service_drain(
    token: *mut (),
    out_ptr: *mut u8,
    out_len: i32,
    out_written: *mut i32,
) -> i32 {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        if out_written.is_null() {
            return 2;
        }
        *out_written = 0;
        let Some(ctx) = service_ctx(token) else {
            return 2;
        };
        if ctx
            .host
            .as_ref()
            .map(|host| host.check().is_err())
            .unwrap_or(true)
        {
            return 2;
        }
        let app = &mut *ctx.app;
        let events = app.drain_events();
        let mut out = abi::Writer::default();
        out.u32(events.len() as u32);
        for event in events {
            let _ = out.string(&event.service);
            out.u32(event.version);
            let _ = out.string(&event.name);
            out.u32(event.payload.len() as u32);
            out.bytes_mut_extend(&event.payload);
        }
        let bytes = out.into_bytes();
        let key = Vec::new();
        finish_service(ctx, key, out_ptr, out_len, out_written, &bytes, 0)
    }))
    .unwrap_or(2)
}

pub struct Runtime {
    host: Option<Arc<Host>>,
    plugins: PathBuf,
    app: Option<Box<GameApp>>,
    service_ctx: Option<Box<ServiceContext>>,
    game_api: Option<Box<GameApiContext>>,
    shutdown: bool,
}

impl Runtime {
    pub fn start(settings: &SlForgeSettings, server: &mut MirrorServer) -> Option<Self> {
        if !settings.enabled {
            return None;
        }
        if !claim_runtime() {
            crate::log("SLForge disabled: a runtime is already active");
            return None;
        }
        let mut app = Box::new(GameApp::default());
        if let Err(error) = slforge_modules::register_builtin_modules(&mut app) {
            crate::log(format!("SLForge disabled: {error}"));
            release_runtime();
            return None;
        }
        let mut service_ctx = Box::new(ServiceContext {
            app: (&mut *app as *mut GameApp),
            host: None,
            pending: None,
        });
        let service_ptr = (&mut *service_ctx as *mut ServiceContext) as usize;
        let service_token = match issue_token(TokenKind::Service, service_ptr) {
            Ok(token) => token,
            Err(error) => {
                crate::log(format!("SLForge disabled: {error}"));
                release_runtime();
                return None;
            }
        };
        let dispatch = Some((
            service_call as ServiceCallFn,
            service_drain as ServiceDrainFn,
            service_token,
        ));
        let host = match (|| -> Result<Arc<Host>, String> {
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
        })() {
            Ok(host) => host,
            Err(error) => {
                crate::log(format!("SLForge disabled: {error}"));
                invalidate_tokens();
                release_runtime();
                return None;
            }
        };
        service_ctx.host = Some(Arc::clone(&host));
        let mut game_api = Box::new(GameApiContext::new(Arc::clone(&host)));
        let game_ptr = (&mut *game_api as *mut GameApiContext) as usize;
        let game_token = match issue_token(TokenKind::Game, game_ptr) {
            Ok(token) => token,
            Err(error) => {
                crate::log(format!("SLForge disabled: {error}"));
                invalidate_tokens();
                let _ = host.shutdown();
                release_runtime();
                return None;
            }
        };
        let api = GameApi {
            ctx: game_token,
            player_info,
            player_get_health,
            player_set_health,
            object_exists,
            player_handle,
            object_handle,
        };
        if let Err(error) = host.set_game_api(api) {
            crate::log(format!("SLForge disabled: {error}"));
            invalidate_tokens();
            let _ = host.shutdown();
            release_runtime();
            return None;
        }
        if let Err(error) = attach(server.plugin_events(), &host) {
            crate::log(format!("SLForge disabled: {error}"));
            invalidate_tokens();
            if let Err(error) = host.shutdown() {
                crate::log(format!("SLForge shutdown: {error}"));
            }
            release_runtime();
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
            host: Some(host),
            plugins: settings.plugins.clone(),
            app: Some(app),
            service_ctx: Some(service_ctx),
            game_api: Some(game_api),
            shutdown: false,
        })
    }

    /// Idempotent. Dropping the runtime, a failed reload and an explicit command all take
    /// the same path, leaving no live token or game-state pointer behind.
    pub fn shutdown(&mut self) {
        if self.shutdown {
            return;
        }
        self.shutdown = true;
        if let Some(mut game_api) = self.game_api.take() {
            game_api.clear();
        }
        invalidate_tokens();
        if let Some(host) = self.host.as_ref()
            && let Err(error) = host.shutdown()
        {
            crate::log(format!("SLForge shutdown: {error}"));
        }
        // Dropping these ends every borrow of game state and releases the managed host graph.
        self.service_ctx = None;
        self.host = None;
        self.app = None;
        release_runtime();
    }

    pub fn command(&self, command: &str) -> bool {
        let mut words = command.split_whitespace();
        if words.next() != Some("slforge") {
            return false;
        }
        if self.shutdown {
            crate::log("SLForge: runtime is shut down");
            return true;
        }
        let request = match (words.next(), words.next(), words.next()) {
            (Some("list"), None, None) => Ok((4, ".".to_string())),
            (Some("reload"), Some(id), None) => module_id(id).map(|id| (3, id.to_string())),
            (Some("unload"), Some(id), None) => module_id(id).map(|id| (2, id.to_string())),
            (Some("load"), Some(name), None) => plugin_directory(&self.plugins, name)
                .and_then(|path| path.to_str().map(|s| (1, s.to_string())).ok_or("plugin path is not UTF-8".into())),
            _ => Err("Usage: slforge list | slforge load <directory> | slforge reload <id> | slforge unload <id>".into()),
        };
        let result = self
            .host
            .as_ref()
            .ok_or_else(|| "runtime is shut down".to_string())
            .and_then(|host| request.and_then(|(operation, arg)| host.command(operation, &arg)));
        match result {
            Ok(()) => crate::log("SLForge command succeeded"),
            Err(error) => crate::log(format!("SLForge: {error}")),
        }
        true
    }

    pub fn enter_game_api(
        &mut self,
        session: &mut Session,
        world: &mut World,
        server: &mut MirrorServer,
        players: &Players,
        now: f64,
    ) {
        if let Some(game_api) = self.game_api.as_mut() {
            game_api.set(session, world, server, players, now);
        }
    }

    pub fn exit_game_api(&mut self) {
        if let Some(game_api) = self.game_api.as_mut() {
            game_api.clear();
        }
    }
    pub fn note_player_added(&mut self, conn: i32) -> u32 {
        self.game_api
            .as_mut()
            .map(|api| api.player_generation(conn))
            .unwrap_or(1)
    }
    pub fn note_player_removed(&mut self, conn: i32) {
        if let Some(game_api) = self.game_api.as_mut() {
            game_api.bump_player(conn);
        }
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn module_id(id: &str) -> Result<&str, String> {
    if id.is_empty() || id.len() > 128 || id.chars().any(char::is_whitespace) {
        return Err("module ID must be a non-empty single token".into());
    }
    Ok(id)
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
    fn token_registry_rejects_unknown_addresses() {
        assert!(resolve_token(std::ptr::null_mut(), TokenKind::Game).is_none());
        let bogus = std::ptr::dangling_mut::<()>();
        assert!(resolve_token(bogus, TokenKind::Service).is_none());
        let token = issue_token(TokenKind::Game, 0x2).expect("token");
        assert_eq!(resolve_token(token, TokenKind::Game), Some(0x2));
        assert!(resolve_token(token, TokenKind::Service).is_none());
    }

    #[test]
    fn native_input_spans_are_checked() {
        assert!(unsafe { input_bytes(std::ptr::null(), 0) }.is_some());
        assert!(unsafe { input_bytes(std::ptr::null(), 1) }.is_none());
        assert!(unsafe { input_bytes(std::ptr::null(), -1) }.is_none());
        let bytes = [1u8, 2];
        assert_eq!(unsafe { input_bytes(bytes.as_ptr(), 2) }, Some(&bytes[..]));
    }

    #[test]
    fn insufficient_response_is_cached_instead_of_reapplying_the_mutation() {
        let mut ctx = ServiceContext {
            app: std::ptr::null_mut(),
            host: None,
            pending: None,
        };
        let key = service_key("s", 1, "m", &[]);
        let mut written = 0i32;
        let mut small = [0u8; 2];
        let status = unsafe {
            finish_service(
                &mut ctx,
                key.clone(),
                small.as_mut_ptr(),
                small.len() as i32,
                &mut written,
                b"abc",
                0,
            )
        };
        assert_eq!(status, 3);
        assert_eq!(written, 3);
        assert!(ctx.pending.is_some());
        let mut exact = [0u8; 3];
        let status = unsafe {
            finish_service(
                &mut ctx,
                key,
                exact.as_mut_ptr(),
                exact.len() as i32,
                &mut written,
                b"abc",
                0,
            )
        };
        assert_eq!(status, 0);
        assert_eq!(&exact, b"abc");
        assert!(ctx.pending.is_none());
    }
}
