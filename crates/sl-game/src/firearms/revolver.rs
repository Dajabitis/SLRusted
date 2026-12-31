//! `.44` Revolver (`DoubleActionModule`, `CylinderAmmoModule`, `RevolverClipReloaderModule`,
//! `AttachmentDependentHitreg`, `RevolverRouletteModule`).
//!
//! The cylinder holds per-chamber states (`CylinderAmmoModule.ChamberState`); a double-action
//! trigger pull rotates it and fires chamber 0, a cocked hammer fires without rotating.
//! Reloads move reserve rounds through a speedloader clip (`ServerWithholdAmmo` /
//! `InsertAmmoFromClip` animation events), so a canceled reload refunds the withheld rounds.

use mirror_proto::{NetworkReader, NetworkWriter, ReadError};

use crate::hume_shield::HumeProvider;
use crate::motor::MobilityModifiers;

use super::animator::{DrawInputs, Job, JobKind, Op, RateParameter, Sequence, TriggeredSequences};
use super::attachments::{AttachmentTable, param};
use super::audio::AudioTemplate;
use super::audio_penalty;
use super::buckshot::{Pattern, ShotSpec};
use super::inaccuracy;
use super::types::{
    AddReason, AmmoBank, Backtrack, DropAction, Effect, OwnerContext, RawFirearm, Shot, ShotKind,
    To, field, float, sub,
};

/// `DoubleActionModule.MessageType`.
pub(crate) mod msg {
    pub const RPC_NEW_PLAYER_RESYNC: u8 = 0;
    pub const RPC_SET_COCKED_TRUE: u8 = 1;
    pub const RPC_SET_COCKED_FALSE: u8 = 2;
    pub const RPC_FIRE: u8 = 3;
    pub const RPC_DRY_FIRE: u8 = 4;
    pub const CMD_SHOOT: u8 = 6;
    pub const START_PULLING: u8 = 7;
    pub const START_COCKING: u8 = 8;
}

/// `AnimatorReloaderModuleBase.ReloaderMessageHeader`.
mod reloader {
    pub const RELOAD: u8 = 0;
    pub const UNLOAD: u8 = 1;
    pub const STOP: u8 = 2;
    pub const REQUEST_REJECTED: u8 = 3;
    pub const CUSTOM: u8 = 4;
}

/// `CylinderAmmoModule.ChamberState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Chamber {
    #[default]
    Empty = 0,
    Live = 1,
    Discharged = 2,
}

/// One `AttachmentDependentHitreg` target: the primary `SingleBulletHitscan` or the
/// buckshot override enabled by an attachment (`UniqueComponentId`).
#[derive(Clone, Debug)]
pub(crate) struct HitregParams {
    pub(super) damage: f32,
    pub(super) penetration: f32,
    full_damage_distance: f32,
    falloff_distance: f32,
    pub(super) inaccuracy: f32,
    buckshot: Option<Pattern>,
}

impl HitregParams {
    fn parse(fields: &serde_json::Value) -> Option<Self> {
        Some(Self {
            damage: float(field(fields, "BaseDamage"))?,
            penetration: float(field(fields, "BasePenetration"))?,
            full_damage_distance: float(field(fields, "FullDamageDistance"))?,
            falloff_distance: float(field(fields, "DamageFalloffDistance"))?,
            inaccuracy: float(field(fields, "BaseBulletInaccuracy"))?,
            buckshot: Pattern::parse(field(fields, "BasePattern")),
        })
    }
}

#[derive(Clone, Debug)]
pub struct Template {
    pub action: u8,
    pub reloader: u8,
    pub roulette: u8,
    pub cylinder: u8,
    pub ammo_type: i32,
    pub damage: f32,
    pub penetration: f32,
    pub full_damage_distance: f32,
    pub falloff_distance: f32,
    pub inaccuracy: f32,
    /// `DoubleActionModule._baseDoubleActionTime`.
    double_action_time: f32,
    /// `DoubleActionModule._basePostShotCooldown`.
    post_shot_cooldown: f32,
    capacity: i32,
    insertion_offset: i32,
    randomize: bool,
    primary: HitregParams,
    /// (`attachment UniqueComponentId`, buckshot hitreg) overrides.
    overrides: Vec<(i64, HitregParams)>,
    /// Authored reload variants and default sequences for incomplete older extracts.
    reload_selector: TriggeredSequences,
    unload_selector: TriggeredSequences,
    magazine_clutter: Vec<(u8, bool)>,
    reload_full: Sequence,
    reload_empty: Sequence,
    unload: Sequence,
    cock: Sequence,
    decock: Sequence,
    spin: Sequence,
    audio: Option<AudioTemplate>,
    /// Registered gunshot indices (`_fireClips`), indexed by `ShotClipIdOverride`.
    fire_clips: Vec<u8>,
    dry_fire_clip: Option<u8>,
    /// `DoubleActionModule` quiet clips: the double-action pull, cocking and decocking.
    double_action_clip: Option<u8>,
    cocking_clip: Option<u8>,
    decocking_clip: Option<u8>,
}

impl Template {
    pub(crate) fn parse(
        _item_type: i32,
        raw: &RawFirearm,
        _item_fields: &serde_json::Value,
    ) -> Option<Self> {
        let action = raw.subcomponent_index(".DoubleActionModule")?;
        let reloader = raw.subcomponent_index(".RevolverClipReloaderModule")?;
        let roulette = raw.subcomponent_index(".RevolverRouletteModule")?;
        let cylinder = raw.subcomponent_index(".CylinderAmmoModule")?;
        let dependent = raw.subcomponent_index(".AttachmentDependentHitreg")?;
        let a = &raw.subcomponents[action].fields;
        let c = &raw.subcomponents[cylinder].fields;
        let d = &raw.subcomponents[dependent].fields;
        let primary_index = d["_primaryHitreg"]["index"].as_u64()? as usize;
        let primary = HitregParams::parse(&raw.subcomponents[primary_index].fields)?;
        let overrides = d["_overrideHitregs"]
            .as_array()?
            .iter()
            .filter_map(|o| {
                let id = o["_attachment"]["id"].as_i64()?;
                let index = o["_module"]["index"].as_u64()? as usize;
                Some((id, HitregParams::parse(&raw.subcomponents[index].fields)?))
            })
            .collect();
        // `DoubleActionModule.OnInit` registration order: dry fire, double action, cocking,
        // decocking, then the fire clips.
        let mut action_clips: Vec<&serde_json::Value> = Vec::new();
        for name in [
            "_dryFireClip",
            "_doubleActionClip",
            "_cockingClip",
            "_decockingClip",
        ] {
            if a[name].is_object() {
                action_clips.push(&a[name]);
            }
        }
        if let Some(fires) = a["_fireClips"].as_array() {
            for clip in fires {
                action_clips.push(clip);
            }
        }
        let audio = AudioTemplate::parse(raw, &action_clips, Vec::new());
        let clip_index = |v: &serde_json::Value| {
            audio
                .as_ref()
                .and_then(|t| t.by_path.get(&v["path_id"].as_i64()?).copied())
        };
        let fire_clips = a["_fireClips"]
            .as_array()
            .map(|clips| clips.iter().filter_map(clip_index).collect())
            .unwrap_or_default();
        let dry_fire_clip = clip_index(&a["_dryFireClip"]);
        let double_action_clip = clip_index(&a["_doubleActionClip"]);
        let cocking_clip = clip_index(&a["_cockingClip"]);
        let decocking_clip = clip_index(&a["_decockingClip"]);
        let magazine_clutter: Vec<_> = raw
            .subcomponents
            .iter()
            .enumerate()
            .filter_map(|(index, module)| {
                if !module.script.ends_with(".ClutterDroppingModule") {
                    return None;
                }
                let id = u8::try_from(index).ok()?;
                let requires_empty =
                    module.fields["server_magazine_drop"]["requires_empty"].as_bool()?;
                Some((id, requires_empty))
            })
            .collect();
        let reload_selector = TriggeredSequences::parse(raw, "Reload", &magazine_clutter);
        let unload_selector = TriggeredSequences::parse(raw, "Unload", &magazine_clutter);
        let defaults = |unloaded: bool| {
            move |name: &str| match name {
                "IsUnloaded" => Some(f32::from(u8::from(unloaded))),
                "StockId" | "RoleId" | "Random" => Some(0.0),
                _ => None,
            }
        };
        let reload_full = reload_selector.select(defaults(false))?.clone();
        let reload_empty = reload_selector
            .select(defaults(true))
            .cloned()
            .unwrap_or_else(|| reload_full.clone());
        let unload = unload_selector.select(defaults(false))?.clone();
        let cock = super::animator::named_sequence(raw, "Cock_")?;
        let mut decock = super::animator::named_sequence(raw, "DeCock")?;
        // Completion is the authored callback, not the end of the residual animation clip.
        if let Some(index) = decock
            .events
            .iter()
            .position(|(_, op)| *op == Op::EndDecock)
        {
            decock.length = decock.events[index].0;
            decock.events.truncate(index);
        }
        let spin = super::animator::named_sequence(raw, "Roulette")?;
        Some(Self {
            action: action as u8,
            reloader: reloader as u8,
            roulette: roulette as u8,
            cylinder: cylinder as u8,
            ammo_type: field(c, "AmmoType").as_i64()? as i32,
            damage: primary.damage,
            penetration: primary.penetration,
            full_damage_distance: primary.full_damage_distance,
            falloff_distance: primary.falloff_distance,
            inaccuracy: primary.inaccuracy,
            double_action_time: float(&a["_baseDoubleActionTime"]).unwrap_or(0.08),
            post_shot_cooldown: float(&a["_basePostShotCooldown"]).unwrap_or(0.28),
            capacity: c["_defaultCapacity"].as_i64()? as i32,
            insertion_offset: c["_ammoInsertionOffset"].as_i64().unwrap_or(0) as i32,
            randomize: raw.subcomponents[reloader].fields["_randomize"]
                .as_i64()
                .unwrap_or(0)
                != 0,
            primary,
            overrides,
            reload_selector,
            unload_selector,
            magazine_clutter,
            reload_full,
            reload_empty,
            unload,
            cock,
            decock,
            spin,
            audio,
            fire_clips,
            dry_fire_clip,
            double_action_clip,
            cocking_clip,
            decocking_clip,
        })
    }

    pub fn ammo_max(&self, table: &AttachmentTable, code: u32) -> i32 {
        self.capacity + table.value(code, param::MAGAZINE_CAPACITY_MODIFIER, 0) as i32
    }

    /// The active hitreg for an attachment code (`AttachmentDependentHitreg.TargetModule`).
    pub(super) fn hitreg(&self, table: &AttachmentTable, code: u32) -> &HitregParams {
        for (id, params) in &self.overrides {
            let enabled = table
                .attachments
                .iter()
                .take(32)
                .enumerate()
                .any(|(i, a)| a.id == *id && code & (1 << i) != 0);
            if enabled {
                return params;
            }
        }
        &self.primary
    }

    fn double_action_time(&self, table: &AttachmentTable, code: u32, ctx: &OwnerContext) -> f32 {
        self.double_action_time
            / table
                .value(
                    code,
                    param::DOUBLE_ACTION_SPEED_MULTIPLIER,
                    ctx.scp1853_intensity,
                )
                .max(0.05)
    }

    fn time_between_shots(&self, table: &AttachmentTable, code: u32, ctx: &OwnerContext) -> f32 {
        self.post_shot_cooldown
            / table
                .value(code, param::FIRE_RATE_MULTIPLIER, ctx.scp1853_intensity)
                .max(0.05)
    }

    /// `CylinderAmmoModule.ServerWriteChambers`: two bits per chamber, trailing empties cut.
    fn write_chambers(w: &mut NetworkWriter, chambers: &[Chamber]) {
        let last = chambers
            .iter()
            .rposition(|c| *c != Chamber::Empty)
            .map_or(0, |i| i + 1);
        let mut byte = 0u8;
        for (i, chamber) in chambers.iter().take(last).enumerate() {
            byte |= (*chamber as u8) << ((i % 4) * 2);
            if i % 4 == 3 {
                w.write_u8(byte);
                byte = 0;
            }
        }
        if byte != 0 {
            w.write_u8(byte);
        }
    }

    /// `CylinderAmmoModule.ServerResync`: an instance RPC. The AutosyncMessage envelope
    /// carries the serial, and the client only reads a serial from the payload when the
    /// envelope's is zero, so the body is the packed chambers alone.
    fn chambers_sync(&self, chambers: &[Chamber]) -> Effect {
        let mut w = NetworkWriter::new();
        w.write_u8(self.cylinder);
        Self::write_chambers(&mut w, chambers);
        Effect::Rpc {
            to: To::All,
            payload: w.into_bytes(),
        }
    }

    /// `CylinderAmmoModule.ServerOnPlayerConnected`: one serial-0 message per serial,
    /// `[sync id][serial][chambers]`.
    fn chambers_new_player(&self, serial: u16, chambers: &[Chamber]) -> Vec<u8> {
        let mut w = NetworkWriter::new();
        w.write_u8(self.cylinder).write_u16(serial);
        Self::write_chambers(&mut w, chambers);
        w.into_bytes()
    }

    fn cocked_rpc(&self, cocked: bool) -> Effect {
        let mut w = NetworkWriter::new();
        sub(
            &mut w,
            self.action,
            if cocked {
                msg::RPC_SET_COCKED_TRUE
            } else {
                msg::RPC_SET_COCKED_FALSE
            },
        );
        Effect::Rpc {
            to: To::All,
            payload: w.into_bytes(),
        }
    }

    fn reloader_rpc(&self, header: u8, to: To) -> Effect {
        let mut w = NetworkWriter::new();
        sub(&mut w, self.reloader, header);
        Effect::Rpc {
            to,
            payload: w.into_bytes(),
        }
    }

    fn start_reloader_rpc(&self, header: u8, random: u8) -> Effect {
        let mut payload = vec![self.reloader, header];
        if self.randomize {
            payload.push(random);
        }
        Effect::Rpc {
            to: To::All,
            payload,
        }
    }

    fn withheld_rpc(&self, withheld: i32) -> Effect {
        let mut w = NetworkWriter::new();
        sub(&mut w, self.reloader, reloader::CUSTOM);
        w.write_u8(withheld.clamp(0, 255) as u8);
        Effect::Rpc {
            to: To::All,
            payload: w.into_bytes(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct State {
    chambers: Vec<Chamber>,
    cocked: bool,
    /// `DoubleActionModule._serverPullTokenUsed`.
    pull_token_used: bool,
    /// `FullAutoRateLimiter _serverShotCooldown`.
    cooldown: f32,
    /// `RevolverClipReloaderModule._serverWithheld`.
    withheld: i32,
    job: Option<Job>,
    /// The job the decock animation chains into (`_afterDecockTrigger`).
    after_decock: Option<JobKind>,
    /// Same AnimatorReloaderModuleBase random byte as the owner's / observers' Start RPC.
    reload_random: u8,
    last_update: Option<f64>,
}

impl State {
    #[allow(clippy::too_many_arguments)]
    pub fn new_added(
        tmpl: &Template,
        table: &AttachmentTable,
        _serial: u16,
        _item_type: i32,
        code: u32,
        reason: AddReason,
        bank: &mut dyn AmmoBank,
        out: &mut Vec<Effect>,
    ) -> Self {
        let max = tmpl.ammo_max(table, code).max(0) as usize;
        let mut s = Self {
            chambers: vec![Chamber::Empty; max],
            ..Self::default()
        };
        match reason {
            AddReason::AdminCommand | AddReason::Scp2536 => s.modify_ammo(tmpl, i32::MAX),
            AddReason::MapPickup => {
                // `ServerProcessMapgenDistribution`: every chamber comes live.
                s.chambers.fill(Chamber::Live);
            }
            AddReason::StartingItem => {
                s.modify_ammo(tmpl, i32::MAX);
                bank.add_ammo(tmpl.ammo_type, -s.ammo_stored());
                out.push(Effect::AmmoChanged);
            }
            AddReason::Scp914 => {}
        }
        out.push(tmpl.chambers_sync(&s.chambers));
        s
    }

    fn ammo_stored(&self) -> i32 {
        self.chambers
            .iter()
            .filter(|c| **c == Chamber::Live)
            .count() as i32
    }

    /// Live rounds, for the HUD and SCP-914 snapshots.
    pub fn magazine_ammo(&self) -> i32 {
        self.ammo_stored()
    }

    /// Whether chamber 0 holds a live round (`IsLoaded`'s display input).
    pub fn chambered(&self) -> i32 {
        i32::from(self.chambers.first() == Some(&Chamber::Live))
    }

    pub fn cocked(&self) -> bool {
        self.cocked
    }

    /// `DoubleActionModule.IsBusy`: `OnCooldown || IsCocking || TriggerPull.IsPulling`. The
    /// pull is client-side, so the server sees the cooldown and every action job — the
    /// cocking and decocking animations set `_cockingBusy`.
    pub fn busy(&self) -> bool {
        self.job.is_some() || self.cooldown > 0.0
    }

    /// `LinearAdsModule.AllowAds`: a cocking animation and the shot cooldown do not block
    /// aiming (the action module is neither an `IAdsPreventerModule` nor a reloader); only
    /// the reload/unload/spin jobs do — the reloader's `IsReloadingOrUnloading` and the
    /// roulette's `_busy`.
    pub fn ads_blocking(&self) -> bool {
        self.job.as_ref().is_some_and(|j| j.kind != JobKind::Cock)
    }

    /// (`IsReloading`, `IsUnloading`).
    pub fn reload_state(&self) -> (bool, bool) {
        let kind = self.active_reload();
        (kind == Some(JobKind::Reload), kind == Some(JobKind::Unload))
    }

    /// `CylinderAmmoModule.ServerModifyAmmo` up to `ammo`.
    pub(super) fn set_stored_ammo(&mut self, tmpl: &Template, ammo: i32, out: &mut Vec<Effect>) {
        self.modify_ammo(tmpl, ammo - self.ammo_stored());
        out.push(tmpl.chambers_sync(&self.chambers));
    }

    fn active_reload(&self) -> Option<JobKind> {
        // The vanilla reloader sets IsReloading / IsUnloading before DecockAndPlayAnim.
        self.job
            .as_ref()
            .map(|job| job.kind)
            .filter(|kind| matches!(kind, JobKind::Reload | JobKind::Unload))
            .or_else(|| {
                self.after_decock
                    .filter(|kind| matches!(kind, JobKind::Reload | JobKind::Unload))
            })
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

    /// `CylinderAmmoModule.ModifyAmmo`: fill (or empty) chambers from `_ammoInsertionOffset`.
    fn modify_ammo(&mut self, tmpl: &Template, mut amt: i32) {
        let len = self.chambers.len();
        if len == 0 {
            return;
        }
        for i in 0..len {
            if amt == 0 {
                break;
            }
            let idx = (i as i32 + tmpl.insertion_offset).rem_euclid(len as i32) as usize;
            let live = self.chambers[idx] == Chamber::Live;
            if amt > 0 && !live {
                self.chambers[idx] = Chamber::Live;
                amt -= 1;
            }
            if amt < 0 && live {
                self.chambers[idx] = Chamber::Empty;
                amt += 1;
            }
        }
    }

    /// `CylinderAmmoModule.RotateCylinder`.
    fn rotate(&mut self, rotations: i32) {
        let len = self.chambers.len();
        if len == 0 {
            return;
        }
        let r = rotations.rem_euclid(len as i32) as usize;
        if r != 0 {
            self.chambers.rotate_left(r);
        }
    }

    pub fn resync(&self, tmpl: &Template, _serial: u16, out: &mut Vec<Effect>) {
        out.push(tmpl.chambers_sync(&self.chambers));
        out.push(tmpl.cocked_rpc(self.cocked));
        if self.withheld > 0 {
            out.push(tmpl.withheld_rpc(self.withheld));
        }
    }

    pub fn new_player_sync_batch(
        tmpl: &Template,
        item_type: i32,
        list: &[(u16, &Self)],
        out: &mut Vec<(u16, i32, Vec<u8>)>,
    ) {
        // `CylinderAmmoModule.ServerOnPlayerConnected`: one message per serial.
        for (serial, s) in list {
            out.push((0, item_type, tmpl.chambers_new_player(*serial, &s.chambers)));
        }
        // `DoubleActionModule.ServerOnPlayerConnected`: the cocked serials.
        let mut w = NetworkWriter::new();
        sub(&mut w, tmpl.action, msg::RPC_NEW_PLAYER_RESYNC);
        for (serial, s) in list {
            if s.cocked {
                w.write_u16(*serial);
            }
        }
        out.push((0, item_type, w.into_bytes()));
    }

    #[allow(clippy::too_many_arguments)]
    pub fn on_equipped(
        &mut self,
        tmpl: &Template,
        _table: &AttachmentTable,
        _serial: u16,
        _code: u32,
        _scp1853: u8,
        now: f64,
        out: &mut Vec<Effect>,
    ) {
        self.last_update = Some(now);
        out.push(tmpl.cocked_rpc(self.cocked));
        out.push(tmpl.chambers_sync(&self.chambers));
    }

    pub fn on_holstered(&mut self, tmpl: &Template, _serial: u16, out: &mut Vec<Effect>) {
        // `DoubleActionModule.OnHolstered` + `RevolverClipReloaderModule.OnHolstered`:
        // the pull token resets; a running reload stops. The withheld-round refund goes
        // through `refund_withheld` (the caller owns the reserve).
        self.pull_token_used = false;
        if let Some(kind) = self.active_reload() {
            out.push(Effect::ReloadPhase {
                phase: 2,
                unloading: kind == JobKind::Unload,
            });
            out.push(tmpl.reloader_rpc(reloader::STOP, To::All));
        }
        self.job = None;
        self.after_decock = None;
    }

    /// `ServerResetWithheldAmmo` on holster/drop: clip rounds go back to the reserve.
    pub fn refund_withheld(
        &mut self,
        tmpl: &Template,
        bank: &mut dyn AmmoBank,
        out: &mut Vec<Effect>,
    ) {
        if self.withheld > 0 {
            bank.add_ammo(tmpl.ammo_type, self.withheld);
            self.withheld = 0;
            out.push(Effect::AmmoChanged);
            out.push(tmpl.withheld_rpc(0));
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn on_code_changed(
        &mut self,
        tmpl: &Template,
        table: &AttachmentTable,
        _serial: u16,
        _old_code: u32,
        new_code: u32,
        bank: &mut dyn AmmoBank,
        out: &mut Vec<Effect>,
    ) {
        // `CylinderAmmoModule.OnAttachmentsApplied`: on a capacity change every chamber is
        // emptied, live rounds beyond the new capacity are refunded, the rest re-inserted.
        let new_max = tmpl.ammo_max(table, new_code).max(0) as usize;
        if new_max == self.chambers.len() {
            return;
        }
        let live = self.ammo_stored();
        self.chambers.clear();
        self.chambers.resize(new_max, Chamber::Empty);
        let refund = live - new_max as i32;
        if refund > 0 {
            bank.add_ammo(tmpl.ammo_type, refund);
            out.push(Effect::AmmoChanged);
        }
        self.modify_ammo(tmpl, live);
        out.push(tmpl.chambers_sync(&self.chambers));
    }

    #[allow(clippy::too_many_arguments)]
    pub fn on_command(
        &mut self,
        tmpl: &Template,
        table: &AttachmentTable,
        inacc_tmpl: &inaccuracy::Template,
        inacc_state: &mut inaccuracy::State,
        _audio_tmpl: &audio_penalty::Template,
        _audio_state: &mut audio_penalty::State,
        serial: u16,
        item_type: i32,
        code: u32,
        sync_id: u8,
        r: &mut NetworkReader,
        bank: &mut dyn AmmoBank,
        ctx: &OwnerContext,
        now: f64,
        out: &mut Vec<Effect>,
    ) -> Result<bool, ReadError> {
        if sync_id == tmpl.action {
            let header = r.read_u8()?;
            match header {
                msg::START_COCKING => {
                    if r.remaining() != 0 {
                        return Err(ReadError::InvalidData("trailing cocking command"));
                    }
                    // `!AnyModuleBusy(this) && !Cocked && !_cockingBusy`: other modules'
                    // busy states and the cocking animation itself, but not this module's
                    // shot cooldown (`AnyModuleBusy` excludes the sender module).
                    if self.job.is_none() && !self.cocked {
                        let mut w = NetworkWriter::new();
                        sub(&mut w, tmpl.action, msg::START_COCKING);
                        out.push(Effect::Rpc {
                            to: To::All,
                            payload: w.into_bytes(),
                        });
                        // `TriggerCocking`: the quiet cocking click for nearby players.
                        if let (Some(audio), Some(index)) = (&tmpl.audio, tmpl.cocking_clip) {
                            out.push(audio.clip(index, true, 1.0));
                        }
                        self.start_job(tmpl, table, code, ctx, JobKind::Cock, now);
                    }
                }
                msg::START_PULLING => {
                    if r.remaining() != 0 {
                        return Err(ReadError::InvalidData("trailing pulling command"));
                    }
                    if !self.pull_token_used {
                        self.pull_token_used = true;
                        // `PlayQuiet(_doubleActionClip)`: the trigger ratchet.
                        if let (Some(audio), Some(index)) = (&tmpl.audio, tmpl.double_action_clip) {
                            out.push(audio.clip(index, true, 1.0));
                        }
                        let target = now + f64::from(tmpl.double_action_time(table, code, ctx));
                        let mut w = NetworkWriter::new();
                        sub(&mut w, tmpl.action, msg::START_PULLING);
                        w.write_f64(target);
                        out.push(Effect::Rpc {
                            to: To::All,
                            payload: w.into_bytes(),
                        });
                    }
                }
                msg::CMD_SHOOT => {
                    let backtrack = Backtrack::read(r, now)?;
                    self.fire(
                        tmpl,
                        table,
                        inacc_tmpl,
                        inacc_state,
                        serial,
                        item_type,
                        code,
                        ctx,
                        backtrack,
                        out,
                    );
                    // `ServerProcessCmd`: `_cylinderModule.ServerResync()` after every shot.
                    out.push(tmpl.chambers_sync(&self.chambers));
                }
                _ => return Ok(true),
            }
            return Ok(true);
        }
        if sync_id == tmpl.reloader {
            let header = r.read_u8()?;
            let reload = match header {
                reloader::RELOAD => true,
                reloader::UNLOAD => false,
                _ => return Ok(true),
            };
            if r.remaining() != 0 {
                return Err(ReadError::InvalidData("trailing reloader command"));
            }
            let ammo_max = tmpl.ammo_max(table, code);
            let prevent = table.value(code, param::PREVENT_RELOAD, ctx.scp1853_intensity) > 0.0;
            let allowed = !self.busy()
                && !prevent
                && if reload {
                    self.ammo_stored() < ammo_max && bank.ammo(tmpl.ammo_type) > 0
                } else {
                    self.chambers.iter().any(|c| *c != Chamber::Empty)
                };
            let allowed = allowed
                && ctx.allows(
                    crate::session::plugins::decisions::listen::RELOAD,
                    serial,
                    item_type,
                    i32::from(!reload),
                );
            if !allowed {
                out.push(tmpl.reloader_rpc(reloader::REQUEST_REJECTED, To::Owner));
                if self.active_reload().is_none() {
                    out.push(tmpl.reloader_rpc(reloader::STOP, To::All));
                }
                return Ok(true);
            }
            self.reload_random = if tmpl.randomize { rand::random() } else { 0 };
            out.push(tmpl.start_reloader_rpc(header, self.reload_random));
            out.push(Effect::ReloadPhase {
                phase: 0,
                unloading: !reload,
            });
            // `DecockAndPlayAnim`: a cocked hammer decock-chains into the reload clip.
            let kind = if reload {
                JobKind::Reload
            } else {
                JobKind::Unload
            };
            if self.cocked {
                self.after_decock = Some(kind);
                self.begin_decock(tmpl, table, code, ctx, now, out);
            } else {
                self.start_reload_job(tmpl, table, code, ctx, kind, bank, now, out);
            }
            return Ok(true);
        }
        if sync_id == tmpl.roulette {
            // `RevolverRouletteModule.ServerTrySpin`.
            if r.remaining() != 0 {
                return Err(ReadError::InvalidData("trailing roulette command"));
            }
            if !self.busy() {
                out.push(Effect::Rpc {
                    to: To::All,
                    payload: vec![tmpl.roulette],
                });
                if self.cocked {
                    self.after_decock = Some(JobKind::Spin);
                    self.begin_decock(tmpl, table, code, ctx, now, out);
                } else {
                    self.start_job(tmpl, table, code, ctx, JobKind::Spin, now);
                }
            }
            return Ok(true);
        }
        Ok(false)
    }

    fn start_job(
        &mut self,
        tmpl: &Template,
        table: &AttachmentTable,
        code: u32,
        ctx: &OwnerContext,
        kind: JobKind,
        now: f64,
    ) {
        let sequence = match kind {
            JobKind::Cock => tmpl.cock.clone(),
            JobKind::Decock => tmpl.decock.clone(),
            JobKind::Spin => tmpl.spin.clone(),
            _ => return,
        };
        let speed = table
            .value_for_owner(code, param::RELOAD_SPEED_MULTIPLIER, ctx)
            .max(0.05);
        self.job = Some(Job {
            kind,
            started: now,
            speed,
            rate_parameter: RateParameter::Reload,
            sequence,
            next: 0,
            chamber_after: false,
        });
    }

    /// `DoubleActionModule.TriggerDecocking`: the quiet decock click, then the animation
    /// that chains into `after_decock`.
    #[allow(clippy::too_many_arguments)]
    fn begin_decock(
        &mut self,
        tmpl: &Template,
        table: &AttachmentTable,
        code: u32,
        ctx: &OwnerContext,
        now: f64,
        out: &mut Vec<Effect>,
    ) {
        if let (Some(audio), Some(index)) = (&tmpl.audio, tmpl.decocking_clip) {
            out.push(audio.clip(index, true, 1.0));
        }
        self.start_job(tmpl, table, code, ctx, JobKind::Decock, now);
    }

    #[allow(clippy::too_many_arguments)]
    fn start_reload_job(
        &mut self,
        tmpl: &Template,
        table: &AttachmentTable,
        code: u32,
        ctx: &OwnerContext,
        kind: JobKind,
        bank: &mut dyn AmmoBank,
        now: f64,
        out: &mut Vec<Effect>,
    ) {
        // `IsUnloaded` (all chambers empty) selects ReloadFromUnload vs the full reload.
        let all_empty = self.chambers.iter().all(|c| *c == Chamber::Empty);
        let inputs = DrawInputs {
            table,
            code,
            chambered: self.chambered(),
            magazine: self.ammo_stored(),
            cocked: self.cocked,
        };
        let parameters = |name: &str| match name {
            "IsUnloaded" => Some(f32::from(u8::from(all_empty))),
            "RoleId" => Some(f32::from(ctx.role)),
            "Random" => Some(f32::from(self.reload_random) / 255.0),
            _ => inputs.parameter(name),
        };
        let sequence = if kind == JobKind::Unload {
            tmpl.unload_selector
                .select(parameters)
                .unwrap_or(&tmpl.unload)
        } else {
            tmpl.reload_selector
                .select(parameters)
                .unwrap_or(if all_empty {
                    &tmpl.reload_empty
                } else {
                    &tmpl.reload_full
                })
        }
        .clone();
        let speed = table
            .value_for_owner(code, param::RELOAD_SPEED_MULTIPLIER, ctx)
            .max(0.05);
        self.job = Some(Job {
            kind,
            started: now,
            speed,
            rate_parameter: RateParameter::Reload,
            sequence,
            next: 0,
            chamber_after: false,
        });
        self.advance(tmpl, table, code, ctx, bank, now, out);
    }

    /// Runs the animation event sequence, applying bank operations as their events fire.
    #[allow(clippy::too_many_arguments)]
    fn advance(
        &mut self,
        tmpl: &Template,
        table: &AttachmentTable,
        code: u32,
        ctx: &OwnerContext,
        bank: &mut dyn AmmoBank,
        now: f64,
        out: &mut Vec<Effect>,
    ) {
        let mut bank_ops: Vec<Op> = Vec::new();
        // The body clears and replaces `self.job` (Stop, EndSpin, decock chaining), so the
        // loop re-checks it every iteration instead of holding the borrow.
        #[allow(clippy::while_let_loop)]
        loop {
            let Some(job) = &mut self.job else {
                break;
            };
            let elapsed = job.elapsed(now);
            if let Some(&(t, op)) = job.sequence.events.get(job.next) {
                if t > elapsed {
                    break;
                }
                job.next += 1;
                let job_speed = job.speed;
                match op {
                    Op::Stop => {
                        let kind = job.kind;
                        self.job = None;
                        if matches!(kind, JobKind::Reload | JobKind::Unload) {
                            out.push(Effect::ReloadPhase {
                                phase: 1,
                                unloading: kind == JobKind::Unload,
                            });
                            out.push(tmpl.reloader_rpc(reloader::STOP, To::All));
                        }
                        continue;
                    }
                    Op::SetCocked(value) => {
                        if self.cocked != value {
                            self.cocked = value;
                            out.push(tmpl.cocked_rpc(value));
                        }
                    }
                    Op::RotateCylinder(n) => {
                        self.rotate(n);
                        out.push(tmpl.chambers_sync(&self.chambers));
                    }
                    Op::RandomizeCylinder => {
                        let n = if self.chambers.is_empty() {
                            0
                        } else {
                            rand::random::<u32>() as i32 % self.chambers.len() as i32
                        };
                        self.rotate(n);
                        out.push(tmpl.chambers_sync(&self.chambers));
                    }
                    Op::EndSpin => {
                        self.job = None;
                        break;
                    }
                    Op::UnloadAllChambers => {
                        // `UnloadAllChambers`: empty every chamber, refund the live rounds.
                        let stored = self.ammo_stored();
                        self.chambers.fill(Chamber::Empty);
                        bank.add_ammo(tmpl.ammo_type, stored);
                        out.push(Effect::AmmoChanged);
                        out.push(tmpl.chambers_sync(&self.chambers));
                    }
                    Op::DropMagazineClutter(id) => {
                        if tmpl
                            .magazine_clutter
                            .iter()
                            .any(|&(module, requires_empty)| {
                                module == id && (!requires_empty || self.ammo_stored() <= 0)
                            })
                        {
                            // It is the discarded speedloader model, never a pickup or reserve change.
                            out.push(Effect::DropMagazineClutter { sync_id: id });
                        }
                    }
                    Op::WithholdAmmo => bank_ops.push(op),
                    Op::InsertAmmoFromClip => bank_ops.push(op),
                    // `AudioModule.PlayQuiet`/`PlayNormal` from the clip: the players near
                    // the owner hear it, pitched by the state's speed multiplier.
                    Op::Audio { path_id, quiet } => {
                        if let Some(audio) = &tmpl.audio
                            && let Some(effect) = audio.event_clip(path_id, quiet, job_speed)
                        {
                            out.push(effect);
                        }
                    }
                    _ => {}
                }
                continue;
            }
            if elapsed >= job.sequence.length {
                let kind = job.kind;
                self.job = None;
                match kind {
                    JobKind::Reload | JobKind::Unload => {
                        out.push(Effect::ReloadPhase {
                            phase: 1,
                            unloading: kind == JobKind::Unload,
                        });
                        out.push(tmpl.reloader_rpc(reloader::STOP, To::All));
                    }
                    JobKind::Decock => {
                        // `OnDecockingAnimComplete`: chain into the queued trigger.
                        if let Some(next) = self.after_decock.take() {
                            if matches!(next, JobKind::Reload | JobKind::Unload) {
                                self.start_reload_job(tmpl, table, code, ctx, next, bank, now, out);
                            } else {
                                self.start_job(tmpl, table, code, ctx, next, now);
                            }
                        }
                    }
                    _ => {}
                }
            }
            break;
        }
        // Bank operations after the borrow on `self.job` ends.
        for op in bank_ops {
            match op {
                Op::WithholdAmmo => {
                    // `ServerWithholdAmmo`: reset any old clip, take min(reserve, capacity).
                    self.refund_withheld(tmpl, bank, out);
                    let n = (bank.ammo(tmpl.ammo_type) as i32).min(self.chambers.len() as i32);
                    bank.add_ammo(tmpl.ammo_type, -n);
                    self.withheld = n;
                    out.push(Effect::AmmoChanged);
                    out.push(tmpl.withheld_rpc(n));
                }
                Op::InsertAmmoFromClip => {
                    let n = self.withheld.min(self.chambers.len() as i32);
                    self.modify_ammo(tmpl, n);
                    self.withheld -= n;
                    out.push(tmpl.chambers_sync(&self.chambers));
                    // `ServerResetWithheldAmmo` right after insertion.
                    self.refund_withheld(tmpl, bank, out);
                }
                _ => {}
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn fire(
        &mut self,
        tmpl: &Template,
        table: &AttachmentTable,
        inacc_tmpl: &inaccuracy::Template,
        inacc_state: &mut inaccuracy::State,
        serial: u16,
        item_type: i32,
        code: u32,
        ctx: &OwnerContext,
        backtrack: Backtrack,
        out: &mut Vec<Effect>,
    ) {
        if self.cooldown > 0.0 {
            return;
        }
        self.pull_token_used = false;
        self.cooldown = tmpl.time_between_shots(table, code, ctx);
        if !self.cocked {
            self.rotate(1);
        } else {
            self.cocked = false;
            out.push(tmpl.cocked_rpc(false));
        }
        let live = self.chambers.first() == Some(&Chamber::Live);
        if live
            && !ctx.allows(
                crate::session::plugins::decisions::listen::SHOOT,
                serial,
                item_type,
                0,
            )
        {
            return;
        }
        if live {
            self.chambers[0] = Chamber::Discharged;
            let mut w = NetworkWriter::new();
            sub(&mut w, tmpl.action, msg::RPC_FIRE);
            out.push(Effect::Rpc {
                to: To::AllButOwner,
                payload: w.into_bytes(),
            });
            if let Some(audio) = &tmpl.audio {
                // `_fireClips[(int)AttachmentsValue(ShotClipIdOverride)]`.
                let clip_id =
                    table.value(code, param::SHOT_CLIP_ID_OVERRIDE, ctx.scp1853_intensity) as usize;
                if let Some(&index) = tmpl.fire_clips.get(clip_id) {
                    out.push(audio.gunshot(
                        index,
                        table.value(
                            code,
                            param::GUNSHOT_LOUDNESS_MULTIPLIER,
                            ctx.scp1853_intensity,
                        ),
                    ));
                }
            }
            let hitreg = tmpl.hitreg(table, code);
            let damage_mult = table.value(code, param::DAMAGE_MULTIPLIER, ctx.scp1853_intensity);
            let penetration_mult =
                table.value(code, param::PENETRATION_MULTIPLIER, ctx.scp1853_intensity);
            let inaccuracy =
                inacc_state.effective_inaccuracy(inacc_tmpl, hitreg.inaccuracy, table, code, ctx);
            inacc_state.on_shot_fired(inacc_tmpl, tmpl.time_between_shots(table, code, ctx));
            let kind = match &hitreg.buckshot {
                Some(pattern) => ShotKind::Buckshot(ShotSpec {
                    pattern: pattern.clone(),
                    spread_multiplier: table.value(
                        code,
                        param::SPREAD_MULTIPLIER,
                        ctx.scp1853_intensity,
                    ),
                    spread_predictability: table.value(
                        code,
                        param::SPREAD_PREDICTABILITY,
                        ctx.scp1853_intensity,
                    ),
                }),
                None => ShotKind::Single {
                    use_hitbox_multipliers: true,
                    custom_death_translation: None,
                    local_offset: [0.0, 0.0],
                },
            };
            out.push(Effect::Shot(Shot {
                serial,
                item_type,
                ammo_type: tmpl.ammo_type,
                bullets: 1,
                backtrack,
                damage: hitreg.damage * damage_mult,
                penetration: hitreg.penetration * penetration_mult,
                full_damage_distance: hitreg.full_damage_distance,
                falloff_distance: hitreg.falloff_distance,
                inaccuracy,
                kind,
            }));
        } else if ctx
            .acts(
                crate::session::plugins::decisions::action::DRY_FIRE,
                serial,
                item_type,
                0,
            )
            .is_some()
        {
            let mut w = NetworkWriter::new();
            sub(&mut w, tmpl.action, msg::RPC_DRY_FIRE);
            out.push(Effect::Rpc {
                to: To::All,
                payload: w.into_bytes(),
            });
            out.push(Effect::DryFired);
            if let (Some(audio), Some(index)) = (&tmpl.audio, tmpl.dry_fire_clip) {
                out.push(audio.clip(index, false, 1.0));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn equip_update(
        &mut self,
        tmpl: &Template,
        table: &AttachmentTable,
        _inacc_tmpl: &inaccuracy::Template,
        _inacc_state: &mut inaccuracy::State,
        _audio_tmpl: &audio_penalty::Template,
        _audio_state: &mut audio_penalty::State,
        _serial: u16,
        _item_type: i32,
        code: u32,
        bank: &mut dyn AmmoBank,
        ctx: &OwnerContext,
        now: f64,
        out: &mut Vec<Effect>,
    ) {
        let dt = self.last_update.map_or(0.0, |t| (now - t) as f32);
        self.last_update = Some(now);
        self.cooldown = (self.cooldown - dt).max(0.0);
        if let Some(job) = &mut self.job {
            let speed = table
                .value_for_owner(code, param::RELOAD_SPEED_MULTIPLIER, ctx)
                .max(0.05);
            job.change_speed(now, speed);
        }
        self.advance(tmpl, table, code, ctx, bank, now, out);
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
}

#[cfg(test)]
mod parity_tests;
