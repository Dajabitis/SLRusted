//! Value projection for the committed #77 fact. No owner registration,
//! event-interest policy, allocation, or native layout is granted here.
use sl_game::players::NO_CONNECTION;
use sl_plugin_api::CustomEffectTicked;

const TYPE_ID_MAX_BYTES: usize = 128;

#[derive(Clone, Copy)]
pub(super) struct EffectTickPost<'a> {
    pub(super) connection_id: i32,
    pub(super) net_id: u32,
    pub(super) player_id: i32,
    pub(super) player_incarnation: u64,
    pub(super) instance_generation: u64,
    pub(super) intensity: f32,
    pub(super) remaining: f32,
    // Borrow only the already owned fact, never a Session or a live effect.
    pub(super) type_id: &'a str,
}

pub(super) fn project_custom_effect_ticked(
    fact: &CustomEffectTicked,
) -> Option<EffectTickPost<'_>> {
    if fact.connection_id == NO_CONNECTION
        || fact.instance_generation == 0
        || !(1..=TYPE_ID_MAX_BYTES).contains(&fact.type_id.len())
        || !fact.intensity.is_finite()
        || !fact.remaining.is_finite()
        || fact.remaining < 0.0
    {
        return None;
    }
    Some(EffectTickPost {
        connection_id: fact.connection_id,
        net_id: fact.net_id,
        player_id: fact.player_id,
        player_incarnation: fact.player_incarnation,
        instance_generation: fact.instance_generation,
        intensity: fact.intensity,
        remaining: fact.remaining,
        type_id: fact.type_id.as_str(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fact() -> CustomEffectTicked {
        CustomEffectTicked {
            connection_id: 0,
            net_id: 0,
            player_id: -9,
            player_incarnation: 0,
            type_id: " é\0β ".to_owned(),
            instance_generation: u64::MAX,
            intensity: -3.0,
            remaining: -0.0,
        }
    }

    #[test]
    fn effect_tick_snapshots_keep_the_actual_borrow_signed_zero_and_sparse_actor() {
        let seed = fact();
        let projected = project_custom_effect_ticked(&seed).unwrap();
        assert_eq!(
            (
                projected.connection_id,
                projected.net_id,
                projected.player_id,
                projected.player_incarnation,
                projected.instance_generation
            ),
            (0, 0, -9, 0, u64::MAX)
        );
        assert_eq!(projected.type_id.as_bytes(), seed.type_id.as_bytes());
        assert_eq!(projected.type_id.as_ptr(), seed.type_id.as_ptr());
        assert_eq!(projected.intensity.to_bits(), seed.intensity.to_bits());
        assert_eq!(projected.remaining.to_bits(), (-0.0f32).to_bits());
    }

    #[test]
    fn effect_tick_rejects_bad_generation_range_or_utf8_byte_extent() {
        let mut sample = fact();
        sample.type_id = "é".repeat(TYPE_ID_MAX_BYTES / 2);
        assert!(project_custom_effect_ticked(&sample).is_some());
        sample.type_id.push('x');
        assert!(project_custom_effect_ticked(&sample).is_none());
        sample.type_id.clear();
        assert!(project_custom_effect_ticked(&sample).is_none());
        sample.type_id = "witness.tick".into();
        sample.connection_id = -1;
        assert!(project_custom_effect_ticked(&sample).is_none());
        sample.connection_id = 0;
        sample.instance_generation = 0;
        assert!(project_custom_effect_ticked(&sample).is_none());
        sample.instance_generation = 1;
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            sample.intensity = value;
            assert!(project_custom_effect_ticked(&sample).is_none());
        }
        sample.intensity = f32::MIN;
        for value in [
            -f32::from_bits(1),
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            sample.remaining = value;
            assert!(project_custom_effect_ticked(&sample).is_none());
        }
        sample.remaining = f32::MAX;
        assert!(project_custom_effect_ticked(&sample).is_some());
    }
}
