use super::interest::EventInterestOwner;
use super::{capabilities::Capabilities, events, prefix, provider, wire};
use core::ffi::c_void;
use netcorehost::{
    hostfxr::{AssemblyDelegateLoader, GetManagedFunctionError, ManagedFunction},
    pdcstr,
};
use sl_config::slforge::ManagedScope;
use sl_plugin_api::{EventBus, SubscriptionId};
use slforge_host::callbacks::{OwnedCallbacks, OwnerCallbacks};
use slforge_host::cost::{self, CostRegistry, CostSnapshot};
use slforge_host::{cost::CostSinkFn, game::ManagedServiceCallArgs};
use std::mem::size_of;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

type Start = unsafe extern "system" fn(
    isize,
    isize,
    *const c_void,
    usize,
    *const StartupInputs,
    usize,
) -> i32;
type Get = unsafe extern "system" fn(isize, *mut c_void, usize) -> i32;
type SetLog = unsafe extern "C" fn(unsafe extern "C" fn(*const u8, i32), i32);

/// One UTF-8 line that the managed side printed, on any thread.
unsafe extern "C" fn managed_log(text: *const u8, bytes: i32) {
    let Ok(bytes) = usize::try_from(bytes) else {
        return;
    };
    if text.is_null() {
        return;
    }
    // SAFETY: the managed writer pins `bytes` bytes for the duration of the call.
    let text = unsafe { std::slice::from_raw_parts(text, bytes) };
    crate::log_managed(String::from_utf8_lossy(text).trim_end());
}

type SetCost = unsafe extern "system" fn(isize, usize, CostSinkFn) -> i32;
type Stop = unsafe extern "system" fn(isize) -> i32;
type ChangePlugin = unsafe extern "system" fn(isize, *const u8, usize) -> i32;
type DescribePlugins =
    unsafe extern "system" fn(isize, *const u8, usize, *mut u8, usize, *mut usize) -> i32;
type DescribeCommands = unsafe extern "system" fn(isize, *mut u8, usize, *mut usize) -> i32;
type CallService = unsafe extern "system" fn(isize, *mut ManagedServiceCallArgs) -> i32;
type FlushInterest = unsafe extern "system" fn(isize) -> i32;
type PollOwnerWork = unsafe extern "system" fn(isize, *mut i32) -> i32;
type DrainOwnerWork = unsafe extern "system" fn(isize) -> i32;

#[repr(C)]
struct StartupInputs {
    scopes: *const u8,
    scope_bytes: usize,
    capabilities: *const Capabilities,
    capability_bytes: usize,
    full_routes: u64,
}

// Matches PluginLifecycleResult in the managed lifecycle ingress.
#[repr(i32)]
enum LifecycleStatus {
    Ok = 0,
    UnknownOwner = 1,
    InvalidPluginId = 2,
    Busy = 3,
    FailedOrIncomplete = 4,
    NotActive = 5,
    Unchanged = 6,
    Restored = 7,
}

#[derive(Clone, Copy)]
pub(in crate::slforge) struct ManagedServiceEndpoint {
    token: isize,
    call: CallService,
}

impl ManagedServiceEndpoint {
    pub(in crate::slforge) unsafe fn call(self, args: &mut ManagedServiceCallArgs) -> i32 {
        // SAFETY: the owner checks token admission and the caller retains the spans.
        unsafe { (self.call)(self.token, args) }
    }
}

struct OwnerWorkControl {
    poll: ManagedFunction<PollOwnerWork>,
    drain: ManagedFunction<DrainOwnerWork>,
    poll_failed: std::cell::Cell<bool>,
}

// Only InternalError can leave this attempt partly created. AlreadyBound belongs to somebody else.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ManagedState {
    NotStarted,
    Partial,
    Started,
    Unrecognized(i32),
}

pub(in crate::slforge) struct ManagedRuntime {
    callbacks: OwnedCallbacks,
    events: EventInterestOwner,
    start: ManagedFunction<Start>,
    get: ManagedFunction<Get>,
    stop: ManagedFunction<Stop>,
    unload_plugin: ManagedFunction<ChangePlugin>,
    reload_plugin: ManagedFunction<ChangePlugin>,
    load_plugin: ManagedFunction<ChangePlugin>,
    describe_plugins: ManagedFunction<DescribePlugins>,
    call_service: ManagedFunction<CallService>,
    set_cost: ManagedFunction<SetCost>,
    costs: Arc<CostRegistry>,
    cost_token: usize,
    bound: Option<Arc<wire::Events>>,
    lifetime: Option<Arc<()>>,
    routes: Vec<SubscriptionId>,
    sealed_empty_roster: bool,
    loader: AssemblyDelegateLoader,
    flush_interest: Option<ManagedFunction<FlushInterest>>,
    last_flush_error: Option<i32>,
    owner_work: Option<OwnerWorkControl>,
    state: ManagedState,
    command_endpoint: Option<Arc<super::commands::WireCommandEndpoint>>,
}

impl ManagedRuntime {
    pub(in crate::slforge) fn bind(
        nethost: &Path,
        assembly: &Path,
        dotnet_root: Option<&Path>,
    ) -> Result<Self, String> {
        if !nethost.is_absolute()
            || !assembly.is_absolute()
            || assembly.file_name().and_then(|f| f.to_str()) != Some("SLForge.Host.Game.dll")
        {
            return Err("explicit nethost and SLForge.Host.Game.dll paths are required".into());
        }
        let config = assembly.with_extension("runtimeconfig.json");
        let deps = assembly.with_extension("deps.json");
        let files = [nethost, assembly, &config, &deps];
        for file in files {
            if !file.is_file() {
                return Err(format!("missing greenfield host input: {}", file.display()));
            }
        }
        // SAFETY: this is the explicitly configured trusted assembly. No named backend is consulted.
        let loader = unsafe {
            match dotnet_root {
                Some(root) => slforge_host::hostfxr::load_trusted_component_with_dotnet_root(
                    nethost, assembly, &config, root,
                ),
                None => slforge_host::hostfxr::load_trusted_component(nethost, assembly, &config),
            }
        }?;
        let name = pdcstr!("SLForge.Greenfield.Game.GameIngress, SLForge.Host.Game");
        let start = loader
            .get_function_with_unmanaged_callers_only::<Start>(name, pdcstr!("StartGameHostV2"))
            .map_err(|error| format!("StartGameHostV2: {error}"))?;
        let get = loader
            .get_function_with_unmanaged_callers_only::<Get>(name, pdcstr!("GetGameEvents"))
            .map_err(|error| format!("GetGameEvents: {error}"))?;
        let stop = loader
            .get_function_with_unmanaged_callers_only::<Stop>(name, pdcstr!("StopGameHost"))
            .map_err(|error| format!("StopGameHost: {error}"))?;
        let set_cost = loader
            .get_function_with_unmanaged_callers_only::<SetCost>(name, pdcstr!("SetGameCostSink"))
            .map_err(|error| format!("SetGameCostSink: {error}"))?;
        // An older host prints to the console by itself.
        if let Ok(set_log) =
            loader.get_function_with_unmanaged_callers_only::<SetLog>(name, pdcstr!("SetServerLog"))
        {
            let on_screen = crate::LOGGER.get().is_some_and(|log| log.on_screen());
            unsafe { set_log(managed_log, i32::from(!on_screen)) };
        }
        let owner_work = match (
            loader.get_function_with_unmanaged_callers_only::<PollOwnerWork>(
                name,
                pdcstr!("GameOwnerHasPendingWork"),
            ),
            loader.get_function_with_unmanaged_callers_only::<DrainOwnerWork>(
                name,
                pdcstr!("DrainGameOwnerWork"),
            ),
        ) {
            (Ok(poll), Ok(drain)) => Some(OwnerWorkControl {
                poll,
                drain,
                poll_failed: std::cell::Cell::new(false),
            }),
            (
                Err(GetManagedFunctionError::TypeOrMethodNotFound),
                Err(GetManagedFunctionError::TypeOrMethodNotFound),
            ) => None,
            (poll, drain) => {
                return Err(format!(
                    "invalid Greenfield owner-work controls: poll={:?}, drain={:?}",
                    poll.err(),
                    drain.err()
                ));
            }
        };
        let bind_change = |method| {
            loader
                .get_function_with_unmanaged_callers_only::<ChangePlugin>(name, method)
                .map_err(|error| format!("invalid Greenfield lifecycle method: {error}"))
        };
        let unload_plugin = bind_change(pdcstr!("UnloadGamePlugin"))?;
        let reload_plugin = bind_change(pdcstr!("ReloadGamePlugin"))?;
        let load_plugin = bind_change(pdcstr!("LoadGamePlugin"))?;
        let describe_plugins = loader
            .get_function_with_unmanaged_callers_only::<DescribePlugins>(
                name,
                pdcstr!("DescribeGamePlugins"),
            )
            .map_err(|error| format!("DescribeGamePlugins: {error}"))?;
        let call_service = loader
            .get_function_with_unmanaged_callers_only::<CallService>(
                name,
                pdcstr!("CallGameService"),
            )
            .map_err(|error| format!("CallGameService: {error}"))?;
        let events = EventInterestOwner::new()?;
        let costs = Arc::new(CostRegistry::default());
        let cost_token = cost::issue_sink(Arc::clone(&costs))?;
        Ok(Self {
            callbacks: OwnedCallbacks::on_current_thread(),
            events,
            costs,
            cost_token,
            set_cost,
            start,
            get,
            stop,
            unload_plugin,
            reload_plugin,
            load_plugin,
            describe_plugins,
            call_service,
            bound: None,
            lifetime: None,
            routes: Vec::new(),
            loader,
            flush_interest: None,
            last_flush_error: None,
            sealed_empty_roster: false,
            owner_work,
            state: ManagedState::NotStarted,
            command_endpoint: None,
        })
    }

    pub(in crate::slforge) fn take_costs(&self) -> Vec<CostSnapshot> {
        self.costs.take_snapshot()
    }

    pub(in crate::slforge) fn costs(&self) -> &CostRegistry {
        &self.costs
    }

    pub(in crate::slforge) fn callback_view(&self) -> Arc<OwnerCallbacks> {
        Arc::clone(self.callbacks.view())
    }

    pub(in crate::slforge) fn service_endpoint(&self) -> ManagedServiceEndpoint {
        ManagedServiceEndpoint {
            token: self.event_owner_id(),
            call: *self.call_service,
        }
    }

    pub(in crate::slforge) fn event_owner_id(&self) -> isize {
        self.events.token().addr() as isize
    }

    pub(in crate::slforge) fn start(
        &mut self,
        game: *mut (),
        service: *mut (),
        mut scopes: Vec<ManagedScope>,
        bus: &mut EventBus,
    ) -> Result<(), String> {
        if self.state != ManagedState::NotStarted
            || game.is_null()
            || game.addr() == self.events.token().addr()
        {
            return Err("greenfield start requires two fresh, distinct owners".into());
        }
        for scope in &mut scopes {
            scope.plugins = absolute_scope(&scope.plugins)?;
            scope.configs = absolute_scope(&scope.configs)?;
            scope.data = absolute_scope(&scope.data)?;
            for dependency in &mut scope.dependencies {
                *dependency = absolute_scope(dependency)?;
            }
            scope.embedded_root = scope
                .embedded_root
                .as_deref()
                .map(absolute_scope)
                .transpose()?;
        }
        // Fixture processes can exercise individual absent and partial offers.
        let full_routes = !cfg!(test)
            || std::env::var_os("SLFORGE_TEST_FULL_GREENFIELD").is_some_and(|value| value == "1");
        let route_enabled =
            |flag| full_routes || std::env::var_os(flag).is_some_and(|value| value == "1");
        let generator_requested = route_enabled("SLFORGE_PRIVATE_GENERATOR_COHORT");
        let facility_requested = route_enabled("SLFORGE_PRIVATE_FACILITY_COHORT");
        let damage_requested = route_enabled("SLFORGE_PRIVATE_BEFORE_DAMAGE");
        let nextgen_active =
            std::env::var_os("SLFORGE_NEXTGEN_BEFORE_DAMAGE").is_some_and(|value| value == "1");
        let after_damage_explicit =
            std::env::var_os("SLFORGE_PRIVATE_AFTER_DAMAGE").is_some_and(|value| value == "1");
        let after_damage_requested =
            after_damage_requested(full_routes, nextgen_active, after_damage_explicit);
        let round_requested = route_enabled("SLFORGE_PRIVATE_ROUND_COHORT");
        let arrival_requested = route_enabled("SLFORGE_PRIVATE_PLAYER_ARRIVAL");
        let facility_props_post_requested = route_enabled("SLFORGE_PRIVATE_FACILITY_PROPS_POST");
        let scp049_resurrection_post_requested =
            route_enabled("SLFORGE_PRIVATE_SCP049_RESURRECTION_POST");
        let scp914_item_outcome_requested = route_enabled("SLFORGE_PRIVATE_SCP914_ITEM_OUTCOME");
        let scp914_requested = route_enabled("SLFORGE_PRIVATE_SCP914_POST");
        let voice_observations_requested = route_enabled("SLFORGE_PRIVATE_VOICE_OBSERVATIONS");
        let firearm_fire_requested = route_enabled("SLFORGE_PRIVATE_FIREARM_FIRE_POST");
        let thrown_grenade_requested = route_enabled("SLFORGE_PRIVATE_THROWN_GRENADE_POST");
        let local_observations_requested = route_enabled("SLFORGE_PRIVATE_LOCAL_OBSERVATIONS_POST");
        let round_observations_requested = route_enabled("SLFORGE_PRIVATE_ROUND_OBSERVATIONS");
        let player_transitions_requested = route_enabled("SLFORGE_PRIVATE_PLAYER_TRANSITIONS");
        let session_observations_requested = route_enabled("SLFORGE_PRIVATE_SESSION_OBSERVATIONS");
        let player_leaving_requested = route_enabled("SLFORGE_PRIVATE_PLAYER_LEAVING");
        let connection_state_post_requested =
            route_enabled("SLFORGE_PRIVATE_CONNECTION_STATE_POST");
        let stock_effect_state_requested = route_enabled("SLFORGE_PRIVATE_STOCK_EFFECT_STATE");
        let handcuff_post_requested = route_enabled("SLFORGE_PRIVATE_HANDCUFF_POST");
        let intercom_post_requested = route_enabled("SLFORGE_PRIVATE_INTERCOM_POST");
        let warhead_post_requested = route_enabled("SLFORGE_PRIVATE_WARHEAD_POST");
        let item_use_completed_requested = route_enabled("SLFORGE_PRIVATE_ITEM_USE_COMPLETED");
        let custom_effect_tick_requested = route_enabled("SLFORGE_PRIVATE_CUSTOM_EFFECT_TICK");
        let custom_effect_post_requested = route_enabled("SLFORGE_PRIVATE_CUSTOM_EFFECT_POST");
        let inventory_state_requested = route_enabled("SLFORGE_PRIVATE_INVENTORY_STATE_POST");
        let item_lifecycle_requested = route_enabled("SLFORGE_PRIVATE_ITEM_LIFECYCLE_POST");
        let pocket_requested = route_enabled("SLFORGE_PRIVATE_POCKET_POST");
        let opening_requested = route_enabled("SLFORGE_PRIVATE_CONNECTION_OPENING");
        let custom_effect_requested = route_enabled("SLFORGE_PRIVATE_BEFORE_CUSTOM_EFFECT");
        let cassie_radio_post_requested = route_enabled("SLFORGE_PRIVATE_CASSIE_RADIO_POST");
        let stock_item_post_requested = route_enabled("SLFORGE_PRIVATE_STOCK_ITEM_POST");
        let role_change_requested = route_enabled("SLFORGE_PRIVATE_BEFORE_ROLE_CHANGE");
        let player_outcome_requested = route_enabled("SLFORGE_PRIVATE_PLAYER_OUTCOME_POST");
        let inventory = serde_json::to_vec(&scopes).map_err(|error| error.to_string())?;
        if inventory.len() > 64 * 1024 {
            return Err("managed scope inventory exceeds 64 KiB".into());
        }
        let id = self.events.token().addr() as isize;
        let services = provider::services();
        let capabilities = Capabilities::new(game, service);
        let inputs = StartupInputs {
            scopes: inventory.as_ptr(),
            scope_bytes: inventory.len(),
            capabilities: &capabilities,
            capability_bytes: size_of::<Capabilities>(),
            full_routes: u64::from(full_routes),
        };
        // SAFETY: the managed entry copies the bounded tables/scopes; opaque IDs are never dereferenced.
        let status = unsafe {
            (self.start)(
                id,
                game.addr() as isize,
                (&raw const services).cast(),
                size_of::<wire::Services>(),
                &inputs,
                size_of::<StartupInputs>(),
            )
        };
        self.state = match status {
            0 => ManagedState::Started,
            2 | 5 => ManagedState::NotStarted,
            4 => ManagedState::Partial,
            other => ManagedState::Unrecognized(other),
        };
        if status != 0 {
            return Err(format!("StartGameHostV2 refused: {status}"));
        }

        // The managed instance is live but no native event has been admitted yet.
        let cost_status = unsafe { (self.set_cost)(id, self.cost_token, cost::record_cost) };
        if cost_status != 0 {
            return Err(format!("SetGameCostSink refused: {cost_status}"));
        }
        let mut table = wire::Events::default();
        let capacity = size_of::<wire::Events>();
        // SAFETY: only this owner's successfully started component receives the output prefix.
        let result = unsafe { (self.get)(id, (&raw mut table).cast(), capacity) };
        if result != 0 {
            return Err(format!("GetGameEvents refused: {result}"));
        }
        let events = Arc::new(
            unsafe { prefix::bind_events((&raw const table).cast(), capacity) }
                .map_err(|why| format!("invalid managed event prefix: {why:?}"))?,
        );
        if events.firearm_ads_changed.is_none() {
            return Err("this greenfield configuration requires committed firearm ADS".into());
        }
        if generator_requested && !events.has_generator_offer() {
            return Err("private Greenfield generator cohort requested but its full event prefix is unsupported".into());
        }
        if facility_requested && !events.has_facility_offer() {
            return Err("private Greenfield facility cohort requested but its full event prefix is unsupported".into());
        }
        if damage_requested && (events.bytes < 56 || events.before_damage.is_none()) {
            return Err("explicit Greenfield BeforeDamage unsupported: expected negotiated >=56 and non-null +40".into());
        }
        if after_damage_requested
            && (events.bytes < 688
                || events.before_damage_with_id.is_none()
                || events.after_damage.is_none())
        {
            // Additive negotiation: a host with the shorter table simply never
            // receives AfterDamage; requesting it explicitly is a startup error,
            // not a silent downgrade. The old BeforeDamage path stays valid.
            return Err(
                "explicit Greenfield AfterDamage unsupported: expected negotiated >=688 with non-null v2 pre + after callbacks"
                    .into(),
            );
        }
        if pocket_requested && !events.has_pocket_post_offer() {
            return Err("private Greenfield pocket post cohort requested but its full event prefix is unsupported".into());
        }
        if voice_observations_requested && !events.has_voice_observations_offer() {
            return Err("private Greenfield voice observations requested but its full event prefix is unsupported".into());
        }
        if firearm_fire_requested && !events.has_firearm_fire_post_offer() {
            return Err("private Greenfield firearm fire post requested but its full event prefix is unsupported".into());
        }
        if thrown_grenade_requested && !events.has_thrown_grenade_post_offer() {
            return Err("private Greenfield thrown/grenade post requested but its full event prefix is unsupported".into());
        }
        if local_observations_requested && !events.has_local_observations_post_offer() {
            return Err("private Greenfield local observations post requested but its full event prefix is unsupported".into());
        }
        if round_observations_requested && !events.has_round_observations_offer() {
            return Err("private Greenfield round observations requested but its full event prefix is unsupported".into());
        }
        if player_transitions_requested && !events.has_player_transitions_offer() {
            return Err("private Greenfield player transitions requested but its full event prefix is unsupported".into());
        }
        if session_observations_requested && !events.has_session_observations_offer() {
            return Err("private Greenfield session observations requested but its full event prefix is unsupported".into());
        }
        if player_leaving_requested && !events.has_player_leaving_offer() {
            return Err("private Greenfield player leaving requested but its full event prefix is unsupported".into());
        }
        if connection_state_post_requested && !events.has_connection_state_post_offer() {
            return Err("private Greenfield connection state post requested but its full event prefix is unsupported".into());
        }
        if stock_effect_state_requested && !events.has_stock_effect_state_offer() {
            return Err("private Greenfield stock effect state requested but its full event prefix is unsupported".into());
        }
        if handcuff_post_requested && !events.has_handcuff_post_offer() {
            return Err("private Greenfield handcuff post cohort requested but its full event prefix is unsupported".into());
        }
        if intercom_post_requested && !events.has_intercom_post_offer() {
            return Err("private Greenfield intercom post cohort requested but its full event prefix is unsupported".into());
        }
        if warhead_post_requested && !events.has_warhead_post_offer() {
            return Err("private Greenfield warhead post cohort requested but its full event prefix is unsupported".into());
        }
        if item_use_completed_requested && !events.has_item_use_completed_offer() {
            return Err("private Greenfield item use completed requested but its full event prefix is unsupported".into());
        }
        if player_outcome_requested && !events.has_player_outcome_post_offer() {
            return Err("private Greenfield player outcome post cohort requested but its full event prefix is unsupported".into());
        }
        if custom_effect_tick_requested && !events.has_custom_effect_tick_offer() {
            return Err("private Greenfield custom effect tick requested but its full 672-byte event prefix is unsupported".into());
        }
        if custom_effect_post_requested && !events.has_custom_effect_post_offer() {
            return Err("private Greenfield custom effect post cohort requested but its full event prefix is unsupported".into());
        }
        if inventory_state_requested && !events.has_inventory_state_post_offer() {
            return Err("private Greenfield inventory state post cohort requested but its full event prefix is unsupported".into());
        }
        if item_lifecycle_requested && !events.has_item_lifecycle_post_offer() {
            return Err("private Greenfield item lifecycle post cohort requested but its full event prefix is unsupported".into());
        }
        if facility_props_post_requested && !events.has_facility_props_post_offer() {
            return Err("private Greenfield facility props post requested but its full 664-byte event prefix is unsupported".into());
        }
        if scp049_resurrection_post_requested && !events.has_scp049_resurrection_post_offer() {
            return Err("private Greenfield SCP-049 resurrection requested but its full 640-byte event prefix is unsupported".into());
        }
        if scp914_item_outcome_requested && !events.has_scp914_item_outcome_offer() {
            return Err("private Greenfield SCP-914 item outcome requested but its full 648-byte event prefix is unsupported".into());
        }
        if scp914_requested && !events.has_scp914_post_offer() {
            return Err("private Greenfield SCP-914 post cohort requested but its full event prefix is unsupported".into());
        }
        if arrival_requested && !events.has_arrival_offer() {
            return Err("private Greenfield player arrival requested but its full event prefix is unsupported".into());
        }
        if round_requested && !events.has_round_offer() {
            return Err("private Greenfield round cohort requested but its full event prefix is unsupported".into());
        }
        let custom_effect_admitted =
            super::before_custom_effect::admit(custom_effect_requested, &events)?;
        let opening_admitted = super::connection_opening::admit(opening_requested, &events)?;
        let role_change_admitted =
            super::before_role_change::admit(role_change_requested, &events)?;
        if cassie_radio_post_requested && !events.has_cassie_radio_post_offer() {
            return Err("private Greenfield CASSIE/radio post requested but its full 632-byte event prefix is unsupported".into());
        }
        if stock_item_post_requested && !events.has_stock_item_post_offer() {
            return Err("private Greenfield stock item post requested but its full 616-byte event prefix is unsupported".into());
        }
        if events.player_healed.is_some() {
            let name = pdcstr!("SLForge.Greenfield.Game.GameIngress, SLForge.Host.Game");
            self.flush_interest = Some(
                self.loader
                    .get_function_with_unmanaged_callers_only::<FlushInterest>(
                        name,
                        pdcstr!("FlushEventInterest"),
                    )
                    .map_err(|why| format!("PlayerHealed requires FlushEventInterest: {why}"))?,
            );
        }
        let lifetime = Arc::new(());
        let scope = Arc::downgrade(&lifetime);
        self.lifetime = Some(lifetime);
        if route_enabled("SLFORGE_PRIVATE_GREENFIELD_COMMANDS") {
            type GetCommands = unsafe extern "system" fn(isize, *mut c_void, usize) -> i32;
            let name = pdcstr!("SLForge.Greenfield.Game.GameIngress, SLForge.Host.Game");
            let get = self
                .loader
                .get_function_with_unmanaged_callers_only::<GetCommands>(
                    name,
                    pdcstr!("GetGameCommands"),
                )
                .map_err(|why| format!("explicit Greenfield Commands unsupported: {why}"))?;
            let mut table = super::command_wire::Commands::default();
            // SAFETY: this exact owner successfully started and uses caller-owned table storage.
            let status = unsafe { get(id, (&raw mut table).cast(), size_of_val(&table)) };
            if status != 0 {
                return Err(format!("GetGameCommands refused: {status}"));
            }
            let endpoint = Arc::new(super::commands::WireCommandEndpoint::bind(id, table)?);
            self.routes.push(
                super::commands::subscribe_command_endpoint(
                    bus,
                    self.callbacks.view(),
                    &endpoint,
                    scope.clone(),
                )
                .map_err(|why| why.to_string())?,
            );
            self.command_endpoint = Some(endpoint);
            let describe = *self
                .loader
                .get_function_with_unmanaged_callers_only::<DescribeCommands>(
                    name,
                    pdcstr!("DescribeGameCommands"),
                )
                .map_err(|why| format!("DescribeGameCommands: {why}"))?;
            self.routes.push(
                super::commands::subscribe_command_list(
                    bus,
                    self.callbacks.view(),
                    scope.clone(),
                    move |output| {
                        let mut written = 0;
                        // SAFETY: the live scope keeps this owner started; the buffer outlives the call.
                        let status = unsafe {
                            describe(id, output.as_mut_ptr(), output.len(), &mut written)
                        };
                        if status == 0 {
                            Ok(written)
                        } else {
                            Err(status)
                        }
                    },
                )
                .map_err(|why| why.to_string())?,
            );
        }
        // The exact managed owner has started and acknowledged its cost sink. Only a
        // positive proof that its roster is empty AND sealed can omit the managed route.
        // SAFETY: this optional cold entry belongs to the validated producer of this table.
        self.sealed_empty_roster = unsafe { seal_empty_roster(&events, self.events.token()) };
        // Keep each successful subscription immediately, including when a later registration fails.
        if !self.sealed_empty_roster {
            self.routes.push(unsafe {
                subscribe_ads(
                    bus,
                    self.callbacks.view(),
                    &events,
                    self.events.token(),
                    scope.clone(),
                )
            }?);
            self.routes.push(unsafe {
                events::subscribe_notification(
                    bus,
                    self.callbacks.view(),
                    &events,
                    self.events.token(),
                    scope.clone(),
                    "item pickup",
                    events::publish_item_pickup,
                )
            }?);
            if events.item_dropped.is_some() {
                self.routes.push(unsafe {
                    events::subscribe_notification(
                        bus,
                        self.callbacks.view(),
                        &events,
                        self.events.token(),
                        scope.clone(),
                        "item drop",
                        events::publish_item_drop,
                    )
                }?);
            }
        }
        #[cfg(test)]
        let damage_probe_scope = scope.clone();
        if let Some(id) = unsafe {
            events::subscribe_healed(
                bus,
                self.callbacks.view(),
                &events,
                &self.events,
                scope.clone(),
            )
        }? {
            self.routes.push(id);
        }
        if generator_requested {
            // SAFETY: verified complete table, exact owner and live routes scope.
            unsafe {
                events::subscribe_generator_cohort(
                    &mut self.routes,
                    bus,
                    self.callbacks.view(),
                    &events,
                    self.events.token(),
                    &scope,
                )
            }?;
        }
        if facility_requested {
            // SAFETY: verified complete table, exact owner and live routes scope.
            unsafe {
                events::subscribe_facility_cohort(
                    &mut self.routes,
                    bus,
                    self.callbacks.view(),
                    &events,
                    self.events.token(),
                    &scope,
                )
            }?;
        }
        if damage_requested && !self.sealed_empty_roster {
            let route = unsafe {
                super::before_damage_probe::subscribe(
                    bus,
                    self.callbacks.view(),
                    &events,
                    self.events.token(),
                    scope.clone(),
                    #[cfg(test)]
                    super::before_damage_probe::requested_fault().unwrap_or(false),
                )
            }?;
            self.routes.extend(route);
        }
        if after_damage_requested && !self.sealed_empty_roster {
            // SAFETY: verified complete table, exact owner and live routes scope.
            let route = unsafe {
                super::before_damage_probe::subscribe_after_damage(
                    bus,
                    self.callbacks.view(),
                    &events,
                    self.events.token(),
                    scope.clone(),
                )
            }?;
            self.routes.extend(route);
        }
        #[cfg(test)]
        if !damage_requested
            && let Some(inject_fault) = super::before_damage_probe::requested_fault()
            && let Some(id) = unsafe {
                super::before_damage_probe::subscribe(
                    bus,
                    self.callbacks.view(),
                    &events,
                    self.events.token(),
                    damage_probe_scope,
                    inject_fault,
                )
            }?
        {
            self.routes.push(id);
        }
        if round_requested {
            // SAFETY: verified complete table, exact owner and live routes scope.
            unsafe {
                events::subscribe_round_cohort(
                    &mut self.routes,
                    bus,
                    self.callbacks.view(),
                    &events,
                    self.events.token(),
                    &scope,
                )
            }?;
        }
        if arrival_requested {
            // SAFETY: verified complete table, exact owner and live routes scope.
            unsafe {
                events::subscribe_player_arrival(
                    &mut self.routes,
                    bus,
                    self.callbacks.view(),
                    &events,
                    self.events.token(),
                    &scope,
                )
            }?;
        }
        if facility_props_post_requested {
            // SAFETY: verified complete table, exact owner and live routes scope.
            unsafe {
                events::subscribe_facility_props_post(
                    &mut self.routes,
                    bus,
                    self.callbacks.view(),
                    &events,
                    self.events.token(),
                    &scope,
                )
            }?;
        }
        if scp049_resurrection_post_requested {
            // SAFETY: verified complete table, exact owner and live routes scope.
            unsafe {
                events::subscribe_scp049_resurrection_post(
                    &mut self.routes,
                    bus,
                    self.callbacks.view(),
                    &events,
                    self.events.token(),
                    &scope,
                )
            }?;
        }
        if scp914_item_outcome_requested {
            // SAFETY: verified complete table, exact owner and live routes scope.
            unsafe {
                events::subscribe_scp914_item_outcome(
                    &mut self.routes,
                    bus,
                    self.callbacks.view(),
                    &events,
                    self.events.token(),
                    &scope,
                )
            }?;
        }
        if scp914_requested {
            // SAFETY: verified complete table, exact owner and live routes scope.
            unsafe {
                events::subscribe_scp914_post(
                    &mut self.routes,
                    bus,
                    self.callbacks.view(),
                    &events,
                    self.events.token(),
                    &scope,
                )
            }?;
        }
        if voice_observations_requested {
            // SAFETY: verified complete table, exact owner and live routes scope.
            unsafe {
                events::subscribe_voice_observations(
                    &mut self.routes,
                    bus,
                    self.callbacks.view(),
                    &events,
                    self.events.token(),
                    &scope,
                )
            }?;
        }
        if firearm_fire_requested {
            // SAFETY: verified complete table, exact owner and live routes scope.
            unsafe {
                events::subscribe_firearm_fire_post(
                    &mut self.routes,
                    bus,
                    self.callbacks.view(),
                    &events,
                    self.events.token(),
                    &scope,
                )
            }?;
        }
        if thrown_grenade_requested {
            // SAFETY: verified complete table, exact owner and live routes scope.
            unsafe {
                events::subscribe_thrown_grenade_post(
                    &mut self.routes,
                    bus,
                    self.callbacks.view(),
                    &events,
                    self.events.token(),
                    &scope,
                )
            }?;
        }
        if local_observations_requested {
            // SAFETY: verified complete table, exact owner and live routes scope.
            unsafe {
                events::subscribe_local_observations_post(
                    &mut self.routes,
                    bus,
                    self.callbacks.view(),
                    &events,
                    self.events.token(),
                    &scope,
                )
            }?;
        }
        if cassie_radio_post_requested {
            // SAFETY: verified complete table, exact owner and live routes scope.
            unsafe {
                events::subscribe_cassie_radio_post(
                    &mut self.routes,
                    bus,
                    self.callbacks.view(),
                    &events,
                    self.events.token(),
                    &scope,
                )
            }?;
        }
        if stock_item_post_requested {
            // SAFETY: verified complete table, exact owner and live routes scope.
            unsafe {
                events::subscribe_stock_item_post(
                    &mut self.routes,
                    bus,
                    self.callbacks.view(),
                    &events,
                    self.events.token(),
                    &scope,
                )
            }?;
        }
        if round_observations_requested {
            // SAFETY: verified complete table, exact owner and live routes scope.
            unsafe {
                events::subscribe_round_observations(
                    &mut self.routes,
                    bus,
                    self.callbacks.view(),
                    &events,
                    self.events.token(),
                    &scope,
                )
            }?;
        }
        if player_transitions_requested {
            // SAFETY: verified complete table, exact owner and live routes scope.
            unsafe {
                events::subscribe_player_transitions(
                    &mut self.routes,
                    bus,
                    self.callbacks.view(),
                    &events,
                    self.events.token(),
                    &scope,
                )
            }?;
        }
        if session_observations_requested {
            // SAFETY: verified complete table, exact owner and live routes scope.
            unsafe {
                events::subscribe_session_observations(
                    &mut self.routes,
                    bus,
                    self.callbacks.view(),
                    &events,
                    self.events.token(),
                    &scope,
                )
            }?;
        }
        if player_leaving_requested {
            // SAFETY: verified complete table, exact owner and live routes scope.
            unsafe {
                events::subscribe_player_leaving(
                    &mut self.routes,
                    bus,
                    self.callbacks.view(),
                    &events,
                    self.events.token(),
                    &scope,
                )
            }?;
        }
        if connection_state_post_requested {
            // SAFETY: verified complete table, exact owner and live routes scope.
            unsafe {
                events::subscribe_connection_state_post(
                    &mut self.routes,
                    bus,
                    self.callbacks.view(),
                    &events,
                    self.events.token(),
                    &scope,
                )
            }?;
        }
        if stock_effect_state_requested {
            // SAFETY: verified complete table, exact owner and live routes scope.
            unsafe {
                events::subscribe_stock_effect_state(
                    &mut self.routes,
                    bus,
                    self.callbacks.view(),
                    &events,
                    self.events.token(),
                    &scope,
                )
            }?;
        }
        if handcuff_post_requested {
            // SAFETY: verified complete table, exact owner and live routes scope.
            unsafe {
                events::subscribe_handcuff_post(
                    &mut self.routes,
                    bus,
                    self.callbacks.view(),
                    &events,
                    self.events.token(),
                    &scope,
                )
            }?;
        }
        if intercom_post_requested {
            // SAFETY: verified complete table, exact owner and live routes scope.
            unsafe {
                events::subscribe_intercom_post(
                    &mut self.routes,
                    bus,
                    self.callbacks.view(),
                    &events,
                    self.events.token(),
                    &scope,
                )
            }?;
        }
        if warhead_post_requested {
            // SAFETY: verified complete table, exact owner and live routes scope.
            unsafe {
                events::subscribe_warhead_post(
                    &mut self.routes,
                    bus,
                    self.callbacks.view(),
                    &events,
                    self.events.token(),
                    &scope,
                )
            }?;
        }
        if item_use_completed_requested {
            // SAFETY: verified complete table, exact owner and live routes scope.
            unsafe {
                events::subscribe_item_use_completed(
                    &mut self.routes,
                    bus,
                    self.callbacks.view(),
                    &events,
                    self.events.token(),
                    &scope,
                )
            }?;
        }
        if custom_effect_tick_requested && !self.sealed_empty_roster {
            // SAFETY: verified complete table, exact owner and live route scope.
            // Do not suppress a live owner based on an earlier cached zero:
            // PlayerHealed can synchronously add or dispose #77 before dispatch.
            unsafe {
                events::subscribe_custom_effect_tick(
                    &mut self.routes,
                    bus,
                    self.callbacks.view(),
                    &events,
                    self.events.token(),
                    &scope,
                )
            }?;
        }
        if custom_effect_post_requested {
            // SAFETY: verified full table and the exact installed owner scope.
            unsafe {
                events::subscribe_custom_effect_post(
                    &mut self.routes,
                    bus,
                    self.callbacks.view(),
                    &events,
                    self.events.token(),
                    &scope,
                )
            }?;
        }
        if inventory_state_requested {
            // SAFETY: verified complete table, exact owner and live routes scope.
            unsafe {
                events::subscribe_inventory_state_post(
                    &mut self.routes,
                    bus,
                    self.callbacks.view(),
                    &events,
                    self.events.token(),
                    &scope,
                )
            }?;
        }
        if item_lifecycle_requested {
            // SAFETY: verified complete table, exact owner and live routes scope.
            unsafe {
                events::subscribe_item_lifecycle_post(
                    &mut self.routes,
                    bus,
                    self.callbacks.view(),
                    &events,
                    self.events.token(),
                    &scope,
                )
            }?;
        }
        if pocket_requested {
            // SAFETY: verified complete table, exact owner and live routes scope.
            unsafe {
                events::subscribe_pocket_post(
                    &mut self.routes,
                    bus,
                    self.callbacks.view(),
                    &events,
                    self.events.token(),
                    &scope,
                )
            }?;
        }
        if opening_admitted && !self.sealed_empty_roster {
            let route = unsafe {
                super::connection_opening::subscribe(
                    bus,
                    self.callbacks.view(),
                    &events,
                    self.events.token(),
                    scope.clone(),
                )
            }?;
            self.routes.push(route);
        }
        if custom_effect_admitted && !self.sealed_empty_roster {
            let route = unsafe {
                super::before_custom_effect::subscribe(
                    bus,
                    self.callbacks.view(),
                    &events,
                    self.events.token(),
                    scope.clone(),
                )
            }?;
            self.routes.push(route);
        }
        if player_outcome_requested {
            // SAFETY: complete validated offer and same live owner.
            unsafe {
                events::subscribe_player_outcome_post(
                    &mut self.routes,
                    bus,
                    self.callbacks.view(),
                    &events,
                    self.events.token(),
                    &scope,
                )
            }?;
        }
        if role_change_admitted && !self.sealed_empty_roster {
            let route = unsafe {
                super::before_role_change::subscribe(
                    bus,
                    self.callbacks.view(),
                    &events,
                    self.events.token(),
                    scope.clone(),
                )
            }?;
            self.routes.push(route);
        }
        if full_routes && !self.sealed_empty_roster {
            // Commands take two routes that are not events: the calls and the list.
            let count = self.routes.len() - 2 * usize::from(self.command_endpoint.is_some());
            // The full legacy set is 82 routes; requesting the additive NextGen
            // AfterDamage callback adds the 83rd.
            let expected = if after_damage_requested { 83 } else { 82 };
            if count != expected {
                return Err(format!(
                    "expected {expected} Greenfield event routes, registered {count}"
                ));
            }
        }
        self.bound = Some(events);
        Ok(())
    }

    #[cfg(test)]
    pub(in crate::slforge) fn before_damage_probe_offer(&self) -> Option<(u32, bool, bool)> {
        self.bound.as_ref().map(|table| {
            (
                table.bytes,
                table.before_damage.is_some(),
                table.item_dropped.is_some(),
            )
        })
    }

    #[cfg(test)]
    pub(in crate::slforge) fn connection_opening_test_offer(&self) -> Option<(u32, bool, bool)> {
        self.bound.as_ref().map(|table| {
            (
                table.bytes,
                table.connection_opening.is_some(),
                table.pocket_dimension_captured.is_some()
                    && table.pocket_dimension_escaped.is_some()
                    && table.pocket_dimension_failed.is_some(),
            )
        })
    }

    #[cfg(test)]
    pub(in crate::slforge) fn before_custom_effect_test_offer(&self) -> Option<(u32, bool, bool)> {
        self.bound.as_ref().map(|t| {
            (
                t.bytes,
                t.before_custom_effect_applied.is_some(),
                t.item_use_completed.is_some(),
            )
        })
    }

    #[cfg(test)]
    pub(in crate::slforge) fn before_role_change_test_offer(&self) -> Option<(u32, bool)> {
        self.bound
            .as_ref()
            .map(|table| (table.bytes, table.before_role_change.is_some()))
    }

    pub(in crate::slforge) fn routes_label(&self) -> String {
        let count = self.routes.len() - usize::from(self.command_endpoint.is_some());
        if self.sealed_empty_roster {
            format!("{count} registered, empty roster sealed")
        } else {
            format!("{count} registered")
        }
    }

    /// A worker may change its subscriptions; only the owner thread can publish that new mask.
    pub(in crate::slforge) fn flush_event_interest(&mut self) {
        let Some(flush) = &self.flush_interest else {
            return;
        };
        // SAFETY: token and delegate belong to this started owner. No game-state borrow is exposed.
        let status = unsafe { flush(self.events.token().addr() as isize) };
        let error = (status != 0).then_some(status);
        if self.last_flush_error != error {
            self.events.set_poll_failed(error.is_some());
            if let Some(code) = error {
                crate::log(format!(
                    "event interest refresh failed ({code}); retrying next gameplay tick"
                ));
            }
            self.last_flush_error = error;
        }
    }

    fn active_owner_work(&self) -> Option<&OwnerWorkControl> {
        if self.state == ManagedState::Started && self.bound.is_some() && !self.sealed_empty_roster
        {
            self.owner_work.as_ref()
        } else {
            None
        }
    }

    pub(in crate::slforge) fn has_pending_work(&self) -> bool {
        let Some(control) = self.active_owner_work() else {
            return false;
        };
        let mut pending = -1;
        let token = self.events.token().addr() as isize;
        // SAFETY: this delegate and token belong to the started owner; the output is a local i32.
        let result = self
            .callbacks
            .view()
            .with_call(|| unsafe { (control.poll)(token, &mut pending) });
        let failed = !matches!(&result, Ok(0)) || !matches!(pending, 0 | 1);
        let previous_failure = control.poll_failed.replace(failed);
        if failed && !previous_failure {
            crate::log(format!("Greenfield owner-work poll refused: {result:?}"));
        }
        !failed && pending == 1
    }

    pub(in crate::slforge) fn drain_owner_work(&self) -> Result<(), String> {
        let Some(control) = self.active_owner_work() else {
            return Ok(());
        };
        let token = self.events.token().addr() as isize;
        // SAFETY: this delegate belongs to the started owner; the caller holds the command-phase scope with scoped game state published.
        let status = self
            .callbacks
            .view()
            .with_call(|| unsafe { (control.drain)(token) })?;
        if status != 0 {
            return Err(format!("Greenfield owner-work drain refused: {status}"));
        }
        Ok(())
    }

    pub(in crate::slforge) fn change_local_plugin(
        &self,
        op: super::super::LocalPluginChange,
        id: &str,
    ) -> Result<(), String> {
        use super::super::LocalPluginChange::{Load, Reload, Unload};
        use LifecycleStatus as Status;

        let verb = op.verb();
        if self.state != ManagedState::Started || self.bound.is_none() {
            return Err(format!("{verb} refused: Greenfield owner is not ready"));
        }
        let change = match op {
            Load => &self.load_plugin,
            Unload => &self.unload_plugin,
            Reload => &self.reload_plugin,
        };
        let token = self.events.token().addr() as isize;
        // SAFETY: this delegate belongs to the started owner; the borrowed ID remains live for the call.
        let status = self
            .callbacks
            .view()
            .with_call(|| unsafe { change(token, id.as_ptr(), id.len()) })?;
        let detail = match status {
            n if n == Status::Ok as i32 => return Ok(()),
            n if n == Status::UnknownOwner as i32 => "refused: unknown Greenfield owner",
            n if n == Status::InvalidPluginId as i32 => "refused: invalid plugin ID",
            n if n == Status::Busy as i32 => "refused: Greenfield lifecycle owner is busy",
            n if n == Status::FailedOrIncomplete as i32 => {
                "failed or retirement is incomplete; the plugin may already be inactive"
            }
            n if n == Status::NotActive as i32 => {
                "refused: plugin is not active (no retirement acknowledgment)"
            }
            n if op == Reload && n == Status::Unchanged as i32 => {
                "refused: original generation is still active"
            }
            n if op == Reload && n == Status::Restored as i32 => {
                "failed: previous code reactivated as a fresh generation; internal state is not restored"
            }
            _ => {
                return Err(format!(
                    "{verb} refused: unknown Greenfield lifecycle status {status}"
                ));
            }
        };
        Err(format!("{verb} {detail}"))
    }

    pub(in crate::slforge) fn plugin_roster(&self, id: Option<&str>) -> Result<String, String> {
        let query = id.unwrap_or("").as_bytes();
        let mut output = vec![0; 65536];
        let mut written = 0;
        // SAFETY: this synchronous query only receives the live owner and bounded buffers.
        let status = self.callbacks.view().with_call(|| unsafe {
            (self.describe_plugins)(
                self.event_owner_id(),
                query.as_ptr(),
                query.len(),
                output.as_mut_ptr(),
                output.len(),
                &mut written,
            )
        })?;
        if status != 0 || written > output.len() {
            return Err(format!("plugin roster query refused: {status}"));
        }
        output.truncate(written);
        String::from_utf8(output).map_err(|error| error.to_string())
    }

    pub(in crate::slforge) fn close_event_admission(&mut self, bus: Option<&mut EventBus>) {
        self.lifetime = None;
        self.flush_interest = None;
        if let Some(bus) = bus {
            for id in self.routes.drain(..).rev() {
                bus.unsubscribe(id);
            }
        } else {
            // The expired scope makes each handler inert; the event bus prunes it on dispatch.
            self.routes.clear();
        }
        self.bound = None;
        self.command_endpoint = None;
    }

    pub(in crate::slforge) fn stop(&mut self, bus: Option<&mut EventBus>) -> Result<bool, String> {
        self.callbacks.view().ensure_idle()?;
        self.close_event_admission(bus);
        match self.state {
            ManagedState::NotStarted => {
                self.callbacks.retire_if_idle()?;
                return Ok(false);
            }
            ManagedState::Unrecognized(code) => {
                return Err(format!(
                    "unrecognized startup code {code}; ownership uncertain"
                ));
            }
            ManagedState::Partial | ManagedState::Started => {}
        }
        // SAFETY: admission is closed, no callback is live, and this ID belongs to this startup attempt.
        let result = self
            .callbacks
            .view()
            .with_call(|| unsafe { (self.stop)(self.events.token().addr() as isize) })?;
        if result == 0 || (result == 1 && self.state == ManagedState::Partial) {
            self.callbacks.retire_if_idle()?;
            self.state = ManagedState::NotStarted;
            Ok(result == 0)
        } else {
            Err(format!(
                "StopGameHost not acknowledged: {result}; owner retained"
            ))
        }
    }
}

impl Drop for ManagedRuntime {
    fn drop(&mut self) {
        cost::release_sink(self.cost_token);
    }
}

/// Only a positive seal can omit committed notifications for an empty managed owner.
unsafe fn seal_empty_roster(table: &wire::Events, owner: *mut c_void) -> bool {
    if owner.is_null() {
        return false;
    }
    let Some(seal) = table.try_seal_empty_roster else {
        return false;
    };
    // SAFETY: the caller holds this started producer's exact table and owner ID.
    unsafe { seal(owner) == wire::SEALED_EMPTY_ROSTER_PROOF }
}

/// # Safety
/// Keep the managed event owner alive until the scoped registration has expired and callbacks drain.
pub(super) unsafe fn subscribe_ads(
    bus: &mut EventBus,
    callbacks: &Arc<OwnerCallbacks>,
    table: &Arc<wire::Events>,
    owner: *mut c_void,
    lifetime: std::sync::Weak<()>,
) -> Result<SubscriptionId, String> {
    // SAFETY: identical scoped-owner contract; shared committed notification admission.
    unsafe {
        events::subscribe_notification(
            bus,
            callbacks,
            table,
            owner,
            lifetime,
            "ADS",
            events::publish_firearm_ads,
        )
    }
}

fn absolute_scope(path: &Path) -> Result<PathBuf, String> {
    let invalid = || {
        format!(
            "expected an explicit local absolute scope without traversal: {}",
            path.display()
        )
    };
    if !path.is_absolute() || path.parent().is_none() {
        return Err(invalid());
    }
    let mut parts = path.components();
    #[cfg(windows)]
    let mut clean = {
        use std::path::Prefix;
        let Some(Component::Prefix(prefix)) = parts.next() else {
            return Err(invalid());
        };
        let (Prefix::Disk(drive) | Prefix::VerbatimDisk(drive)) = prefix.kind() else {
            return Err(invalid());
        };
        PathBuf::from(format!("{}:\\", char::from(drive)))
    };
    #[cfg(not(windows))]
    let mut clean = PathBuf::from("/");
    if parts.next() != Some(Component::RootDir) {
        return Err(invalid());
    }
    for part in parts {
        let Component::Normal(name) = part else {
            return Err(invalid());
        };
        clean.push(name);
    }
    Ok(clean)
}

/// Decides whether the native side must demand the NextGen-only `AfterDamage`
/// callback. Full routes cover the legacy route set; the additive v2/post table is
/// offered only while the host's NextGen bridge is active. An explicit private
/// request still demands the callback, so the negotiation check stays fail-closed.
fn after_damage_requested(full_routes: bool, nextgen_active: bool, explicit_request: bool) -> bool {
    explicit_request || (full_routes && nextgen_active)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_positive_seal_disables_the_ads_subscription() {
        let owner = std::ptr::without_provenance_mut(101);
        assert!(!unsafe { seal_empty_roster(&wire::Events::default(), owner) });
        unsafe extern "C" fn proof_or_status(owner: *mut c_void) -> i32 {
            // Unit-only provider: the key selects the reply without reading an address.
            match owner.addr() {
                1 => 0,
                2 => 1,
                3 => -1,
                4 => wire::SEALED_EMPTY_ROSTER_PROOF + 1,
                _ => wire::SEALED_EMPTY_ROSTER_PROOF,
            }
        }
        let table = wire::Events {
            try_seal_empty_roster: Some(proof_or_status),
            ..Default::default()
        };
        for (key, sealed) in [
            (0, false),
            (1, false),
            (2, false),
            (3, false),
            (4, false),
            (5, true),
        ] {
            let id = std::ptr::without_provenance_mut(key);
            assert_eq!(unsafe { seal_empty_roster(&table, id) }, sealed);
        }
    }

    #[test]
    fn managed_scopes_require_local_explicit_paths() {
        assert!(absolute_scope(Path::new("relative/Plugins")).is_err());
        #[cfg(windows)]
        {
            assert_eq!(
                absolute_scope(Path::new(r"\\?\D:\Scope\Plugins")).unwrap(),
                Path::new(r"D:\Scope\Plugins")
            );
            for invalid in [
                r"D:\",
                r"D:\scope\..\other",
                r"\\server\share\Plugins",
                r"\\.\Pipe\Plugins",
            ] {
                assert!(absolute_scope(Path::new(invalid)).is_err(), "{invalid}");
            }
        }
        #[cfg(unix)]
        {
            assert_ne!(
                absolute_scope(Path::new("/work/Plugins")).unwrap(),
                absolute_scope(Path::new("/work/plugins")).unwrap()
            );
            assert!(absolute_scope(Path::new("/work/a/../b")).is_err());
        }
    }
}

#[cfg(test)]
mod generator_cohort_tests {
    use super::*;
    unsafe extern "C" fn unused<T>(_: *mut c_void, _: *const T) -> i32 {
        unreachable!()
    }

    #[test]
    fn round_cohort_requires_whole_prefix_and_every_callback() {
        unsafe extern "C" fn owner_only(_: *mut c_void) -> i32 {
            unreachable!()
        }
        let mut table = wire::Events {
            bytes: 144,
            major: wire::MAJOR,
            item_picked_up: Some(unused),
            round_started: Some(unused),
            round_ended: Some(unused),
            round_restarted: Some(owner_only),
            ..Default::default()
        };
        let extent = size_of::<wire::Events>();
        for bytes in [40, 48, 56, 96, 120, 128, 136, 144] {
            table.bytes = bytes;
            let bound = unsafe { prefix::bind_events((&raw const table).cast(), extent) }.unwrap();
            assert_eq!(bound.has_round_offer(), bytes == 144);
            assert!(!bound.has_facility_offer());
            assert!(!bound.has_generator_offer());
        }
        table.round_started = None;
        assert!(!table.has_round_offer());
        table.round_started = Some(unused);
        table.round_ended = None;
        assert!(!table.has_round_offer());
        table.round_ended = Some(unused);
        table.round_restarted = None;
        assert!(!table.has_round_offer());
    }

    #[test]
    fn facility_cohort_requires_whole_prefix_and_every_typed_callback() {
        let mut table = wire::Events {
            bytes: 120,
            major: wire::MAJOR,
            item_picked_up: Some(unused),
            door_interacted: Some(unused),
            elevator_used: Some(unused),
            locker_toggled: Some(unused),
            ..Default::default()
        };
        let extent = size_of::<wire::Events>();
        for bytes in [40, 48, 56, 96, 104, 112, 120] {
            table.bytes = bytes;
            let bound = unsafe { prefix::bind_events((&raw const table).cast(), extent) }.unwrap();
            assert_eq!(bound.has_facility_offer(), bytes == 120);
            assert!(!bound.has_generator_offer(), "independent capability");
        }
        table.door_interacted = None;
        assert!(!table.has_facility_offer());
        table.door_interacted = Some(unused);
        table.elevator_used = None;
        assert!(!table.has_facility_offer());
        table.elevator_used = Some(unused);
        table.locker_toggled = None;
        assert!(!table.has_facility_offer());
    }

    #[test]
    fn generator_cohort_requires_whole_prefix_and_every_typed_callback() {
        let mut table = wire::Events {
            bytes: 96,
            major: wire::MAJOR,
            item_picked_up: Some(unused),
            generator_started: Some(unused),
            generator_engaged: Some(unused),
            generator_unlocked: Some(unused),
            generator_door_toggled: Some(unused),
            generator_activation_stopped: Some(unused),
            ..Default::default()
        };
        let extent = size_of::<wire::Events>();
        for bytes in [40, 48, 56, 64, 72, 80, 88, 96] {
            table.bytes = bytes;
            let bound = unsafe { prefix::bind_events((&raw const table).cast(), extent) }.unwrap();
            assert_eq!(bound.has_generator_offer(), bytes == 96);
        }
        table.generator_started = None;
        assert!(!table.has_generator_offer());
        table.generator_started = Some(unused);
        table.generator_engaged = None;
        assert!(!table.has_generator_offer());
        table.generator_engaged = Some(unused);
        table.generator_unlocked = None;
        assert!(!table.has_generator_offer());
        table.generator_unlocked = Some(unused);
        table.generator_door_toggled = None;
        assert!(!table.has_generator_offer());
        table.generator_door_toggled = Some(unused);
        table.generator_activation_stopped = None;
        assert!(!table.has_generator_offer());
        table.generator_activation_stopped = Some(unused);
        assert!(table.has_generator_offer());
    }

    #[test]
    fn nextgen_off_does_not_demand_the_after_damage_route() {
        // Production full-route demand must not require the NextGen-only v2/post
        // table: with NextGen OFF the host advertises only the documented v1 table.
        assert!(!after_damage_requested(true, false, false));
        assert!(!after_damage_requested(false, false, false));
    }

    #[test]
    fn nextgen_on_full_routes_still_demands_the_after_damage_route() {
        assert!(after_damage_requested(true, true, false));
    }

    #[test]
    fn explicit_after_damage_request_remains_fail_closed() {
        assert!(after_damage_requested(false, false, true));
        assert!(after_damage_requested(true, false, true));
    }
}
