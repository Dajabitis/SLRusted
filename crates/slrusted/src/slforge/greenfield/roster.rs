//! Unbound, read-only roster projection for the private Greenfield candidate.
//! This module does not publish a Services slot or activate a managed facade.
use super::super::{collect_player_roster, copy_player_buffer, with_player_api};
#[cfg(test)]
pub(in crate::slforge) use super::wire::{EntityHandle as TestHandle, ReadStatus as TestStatus};
use super::wire::{EntityHandle, RosterRow};
use core::ffi::c_void;
use slforge_inprocess::production::PLAYER_API_MAX_ENTRIES;

/// Use the actual, non-reused native game token under an admitted owner-command
/// read, not the managed event token. No pointer to game state is returned.
///
/// # Safety
/// Caller provides a valid writable count and, when capacity is positive,
/// disjoint aligned row storage of that capacity. No partial rows are written;
/// a short buffer writes the required count and returns BufferTooSmall.
pub(in crate::slforge) unsafe extern "C" fn list_players(
    context: *mut c_void,
    output: *mut RosterRow,
    capacity: i32,
    count: *mut i32,
) -> i32 {
    with_player_api(context.cast(), false, |api| {
        api.observe_world();
        // SAFETY: the single existing owner read gate has published Players and World.
        let (players, world) = unsafe { (&*api.players, &*api.world) };
        let rows =
            match collect_player_roster(&mut api.handles, players, world, |handle, player| {
                RosterRow {
                    handle: EntityHandle {
                        id: handle.id,
                        generation: handle.generation,
                    },
                    net_id: player.net_id,
                    player_id: player.player_id,
                }
            }) {
                Ok(rows) => rows,
                Err(status) => return status,
            };
        // SAFETY: inherited caller contract and bounded, separate owned rows.
        unsafe { copy_player_buffer(&rows, output, capacity, count, PLAYER_API_MAX_ENTRIES) }
    })
}
