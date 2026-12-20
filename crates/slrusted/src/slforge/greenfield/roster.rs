//! Unbound, read-only roster projection for the private Greenfield candidate.
//! This module does not publish a Services slot or activate a managed facade.
use super::super::{collect_player_roster, copy_player_buffer, with_player_api};
use super::wire::EntityHandle;
#[cfg(test)]
pub(in crate::slforge) use super::wire::{EntityHandle as TestHandle, ReadStatus as TestStatus};
use core::ffi::c_void;
use slforge_inprocess::production::PLAYER_API_MAX_ENTRIES;

/// Candidate row; a future contract must explicitly admit this shape and slot.
#[repr(C)]
#[derive(Clone, Copy)]
pub(in crate::slforge) struct RosterRow {
    pub(in crate::slforge) handle: EntityHandle,
    pub(in crate::slforge) net_id: u32,
    pub(in crate::slforge) player_id: i32,
}
const _: () = {
    assert!(core::mem::size_of::<RosterRow>() == 16);
    assert!(core::mem::align_of::<RosterRow>() == 4);
    assert!(core::mem::offset_of!(RosterRow, handle) == 0);
    assert!(core::mem::offset_of!(RosterRow, net_id) == 8);
    assert!(core::mem::offset_of!(RosterRow, player_id) == 12);
};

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
        let rows = match collect_player_roster(
            &mut api.handles,
            players,
            world,
            |handle, player| RosterRow {
                handle: EntityHandle { id: handle.id, generation: handle.generation },
                net_id: player.net_id,
                player_id: player.player_id,
            },
        ) {
            Ok(rows) => rows,
            Err(status) => return status,
        };
        // SAFETY: inherited caller contract and bounded, separate owned rows.
        unsafe { copy_player_buffer(&rows, output, capacity, count, PLAYER_API_MAX_ENTRIES) }
    })
}
