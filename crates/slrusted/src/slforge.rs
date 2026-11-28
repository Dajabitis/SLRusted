//! In-process managed plugin lifecycle; game state remains owned by Rust.
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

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

pub struct GameApiContext {
    host: Arc<Host>,
    state: AtomicU8,
    session: *mut Session,
    world: *mut World,
    server: *mut MirrorServer,
    players: *const Players,
    now: f64,
    player_generations: HashMap<u32, u32>,
    object_generations: HashMap<u32, u32>,
}

// SAFETY: only accessed on the server thread; raw pointers are set/cleared around safe sections.
unsafe impl Send for GameApiContext {}
unsafe impl Sync for GameApiContext {}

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
            object_generations: HashMap::new(),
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

    fn player_generation(&mut self, conn: i32) -> u32 {
        *self.player_generations.entry(conn as u32).or_insert(1)
    }

    fn bump_player(&mut self, conn: i32) {
        let entry = self.player_generations.entry(conn as u32).or_insert(1);
        *entry = entry.saturating_add(1).max(1);
    }
}

unsafe fn game_ctx<'a>(ctx: *mut ()) -> Option<&'a mut GameApiContext> {
    if ctx.is_null() {
        return None;
    }
    // SAFETY: caller guarantees ctx is either null or a valid GameApiContext pointer.
    Some(unsafe { &mut *(ctx as *mut GameApiContext) })
}

fn check_ready(api: &GameApiContext) -> i32 {
    if !api.host.game_state_allowed() {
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
        let Some(&generation) = api.player_generations.get(&handle.id) else {
            return 2;
        };
        if generation != handle.generation {
            return 2;
        }
        let players = &*api.players;
        let Some(ph) = players.get(conn) else {
            return 2;
        };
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
        let Some(&generation) = api.player_generations.get(&handle.id) else {
            return 2;
        };
        if generation != handle.generation {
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
        let Some(&generation) = api.player_generations.get(&handle.id) else {
            return 2;
        };
        if generation != handle.generation {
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
        let Some(&generation) = api.object_generations.get(&handle.id) else {
            *out = 0;
            return 0;
        };
        if generation != handle.generation {
            *out = 0;
            return 0;
        }
        let world = &*api.world;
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
        let Some(&generation) = api.player_generations.get(&id) else {
            return 2;
        };
        let players = &*api.players;
        if players.get(connection_id).is_none() {
            return 2;
        }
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
        let generation = *api.object_generations.entry(net_id).or_insert(1);
        *out = Handle {
            id: net_id,
            generation,
        };
        0
    }))
    .unwrap_or(3)
}

struct ServiceContext {
    app: *mut GameApp,
    host: *const Host,
}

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
        if ctx.is_null() || out_written.is_null() {
            return 2;
        }
        *out_written = 0;
        let ctx = &mut *(ctx as *mut ServiceContext);
        let app = &mut *ctx.app;
        let service = match std::str::from_utf8(std::slice::from_raw_parts(
            service_ptr,
            service_len.max(0) as usize,
        )) {
            Ok(v) => v,
            Err(_) => return 2,
        };
        let method = match std::str::from_utf8(std::slice::from_raw_parts(
            method_ptr,
            method_len.max(0) as usize,
        )) {
            Ok(v) => v,
            Err(_) => return 2,
        };
        let args = std::slice::from_raw_parts(args_ptr, args_len.max(0) as usize);
        match app.call(service, version, method, args) {
            Ok(bytes) => write_out(out_ptr, out_len, out_written, &bytes, 0),
            Err(error) if error.code == "not_found" => {
                let host = &*ctx.host;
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
    .unwrap_or(2)
}

unsafe extern "C" fn service_drain(
    ctx: *mut (),
    out_ptr: *mut u8,
    out_len: i32,
    out_written: *mut i32,
) -> i32 {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        if ctx.is_null() || out_written.is_null() {
            return 2;
        }
        *out_written = 0;
        let ctx = &mut *(ctx as *mut ServiceContext);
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
        write_out(out_ptr, out_len, out_written, &out.into_bytes(), 0)
    }))
    .unwrap_or(2)
}

unsafe fn write_out(
    out_ptr: *mut u8,
    out_len: i32,
    out_written: *mut i32,
    bytes: &[u8],
    status: i32,
) -> i32 {
    let len = bytes.len() as i32;
    if out_len < len || out_ptr.is_null() {
        // SAFETY: out_written is checked non-null by caller.
        unsafe { *out_written = len };
        return 3;
    }
    // SAFETY: caller guarantees valid output buffer of out_len bytes.
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), out_ptr, bytes.len()) };
    // SAFETY: out_written is checked non-null by caller.
    unsafe { *out_written = len };
    status
}

pub struct Runtime {
    host: Arc<Host>,
    plugins: PathBuf,
    _app: Box<GameApp>,
    _service_ctx: Box<ServiceContext>,
    game_api: Box<GameApiContext>,
}

impl Runtime {
    pub fn start(settings: &SlForgeSettings, server: &mut MirrorServer) -> Option<Self> {
        if !settings.enabled {
            return None;
        }
        let mut app = Box::new(GameApp::default());
        if let Err(error) = slforge_modules::register_builtin_modules(&mut app) {
            crate::log(format!("SLForge disabled: {error}"));
            return None;
        }
        let mut service_ctx = Box::new(ServiceContext {
            app: (&mut *app as *mut GameApp),
            host: std::ptr::null(),
        });
        let service_ctx_ptr = (&mut *service_ctx as *mut ServiceContext).cast::<()>();
        let dispatch = Some((
            service_call as ServiceCallFn,
            service_drain as ServiceDrainFn,
            service_ctx_ptr,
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
        service_ctx.host = Arc::as_ptr(&host);
        let mut game_api = Box::new(GameApiContext::new(Arc::clone(&host)));
        let game_api_ptr = (&mut *game_api as *mut GameApiContext).cast::<()>();
        let api = GameApi {
            ctx: game_api_ptr,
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
            _app: app,
            _service_ctx: service_ctx,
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
        &mut self,
        session: &mut Session,
        world: &mut World,
        server: &mut MirrorServer,
        players: &Players,
        now: f64,
    ) {
        self.game_api.set(session, world, server, players, now);
    }

    pub fn exit_game_api(&mut self) {
        self.game_api.clear();
    }
    pub fn note_player_added(&mut self, conn: i32) -> u32 {
        self.game_api.player_generation(conn)
    }
    pub fn note_player_removed(&mut self, conn: i32) {
        self.game_api.bump_player(conn);
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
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
}
