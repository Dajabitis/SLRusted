//! Existing veto, entered once at the native Mirror admission phase.
use super::wire::{ConnectionOpeningInput, ConnectionOpeningProposal, DecisionStatus, Events};
use core::ffi::c_void;
use sl_plugin_api::{Cancellable, ConnectionOpening, EventBus, SubscriptionId};
use slforge_host::callbacks::OwnerCallbacks;
use std::sync::{Arc, Weak};

#[cfg(test)]
thread_local! {
    static INJECTED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(in crate::slforge) fn take_injected() -> usize {
    INJECTED.with(|n| n.replace(0))
}

/// Cold gate also rejects an unsolicited valid offer: no installed route without explicit opt-in.
pub(super) fn admit(requested: bool, table: &Events) -> Result<bool, String> {
    if !requested {
        return Ok(false);
    }
    if table.bytes < 264 || table.connection_opening.is_none() {
        return Err("explicit Greenfield ConnectionOpening unsupported: expected negotiated >=264 and non-null +256".into());
    }
    Ok(true)
}

#[cfg(test)]
#[test]
fn unsolicited_non_null_264_offer_does_not_admit() {
    unsafe extern "C" fn never_called(
        _: *mut c_void,
        _: *const ConnectionOpeningInput,
        _: *mut ConnectionOpeningProposal,
    ) -> i32 {
        unreachable!("cold admission cannot call the decision delegate")
    }
    // A structural model of a producer offering the tail unconditionally, not an archived product.
    let mut offer = Events {
        bytes: 264,
        connection_opening: Some(never_called),
        ..Default::default()
    };
    assert_eq!(admit(false, &offer), Ok(false));
    assert_eq!(admit(true, &offer), Ok(true));
    offer.bytes = 256;
    assert!(admit(true, &offer).is_err());
    offer.bytes = 264;
    offer.connection_opening = None;
    assert!(admit(true, &offer).is_err());
}

/// # Safety
/// Caller has matched the negotiated delegate with its started owner and lifetime.
pub(super) unsafe fn subscribe(
    bus: &mut EventBus,
    callbacks: &Arc<OwnerCallbacks>,
    table: &Arc<Events>,
    owner: *mut c_void,
    lifetime: Weak<()>,
) -> Result<SubscriptionId, String> {
    let decide = table
        .connection_opening
        .ok_or("ConnectionOpening slot missing")?;
    let table = Arc::downgrade(table);
    let callbacks = Arc::downgrade(callbacks);
    let token = owner.addr();
    #[cfg(test)]
    let inject = std::env::var("SLFORGE_CONNECTION_OPENING_CASE").as_deref() == Ok("fault");
    bus.subscribe_scoped(None, 0, lifetime, move |event: &mut ConnectionOpening| {
        let (Some(_table), Some(callbacks)) = (table.upgrade(), callbacks.upgrade()) else {
            return;
        };
        let request = ConnectionOpeningInput {
            connection_id: event.connection_id(),
        };
        let mut proposal = ConnectionOpeningProposal {
            cancelled: i32::from(event.is_cancelled()),
        };
        let status = callbacks.with_call(|| {
            // SAFETY: this live owner guard keeps the delegate and borrowed stack values valid.
            unsafe {
                decide(
                    std::ptr::without_provenance_mut(token),
                    &request,
                    &mut proposal,
                )
            }
        });
        #[cfg(test)]
        if inject
            && matches!(&status, Ok(code) if *code == DecisionStatus::Ok as i32)
            && matches!(request.connection_id, 43 | 44)
        {
            // The first reply had requested a real managed veto; rejection must discard it.
            // The second already carried a native veto; rejection must not clear it.
            assert_eq!(
                proposal.cancelled, 1,
                "fault must follow a valid vetoed proposal"
            );
            proposal.cancelled = 2;
            INJECTED.with(|n| n.set(n.get() + 1));
        }
        match status {
            Ok(code)
                if code == DecisionStatus::Ok as i32 && (0..=1).contains(&proposal.cancelled) =>
            {
                if proposal.cancelled == 1 {
                    event.cancel();
                }
            }
            Ok(_) => crate::log("SLForge greenfield ConnectionOpening: invalid managed response"),
            Err(error) => crate::log(format!("SLForge greenfield ConnectionOpening: {error}")),
        }
    })
    .map_err(|why| why.to_string())
}
