//! Pure projection for committed landline/spectating facts. Not an ABI or route registration.
use super::wire::PlayerIdentityV1;
use sl_game::players::NO_CONNECTION;
use sl_game::landline::PhoneState;
use sl_plugin_api::{LandlineUsed, SpectatingTargetChanged};

pub(super) struct LandlinePost {
    pub(super) actor: PlayerIdentityV1,
    pub(super) phone_net_id: u32,
    pub(super) state: PhoneState,
}

pub(super) struct SpectatingTarget {
    /// A client selection survives even when there is no complete player identity for it.
    pub(super) raw_net_id: u32,
    pub(super) identity: Option<PlayerIdentityV1>,
}

pub(super) struct SpectatingPost {
    pub(super) observer: PlayerIdentityV1,
    pub(super) previous: SpectatingTarget,
    pub(super) current: SpectatingTarget,
}

fn identity(
    connection_id: i32,
    net_id: u32,
    player_id: i32,
    incarnation: u64,
) -> Option<PlayerIdentityV1> {
    // Session's drain copies the captured incarnation (including its 0 fallback).
    // Identification of a fact is not admission to a later live resolver.
    (connection_id != NO_CONNECTION).then_some(PlayerIdentityV1 {
        connection_id,
        net_id,
        player_id,
        reserved: 0,
        incarnation,
    })
}

fn target(
    raw_net_id: u32,
    connection_id: i32,
    player_id: i32,
    incarnation: u64,
) -> Option<SpectatingTarget> {
    let identity = match (connection_id, player_id, incarnation) {
        (-1, 0, 0) => None,
        (-1, _, _) => return None,
        _ => Some(identity(connection_id, raw_net_id, player_id, incarnation)?),
    };
    Some(SpectatingTarget {
        raw_net_id,
        identity,
    })
}

pub(super) fn project_landline(fact: &LandlineUsed) -> Option<LandlinePost> {
    let actor = identity(
        fact.connection_id,
        fact.net_id,
        fact.player_id,
        fact.player_incarnation,
    )?;
    let state = PhoneState::from_u8(u8::try_from(fact.state).ok()?)?;
    Some(LandlinePost {
        actor,
        phone_net_id: fact.phone_net_id,
        state,
    })
}

pub(super) fn project_spectating(fact: &SpectatingTargetChanged) -> Option<SpectatingPost> {
    let observer = identity(
        fact.connection_id,
        fact.net_id,
        fact.player_id,
        fact.player_incarnation,
    )?;
    // Do not infer whether a selection is redundant, or re-resolve through the live world.
    // Session already decided which accepted transitions to publish.
    let previous = target(
        fact.previous_target_net_id,
        fact.previous_target_connection_id,
        fact.previous_target_player_id,
        fact.previous_target_incarnation,
    )?;
    let current = target(
        fact.new_target_net_id,
        fact.new_target_connection_id,
        fact.new_target_player_id,
        fact.new_target_incarnation,
    )?;
    Some(SpectatingPost {
        observer,
        previous,
        current,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_observation_landline_projection_preserves_every_closed_state() {
        let mut fact = LandlineUsed {
            connection_id: 0,
            net_id: 19,
            player_id: -7,
            player_incarnation: 8,
            phone_net_id: 41,
            state: 0,
        };
        for state in 0..=5 {
            fact.state = state;
            let projected = project_landline(&fact).unwrap();
            assert_eq!(projected.state.to_u8(), state as u8);
            assert_eq!(projected.phone_net_id, 41);
            let a = projected.actor;
            assert_eq!(
                (
                    a.connection_id,
                    a.net_id,
                    a.player_id,
                    a.incarnation,
                    a.reserved
                ),
                (0, 19, -7, 8, 0)
            );
        }
        for state in [-1, 6, 256, i32::MAX] {
            fact.state = state;
            assert!(project_landline(&fact).is_none());
        }
        fact.state = 0;
        fact.phone_net_id = 0;
        fact.net_id = 0;
        fact.player_incarnation = 0;
        let partial = project_landline(&fact).unwrap();
        assert_eq!(
            (
                partial.phone_net_id,
                partial.actor.net_id,
                partial.actor.incarnation
            ),
            (0, 0, 0)
        );
        fact.connection_id = -1;
        assert!(project_landline(&fact).is_none());
    }

    #[test]
    fn local_observation_spectating_keeps_raw_selection_after_identity_is_lost() {
        let mut fact = SpectatingTargetChanged {
            connection_id: 3,
            net_id: 11,
            player_id: -7,
            player_incarnation: 12,
            previous_target_net_id: 70,
            new_target_net_id: 71,
            new_target_connection_id: 0,
            new_target_player_id: 22,
            new_target_incarnation: 18,
            previous_target_connection_id: -1,
            previous_target_player_id: 0,
            previous_target_incarnation: 0,
        };
        let p = project_spectating(&fact).unwrap();
        assert_eq!((p.observer.net_id, p.observer.player_id), (11, -7));
        assert_eq!((p.previous.raw_net_id, p.current.raw_net_id), (70, 71));
        assert!(p.previous.identity.is_none());
        let a = p.current.identity.unwrap();
        assert_eq!(
            (a.connection_id, a.net_id, a.player_id, a.incarnation),
            (0, 71, 22, 18)
        );
        fact.previous_target_connection_id = 2;
        fact.previous_target_player_id = -3;
        fact.previous_target_incarnation = 6;
        let p = project_spectating(&fact).unwrap();
        assert_eq!(p.previous.identity.unwrap().net_id, 70);
        fact.new_target_net_id = 0;
        fact.new_target_incarnation = 0;
        fact.player_incarnation = 0;
        let p = project_spectating(&fact).unwrap();
        let partial = p.current.identity.unwrap();
        assert_eq!(
            (
                p.observer.incarnation,
                partial.connection_id,
                partial.net_id,
                partial.incarnation
            ),
            (0, 0, 0, 0)
        );
        fact.new_target_connection_id = -1;
        assert!(project_spectating(&fact).is_none());
        fact.new_target_player_id = 0;
        fact.new_target_incarnation = 0;
        let p = project_spectating(&fact).unwrap();
        assert_eq!(p.current.raw_net_id, 0);
        assert!(p.current.identity.is_none());
        fact.previous_target_connection_id = -2;
        assert!(project_spectating(&fact).is_none());
    }
}
