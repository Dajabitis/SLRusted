//! 3-X Molecular Disruptor (`ParticleDisruptor`, `DisruptorActionModule`, `DisruptorHitregModule`,
//! `DisruptorModeSelector`, `DisruptorAdsModule`, `MagazineModule` internal energy).
//!
//! Wave 2 owner: Slice 6 (`author-disruptor`).

use mirror_proto::{NetworkReader, NetworkWriter, ReadError};

use crate::hume_shield::HumeProvider;
use crate::motor::MobilityModifiers;

use super::attachments::{AttachmentTable, param};
use super::audio_penalty;
use super::inaccuracy;
use super::types::{AddReason, AmmoBank, DropAction, Effect, OwnerContext, RawFirearm, To};

#[derive(Clone, Debug, Default)]
pub struct Template {
    pub action: u8,
    pub reloader: u8,
    pub ammo_type: i32,
    pub damage: f32,
    pub penetration: f32,
    pub full_damage_distance: f32,
    pub falloff_distance: f32,
    pub inaccuracy: f32,
    magazine: u8,
    capacity: i32,
}

impl Template {
    pub(crate) fn parse(
        _item_type: i32,
        raw: &RawFirearm,
        _item_fields: &serde_json::Value,
    ) -> Option<Self> {
        let fields = raw.aim_template_fields(
            ".DisruptorActionModule",
            None,
            ".MagazineModule",
            ".DisruptorHitregModule",
        )?;
        let magazine = raw.subcomponent_index(".MagazineModule")?;
        Some(Self {
            action: fields.action,
            reloader: fields.reloader,
            ammo_type: fields.ammo_type,
            damage: fields.damage,
            penetration: fields.penetration,
            full_damage_distance: fields.full_damage_distance,
            falloff_distance: fields.falloff_distance,
            inaccuracy: fields.inaccuracy,
            magazine: u8::try_from(magazine).ok()?,
            capacity: i32::try_from(
                raw.subcomponents[magazine].fields["_defaultCapacity"].as_i64()?,
            )
            .ok()?,
        })
    }

    pub fn ammo_max(&self, table: &AttachmentTable, code: u32) -> i32 {
        self.capacity + table.value(code, param::MAGAZINE_CAPACITY_MODIFIER, 0) as i32
    }
}

#[derive(Clone, Debug, Default)]
pub struct State {
    /// `MagazineModule.SyncData`: zero for absent, otherwise one plus remaining charges.
    magazine: i32,
}

impl State {
    #[allow(clippy::too_many_arguments)]
    pub fn new_added(
        tmpl: &Template,
        table: &AttachmentTable,
        serial: u16,
        _item_type: i32,
        code: u32,
        reason: AddReason,
        _bank: &mut dyn AmmoBank,
        out: &mut Vec<Effect>,
    ) -> Self {
        let mut state = Self::default();
        if matches!(
            reason,
            AddReason::MapPickup | AddReason::AdminCommand | AddReason::Scp914
        ) {
            state.on_scp914_recharge(tmpl, table, serial, code, out);
        }
        state
    }

    pub fn magazine_ammo(&self) -> i32 {
        (self.magazine - 1).max(0)
    }

    pub fn chambered(&self) -> i32 {
        0
    }

    pub fn cocked(&self) -> bool {
        false
    }

    pub fn busy(&self) -> bool {
        false
    }

    pub fn allow_holster(&self, _tmpl: &Template) -> bool {
        true
    }

    pub fn on_before_drop(&self, _tmpl: &Template) -> DropAction {
        DropAction::SpawnPickup
    }

    pub fn extra_mobility(&self, _tmpl: &Template) -> MobilityModifiers {
        MobilityModifiers::default()
    }

    pub fn hume_provider(&self, _tmpl: &Template) -> Option<HumeProvider> {
        None
    }

    pub fn resync(&self, tmpl: &Template, serial: u16, out: &mut Vec<Effect>) {
        let mut w = NetworkWriter::new();
        w.write_u8(tmpl.magazine)
            .write_u16(serial)
            .write_i32(self.magazine);
        out.push(Effect::Rpc {
            to: To::All,
            payload: w.into_bytes(),
        });
    }

    pub fn new_player_sync_batch(
        tmpl: &Template,
        item_type: i32,
        list: &[(u16, &Self)],
        out: &mut Vec<(u16, i32, Vec<u8>)>,
    ) {
        let mut w = NetworkWriter::new();
        w.write_u8(tmpl.magazine);
        for &(serial, state) in list {
            w.write_u16(serial).write_i32(state.magazine);
        }
        out.push((0, item_type, w.into_bytes()));
    }

    #[allow(clippy::too_many_arguments)]
    pub fn on_equipped(
        &mut self,
        _tmpl: &Template,
        _table: &AttachmentTable,
        _serial: u16,
        _code: u32,
        _scp1853: u8,
        _now: f64,
        _out: &mut Vec<Effect>,
    ) {
    }

    pub fn on_holstered(&mut self, _tmpl: &Template, _serial: u16, _out: &mut Vec<Effect>) {}

    #[allow(clippy::too_many_arguments)]
    pub fn on_code_changed(
        &mut self,
        _tmpl: &Template,
        _table: &AttachmentTable,
        _serial: u16,
        _old_code: u32,
        _new_code: u32,
        _bank: &mut dyn AmmoBank,
        _out: &mut Vec<Effect>,
    ) {
    }

    #[allow(clippy::too_many_arguments)]
    pub fn on_command(
        &mut self,
        _tmpl: &Template,
        _table: &AttachmentTable,
        _inacc_tmpl: &inaccuracy::Template,
        _inacc_state: &mut inaccuracy::State,
        _audio_tmpl: &audio_penalty::Template,
        _audio_state: &mut audio_penalty::State,
        _serial: u16,
        _item_type: i32,
        _code: u32,
        _sync_id: u8,
        _r: &mut NetworkReader,
        _bank: &mut dyn AmmoBank,
        _ctx: &OwnerContext,
        _now: f64,
        _out: &mut Vec<Effect>,
    ) -> Result<bool, ReadError> {
        Ok(false)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn equip_update(
        &mut self,
        _tmpl: &Template,
        _table: &AttachmentTable,
        _inacc_tmpl: &inaccuracy::Template,
        _inacc_state: &mut inaccuracy::State,
        _audio_tmpl: &audio_penalty::Template,
        _audio_state: &mut audio_penalty::State,
        _serial: u16,
        _item_type: i32,
        _code: u32,
        _bank: &mut dyn AmmoBank,
        _ctx: &OwnerContext,
        _now: f64,
        _out: &mut Vec<Effect>,
    ) {
    }

    #[allow(clippy::too_many_arguments)]
    pub fn always_update(
        &mut self,
        _tmpl: &Template,
        _table: &AttachmentTable,
        _serial: u16,
        _item_type: i32,
        _code: u32,
        _equipped: bool,
        _ctx: &OwnerContext,
        _dt: f32,
        _now: f64,
        _out: &mut Vec<Effect>,
    ) {
    }

    pub fn on_scp914_recharge(
        &mut self,
        tmpl: &Template,
        table: &AttachmentTable,
        serial: u16,
        code: u32,
        out: &mut Vec<Effect>,
    ) {
        self.magazine = tmpl.ammo_max(table, code) + 1;
        self.resync(tmpl, serial, out);
    }
}
