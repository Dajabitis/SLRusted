//! Value-only projections for two stock facility prop observations.
use sl_game::players::NO_CONNECTION;
use sl_plugin_api::{AdminToyInteracted, AudioLogPlaybackStarted};
use std::num::NonZeroU32;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct AdminToyPost {
    pub(super) connection_id: i32,
    pub(super) net_id: u32,
    pub(super) player_id: i32,
    pub(super) incarnation: u64,
    pub(super) toy_net_id: u32,
    pub(super) collider_id: i32,
    pub(super) permitted: bool,
    pub(super) destroyed: bool,
}

pub(super) fn project_admin_toy(fact: &AdminToyInteracted) -> Option<AdminToyPost> {
    if fact.connection_id == NO_CONNECTION {
        return None;
    }
    // A denied-but-handled interaction is still a fact. The two flags report
    // different observations; neither controls delivery or authorizes a mutation.
    Some(AdminToyPost {
        connection_id: fact.connection_id,
        net_id: fact.net_id,
        player_id: fact.player_id,
        incarnation: fact.player_incarnation,
        toy_net_id: fact.toy_net_id,
        collider_id: fact.collider_id,
        permitted: fact.permitted,
        destroyed: fact.destroyed,
    })
}

pub(super) fn project_audio_log(fact: &AudioLogPlaybackStarted) -> Option<NonZeroU32> {
    // This after-fact contains no actor or as-yet-to-be-played request.
    NonZeroU32::new(fact.audio_log_net_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toy_projection_keeps_denied_and_destruction_outcomes_distinct() {
        let mut fact = AdminToyInteracted {
            connection_id: 0,
            net_id: 0,
            player_id: -7,
            player_incarnation: 0,
            toy_net_id: 41,
            collider_id: 5,
            permitted: false,
            destroyed: false,
        };
        let handled = project_admin_toy(&fact).unwrap();
        assert_eq!(
            (
                handled.connection_id,
                handled.net_id,
                handled.player_id,
                handled.incarnation
            ),
            (0, 0, -7, 0)
        );
        assert_eq!((handled.toy_net_id, handled.collider_id), (41, 5));
        assert_eq!((handled.permitted, handled.destroyed), (false, false));

        fact.net_id = 88;
        fact.player_incarnation = 92;
        fact.permitted = true;
        let allowed = project_admin_toy(&fact).unwrap();
        assert_eq!((allowed.permitted, allowed.destroyed), (true, false));

        fact.destroyed = true;
        let destroyed = project_admin_toy(&fact).unwrap();
        assert_eq!((destroyed.permitted, destroyed.destroyed), (true, true));
        assert_eq!((destroyed.net_id, destroyed.incarnation), (88, 92));
        assert_eq!((handled.net_id, handled.incarnation), (0, 0));
        assert!(!handled.destroyed);
    }

    #[test]
    fn toy_projection_copies_named_numeric_domain_without_narrowing() {
        let mut fact = AdminToyInteracted {
            connection_id: i32::MAX,
            net_id: u32::MAX,
            player_id: i32::MIN,
            player_incarnation: u64::MAX,
            toy_net_id: 0,
            collider_id: i32::MIN,
            permitted: false,
            destroyed: true,
        };
        // Raw boundary only. Not a claim that the stock Remove button emits this pair.
        let p = project_admin_toy(&fact).unwrap();
        assert_eq!((p.toy_net_id, p.collider_id), (0, i32::MIN));
        assert_eq!((p.permitted, p.destroyed), (false, true));
        fact.toy_net_id = u32::MAX;
        fact.collider_id = i32::MAX;
        let p = project_admin_toy(&fact).unwrap();
        assert_eq!((p.toy_net_id, p.collider_id), (u32::MAX, i32::MAX));
        fact.connection_id = -1;
        assert!(project_admin_toy(&fact).is_none());
    }

    #[test]
    fn audio_log_projection_preserves_the_emitted_entity_without_lookup() {
        let mut fact = AudioLogPlaybackStarted {
            audio_log_net_id: 42,
        };
        let first = project_audio_log(&fact).unwrap();
        fact.audio_log_net_id = u32::MAX;
        let later_entity = project_audio_log(&fact).unwrap();
        assert_eq!((first.get(), later_entity.get()), (42, u32::MAX));
        assert_ne!(first, later_entity);
        fact.audio_log_net_id = 0;
        assert!(project_audio_log(&fact).is_none());
    }
}
