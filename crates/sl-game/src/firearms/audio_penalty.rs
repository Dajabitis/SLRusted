//! Firearm `AudioModule` / `DisruptorAudioModule` clip broadcasting and
//! `MovementPenaltyModule` / `AdsMovementPenaltyModule` / `TwoStagesMovementPenaltyModule`
//! mobility aggregation.
//!
//! Wave 2 owner: Slice 3 (`author-audio-penalty`).

use crate::motor::MobilityModifiers;

use super::attachments::AttachmentTable;
use super::types::{Effect, RawFirearm};

#[derive(Clone, Debug, Default)]
pub struct Template {
    pub audio_sync_id: Option<u8>,
}

impl Template {
    pub(crate) fn parse(raw: &RawFirearm, _item_fields: &serde_json::Value) -> Self {
        let audio_sync_id = raw
            .subcomponent_index(".AudioModule")
            .or_else(|| raw.subcomponent_index(".DisruptorAudioModule"))
            .map(|i| i as u8);
        Self { audio_sync_id }
    }
}

#[derive(Clone, Debug, Default)]
pub struct State;

impl State {
    #[allow(clippy::too_many_arguments)]
    pub fn mobility_modifiers(
        &self,
        _tmpl: &Template,
        _table: &AttachmentTable,
        _code: u32,
        _ads_amount: f32,
        _scp1853_heavy_immune: bool,
        extra: MobilityModifiers,
    ) -> MobilityModifiers {
        // Weight/length/ADS movement & stamina penalty curves implemented in Wave 2 Slice 3 (`author-audio-penalty`).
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
