// Derived from wire.json; edit the contract, not this file.
use super::wire::*;

pub(crate) fn services() -> Services {
    Services {
        bytes: core::mem::size_of::<Services>() as u32,
        major: 1,
        try_get_effective_view_position: Some(super::reads::try_get_effective_view_position),
        set_event_interest_word: Some(super::interest::set_event_interest_word),
        list_player_roster: Some(super::reads::list_player_roster),
        list_rooms: Some(super::reads::list_rooms),
        list_doors: Some(super::reads::list_doors),
        list_pickups: Some(super::reads::list_pickups),
        resolve_command_sender: Some(super::reads::resolve_command_sender),
    }
}
