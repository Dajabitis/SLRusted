//! Pure projection of the native post-commit SCP-049 conversion fact.
//! Neither a Session query nor a wire layout or registration.
use super::wire::PlayerIdentityV1;
use sl_game::players::NO_CONNECTION;
use sl_plugin_api::{ResurrectionPlayer, Scp049ResurrectionCompleted};

pub(super) struct Scp049ResurrectionPost {
    pub(super) doctor: PlayerIdentityV1,
    pub(super) revived: PlayerIdentityV1,
}

fn complete_identity(player: ResurrectionPlayer) -> Option<PlayerIdentityV1> {
    // Match the Named V1 managed boundary, which requires both captured lives
    // to be identifiable. Other optional observations may allow partial actors.
    if player.connection_id == NO_CONNECTION || player.net_id == 0 || player.incarnation == 0 {
        return None;
    }
    Some(PlayerIdentityV1 {
        connection_id: player.connection_id,
        net_id: player.net_id,
        player_id: player.player_id,
        reserved: 0,
        incarnation: player.incarnation,
    })
}

pub(super) fn project_scp049_resurrection_completed(
    fact: &Scp049ResurrectionCompleted,
) -> Option<Scp049ResurrectionPost> {
    Some(Scp049ResurrectionPost {
        doctor: complete_identity(fact.doctor)?,
        revived: complete_identity(fact.revived)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOCTOR: ResurrectionPlayer = ResurrectionPlayer {
        connection_id: 0,
        net_id: u32::MAX,
        player_id: -7,
        incarnation: u64::MAX,
    };
    const REVIVED: ResurrectionPlayer = ResurrectionPlayer {
        connection_id: 4,
        net_id: 101,
        player_id: 0,
        incarnation: 32,
    };

    fn check_copy(raw: PlayerIdentityV1, source: ResurrectionPlayer) {
        assert_eq!(
            (
                raw.connection_id,
                raw.net_id,
                raw.player_id,
                raw.reserved,
                raw.incarnation
            ),
            (
                source.connection_id,
                source.net_id,
                source.player_id,
                0,
                source.incarnation
            )
        );
    }

    #[test]
    fn scp049_resurrection_post_preserves_both_copied_lives_without_swapping() {
        let mut fact = Scp049ResurrectionCompleted {
            doctor: DOCTOR,
            revived: REVIVED,
        };
        let row = project_scp049_resurrection_completed(&fact).unwrap();
        // Reusing the source storage must not alter the copied values.
        fact.revived.incarnation += 1;
        fact.doctor.player_id = 17;
        check_copy(row.doctor, DOCTOR);
        check_copy(row.revived, REVIVED);
        let later = project_scp049_resurrection_completed(&fact).unwrap();
        check_copy(later.doctor, fact.doctor);
        check_copy(later.revived, fact.revived);
    }

    #[test]
    fn scp049_resurrection_post_refuses_either_incomplete_identity_as_a_pair() {
        for malformed in [
            ResurrectionPlayer {
                connection_id: -1,
                ..DOCTOR
            },
            ResurrectionPlayer {
                net_id: 0,
                ..DOCTOR
            },
            ResurrectionPlayer {
                incarnation: 0,
                ..DOCTOR
            },
        ] {
            assert!(
                project_scp049_resurrection_completed(&Scp049ResurrectionCompleted {
                    doctor: malformed,
                    revived: REVIVED,
                })
                .is_none()
            );
            assert!(
                project_scp049_resurrection_completed(&Scp049ResurrectionCompleted {
                    doctor: DOCTOR,
                    revived: malformed,
                })
                .is_none()
            );
        }
    }

    #[test]
    fn scp049_resurrection_post_does_not_invent_a_relation_guard_at_the_value_boundary() {
        // A genuine conversion has distinct roles/lives. Named's value boundary
        // does not join them to live world state or compare their identity tuples.
        let row = project_scp049_resurrection_completed(&Scp049ResurrectionCompleted {
            doctor: DOCTOR,
            revived: DOCTOR,
        })
        .unwrap();
        check_copy(row.doctor, DOCTOR);
        check_copy(row.revived, DOCTOR);
    }
}
