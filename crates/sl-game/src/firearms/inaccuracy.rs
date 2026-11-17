//! Firearm ADS (`LinearAdsModule`, `DisruptorAdsModule`) and inaccuracy aggregation
//! (`BulletInaccuracy`, `Hip`/`Ads` inaccuracy, `MovementInaccuracyModule`,
//! `SubsequentShotsInaccuracyModule`).
//!
//! Wave 2 owner: Slice 2 (`author-inaccuracy`).

use mirror_proto::{NetworkReader, ReadError};

use super::attachments::{AttachmentTable, param};
use super::types::{Effect, OwnerContext, RawFirearm};

#[derive(Clone, Debug, Default)]
pub struct Template {
    pub ads_sync_id: Option<u8>,
}

impl Template {
    pub(crate) fn parse(raw: &RawFirearm) -> Self {
        let ads_sync_id = raw
            .subcomponent_index(".LinearAdsModule")
            .or_else(|| raw.subcomponent_index(".DisruptorAdsModule"))
            .map(|i| i as u8);
        Self { ads_sync_id }
    }
}

#[derive(Clone, Debug, Default)]
pub struct State {
    ads_target: bool,
    ads_amount: f32,
}

impl State {
    pub fn ads_amount(&self) -> f32 {
        self.ads_amount
    }

    pub fn ads_target(&self) -> bool {
        self.ads_target
    }

    pub fn on_equipped(&mut self, _tmpl: &Template, _out: &mut Vec<Effect>) {
        self.ads_target = false;
        self.ads_amount = 0.0;
    }

    pub fn on_holstered(&mut self, _tmpl: &Template, _serial: u16, _out: &mut Vec<Effect>) {
        self.ads_target = false;
        self.ads_amount = 0.0;
    }

    #[allow(clippy::too_many_arguments)]
    pub fn on_command(
        &mut self,
        tmpl: &Template,
        _table: &AttachmentTable,
        _code: u32,
        _scp1853: u8,
        sync_id: u8,
        _r: &mut NetworkReader,
        _out: &mut Vec<Effect>,
    ) -> Result<bool, ReadError> {
        if tmpl.ads_sync_id == Some(sync_id) {
            // Full ADS state machine & spectator resync implemented in Wave 2 Slice 2 (`author-inaccuracy`).
            return Ok(true);
        }
        Ok(false)
    }

    pub fn equip_update(
        &mut self,
        _tmpl: &Template,
        _table: &AttachmentTable,
        _code: u32,
        _scp1853: u8,
        _dt: f32,
    ) {
    }

    pub fn on_shot_fired(&mut self, _tmpl: &Template) {}

    pub fn effective_inaccuracy(
        &self,
        _tmpl: &Template,
        base_bullet_inaccuracy: f32,
        table: &AttachmentTable,
        code: u32,
        scp1853: u8,
        _ctx: &OwnerContext,
    ) -> f32 {
        base_bullet_inaccuracy * table.value(code, param::BULLET_INACCURACY_MULTIPLIER, scp1853)
    }

    pub fn new_player_sync(
        &self,
        _tmpl: &Template,
        _serial: u16,
        _item_type: i32,
        _out: &mut Vec<(u16, i32, Vec<u8>)>,
    ) {
    }
}
