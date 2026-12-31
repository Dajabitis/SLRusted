//! In-process native and managed plugin lifecycle; game state remains owned by Rust.
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
#[cfg(test)]
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::ThreadId;

use sl_config::{SlForgeSettings, slforge::ManagedScope};
use sl_game::doors::Doors;
use sl_game::players::{NO_CONNECTION, Players};

pub(crate) mod gameplay;
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod greenfield;
mod native;
mod player_view_api;
mod private_point_light_api;
mod world_api;
use sl_game::session::Session;
use sl_net::MirrorServer;
use sl_net::world::World;
use slforge_host::game::{
    AmmoEntryV1, GameApi, Handle, InventoryEntryV1, ManagedServiceCallArgs, PLAYER_API_MAX_ENTRIES,
    PLAYER_API_MAX_TEXT, PlayerApiV1, PlayerInfo, PlayerStateV1,
};
use slforge_host::resources::{
    AccessDeclaration, AccessPermit, DispatchPhase, ResourceGate, ResourceId, is_valid_plugin_id,
};
use slforge_modules::{
    GameApp, abi,
    managed_v1::{NegotiatedServices, Reply},
};

#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum ApiState {
    Unavailable = 0,
    Ready = 1,
}

fn game_read_declaration() -> &'static AccessDeclaration {
    static DECL: OnceLock<AccessDeclaration> = OnceLock::new();
    DECL.get_or_init(|| {
        AccessDeclaration::read(
            DispatchPhase::OwnerCommand,
            "game_api_read",
            &[
                ResourceId::Session,
                ResourceId::World,
                ResourceId::Players,
                ResourceId::MirrorServer,
            ],
        )
    })
}

fn game_write_declaration() -> &'static AccessDeclaration {
    static DECL: OnceLock<AccessDeclaration> = OnceLock::new();
    DECL.get_or_init(|| {
        AccessDeclaration::read_write(
            DispatchPhase::OwnerCommand,
            "game_api_write",
            &[ResourceId::Players],
            &[
                ResourceId::Session,
                ResourceId::World,
                ResourceId::MirrorServer,
            ],
        )
    })
}

/// Coalesce the command gate's coarse resources into authoritative graph groups. The runtime
/// group also contains the owner-only plugin registry and service state used by console commands.
pub(crate) fn command_graph_accesses() -> Vec<sl_dependencies::ResourceAccess> {
    use sl_dependencies::{ResourceAccess, ResourceId as GraphId};
    use sl_game::resources::ResourceGroup;

    let groups = |resource| -> &'static [ResourceGroup] {
        match resource {
            ResourceId::Session => &ResourceGroup::ALL,
            ResourceId::World | ResourceId::MirrorServer => &[ResourceGroup::Network],
            ResourceId::Players => &[ResourceGroup::Player],
            ResourceId::GameApp
            | ResourceId::PluginRegistry
            | ResourceId::Config
            | ResourceId::PatchRegistry => &[ResourceGroup::Runtime],
        }
    };
    let mut accesses = std::collections::BTreeMap::new();
    for resource in game_read_declaration().reads.iter() {
        for group in groups(resource) {
            let id = GraphId::new(group.id());
            accesses.insert(id, ResourceAccess::read(id));
        }
    }
    for resource in game_write_declaration()
        .writes
        .iter()
        .chain([ResourceId::GameApp, ResourceId::PluginRegistry])
    {
        for group in groups(resource) {
            let id = GraphId::new(group.id());
            accesses.insert(id, ResourceAccess::write(id));
        }
    }
    accesses.into_values().collect()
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

#[derive(Clone, Copy)]
enum NativeCallKind {
    Game,
    Service,
}

thread_local! {
    static GAME_CALL_ACTIVE: Cell<bool> = const { Cell::new(false) };
    static SERVICE_CALL_ACTIVE: Cell<bool> = const { Cell::new(false) };
}

struct NativeCallGuard(NativeCallKind);

impl Drop for NativeCallGuard {
    fn drop(&mut self) {
        let flag = match self.0 {
            NativeCallKind::Game => &GAME_CALL_ACTIVE,
            NativeCallKind::Service => &SERVICE_CALL_ACTIVE,
        };
        let _ = flag.try_with(|active| active.set(false));
    }
}

/// Check thread ownership and reject reentry before creating any context reference.
fn enter_native_call(kind: NativeCallKind) -> Option<NativeCallGuard> {
    if *lock(&RUNTIME_OWNER) != Some(std::thread::current().id()) {
        return None;
    }
    let flag = match kind {
        NativeCallKind::Game => &GAME_CALL_ACTIVE,
        NativeCallKind::Service => &SERVICE_CALL_ACTIVE,
    };
    flag.try_with(|active| {
        if active.replace(true) {
            None
        } else {
            Some(NativeCallGuard(kind))
        }
    })
    .ok()
    .flatten()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TokenKind {
    Service,
    Game,
    #[cfg(all(
        feature = "greenfield-game-interop",
        target_arch = "x86_64",
        target_endian = "little"
    ))]
    EventInterest,
}

#[derive(Clone)]
enum TokenContext {
    Service(Rc<RefCell<ServiceContext>>),
    Game(Rc<RefCell<GameApiContext>>),
    #[cfg(all(
        feature = "greenfield-game-interop",
        target_arch = "x86_64",
        target_endian = "little"
    ))]
    EventInterest(std::sync::Weak<std::sync::atomic::AtomicU64>),
}

impl TokenContext {
    fn kind(&self) -> TokenKind {
        match self {
            Self::Service(_) => TokenKind::Service,
            Self::Game(_) => TokenKind::Game,
            #[cfg(all(
                feature = "greenfield-game-interop",
                target_arch = "x86_64",
                target_endian = "little"
            ))]
            Self::EventInterest(_) => TokenKind::EventInterest,
        }
    }
}

struct TokenRecord {
    id: usize,
    context: TokenContext,
}

thread_local! {
    // Context ownership never leaves the owner thread. Callbacks use checked dynamic borrows.
    static TOKENS: RefCell<Vec<TokenRecord>> = const { RefCell::new(Vec::new()) };
}
static NEXT_TOKEN_ID: AtomicUsize = AtomicUsize::new(1);
const MAX_TOKENS: usize = 16;

fn fresh_context_token() -> Result<*mut (), String> {
    let id = NEXT_TOKEN_ID
        .try_update(Ordering::AcqRel, Ordering::Acquire, |id| id.checked_add(1))
        .map_err(|_| "SLForge token IDs exhausted".to_string())?;
    // Both sides carry an owner ID in a pointer-sized ABI slot; neither dereferences it.
    Ok(std::ptr::without_provenance_mut(id))
}

fn issue_token(context: TokenContext) -> Result<*mut (), String> {
    TOKENS.with(|tokens| {
        let mut tokens = tokens.borrow_mut();
        if tokens.len() >= MAX_TOKENS {
            return Err("SLForge token table exhausted".into());
        }
        let token = fresh_context_token()?;
        tokens.push(TokenRecord {
            id: token.addr(),
            context,
        });
        Ok(token)
    })
}

/// Resolve a token without dereferencing it first. Stale pointers are rejected by address.
fn resolve_token(token: *mut (), kind: TokenKind) -> Option<TokenContext> {
    if token.is_null() {
        return None;
    }
    let address = token.addr();
    TOKENS.with(|tokens| {
        tokens
            .borrow()
            .iter()
            .find(|entry| entry.id == address && entry.context.kind() == kind)
            .map(|record| record.context.clone())
    })
}

fn invalidate_tokens() {
    TOKENS.with(|tokens| {
        let mut tokens = tokens.borrow_mut();
        #[cfg(all(
            feature = "greenfield-game-interop",
            target_arch = "x86_64",
            target_endian = "little"
        ))]
        for record in tokens.iter() {
            if let TokenContext::EventInterest(word) = &record.context {
                greenfield::interest::forget_publication(word);
            }
        }
        tokens.clear();
    });
}

// Never reuse an externally visible handle generation, including across runtime restarts.
static NEXT_HANDLE_GENERATION: AtomicU32 = AtomicU32::new(1);

#[derive(Default)]
struct HandleTable {
    /// Session world identity this table was minted under. Net IDs restart with a
    /// new World, so a table must never validate handles across worlds.
    world_id: u64,
    epoch: Option<u64>,
    players: HashMap<u32, (u32, u32)>, // connection -> (network ID, generation)
    objects: HashMap<u32, u32>,
}

impl HandleTable {
    /// Records the observed world epoch. The epoch bumps on every object destroy,
    /// so it must not clear the table: generations stay valid for live identities
    /// and stale entries are pruned against live state in `observe_world`.
    /// Generations are never reused, and net IDs are never reused within a World,
    /// so retaining an entry can never validate a different object.
    fn observe_epoch(&mut self, epoch: u64) {
        self.epoch = Some(epoch);
    }

    fn next_generation() -> Option<u32> {
        NEXT_HANDLE_GENERATION
            .try_update(Ordering::AcqRel, Ordering::Acquire, |id| id.checked_add(1))
            .ok()
    }

    fn player(&mut self, conn: u32, net_id: u32) -> Option<u32> {
        if let Some(&(existing_id, generation)) = self.players.get(&conn)
            && existing_id == net_id
        {
            return Some(generation);
        }
        let generation = Self::next_generation()?;
        self.players.insert(conn, (net_id, generation));
        Some(generation)
    }

    fn object(&mut self, net_id: u32) -> Option<u32> {
        if let Some(&generation) = self.objects.get(&net_id) {
            return Some(generation);
        }
        let generation = Self::next_generation()?;
        self.objects.insert(net_id, generation);
        Some(generation)
    }
}

pub struct GameApiContext {
    callbacks: Arc<slforge_host::callbacks::OwnerCallbacks>,
    state: AtomicU8,
    session: *mut Session,
    world: *mut World,
    doors: *mut Doors,
    server: *mut MirrorServer,
    players: *const Players,
    now: f64,
    handles: HandleTable,
    gate: ResourceGate,
}

impl GameApiContext {
    fn new(callbacks: Arc<slforge_host::callbacks::OwnerCallbacks>) -> Self {
        Self {
            callbacks,
            state: AtomicU8::new(ApiState::Unavailable as u8),
            session: std::ptr::null_mut(),
            world: std::ptr::null_mut(),
            doors: std::ptr::null_mut(),
            server: std::ptr::null_mut(),
            players: std::ptr::null(),
            now: 0.0,
            handles: HandleTable::default(),
            gate: ResourceGate::new(DispatchPhase::Dispatch),
        }
    }

    fn set(
        &mut self,
        session: &mut Session,
        world: &mut World,
        server: &mut MirrorServer,
        players: &Players,
        now: f64,
    ) -> Result<(), ()> {
        if self.gate.phase() != DispatchPhase::Dispatch {
            return Err(());
        }
        self.gate
            .set_phase(DispatchPhase::OwnerCommand)
            .map_err(|_| ())?;
        if self.handles.world_id != session.world_id() {
            self.handles = HandleTable {
                world_id: session.world_id(),
                ..HandleTable::default()
            };
        }
        self.session = session as *mut Session;
        self.world = world as *mut World;
        self.server = server as *mut MirrorServer;
        self.players = players as *const Players;
        self.now = now;
        self.state.store(ApiState::Ready as u8, Ordering::Release);
        Ok(())
    }

    fn clear(&mut self) -> Result<(), ()> {
        // Hide pointers first: even if a stray permit blocks the phase change, no later FFI call
        // can pass `check_ready` before the owner republishes a live context.
        self.state
            .store(ApiState::Unavailable as u8, Ordering::Release);
        self.session = std::ptr::null_mut();
        self.world = std::ptr::null_mut();
        self.doors = std::ptr::null_mut();
        self.server = std::ptr::null_mut();
        self.players = std::ptr::null();
        self.now = 0.0;
        self.gate.set_phase(DispatchPhase::Dispatch).map_err(|_| ())
    }

    /// Resource permit for one FFI operation. It rejects wrong-thread calls, wrong phases and
    /// a conflicting nested borrow before any game pointer is dereferenced.
    fn permit(&self, write: bool) -> Option<AccessPermit> {
        self.gate.try_access(if write {
            game_write_declaration()
        } else {
            game_read_declaration()
        })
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

    fn observe_world(&mut self) {
        // SAFETY: called only after `check_ready` under the owner-thread game guard.
        let epoch = unsafe { self.world_epoch() };
        if self.handles.epoch != Some(epoch) {
            self.handles.observe_epoch(epoch);
            // SAFETY: see the function contract; both pointers were published by `set`.
            unsafe {
                let players = &*self.players;
                let world = &*self.world;
                self.handles.players.retain(|conn, (net_id, _)| {
                    players
                        .get(*conn as i32)
                        .is_some_and(|p| p.net_id == *net_id)
                });
                self.handles
                    .objects
                    .retain(|id, _| world.get(*id).is_some());
            }
        }
    }
}

/// `ctx` is an opaque token, never a raw game-state pointer.
fn game_ctx(ctx: *mut ()) -> Option<Rc<RefCell<GameApiContext>>> {
    match resolve_token(ctx, TokenKind::Game)? {
        TokenContext::Game(context) => Some(context),
        _ => None,
    }
}

fn check_ready(api: &GameApiContext) -> i32 {
    if !api.callbacks.game_state_allowed() {
        return 1;
    }
    if api.state.load(Ordering::Acquire) != ApiState::Ready as u8 {
        return 1;
    }
    0
}

unsafe extern "C" fn player_info(ctx: *mut (), handle: Handle, out: *mut PlayerInfo) -> i32 {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        let Some(_guard) = enter_native_call(NativeCallKind::Game) else {
            return 1;
        };
        let Some(context) = game_ctx(ctx) else {
            // A bad/foreign token is a context failure, not a missing entity.
            return 1;
        };
        let Ok(mut api) = context.try_borrow_mut() else {
            return 1;
        };
        let rc = check_ready(&api);
        if rc != 0 {
            return rc;
        }
        let Some(_permit) = api.permit(false) else {
            return 1;
        };
        if out.is_null() {
            return 3;
        }
        let conn = handle.id as i32;
        if conn == NO_CONNECTION {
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
        api.observe_world();
        if api.handles.players.get(&handle.id) != Some(&(ph.net_id, handle.generation)) {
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
    .unwrap_or(5)
}

unsafe extern "C" fn player_get_health(ctx: *mut (), handle: Handle, out: *mut f32) -> i32 {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        let Some(_guard) = enter_native_call(NativeCallKind::Game) else {
            return 1;
        };
        let Some(context) = game_ctx(ctx) else {
            // A bad/foreign token is a context failure, not a missing entity.
            return 1;
        };
        let Ok(mut api) = context.try_borrow_mut() else {
            return 1;
        };
        let rc = check_ready(&api);
        if rc != 0 {
            return rc;
        }
        let Some(_permit) = api.permit(false) else {
            return 1;
        };
        if out.is_null() {
            return 3;
        }
        let conn = handle.id as i32;
        if conn == NO_CONNECTION {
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
        api.observe_world();
        if api.handles.players.get(&handle.id) != Some(&(net_id, handle.generation)) {
            return 2;
        }
        let session = &*api.session;
        let Some(stats) = session.health(conn) else {
            return 2;
        };
        *out = stats.health;
        0
    }))
    .unwrap_or(5)
}

unsafe extern "C" fn player_set_health(ctx: *mut (), handle: Handle, value: f32) -> i32 {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        let Some(_guard) = enter_native_call(NativeCallKind::Game) else {
            return 1;
        };
        let Some(context) = game_ctx(ctx) else {
            // A bad/foreign token is a context failure, not a missing entity.
            return 1;
        };
        let Ok(mut api) = context.try_borrow_mut() else {
            return 1;
        };
        let rc = check_ready(&api);
        if rc != 0 {
            return rc;
        }
        let Some(_permit) = api.permit(true) else {
            return 1;
        };
        if !value.is_finite() || value < 0.0 {
            return 3;
        }
        let conn = handle.id as i32;
        if conn == NO_CONNECTION {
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
        api.observe_world();
        if api.handles.players.get(&handle.id) != Some(&(net_id, handle.generation)) {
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
    .unwrap_or(5)
}

unsafe extern "C" fn object_exists(ctx: *mut (), handle: Handle, out: *mut i32) -> i32 {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        let Some(_guard) = enter_native_call(NativeCallKind::Game) else {
            return 1;
        };
        let Some(context) = game_ctx(ctx) else {
            // A bad/foreign token is a context failure, not a missing entity.
            return 1;
        };
        let Ok(mut api) = context.try_borrow_mut() else {
            return 1;
        };
        let rc = check_ready(&api);
        if rc != 0 {
            return rc;
        }
        let Some(_permit) = api.permit(false) else {
            return 1;
        };
        if out.is_null() {
            return 3;
        }
        let world = &*api.world;
        api.observe_world();
        *out = i32::from(
            api.handles.objects.get(&handle.id) == Some(&handle.generation)
                && world.get(handle.id).is_some(),
        );
        0
    }))
    .unwrap_or(5)
}

unsafe extern "C" fn player_handle(ctx: *mut (), connection_id: i32, out: *mut Handle) -> i32 {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        let Some(_guard) = enter_native_call(NativeCallKind::Game) else {
            return 1;
        };
        let Some(context) = game_ctx(ctx) else {
            // A bad/foreign token is a context failure, not a missing entity.
            return 1;
        };
        let Ok(mut api) = context.try_borrow_mut() else {
            return 1;
        };
        let rc = check_ready(&api);
        if rc != 0 {
            return rc;
        }
        let Some(_permit) = api.permit(false) else {
            return 1;
        };
        if out.is_null() || connection_id == NO_CONNECTION {
            return 3;
        }
        let id = connection_id as u32;
        let world = &*api.world;
        let players = &*api.players;
        let Some(net_id) = world.player(connection_id) else {
            return 2;
        };
        if players.get(connection_id).map(|p| p.net_id) != Some(net_id) {
            return 2;
        }
        api.observe_world();
        let Some(generation) = api.handles.player(id, net_id) else {
            return 2;
        };
        *out = Handle { id, generation };
        0
    }))
    .unwrap_or(5)
}

unsafe extern "C" fn object_handle(ctx: *mut (), net_id: u32, out: *mut Handle) -> i32 {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        let Some(_guard) = enter_native_call(NativeCallKind::Game) else {
            return 1;
        };
        let Some(context) = game_ctx(ctx) else {
            // A bad/foreign token is a context failure, not a missing entity.
            return 1;
        };
        let Ok(mut api) = context.try_borrow_mut() else {
            return 1;
        };
        let rc = check_ready(&api);
        if rc != 0 {
            return rc;
        }
        let Some(_permit) = api.permit(false) else {
            return 1;
        };
        if out.is_null() || net_id == 0 {
            return 3;
        }
        let world = &*api.world;
        if world.get(net_id).is_none() || world.private_visual_recipient(net_id).is_some() {
            // Private visuals are not generic network objects: never mint handles for them.
            return 2;
        }
        api.observe_world();
        let Some(generation) = api.handles.object(net_id) else {
            return 2;
        };
        *out = Handle {
            id: net_id,
            generation,
        };
        0
    }))
    .unwrap_or(5)
}

// Player extension V1. Each operation runs under the same owner-command gate as ABI 2.
fn with_player_api(
    ctx: *mut (),
    write: bool,
    call: impl FnOnce(&mut GameApiContext) -> i32,
) -> i32 {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let Some(_guard) = enter_native_call(NativeCallKind::Game) else {
            return 1;
        };
        let Some(context) = game_ctx(ctx) else {
            // A bad/foreign token is a context failure, not a missing entity.
            return 1;
        };
        let Ok(mut api) = context.try_borrow_mut() else {
            return 1;
        };
        let rc = check_ready(&api);
        if rc != 0 {
            return rc;
        }
        let Some(_permit) = api.permit(write) else {
            return 1;
        };
        call(&mut api)
    }))
    .unwrap_or(5)
}

/// Only called with the owner-command context and resource permit held.
fn resolve_player_v1(api: &mut GameApiContext, handle: Handle) -> Option<i32> {
    // Dummies have negative connections.
    let conn = handle.id as i32;
    // SAFETY: with_player_api holds the context and read/write permit.
    let net_id = unsafe { (&*api.world).player(conn)? };
    if unsafe { (&*api.players).get(conn)?.net_id } != net_id {
        return None;
    }
    api.observe_world();
    (api.handles.players.get(&handle.id) == Some(&(net_id, handle.generation))).then_some(conn)
}

/// Caller supplies a valid writable buffer (trusted in-process ABI). Never copy a partial list.
unsafe fn copy_player_buffer<T: Copy>(
    values: &[T],
    out: *mut T,
    capacity: i32,
    count: *mut i32,
    limit: i32,
) -> i32 {
    if count.is_null() || !(0..=limit).contains(&capacity) || (capacity > 0 && out.is_null()) {
        return 3;
    }
    if values.len() > limit as usize {
        return 3;
    }
    // SAFETY: the caller provides valid writable output storage; size checked above.
    unsafe { *count = values.len() as i32 };
    if capacity == 0 && out.is_null() {
        return 0;
    }
    if (capacity as usize) < values.len() {
        return 4;
    }
    if !values.is_empty() {
        // SAFETY: capacity is sufficient and source is a separate owned snapshot.
        unsafe { std::ptr::copy_nonoverlapping(values.as_ptr(), out, values.len()) };
    }
    0
}

/// Shared native projection of the live owner roster. The caller must observe
/// the current world and obtain read access before providing these views.
/// Projection does not negotiate or publish any extra host capability.
fn collect_player_roster<T>(
    handles: &mut HandleTable,
    players: &Players,
    world: &World,
    wanted: impl Fn(sl_net::ConnectionId) -> bool,
    mut project: impl FnMut(Handle, sl_game::players::PlayerHandle) -> T,
) -> Result<Vec<T>, i32> {
    let mut rows = Vec::new();
    for conn in players
        .connections()
        .into_iter()
        .filter(|&conn| wanted(conn))
    {
        let Some(player) = players.get(conn) else {
            continue;
        };
        if world.player(conn) != Some(player.net_id) {
            continue;
        }
        if rows.len() >= PLAYER_API_MAX_ENTRIES as usize {
            return Err(3);
        }
        let id = conn as u32;
        let Some(generation) = handles.player(id, player.net_id) else {
            return Err(2);
        };
        rows.push(project(Handle { id, generation }, player));
    }
    Ok(rows)
}

unsafe extern "C" fn player_list_v1(
    ctx: *mut (),
    out: *mut Handle,
    capacity: i32,
    count: *mut i32,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        api.observe_world();
        let handles = match collect_player_roster(
            &mut api.handles,
            &*api.players,
            &*api.world,
            // Existing ABI excludes negative dummy connections, but includes the host (0).
            |conn| conn >= 0,
            |handle, _| handle,
        ) {
            Ok(handles) => handles,
            Err(status) => return status,
        };
        copy_player_buffer(&handles, out, capacity, count, PLAYER_API_MAX_ENTRIES)
    })
}

unsafe extern "C" fn player_state_v1(ctx: *mut (), handle: Handle, out: *mut PlayerStateV1) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        if out.is_null() {
            return 3;
        }
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        let session = &*api.session;
        let Some(role) = session.role(conn) else {
            return 2;
        };
        let health = session.health(conn);
        *out = PlayerStateV1 {
            role_id: i32::from(role.role),
            team_id: i32::from(sl_game::roles::team_of(role.role)),
            alive: i32::from(role.is_alive()),
            position: role.position,
            yaw: role.yaw,
            has_health: i32::from(health.is_some()),
            health: health.as_ref().map_or(0.0, |h| h.health),
            max_health: health.as_ref().map_or(0.0, |h| h.max_health),
            current_serial: u32::from(session.inventory_current(conn)),
            incarnation: session.plugin_player_incarnation(conn),
        };
        0
    })
}

unsafe extern "C" fn player_nickname_v1(
    ctx: *mut (),
    handle: Handle,
    out: *mut u8,
    capacity: i32,
    count: *mut i32,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        let Some(name) = (&*api.session).nickname(conn) else {
            return 2;
        };
        copy_player_buffer(name.as_bytes(), out, capacity, count, PLAYER_API_MAX_TEXT)
    })
}

/// `PlayerAuthenticationManager.UserId`: empty until the player has authenticated.
unsafe extern "C" fn player_user_id(
    ctx: *mut (),
    handle: Handle,
    out: *mut u8,
    capacity: i32,
    count: *mut i32,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        let id = (&*api.session).player_user_id(conn).unwrap_or_default();
        copy_player_buffer(id.as_bytes(), out, capacity, count, PLAYER_API_MAX_TEXT)
    })
}

unsafe extern "C" fn player_inventory_v1(
    ctx: *mut (),
    handle: Handle,
    out: *mut InventoryEntryV1,
    capacity: i32,
    count: *mut i32,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        let session = &*api.session;
        let mut entries: Vec<_> = session
            .inventories()
            .into_iter()
            .flat_map(|inv| inv.carried_items(conn))
            .map(|(serial, item_type, generation)| InventoryEntryV1 {
                serial: u32::from(serial),
                item_type,
                generation,
            })
            .collect();
        entries.sort_unstable_by_key(|entry| entry.serial);
        copy_player_buffer(&entries, out, capacity, count, PLAYER_API_MAX_ENTRIES)
    })
}

unsafe extern "C" fn player_ammo_v1(
    ctx: *mut (),
    handle: Handle,
    out: *mut AmmoEntryV1,
    capacity: i32,
    count: *mut i32,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        let mut entries: Vec<_> = (&*api.session)
            .inventories()
            .into_iter()
            .flat_map(|inv| inv.carried_ammo(conn))
            .map(|&(item_type, amount)| AmmoEntryV1 {
                item_type,
                amount: u32::from(amount),
            })
            .collect();
        entries.sort_unstable_by_key(|entry| entry.item_type);
        copy_player_buffer(&entries, out, capacity, count, PLAYER_API_MAX_ENTRIES)
    })
}

unsafe extern "C" fn player_set_max_health_v1(ctx: *mut (), handle: Handle, value: f32) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if !value.is_finite() || value < 0.0 {
            return 3;
        }
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        if (&mut *api.session).set_max_health(conn, value, &*api.players, &mut *api.server, api.now)
        {
            0
        } else {
            2
        }
    })
}

unsafe extern "C" fn player_teleport_v1(
    ctx: *mut (),
    handle: Handle,
    x: f32,
    y: f32,
    z: f32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        if ![x, y, z].iter().all(|v| v.is_finite()) {
            return 3;
        }
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        if (&mut *api.session).teleport(conn, [x, y, z], &mut *api.server, api.now) {
            0
        } else {
            2
        }
    })
}

unsafe extern "C" fn player_set_reserve_ammo(
    ctx: *mut (),
    handle: Handle,
    item_type: i32,
    amount: u32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Ok(amount) = u16::try_from(amount) else {
            return 3;
        };
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        if (&mut *api.session).plugin_set_reserve_ammo(
            conn,
            item_type,
            amount,
            &*api.players,
            &*api.world,
            &mut *api.server,
            api.now,
        ) {
            0
        } else {
            2
        }
    })
}

unsafe extern "C" fn player_set_magazine(
    ctx: *mut (),
    handle: Handle,
    serial: u32,
    generation: u64,
    rounds: i32,
) -> i32 {
    with_player_api(ctx, true, |api| unsafe {
        let Ok(serial) = u16::try_from(serial) else {
            return 3;
        };
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        let session = &mut *api.session;
        if session
            .inventories_mut()
            .is_some_and(|inv| inv.set_carried_magazine(conn, serial, generation, rounds))
        {
            0
        } else {
            2
        }
    })
}

fn player_api_v1() -> PlayerApiV1 {
    PlayerApiV1 {
        list: player_list_v1,
        state: player_state_v1,
        nickname: player_nickname_v1,
        inventory: player_inventory_v1,
        ammo: player_ammo_v1,
        set_max_health: player_set_max_health_v1,
        teleport: player_teleport_v1,
        set_reserve_ammo: player_set_reserve_ammo,
        set_magazine: player_set_magazine,
        user_id: player_user_id,
    }
}

#[derive(Default)]
struct ServiceContext {
    app: GameApp,
    negotiated: NegotiatedServices,
    #[cfg(all(
        feature = "greenfield-game-interop",
        target_arch = "x86_64",
        target_endian = "little"
    ))]
    greenfield: Option<(
        Arc<slforge_host::callbacks::OwnerCallbacks>,
        greenfield::startup::ManagedServiceEndpoint,
    )>,
    #[cfg(all(
        feature = "greenfield-game-interop",
        target_arch = "x86_64",
        target_endian = "little"
    ))]
    policies: Option<greenfield::policies::PolicyBridge>,
    /// One response awaiting retry; a new operation cannot displace it.
    pending: Option<(u64, Vec<u8>, i32, Vec<u8>)>,
    /// Consecutive mismatched attempts against a drain pending entry. After a
    /// bounded count the entry is treated as abandoned and dropped (with a log),
    /// so a caller that never retries cannot wedge draining forever.
    pending_rejections: u32,
    last_request_id: u64,
}

impl ServiceContext {
    fn allows_dispatch(&self) -> bool {
        #[cfg(all(
            feature = "greenfield-game-interop",
            target_arch = "x86_64",
            target_endian = "little"
        ))]
        if let Some((owner, _)) = &self.greenfield {
            return owner.check().is_ok() && greenfield::policies::services_allowed();
        }
        false
    }

    unsafe fn call_managed(&self, args: &mut ManagedServiceCallArgs) -> i32 {
        #[cfg(all(
            feature = "greenfield-game-interop",
            target_arch = "x86_64",
            target_endian = "little"
        ))]
        if let Some((owner, endpoint)) = &self.greenfield {
            return owner
                .with_call(|| unsafe { endpoint.call(args) })
                .unwrap_or(2);
        }
        let _ = args;
        2
    }
}

const MAX_INPUT: usize = 1024 * 1024;
const MANAGED_OUTPUT_MAX: usize = 1024 * 1024;

/// Resolve the opaque token into an owner-thread context with checked reentrancy.
fn service_ctx(token: *mut ()) -> Option<Rc<RefCell<ServiceContext>>> {
    match resolve_token(token, TokenKind::Service)? {
        TokenContext::Service(context) => Some(context),
        _ => None,
    }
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
#[allow(clippy::too_many_arguments)]
unsafe fn finish_service(
    ctx: &mut ServiceContext,
    request_id: u64,
    key: Vec<u8>,
    out_ptr: *mut u8,
    out_len: i32,
    out_written: *mut i32,
    bytes: &[u8],
    status: i32,
) -> i32 {
    if bytes.len() > MANAGED_OUTPUT_MAX {
        return 2;
    }
    let required = bytes.len() as i32;
    if out_len < 0 || (!bytes.is_empty() && out_ptr.is_null()) || out_len < required {
        // SAFETY: the caller checked that out_written is a live writable i32.
        unsafe { *out_written = required };
        ctx.pending = Some((request_id, key, status, bytes.to_vec()));
        ctx.pending_rejections = 0;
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

/// A retry must have the same explicit ID and request bytes. Completed IDs cannot be replayed.
/// A caller that abandons a buffered response and moves on with a newer monotonic ID
/// drops the pending entry instead of wedging every later request behind it.
fn begin_service_request(
    ctx: &mut ServiceContext,
    request_id: u64,
    key: &[u8],
    evict_on_newer: bool,
) -> Result<Option<(i32, Vec<u8>)>, ()> {
    if let Some((pending_id, pending_key, _, _)) = ctx.pending.as_ref() {
        if *pending_id == request_id {
            if pending_key != key {
                return Err(());
            }
            let (_, _, status, bytes) = ctx.pending.take().ok_or(())?;
            ctx.pending_rejections = 0;
            return Ok(Some((status, bytes)));
        }
        if request_id <= ctx.last_request_id {
            return Err(());
        }
        if !evict_on_newer {
            ctx.pending_rejections += 1;
            if ctx.pending_rejections <= 8 {
                return Err(());
            }
            crate::log(
                "dropping abandoned pending service response after repeated mismatched retries",
            );
        }
        ctx.pending = None;
        ctx.pending_rejections = 0;
    }
    if request_id == 0 || request_id <= ctx.last_request_id {
        return Err(());
    }
    ctx.last_request_id = request_id;
    Ok(None)
}

unsafe extern "C" fn service_call(
    token: *mut (),
    request_id: u64,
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
        let Some(_guard) = enter_native_call(NativeCallKind::Service) else {
            return 2;
        };
        if out_written.is_null() || out_len < 0 || (out_len > 0 && out_ptr.is_null()) {
            return 2;
        }
        *out_written = 0;
        let Some(context) = service_ctx(token) else {
            return 2;
        };
        let Ok(mut borrowed) = context.try_borrow_mut() else {
            return 2;
        };
        let ctx = &mut *borrowed;
        if !ctx.allows_dispatch() {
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

        match begin_service_request(ctx, request_id, &key, true) {
            Ok(Some((status, bytes))) => {
                return finish_service(
                    ctx,
                    request_id,
                    key,
                    out_ptr,
                    out_len,
                    out_written,
                    &bytes,
                    status,
                );
            }
            Ok(None) => {}
            Err(()) => return 2,
        }

        match ctx.app.call(service, version, method, args) {
            Ok(bytes) => finish_service(
                ctx,
                request_id,
                key,
                out_ptr,
                out_len,
                out_written,
                &bytes,
                0,
            ),
            Err(error) if error.code == "not_found" => {
                let mut buffer = vec![0u8; MANAGED_OUTPUT_MAX];
                let mut written = 0i32;
                // SAFETY: the managed host validates its inputs and catches exceptions.
                let status = ctx.call_managed(&mut ManagedServiceCallArgs {
                    service_ptr,
                    service_len,
                    version,
                    method_ptr,
                    method_len,
                    args_ptr,
                    args_len,
                    out_ptr: buffer.as_mut_ptr(),
                    out_len: buffer.len() as i32,
                    out_written: &mut written,
                });
                let len = (written.max(0) as usize).min(buffer.len());
                if status == 0 || status == 1 {
                    finish_service(
                        ctx,
                        request_id,
                        key,
                        out_ptr,
                        out_len,
                        out_written,
                        &buffer[..len],
                        status,
                    )
                } else {
                    // Managed responses are capped at MANAGED_OUTPUT_MAX: above the
                    // cap there is nothing cacheable to retry with, so fail cleanly
                    // (status 2) instead of leaving an unretryable pending entry.
                    *out_written = written;
                    2
                }
            }
            Err(error) => {
                let mut out = abi::Writer::default();
                let _ = out.string(&error.code);
                let _ = out.string(&error.message);
                let bytes = out.into_bytes();
                finish_service(
                    ctx,
                    request_id,
                    key,
                    out_ptr,
                    out_len,
                    out_written,
                    &bytes,
                    1,
                )
            }
        }
    }))
    .unwrap_or(2)
}

/// Method-only V1 callback. Legacy service_call and service_drain are separate.
unsafe extern "C" fn negotiated_service(
    token: *mut (),
    operation: u32,
    epoch: u64,
    binding: u64,
    request: u64,
    input_ptr: *const u8,
    input_len: i32,
    out_ptr: *mut u8,
    out_len: i32,
    out_written: *mut i32,
) -> i32 {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        let Some(_guard) = enter_native_call(NativeCallKind::Service) else {
            return 2;
        };
        if out_written.is_null() || out_len < 0 || (out_len != 0 && out_ptr.is_null()) {
            return 2;
        }
        *out_written = 0;
        let Some(context) = service_ctx(token) else {
            return 2;
        };
        let Ok(mut ctx) = context.try_borrow_mut() else {
            return 2;
        };
        if !ctx.allows_dispatch() {
            return 2;
        }
        let Some(input) = input_bytes(input_ptr, input_len) else {
            return 2;
        };
        let ServiceContext {
            app, negotiated, ..
        } = &mut *ctx;
        let handle_bytes = |id: u64| Reply {
            status: 0,
            bytes: id.to_le_bytes().to_vec(),
        };
        let empty = || Reply {
            status: 0,
            bytes: Vec::new(),
        };
        let result = match operation {
            0 if epoch == 0 && binding == 0 && request == 0 && input.is_empty() && out_len >= 8 => {
                negotiated.open_epoch().map(handle_bytes)
            }
            1 if epoch != 0 && binding == 0 && request == 0 && input.is_empty() => {
                slforge_modules::scene::retire_caller(app, epoch);
                negotiated.close_epoch(epoch);
                Ok(empty())
            }
            2 if epoch != 0 && binding == 0 && request == 0 && out_len >= 8 => {
                negotiated.bind(app, epoch, input).map(handle_bytes)
            }
            3 if epoch != 0 && binding != 0 && request != 0 => slforge_modules::scene::invoke(
                negotiated,
                app,
                epoch,
                binding,
                request,
                input,
                out_len as usize,
            ),
            4 if epoch != 0 && binding != 0 && request == 0 && input.is_empty() => {
                negotiated.close_binding(epoch, binding);
                Ok(empty())
            }
            _ => return 2,
        };
        let reply = result.unwrap_or_else(Reply::error);
        if reply.status == 3 {
            let Ok(size) = <[u8; 4]>::try_from(reply.bytes.as_slice()) else {
                return 2;
            };
            *out_written = u32::from_le_bytes(size) as i32;
            return 3;
        }
        if reply.bytes.len() > out_len as usize {
            return 2;
        }
        if !reply.bytes.is_empty() {
            std::ptr::copy_nonoverlapping(reply.bytes.as_ptr(), out_ptr, reply.bytes.len());
        }
        *out_written = reply.bytes.len() as i32;
        reply.status
    }))
    .unwrap_or(2)
}

unsafe extern "C" fn service_drain(
    token: *mut (),
    request_id: u64,
    out_ptr: *mut u8,
    out_len: i32,
    out_written: *mut i32,
) -> i32 {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        let Some(_guard) = enter_native_call(NativeCallKind::Service) else {
            return 2;
        };
        if out_written.is_null() || out_len < 0 || (out_len > 0 && out_ptr.is_null()) {
            return 2;
        }
        *out_written = 0;
        let Some(context) = service_ctx(token) else {
            return 2;
        };
        let Ok(mut borrowed) = context.try_borrow_mut() else {
            return 2;
        };
        let ctx = &mut *borrowed;
        if !ctx.allows_dispatch() {
            return 2;
        }
        drain_service_events(ctx, request_id, out_ptr, out_len, out_written)
    }))
    .unwrap_or(2)
}

unsafe fn drain_service_events(
    ctx: &mut ServiceContext,
    request_id: u64,
    out_ptr: *mut u8,
    out_len: i32,
    out_written: *mut i32,
) -> i32 {
    let key = Vec::new();
    match begin_service_request(ctx, request_id, &key, false) {
        Ok(Some((status, bytes))) => {
            return unsafe {
                finish_service(
                    ctx,
                    request_id,
                    key,
                    out_ptr,
                    out_len,
                    out_written,
                    &bytes,
                    status,
                )
            };
        }
        Ok(None) => {}
        Err(()) => return 2,
    }
    let events = ctx.app.drain_events();
    let dropped = ctx.app.take_dropped_events();
    if dropped != 0 {
        crate::log(format!("dropped {dropped} service events"));
    }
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
    unsafe {
        finish_service(
            ctx,
            request_id,
            key,
            out_ptr,
            out_len,
            out_written,
            &bytes,
            0,
        )
    }
}

pub struct Runtime {
    #[cfg(all(
        feature = "greenfield-game-interop",
        target_arch = "x86_64",
        target_endian = "little"
    ))]
    greenfield: Option<greenfield::startup::ManagedRuntime>,
    linked: Option<native::Linked>,
    service_ctx: Option<Rc<RefCell<ServiceContext>>>,
    game_api: Option<Rc<RefCell<GameApiContext>>>,
    shutdown: bool,
}

impl Runtime {
    pub fn start(
        settings: &SlForgeSettings,
        scopes: Vec<ManagedScope>,
        server: &mut MirrorServer,
    ) -> Option<Self> {
        Self::start_with_modules(
            settings,
            scopes,
            server,
            &[
                &slforge_modules::CounterModule,
                &slforge_modules::scene::SceneModule,
            ],
        )
    }

    fn start_with_modules(
        settings: &SlForgeSettings,
        scopes: Vec<ManagedScope>,
        server: &mut MirrorServer,
        providers: &[&dyn slforge_modules::GameModule],
    ) -> Option<Self> {
        use sl_config::slforge::Mode;
        if !settings.enabled || settings.mode == Mode::CoreOnly {
            return None;
        }
        if !claim_runtime() {
            crate::log("disabled: a runtime is already active");
            return None;
        }
        let service_ctx = Rc::new(RefCell::new(ServiceContext {
            app: GameApp::default(),
            ..ServiceContext::default()
        }));
        // Release the claim only when managed shutdown is confirmed.
        let mut runtime = Self {
            #[cfg(all(
                feature = "greenfield-game-interop",
                target_arch = "x86_64",
                target_endian = "little"
            ))]
            greenfield: None,
            service_ctx: Some(Rc::clone(&service_ctx)),
            game_api: None,
            linked: None,
            shutdown: false,
        };
        if settings.mode != Mode::ManagedOnly {
            let result = native::Linked::start(
                &mut service_ctx.borrow_mut().app,
                server.plugin_events(),
                providers,
            );
            match result {
                Ok(linked) => runtime.linked = Some(linked),
                Err(error) => {
                    crate::log(format!("disabled: {error}"));
                    return None;
                }
            }
        }
        // No nethost lookup, managed token, host assembly or CoreCLR in this branch.
        if settings.mode != Mode::RustOnly
            && let Err(error) = runtime.start_managed(settings, scopes, server, service_ctx)
        {
            crate::log(format!("disabled: {error}"));
            runtime.shutdown_with_bus(server.plugin_events());
            return None;
        }
        Some(runtime)
    }

    fn start_managed(
        &mut self,
        settings: &SlForgeSettings,
        scopes: Vec<ManagedScope>,
        server: &mut MirrorServer,
        service_ctx: Rc<RefCell<ServiceContext>>,
    ) -> Result<(), String> {
        #[cfg(all(
            feature = "greenfield-game-interop",
            target_arch = "x86_64",
            target_endian = "little"
        ))]
        {
            let nethost = settings
                .nethost
                .canonicalize()
                .map_err(|error| format!("nethost: {error}"))?;
            let assembly = settings
                .host
                .canonicalize()
                .map_err(|error| format!("managed assembly: {error}"))?;
            let dotnet_root = settings
                .dotnet_root
                .as_deref()
                .map(std::path::absolute)
                .transpose()
                .map_err(|error| format!("private .NET root: {error}"))?;
            let owner = greenfield::startup::ManagedRuntime::bind(
                &nethost,
                &assembly,
                dotnet_root.as_deref(),
            )?;
            let api = Rc::new(RefCell::new(GameApiContext::new(owner.callback_view())));
            let game = issue_token(TokenContext::Game(Rc::clone(&api)))?;
            let service = issue_token(TokenContext::Service(Rc::clone(&service_ctx)))?;
            {
                let mut services = service_ctx.borrow_mut();
                let endpoint = owner.service_endpoint();
                services.policies = Some(greenfield::policies::PolicyBridge::new(
                    owner.event_owner_id(),
                    owner.callback_view(),
                    server.plugin_events(),
                ));
                services.greenfield = Some((owner.callback_view(), endpoint));
            }
            self.game_api = Some(api);
            let live = self.greenfield.insert(owner);
            live.start(game, service, scopes, server.plugin_events())?;
            crate::log(format!(
                "greenfield startup complete; managed routes: {}",
                live.routes_label()
            ));
            Ok(())
        }
        #[cfg(not(all(
            feature = "greenfield-game-interop",
            target_arch = "x86_64",
            target_endian = "little"
        )))]
        {
            let _ = (settings, scopes, server, service_ctx);
            Err("this build has no Greenfield managed host".into())
        }
    }

    pub fn shutdown_with_bus(&mut self, bus: &mut sl_plugin_api::EventBus) {
        self.stop(Some(bus));
    }

    #[allow(clippy::too_many_arguments)]
    pub fn shutdown_with_game_api(
        &mut self,
        session: &mut Session,
        world: &mut World,
        doors: &mut Doors,
        server: &mut MirrorServer,
        players: &Players,
        now: f64,
    ) {
        #[cfg(all(
            feature = "greenfield-game-interop",
            target_arch = "x86_64",
            target_endian = "little"
        ))]
        if let Some(owner) = self.greenfield.as_mut() {
            if let Err(error) = owner.callback_view().ensure_idle() {
                crate::log(format!("Greenfield shutdown incomplete: {error}"));
                return;
            }
            owner.close_event_admission(Some(server.plugin_events()));
            let result = Self::with_published_command_api(
                self.game_api.as_ref(),
                session,
                world,
                doors,
                server,
                players,
                now,
                |published| {
                    if !published {
                        return Err("scoped game state was not published".into());
                    }
                    owner.stop(None)
                },
            );
            match result {
                Ok(_) => {
                    crate::log("Greenfield shutdown acknowledged");
                    self.greenfield = None;
                }
                Err(error) => {
                    crate::log(format!("Greenfield shutdown incomplete: {error}"));
                    return;
                }
            }
        }
        #[cfg(not(all(
            feature = "greenfield-game-interop",
            target_arch = "x86_64",
            target_endian = "little"
        )))]
        let _ = (session, world, doors, players, now);
        self.shutdown_with_bus(server.plugin_events());
    }

    pub fn shutdown(&mut self) {
        self.stop(None);
    }

    /// Idempotent after success. If the managed host refuses to stop, tokens and the runtime
    /// claim stay live so a retry can still clean up; only game pointers are hidden immediately.
    fn stop(&mut self, mut bus: Option<&mut sl_plugin_api::EventBus>) {
        if self.shutdown {
            return;
        }
        if let Some(game_api) = self.game_api.as_ref()
            && let Ok(mut game_api) = game_api.try_borrow_mut()
        {
            let _ = game_api.clear();
        }
        #[cfg(all(
            feature = "greenfield-game-interop",
            target_arch = "x86_64",
            target_endian = "little"
        ))]
        if let Some(owner) = self.greenfield.as_mut() {
            match owner.stop(bus.as_deref_mut()) {
                Ok(true) => crate::log("greenfield shutdown acknowledged"),
                Ok(false) => crate::log("greenfield startup did not leave a managed owner"),
                Err(error) => {
                    crate::log(format!("greenfield shutdown incomplete: {error}"));
                    return;
                }
            }
            self.greenfield = None;
        }
        self.shutdown = true;
        self.game_api = None;
        invalidate_tokens();
        self.retire_linked(bus);
        self.service_ctx = None;
        release_runtime();
    }

    fn retire_linked(&mut self, bus: Option<&mut sl_plugin_api::EventBus>) {
        if let (Some(linked), Some(ctx)) = (self.linked.take(), &self.service_ctx) {
            linked.shutdown(&mut ctx.borrow_mut().app, bus);
        }
    }

    fn costs(&self) -> Option<&slforge_host::cost::CostRegistry> {
        #[cfg(all(
            feature = "greenfield-game-interop",
            target_arch = "x86_64",
            target_endian = "little"
        ))]
        if let Some(owner) = &self.greenfield {
            return Some(owner.costs());
        }
        None
    }

    /// All the time plugins have taken so far.
    pub(crate) fn plugins_ns(&self) -> u64 {
        self.costs().map_or(0, |costs| costs.total_ns())
    }

    /// What each plugin did since the last call, for `rspark`.
    pub(crate) fn take_recent_costs(&self) -> Vec<sl_metrics::rspark::Cost> {
        let Some(costs) = self.costs() else {
            return Vec::new();
        };
        costs.take_recent(
            |plugin, operation, calls, total_ns, max_ns| sl_metrics::rspark::Cost {
                plugin: plugin.to_owned(),
                operation: operation.to_owned(),
                calls,
                total_ns,
                max_ns,
            },
        )
    }

    /// Drain per-plugin call costs for the adaptive scheduler. No game state is exposed here.
    pub fn take_cost_snapshot(&self) -> Vec<slforge_host::cost::CostSnapshot> {
        #[cfg(all(
            feature = "greenfield-game-interop",
            target_arch = "x86_64",
            target_endian = "little"
        ))]
        if let Some(owner) = &self.greenfield {
            return owner.take_costs();
        }
        Vec::new()
    }

    #[cfg(all(
        feature = "greenfield-game-interop",
        target_arch = "x86_64",
        target_endian = "little"
    ))]
    pub(crate) fn flush_event_interest(&mut self) {
        if let Some(owner) = &mut self.greenfield {
            owner.flush_event_interest();
        }
    }

    pub fn has_pending_work(&self) -> bool {
        #[cfg(all(
            feature = "greenfield-game-interop",
            target_arch = "x86_64",
            target_endian = "little"
        ))]
        if let Some(owner) = &self.greenfield {
            return owner.has_pending_work();
        }
        false
    }

    /// Lets plugin commands use the live game while they run. The bus is not borrowed then.
    pub fn plugin_scope(&self) -> Option<sl_game::admin::commands::PluginScope> {
        let api = Rc::downgrade(self.game_api.as_ref()?);
        Some(Box::new(move |ctx, run| {
            Self::with_published_command_api(
                api.upgrade().as_ref(),
                ctx.session,
                ctx.world,
                ctx.doors,
                ctx.server,
                ctx.players,
                ctx.now,
                |_| run(),
            )
        }))
    }

    /// Automatic drain only, inside the caller's existing plugin command scope.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn drain_owner_work_in_command_phase(
        &mut self,
        session: &mut Session,
        world: &mut World,
        doors: &mut Doors,
        server: &mut MirrorServer,
        players: &Players,
        now: f64,
    ) {
        #[cfg(all(
            feature = "greenfield-game-interop",
            target_arch = "x86_64",
            target_endian = "little"
        ))]
        if let Some(owner) = &self.greenfield {
            Self::with_published_command_api(
                self.game_api.as_ref(),
                session,
                world,
                doors,
                server,
                players,
                now,
                |published| {
                    if !published {
                        static DEFERRED_DRAINS: std::sync::atomic::AtomicU64 =
                            std::sync::atomic::AtomicU64::new(0);
                        let deferred =
                            DEFERRED_DRAINS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        if deferred.is_multiple_of(1200) {
                            crate::log("Greenfield owner queue deferred; game state not published");
                        }
                        return;
                    }
                    if let Err(error) = owner.drain_owner_work() {
                        crate::log(error);
                    }
                },
            );
            return;
        }
        self.command_with_game_api("slforge drain", session, world, doors, server, players, now);
    }

    fn report_costs(&self) {
        let costs = self.take_cost_snapshot();
        if costs.is_empty() {
            crate::log("cost attribution is empty or unavailable");
        }
        for sample in costs {
            crate::log(format!(
                "cost {}/{}: calls={} total_ns={} max_ns={} rejected={} dropped={}",
                sample.plugin_id,
                sample.operation,
                sample.calls,
                sample.total_ns,
                sample.max_ns,
                sample.rejections,
                sample.dropped_records
            ));
        }
    }

    pub fn command(&self, command: &str) -> bool {
        let mut words = command.split_whitespace();
        if !words
            .next()
            .is_some_and(|first| first.eq_ignore_ascii_case("slforge"))
        {
            return false;
        }
        if self.shutdown {
            crate::log("runtime is shut down");
            return true;
        }
        let subcommand = words.next().map(str::to_ascii_lowercase);
        #[cfg(all(
            feature = "greenfield-game-interop",
            target_arch = "x86_64",
            target_endian = "little"
        ))]
        if let Some(owner) = &self.greenfield {
            match (subcommand.as_deref(), words.next(), words.next()) {
                (Some("status"), None, None) => crate::log(format!(
                    "greenfield managed routes: {}",
                    owner.routes_label()
                )),
                (Some("costs"), None, None) => self.report_costs(),
                (Some("list"), None, None) => report_plugin_roster(owner.plugin_roster(None)),
                (Some("info"), Some(id), None) => {
                    report_plugin_roster(module_id(id).and_then(|id| owner.plugin_roster(Some(id))))
                }
                _ => crate::log(
                    "Usage: slforge status | list | info <id> | costs | drain | load <package> | reload <id> | unload <id>",
                ),
            }
            return true;
        }
        if let (Some(linked), Some(ctx)) = (&self.linked, &self.service_ctx) {
            match (subcommand.as_deref(), words.next()) {
                (Some("list" | "status"), None) => match ctx.try_borrow_mut() {
                    Ok(mut services) => match linked.report(&mut services.app) {
                        Ok(report) => crate::log(report),
                        Err(error) => crate::log(&error.message),
                    },
                    Err(_) => crate::log("service registry is busy"),
                },
                _ => crate::log("Rust-only mode: use slforge status or slforge list"),
            }
            return true;
        }
        crate::log("runtime is unavailable");
        true
    }

    /// Publish game state only in the command phase, never while the event bus
    /// or a gameplay system is borrowed for event dispatch.
    #[allow(clippy::too_many_arguments)]
    #[allow(clippy::too_many_arguments)]
    fn with_published_command_api<R>(
        api: Option<&Rc<RefCell<GameApiContext>>>,
        session: &mut Session,
        world: &mut World,
        doors: &mut Doors,
        server: &mut MirrorServer,
        players: &Players,
        now: f64,
        call: impl FnOnce(bool) -> R,
    ) -> R {
        let mut published = false;
        if let Some(game_api) = api
            && let Ok(mut game_api) = game_api.try_borrow_mut()
        {
            published = game_api.set(session, world, server, players, now).is_ok();
            if published {
                // The command graph owns all Session groups, including Facility and Network.
                // This additional authoritative registry is borrowed only for this command.
                game_api.doors = doors;
            }
        }
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| call(published)));
        if published
            && let Some(game_api) = api
            && let Ok(mut game_api) = game_api.try_borrow_mut()
            && let Err(()) = game_api.clear()
        {
            crate::log("failed to unpublish game API after command; phase may be stuck");
        }
        match result {
            Ok(value) => value,
            Err(payload) => std::panic::resume_unwind(payload),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn command_with_game_api(
        &mut self,
        command: &str,
        session: &mut Session,
        world: &mut World,
        doors: &mut Doors,
        server: &mut MirrorServer,
        players: &Players,
        now: f64,
    ) -> bool {
        Self::with_published_command_api(
            self.game_api.as_ref(),
            session,
            world,
            doors,
            server,
            players,
            now,
            |published| {
                #[cfg(all(
                    feature = "greenfield-game-interop",
                    target_arch = "x86_64",
                    target_endian = "little"
                ))]
                if let Some(owner) = &self.greenfield
                    && let Some(request) = greenfield_local_change(command)
                {
                    let result = request.and_then(|(op, id)| {
                        if !published {
                            return Err(format!(
                                "{} refused: scoped game state was not published",
                                op.verb()
                            ));
                        }
                        owner.change_local_plugin(op, id)?;
                        let action = match op {
                            LocalPluginChange::Load => "loaded",
                            LocalPluginChange::Unload => "retired",
                            LocalPluginChange::Reload => "reloaded",
                        };
                        crate::log(format!("Greenfield plugin '{id}' {action}"));
                        Ok(())
                    });
                    if let Err(error) = result {
                        crate::log(error);
                    }
                    // This flag means consumed by the trusted local console, not success.
                    return true;
                }
                let is_drain = {
                    let mut parts = command.split_whitespace();
                    parts
                        .next()
                        .is_some_and(|f| f.eq_ignore_ascii_case("slforge"))
                        && parts
                            .next()
                            .is_some_and(|s| s.eq_ignore_ascii_case("drain"))
                        && parts.next().is_none()
                };
                #[cfg(all(
                    feature = "greenfield-game-interop",
                    target_arch = "x86_64",
                    target_endian = "little"
                ))]
                if is_drain && let Some(owner) = &self.greenfield {
                    if !published {
                        crate::log("drain deferred without scoped game state");
                    } else if let Err(error) = owner.drain_owner_work() {
                        crate::log(error);
                    }
                    return true;
                }
                if !published && is_drain {
                    // Preserve the console and Named drain: callbacks that need game
                    // state fail per-call when publication is unavailable.
                    static DRAIN_SKIPS: std::sync::atomic::AtomicU64 =
                        std::sync::atomic::AtomicU64::new(0);
                    let skipped = DRAIN_SKIPS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if skipped.is_multiple_of(1200) {
                        crate::log(
                            "drain running without published game state (publication failed or borrowed)",
                        );
                    }
                }
                self.command(command)
            },
        )
    }
    pub fn note_player_added(&mut self, conn: i32) {
        if let Some(api) = self.game_api.as_ref() {
            match api.try_borrow_mut() {
                Ok(mut api) => {
                    api.handles.players.remove(&(conn as u32));
                }
                Err(_) => eprintln!("player-added note skipped (context borrowed)"),
            }
        }
    }
    pub fn note_player_removed(&mut self, conn: i32) {
        if let Some(game_api) = self.game_api.as_ref() {
            match game_api.try_borrow_mut() {
                Ok(mut game_api) => {
                    game_api.handles.players.remove(&(conn as u32));
                }
                Err(_) => eprintln!("player-removed note skipped (context borrowed)"),
            }
        }
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        self.shutdown();
        if !self.shutdown {
            #[cfg(all(
                feature = "greenfield-game-interop",
                target_arch = "x86_64",
                target_endian = "little"
            ))]
            if let Some(pending) = self.greenfield.take() {
                // A failed terminal Drop cannot retry. Keep this single claimant and its native
                // callbacks alive until process exit instead of guessing that managed code stopped.
                crate::log(
                    "greenfield shutdown unconfirmed; no further runtime may start in this process",
                );
                std::mem::forget(pending);
                self.retire_linked(None);
                return;
            }
            // The managed host refused to stop twice. Force-release the claim so a
            // leaked manager cannot brick every later start until process restart;
            // retire tokens so no stale callback can reach game state afterwards.
            crate::log("managed host refused shutdown; force-releasing runtime claim");
            invalidate_tokens();
            self.retire_linked(None);
            self.service_ctx = None;
            self.game_api = None;
            release_runtime();
        }
    }
}

// Deliberately separate from Runtime::command and the registered plugin command provider.
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LocalPluginChange {
    Load,
    Unload,
    Reload,
}

#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
impl LocalPluginChange {
    fn verb(self) -> &'static str {
        match self {
            Self::Load => "load",
            Self::Unload => "unload",
            Self::Reload => "reload",
        }
    }
}

#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
fn greenfield_local_change(command: &str) -> Option<Result<(LocalPluginChange, &str), String>> {
    let mut parts = command.split_whitespace();
    if !parts.next()?.eq_ignore_ascii_case("slforge") {
        return None;
    }
    let verb = parts.next()?;
    let op = if verb.eq_ignore_ascii_case("load") {
        LocalPluginChange::Load
    } else if verb.eq_ignore_ascii_case("unload") {
        LocalPluginChange::Unload
    } else if verb.eq_ignore_ascii_case("reload") {
        LocalPluginChange::Reload
    } else {
        return None;
    };
    Some(match (parts.next(), parts.next()) {
        (Some(id), None) => module_id(id).map(|id| (op, id)),
        _ => Err(format!("usage: slforge {} <id>", op.verb())),
    })
}

#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
fn report_plugin_roster(result: Result<String, String>) {
    match result {
        Ok(roster) => roster.lines().for_each(|line| crate::log(line)),
        Err(error) => crate::log(error),
    }
}

fn module_id(id: &str) -> Result<&str, String> {
    if !is_valid_plugin_id(id) {
        return Err("module ID must be a non-empty single token".into());
    }
    Ok(id)
}

#[cfg(test)]
mod tests {
    #[cfg(all(
        feature = "greenfield-game-interop",
        target_arch = "x86_64",
        target_endian = "little"
    ))]
    mod facility_paired;
    #[cfg(all(
        feature = "greenfield-game-interop",
        target_arch = "x86_64",
        target_endian = "little"
    ))]
    mod gameplay;
    #[cfg(all(
        feature = "greenfield-game-interop",
        target_arch = "x86_64",
        target_endian = "little"
    ))]
    mod generator_boot;
    #[cfg(all(
        feature = "greenfield-game-interop",
        target_arch = "x86_64",
        target_endian = "little"
    ))]
    mod glow_palette;
    #[cfg(all(
        feature = "greenfield-game-interop",
        target_arch = "x86_64",
        target_endian = "little"
    ))]
    mod greenfield_operator_unload;
    mod native_runtime;
    #[cfg(all(
        feature = "greenfield-game-interop",
        target_arch = "x86_64",
        target_endian = "little"
    ))]
    mod public_api;
    use super::*;
    use slforge_host::resources::ResourceSet;

    // Both tests below mutate the process-wide runtime claim and token table.
    static TEST_RUNTIME_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn player_extension_buffers_are_bounded_and_never_partially_written() {
        let values = [10_u32, 20, 30];
        let mut count = -1;
        let mut buffer = [99_u32; 3];
        unsafe {
            assert_eq!(
                copy_player_buffer(&values, std::ptr::null_mut(), 0, &mut count, 3),
                0
            );
            assert_eq!(count, 3);
            assert_eq!(
                copy_player_buffer(&values, buffer.as_mut_ptr(), 2, &mut count, 3),
                4
            );
            assert_eq!(buffer, [99; 3]);
            assert_eq!(count, 3);
            assert_eq!(
                copy_player_buffer(&values, buffer.as_mut_ptr(), 3, &mut count, 3),
                0
            );
            assert_eq!(buffer, values);
            assert_eq!(
                copy_player_buffer(&values, buffer.as_mut_ptr(), 4, &mut count, 3),
                3
            );
            assert_eq!(
                copy_player_buffer(&values, std::ptr::null_mut(), 1, &mut count, 3),
                3
            );
            assert_eq!(
                copy_player_buffer(&values, buffer.as_mut_ptr(), 3, std::ptr::null_mut(), 3),
                3
            );
            assert_eq!(
                copy_player_buffer(&values, buffer.as_mut_ptr(), 2, &mut count, 2),
                3
            );
        }
    }

    #[test]
    fn handles_do_not_recur_on_reconnect_epoch_wrap_or_runtime_restart() {
        let mut handles = HandleTable::default();
        handles.observe_epoch(0);
        let player = handles.player(7, 42).unwrap();
        let object = handles.object(42).unwrap();
        assert_eq!(handles.player(7, 42), Some(player));
        let replacement = handles.player(7, 43).unwrap();
        assert_ne!(player, replacement);
        handles.observe_epoch(1u64 << 32);
        // An epoch bump alone (one unrelated destroy) must not invalidate live
        // handles; pruning against live state happens in `observe_world`.
        assert_eq!(handles.player(7, 43), Some(replacement));
        assert_eq!(handles.object(42), Some(object));
        let mut restarted = HandleTable::default();
        restarted.observe_epoch(0);
        assert_ne!(restarted.player(7, 42), Some(player));
        assert_ne!(restarted.object(42), Some(object));
    }

    #[test]
    fn console_plugin_ids_use_the_shared_validation_rule() {
        assert_eq!(module_id("fixture"), Ok("fixture"));
        assert!(module_id("a b").is_err());
        assert!(module_id("..").is_err());
        assert!(module_id("a/b").is_err());
    }

    #[test]
    fn game_api_is_owner_command_only_and_conflicts_are_rejected() {
        let read = game_read_declaration();
        let write = game_write_declaration();
        assert_eq!(read.phase, DispatchPhase::OwnerCommand);
        assert_eq!(write.phase, DispatchPhase::OwnerCommand);
        assert_eq!(
            read.reads,
            ResourceSet::new(&[
                ResourceId::Session,
                ResourceId::World,
                ResourceId::Players,
                ResourceId::MirrorServer,
            ])
        );
        assert!(read.writes.is_empty());
        assert_eq!(write.reads, ResourceSet::new(&[ResourceId::Players]));
        assert_eq!(
            write.writes,
            ResourceSet::new(&[
                ResourceId::Session,
                ResourceId::World,
                ResourceId::MirrorServer
            ])
        );
        let dispatch = ResourceGate::new(DispatchPhase::Dispatch);
        assert!(dispatch.try_access(read).is_none());
        assert!(dispatch.try_access(write).is_none());
        let gate = ResourceGate::new(DispatchPhase::OwnerCommand);
        let first = gate.try_access(read).expect("owner read");
        assert!(
            gate.try_access(write).is_none(),
            "write conflicts with read"
        );
        assert!(
            gate.try_access(read).is_some(),
            "shared reads are compatible"
        );
        drop(first);
        assert!(gate.try_access(write).is_some(), "borrow released");
    }

    /// Runs only with the real CLR and extracted server fixtures. No client or network socket.
    #[test]
    fn disabled_runtime_starts_no_host_and_claims_nothing() {
        let _test_guard = TEST_RUNTIME_LOCK.lock().unwrap();
        let settings = SlForgeSettings {
            enabled: false,
            ..SlForgeSettings::default()
        };
        let mut server = MirrorServer::new(Default::default());
        assert!(Runtime::start(&settings, Vec::new(), &mut server).is_none());
        // Nothing was claimed: a later enabled start can still take the claim.
        assert!(claim_runtime());
        release_runtime();
    }

    #[test]
    #[cfg(all(
        feature = "greenfield-game-interop",
        target_arch = "x86_64",
        target_endian = "little"
    ))]
    fn runtime_can_restart_repeatedly_without_retaining_hosts_or_tokens() {
        let _test_guard = TEST_RUNTIME_LOCK.lock().unwrap();
        let (Some(assembly), Some(nethost)) = (
            std::env::var_os("SLFORGE_GAMEPLAY_HOST"),
            std::env::var_os("SLFORGE_NETHOST"),
        ) else {
            assert_ne!(
                std::env::var("SLRUSTED_STRICT_FIXTURES").as_deref(),
                Ok("1"),
                "managed fixture env missing under SLRUSTED_STRICT_FIXTURES=1"
            );
            eprintln!("skipped: configure the managed fixture");
            return;
        };
        let dir =
            std::env::temp_dir().join(format!("slforge-greenfield-empty-{}", std::process::id()));
        let scope = || ManagedScope {
            plugins: dir.join("plugins"),
            configs: dir.join("configs"),
            data: dir.join("data"),
            dependencies: Vec::new(),
            embedded_root: None,
        };
        for path in [scope().plugins, scope().configs, scope().data] {
            std::fs::create_dir_all(path).unwrap();
        }
        let settings = SlForgeSettings {
            enabled: true,
            host: assembly.into(),
            nethost: nethost.into(),
            plugins: scope().plugins,
            ..SlForgeSettings::default()
        };
        let mut server = MirrorServer::new(Default::default());
        for _ in 0..20 {
            let mut runtime =
                Runtime::start(&settings, vec![scope()], &mut server).expect("runtime starts");
            assert!(Runtime::start(&settings, vec![scope()], &mut server).is_none());
            assert!(runtime.linked.is_some(), "the default host mode is hybrid");
            assert!(
                runtime
                    .service_ctx
                    .as_ref()
                    .unwrap()
                    .borrow()
                    .app
                    .contracts()
                    .iter()
                    .any(|c| c.service_id == "slforge.example.counter")
            );
            let weak = Arc::downgrade(&runtime.greenfield.as_ref().unwrap().callback_view());
            let token = TOKENS.with(|entries| {
                entries
                    .borrow()
                    .iter()
                    .find(|entry| entry.context.kind() == TokenKind::Service)
                    .unwrap()
                    .id
            });
            runtime.shutdown();
            runtime.shutdown();
            assert!(weak.upgrade().is_none());
            assert!(
                resolve_token(std::ptr::without_provenance_mut(token), TokenKind::Service)
                    .is_none()
            );
            assert_eq!(
                server
                    .plugin_events()
                    .dispatch(&mut sl_plugin_api::ConnectionOpened { connection_id: 1 }),
                0
            );
        }
        let managed_only = SlForgeSettings {
            mode: sl_config::slforge::Mode::ManagedOnly,
            ..settings
        };
        let mut runtime = Runtime::start(&managed_only, vec![scope()], &mut server)
            .expect("managed-only startup");
        assert!(runtime.greenfield.is_some());
        assert!(runtime.linked.is_none());
        assert!(
            runtime
                .service_ctx
                .as_ref()
                .unwrap()
                .borrow()
                .app
                .contracts()
                .is_empty()
        );
        runtime.shutdown_with_bus(server.plugin_events());
        assert!(!RUNTIME_ACTIVE.load(Ordering::Acquire));
        for path in [scope().plugins, scope().configs, scope().data, dir.clone()] {
            std::fs::remove_dir(path).unwrap();
        }
    }

    #[test]
    fn native_callbacks_reject_foreign_threads_and_same_context_reentry() {
        let _test_guard = TEST_RUNTIME_LOCK.lock().unwrap();
        assert!(claim_runtime());
        let guard = enter_native_call(NativeCallKind::Service).expect("owner enters");
        assert!(enter_native_call(NativeCallKind::Service).is_none());
        assert!(
            std::thread::spawn(|| enter_native_call(NativeCallKind::Service).is_none())
                .join()
                .unwrap()
        );
        drop(guard);
        assert!(enter_native_call(NativeCallKind::Service).is_some());
        let unwind = std::panic::catch_unwind(|| {
            let _guard = enter_native_call(NativeCallKind::Game).unwrap();
            panic!("fixture unwind");
        });
        assert!(unwind.is_err());
        assert!(enter_native_call(NativeCallKind::Game).is_some());
        release_runtime();
    }

    #[test]
    fn drain_retry_preserves_response_and_new_events_for_the_next_request() {
        let mut app = GameApp::default();
        slforge_modules::register_builtin_modules(&mut app).unwrap();
        app.service_mut::<slforge_modules::CounterService>("slforge.example.counter")
            .unwrap()
            .increment(1)
            .unwrap();
        let mut ctx = ServiceContext {
            app,
            ..ServiceContext::default()
        };
        let mut written = 0;
        let mut small = [0u8; 1];
        assert_eq!(
            unsafe { drain_service_events(&mut ctx, 1, small.as_mut_ptr(), 1, &mut written) },
            3
        );
        let required = written;
        ctx.app
            .service_mut::<slforge_modules::CounterService>("slforge.example.counter")
            .unwrap()
            .increment(1)
            .unwrap();
        assert_eq!(
            unsafe { drain_service_events(&mut ctx, 2, small.as_mut_ptr(), 1, &mut written) },
            2
        );
        assert_eq!(
            unsafe { drain_service_events(&mut ctx, 1, small.as_mut_ptr(), 1, &mut written) },
            3
        );
        assert_eq!(written, required);
        let mut bytes = vec![0; required as usize];
        assert_eq!(
            unsafe {
                drain_service_events(&mut ctx, 1, bytes.as_mut_ptr(), required, &mut written)
            },
            0
        );
        assert_eq!(u32::from_le_bytes(bytes[..4].try_into().unwrap()), 1);
        assert_eq!(
            unsafe {
                drain_service_events(&mut ctx, 1, bytes.as_mut_ptr(), required, &mut written)
            },
            2
        );
        assert_eq!(
            unsafe {
                drain_service_events(&mut ctx, 2, bytes.as_mut_ptr(), required, &mut written)
            },
            0
        );
        assert_eq!(u32::from_le_bytes(bytes[..4].try_into().unwrap()), 1);
        assert!(ctx.pending.is_none());
    }

    #[test]
    fn pending_service_response_cannot_be_replayed_or_replaced() {
        let mut ctx = ServiceContext::default();
        let key = service_key("s", 1, "m", b"args");
        assert!(matches!(
            begin_service_request(&mut ctx, 1, &key, false),
            Ok(None)
        ));
        let mut written = 0;
        let mut buffer = [0u8; 1];
        assert_eq!(
            unsafe {
                finish_service(
                    &mut ctx,
                    1,
                    key.clone(),
                    buffer.as_mut_ptr(),
                    1,
                    &mut written,
                    b"abc",
                    0,
                )
            },
            3
        );
        assert!(begin_service_request(&mut ctx, 2, &key, false).is_err());
        assert!(begin_service_request(&mut ctx, 1, b"different", false).is_err());
        let (status, bytes) = begin_service_request(&mut ctx, 1, &key, false)
            .unwrap()
            .unwrap();
        assert_eq!(status, 0);
        assert_eq!(bytes, b"abc");
        let mut output = [0u8; 3];
        assert_eq!(
            unsafe {
                finish_service(
                    &mut ctx,
                    1,
                    key.clone(),
                    output.as_mut_ptr(),
                    3,
                    &mut written,
                    &bytes,
                    status,
                )
            },
            0
        );
        assert!(begin_service_request(&mut ctx, 1, &key, false).is_err());
        assert!(matches!(
            begin_service_request(&mut ctx, 2, &key, false),
            Ok(None)
        ));
        // Service-call semantics: a newer monotonic ID abandons the pending entry
        // instead of wedging later requests behind a response nobody retries.
        let mut ctx = ServiceContext::default();
        assert!(matches!(
            begin_service_request(&mut ctx, 1, &key, true),
            Ok(None)
        ));
        ctx.pending = Some((1, key.clone(), 0, b"abc".to_vec()));
        assert!(matches!(
            begin_service_request(&mut ctx, 2, &key, true),
            Ok(None)
        ));
        assert!(ctx.pending.is_none());
    }
    #[test]
    fn token_registry_rejects_unknown_addresses() {
        assert!(resolve_token(std::ptr::null_mut(), TokenKind::Game).is_none());
        let bogus = std::ptr::dangling_mut::<()>();
        assert!(resolve_token(bogus, TokenKind::Service).is_none());
        let context = Rc::new(RefCell::new(ServiceContext::default()));
        let weak = Rc::downgrade(&context);
        let token = issue_token(TokenContext::Service(Rc::clone(&context))).expect("token");
        let Some(TokenContext::Service(resolved)) = resolve_token(token, TokenKind::Service) else {
            panic!("service token did not resolve");
        };
        let borrow = context.borrow_mut();
        assert!(resolved.try_borrow_mut().is_err());
        drop(borrow);
        drop(resolved);
        assert!(resolve_token(token, TokenKind::Game).is_none());
        invalidate_tokens();
        assert!(resolve_token(token, TokenKind::Service).is_none());
        for _ in 0..32 {
            let next = issue_token(TokenContext::Service(Rc::clone(&context)))
                .expect("runtime restart token");
            assert_ne!(next, token);
            invalidate_tokens();
            assert!(resolve_token(next, TokenKind::Service).is_none());
        }
        drop(context);
        assert!(weak.upgrade().is_none());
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
            last_request_id: 1,
            ..ServiceContext::default()
        };
        let key = service_key("s", 1, "m", &[]);
        let mut written = 0i32;
        let mut small = [0u8; 2];
        let status = unsafe {
            finish_service(
                &mut ctx,
                1,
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
                1,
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
