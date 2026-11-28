//! Statically registered Rust event handlers for SLRusted.
//!
//! This is an in-process API for trusted Rust code. It does not load dynamic libraries,
//! isolate handlers, provide a stable binary ABI, or claim LabAPI event compatibility.
//! Callbacks run synchronously in registration order and a panic propagates to the caller.

#![forbid(unsafe_code)]

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};

/// An event whose default action can be suppressed by a handler.
pub trait Cancellable {
    fn cancel(&mut self);
    fn is_cancelled(&self) -> bool;
}

/// An opaque registration token. It is valid only for the bus that issued it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SubscriptionId {
    event_type: TypeId,
    id: u64,
}

/// No further listener identifiers can be assigned by this bus.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RegistrationExhausted;

impl fmt::Display for RegistrationExhausted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("event subscription identifiers exhausted")
    }
}

impl std::error::Error for RegistrationExhausted {}

type Callback = Box<dyn FnMut(&mut dyn Any) + Send + Sync>;
static NEXT_SUBSCRIPTION: AtomicU64 = AtomicU64::new(0);

fn next_subscription(counter: &AtomicU64) -> Result<u64, RegistrationExhausted> {
    counter
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |value| {
            value.checked_add(1)
        })
        .map(|previous| previous + 1)
        .map_err(|_| RegistrationExhausted)
}

struct Subscription {
    id: u64,
    callback: Callback,
}

/// Type-directed event subscriptions. Removing a token preserves the order of the others.
#[derive(Default)]
pub struct EventBus {
    handlers: HashMap<TypeId, Vec<Subscription>>,
}

impl fmt::Debug for EventBus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EventBus")
            .field("event_types", &self.handlers.len())
            .field(
                "subscriptions",
                &self.handlers.values().map(Vec::len).sum::<usize>(),
            )
            .finish()
    }
}

impl EventBus {
    /// Subscribe to an event type. A handler must be removed explicitly when no longer needed.
    pub fn subscribe<E: Any + Send>(
        &mut self,
        mut handler: impl FnMut(&mut E) + Send + Sync + 'static,
    ) -> Result<SubscriptionId, RegistrationExhausted> {
        let id = next_subscription(&NEXT_SUBSCRIPTION)?;
        let event_type = TypeId::of::<E>();
        self.handlers
            .entry(event_type)
            .or_default()
            .push(Subscription {
                id,
                callback: Box::new(move |value| {
                    if let Some(event) = value.downcast_mut::<E>() {
                        handler(event);
                    }
                }),
            });
        Ok(SubscriptionId { event_type, id })
    }

    /// Remove a subscription previously created by this bus.
    pub fn unsubscribe(&mut self, token: SubscriptionId) -> bool {
        let Some(handlers) = self.handlers.get_mut(&token.event_type) else {
            return false;
        };
        let Some(index) = handlers.iter().position(|handler| handler.id == token.id) else {
            return false;
        };
        drop(handlers.remove(index));
        if handlers.is_empty() {
            self.handlers.remove(&token.event_type);
        }
        true
    }

    /// Dispatch to all handlers for this type, even if an earlier handler cancelled the event.
    pub fn dispatch<E: Any + Send>(&mut self, event: &mut E) -> usize {
        let Some(handlers) = self.handlers.get_mut(&TypeId::of::<E>()) else {
            return 0;
        };
        for handler in handlers.iter_mut() {
            (handler.callback)(event);
        }
        handlers.len()
    }
}

/// A Mirror connection is about to be registered after transport acceptance.
///
/// This exposes a local connection identifier only; it is not a player/authentication event.
#[derive(Debug)]
pub struct ConnectionOpening {
    connection_id: i32,
    cancelled: bool,
}

impl ConnectionOpening {
    pub fn new(connection_id: i32) -> Self {
        Self {
            connection_id,
            cancelled: false,
        }
    }

    pub fn connection_id(&self) -> i32 {
        self.connection_id
    }
}

impl Cancellable for ConnectionOpening {
    fn cancel(&mut self) {
        self.cancelled = true;
    }

    fn is_cancelled(&self) -> bool {
        self.cancelled
    }
}

/// A Mirror connection was registered.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ConnectionOpened {
    pub connection_id: i32,
}

/// A previously registered Mirror connection was removed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ConnectionClosed {
    pub connection_id: i32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn handlers_run_in_order_and_cancellation_is_visible_to_later_handlers() {
        let mut bus = EventBus::default();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let first = Arc::clone(&calls);
        bus.subscribe::<ConnectionOpening>(move |event| {
            first.lock().unwrap().push(1);
            event.cancel();
        })
        .unwrap();
        let second = Arc::clone(&calls);
        bus.subscribe::<ConnectionOpening>(move |event| {
            assert!(event.is_cancelled());
            second.lock().unwrap().push(2);
        })
        .unwrap();
        let mut event = ConnectionOpening::new(4);
        assert_eq!(bus.dispatch(&mut event), 2);
        assert!(event.is_cancelled());
        assert_eq!(*calls.lock().unwrap(), [1, 2]);
    }

    #[test]
    fn removing_a_listener_leaves_other_types_and_handlers_intact() {
        let mut bus = EventBus::default();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let called = Arc::clone(&calls);
        let removed = bus
            .subscribe::<ConnectionOpened>(move |_| called.lock().unwrap().push(1))
            .unwrap();
        let called = Arc::clone(&calls);
        bus.subscribe::<ConnectionOpened>(move |_| called.lock().unwrap().push(2))
            .unwrap();
        let called = Arc::clone(&calls);
        bus.subscribe::<ConnectionClosed>(move |_| called.lock().unwrap().push(3))
            .unwrap();
        assert!(bus.unsubscribe(removed));
        assert!(!bus.unsubscribe(removed));
        assert_eq!(bus.dispatch(&mut ConnectionOpened { connection_id: 8 }), 1);
        assert_eq!(bus.dispatch(&mut ConnectionClosed { connection_id: 8 }), 1);
        assert_eq!(*calls.lock().unwrap(), [2, 3]);
    }

    #[test]
    fn exhausted_identifiers_do_not_overwrite_existing_subscriptions() {
        let counter = AtomicU64::new(u64::MAX);
        assert_eq!(next_subscription(&counter), Err(RegistrationExhausted));
    }

    #[test]
    fn token_from_another_bus_cannot_remove_a_handler() {
        let mut first = EventBus::default();
        let mut second = EventBus::default();
        let foreign = first.subscribe::<ConnectionOpened>(|_| {}).unwrap();
        second.subscribe::<ConnectionOpened>(|_| {}).unwrap();
        assert!(!second.unsubscribe(foreign));
        assert_eq!(
            second.dispatch(&mut ConnectionOpened { connection_id: 1 }),
            1
        );
    }
}
