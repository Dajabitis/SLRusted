//! Firearm `AudioModule` / `DisruptorAudioModule` clip broadcasting and
//! `MovementPenaltyModule` / `AdsMovementPenaltyModule` / `TwoStagesMovementPenaltyModule`
//! mobility aggregation.
//!
//! Wave 2 owner: Slice 3 (`author-audio-penalty`).

use crate::motor::MobilityModifiers;

use super::attachments::AttachmentTable;
use super::types::{Effect, RawFirearm, field, float};

/// `MovementPenaltyModule`: the sprint and stamina penalties (percent) at the lightest and
/// heaviest attachment combinations of the firearm.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Penalty {
    pub min_sprint: f32,
    pub max_sprint: f32,
    pub min_stamina: f32,
    pub max_stamina: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Template {
    pub audio_sync_id: Option<u8>,
    pub penalty: Option<Penalty>,
}

impl Template {
    pub(crate) fn parse(raw: &RawFirearm, _item_fields: &serde_json::Value) -> Self {
        let audio_sync_id = raw
            .subcomponent_index(".AudioModule")
            .or_else(|| raw.subcomponent_index(".DisruptorAudioModule"))
            .map(|i| i as u8);
        let penalty = raw.subcomponent_index(".MovementPenaltyModule").map(|i| {
            let f = &raw.subcomponents[i].fields;
            Penalty {
                min_sprint: float(field(f, "MinSprintPenaltyPercent")).unwrap_or(0.0),
                max_sprint: float(field(f, "MaxSprintPenaltyPercent")).unwrap_or(0.0),
                min_stamina: float(field(f, "MinStaminaPenaltyPercent")).unwrap_or(0.0),
                max_stamina: float(field(f, "MaxStaminaPenaltyPercent")).unwrap_or(0.0),
            }
        });
        Self {
            audio_sync_id,
            penalty,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct State;

impl State {
    #[allow(clippy::too_many_arguments)]
    pub fn mobility_modifiers(
        &self,
        tmpl: &Template,
        table: &AttachmentTable,
        code: u32,
        _ads_amount: f32,
        _scp1853_heavy_immune: bool,
        mut extra: MobilityModifiers,
    ) -> MobilityModifiers {
        if let Some(p) = tmpl.penalty {
            // `MovementPenaltyModule.WeightPercentage`: `InverseLerp(Lightest, Heaviest, Weight)`.
            let (lightest, heaviest) = table.weight_range();
            let weight = table.total_weight_kg(code);
            let t = if lightest == heaviest {
                0.0
            } else {
                ((weight - lightest) / (heaviest - lightest)).clamp(0.0, 1.0)
            };
            let lerp = |a: f32, b: f32| a + (b - a) * t;
            let sprint = (1.0 - lerp(p.min_sprint, p.max_sprint) / 100.0).min(1.0);
            let stamina = (1.0 + lerp(p.min_stamina, p.max_stamina) / 100.0).max(1.0);
            extra.sprint_speed_multiplier *= sprint;
            extra.stamina_usage_multiplier *= stamina;
        }
        extra
    }

    pub fn emit_gunshot(
        &self,
        _tmpl: &Template,
        _table: &AttachmentTable,
        _code: u32,
        _scp1853: u8,
        _out: &mut Vec<Effect>,
    ) {
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::firearms::attachments::Attachment;

    fn attachment(slot: i64, weight: f32) -> Attachment {
        Attachment {
            id: 0,
            name_id: 0,
            slot,
            weight,
            length: 0.0,
            params: Vec::new(),
        }
    }

    #[test]
    fn movement_penalty_scales_with_the_firearm_weight() {
        let table = AttachmentTable {
            base_weight: 2.0,
            attachments: vec![attachment(0, 0.5), attachment(0, 1.5)],
            ..Default::default()
        };
        assert_eq!(table.weight_range(), (2.5, 3.5));
        let tmpl = Template {
            audio_sync_id: None,
            penalty: Some(Penalty {
                min_sprint: 2.0,
                max_sprint: 4.0,
                min_stamina: 4.0,
                max_stamina: 9.0,
            }),
        };
        let state = State;
        let light = state.mobility_modifiers(
            &tmpl,
            &table,
            0b01,
            0.0,
            false,
            MobilityModifiers::default(),
        );
        // The lightest combination: the minimum penalties.
        assert!((light.sprint_speed_multiplier - 0.98).abs() < 1e-6);
        assert!((light.stamina_usage_multiplier - 1.04).abs() < 1e-6);
        let heavy = state.mobility_modifiers(
            &tmpl,
            &table,
            0b10,
            0.0,
            false,
            MobilityModifiers::default(),
        );
        // The heaviest one: the maximum penalties.
        assert!((heavy.sprint_speed_multiplier - 0.96).abs() < 1e-6);
        assert!((heavy.stamina_usage_multiplier - 1.09).abs() < 1e-6);
        assert_eq!(
            state.mobility_modifiers(
                &Template::default(),
                &table,
                0b10,
                0.0,
                false,
                MobilityModifiers::default(),
            ),
            MobilityModifiers::default()
        );
    }
}
