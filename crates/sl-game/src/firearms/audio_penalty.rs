//! Firearm audio and `MovementPenaltyModule` sprint and stamina modifiers.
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
    weight_range: (f32, f32),
}

pub(crate) const MOVEMENT_PENALTY_MODULE: &str =
    "InventorySystem.Items.Firearms.Modules.MovementPenaltyModule";

impl Penalty {
    pub(crate) fn parse(fields: &serde_json::Value, weight_range: (f32, f32)) -> Self {
        Self {
            min_sprint: float(field(fields, "MinSprintPenaltyPercent")).unwrap_or(0.0),
            max_sprint: float(field(fields, "MaxSprintPenaltyPercent")).unwrap_or(0.0),
            min_stamina: float(field(fields, "MinStaminaPenaltyPercent")).unwrap_or(0.0),
            max_stamina: float(field(fields, "MaxStaminaPenaltyPercent")).unwrap_or(0.0),
            weight_range,
        }
    }

    pub(crate) fn modifiers(self, weight: f32) -> MobilityModifiers {
        // `MovementPenaltyModule.WeightPercentage`: `InverseLerp(Lightest, Heaviest, Weight)`.
        let (lightest, heaviest) = self.weight_range;
        let t = if lightest == heaviest {
            0.0
        } else {
            ((weight - lightest) / (heaviest - lightest)).clamp(0.0, 1.0)
        };
        let lerp = |a: f32, b: f32| a + (b - a) * t;
        MobilityModifiers {
            sprint_speed_multiplier: (1.0 - lerp(self.min_sprint, self.max_sprint) / 100.0)
                .min(1.0),
            stamina_usage_multiplier: (1.0 + lerp(self.min_stamina, self.max_stamina) / 100.0)
                .max(1.0),
            ..Default::default()
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Template {
    pub audio_sync_id: Option<u8>,
    pub penalty: Option<Penalty>,
}

impl Template {
    pub(crate) fn parse(raw: &RawFirearm, table: &AttachmentTable) -> Self {
        let audio_sync_id = raw
            .subcomponent_index(".AudioModule")
            .or_else(|| raw.subcomponent_index(".DisruptorAudioModule"))
            .map(|i| i as u8);
        let penalty = raw
            .subcomponent_index(MOVEMENT_PENALTY_MODULE)
            .map(|i| Penalty::parse(&raw.subcomponents[i].fields, table.weight_range()));
        Self {
            audio_sync_id,
            penalty,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct State;

impl State {
    pub fn mobility_modifiers(
        &self,
        tmpl: &Template,
        table: &AttachmentTable,
        code: u32,
        mut extra: MobilityModifiers,
    ) -> MobilityModifiers {
        if let Some(p) = tmpl.penalty {
            extra.combine(p.modifiers(table.total_weight_kg(code)));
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
                weight_range: table.weight_range(),
            }),
        };
        let state = State;
        let light = state.mobility_modifiers(&tmpl, &table, 0b01, MobilityModifiers::default());
        // The lightest combination: the minimum penalties.
        assert!((light.sprint_speed_multiplier - 0.98).abs() < 1e-6);
        assert!((light.stamina_usage_multiplier - 1.04).abs() < 1e-6);
        let heavy = state.mobility_modifiers(&tmpl, &table, 0b10, MobilityModifiers::default());
        // The heaviest one: the maximum penalties.
        assert!((heavy.sprint_speed_multiplier - 0.96).abs() < 1e-6);
        assert!((heavy.stamina_usage_multiplier - 1.09).abs() < 1e-6);
        assert_eq!(
            state.mobility_modifiers(
                &Template::default(),
                &table,
                0b10,
                MobilityModifiers::default(),
            ),
            MobilityModifiers::default()
        );
    }
}
