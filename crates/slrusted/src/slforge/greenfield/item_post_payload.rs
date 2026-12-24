//! Pure value projection for the four committed Jailbird and Micro-HID item facts.
//! This is not a wire layout, subscriber registration or live-actor resolver.
use super::wire::PlayerIdentityV1;
use sl_game::players::NO_CONNECTION;
use sl_plugin_api::{JailbirdAttacked, JailbirdExploded, MicroHidExploded, MicroHidWindDown};

pub(super) struct ItemSubject {
    pub(super) actor: PlayerIdentityV1,
    pub(super) serial: u16,
}

pub(super) struct JailbirdAttackedPost {
    pub(super) item: ItemSubject,
    pub(super) charged: bool,
    pub(super) hit_player: bool,
    pub(super) damage: f32,
}

pub(super) struct JailbirdExplodedPost(pub(super) ItemSubject);
pub(super) struct MicroHidExplodedPost(pub(super) ItemSubject);

pub(super) struct MicroHidWindDownPost {
    pub(super) item: ItemSubject,
    pub(super) readiness: f32,
}

fn subject(
    connection_id: i32,
    net_id: u32,
    player_id: i32,
    incarnation: u64,
    serial: u32,
) -> Option<ItemSubject> {
    if connection_id == NO_CONNECTION {
        return None;
    }
    // A committed fact can carry incomplete copied identity. Do not query or
    // grant authority over the player or item here.
    Some(ItemSubject {
        actor: PlayerIdentityV1 {
            connection_id,
            net_id,
            player_id,
            reserved: 0,
            incarnation,
        },
        serial: u16::try_from(serial).ok()?,
    })
}

pub(super) fn project_jailbird_attacked(fact: &JailbirdAttacked) -> Option<JailbirdAttackedPost> {
    if !fact.damage.is_finite() || fact.damage < 0.0 {
        return None;
    }
    Some(JailbirdAttackedPost {
        item: subject(
            fact.connection_id,
            fact.net_id,
            fact.player_id,
            fact.player_incarnation,
            fact.serial,
        )?,
        charged: fact.charged,
        hit_player: fact.hit_player,
        damage: fact.damage,
    })
}

pub(super) fn project_jailbird_exploded(fact: &JailbirdExploded) -> Option<JailbirdExplodedPost> {
    subject(
        fact.connection_id,
        fact.net_id,
        fact.player_id,
        fact.player_incarnation,
        fact.serial,
    )
    .map(JailbirdExplodedPost)
}

pub(super) fn project_microhid_exploded(fact: &MicroHidExploded) -> Option<MicroHidExplodedPost> {
    subject(
        fact.connection_id,
        fact.net_id,
        fact.player_id,
        fact.player_incarnation,
        fact.serial,
    )
    .map(MicroHidExplodedPost)
}

pub(super) fn project_microhid_wind_down(fact: &MicroHidWindDown) -> Option<MicroHidWindDownPost> {
    if !fact.readiness.is_finite() || !(0.0..=1.0).contains(&fact.readiness) {
        return None;
    }
    Some(MicroHidWindDownPost {
        item: subject(
            fact.connection_id,
            fact.net_id,
            fact.player_id,
            fact.player_incarnation,
            fact.serial,
        )?,
        readiness: fact.readiness,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn copied(subject: ItemSubject) -> (i32, u32, i32, u32, u64, u16) {
        let actor = subject.actor;
        (
            actor.connection_id,
            actor.net_id,
            actor.player_id,
            actor.reserved,
            actor.incarnation,
            subject.serial,
        )
    }

    #[test]
    fn item_post_payloads_preserve_jailbird_flags_f32_and_partial_identity() {
        let mut fact = JailbirdAttacked {
            connection_id: 0,
            net_id: 0,
            player_id: -7,
            player_incarnation: 0,
            serial: u32::from(u16::MAX),
            charged: false,
            hit_player: false,
            damage: 0.0,
        };
        for charged in [false, true] {
            for hit_player in [false, true] {
                for damage in [0.0, -0.0, f32::from_bits(1), 50.0, 200.0, f32::MAX] {
                    (fact.charged, fact.hit_player, fact.damage) = (charged, hit_player, damage);
                    let p = project_jailbird_attacked(&fact).unwrap();
                    assert_eq!((p.charged, p.hit_player), (charged, hit_player));
                    assert_eq!(p.damage.to_bits(), damage.to_bits());
                    assert_eq!(copied(p.item), (0, 0, -7, 0, 0, u16::MAX));
                }
            }
        }

        for invalid in [
            -f32::from_bits(1),
            -1.0,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NAN,
        ] {
            fact.damage = invalid;
            assert!(project_jailbird_attacked(&fact).is_none());
        }
        fact.damage = 0.0;
        fact.serial = u32::from(u16::MAX) + 1;
        assert!(project_jailbird_attacked(&fact).is_none());
        fact.serial = 0;
        assert_eq!(project_jailbird_attacked(&fact).unwrap().item.serial, 0);
        fact.connection_id = -1;
        assert!(project_jailbird_attacked(&fact).is_none());
    }

    #[test]
    fn item_post_payloads_keep_distinct_explosions_and_observed_lives() {
        let mut bird = JailbirdExploded {
            connection_id: 3,
            net_id: 19,
            player_id: -3,
            player_incarnation: 12,
            serial: 0,
        };
        let mut hid = MicroHidExploded {
            connection_id: 3,
            net_id: 19,
            player_id: -3,
            player_incarnation: 13,
            serial: 51,
        };
        let JailbirdExplodedPost(bird_row) = project_jailbird_exploded(&bird).unwrap();
        let MicroHidExplodedPost(hid_row) = project_microhid_exploded(&hid).unwrap();
        assert_eq!(copied(bird_row), (3, 19, -3, 0, 12, 0));
        assert_eq!(copied(hid_row), (3, 19, -3, 0, 13, 51));

        // This is the already observed incarnation (including the spectator
        // incarnation when lethal overcharge committed first), not a live lookup.
        hid.player_incarnation = 0;
        hid.net_id = 0;
        assert_eq!(
            copied(project_microhid_exploded(&hid).unwrap().0),
            (3, 0, -3, 0, 0, 51)
        );
        bird.net_id = 0;
        bird.player_incarnation = 0;
        assert_eq!(
            copied(project_jailbird_exploded(&bird).unwrap().0),
            (3, 0, -3, 0, 0, 0)
        );
        bird.serial = u32::MAX;
        hid.serial = u32::MAX;
        assert!(project_jailbird_exploded(&bird).is_none());
        assert!(project_microhid_exploded(&hid).is_none());
        bird.serial = 0;
        hid.serial = 0;
        bird.connection_id = -1;
        hid.connection_id = -1;
        assert!(project_jailbird_exploded(&bird).is_none());
        assert!(project_microhid_exploded(&hid).is_none());
    }

    #[test]
    fn item_post_payloads_preserve_microhid_readiness_without_swing_fields() {
        let mut fact = MicroHidWindDown {
            connection_id: 0,
            net_id: 0,
            player_id: -3,
            player_incarnation: 0,
            serial: u32::from(u16::MAX),
            readiness: 0.0,
        };
        for readiness in [
            0.0,
            -0.0,
            f32::from_bits(1),
            0.35,
            f32::from_bits(0x3f7fffff),
            1.0,
        ] {
            fact.readiness = readiness;
            let p = project_microhid_wind_down(&fact).unwrap();
            assert_eq!(copied(p.item), (0, 0, -3, 0, 0, u16::MAX));
            assert_eq!(p.readiness.to_bits(), readiness.to_bits());
        }
        for invalid in [
            -f32::from_bits(1),
            f32::from_bits(0x3f800001),
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NAN,
        ] {
            fact.readiness = invalid;
            assert!(project_microhid_wind_down(&fact).is_none());
        }
        fact.readiness = 1.0;
        fact.serial = u32::MAX;
        assert!(project_microhid_wind_down(&fact).is_none());
        fact.serial = 0;
        assert_eq!(project_microhid_wind_down(&fact).unwrap().item.serial, 0);
        fact.connection_id = -1;
        assert!(project_microhid_wind_down(&fact).is_none());
    }
}
