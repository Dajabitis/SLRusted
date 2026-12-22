use super::super::{
    GameApi, gameplay, negotiated_service, object_exists, object_handle, player_api_v1,
    player_get_health, player_handle, player_info, player_set_health, player_view_api,
    private_point_light_api, service_call, service_drain, world_api,
};
use slforge_host::game::{
    GameplayApiV1, PlayerApiV1, PlayerViewApiV1, PrivatePointLightApiV1, ServiceCallFn,
    ServiceDrainFn, WorldApiV1,
};

type NegotiatedCall = unsafe extern "C" fn(
    *mut (),
    u32,
    u64,
    u64,
    u64,
    *const u8,
    i32,
    *mut u8,
    i32,
    *mut i32,
) -> i32;

const VERSION: u32 = 3;

#[repr(C)]
pub(super) struct Capabilities {
    bytes: u32,
    version: u32,
    service_token: *mut (),
    call: ServiceCallFn,
    drain: ServiceDrainFn,
    negotiated: NegotiatedCall,
    register_policy: super::policies::Register,
    game: GameApi,
    player: PlayerApiV1,
    gameplay: GameplayApiV1,
    world: WorldApiV1,
    view: PlayerViewApiV1,
    point_light: PrivatePointLightApiV1,
}

impl Capabilities {
    pub(super) fn new(game: *mut (), service: *mut ()) -> Self {
        Self {
            bytes: size_of::<Self>() as u32,
            version: VERSION,
            service_token: service,
            call: service_call,
            drain: service_drain,
            negotiated: negotiated_service,
            register_policy: super::policies::register,
            game: GameApi {
                ctx: game,
                player_info,
                player_get_health,
                player_set_health,
                object_exists,
                player_handle,
                object_handle,
            },
            player: player_api_v1(),
            gameplay: gameplay::table(),
            world: world_api::table(),
            view: player_view_api::table(),
            point_light: private_point_light_api::table(),
        }
    }
}
