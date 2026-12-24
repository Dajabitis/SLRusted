//! Deterministic, generation-owned event dispatch for the damage events.
//!
//! Mirrors the C# `SLForge.NextGen.Runtime.Events.EventBus`:
//! handlers run in the total order (1) priority descending, (2) plugin id
//! ascending (bytewise ordinal), (3) generation ascending, (4) subscription
//! sequence ascending. The order does not depend on subscription arrival order.
//! Each pre-handler gets a private staged copy; a panic isolates and rolls back
//! that handler only. A successful veto is sticky. Post handlers receive an
//! immutable `&AfterDamageArgs`.
//!
//! Generation ownership: a subscription stores its owner, and dispatch skips a
//! subscription that was revoked or whose owner is inactive. Unloading the owner
//! (`EventOwner::deactivate`) therefore stops future dispatch even if the owner
//! never revokes the handle. Unlike C#, the Rust bus exposes no reentrant path to
//! handlers (a handler never receives `&mut EventBus`), so no depth guard is needed
//! here; the C# bus has a depth limit of 32.

use std::any::Any;
use std::cmp::Ordering;
use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};

use slforge_nextgen_contracts::EventKind;

use crate::payload::{AfterDamageArgs, BeforeDamageArgs};

/// Maximum nested dispatch depth. Matches the C# `EventBus.MaxDispatchDepth`.
/// The Rust bus has no reentrant dispatch path, so the guard is a structural
/// invariant plus a future-proofing ceiling.
pub const MAX_DISPATCH_DEPTH: u32 = 32;

/// A plugin generation that owns subscriptions.
#[derive(Debug, Clone)]
pub struct EventOwner {
    plugin_id: String,
    generation: u64,
    active: Arc<AtomicBool>,
}

impl EventOwner {
    /// Creates an active owner. `plugin_id` must be non-empty and `generation` positive.
    pub fn new(plugin_id: impl Into<String>, generation: u64) -> Self {
        let plugin_id = plugin_id.into();
        assert!(!plugin_id.trim().is_empty(), "plugin id must be non-empty");
        assert!(generation > 0, "generation must be positive");
        EventOwner {
            plugin_id,
            generation,
            active: Arc::new(AtomicBool::new(true)),
        }
    }

    /// Plugin id.
    pub fn plugin_id(&self) -> &str {
        &self.plugin_id
    }

    /// Process-unique generation number.
    pub const fn generation(&self) -> u64 {
        self.generation
    }

    /// True only while the generation is active. Never reactivates.
    pub fn is_active(&self) -> bool {
        self.active.load(AtomicOrdering::Acquire)
    }

    /// Marks the generation inactive. Idempotent. After this, dispatch skips every
    /// subscription owned by this generation even if the handle was never revoked.
    pub fn deactivate(&self) {
        self.active.store(false, AtomicOrdering::Release);
    }
}

/// Why a subscription was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubscribeError {
    /// The owner generation was already inactive (draining, disabled or unloaded).
    OwnerInactive,
}

impl fmt::Display for SubscribeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SubscribeError::OwnerInactive => write!(f, "the owner generation is not active"),
        }
    }
}

impl std::error::Error for SubscribeError {}

/// Monotonic handle for one registration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SubscriptionId(u64);

impl SubscriptionId {
    /// The raw handle value.
    pub const fn value(self) -> u64 {
        self.0
    }
}

/// How one handler invocation finished.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandlerOutcome {
    /// The handler returned normally without newly cancelling the event.
    Completed,
    /// The handler returned normally and cancelled the event (sticky).
    Cancelled,
    /// The handler panicked. Its staged changes were rolled back and the panic was isolated.
    Faulted,
}

/// One handler invocation in exact dispatch order. Diagnostic data only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandlerInvocation {
    /// Event kind.
    pub kind: EventKind,
    /// Owning plugin id.
    pub plugin_id: String,
    /// Owning generation.
    pub generation: u64,
    /// Configured priority (higher runs first).
    pub priority: i32,
    /// Subscription sequence.
    pub sequence: u64,
    /// Optional handler name.
    pub handler_name: Option<String>,
    /// Outcome of the invocation.
    pub outcome: HandlerOutcome,
}

/// A handler panic isolated by the dispatcher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventFault {
    /// Event kind.
    pub kind: EventKind,
    /// Owning plugin id.
    pub plugin_id: String,
    /// Owning generation.
    pub generation: u64,
    /// Configured priority.
    pub priority: i32,
    /// Subscription sequence.
    pub sequence: u64,
    /// Optional handler name.
    pub handler_name: Option<String>,
    /// Text of the panic payload (a `&str`/`String` panic message, or a placeholder).
    pub message: String,
}

impl EventFault {
    /// Short diagnostic summary.
    pub fn describe(&self) -> String {
        format!(
            "{:?}: handler '{}' owned by {}#{} panicked: {}",
            self.kind,
            self.handler_name.as_deref().unwrap_or("<unnamed>"),
            self.plugin_id,
            self.generation,
            self.message
        )
    }
}

/// Result of a pre-damage dispatch.
#[derive(Debug, Clone)]
pub struct BeforeDispatch {
    /// Handlers invoked, in dispatch order.
    pub invocations: Vec<HandlerInvocation>,
    /// Isolated panics, in dispatch order.
    pub faults: Vec<EventFault>,
    /// True when the depth ceiling was reached and no handler was invoked.
    pub depth_exceeded: bool,
}

/// Result of a post-damage dispatch.
#[derive(Debug, Clone)]
pub struct AfterDispatch {
    /// Handlers invoked, in dispatch order.
    pub invocations: Vec<HandlerInvocation>,
    /// Isolated panics, in dispatch order.
    pub faults: Vec<EventFault>,
    /// True when the depth ceiling was reached and no handler was invoked.
    pub depth_exceeded: bool,
}

type BeforeCallback = Box<dyn FnMut(&mut BeforeDamageArgs) + Send>;
type AfterCallback = Box<dyn FnMut(&AfterDamageArgs) + Send>;

enum Handler {
    Before(BeforeCallback),
    After(AfterCallback),
}

struct Entry {
    id: SubscriptionId,
    kind: EventKind,
    owner: EventOwner,
    priority: i32,
    sequence: u64,
    name: Option<String>,
    revoked: bool,
    handler: Handler,
}

/// Deterministic event bus for the two damage events.
pub struct EventBus {
    entries: Vec<Entry>,
    next_sequence: u64,
    next_id: u64,
    dispatch_depth: u32,
}

impl Default for EventBus {
    fn default() -> Self {
        EventBus::new()
    }
}

impl EventBus {
    /// Creates an empty bus.
    pub const fn new() -> Self {
        EventBus {
            entries: Vec::new(),
            next_sequence: 0,
            next_id: 0,
            dispatch_depth: 0,
        }
    }

    /// Number of registrations that have not been revoked.
    pub fn subscription_count(&self) -> usize {
        self.entries.iter().filter(|entry| !entry.revoked).count()
    }

    /// Current nested dispatch depth (zero outside dispatch).
    pub const fn dispatch_depth(&self) -> u32 {
        self.dispatch_depth
    }

    /// Subscribes to `BeforeDamage`. Returns `OwnerInactive` if the owner is inactive.
    pub fn subscribe_before<F>(
        &mut self,
        owner: &EventOwner,
        priority: i32,
        name: Option<&str>,
        handler: F,
    ) -> Result<SubscriptionId, SubscribeError>
    where
        F: FnMut(&mut BeforeDamageArgs) + Send + 'static,
    {
        self.subscribe(
            owner,
            EventKind::BeforeDamage,
            priority,
            name,
            Handler::Before(Box::new(handler)),
        )
    }

    /// Subscribes to `AfterDamage`. Returns `OwnerInactive` if the owner is inactive.
    pub fn subscribe_after<F>(
        &mut self,
        owner: &EventOwner,
        priority: i32,
        name: Option<&str>,
        handler: F,
    ) -> Result<SubscriptionId, SubscribeError>
    where
        F: FnMut(&AfterDamageArgs) + Send + 'static,
    {
        self.subscribe(
            owner,
            EventKind::AfterDamage,
            priority,
            name,
            Handler::After(Box::new(handler)),
        )
    }

    fn subscribe(
        &mut self,
        owner: &EventOwner,
        kind: EventKind,
        priority: i32,
        name: Option<&str>,
        handler: Handler,
    ) -> Result<SubscriptionId, SubscribeError> {
        if !owner.is_active() {
            return Err(SubscribeError::OwnerInactive);
        }

        self.next_sequence += 1;
        self.next_id += 1;
        let id = SubscriptionId(self.next_id);
        self.entries.push(Entry {
            id,
            kind,
            owner: owner.clone(),
            priority,
            sequence: self.next_sequence,
            name: name.map(str::to_owned),
            revoked: false,
            handler,
        });
        Ok(id)
    }

    /// Revokes one registration. Returns true only if it was live.
    pub fn revoke(&mut self, id: SubscriptionId) -> bool {
        match self.entries.iter_mut().find(|entry| entry.id == id) {
            Some(entry) if !entry.revoked => {
                entry.revoked = true;
                true
            }
            _ => false,
        }
    }

    /// Revokes every registration owned by `plugin_id` at `generation`.
    pub fn revoke_owner(&mut self, plugin_id: &str, generation: u64) -> usize {
        self.revoke_where(|entry| {
            entry.owner.plugin_id() == plugin_id && entry.owner.generation() == generation
        })
    }

    /// Revokes every registration owned by `plugin_id` at any generation.
    pub fn revoke_plugin(&mut self, plugin_id: &str) -> usize {
        self.revoke_where(|entry| entry.owner.plugin_id() == plugin_id)
    }

    /// Revokes every registration whose owner is inactive.
    pub fn revoke_inactive(&mut self) -> usize {
        self.revoke_where(|entry| !entry.owner.is_active())
    }

    fn revoke_where(&mut self, mut predicate: impl FnMut(&Entry) -> bool) -> usize {
        let mut count = 0;
        for entry in self.entries.iter_mut() {
            if !entry.revoked && predicate(entry) {
                entry.revoked = true;
                count += 1;
            }
        }
        count
    }

    /// Dispatches `BeforeDamage` synchronously in deterministic order.
    ///
    /// Each handler receives a private staged clone of the committed baseline. On
    /// normal return its changes are merged into the baseline (amount, type and a
    /// sticky veto); on panic its staged copy is dropped, rolling back all of its
    /// effects. The caller's `args` is updated once at the end and never mid-dispatch.
    pub fn dispatch_before(&mut self, args: &mut BeforeDamageArgs) -> BeforeDispatch {
        if self.dispatch_depth + 1 > MAX_DISPATCH_DEPTH {
            return BeforeDispatch {
                invocations: Vec::new(),
                faults: Vec::new(),
                depth_exceeded: true,
            };
        }

        self.dispatch_depth += 1;
        let result = self.dispatch_before_inner(args);
        self.dispatch_depth -= 1;
        result
    }

    fn dispatch_before_inner(&mut self, args: &mut BeforeDamageArgs) -> BeforeDispatch {
        let mut entries = std::mem::take(&mut self.entries);
        entries.sort_by(compare_entries);
        let mut baseline = args.clone();
        let mut invocations = Vec::new();
        let mut faults = Vec::new();

        for entry in entries.iter_mut() {
            if entry.kind != EventKind::BeforeDamage || entry.revoked || !entry.owner.is_active() {
                continue;
            }

            let kind = entry.kind;
            let plugin_id = entry.owner.plugin_id().to_owned();
            let generation = entry.owner.generation();
            let priority = entry.priority;
            let sequence = entry.sequence;
            let handler_name = entry.name.clone();

            let mut staged = baseline.clone();
            let was_cancelled = baseline.is_cancelled();
            let outcome = match &mut entry.handler {
                Handler::Before(callback) => {
                    match catch_unwind(AssertUnwindSafe(|| callback(&mut staged))) {
                        Ok(()) => {
                            baseline.merge_from(&staged);
                            if !was_cancelled && baseline.is_cancelled() {
                                HandlerOutcome::Cancelled
                            } else {
                                HandlerOutcome::Completed
                            }
                        }
                        Err(payload) => {
                            // Rollback: the staged copy is dropped; baseline is untouched.
                            faults.push(EventFault {
                                kind,
                                plugin_id: plugin_id.clone(),
                                generation,
                                priority,
                                sequence,
                                handler_name: handler_name.clone(),
                                message: panic_message(payload),
                            });
                            HandlerOutcome::Faulted
                        }
                    }
                }
                Handler::After(_) => continue,
            };

            invocations.push(HandlerInvocation {
                kind,
                plugin_id,
                generation,
                priority,
                sequence,
                handler_name,
                outcome,
            });
        }

        *args = baseline;
        self.entries = entries;
        BeforeDispatch {
            invocations,
            faults,
            depth_exceeded: false,
        }
    }

    /// Dispatches `AfterDamage` synchronously in deterministic order.
    ///
    /// Post handlers receive a shared immutable reference; there is no veto surface.
    /// A panic is isolated and reported, and cannot undo the already-applied commit.
    pub fn dispatch_after(&mut self, args: &AfterDamageArgs) -> AfterDispatch {
        if self.dispatch_depth + 1 > MAX_DISPATCH_DEPTH {
            return AfterDispatch {
                invocations: Vec::new(),
                faults: Vec::new(),
                depth_exceeded: true,
            };
        }

        self.dispatch_depth += 1;
        let result = self.dispatch_after_inner(args);
        self.dispatch_depth -= 1;
        result
    }

    fn dispatch_after_inner(&mut self, args: &AfterDamageArgs) -> AfterDispatch {
        let mut entries = std::mem::take(&mut self.entries);
        entries.sort_by(compare_entries);
        let mut invocations = Vec::new();
        let mut faults = Vec::new();

        for entry in entries.iter_mut() {
            if entry.kind != EventKind::AfterDamage || entry.revoked || !entry.owner.is_active() {
                continue;
            }

            let kind = entry.kind;
            let plugin_id = entry.owner.plugin_id().to_owned();
            let generation = entry.owner.generation();
            let priority = entry.priority;
            let sequence = entry.sequence;
            let handler_name = entry.name.clone();

            let outcome = match &mut entry.handler {
                Handler::After(callback) => match catch_unwind(AssertUnwindSafe(|| callback(args)))
                {
                    Ok(()) => HandlerOutcome::Completed,
                    Err(payload) => {
                        faults.push(EventFault {
                            kind,
                            plugin_id: plugin_id.clone(),
                            generation,
                            priority,
                            sequence,
                            handler_name: handler_name.clone(),
                            message: panic_message(payload),
                        });
                        HandlerOutcome::Faulted
                    }
                },
                Handler::Before(_) => continue,
            };

            invocations.push(HandlerInvocation {
                kind,
                plugin_id,
                generation,
                priority,
                sequence,
                handler_name,
                outcome,
            });
        }

        self.entries = entries;
        AfterDispatch {
            invocations,
            faults,
            depth_exceeded: false,
        }
    }
}

/// Total order: priority descending, plugin id ascending, generation ascending,
/// subscription sequence ascending.
fn compare_entries(a: &Entry, b: &Entry) -> Ordering {
    b.priority
        .cmp(&a.priority)
        .then_with(|| a.owner.plugin_id().cmp(b.owner.plugin_id()))
        .then_with(|| a.owner.generation().cmp(&b.owner.generation()))
        .then_with(|| a.sequence.cmp(&b.sequence))
}

fn panic_message(payload: Box<dyn Any + Send>) -> String {
    if let Some(message) = payload.downcast_ref::<&str>() {
        (*message).to_owned()
    } else if let Some(message) = payload.downcast_ref::<String>() {
        message.clone()
    } else {
        "non-string panic payload".to_owned()
    }
}
