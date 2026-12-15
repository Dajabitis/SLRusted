//! A copied Ready player view anchor through the existing owner read permit.
use super::{resolve_player_v1, with_player_api};
use slforge_inprocess::production::{Handle, PlayerViewApiV1, PlayerViewPositionV1};

unsafe extern "C" fn effective_position(
    ctx: *mut (),
    player: Handle,
    out: *mut PlayerViewPositionV1,
) -> i32 {
    with_player_api(ctx, false, |api| unsafe {
        let Some(out) = out.as_mut() else { return 3 };
        let Some(conn) = resolve_player_v1(api, player) else {
            return 2;
        };
        let Some(position) = (&*api.session).ready_effective_player_view_position(
            conn,
            &*api.players,
            &*api.world,
            &*api.server,
        ) else {
            return 2;
        };
        *out = PlayerViewPositionV1 { position };
        0
    })
}

pub(super) fn table() -> PlayerViewApiV1 {
    PlayerViewApiV1 { effective_position }
}
