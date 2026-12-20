// Derived from wire.json; edit the contract, not this file.
use super::wire::*;

pub(crate) fn services() -> Services {
    Services {
        bytes: core::mem::size_of::<Services>() as u32,
        major: 1,
        try_get_effective_view_position: Some(super::reads::try_get_effective_view_position),
        set_event_interest_word: Some(super::interest::set_event_interest_word),
    }
}
