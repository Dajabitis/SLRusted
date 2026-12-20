//! Existing veto, entered once at the native Mirror admission phase.
use super::wire::{ConnectionOpeningInput, ConnectionOpeningProposal, DecisionStatus, Events};
use core::ffi::c_void;
use sl_plugin_api::{Cancellable, ConnectionOpening, EventBus, SubscriptionId};
use slforge_inprocess::production::OwnerCallbacks;
use std::sync::{Arc, Weak};

#[cfg(test)]
thread_local! {
    static INJECTED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(in crate::slforge) fn take_injected() -> usize { INJECTED.with(|n| n.replace(0)) }

/// # Safety
/// Caller has matched the negotiated delegate with its started owner and lifetime.
pub(super) unsafe fn subscribe(
    bus: &mut EventBus,
    callbacks: &Arc<OwnerCallbacks>,
    table: &Arc<Events>,
    owner: *mut c_void,
    lifetime: Weak<()>,
) -> Result<SubscriptionId, String> {
    let decide = table.connection_opening.ok_or("ConnectionOpening slot missing")?;
    let table = Arc::downgrade(table);
    let callbacks = Arc::downgrade(callbacks);
    let token = owner.addr();
    #[cfg(test)]
    let inject = std::env::var("SLFORGE_CONNECTION_OPENING_CASE").as_deref() == Ok("fault");
    bus.subscribe_scoped(None, 0, lifetime, move |event: &mut ConnectionOpening| {
        let (Some(_table), Some(callbacks)) = (table.upgrade(), callbacks.upgrade()) else { return; };
        let request = ConnectionOpeningInput { connection_id: event.connection_id() };
        let mut proposal = ConnectionOpeningProposal { cancelled: i32::from(event.is_cancelled()) };
        let status = callbacks.with_call(|| {
            // SAFETY: this live owner guard keeps the delegate and borrowed stack values valid.
            unsafe { decide(std::ptr::without_provenance_mut(token), &request, &mut proposal) }
        });
        #[cfg(test)]
        if inject && matches!(&status, Ok(code) if *code == DecisionStatus::Ok as i32)
            && matches!(request.connection_id, 41 | 44)
        {
            proposal.cancelled = 2;
            INJECTED.with(|n| n.set(n.get() + 1));
        }
        match status {
            Ok(code) if code == DecisionStatus::Ok as i32 && (0..=1).contains(&proposal.cancelled) => {
                if proposal.cancelled == 1 { event.cancel(); }
            }
            Ok(_) => crate::log("SLForge greenfield ConnectionOpening: invalid managed response"),
            Err(error) => crate::log(format!("SLForge greenfield ConnectionOpening: {error}")),
        }
    }).map_err(|why| why.to_string())
}
