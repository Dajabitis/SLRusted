//! Cancellable pre-role bridge attached only after its explicit cold offer is negotiated.
use super::wire::{BeforeRoleChangeProposal, DecisionStatus, Events, PlayerIdentityV1};
use core::ffi::c_void;
use sl_plugin_api::{BeforeRoleChange, Cancellable, EventBus, SubscriptionId};
use slforge_host::callbacks::OwnerCallbacks;
use std::sync::{Arc, Weak};

pub(super) fn admit(requested: bool, table: &Events) -> Result<bool, String> {
    if !requested {
        return Ok(false);
    }
    if table.bytes < 584 || table.before_role_change.is_none() {
        return Err("explicit Greenfield BeforeRoleChange unsupported: expected negotiated >=584 and non-null +576".into());
    }
    Ok(true)
}

// No domain revalidation here: the actual Session owns supported roles and effects.
// A rejected response cannot partially edit the event or remove any prior cancel.
fn apply_response(
    event: &mut BeforeRoleChange,
    status: i32,
    proposal: BeforeRoleChangeProposal,
) -> bool {
    if status != DecisionStatus::Ok as i32 || !matches!(proposal.cancelled, 0 | 1) {
        return false;
    }
    let (Ok(role), Ok(flags)) = (
        i8::try_from(proposal.new_role),
        u8::try_from(proposal.spawn_flags),
    ) else {
        return false;
    };
    event.set_new_role(role);
    event.set_spawn_flags(flags);
    if proposal.cancelled == 1 {
        event.cancel();
    }
    true
}

/// # Safety
/// Caller has matched the delegate with its started owner and its live route lifetime.
pub(super) unsafe fn subscribe(
    bus: &mut EventBus,
    callbacks: &Arc<OwnerCallbacks>,
    table: &Arc<Events>,
    owner: *mut c_void,
    lifetime: Weak<()>,
) -> Result<SubscriptionId, String> {
    let decide = table
        .before_role_change
        .ok_or("BeforeRoleChange slot missing")?;
    let table = Arc::downgrade(table);
    let callbacks = Arc::downgrade(callbacks);
    let token = owner.addr();
    bus.subscribe_scoped(None, 0, lifetime, move |event: &mut BeforeRoleChange| {
        let (Some(_table), Some(callbacks)) = (table.upgrade(), callbacks.upgrade()) else {
            return;
        };
        // A role set by plugin code: the managed side takes no decision inside its own callback.
        if callbacks.ensure_idle().is_err() {
            return;
        }
        let reason = event.change_reason().as_bytes();
        if event.connection_id() < 0 || reason.len() > 4096 {
            return;
        }
        let actor = PlayerIdentityV1 {
            connection_id: event.connection_id(),
            net_id: event.net_id(),
            player_id: event.player_id(),
            reserved: 0,
            incarnation: event.player_incarnation(),
        };
        let mut proposal = BeforeRoleChangeProposal {
            new_role: i32::from(event.new_role()),
            spawn_flags: u32::from(event.spawn_flags()),
            cancelled: i32::from(event.is_cancelled()),
        };
        let previous_role = i32::from(event.previous_role());
        let status = callbacks.with_call(|| {
            // SAFETY: immutable stack identity/reason and separate mutable proposal
            // are bounded synchronous borrows; no GameApi context is installed here.
            unsafe {
                decide(
                    std::ptr::without_provenance_mut(token),
                    &actor,
                    previous_role,
                    reason.as_ptr(),
                    reason.len() as i32,
                    &mut proposal,
                )
            }
        });
        if !matches!(status, Ok(code) if apply_response(event, code, proposal)) {
            crate::log("SLForge greenfield BeforeRoleChange: invalid managed response");
        }
    })
    .map_err(|why| why.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_cold_prefix_requires_full_offered_decision() {
        unsafe extern "C" fn decision(
            _: *mut c_void,
            _: *const PlayerIdentityV1,
            _: i32,
            _: *const u8,
            _: i32,
            _: *mut BeforeRoleChangeProposal,
        ) -> i32 {
            0
        }
        use super::super::prefix::{BindError, bind_events};
        use super::super::wire::{ItemPickedUp, MAJOR};
        unsafe extern "C" fn pickup(_: *mut c_void, _: *const ItemPickedUp) -> i32 {
            0
        }
        let mut table = Events {
            major: MAJOR,
            item_picked_up: Some(pickup),
            ..Events::default()
        };
        let bind = |value: &Events| {
            // SAFETY: this is a full owned immutable allocation with trusted inert callbacks.
            unsafe {
                bind_events(
                    std::ptr::from_ref(value).cast::<c_void>(),
                    core::mem::size_of::<Events>(),
                )
            }
        };
        table.before_role_change = Some(decision);
        for bytes in [56, 576] {
            table.bytes = bytes;
            let bound = bind(&table).unwrap();
            assert_eq!(bound.bytes, bytes);
            assert!(
                bound.before_role_change.is_none(),
                "prefix must not read its truncated tail"
            );
            assert!(!admit(false, &bound).unwrap());
            assert!(admit(true, &bound).is_err());
        }
        // Caller capacity 583 is legal on the managed offer, which reports 576.
        // A provider claiming a 583-byte initialized header is a different invalid case.
        table.bytes = 583;
        assert!(matches!(bind(&table), Err(BindError::BadExtent)));

        table.bytes = 584;
        table.before_role_change = None;
        assert!(admit(true, &bind(&table).unwrap()).is_err());
        table.before_role_change = Some(decision);
        let full = bind(&table).unwrap();
        assert!(admit(true, &full).unwrap());
        assert!(!admit(false, &full).unwrap());
    }

    #[test]
    fn a_role_set_by_a_plugin_is_not_put_to_the_plugins() {
        unsafe extern "C" fn decision(
            _: *mut c_void,
            _: *const PlayerIdentityV1,
            _: i32,
            _: *const u8,
            _: i32,
            proposal: *mut BeforeRoleChangeProposal,
        ) -> i32 {
            // SAFETY: the subscriber lends a live proposal for this call.
            unsafe { (*proposal).cancelled = 1 };
            0
        }
        let owned = slforge_host::callbacks::OwnedCallbacks::on_current_thread();
        let callbacks = owned.view().clone();
        let table = Arc::new(Events {
            before_role_change: Some(decision),
            ..Events::default()
        });
        let lifetime = Arc::new(());
        let mut bus = EventBus::default();
        // SAFETY: the callback ignores the owner token and every borrow outlives the dispatches.
        unsafe {
            subscribe(
                &mut bus,
                &callbacks,
                &table,
                std::ptr::null_mut(),
                Arc::downgrade(&lifetime),
            )
        }
        .unwrap();
        let mut dispatch = || {
            let mut event = BeforeRoleChange::new(1, 2, 3, 4, 5, 6, 0, "test".into());
            bus.dispatch(&mut event);
            event.is_cancelled()
        };
        assert!(dispatch());
        assert!(!callbacks.with_call(&mut dispatch).unwrap());
    }

    #[test]
    fn rejects_mutations_atomically_and_preserves_a_prior_veto() {
        let mut event = BeforeRoleChange::new(1, 2, -3, 4, 5, 6, 0x81, "direct".into());
        event.cancel();
        for (status, new_role, spawn_flags, cancelled) in
            [(2, 8, 0, 0), (0, 128, 0, 0), (0, 8, 256, 0), (0, 8, 0, 2)]
        {
            let response = BeforeRoleChangeProposal {
                new_role,
                spawn_flags,
                cancelled,
            };
            assert!(!apply_response(&mut event, status, response));
            assert_eq!(
                (event.new_role(), event.spawn_flags(), event.is_cancelled()),
                (6, 0x81, true)
            );
        }
        assert!(apply_response(
            &mut event,
            0,
            BeforeRoleChangeProposal {
                new_role: -128,
                spawn_flags: 255,
                cancelled: 0,
            }
        ));
        assert_eq!(
            (
                event.previous_role(),
                event.new_role(),
                event.spawn_flags(),
                event.is_cancelled()
            ),
            (5, -128, 255, true)
        );
        assert_eq!(
            (
                event.connection_id(),
                event.net_id(),
                event.player_id(),
                event.player_incarnation(),
                event.change_reason()
            ),
            (1, 2, -3, 4, "direct")
        );
    }
}
