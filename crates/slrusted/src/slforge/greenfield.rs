mod before_custom_effect;
mod before_damage_probe;
mod before_role_change;
mod capabilities;
mod cassie_radio_payload;
// The wire generator checks this module byte for byte.
#[allow(dead_code, reason = "The generated ABI includes entries for external consumers.")]
#[rustfmt::skip]
mod command_wire;
#[allow(
    dead_code,
    reason = "command capability is not negotiated or installed yet"
)]
mod commands;
mod custom_effect_tick_payload;
#[cfg(test)]
pub(super) mod domain_probe;
mod events;
mod facility_prop_payload;
#[cfg(test)]
pub(super) mod healed_probe;
mod item_post_payload;
mod local_observation_payload;
mod scp049_resurrection_post_payload;
mod scp914_item_outcome_payload;
#[cfg(test)]
pub(super) use before_custom_effect::take_injected as take_before_custom_effect_injections;
mod connection_opening;
#[cfg(test)]
pub(super) use before_damage_probe::take_before_damage_crossings;
#[cfg(test)]
pub(super) use connection_opening::take_injected as take_connection_opening_injections;
#[cfg(test)]
pub(super) use events::take_ads_crossings;
pub(super) mod interest;
pub(super) mod policies;
mod prefix;
mod provider;
mod reads;
#[allow(
    dead_code,
    reason = "private roster producer has no negotiated slot yet"
)]
pub(super) mod roster;
pub(super) mod startup;
// The wire generator checks this module byte for byte.
#[allow(dead_code, reason = "The generated ABI includes entries for external consumers.")]
#[rustfmt::skip]
mod wire;

#[cfg(test)]
mod tests {
    use super::{provider, wire};

    #[test]
    fn managed_event_owner_ids_never_resolve_as_native_game_or_service_contexts() {
        use super::super::{TokenKind, fresh_context_token, resolve_token};
        let first = fresh_context_token().unwrap();
        let second = fresh_context_token().unwrap();
        assert_ne!(first, second);
        for id in [first, second] {
            assert!(!id.is_null());
            assert!(resolve_token(id, TokenKind::Game).is_none());
            assert!(resolve_token(id, TokenKind::Service).is_none());
        }
    }

    #[test]
    fn rejected_read_context_never_publishes_a_result() {
        let services = provider::services();
        let read = services.try_get_effective_view_position.unwrap();
        let player = wire::EntityHandle {
            id: 17,
            generation: 4,
        };
        let mut value = wire::Vec3f {
            x: 31.0,
            y: 32.0,
            z: 33.0,
        };
        // SAFETY: a null opaque token must be rejected; the output is valid, writable storage.
        let status = unsafe { read(core::ptr::null_mut(), player, &mut value) };
        assert_eq!(status, wire::ReadStatus::ContextRejected as i32);
        assert_eq!([value.x, value.y, value.z], [31.0, 32.0, 33.0]);
    }
}
