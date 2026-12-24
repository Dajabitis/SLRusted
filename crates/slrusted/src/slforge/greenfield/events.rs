use super::{interest, wire};
use core::ffi::c_void;
use sl_game::players::NO_CONNECTION;
use sl_plugin_api::{
    EventBus, FirearmAdsChanged, ItemDropped, ItemPickedUp, PlayerHealed, SubscriptionId,
};
use slforge_host::callbacks::OwnerCallbacks;
use std::sync::Arc;
use std::sync::atomic::Ordering;

#[cfg(test)]
thread_local! {
    static ADS_CROSSINGS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(in crate::slforge) fn take_ads_crossings() -> usize {
    ADS_CROSSINGS.with(|count| count.replace(0))
}

fn payload(event: &FirearmAdsChanged) -> Option<wire::FirearmAdsChanged> {
    if event.connection_id == NO_CONNECTION || event.net_id == 0 || event.player_incarnation == 0 {
        return None;
    }
    Some(wire::FirearmAdsChanged {
        incarnation: event.player_incarnation,
        connection: event.connection_id,
        net: event.net_id,
        player: event.player_id,
        item_type: event.item_type,
        serial: event.serial,
        aimed: u8::from(event.aimed),
        reserved: 0,
    })
}

/// # Safety
/// The caller must borrow the bound table and context of this exact Host generation
/// until the call returns. Neither the context nor the payload is a game object.
pub(super) unsafe fn publish_firearm_ads(
    callbacks: &OwnerCallbacks,
    events: &wire::Events,
    context: *mut c_void,
    event: &FirearmAdsChanged,
) -> Result<(), String> {
    let Some(notify) = events.firearm_ads_changed else {
        return Ok(());
    };
    let Some(payload) = payload(event) else {
        return Ok(());
    };
    let status = callbacks.with_call(|| {
        #[cfg(test)]
        ADS_CROSSINGS.with(|count| count.set(count.get() + 1));
        // SAFETY: the owner guard stays live across the call; the receiver borrows the stack payload.
        unsafe { notify(context, &payload) }
    })?;
    if status == wire::NotificationStatus::Ok as i32 {
        Ok(())
    } else {
        Err(format!("managed firearm ADS failed: {status}"))
    }
}

type Notify<E> = unsafe fn(&OwnerCallbacks, &wire::Events, *mut c_void, &E) -> Result<(), String>;

/// Register one committed notification; the EventBus and this callback share the owner scope.
/// The publisher reads a payload snapshot and cannot write back to the gameplay event.
///
/// # Safety
/// Keep the managed event owner alive until the scoped registration has expired and callbacks drain.
pub(super) unsafe fn subscribe_notification<E: Send + 'static>(
    bus: &mut EventBus,
    callbacks: &Arc<OwnerCallbacks>,
    table: &Arc<wire::Events>,
    owner: *mut c_void,
    lifetime: std::sync::Weak<()>,
    name: &'static str,
    notify: Notify<E>,
) -> Result<SubscriptionId, String> {
    let events = Arc::downgrade(table);
    let callbacks = Arc::downgrade(callbacks);
    let token = owner.addr();
    bus.subscribe_scoped(None, 0, lifetime, move |event: &mut E| {
        let (Some(events), Some(callbacks)) = (events.upgrade(), callbacks.upgrade()) else {
            return;
        };
        // SAFETY: the owner scope and our strong references outlive this synchronous call.
        if let Err(error) = unsafe {
            notify(
                &callbacks,
                &events,
                std::ptr::without_provenance_mut(token),
                event,
            )
        } {
            crate::log(format!("greenfield {name}: {error}"));
        }
    })
    .map_err(|error| error.to_string())
}

/// # Safety
/// The typed callback and context must belong to this exact live owner and
/// permit a synchronous borrow of the supplied payload.
unsafe fn forward_notification<T>(
    callbacks: &OwnerCallbacks,
    notify: unsafe extern "C" fn(*mut c_void, *const T) -> i32,
    context: *mut c_void,
    payload: &T,
    event: &'static str,
) -> Result<(), String> {
    // SAFETY: the owner guard covers the entire synchronous borrow.
    let status = callbacks.with_call(|| unsafe { notify(context, payload) })?;
    if status == wire::NotificationStatus::Ok as i32 {
        Ok(())
    } else {
        Err(format!("managed {event} failed: {status}"))
    }
}

fn item_pickup_payload(event: &ItemPickedUp) -> wire::ItemPickedUp {
    wire::ItemPickedUp {
        connection_id: event.connection_id,
        net_id: event.net_id,
        player_id: event.player_id,
        incarnation: event.player_incarnation,
        serial: event.serial,
        item_type: event.item_type,
        pickup_net_id: event.pickup_net_id,
        // Unused fields match the existing named Host's pickup snapshot.
        previous_serial: 0,
        previous_type: 0,
        source: event.source,
        from_locker: i32::from(event.from_locker),
        reason: 0,
        cause: 0,
    }
}

/// # Safety
/// Table, callback guard and context must belong to this exact live managed owner.
pub(super) unsafe fn publish_item_pickup(
    callbacks: &OwnerCallbacks,
    events: &wire::Events,
    context: *mut c_void,
    event: &ItemPickedUp,
) -> Result<(), String> {
    let Some(notify) = events.item_picked_up else {
        return Ok(());
    };
    let value = item_pickup_payload(event);
    // SAFETY: these are the exact owner's bound callback, context and stack payload.
    unsafe { forward_notification(callbacks, notify, context, &value, "item pickup") }
}

/// # Safety
/// Table, callback guard and context must belong to this exact live managed owner.
pub(super) unsafe fn publish_item_drop(
    callbacks: &OwnerCallbacks,
    events: &wire::Events,
    context: *mut c_void,
    event: &ItemDropped,
) -> Result<(), String> {
    let Some(notify) = events.item_dropped else {
        return Ok(());
    };
    let value = wire::ItemDropped {
        connection_id: event.connection_id,
        net_id: event.net_id,
        player_id: event.player_id,
        incarnation: event.player_incarnation,
        serial: event.serial,
        item_type: event.item_type,
        pickup_net_id: event.pickup_net_id,
        reason: event.reason,
    };
    // SAFETY: these are the exact owner's bound callback, context and stack payload.
    unsafe { forward_notification(callbacks, notify, context, &value, "item drop") }
}

fn project_generator_started(event: &sl_plugin_api::GeneratorStarted) -> wire::GeneratorStarted {
    wire::GeneratorStarted {
        connection_id: event.connection_id,
        net_id: event.net_id,
        player_id: event.player_id,
        incarnation: event.player_incarnation,
        generator_net_id: event.generator_net_id,
    }
}

fn project_generator_engaged(event: &sl_plugin_api::GeneratorEngaged) -> wire::GeneratorEngaged {
    wire::GeneratorEngaged {
        connection_id: event.connection_id,
        net_id: event.net_id,
        player_id: event.player_id,
        incarnation: event.player_incarnation,
        generator_net_id: event.generator_net_id,
    }
}

fn project_generator_unlocked(event: &sl_plugin_api::GeneratorUnlocked) -> wire::GeneratorUnlocked {
    wire::GeneratorUnlocked {
        connection_id: event.connection_id,
        net_id: event.net_id,
        player_id: event.player_id,
        incarnation: event.player_incarnation,
        generator_net_id: event.generator_net_id,
    }
}

fn project_generator_door_toggled(
    event: &sl_plugin_api::GeneratorDoorToggled,
) -> wire::GeneratorDoorToggled {
    wire::GeneratorDoorToggled {
        connection_id: event.connection_id,
        net_id: event.net_id,
        player_id: event.player_id,
        incarnation: event.player_incarnation,
        generator_net_id: event.generator_net_id,
        opened: i32::from(event.opened),
    }
}

fn project_generator_activation_stopped(
    event: &sl_plugin_api::GeneratorActivationStopped,
) -> wire::GeneratorActivationStopped {
    wire::GeneratorActivationStopped {
        connection_id: event.connection_id,
        net_id: event.net_id,
        player_id: event.player_id,
        incarnation: event.player_incarnation,
        generator_net_id: event.generator_net_id,
        via_cancel_button: i32::from(event.via_cancel_button),
    }
}

fn project_door_interacted(event: &sl_plugin_api::DoorInteracted) -> wire::DoorInteracted {
    wire::DoorInteracted {
        connection_id: event.connection_id,
        net_id: event.net_id,
        player_id: event.player_id,
        incarnation: event.player_incarnation,
        door_net_id: event.door_net_id,
        collider_id: event.collider_id,
        opened: i32::from(event.opened),
    }
}

fn project_elevator_used(event: &sl_plugin_api::ElevatorUsed) -> wire::ElevatorUsed {
    wire::ElevatorUsed {
        connection_id: event.connection_id,
        net_id: event.net_id,
        player_id: event.player_id,
        incarnation: event.player_incarnation,
        elevator_net_id: event.elevator_net_id,
        collider_id: event.collider_id,
    }
}

fn project_locker_toggled(event: &sl_plugin_api::LockerToggled) -> wire::LockerToggled {
    wire::LockerToggled {
        connection_id: event.connection_id,
        net_id: event.net_id,
        player_id: event.player_id,
        incarnation: event.player_incarnation,
        locker_net_id: event.locker_net_id,
        chamber: event.chamber,
        collider_id: event.collider_id,
        opened: i32::from(event.opened),
    }
}

fn post_player_identity(
    connection_id: i32,
    net_id: u32,
    player_id: i32,
    incarnation: u64,
) -> wire::PlayerIdentityV1 {
    wire::PlayerIdentityV1 {
        connection_id,
        net_id,
        player_id,
        reserved: 0,
        incarnation,
    }
}

fn project_pocket_dimension_captured(
    event: &sl_plugin_api::PocketDimensionCaptured,
) -> wire::PocketCapturePostV1 {
    wire::PocketCapturePostV1 {
        victim: post_player_identity(
            event.connection_id,
            event.net_id,
            event.player_id,
            event.player_incarnation,
        ),
        attacker: post_player_identity(
            event.attacker_connection_id,
            event.attacker_net_id,
            event.attacker_player_id,
            event.attacker_incarnation,
        ),
    }
}

fn project_pocket_dimension_escaped(
    event: &sl_plugin_api::PocketDimensionEscaped,
) -> wire::PlayerIdentityV1 {
    post_player_identity(
        event.connection_id,
        event.net_id,
        event.player_id,
        event.player_incarnation,
    )
}

fn project_pocket_dimension_failed(
    event: &sl_plugin_api::PocketDimensionFailed,
) -> wire::PlayerIdentityV1 {
    // Native captured this incarnation before death changed the role.
    post_player_identity(
        event.connection_id,
        event.net_id,
        event.player_id,
        event.player_incarnation,
    )
}

fn project_player_handcuffed(event: &sl_plugin_api::PlayerHandcuffed) -> wire::HandcuffedPostV1 {
    wire::HandcuffedPostV1 {
        victim: post_player_identity(
            event.connection_id,
            event.net_id,
            event.player_id,
            event.player_incarnation,
        ),
        attacker: post_player_identity(
            event.attacker_connection_id,
            event.attacker_net_id,
            event.attacker_player_id,
            event.attacker_incarnation,
        ),
    }
}

fn project_player_handcuffs_removed(
    event: &sl_plugin_api::PlayerHandcuffsRemoved,
) -> wire::HandcuffsRemovedPostV1 {
    wire::HandcuffsRemovedPostV1 {
        victim: post_player_identity(
            event.connection_id,
            event.net_id,
            event.player_id,
            event.player_incarnation,
        ),
        cause: event.cause,
        reserved_tail: 0,
    }
}

fn project_intercom_usage_started(
    event: &sl_plugin_api::IntercomUsageStarted,
) -> wire::PlayerIdentityV1 {
    post_player_identity(
        event.connection_id,
        event.net_id,
        event.player_id,
        event.player_incarnation,
    )
}

fn project_warhead_started(event: &sl_plugin_api::WarheadStarted) -> wire::WarheadStartedPostV1 {
    wire::WarheadStartedPostV1 {
        automatic: i32::from(event.automatic),
    }
}

fn project_warhead_cancelled(event: &sl_plugin_api::WarheadCancelled) -> wire::PlayerIdentityV1 {
    post_player_identity(
        event.connection_id,
        event.net_id,
        event.player_id,
        event.player_incarnation,
    )
}

fn project_warhead_lever_toggled(
    event: &sl_plugin_api::WarheadLeverToggled,
) -> wire::WarheadLeverPostV1 {
    wire::WarheadLeverPostV1 {
        actor: post_player_identity(
            event.connection_id,
            event.net_id,
            event.player_id,
            event.player_incarnation,
        ),
        panel: event.panel_net_id,
        enabled: i32::from(event.enabled),
    }
}

fn project_warhead_panel_unlocked(
    event: &sl_plugin_api::WarheadPanelUnlocked,
) -> wire::WarheadUnlockPostV1 {
    wire::WarheadUnlockPostV1 {
        actor: post_player_identity(
            event.connection_id,
            event.net_id,
            event.player_id,
            event.player_incarnation,
        ),
        panel: event.panel_net_id,
        reserved_tail: 0,
    }
}

fn project_item_selected(event: &sl_plugin_api::ItemSelected) -> wire::ItemSelectedPostV1 {
    wire::ItemSelectedPostV1 {
        connection_id: event.connection_id,
        net_id: event.net_id,
        player_id: event.player_id,
        reserved: 0,
        incarnation: event.player_incarnation,
        serial: event.serial,
        item_type: event.item_type,
        previous_serial: event.previous_serial,
        previous_type: event.previous_type,
    }
}

fn project_item_removed(event: &sl_plugin_api::ItemRemoved) -> wire::ItemRemovedPostV1 {
    wire::ItemRemovedPostV1 {
        connection_id: event.connection_id,
        net_id: event.net_id,
        player_id: event.player_id,
        reserved: 0,
        incarnation: event.player_incarnation,
        serial: event.serial,
        item_type: event.item_type,
        cause: event.cause,
        reserved_tail: 0,
    }
}

fn project_attachment_changed(
    event: &sl_plugin_api::AttachmentChanged,
) -> wire::AttachmentChangedPostV1 {
    wire::AttachmentChangedPostV1 {
        connection_id: event.connection_id,
        net_id: event.net_id,
        player_id: event.player_id,
        reserved: 0,
        incarnation: event.player_incarnation,
        serial: event.serial,
        item_type: event.item_type,
        old_code: event.old_code,
        new_code: event.new_code,
    }
}

// The input event already owns both strings. No copy is needed for transport;
// metadata and both byte spans are used only during the guarded synchronous call.
fn project_item_use_completed(
    event: &sl_plugin_api::ItemUseCompleted,
) -> (wire::ItemUseCompletedV1, *const u8, *const u8) {
    let (generation, type_generation, id, state) = if let Some(item) = &event.custom {
        (
            item.generation,
            item.type_generation,
            item.type_id.as_bytes(),
            item.state.as_bytes(),
        )
    } else {
        (0, 0, &[][..], &[][..])
    };
    (
        wire::ItemUseCompletedV1 {
            connection_id: event.connection_id,
            net_id: event.net_id,
            player_id: event.player_id,
            reserved: 0,
            incarnation: event.player_incarnation,
            serial: event.serial,
            item_type: event.item_type,
            instance_generation: generation,
            type_generation,
            type_bytes: u32::try_from(id.len()).expect("owned type is bounded"),
            state_bytes: u32::try_from(state.len()).expect("owned state is bounded"),
        },
        if id.is_empty() {
            std::ptr::null()
        } else {
            id.as_ptr()
        },
        if state.is_empty() {
            std::ptr::null()
        } else {
            state.as_ptr()
        },
    )
}

fn project_role_change_completed(
    event: &sl_plugin_api::RoleChangeCompleted,
) -> (wire::RoleChangedV1, *const u8) {
    let reason = event.change_reason.as_bytes();
    (
        wire::RoleChangedV1 {
            actor: wire::PlayerIdentityV1 {
                connection_id: event.connection_id,
                net_id: event.net_id,
                player_id: event.player_id,
                reserved: 0,
                incarnation: event.player_incarnation,
            },
            previous_role: i32::from(event.previous_role),
            new_role: i32::from(event.new_role),
            flags: u32::from(event.spawn_flags),
            reason_bytes: i32::try_from(reason.len()).unwrap_or(i32::MAX),
        },
        if reason.is_empty() {
            std::ptr::null()
        } else {
            reason.as_ptr()
        },
    )
}

fn project_player_died(event: &sl_plugin_api::PlayerDied) -> wire::PlayerDiedV1 {
    let attacker = event
        .attacker
        .map(|connection_id| wire::PlayerIdentityV1 {
            connection_id,
            net_id: event.attacker_net_id,
            player_id: event.attacker_player_id,
            reserved: 0,
            incarnation: event.attacker_incarnation,
        })
        .unwrap_or(wire::PlayerIdentityV1 {
            connection_id: 0,
            net_id: 0,
            player_id: 0,
            reserved: 0,
            incarnation: 0,
        });
    wire::PlayerDiedV1 {
        victim: wire::PlayerIdentityV1 {
            connection_id: event.connection_id,
            net_id: event.net_id,
            player_id: event.player_id,
            reserved: 0,
            incarnation: event.player_incarnation,
        },
        attacker,
        has_attacker: i32::from(event.attacker.is_some()),
        kind: i32::from(event.kind_tag),
        translation: i32::from(event.translation),
        reserved: 0,
        damage: f64::from(event.damage),
    }
}

fn project_connection_opened(event: &sl_plugin_api::ConnectionOpened) -> wire::ConnectionStateV1 {
    wire::ConnectionStateV1 {
        connection_id: event.connection_id,
        reserved: 0,
    }
}

fn project_connection_closed(event: &sl_plugin_api::ConnectionClosed) -> wire::ConnectionStateV1 {
    wire::ConnectionStateV1 {
        connection_id: event.connection_id,
        reserved: 0,
    }
}

fn project_effect_state_changed(
    event: &sl_plugin_api::EffectStateChanged,
) -> (wire::StockEffectStateV1, *const u8) {
    let name = event.effect_name.as_bytes();
    (
        wire::StockEffectStateV1 {
            actor: wire::PlayerIdentityV1 {
                connection_id: event.connection_id,
                net_id: event.net_id,
                player_id: event.player_id,
                reserved: 0,
                incarnation: event.player_incarnation,
            },
            intensity: i32::from(event.intensity),
            enabled: i32::from(event.enabled),
            name_bytes: i32::try_from(name.len()).unwrap_or(i32::MAX),
            reserved: 0,
        },
        name.as_ptr(),
    )
}

fn project_custom_effect_applied(
    event: &sl_plugin_api::CustomEffectApplied,
) -> (wire::CustomEffectPostV1, *const u8) {
    let id = event.type_id.as_bytes();
    (
        wire::CustomEffectPostV1 {
            connection_id: event.connection_id,
            net_id: event.net_id,
            player_id: event.player_id,
            reserved: 0,
            incarnation: event.player_incarnation,
            instance_generation: event.instance_generation,
            intensity: event.intensity,
            remaining: event.duration,
            cause: 0,
            type_bytes: u32::try_from(id.len()).unwrap_or(u32::MAX),
        },
        id.as_ptr(),
    )
}

fn project_custom_effect_ticked(
    event: &sl_plugin_api::CustomEffectTicked,
) -> Option<(wire::CustomEffectPostV1, &[u8])> {
    let snap = super::custom_effect_tick_payload::project_custom_effect_ticked(event)?;
    let bytes = snap.type_id.as_bytes();
    Some((
        wire::CustomEffectPostV1 {
            connection_id: snap.connection_id,
            net_id: snap.net_id,
            player_id: snap.player_id,
            reserved: 0,
            incarnation: snap.player_incarnation,
            instance_generation: snap.instance_generation,
            intensity: snap.intensity,
            remaining: snap.remaining,
            cause: 0,
            type_bytes: u32::try_from(bytes.len()).ok()?,
        },
        bytes,
    ))
}

fn project_custom_effect_removed(
    event: &sl_plugin_api::CustomEffectRemoved,
) -> (wire::CustomEffectPostV1, *const u8) {
    let id = event.type_id.as_bytes();
    (
        wire::CustomEffectPostV1 {
            connection_id: event.connection_id,
            net_id: event.net_id,
            player_id: event.player_id,
            reserved: 0,
            incarnation: event.player_incarnation,
            instance_generation: event.instance_generation,
            intensity: 0.0,
            remaining: 0.0,
            cause: event.cause,
            type_bytes: u32::try_from(id.len()).unwrap_or(u32::MAX),
        },
        id.as_ptr(),
    )
}

fn project_item_use_started(event: &sl_plugin_api::ItemUseStarted) -> wire::ItemUsePostV1 {
    wire::ItemUsePostV1 {
        connection_id: event.connection_id,
        net_id: event.net_id,
        player_id: event.player_id,
        reserved: 0,
        incarnation: event.player_incarnation,
        serial: event.serial,
        item_type: event.item_type,
    }
}

fn project_item_use_activated(event: &sl_plugin_api::ItemUseActivated) -> wire::ItemUsePostV1 {
    wire::ItemUsePostV1 {
        connection_id: event.connection_id,
        net_id: event.net_id,
        player_id: event.player_id,
        reserved: 0,
        incarnation: event.player_incarnation,
        serial: event.serial,
        item_type: event.item_type,
    }
}

fn project_item_use_cancelled(event: &sl_plugin_api::ItemUseCancelled) -> wire::ItemUsePostV1 {
    wire::ItemUsePostV1 {
        connection_id: event.connection_id,
        net_id: event.net_id,
        player_id: event.player_id,
        reserved: 0,
        incarnation: event.player_incarnation,
        serial: event.serial,
        item_type: event.item_type,
    }
}

fn project_reload_started(event: &sl_plugin_api::ReloadStarted) -> wire::ReloadPostV1 {
    wire::ReloadPostV1 {
        connection_id: event.connection_id,
        net_id: event.net_id,
        player_id: event.player_id,
        reserved: 0,
        incarnation: event.player_incarnation,
        serial: event.serial,
        item_type: event.item_type,
        unloading: i32::from(event.unloading),
        reserved_tail: 0,
    }
}

fn project_reload_completed(event: &sl_plugin_api::ReloadCompleted) -> wire::ReloadPostV1 {
    wire::ReloadPostV1 {
        connection_id: event.connection_id,
        net_id: event.net_id,
        player_id: event.player_id,
        reserved: 0,
        incarnation: event.player_incarnation,
        serial: event.serial,
        item_type: event.item_type,
        unloading: i32::from(event.unloading),
        reserved_tail: 0,
    }
}

fn project_reload_cancelled(event: &sl_plugin_api::ReloadCancelled) -> wire::ReloadPostV1 {
    wire::ReloadPostV1 {
        connection_id: event.connection_id,
        net_id: event.net_id,
        player_id: event.player_id,
        reserved: 0,
        incarnation: event.player_incarnation,
        serial: event.serial,
        item_type: event.item_type,
        unloading: i32::from(event.unloading),
        reserved_tail: 0,
    }
}

fn project_scp914_activated(event: &sl_plugin_api::Scp914Activated) -> wire::Scp914Activated {
    wire::Scp914Activated {
        connection_id: event.connection_id,
        net_id: event.net_id,
        player_id: event.player_id,
        reserved: 0,
        incarnation: event.player_incarnation,
        setting: event.setting,
    }
}

fn project_scp914_knob_changed(
    event: &sl_plugin_api::Scp914KnobChanged,
) -> wire::Scp914KnobChanged {
    wire::Scp914KnobChanged {
        connection_id: event.connection_id,
        net_id: event.net_id,
        player_id: event.player_id,
        reserved: 0,
        incarnation: event.player_incarnation,
        previous: event.previous,
        current: event.current,
    }
}

fn project_scp914_cycle_completed(
    event: &sl_plugin_api::Scp914CycleCompleted,
) -> wire::Scp914CycleCompleted {
    wire::Scp914CycleCompleted {
        connection_id: event.connection_id,
        net_id: event.net_id,
        player_id: event.player_id,
        reserved: 0,
        incarnation: event.player_incarnation,
        setting: event.setting,
        mode: event.mode,
    }
}

fn project_player_added(event: &sl_plugin_api::PlayerAdded) -> wire::PlayerIdentityV1 {
    wire::PlayerIdentityV1 {
        connection_id: event.connection_id,
        net_id: event.net_id,
        player_id: event.player_id,
        reserved: 0,
        incarnation: event.player_incarnation,
    }
}

fn project_player_escaped(event: &sl_plugin_api::PlayerEscaped) -> wire::PlayerEscapedPostV1 {
    wire::PlayerEscapedPostV1 {
        actor: wire::PlayerIdentityV1 {
            connection_id: event.connection_id,
            net_id: event.net_id,
            player_id: event.player_id,
            reserved: 0,
            incarnation: event.player_incarnation,
        },
        scenario: event.scenario,
        new_role: event.new_role,
    }
}

fn project_player_teleported(
    event: &sl_plugin_api::PlayerTeleported,
) -> wire::PlayerTeleportedPostV1 {
    let [from_x, from_y, from_z] = event.from;
    let [to_x, to_y, to_z] = event.to;
    wire::PlayerTeleportedPostV1 {
        actor: wire::PlayerIdentityV1 {
            connection_id: event.connection_id,
            net_id: event.net_id,
            player_id: event.player_id,
            reserved: 0,
            incarnation: event.player_incarnation,
        },
        from_x,
        from_y,
        from_z,
        to_x,
        to_y,
        to_z,
    }
}

fn project_ability_used(event: &sl_plugin_api::AbilityUsed) -> wire::SessionAbilityUsedV1 {
    wire::SessionAbilityUsedV1 {
        actor: wire::PlayerIdentityV1 {
            connection_id: event.connection_id,
            net_id: event.net_id,
            player_id: event.player_id,
            reserved: 0,
            incarnation: event.player_incarnation,
        },
        role: event.role,
        ability_index: event.ability_index,
    }
}

fn project_tesla_shocked(event: &sl_plugin_api::TeslaShocked) -> wire::SessionTeslaShockedV1 {
    wire::SessionTeslaShockedV1 {
        actor: wire::PlayerIdentityV1 {
            connection_id: event.connection_id,
            net_id: event.net_id,
            player_id: event.player_id,
            reserved: 0,
            incarnation: event.player_incarnation,
        },
        gate_net_id: event.tesla_gate_net_id,
        reserved: 0,
    }
}

fn project_decontamination_phase_changed(
    event: &sl_plugin_api::DecontaminationPhaseChanged,
) -> wire::SessionDecontaminationPhaseV1 {
    wire::SessionDecontaminationPhaseV1 {
        phase_index: event.phase_index,
        elapsed: event.elapsed,
    }
}

fn project_player_leaving(event: &sl_plugin_api::PlayerLeaving) -> wire::PlayerIdentityV1 {
    wire::PlayerIdentityV1 {
        connection_id: event.connection_id,
        net_id: event.net_id,
        player_id: event.player_id,
        reserved: 0,
        incarnation: event.player_incarnation,
    }
}

fn project_player_joined(event: &sl_plugin_api::PlayerJoined) -> wire::PlayerIdentityV1 {
    wire::PlayerIdentityV1 {
        connection_id: event.connection_id,
        net_id: event.net_id,
        player_id: event.player_id,
        reserved: 0,
        incarnation: event.player_incarnation,
    }
}

fn voice_actor(
    connection_id: i32,
    net_id: u32,
    player_id: i32,
    incarnation: u64,
) -> wire::PlayerIdentityV1 {
    wire::PlayerIdentityV1 {
        connection_id,
        net_id,
        player_id,
        reserved: 0,
        incarnation,
    }
}

fn project_voice_channel_changed(
    event: &sl_plugin_api::VoiceChannelChanged,
) -> wire::VoiceChannelChangedPostV1 {
    wire::VoiceChannelChangedPostV1 {
        actor: voice_actor(
            event.connection_id,
            event.net_id,
            event.player_id,
            event.player_incarnation,
        ),
        channel: event.channel,
        reserved_tail: 0,
    }
}

fn project_mute_flags_changed(
    event: &sl_plugin_api::MuteFlagsChanged,
) -> wire::MuteFlagsChangedPostV1 {
    wire::MuteFlagsChangedPostV1 {
        actor: voice_actor(
            event.connection_id,
            event.net_id,
            event.player_id,
            event.player_incarnation,
        ),
        flags: event.flags,
        reserved_tail: 0,
    }
}

fn project_voice_started_transmitting(
    event: &sl_plugin_api::VoiceStartedTransmitting,
) -> wire::PlayerIdentityV1 {
    voice_actor(
        event.connection_id,
        event.net_id,
        event.player_id,
        event.player_incarnation,
    )
}

fn firearm_actor(
    connection_id: i32,
    net_id: u32,
    player_id: i32,
    incarnation: u64,
) -> wire::PlayerIdentityV1 {
    wire::PlayerIdentityV1 {
        connection_id,
        net_id,
        player_id,
        reserved: 0,
        incarnation,
    }
}

fn project_shot_fired(event: &sl_plugin_api::ShotFired) -> wire::ShotFiredPostV1 {
    wire::ShotFiredPostV1 {
        actor: firearm_actor(
            event.connection_id,
            event.net_id,
            event.player_id,
            event.player_incarnation,
        ),
        serial: event.serial,
        item_type: event.item_type,
        ammo_type: event.ammo_type,
        bullets: event.bullets,
    }
}

fn project_dry_fired(event: &sl_plugin_api::DryFired) -> wire::DryFiredPostV1 {
    wire::DryFiredPostV1 {
        actor: firearm_actor(
            event.connection_id,
            event.net_id,
            event.player_id,
            event.player_incarnation,
        ),
        serial: event.serial,
        item_type: event.item_type,
        reserved_tail: 0,
    }
}

fn project_landline_used(event: &sl_plugin_api::LandlineUsed) -> Option<wire::LandlineUsedPostV1> {
    let value = super::local_observation_payload::project_landline(event)?;
    Some(wire::LandlineUsedPostV1 {
        actor: value.actor,
        phone_net_id: value.phone_net_id,
        state: i32::from(value.state.to_u8()),
    })
}

fn project_spectating_target_changed(
    event: &sl_plugin_api::SpectatingTargetChanged,
) -> Option<wire::SpectatingTargetChangedPostV1> {
    let value = super::local_observation_payload::project_spectating(event)?;
    let target_fields = |p: Option<wire::PlayerIdentityV1>| {
        p.map_or((-1, 0, 0), |identity| {
            (
                identity.connection_id,
                identity.player_id,
                identity.incarnation,
            )
        })
    };
    let (new_target_connection_id, new_target_player_id, new_target_incarnation) =
        target_fields(value.current.identity);
    let (previous_target_connection_id, previous_target_player_id, previous_target_incarnation) =
        target_fields(value.previous.identity);
    Some(wire::SpectatingTargetChangedPostV1 {
        observer: value.observer,
        previous_target_net_id: value.previous.raw_net_id,
        new_target_net_id: value.current.raw_net_id,
        new_target_connection_id,
        new_target_player_id,
        new_target_incarnation,
        previous_target_connection_id,
        previous_target_player_id,
        previous_target_incarnation,
    })
}

fn project_throwable_thrown(
    event: &sl_plugin_api::ThrowableThrown,
) -> Option<wire::ThrowableThrownPostV1> {
    if event.connection_id == NO_CONNECTION {
        return None;
    }
    Some(wire::ThrowableThrownPostV1 {
        actor: post_player_identity(
            event.connection_id,
            event.net_id,
            event.player_id,
            event.player_incarnation,
        ),
        serial: event.serial,
        item_type: event.item_type,
        projectile_net_id: event.projectile_net_id,
        full: i32::from(event.full),
        cooked: i32::from(event.cooked),
        reserved_tail: 0,
    })
}

fn project_grenade_exploded(
    event: &sl_plugin_api::GrenadeExploded,
) -> Option<wire::GrenadeExplodedPostV1> {
    let [position_x, position_y, position_z] = event.position;
    if !event
        .position
        .iter()
        .all(|coordinate| coordinate.is_finite())
    {
        return None;
    }
    Some(wire::GrenadeExplodedPostV1 {
        attacker: post_player_identity(
            event.attacker_connection_id,
            event.attacker_net_id,
            event.attacker_player_id,
            event.attacker_incarnation,
        ),
        position_x,
        position_y,
        position_z,
        reserved_tail: 0,
    })
}

fn project_admin_toy_interacted(
    event: &sl_plugin_api::AdminToyInteracted,
) -> Option<wire::AdminToyInteractedPostV1> {
    let value = super::facility_prop_payload::project_admin_toy(event)?;
    Some(wire::AdminToyInteractedPostV1 {
        actor: wire::PlayerIdentityV1 {
            connection_id: value.connection_id,
            net_id: value.net_id,
            player_id: value.player_id,
            reserved: 0,
            incarnation: value.incarnation,
        },
        toy_net_id: value.toy_net_id,
        collider_id: value.collider_id,
        permitted: i32::from(value.permitted),
        destroyed: i32::from(value.destroyed),
    })
}

fn project_audio_log_playback_started(
    event: &sl_plugin_api::AudioLogPlaybackStarted,
) -> Option<wire::AudioLogPlaybackStartedPostV1> {
    let id = super::facility_prop_payload::project_audio_log(event)?;
    Some(wire::AudioLogPlaybackStartedPostV1 {
        audio_log_net_id: id.get(),
    })
}

fn project_scp049_resurrection_completed(
    event: &sl_plugin_api::Scp049ResurrectionCompleted,
) -> Option<wire::Scp049ResurrectionPostV1> {
    let value =
        super::scp049_resurrection_post_payload::project_scp049_resurrection_completed(event)?;
    Some(wire::Scp049ResurrectionPostV1 {
        doctor: value.doctor,
        revived: value.revived,
    })
}

fn project_scp914_item_outcome(
    event: &sl_plugin_api::Scp914ItemOutcome,
) -> Result<
    Option<(
        wire::Scp914ItemOutcomePostV1,
        Vec<wire::Scp914ItemOutcomeRowV1>,
    )>,
    String,
> {
    use super::scp914_item_outcome_payload::{ProjectionError, project_outcome};

    let value = match project_outcome(event) {
        Ok(value) => value,
        Err(ProjectionError::Unrepresentable) => return Ok(None),
        Err(ProjectionError::TooManyOutputs) => {
            return Err("SCP-914 outcome exceeds managed V1 row limit".into());
        }
    };
    let rows = value
        .rows()
        .map(|row| {
            row.map(|r| {
                let [x, y, z] = r.position;
                wire::Scp914ItemOutcomeRowV1 {
                    kind: r.kind,
                    flags: r.flags,
                    serial: r.serial,
                    item_type: r.item_type,
                    net_id: r.net_id,
                    x,
                    y,
                    z,
                    rounds: r.rounds,
                    reserved: 0,
                }
            })
        })
        .collect::<Result<Vec<_>, _>>();
    let Ok(rows) = rows else { return Ok(None) };
    let header = value.header;
    Ok(Some((
        wire::Scp914ItemOutcomePostV1 {
            scene: header.scene,
            count: rows.len() as u32,
            row_size: size_of::<wire::Scp914ItemOutcomeRowV1>() as u32,
            source_item_type: header.source_item_type,
            source_net_id: header.source_net_id,
            source_serial: header.source_serial,
            source_kind: header.source_kind,
            source_was_held: header.source_was_held,
            setting: header.setting,
            reserved0: 0,
            reserved1: 0,
            reserved2: 0,
        },
        rows,
    )))
}

fn project_cassie_announcement_queued(
    event: &sl_plugin_api::CassieAnnouncementQueued,
) -> Option<(wire::CassieAnnouncementQueuedPostV1, &[u8])> {
    let fact = super::cassie_radio_payload::project_cassie(event)?;
    let bytes = fact.content.as_bytes();
    Some((
        wire::CassieAnnouncementQueuedPostV1 {
            content_bytes: u32::try_from(bytes.len()).ok()?,
            background: i32::from(fact.background),
            subtitles_mode: fact.subtitles_mode.as_i32(),
            priority: fact.priority,
        },
        bytes,
    ))
}

fn project_radio_toggled(event: &sl_plugin_api::RadioToggled) -> Option<wire::RadioToggledPostV1> {
    let fact = super::cassie_radio_payload::project_radio(event)?;
    Some(wire::RadioToggledPostV1 {
        actor: wire::PlayerIdentityV1 {
            connection_id: fact.connection_id,
            net_id: fact.net_id,
            player_id: fact.player_id,
            reserved: 0,
            incarnation: fact.incarnation,
        },
        serial: fact.serial,
        enabled: u8::from(fact.enabled),
        range: fact.range,
        reserved_tail: 0,
    })
}

fn project_jailbird_attacked(
    event: &sl_plugin_api::JailbirdAttacked,
) -> Option<wire::JailbirdAttackedPostV1> {
    let fact = super::item_post_payload::project_jailbird_attacked(event)?;
    Some(wire::JailbirdAttackedPostV1 {
        actor: fact.item.actor,
        serial: u32::from(fact.item.serial),
        charged: i32::from(fact.charged),
        hit_player: i32::from(fact.hit_player),
        damage: fact.damage,
    })
}

fn project_jailbird_exploded(
    event: &sl_plugin_api::JailbirdExploded,
) -> Option<wire::JailbirdExplodedPostV1> {
    let fact = super::item_post_payload::project_jailbird_exploded(event)?.0;
    Some(wire::JailbirdExplodedPostV1 {
        actor: fact.actor,
        serial: u32::from(fact.serial),
        reserved_tail: 0,
    })
}

fn project_micro_hid_exploded(
    event: &sl_plugin_api::MicroHidExploded,
) -> Option<wire::MicroHidExplodedPostV1> {
    let fact = super::item_post_payload::project_microhid_exploded(event)?.0;
    Some(wire::MicroHidExplodedPostV1 {
        actor: fact.actor,
        serial: u32::from(fact.serial),
        reserved_tail: 0,
    })
}

fn project_micro_hid_wind_down(
    event: &sl_plugin_api::MicroHidWindDown,
) -> Option<wire::MicroHidWindDownPostV1> {
    let fact = super::item_post_payload::project_microhid_wind_down(event)?;
    Some(wire::MicroHidWindDownPostV1 {
        actor: fact.item.actor,
        serial: u32::from(fact.item.serial),
        readiness: fact.readiness,
    })
}

fn project_wave_spawned(event: &sl_plugin_api::WaveSpawned) -> wire::WaveSpawnedPostV1 {
    wire::WaveSpawnedPostV1 {
        wave: event.wave,
        spawned: event.spawned,
    }
}

fn project_round_restart_requested(
    event: &sl_plugin_api::RoundRestartRequested,
) -> wire::RoundRestartRequestedPostV1 {
    wire::RoundRestartRequestedPostV1 {
        automatic: i32::from(event.automatic),
        reserved: 0,
    }
}

fn project_waiting_for_players_entered(
    event: &sl_plugin_api::WaitingForPlayersEntered,
) -> wire::WaitingForPlayersEnteredV1 {
    wire::WaitingForPlayersEnteredV1 {
        scene_id: event.scene_id,
    }
}

fn project_round_started(event: &sl_plugin_api::RoundStarted) -> wire::RoundStarted {
    wire::RoundStarted {
        players_spawned: event.players_spawned,
    }
}

fn project_round_ended(event: &sl_plugin_api::RoundEnded) -> wire::RoundEnded {
    wire::RoundEnded {
        winner: event.winner,
    }
}

macro_rules! owner_notification_body {
    ($callbacks:ident, $notify:ident, $context:ident, $event:ident, $slot:ident, $project:ident, borrowed_utf8) => {{
        let (value, bytes) = $project($event);
        // SAFETY: the live owner and the borrowed event/stack row cover this synchronous call.
        let status = $callbacks.with_call(|| unsafe { $notify($context, &value, bytes) })?;
        if status == wire::NotificationStatus::Ok as i32 { Ok(()) }
        else { Err(format!("managed {} failed: {status}", stringify!($slot))) }
    }};
    ($callbacks:ident, $notify:ident, $context:ident, $event:ident, $slot:ident, $project:ident, filtered_borrowed_utf8) => {{
        let Some((value, bytes)) = $project($event) else { return Ok(()) };
        // SAFETY: the live owner covers this synchronous borrow of the validated row and byte slice.
        let status = $callbacks.with_call(|| unsafe { $notify($context, &value, bytes.as_ptr()) })?;
        if status == wire::NotificationStatus::Ok as i32 { Ok(()) }
        else { Err(format!("managed {} failed: {status}", stringify!($slot))) }
    }};
    ($callbacks:ident, $notify:ident, $context:ident, $event:ident, $slot:ident, $project:ident, borrowed_utf8_pair) => {{
        let (value, first, second) = $project($event);
        // SAFETY: the live owner and the borrowed event/stack row cover this call.
        let status = $callbacks.with_call(|| unsafe { $notify($context, &value, first, second) })?;
        if status == wire::NotificationStatus::Ok as i32 {
            Ok(())
        } else {
            Err(format!("managed {} failed: {status}", stringify!($slot)))
        }
    }};
    ($callbacks:ident, $notify:ident, $context:ident, $event:ident, $slot:ident, $project:ident, filtered_borrowed_rows) => {{
        let Some((header, rows)) = $project($event)? else { return Ok(()) };
        let row_pointer = if rows.is_empty() { core::ptr::null() } else { rows.as_ptr() };
        // SAFETY: this installed owner borrows only the complete header and
        // typed contiguous rows. The allocation remains live until it returns.
        let status = $callbacks.with_call(|| unsafe { $notify($context, &header, row_pointer) })?;
        if status == wire::NotificationStatus::Ok as i32 { Ok(()) }
        else { Err(format!("managed {} failed: {status}", stringify!($slot))) }
    }};
    ($callbacks:ident, $notify:ident, $context:ident, $event:ident, $slot:ident, $project:ident, filtered_notification) => {{
        let Some(value) = $project($event) else { return Ok(()) };
        // SAFETY: the live owner covers the synchronous borrow of the validated row.
        unsafe { forward_notification($callbacks, $notify, $context, &value, stringify!($slot)) }
    }};
    ($callbacks:ident, $notify:ident, $context:ident, $event:ident, $slot:ident, $project:ident) => {{
        let value = $project($event);
        unsafe { forward_notification($callbacks, $notify, $context, &value, stringify!($slot)) }
    }};
    ($callbacks:ident, $notify:ident, $context:ident, $event:ident, $slot:ident) => {{
        let _ = $event;
        let status = $callbacks.with_call(|| unsafe { $notify($context) })?;
        if status == wire::NotificationStatus::Ok as i32 { Ok(()) }
        else { Err(format!("managed {} failed: {status}", stringify!($slot))) }
    }};
}

// Only the typed, mechanically identical shell is generated: native projectors
// are written above, and startup owns capability, stage and lifetime policy.
macro_rules! owner_notification_group {
    ($subscribe:ident; $($ty:ident, $slot:ident, $publish:ident $(, $project:ident $(, $shape:ident)?)?;)+) => {
        $(
            unsafe fn $publish(
                callbacks: &OwnerCallbacks,
                events: &wire::Events,
                context: *mut c_void,
                event: &sl_plugin_api::$ty,
            ) -> Result<(), String> {
                let Some(notify) = events.$slot else { return Err(concat!("unsupported notification callback: ", stringify!($slot)).into()) };
                // SAFETY: the owner guard covers the synchronous call and optional snapshot.
                owner_notification_body!(callbacks, notify, context, event, $slot $(, $project $(, $shape)?)?)
            }
        )+

        /// # Safety
        /// Keep this exact managed owner and table live until subscriptions are removed and callbacks drain.
        pub(super) unsafe fn $subscribe(
            routes: &mut Vec<SubscriptionId>,
            bus: &mut EventBus,
            callbacks: &Arc<OwnerCallbacks>,
            table: &Arc<wire::Events>,
            owner: *mut c_void,
            scope: &std::sync::Weak<()>,
        ) -> Result<(), String> {
            // Preserve each successful ID immediately, even if a later registration fails.
            $(
                routes.push(unsafe {
                    subscribe_notification(bus, callbacks, table, owner, scope.clone(), stringify!($slot), $publish)
                }?);
            )+
            Ok(())
        }
    };
}

include!("notification_routes.rs");

fn validate_healed_interest(has_slot: bool, published: Option<u64>) -> Result<(), &'static str> {
    match (has_slot, published) {
        (true, None) => Err("managed PlayerHealed provider has not published its interest"),
        (false, Some(mask)) if mask & interest::HEALED != 0 => {
            Err("PlayerHealed interest without a callback")
        }
        _ => Ok(()),
    }
}

/// Register against this instance only; callers retain the table and owner until teardown.
/// The word is published on subscription changes, not queried across the ABI on each event.
///
/// # Safety
/// The callbacks in the table must belong to this exact managed instance and remain callable
/// until this registration is removed. The managed owner is never a Rust allocation.
pub(super) unsafe fn subscribe_healed(
    bus: &mut EventBus,
    callbacks: &Arc<OwnerCallbacks>,
    table: &Arc<wire::Events>,
    owner: &interest::EventInterestOwner,
    lifetime: std::sync::Weak<()>,
) -> Result<Option<SubscriptionId>, String> {
    validate_healed_interest(table.player_healed.is_some(), owner.snapshot())?;
    let Some(notify) = table.player_healed else {
        return Ok(None);
    };
    let table = Arc::downgrade(table);
    let callbacks = Arc::downgrade(callbacks);
    let word = owner.reader();
    let token = owner.token().addr();
    let subscription = bus
        .subscribe_scoped(None, 0, lifetime, move |event: &mut PlayerHealed| {
            let Some(word) = word.upgrade() else { return };
            if !interest::should_deliver_healed(word.load(Ordering::Acquire)) {
                return;
            }
            let (Some(_provider), Some(callbacks)) = (table.upgrade(), callbacks.upgrade()) else {
                return;
            };
            let value = wire::PlayerHealed {
                connection_id: event.connection_id,
                net_id: event.net_id,
                player_id: event.player_id,
                incarnation: event.player_incarnation,
                amount: event.amount,
                health_after: event.health_after,
            };
            // SAFETY: the two strong borrows outlive the synchronous call and its owner guard.
            let result = callbacks.with_call(|| {
                let status = unsafe { notify(std::ptr::without_provenance_mut(token), &value) };
                #[cfg(test)]
                super::healed_probe::observe_crossing(&callbacks, &value, status);
                status
            });
            match result {
                Ok(0) => {}
                Ok(status) => crate::log(format!("PlayerHealed callback failed: {status}")),
                Err(error) => crate::log(format!("PlayerHealed admission failed: {error}")),
            }
        })
        .map_err(|error| error.to_string())?;
    Ok(Some(subscription))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_events_prefix_does_not_require_a_new_interest_publisher() {
        for (has_slot, published, valid) in [
            (false, None, true),
            (false, Some(0), true),
            (false, Some(interest::HEALED), false),
            (true, None, false),
            (true, Some(0), true),
            (true, Some(interest::HEALED), true),
        ] {
            assert_eq!(validate_healed_interest(has_slot, published).is_ok(), valid);
        }
    }

    #[test]
    fn pickup_subscription_delivers_once_and_leaves_native_observers_active_after_retirement() {
        use slforge_host::callbacks::OwnedCallbacks;
        use std::cell::Cell;
        use std::sync::atomic::AtomicUsize;

        thread_local! {
            static SEEN: Cell<usize> = const { Cell::new(0) };
        }

        unsafe extern "C" fn observe(owner: *mut c_void, value: *const wire::ItemPickedUp) -> i32 {
            if owner.addr() != 7 || value.is_null() {
                return wire::NotificationStatus::InvalidInput as i32;
            }
            // SAFETY: this test callback borrows the live stack snapshot synchronously.
            if unsafe { (*value).serial } != 10 {
                return wire::NotificationStatus::InvalidInput as i32;
            }
            SEEN.with(|count| count.set(count.get() + 1));
            wire::NotificationStatus::Ok as i32
        }

        let callbacks = OwnedCallbacks::on_current_thread();
        let table = Arc::new(wire::Events {
            item_picked_up: Some(observe),
            ..Default::default()
        });
        let owner_scope = Arc::new(());
        let mut bus = EventBus::default();
        let native = Arc::new(AtomicUsize::new(0));
        let counter = native.clone();
        let _native = bus
            .subscribe(move |_: &mut ItemPickedUp| {
                counter.fetch_add(1, Ordering::Relaxed);
            })
            .expect("native pickup observer");
        // SAFETY: this test holds the stable owner, callback table and scope until dispatch completes.
        let _managed = unsafe {
            subscribe_notification(
                &mut bus,
                callbacks.view(),
                &table,
                std::ptr::without_provenance_mut(7),
                Arc::downgrade(&owner_scope),
                "pickup fixture",
                publish_item_pickup,
            )
        }
        .expect("managed pickup observer");
        let mut event = ItemPickedUp {
            connection_id: 7,
            net_id: 18,
            player_id: 4,
            player_incarnation: 9,
            serial: 10,
            item_type: 13,
            pickup_net_id: 3,
            from_locker: false,
            source: 0,
        };
        let original = event;
        assert_eq!(bus.dispatch(&mut event), 2);
        assert_eq!(event, original);
        assert_eq!(SEEN.with(Cell::get), 1);

        callbacks.retire_if_idle().expect("idle owner");
        drop(owner_scope);
        assert_eq!(bus.dispatch(&mut event), 1);
        assert_eq!(SEEN.with(Cell::get), 1);
        assert_eq!(native.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn pickup_projection_matches_named_snapshot_for_every_source() {
        for source in 0..=3 {
            let item = ItemPickedUp {
                connection_id: 7,
                net_id: 18,
                player_id: -4,
                player_incarnation: 9,
                serial: 65535,
                item_type: 13,
                pickup_net_id: 0,
                from_locker: source == 1,
                source,
            };
            let value = item_pickup_payload(&item);
            assert_eq!(
                (
                    value.connection_id,
                    value.net_id,
                    value.player_id,
                    value.incarnation
                ),
                (7, 18, -4, 9)
            );
            assert_eq!(
                (value.serial, value.item_type, value.pickup_net_id),
                (65535, 13, 0)
            );
            assert_eq!(
                (value.source, value.from_locker),
                (source, i32::from(source == 1))
            );
            assert_eq!(
                (
                    value.previous_serial,
                    value.previous_type,
                    value.reason,
                    value.cause
                ),
                (0, 0, 0, 0)
            );
        }
    }

    #[test]
    fn ads_wire_owns_only_scalars_and_preserves_a_signed_player_id() {
        let mut event = FirearmAdsChanged {
            connection_id: 17,
            net_id: 22,
            player_id: -3,
            player_incarnation: 4,
            serial: 65535,
            item_type: 18,
            aimed: true,
        };
        let value = payload(&event).unwrap();
        assert_eq!(
            (value.connection, value.net, value.player, value.incarnation),
            (17, 22, -3, 4)
        );
        assert_eq!(
            (value.serial, value.item_type, value.aimed, value.reserved),
            (65535, 18, 1, 0)
        );
        event.aimed = false;
        assert_eq!(payload(&event).unwrap().aimed, 0);
        event.player_incarnation = 0;
        assert!(payload(&event).is_none());
    }

    #[test]
    fn firearm_fire_projections_preserve_identity_and_native_fields() {
        let shot = sl_plugin_api::ShotFired {
            connection_id: 3,
            net_id: 29,
            player_id: -7,
            player_incarnation: 11,
            serial: 65535,
            item_type: 23,
            ammo_type: 29,
            bullets: 1,
        };
        let value = project_shot_fired(&shot);
        assert_eq!(
            (
                value.actor.connection_id,
                value.actor.net_id,
                value.actor.player_id,
                value.actor.reserved,
                value.actor.incarnation,
            ),
            (3, 29, -7, 0, 11)
        );
        assert_eq!(
            (
                value.serial,
                value.item_type,
                value.ammo_type,
                value.bullets
            ),
            (65535, 23, 29, 1)
        );
        let dry = sl_plugin_api::DryFired {
            connection_id: 3,
            net_id: 29,
            player_id: -7,
            player_incarnation: 11,
            serial: 65535,
            item_type: 23,
        };
        let value = project_dry_fired(&dry);
        assert_eq!(
            (
                value.actor.connection_id,
                value.actor.net_id,
                value.actor.player_id,
                value.actor.reserved,
                value.actor.incarnation,
            ),
            (3, 29, -7, 0, 11)
        );
        assert_eq!(
            (value.serial, value.item_type, value.reserved_tail),
            (65535, 23, 0)
        );
    }

    #[test]
    fn firearm_fire_offer_requires_full_prefix_and_both_slots() {
        unsafe extern "C" fn shot(_: *mut c_void, _: *const wire::ShotFiredPostV1) -> i32 {
            0
        }
        unsafe extern "C" fn dry(_: *mut c_void, _: *const wire::DryFiredPostV1) -> i32 {
            0
        }
        let full = wire::Events {
            bytes: 544,
            shot_fired: Some(shot),
            dry_fired: Some(dry),
            ..Default::default()
        };
        assert!(full.has_firearm_fire_post_offer());
        let short = wire::Events {
            bytes: 528,
            shot_fired: Some(shot),
            dry_fired: Some(dry),
            ..Default::default()
        };
        assert!(!short.has_firearm_fire_post_offer());
        let partial = wire::Events {
            bytes: 543,
            shot_fired: Some(shot),
            dry_fired: Some(dry),
            ..Default::default()
        };
        assert!(!partial.has_firearm_fire_post_offer());
        let no_dry = wire::Events {
            bytes: 544,
            shot_fired: Some(shot),
            ..Default::default()
        };
        assert!(!no_dry.has_firearm_fire_post_offer());
        let no_shot = wire::Events {
            bytes: 544,
            dry_fired: Some(dry),
            ..Default::default()
        };
        assert!(!no_shot.has_firearm_fire_post_offer());
    }

    #[test]
    fn thrown_grenade_projections_keep_native_shape_and_filter_like_named() {
        let mut thrown = sl_plugin_api::ThrowableThrown {
            connection_id: 0,
            net_id: 0,
            player_id: -9,
            player_incarnation: 0,
            serial: 65535,
            item_type: sl_game::inventory::item::GRENADE_HE,
            projectile_net_id: 77,
            full: true,
            cooked: false,
        };
        let row = project_throwable_thrown(&thrown).unwrap();
        assert_eq!(
            (
                row.actor.connection_id,
                row.actor.net_id,
                row.actor.player_id,
                row.actor.incarnation,
                row.actor.reserved
            ),
            (0, 0, -9, 0, 0)
        );
        assert_eq!(
            (
                row.serial,
                row.item_type,
                row.projectile_net_id,
                row.full,
                row.cooked,
                row.reserved_tail
            ),
            (65535, sl_game::inventory::item::GRENADE_HE, 77, 1, 0, 0)
        );
        thrown.connection_id = -1;
        assert!(project_throwable_thrown(&thrown).is_none());

        let mut exploded = sl_plugin_api::GrenadeExploded {
            attacker_connection_id: -1,
            attacker_net_id: 0,
            attacker_player_id: 0,
            attacker_incarnation: 0,
            position: [1.25, -0.0, -4.5],
        };
        let row = project_grenade_exploded(&exploded).unwrap();
        assert_eq!(
            (
                row.attacker.connection_id,
                row.attacker.net_id,
                row.attacker.player_id,
                row.attacker.incarnation,
                row.attacker.reserved,
                row.reserved_tail
            ),
            (-1, 0, 0, 0, 0, 0)
        );
        assert_eq!(
            [row.position_x, row.position_y, row.position_z].map(f32::to_bits),
            exploded.position.map(f32::to_bits)
        );
        exploded.position[2] = f32::INFINITY;
        assert!(project_grenade_exploded(&exploded).is_none());
    }

    #[test]
    fn facility_props_post_requires_aligned_complete_664_and_both_slots() {
        use super::super::prefix::{BindError, bind_events};
        unsafe extern "C" fn required(_: *mut c_void, _: *const wire::ItemPickedUp) -> i32 {
            0
        }
        unsafe extern "C" fn toy(_: *mut c_void, _: *const wire::AdminToyInteractedPostV1) -> i32 {
            0
        }
        unsafe extern "C" fn audio(
            _: *mut c_void,
            _: *const wire::AudioLogPlaybackStartedPostV1,
        ) -> i32 {
            0
        }
        let mut offer = wire::Events {
            bytes: 664,
            major: wire::MAJOR,
            item_picked_up: Some(required),
            admin_toy_interacted: Some(toy),
            audio_log_playback_started: Some(audio),
            ..Default::default()
        };
        let bind = |row: &wire::Events| unsafe {
            bind_events(
                (row as *const wire::Events).cast(),
                core::mem::size_of::<wire::Events>(),
            )
        };
        for (extent, first, both) in [(648, false, false), (656, true, false), (664, true, true)] {
            offer.bytes = extent;
            let bound = bind(&offer).unwrap();
            assert_eq!(bound.bytes, extent);
            assert_eq!(bound.admin_toy_interacted.is_some(), first);
            assert_eq!(bound.audio_log_playback_started.is_some(), both);
            assert_eq!(bound.has_facility_props_post_offer(), both);
        }
        offer.bytes = 663;
        assert!(matches!(bind(&offer), Err(BindError::BadExtent)));
        offer.bytes = 664;
        offer.admin_toy_interacted = None;
        assert!(!bind(&offer).unwrap().has_facility_props_post_offer());
        offer.admin_toy_interacted = Some(toy);
        offer.audio_log_playback_started = None;
        assert!(!bind(&offer).unwrap().has_facility_props_post_offer());
    }

    #[test]
    fn cassie_radio_requires_aligned_complete_632_and_both_slots() {
        use super::super::prefix::{BindError, bind_events};
        unsafe extern "C" fn required(_: *mut c_void, _: *const wire::ItemPickedUp) -> i32 {
            0
        }
        unsafe extern "C" fn cassie(
            _: *mut c_void,
            _: *const wire::CassieAnnouncementQueuedPostV1,
            _: *const u8,
        ) -> i32 {
            0
        }
        unsafe extern "C" fn radio(_: *mut c_void, _: *const wire::RadioToggledPostV1) -> i32 {
            0
        }
        let mut offer = wire::Events {
            bytes: 632,
            major: wire::MAJOR,
            item_picked_up: Some(required),
            cassie_announcement_queued: Some(cassie),
            radio_toggled: Some(radio),
            ..Default::default()
        };
        let bind = |row: &wire::Events| unsafe {
            bind_events(
                (row as *const wire::Events).cast(),
                core::mem::size_of::<wire::Events>(),
            )
        };
        for (extent, first, both) in [(616, false, false), (624, true, false), (632, true, true)] {
            offer.bytes = extent;
            let bound = bind(&offer).unwrap();
            assert_eq!(bound.bytes, extent);
            assert_eq!(bound.cassie_announcement_queued.is_some(), first);
            assert_eq!(bound.radio_toggled.is_some(), both);
            assert_eq!(bound.has_cassie_radio_post_offer(), both);
        }
        offer.bytes = 631;
        assert!(matches!(bind(&offer), Err(BindError::BadExtent)));
        offer.bytes = 632;
        offer.cassie_announcement_queued = None;
        assert!(!bind(&offer).unwrap().has_cassie_radio_post_offer());
        offer.cassie_announcement_queued = Some(cassie);
        offer.radio_toggled = None;
        assert!(!bind(&offer).unwrap().has_cassie_radio_post_offer());
    }

    #[test]
    fn scp_outcome_offers_allow_an_independent_640_hole_at_648() {
        unsafe extern "C" fn required(_: *mut c_void, _: *const wire::ItemPickedUp) -> i32 {
            0
        }
        unsafe extern "C" fn doctor(
            _: *mut c_void,
            _: *const wire::Scp049ResurrectionPostV1,
        ) -> i32 {
            0
        }
        unsafe extern "C" fn outcome(
            _: *mut c_void,
            _: *const wire::Scp914ItemOutcomePostV1,
            _: *const wire::Scp914ItemOutcomeRowV1,
        ) -> i32 {
            0
        }
        let offered = wire::Events {
            bytes: 648,
            major: wire::MAJOR,
            item_picked_up: Some(required),
            scp049_resurrection_completed: Some(doctor),
            scp914_item_outcome: Some(outcome),
            ..Default::default()
        };
        let bind = |bytes, doctor_present: bool| {
            let provider = wire::Events {
                bytes,
                scp049_resurrection_completed: doctor_present.then_some(
                    doctor
                        as unsafe extern "C" fn(
                            *mut c_void,
                            *const wire::Scp049ResurrectionPostV1,
                        ) -> i32,
                ),
                ..offered
            };
            // Both backing slots remain allocated at every extent; the binder must honor the header.
            unsafe {
                super::super::prefix::bind_events(
                    (&raw const provider).cast(),
                    core::mem::size_of::<wire::Events>(),
                )
            }
        };
        for (extent, gate, accepts_doctor, accepts_outcome) in [
            (632, true, false, false),
            (640, true, true, false),
            (648, true, true, true),
            (648, false, false, true),
        ] {
            let bound = bind(extent, gate).unwrap();
            assert_eq!(bound.bytes, extent);
            assert_eq!(bound.has_scp049_resurrection_post_offer(), accepts_doctor);
            assert_eq!(bound.has_scp914_item_outcome_offer(), accepts_outcome);
        }
        let missing_outcome = wire::Events {
            scp914_item_outcome: None,
            ..offered
        };
        assert!(!missing_outcome.has_scp914_item_outcome_offer());
        assert!(missing_outcome.has_scp049_resurrection_post_offer());
        assert!(matches!(
            bind(647, true),
            Err(super::super::prefix::BindError::BadExtent)
        ));
    }

    #[test]
    fn stock_item_post_requires_complete_616_and_all_four_slots() {
        unsafe extern "C" fn required(_: *mut c_void, _: *const wire::ItemPickedUp) -> i32 {
            0
        }
        unsafe extern "C" fn attack(_: *mut c_void, _: *const wire::JailbirdAttackedPostV1) -> i32 {
            0
        }
        unsafe extern "C" fn bird(_: *mut c_void, _: *const wire::JailbirdExplodedPostV1) -> i32 {
            0
        }
        unsafe extern "C" fn hid(_: *mut c_void, _: *const wire::MicroHidExplodedPostV1) -> i32 {
            0
        }
        unsafe extern "C" fn wind(_: *mut c_void, _: *const wire::MicroHidWindDownPostV1) -> i32 {
            0
        }
        let full = wire::Events {
            bytes: 616,
            major: wire::MAJOR,
            item_picked_up: Some(required),
            jailbird_attacked: Some(attack),
            jailbird_exploded: Some(bird),
            micro_hid_exploded: Some(hid),
            micro_hid_wind_down: Some(wind),
            ..Default::default()
        };
        assert!(full.has_stock_item_post_offer());
        let bind = |bytes| {
            let provider = wire::Events { bytes, ..full };
            // The kept trailing pointers are deliberate: the cold binder must
            // use only the provider's announced aligned length, not capacity.
            unsafe {
                super::super::prefix::bind_events(
                    (&raw const provider).cast(),
                    core::mem::size_of::<wire::Events>(),
                )
            }
        };
        for (extent, visible) in [(584, 0), (592, 1), (600, 2), (608, 3), (616, 4)] {
            let bound = bind(extent).unwrap();
            assert_eq!(bound.bytes, extent);
            assert_eq!(
                [
                    bound.jailbird_attacked.is_some(),
                    bound.jailbird_exploded.is_some(),
                    bound.micro_hid_exploded.is_some(),
                    bound.micro_hid_wind_down.is_some()
                ],
                core::array::from_fn(|i| i < visible)
            );
            assert_eq!(bound.has_stock_item_post_offer(), visible == 4);
        }
        assert!(matches!(
            bind(615),
            Err(super::super::prefix::BindError::BadExtent)
        ));
        for incomplete in [
            wire::Events {
                jailbird_attacked: None,
                ..full
            },
            wire::Events {
                jailbird_exploded: None,
                ..full
            },
            wire::Events {
                micro_hid_exploded: None,
                ..full
            },
            wire::Events {
                micro_hid_wind_down: None,
                ..full
            },
        ] {
            assert!(!incomplete.has_stock_item_post_offer());
        }
    }

    #[test]
    fn local_observations_require_complete_576_and_both_slots() {
        unsafe extern "C" fn required(_: *mut c_void, _: *const wire::ItemPickedUp) -> i32 {
            0
        }
        unsafe extern "C" fn landline(_: *mut c_void, _: *const wire::LandlineUsedPostV1) -> i32 {
            0
        }
        unsafe extern "C" fn spectating(
            _: *mut c_void,
            _: *const wire::SpectatingTargetChangedPostV1,
        ) -> i32 {
            0
        }
        let mut offer = wire::Events {
            bytes: 576,
            major: wire::MAJOR,
            item_picked_up: Some(required),
            landline_used: Some(landline),
            spectating_target_changed: Some(spectating),
            ..Default::default()
        };
        assert!(offer.has_local_observations_post_offer());
        // This is the provider's declared byte extent, not the caller's capacity.
        // bind_events rejects a partial pointer slot even in a full backing allocation.
        offer.bytes = 575;
        assert!(matches!(
            unsafe {
                super::super::prefix::bind_events(
                    (&raw const offer).cast(),
                    core::mem::size_of::<wire::Events>(),
                )
            },
            Err(super::super::prefix::BindError::BadExtent)
        ));
        for (extent, landline_visible) in [(560, false), (568, true)] {
            offer.bytes = extent;
            // Deliberately keep both pointers in the backing buffer. The binder may
            // copy complete slots, but startup must refuse an incomplete cohort.
            let bound = unsafe {
                super::super::prefix::bind_events(
                    (&raw const offer).cast(),
                    core::mem::size_of::<wire::Events>(),
                )
            }
            .unwrap();
            assert_eq!(bound.bytes, extent);
            assert_eq!(bound.landline_used.is_some(), landline_visible);
            assert!(bound.spectating_target_changed.is_none());
            assert!(!bound.has_local_observations_post_offer());
        }
        offer.bytes = 576;
        offer.landline_used = None;
        assert!(!offer.has_local_observations_post_offer());
        offer.landline_used = Some(landline);
        offer.spectating_target_changed = None;
        assert!(!offer.has_local_observations_post_offer());
    }

    #[test]
    fn thrown_grenade_requires_both_slots_and_a_complete_prefix() {
        unsafe extern "C" fn required(_: *mut c_void, _: *const wire::ItemPickedUp) -> i32 {
            0
        }
        unsafe extern "C" fn thrown(_: *mut c_void, _: *const wire::ThrowableThrownPostV1) -> i32 {
            0
        }
        unsafe extern "C" fn exploded(
            _: *mut c_void,
            _: *const wire::GrenadeExplodedPostV1,
        ) -> i32 {
            0
        }
        let mut offered = wire::Events {
            bytes: 560,
            major: wire::MAJOR,
            item_picked_up: Some(required),
            throwable_thrown: Some(thrown),
            grenade_exploded: Some(exploded),
            ..Default::default()
        };
        let bind = |row: &wire::Events| unsafe {
            super::super::prefix::bind_events(
                core::ptr::from_ref(row).cast(),
                core::mem::size_of::<wire::Events>(),
            )
        };
        assert!(bind(&offered).unwrap().has_thrown_grenade_post_offer());
        for (bytes, throw_visible) in [(544, false), (552, true)] {
            offered.bytes = bytes;
            // Deliberately leave both pointer slots non-null in the backing
            // allocation. The binder must trust only the declared prefix.
            let bound = bind(&offered).unwrap();
            assert_eq!(bound.bytes, bytes);
            assert_eq!(bound.throwable_thrown.is_some(), throw_visible);
            assert!(bound.grenade_exploded.is_none());
            assert!(!bound.has_thrown_grenade_post_offer());
        }
        offered.bytes = 559;
        assert!(matches!(
            bind(&offered),
            Err(super::super::prefix::BindError::BadExtent)
        ));
        offered.bytes = 560;
        offered.grenade_exploded = None;
        assert!(!offered.has_thrown_grenade_post_offer());
        offered.throwable_thrown = None;
        offered.grenade_exploded = Some(exploded);
        assert!(!offered.has_thrown_grenade_post_offer());
    }
}
