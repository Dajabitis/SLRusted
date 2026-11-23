//! SCP-127 "The Living Gun" (`GunSCP127`, `Scp127MagazineModule`, `Scp127TierManagerModule`,
//! `Scp127HumeModule`, `Scp127VoiceModule`, `CustomReasonFirearmDamageHandler`).
//!
//! Wave 2 owner: Slice 7 (`author-scp127`).

use mirror_proto::{NetworkReader, ReadError};

use crate::hume_shield::HumeProvider;
use crate::motor::MobilityModifiers;

use super::attachments::AttachmentTable;
use super::audio_penalty;
use super::inaccuracy;
use super::types::{AddReason, AmmoBank, DropAction, Effect, OwnerContext, RawFirearm};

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
}

impl Template {
    pub(crate) fn parse(
        _item_type: i32,
        raw: &RawFirearm,
        _item_fields: &serde_json::Value,
    ) -> Option<Self> {
        let action = raw.subcomponent_index(".Scp127ActionModule")?;
        let reloader = raw.subcomponent_index(".AnimationTriggerReloaderModule")?;
        let magazine = raw.subcomponent_index(".Scp127MagazineModule")?;
        let hitreg = raw.subcomponent_index(".Scp127Hitscan")?;
        let m = &raw.subcomponents[magazine].fields;
        let h = &raw.subcomponents[hitreg].fields;
        Some(Self {
            action: action as u8,
            reloader: reloader as u8,
            ammo_type: m["_ammoType"].as_i64().unwrap_or(-1) as i32,
            damage: super::types::float(super::types::field(h, "BaseDamage"))?,
            penetration: super::types::float(super::types::field(h, "BasePenetration"))?,
            full_damage_distance: super::types::float(super::types::field(
                h,
                "FullDamageDistance",
            ))?,
            falloff_distance: super::types::float(super::types::field(h, "DamageFalloffDistance"))?,
            inaccuracy: super::types::float(super::types::field(h, "BaseBulletInaccuracy"))?,
        })
    }

    pub fn ammo_max(&self, _table: &AttachmentTable, _code: u32) -> i32 {
        0
    }
}

#[derive(Clone, Debug, Default)]
pub struct State;

impl State {
    #[allow(clippy::too_many_arguments)]
    pub fn new_added(
        _tmpl: &Template,
        _table: &AttachmentTable,
        _serial: u16,
        _item_type: i32,
        _code: u32,
        _reason: AddReason,
        _bank: &mut dyn AmmoBank,
        _out: &mut Vec<Effect>,
    ) -> Self {
        Self
    }

    pub fn magazine_ammo(&self) -> i32 {
        0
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

    pub fn resync(&self, _tmpl: &Template, _serial: u16, _out: &mut Vec<Effect>) {}

    pub fn new_player_sync_batch(
        _tmpl: &Template,
        _item_type: i32,
        _list: &[(u16, &Self)],
        _out: &mut Vec<(u16, i32, Vec<u8>)>,
    ) {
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

    pub fn on_owner_dying(
        &mut self,
        _tmpl: &Template,
        _serial: u16,
        _ctx: &OwnerContext,
        _now: f64,
        _out: &mut Vec<Effect>,
    ) {
    }

    #[allow(clippy::too_many_arguments)]
    pub fn on_target_damaged(
        &mut self,
        _tmpl: &Template,
        _serial: u16,
        _attacker: &OwnerContext,
        _victim_role: i8,
        _health_dealt: f32,
        _hume_dealt: f32,
        _now: f64,
        _out: &mut Vec<Effect>,
    ) {
    }

    #[allow(clippy::too_many_arguments)]
    pub fn on_target_killed(
        &mut self,
        _tmpl: &Template,
        _serial: u16,
        _killer: &OwnerContext,
        _victim_role: i8,
        _now: f64,
        _out: &mut Vec<Effect>,
    ) {
    }
}
