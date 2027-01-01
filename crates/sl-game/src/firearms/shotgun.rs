//! 12-gauge Shotgun (`PumpActionModule`, `TubeAmmoModule` via `MagazineModule`,
//! `AnimationToggleableReloaderModule`, `BuckshotHitreg`).
//!
//! Two barrels are cocked by the pump; each trigger pull fires
//! `round(ShotsPerTriggerPull * AmmoConsumptionMultiplier)` barrels. When the hammers run
//! out and tube ammo remains, the pump is scheduled after `shotsFired * CooldownAfterShot`
//! and its animation event ejects the spent shells and chambers fresh ones. Shells load
//! one or two at a time through looping reload clips; shooting or aiming cancels the
//! reload (`ReloaderMessageHeader.Stop` from the client).

use std::collections::VecDeque;

use mirror_proto::{NetworkReader, NetworkWriter, ReadError};

use crate::hume_shield::HumeProvider;
use crate::motor::MobilityModifiers;

use super::animator::{Job, JobKind, Op, RateParameter, Sequence};
use super::attachments::{AttachmentTable, param};
use super::audio::AudioTemplate;
use super::audio_penalty;
use super::buckshot::{Pattern, ShotSpec};
use super::inaccuracy;
use super::types::{
    AddReason, AmmoBank, Backtrack, DropAction, Effect, OwnerContext, RawFirearm, Shot, ShotKind,
    To, field, float, sub,
};

/// `PumpActionModule.RpcType`.
mod msg {
    pub const RESYNC_ONE: u8 = 0;
    pub const RESYNC_ALL: u8 = 1;
    pub const SHOOT: u8 = 2;
    pub const SCHEDULE_PUMP: u8 = 3;
}

/// `AnimatorReloaderModuleBase.ReloaderMessageHeader`.
mod reloader {
    pub const RELOAD: u8 = 0;
    pub const UNLOAD: u8 = 1;
    pub const STOP: u8 = 2;
    pub const REQUEST_REJECTED: u8 = 3;
    pub const CUSTOM: u8 = 4;
    /// `AnimationToggleableReloaderModule.RpcType`.
    pub const LOADABLE_AMMO_SYNC: u8 = 0;
    pub const STOP_ANIMATIONS: u8 = 1;
}

/// `FullAutoShotsQueue.NetworkShootRequestTimeout`.
const SHOT_TIMEOUT: f64 = 0.22;
/// `AnimationToggleableReloaderModule._postCancelLimiter` (`RateLimiter(0.7f)`).
const POST_CANCEL_LIMIT: f64 = 0.7;

#[derive(Clone, Debug)]
#[cfg_attr(test, derive(Default))]
pub struct Template {
    pub action: u8,
    pub reloader: u8,
    pub magazine: u8,
    pub ammo_type: i32,
    pub damage: f32,
    pub penetration: f32,
    pub full_damage_distance: f32,
    pub falloff_distance: f32,
    pub inaccuracy: f32,
    barrels: i32,
    shots_per_pull: i32,
    pumping_duration: f32,
    cooldown_after_shot: f32,
    capacity: i32,
    fixed_magazine: bool,
    pattern: Pattern,
    /// (`BuckshotPatternAttachment` UniqueComponentId, its pattern).
    pattern_overrides: Vec<(i64, Pattern)>,
    /// The first-draw pump (`DBB_pickup`): Pump, then Equip + Stop.
    pickup: Sequence,
    /// Handling-layer draw for an already chambered or completely empty item.
    equip: Sequence,
    /// The scheduled pump clip (`DBB_pump`).
    pump: Sequence,
    reload_start: Sequence,
    load_one: Sequence,
    load_two: Sequence,
    load_one_full_exit: f32,
    load_two_full_exit: f32,
    load_one_cancel_exit: f32,
    load_two_cancel_exit: f32,
    reload_end: Sequence,
    reload_pickup: Option<Sequence>,
    unload_start: Sequence,
    unload_start_exit: f32,
    unload_loop: Sequence,
    unload_empty_exit: f32,
    unload_cancel_exit: f32,
    unload_end: Sequence,
    audio: Option<AudioTemplate>,
    /// Registered gunshot indices by remaining chamber count (`_shotClipPerBarrelIndex`).
    shot_clips: Vec<u8>,
    dry_fire_clip: Option<u8>,
    /// Per spent-shell slot, the authored cosmetic callbacks in UnityEvent order.
    shell_clutter: Vec<Vec<u8>>,
}

impl Template {
    pub(crate) fn parse(
        _item_type: i32,
        raw: &RawFirearm,
        _item_fields: &serde_json::Value,
    ) -> Option<Self> {
        let action = raw.subcomponent_index(".PumpActionModule")?;
        let reloader = raw.subcomponent_index(".AnimationToggleableReloaderModule")?;
        let magazine = raw.subcomponent_index(".MagazineModule")?;
        let hitreg = raw.subcomponent_index(".BuckshotHitreg")?;
        let a = &raw.subcomponents[action].fields;
        let m = &raw.subcomponents[magazine].fields;
        let h = &raw.subcomponents[hitreg].fields;
        let pattern = Pattern::parse(field(h, "BasePattern"))?;
        let pattern_overrides = raw
            .subcomponents
            .iter()
            .filter(|s| s.script.ends_with(".BuckshotPatternAttachment"))
            .filter_map(|s| {
                let id = field(&s.fields, "UniqueComponentId").as_i64()?;
                Some((id, Pattern::parse(field(&s.fields, "Pattern"))?))
            })
            .collect();
        // `PumpActionModule.OnInit`: the per-barrel shot clips, then the dry fire clip.
        let mut action_clips: Vec<&serde_json::Value> = Vec::new();
        if let Some(clips) = a["_shotClipPerBarrelIndex"].as_array() {
            for clip in clips {
                action_clips.push(clip);
            }
        }
        if a["_dryFireClip"].is_object() {
            action_clips.push(&a["_dryFireClip"]);
        }
        let audio = AudioTemplate::parse(raw, &action_clips, Vec::new());
        let clip_index = |v: &serde_json::Value| {
            audio
                .as_ref()
                .and_then(|t| t.by_path.get(&v["path_id"].as_i64()?).copied())
        };
        let shot_clips = a["_shotClipPerBarrelIndex"]
            .as_array()
            .map(|clips| clips.iter().filter_map(clip_index).collect())
            .unwrap_or_default();
        let dry_fire_clip = clip_index(&a["_dryFireClip"]);
        let by_name = |name: &str| {
            let mut sequence = super::animator::named_sequence(raw, name)?;
            // The first-draw pickup runs in the Handling layer, whose state speed is 1;
            // its same-named Reload-layer state is used by a different transition.
            if name != "DBB_pickup" {
                let state = raw
                    .animator
                    .as_ref()?
                    .layers
                    .iter()
                    .flat_map(|l| &l.states)
                    .find(|s| s.name.starts_with(name))?;
                if !state.speed.is_finite() || state.speed <= 0.0 {
                    return None;
                }
                sequence.length /= state.speed;
                for (time, _) in &mut sequence.events {
                    *time /= state.speed;
                }
            }
            Some(sequence)
        };
        // Empty-chamber reload transitions into Reload/DBB_pickup, not the
        // same-named Handling state used for initial equip.
        let reload_pickup = raw.animator.as_ref()?.layers.iter().find_map(|layer| {
            let end = layer
                .states
                .iter()
                .find(|state| state.name == "DBB_reloadEnd")?;
            let pickup = layer
                .states
                .iter()
                .find(|state| state.name == "DBB_pickup")?;
            let transition = end.transitions.iter().find(|transition| {
                transition.destination_state == Some(pickup.index)
                    && !transition.has_exit_time
                    && transition.conditions.iter().any(|condition| {
                        condition.param == "MagazineAmmo"
                            && !condition.matches(0.0)
                            && condition.matches(1.0)
                    })
                    && transition.conditions.iter().any(|condition| {
                        condition.param == "ChamberedAmmo"
                            && condition.matches(0.0)
                            && !condition.matches(1.0)
                    })
            })?;
            let mut sequence = by_name("DBB_pickup")?;
            if !pickup.speed.is_finite()
                || pickup.speed <= 0.0
                || !(0.0..1.0).contains(&transition.offset)
            {
                return None;
            }
            let offset = sequence.length * transition.offset;
            sequence.events.retain(|(time, _)| *time >= offset);
            for (time, _) in &mut sequence.events {
                *time = (*time - offset) / pickup.speed;
            }
            sequence.length = (sequence.length - offset) / pickup.speed;
            Some(sequence)
        });
        let load_exit = |name, parameter: &str| {
            raw.animator.as_ref()?.layers.iter().find_map(|layer| {
                let from = layer.states.iter().find(|state| state.name == name)?;
                let end = layer
                    .states
                    .iter()
                    .find(|state| state.name == "DBB_reloadEnd")?;
                from.transitions
                    .iter()
                    .find(|transition| {
                        transition.destination_state == Some(end.index)
                            && transition.has_exit_time
                            && (0.0..=1.0).contains(&transition.exit_time)
                            && transition.conditions.iter().any(|condition| {
                                condition.param == parameter
                                    && condition.matches(0.0)
                                    && !condition.matches(1.0)
                            })
                    })
                    .map(|transition| transition.exit_time)
            })
        };
        let unload_exit = |from: &str, to: &str, parameter: Option<&str>| {
            raw.animator.as_ref()?.layers.iter().find_map(|layer| {
                let from = layer.states.iter().find(|state| state.name == from)?;
                let to = layer.states.iter().find(|state| state.name == to)?;
                from.transitions
                    .iter()
                    .find(|transition| {
                        transition.destination_state == Some(to.index)
                            && transition.has_exit_time
                            && (0.0..=1.0).contains(&transition.exit_time)
                            && if let Some(parameter) = parameter {
                                transition.conditions.iter().any(|condition| {
                                    condition.param == parameter
                                        && condition.matches(0.0)
                                        && !condition.matches(1.0)
                                })
                            } else {
                                transition.conditions.is_empty()
                            }
                    })
                    .map(|transition| transition.exit_time)
            })
        };
        Some(Self {
            action: action as u8,
            reloader: reloader as u8,
            magazine: magazine as u8,
            ammo_type: m["_ammoType"].as_i64()? as i32,
            damage: float(field(h, "BaseDamage"))?,
            penetration: float(field(h, "BasePenetration"))?,
            full_damage_distance: float(field(h, "FullDamageDistance"))?,
            falloff_distance: float(field(h, "DamageFalloffDistance"))?,
            inaccuracy: float(field(h, "BaseBulletInaccuracy"))?,
            barrels: a["_numberOfBarrels"].as_i64()? as i32,
            shots_per_pull: a["_baseShotsPerTriggerPull"].as_i64()? as i32,
            pumping_duration: float(&a["_basePumpingDuration"])?,
            cooldown_after_shot: float(&a["_baseCooldownAfterShot"])?,
            capacity: m["_defaultCapacity"].as_i64()? as i32,
            fixed_magazine: m["IsFixedMagazine"].as_i64().unwrap_or(0) != 0,
            pattern,
            pattern_overrides,
            pickup: by_name("DBB_pickup")?,
            equip: by_name("DBB_equip")?,
            pump: by_name("DBB_pump")?,
            reload_start: by_name("DBB_reloadStart")?,
            load_one: by_name("DBB_loadOne")?,
            load_two: by_name("DBB_loadTwo")?,
            load_one_full_exit: load_exit("DBB_loadOne", "LoadableAmmo").unwrap_or(1.0),
            load_two_full_exit: load_exit("DBB_loadTwo", "LoadableAmmo")?,
            load_one_cancel_exit: load_exit("DBB_loadOne", "Reload")?,
            load_two_cancel_exit: load_exit("DBB_loadTwo", "Reload")?,
            reload_end: by_name("DBB_reloadEnd")?,
            reload_pickup,
            unload_start: by_name("DBB_unload_start")?,
            unload_start_exit: unload_exit("DBB_unload_start", "DBB_unload_loop", None)?,
            unload_loop: by_name("DBB_unload_loop")?,
            unload_empty_exit: unload_exit(
                "DBB_unload_loop",
                "DBB_unload_end",
                Some("ChamberedAmmo"),
            )?,
            unload_cancel_exit: unload_exit("DBB_unload_loop", "DBB_unload_end", Some("Unload"))?,
            unload_end: by_name("DBB_unload_end")?,
            audio,
            shot_clips,
            dry_fire_clip,
            shell_clutter: shell_clutter_targets(raw, action).unwrap_or_default(),
        })
    }

    pub fn ammo_max(&self, table: &AttachmentTable, code: u32) -> i32 {
        self.capacity + table.value(code, param::MAGAZINE_CAPACITY_MODIFIER, 0) as i32
    }

    fn active_pattern(&self, table: &AttachmentTable, code: u32) -> &Pattern {
        for (id, pattern) in &self.pattern_overrides {
            let enabled = table
                .attachments
                .iter()
                .take(32)
                .enumerate()
                .any(|(i, a)| a.id == *id && code & (1 << i) != 0);
            if enabled {
                return pattern;
            }
        }
        &self.pattern
    }

    fn cooldown(&self, table: &AttachmentTable, code: u32, ctx: &OwnerContext) -> f32 {
        self.cooldown_after_shot
            / table
                .value(code, param::FIRE_RATE_MULTIPLIER, ctx.scp1853_intensity)
                .max(0.05)
    }

    fn pumping_duration(&self, table: &AttachmentTable, code: u32, ctx: &OwnerContext) -> f32 {
        self.pumping_duration
            / table
                .value(code, param::FIRE_RATE_MULTIPLIER, ctx.scp1853_intensity)
                .max(0.05)
    }

    fn shots_per_pull(&self, table: &AttachmentTable, code: u32, ctx: &OwnerContext) -> i32 {
        (self.shots_per_pull as f32
            * table.value(
                code,
                param::AMMO_CONSUMPTION_MULTIPLIER,
                ctx.scp1853_intensity,
            ))
        .round_ties_even() as i32
    }

    fn magazine_sync(&self, serial: u16, magazine: i32) -> Effect {
        let mut w = NetworkWriter::new();
        w.write_u8(self.magazine)
            .write_u16(serial)
            .write_i32(magazine);
        Effect::Rpc {
            to: To::All,
            payload: w.into_bytes(),
        }
    }

    fn resync_rpc(&self, chambered: i32, cocked: i32) -> Effect {
        let mut w = NetworkWriter::new();
        sub(&mut w, self.action, msg::RESYNC_ONE);
        w.write_u8(chambered.clamp(0, 255) as u8)
            .write_u8(cocked.clamp(0, 255) as u8);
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

    fn loadable_rpc(&self, loadable: i32) -> Effect {
        let mut w = NetworkWriter::new();
        sub(&mut w, self.reloader, reloader::CUSTOM);
        w.write_u8(reloader::LOADABLE_AMMO_SYNC)
            .write_u8(loadable.clamp(0, 255) as u8);
        Effect::Rpc {
            to: To::All,
            payload: w.into_bytes(),
        }
    }
}

/// Old exports have no projection. Leave their ammo behavior intact without
/// inventing an RPC target from the presence of a ClutterDroppingModule.
fn shell_clutter_targets(raw: &RawFirearm, action: usize) -> Option<Vec<Vec<u8>>> {
    let a = &raw.subcomponents.get(action)?.fields;
    let barrels = usize::try_from(a["_numberOfBarrels"].as_i64()?).ok()?;
    let slots = a["server_shell_clutter"].as_array()?;
    if slots.len() != barrels {
        return None;
    }
    slots
        .iter()
        .map(|slot| {
            slot.as_array()?
                .iter()
                .map(|target| {
                    let id = u8::try_from(target.as_u64()?).ok()?;
                    raw.subcomponents
                        .get(usize::from(id))?
                        .script
                        .ends_with(".ClutterDroppingModule")
                        .then_some(id)
                })
                .collect()
        })
        .collect()
}

#[derive(Clone, Debug, Default)]
pub struct State {
    /// `MagazineModule.SyncData`: 0 without a tube magazine, else ammo + 1.
    magazine: i32,
    chambered: i32,
    cocked: i32,
    /// Spent shells are cosmetic and never counted as tube, chamber or reserve ammo.
    spent_shells: usize,
    queue: VecDeque<Backtrack>,
    /// `FullAutoRateLimiter _serverQueuedShots` cooldown.
    shot_cooldown: f32,
    last_was_ready: bool,
    /// `SchedulePumping`: (delay remaining, pumping remaining after it).
    pump_delay: f32,
    pump_remaining: f32,
    pump_scheduled: bool,
    /// Handling-layer pickup, equip, or scheduled pump clip.
    pump_job: Option<Job>,
    /// `EventBasedEquipperModule.IsBusy` until the authored Equip callback.
    draw_busy: bool,
    /// The reload/unload state machine (`DBB_reloadStart` → loop → end).
    reload: Option<ReloadJob>,
    /// One Stop from this reload may arrive after natural completion.
    late_stop_pending: bool,
    /// `_postCancelLimiter`: reload requests are ignored after the actual STOP RPC.
    post_cancel_until: f64,
    loadable_sent: i32,
    last_update: Option<f64>,
}

/// The staged shell loader: a start clip, a looping insertion clip and an end clip.
#[derive(Clone, Debug)]
struct ReloadJob {
    unloading: bool,
    cancelled: bool,
    /// A looping state's exit is evaluated once per loop; STOP after that
    /// threshold waits for the next loop's authored exit, not an instant jump.
    cancel_wait_next_loop: bool,
    stage: Stage,
    started: f64,
    speed: f32,
    sequence: Sequence,
    next: usize,
}

/// Only a positive-delay pump derived from a normal queued live trigger
/// duplicates the owning client's own prediction. Server-driven recovery
/// still has to publish the authoritative schedule to every client.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PumpScheduleSource {
    PredictedLiveTrigger,
    Authoritative,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Start,
    LoadOne,
    LoadTwo,
    UnloadLoop,
    End,
    ReloadPickup,
}

impl ReloadJob {
    fn cancel_exit(&self, tmpl: &Template) -> Option<f32> {
        match self.stage {
            Stage::LoadOne => Some(tmpl.load_one_cancel_exit),
            Stage::LoadTwo => Some(tmpl.load_two_cancel_exit),
            Stage::UnloadLoop => Some(tmpl.unload_cancel_exit),
            _ => None,
        }
    }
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
        bank: &mut dyn AmmoBank,
        out: &mut Vec<Effect>,
    ) -> Self {
        let mut s = Self {
            loadable_sent: -1,
            ..Self::default()
        };
        if tmpl.fixed_magazine {
            s.magazine = 1;
        }
        match reason {
            AddReason::AdminCommand | AddReason::MapPickup | AddReason::Scp2536 => {
                s.magazine = tmpl.ammo_max(table, code) + 1;
            }
            AddReason::StartingItem => {
                s.magazine = s.magazine.max(1);
                let room = tmpl.ammo_max(table, code);
                let n = (bank.ammo(tmpl.ammo_type) as i32).min(room).max(0);
                bank.add_ammo(tmpl.ammo_type, -n);
                s.set_magazine_ammo(n);
                out.push(Effect::AmmoChanged);
            }
            AddReason::Scp914 => {}
        }
        out.push(tmpl.magazine_sync(serial, s.magazine));
        out.push(tmpl.resync_rpc(s.chambered, s.cocked));
        s
    }

    /// The tube's shells (the chambered shells are `chambered`).
    pub fn magazine_ammo(&self) -> i32 {
        (self.magazine - 1).max(0)
    }

    fn set_magazine_ammo(&mut self, ammo: i32) {
        if self.magazine > 0 {
            self.magazine = ammo.max(0) + 1;
        }
    }

    /// (`IsReloading`, `IsUnloading`).
    pub fn reloading(&self) -> (bool, bool) {
        let unloading = self.reload.as_ref().map(|job| job.unloading);
        (unloading == Some(false), unloading == Some(true))
    }

    pub(super) fn set_stored_ammo(
        &mut self,
        tmpl: &Template,
        serial: u16,
        ammo: i32,
        out: &mut Vec<Effect>,
    ) {
        self.set_magazine_ammo(ammo);
        out.push(tmpl.magazine_sync(serial, self.magazine));
    }

    pub fn chambered(&self) -> i32 {
        self.chambered
    }

    pub fn cocked(&self) -> bool {
        self.cocked > 0
    }

    fn pump_idle(&self) -> bool {
        // 15.0's IsBusy follows the action timer, not the Handling clip
        // tail. The tail still runs for audio/visual events.
        self.pump_remaining <= 0.0 && !self.pump_scheduled
    }

    /// `PumpActionModule.IsBusy`, the equipper and the reloader.
    pub fn busy(&self) -> bool {
        self.draw_busy
            || !self.pump_idle()
            || self.shot_cooldown > 0.0
            || !self.queue.is_empty()
            || self.reload.is_some()
    }

    /// `LinearAdsModule.AllowAds`: only the toggleable reloader's `IsReloadingOrUnloading`
    /// blocks aiming; the pump cycle and the shot cooldown do not (`PumpActionModule` is
    /// neither an `IAdsPreventerModule` nor a reloader), and the prefab's `SetAdsLock`/
    /// `ReleaseAdsLock` clip events call methods that no longer exist and are swallowed
    /// by `FirearmEvent.InvokeSafe`.
    pub fn ads_blocking(&self) -> bool {
        self.reload.is_some()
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
        out.push(tmpl.magazine_sync(serial, self.magazine));
        out.push(tmpl.resync_rpc(self.chambered, self.cocked));
    }

    pub fn new_player_sync_batch(
        tmpl: &Template,
        item_type: i32,
        list: &[(u16, &Self)],
        out: &mut Vec<(u16, i32, Vec<u8>)>,
    ) {
        let mut mag = NetworkWriter::new();
        mag.write_u8(tmpl.magazine);
        let mut act = NetworkWriter::new();
        sub(&mut act, tmpl.action, msg::RESYNC_ALL);
        for (serial, s) in list {
            mag.write_u16(*serial).write_i32(s.magazine);
            act.write_u16(*serial)
                .write_u8(s.chambered.clamp(0, 255) as u8)
                .write_u8(s.cocked.clamp(0, 255) as u8);
        }
        out.push((0, item_type, mag.into_bytes()));
        out.push((0, item_type, act.into_bytes()));
    }

    #[allow(clippy::too_many_arguments)]
    pub fn on_equipped(
        &mut self,
        tmpl: &Template,
        table: &AttachmentTable,
        serial: u16,
        code: u32,
        ctx: &OwnerContext,
        now: f64,
        out: &mut Vec<Effect>,
    ) {
        self.queue.clear();
        self.last_update = Some(now);
        out.push(tmpl.magazine_sync(serial, self.magazine));
        out.push(tmpl.resync_rpc(self.chambered, self.cocked));
        // Handling/Selector chooses pickup only when chamber empty and tube
        // loaded; otherwise it chooses equip. Neither sets the pump timer.
        // The handling animation's Equip event gates ordinary actions.
        let (sequence, speed, rate_parameter) = if self.chambered == 0 && self.magazine_ammo() > 0 {
            (&tmpl.pickup, 1.0, RateParameter::Constant)
        } else {
            (
                &tmpl.equip,
                table
                    .value_for_owner(code, param::DRAW_SPEED_MULTIPLIER, ctx)
                    .max(0.05),
                RateParameter::Draw,
            )
        };
        self.draw_busy = sequence.has(|op| matches!(op, Op::Equip));
        self.pump_job = Some(Job {
            kind: JobKind::Pickup,
            started: now,
            speed,
            rate_parameter,
            sequence: sequence.clone(),
            next: 0,
            chamber_after: false,
        });
    }

    pub fn on_holstered(&mut self, tmpl: &Template, _serial: u16, out: &mut Vec<Effect>) {
        // `PumpActionModule.OnHolstered`: the scheduled pump is dropped.
        self.pump_scheduled = false;
        self.pump_remaining = 0.0;
        self.pump_delay = 0.0;
        self.pump_job = None;
        self.draw_busy = false;
        self.queue.clear();
        self.late_stop_pending = false;
        if let Some(job) = self.reload.take() {
            if !job.cancelled {
                out.push(Effect::ReloadPhase {
                    phase: 2,
                    unloading: job.unloading,
                });
            }
            self.emit_stop(tmpl, self.last_update.unwrap_or_default(), out);
        }
    }

    /// The stock STOP RPC calls OnStopReloadingAndUnloading, where the
    /// limiter registers only if ready (including a natural animation stop).
    fn emit_stop(&mut self, tmpl: &Template, now: f64, out: &mut Vec<Effect>) {
        out.push(tmpl.reloader_rpc(reloader::STOP, To::All));
        if now >= self.post_cancel_until {
            self.post_cancel_until = now + POST_CANCEL_LIMIT;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn on_code_changed(
        &mut self,
        tmpl: &Template,
        table: &AttachmentTable,
        serial: u16,
        _old_code: u32,
        new_code: u32,
        bank: &mut dyn AmmoBank,
        out: &mut Vec<Effect>,
    ) {
        // `MagazineModule.OnAttachmentsApplied`: overflow shells go back to the reserve.
        if self.magazine > 0 {
            let max = tmpl.ammo_max(table, new_code).max(0);
            let cur = self.magazine_ammo();
            if cur > max {
                bank.add_ammo(tmpl.ammo_type, cur - max);
                self.set_magazine_ammo(max);
                out.push(Effect::AmmoChanged);
                out.push(tmpl.magazine_sync(serial, self.magazine));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn on_command(
        &mut self,
        tmpl: &Template,
        table: &AttachmentTable,
        _inacc_tmpl: &inaccuracy::Template,
        _inacc_state: &mut inaccuracy::State,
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
            // `ServerProcessCmd`: the payload is exactly the backtrack data.
            let backtrack = Backtrack::read(r, now)?;
            self.queue.push_back(backtrack);
            return Ok(true);
        }
        if sync_id == tmpl.reloader {
            let header = r.read_u8()?;
            if r.remaining() != 0 {
                return Err(ReadError::InvalidData("trailing reloader command"));
            }
            match header {
                reloader::STOP => {
                    // `AnimationToggleableReloaderModule`: the client cancels on Shoot/Zoom.
                    if let Some(job) = &mut self.reload {
                        if !job.cancelled && !matches!(job.stage, Stage::End | Stage::ReloadPickup)
                        {
                            job.cancelled = true;
                            out.push(Effect::ReloadPhase {
                                phase: 2,
                                unloading: job.unloading,
                            });
                            // CMD Stop clears Reload/Unload flags but leaves the
                            // current Animator state playing until its authored exit.
                            if let Some(exit) = job.cancel_exit(tmpl) {
                                let elapsed = (now - job.started).max(0.0) as f32 * job.speed;
                                job.cancel_wait_next_loop = elapsed > exit * job.sequence.length;
                            }
                        }
                        self.late_stop_pending = false;
                    } else if !std::mem::take(&mut self.late_stop_pending) {
                        return Ok(true);
                    }
                    // The Public Beta also clears the animation flags when the
                    // stop command arrives just after the server finished reloading.
                    let mut w = NetworkWriter::new();
                    sub(&mut w, tmpl.reloader, reloader::CUSTOM);
                    w.write_u8(reloader::STOP_ANIMATIONS);
                    out.push(Effect::Rpc {
                        to: To::All,
                        payload: w.into_bytes(),
                    });
                    return Ok(true);
                }
                reloader::RELOAD | reloader::UNLOAD => {}
                _ => return Ok(true),
            }
            if now < self.post_cancel_until {
                return Ok(true);
            }
            let reload = header == reloader::RELOAD;
            let ammo_max = tmpl.ammo_max(table, code);
            let prevent = table.value(code, param::PREVENT_RELOAD, ctx.scp1853_intensity) > 0.0;
            // `PumpActionModule.ReloadAuthorization` is Idle; the tube magazine allows a
            // reload when it has room and the reserve has shells. Unload needs stored ammo.
            let allowed = !self.busy()
                && !prevent
                && if reload {
                    self.magazine_ammo() < ammo_max && bank.ammo(tmpl.ammo_type) > 0
                } else {
                    self.magazine_ammo() > 0 || self.chambered > 0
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
                if self.reload.is_none() {
                    self.emit_stop(tmpl, now, out);
                }
                return Ok(true);
            }
            out.push(tmpl.reloader_rpc(header, To::All));
            let speed = table
                .value_for_owner(code, param::RELOAD_SPEED_MULTIPLIER, ctx)
                .max(0.05);
            let sequence = if reload {
                tmpl.reload_start.clone()
            } else {
                tmpl.unload_start.clone()
            };
            self.late_stop_pending = true;
            self.reload = Some(ReloadJob {
                unloading: !reload,
                cancelled: false,
                cancel_wait_next_loop: false,
                stage: Stage::Start,
                started: now,
                speed,
                sequence,
                next: 0,
            });
            out.push(Effect::ReloadPhase {
                phase: 0,
                unloading: !reload,
            });
            // `ServerSendLoadableAmmo` on StartReloading.
            let loadable = self.loadable(tmpl, table, code, bank);
            self.loadable_sent = loadable;
            out.push(tmpl.loadable_rpc(loadable));
            return Ok(true);
        }
        Ok(false)
    }

    fn loadable(
        &self,
        tmpl: &Template,
        table: &AttachmentTable,
        code: u32,
        bank: &dyn AmmoBank,
    ) -> i32 {
        let room = tmpl.ammo_max(table, code) - self.magazine_ammo();
        room.min(bank.ammo(tmpl.ammo_type) as i32).max(0)
    }

    /// `PumpActionModule.Pump` (the animation event): eject the chambered shells, cock both
    /// barrels and chamber up to `Barrels` fresh shells from the tube.
    fn pump(
        &mut self,
        tmpl: &Template,
        serial: u16,
        bank: &mut dyn AmmoBank,
        out: &mut Vec<Effect>,
    ) {
        // The stock Pump suppresses prediction during reload on the client
        // only; the server executes every authored Pump event.
        // Pump invokes the authored callbacks for each fired shell before it
        // updates the two ammo containers. Do not drop live refunded shells.
        for slot in tmpl
            .shell_clutter
            .iter()
            .take(std::mem::take(&mut self.spent_shells))
        {
            for &sync_id in slot {
                out.push(Effect::DropMagazineClutter { sync_id });
            }
        }
        if self.chambered > 0 {
            bank.add_ammo(tmpl.ammo_type, self.chambered);
            out.push(Effect::AmmoChanged);
        }
        self.cocked = tmpl.barrels;
        self.chambered = self.magazine_ammo().min(tmpl.barrels);
        self.set_magazine_ammo(self.magazine_ammo() - self.chambered);
        let magazine = tmpl.magazine_sync(serial, self.magazine);
        let chambers = tmpl.resync_rpc(self.chambered, self.cocked);
        // PB1 PumpActionModule.Pump calls ServerResync before
        // MagazineModule.ServerModifyAmmo publishes the new tube count.
        out.extend([chambers, magazine]);
    }

    /// `PullTrigger(clientside: false)`: fire up to `ShotsPerTriggerPull` cocked barrels.
    #[allow(clippy::too_many_arguments)]
    fn pull_trigger(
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
        let shots = tmpl
            .shots_per_pull(table, code, ctx)
            .min(self.cocked)
            .max(0);
        let mut fired = 0;
        let mut dry_barrels = 0;
        let mut barrel_ids = Vec::new();
        for _ in 0..shots {
            self.cocked -= 1;
            if self.chambered == 0 {
                // Deferred: plugin DryFired events follow the aggregated Shot
                // (the in-loop dry click audio keeps barrel chronology).
                dry_barrels += 1;
                if let (Some(audio), Some(index)) = (&tmpl.audio, tmpl.dry_fire_clip) {
                    out.push(audio.clip(index, false, 1.0));
                }
            } else {
                self.chambered -= 1;
                self.spent_shells += 1;
                barrel_ids.push(self.chambered);
                if let Some(audio) = &tmpl.audio
                    && !tmpl.shot_clips.is_empty()
                {
                    let index = tmpl.shot_clips[self.chambered as usize % tmpl.shot_clips.len()];
                    out.push(audio.gunshot(
                        index,
                        table.value(
                            code,
                            param::GUNSHOT_LOUDNESS_MULTIPLIER,
                            ctx.scp1853_intensity,
                        ),
                    ));
                }
                fired += 1;
            }
        }
        // Stock PullTrigger can schedule a zero-delay pump even when the
        // final hammer clicked on an empty chamber; do not strand live tube ammo.
        if self.cocked <= 0 && self.magazine_ammo() > 0 {
            self.schedule_pumping(
                tmpl,
                table,
                code,
                ctx,
                fired,
                if fired > 0 {
                    PumpScheduleSource::PredictedLiveTrigger
                } else {
                    PumpScheduleSource::Authoritative
                },
                out,
            );
        }
        // `ServerResync` after every pull.
        out.push(tmpl.resync_rpc(self.chambered, self.cocked));
        if fired == 0 {
            for _ in 0..dry_barrels {
                out.push(Effect::DryFired);
            }
            return;
        }
        self.shot_cooldown = tmpl.cooldown(table, code, ctx);
        self.last_was_ready = false;
        // `SendRpc(ply != Owner, WriteShots)`: barrel ids high to low.
        let mut w = NetworkWriter::new();
        sub(&mut w, tmpl.action, msg::SHOOT);
        for id in barrel_ids {
            w.write_u8(id as u8);
        }
        out.push(Effect::Rpc {
            to: To::AllButOwner,
            payload: w.into_bytes(),
        });
        let pattern = tmpl.active_pattern(table, code);
        let inaccuracy =
            inacc_state.effective_inaccuracy(inacc_tmpl, tmpl.inaccuracy, table, code, ctx);
        inacc_state.on_shot_fired(inacc_tmpl, tmpl.cooldown(table, code, ctx));
        out.push(Effect::Shot(Shot {
            serial,
            item_type,
            ammo_type: tmpl.ammo_type,
            bullets: fired,
            backtrack,
            damage: tmpl.damage
                * table.value(code, param::DAMAGE_MULTIPLIER, ctx.scp1853_intensity),
            penetration: tmpl.penetration
                * table.value(code, param::PENETRATION_MULTIPLIER, ctx.scp1853_intensity),
            full_damage_distance: tmpl.full_damage_distance,
            falloff_distance: tmpl.falloff_distance,
            inaccuracy,
            kind: ShotKind::Buckshot(ShotSpec {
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
        }));
        for _ in 0..dry_barrels {
            out.push(Effect::DryFired);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn schedule_pumping(
        &mut self,
        tmpl: &Template,
        table: &AttachmentTable,
        code: u32,
        ctx: &OwnerContext,
        shots_fired: i32,
        source: PumpScheduleSource,
        out: &mut Vec<Effect>,
    ) {
        self.pump_scheduled = true;
        self.pump_delay = shots_fired as f32 * tmpl.cooldown(table, code, ctx);
        let mut w = NetworkWriter::new();
        sub(&mut w, tmpl.action, msg::SCHEDULE_PUMP);
        w.write_u8(shots_fired.clamp(0, 255) as u8);
        // Compatibility correction (deliberately differs from stock 15.0's
        // AllClients schedule RPC): the normal local PullTrigger has already
        // scheduled this positive delay. The stock client *adds* an echoed
        // delay to its active FullAutoRateLimiter, so its later Pump predicts
        // against already-updated tube ammo and may show phantom empty rounds.
        // Keep the authoritative schedule and all observers, including
        // spectators. Zero-shot/forced schedules must still reach the owner.
        // Stock backtrack carries no client prediction acknowledgment, so
        // this suppresses the redundant positive-delay echo on normal live
        // trigger input, not a general resynchronization protocol.
        out.push(Effect::Rpc {
            to: match source {
                PumpScheduleSource::PredictedLiveTrigger => To::AllButOwner,
                PumpScheduleSource::Authoritative => To::All,
            },
            payload: w.into_bytes(),
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub fn equip_update(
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
        bank: &mut dyn AmmoBank,
        ctx: &OwnerContext,
        now: f64,
        out: &mut Vec<Effect>,
    ) {
        let dt = self.last_update.map_or(0.0, |t| (now - t) as f32);
        self.last_update = Some(now);
        if self.shot_cooldown <= 0.0 {
            self.last_was_ready = true;
        } else {
            self.last_was_ready = false;
            self.shot_cooldown -= dt;
        }
        self.pump_remaining = (self.pump_remaining - dt).max(0.0);
        if self.pump_scheduled {
            self.pump_delay -= dt;
            if self.pump_delay <= 0.0 {
                self.pump_scheduled = false;
                self.pump_remaining = tmpl.pumping_duration(table, code, ctx);
                // The Pump trigger starts the handling-layer clip; its event chambers.
                let speed = table
                    .value(code, param::FIRE_RATE_MULTIPLIER, ctx.scp1853_intensity)
                    .max(0.05);
                self.pump_job = Some(Job {
                    kind: JobKind::Chamber,
                    started: now,
                    speed,
                    rate_parameter: RateParameter::Constant,
                    sequence: tmpl.pump.clone(),
                    next: 0,
                    chamber_after: false,
                });
            }
        }
        // The pump clip's `Pump` event.
        if let Some(job) = &mut self.pump_job {
            if matches!(job.rate_parameter, RateParameter::Draw) {
                job.change_speed(
                    now,
                    table
                        .value_for_owner(code, param::DRAW_SPEED_MULTIPLIER, ctx)
                        .max(0.05),
                );
            }
            let elapsed = job.elapsed(now);
            let mut pumps = 0;
            let mut equipped = false;
            let mut stop = false;
            while let Some(&(t, op)) = job.sequence.events.get(job.next) {
                if t > elapsed {
                    break;
                }
                job.next += 1;
                match op {
                    Op::Pump => pumps += 1,
                    Op::Equip => equipped = true,
                    Op::Stop => stop = true,
                    Op::Audio { path_id, quiet } => {
                        if let Some(audio) = &tmpl.audio
                            && let Some(effect) = audio.event_clip(path_id, quiet, job.speed)
                        {
                            out.push(effect);
                        }
                    }
                    _ => {}
                }
            }
            if elapsed >= job.sequence.length {
                self.pump_job = None;
            }
            for _ in 0..pumps {
                self.pump(tmpl, serial, bank, out);
            }
            if equipped {
                self.draw_busy = false;
            }
            if stop {
                self.emit_stop(tmpl, now, out);
            }
        }
        self.update_reload(tmpl, table, serial, code, bank, ctx, now, out);
        // `UpdateServer`: dequeue a shot when nothing else is busy and the pump is idle.
        if self.reload.is_none() && !self.draw_busy && self.pump_idle() && self.shot_cooldown <= 0.0
        {
            while let Some(backtrack) = self.queue.pop_front() {
                if now - backtrack.created >= SHOT_TIMEOUT {
                    continue;
                }
                if !ctx.allows(
                    crate::session::plugins::decisions::listen::SHOOT,
                    serial,
                    item_type,
                    0,
                ) {
                    break;
                }
                self.pull_trigger(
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
                break;
            }
        }
        // `AnimationToggleableReloaderModule.UpdateServer`: keep LoadableAmmo in sync.
        let loadable = self.loadable(tmpl, table, code, bank);
        if loadable != self.loadable_sent {
            self.loadable_sent = loadable;
            out.push(tmpl.loadable_rpc(loadable));
        }
    }

    /// The staged reload/unload clips: start → looping insertions → end.
    #[allow(clippy::too_many_arguments)]
    fn update_reload(
        &mut self,
        tmpl: &Template,
        table: &AttachmentTable,
        serial: u16,
        code: u32,
        bank: &mut dyn AmmoBank,
        ctx: &OwnerContext,
        now: f64,
        out: &mut Vec<Effect>,
    ) {
        let speed = table
            .value_for_owner(code, param::RELOAD_SPEED_MULTIPLIER, ctx)
            .max(0.05);
        loop {
            let tube_before_events = self.magazine_ammo();
            let Some(job) = &mut self.reload else {
                return;
            };
            if job.speed != speed {
                let elapsed = (now - job.started).max(0.0) as f32 * job.speed;
                job.started = now - f64::from(elapsed) / f64::from(speed);
                job.speed = speed;
            }
            if job.stage == Stage::End
                && !job.unloading
                && self.chambered == 0
                && tube_before_events > 0
                && let Some(sequence) = &tmpl.reload_pickup
            {
                job.stage = Stage::ReloadPickup;
                job.sequence = sequence.clone();
                job.next = 0;
            }
            let elapsed = (now - job.started).max(0.0) as f32 * job.speed;
            let cancel_exit = if job.cancelled && !job.cancel_wait_next_loop {
                job.cancel_exit(tmpl).map(|exit| exit * job.sequence.length)
            } else {
                None
            };
            let event_elapsed = cancel_exit.map_or(elapsed, |exit| elapsed.min(exit));
            let mut insertions: Vec<i32> = Vec::new();
            let mut pumps = 0;
            let mut stopped = false;
            while let Some(&(t, op)) = job.sequence.events.get(job.next) {
                if t > event_elapsed {
                    break;
                }
                job.next += 1;
                match op {
                    Op::LoadAmmo(limit) => insertions.push(limit),
                    Op::Pump => pumps += 1,
                    Op::Stop => stopped = true,
                    Op::Audio { path_id, quiet } => {
                        if let Some(audio) = &tmpl.audio
                            && let Some(effect) = audio.event_clip(path_id, quiet, job.speed)
                        {
                            out.push(effect);
                        }
                    }
                    _ => {}
                }
            }
            let looped = matches!(
                job.stage,
                Stage::LoadOne | Stage::LoadTwo | Stage::UnloadLoop
            ) && job.sequence.loop_clip;
            let stage = job.stage;
            let unloading = job.unloading;
            let exit_time = if unloading && stage == Stage::Start {
                job.sequence.length * tmpl.unload_start_exit
            } else {
                job.sequence.length
            };
            let finished = elapsed >= exit_time;
            let was_cancelled = job.cancelled;
            let chambered = self.chambered;
            let tube = self.magazine_ammo();
            let loadable = self.loadable(tmpl, table, code, bank);
            // Apply the events with the borrow released.
            let inserted = !insertions.is_empty();
            for limit in insertions {
                let room = tmpl.ammo_max(table, code) - self.magazine_ammo();
                let n = (bank.ammo(tmpl.ammo_type) as i32)
                    .min(room)
                    .min(limit)
                    .max(0);
                if n > 0 {
                    bank.add_ammo(tmpl.ammo_type, -n);
                    self.set_magazine_ammo(self.magazine_ammo() + n);
                    out.push(Effect::AmmoChanged);
                    out.push(tmpl.magazine_sync(serial, self.magazine));
                }
            }
            for _ in 0..pumps {
                self.pump(tmpl, serial, bank, out);
            }
            let chambered = if pumps > 0 { self.chambered } else { chambered };
            let tube = if pumps > 0 {
                self.magazine_ammo()
            } else {
                tube
            };
            let loadable = if inserted {
                self.loadable(tmpl, table, code, bank)
            } else {
                loadable
            };
            let Some(job) = &mut self.reload else {
                return;
            };
            if stopped {
                self.reload = None;
                if !was_cancelled {
                    out.push(Effect::ReloadPhase {
                        phase: 1,
                        unloading,
                    });
                }
                self.emit_stop(tmpl, now, out);
                if !unloading && chambered == 0 && tube > 0 {
                    self.pump_job = Some(Job {
                        kind: JobKind::Pickup,
                        started: now,
                        speed: 1.0,
                        rate_parameter: RateParameter::Constant,
                        sequence: tmpl.pickup.clone(),
                        next: 0,
                        chamber_after: false,
                    });
                    self.pump_remaining = tmpl.pickup.length;
                }
                return;
            }
            // The user released the animation flag with STOP; its pending
            // events still happened up to the exact authored exit threshold.
            if looped && cancel_exit.is_some_and(|exit| elapsed >= exit) {
                job.stage = Stage::End;
                job.sequence = if unloading {
                    tmpl.unload_end.clone()
                } else {
                    tmpl.reload_end.clone()
                };
                job.next = 0;
                job.started = now;
                continue;
            }
            // The unload loop's empty-chamber transition fires before the clip
            // ends. Check it after this iteration's authoritative Pump event.
            if looped
                && unloading
                && chambered == 0
                && elapsed >= job.sequence.length * tmpl.unload_empty_exit
            {
                job.stage = Stage::End;
                job.sequence = tmpl.unload_end.clone();
                job.next = 0;
                job.started = now;
                continue;
            }
            // The one- and two-shell clips both have an early empty-reserve
            // exit. If one shell remains, loadTwo switches at its normal
            // boundary, not halfway through its current sequence.
            let load_exit = match stage {
                Stage::LoadOne => Some(tmpl.load_one_full_exit),
                Stage::LoadTwo => Some(tmpl.load_two_full_exit),
                _ => None,
            };
            if looped
                && loadable == 0
                && load_exit.is_some_and(|exit| elapsed >= job.sequence.length * exit)
            {
                job.stage = Stage::End;
                job.sequence = tmpl.reload_end.clone();
                job.next = 0;
                job.started = now;
                continue;
            }
            if finished && (stage == Stage::Start || looped) {
                let (next_stage, sequence) = if job.cancelled && job.cancel_wait_next_loop {
                    // Already passed the conditional exit in this looping state.
                    // Keep the same state through the next threshold.
                    job.cancel_wait_next_loop = false;
                    (
                        stage,
                        match stage {
                            Stage::LoadOne => &tmpl.load_one,
                            Stage::LoadTwo => &tmpl.load_two,
                            Stage::UnloadLoop => &tmpl.unload_loop,
                            _ => unreachable!("cancel wait is only set for looping stages"),
                        },
                    )
                } else if unloading {
                    if stage == Stage::Start || chambered > 0 || tube > 0 {
                        (Stage::UnloadLoop, &tmpl.unload_loop)
                    } else {
                        (Stage::End, &tmpl.unload_end)
                    }
                } else if job.cancelled || loadable == 0 {
                    (Stage::End, &tmpl.reload_end)
                } else if loadable == 1 || stage == Stage::LoadOne {
                    (Stage::LoadOne, &tmpl.load_one)
                } else {
                    (Stage::LoadTwo, &tmpl.load_two)
                };
                job.stage = next_stage;
                job.sequence = sequence.clone();
                job.next = 0;
                job.started = now;
                continue;
            }
            if finished && matches!(stage, Stage::End | Stage::ReloadPickup) {
                self.reload = None;
                if !was_cancelled {
                    out.push(Effect::ReloadPhase {
                        phase: 1,
                        unloading,
                    });
                }
                self.emit_stop(tmpl, now, out);
                // `DBB_reloadEnd` chains into the first-draw pump when nothing is chambered.
                if !unloading && chambered == 0 && tube > 0 {
                    self.schedule_pumping(
                        tmpl,
                        table,
                        code,
                        ctx,
                        0,
                        PumpScheduleSource::Authoritative,
                        out,
                    );
                }
                return;
            }
            return;
        }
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
mod tests {
    use super::*;

    struct EmptyReserve;

    impl AmmoBank for EmptyReserve {
        fn ammo(&self, _: i32) -> u16 {
            0
        }

        fn add_ammo(&mut self, _: i32, _: i32) {
            panic!("stopping an animation must not change reserve ammo");
        }
    }

    struct Reserve(i32);
    impl AmmoBank for Reserve {
        fn ammo(&self, _: i32) -> u16 {
            self.0 as u16
        }
        fn add_ammo(&mut self, _: i32, delta: i32) {
            self.0 += delta;
            assert!(self.0 >= 0);
        }
    }

    fn reload_command(
        state: &mut State,
        template: &Template,
        now: f64,
        bank: &mut Reserve,
    ) -> Vec<Effect> {
        let mut out = Vec::new();
        assert!(
            state
                .on_command(
                    template,
                    &AttachmentTable::default(),
                    &inaccuracy::Template::default(),
                    &mut inaccuracy::State::default(),
                    &audio_penalty::Template::default(),
                    &mut audio_penalty::State,
                    1,
                    crate::inventory::item::GUN_SHOTGUN,
                    0,
                    template.reloader,
                    &mut NetworkReader::new(&[reloader::RELOAD]),
                    bank,
                    &OwnerContext::default(),
                    now,
                    &mut out,
                )
                .unwrap()
        );
        out
    }

    #[test]
    fn shotgun_rapid_reload_opens_at_pump_timer_not_animation_tail() {
        let template = Template {
            reloader: 7,
            capacity: 6,
            ..Template::default()
        };
        let mut s = State {
            magazine: 3,
            chambered: 2,
            cocked: 2,
            pump_remaining: 0.001,
            pump_job: Some(Job {
                kind: JobKind::Chamber,
                started: 0.0,
                speed: 1.0,
                rate_parameter: RateParameter::Constant,
                sequence: Sequence {
                    length: 0.5333,
                    ..Sequence::default()
                },
                next: 0,
                chamber_after: false,
            }),
            ..State::default()
        };
        let mut bank = Reserve(3);
        let early = reload_command(&mut s, &template, 0.399, &mut bank);
        assert!(early.iter().any(|e| matches!(e, Effect::Rpc { to: To::Owner, payload } if payload == &[7, reloader::REQUEST_REJECTED])));
        assert!(s.reload.is_none());

        assert!((s.post_cancel_until - 1.099).abs() < 1e-6);
        // Separate successful pump-timer scenario from the rejected command's
        // stock post-STOP rate limiter.
        s.post_cancel_until = 0.0;
        s.pump_remaining = 0.0;
        let admitted = reload_command(&mut s, &template, 0.401, &mut bank);
        assert!(admitted.iter().any(|e| matches!(
            e,
            Effect::ReloadPhase {
                phase: 0,
                unloading: false
            }
        )));
        assert_eq!(s.reload.as_ref().unwrap().started, 0.401);
        let retry = reload_command(&mut s, &template, 0.402, &mut bank);
        assert!(
            matches!(retry.as_slice(), [Effect::Rpc { to: To::Owner, payload }] if payload == &[7, reloader::REQUEST_REJECTED])
        );
        assert_eq!(s.reload.as_ref().unwrap().started, 0.401);
        assert_eq!((s.chambered, s.magazine_ammo(), bank.0), (2, 2, 3));
    }

    fn pull(state: &mut State, tmpl: &Template, out: &mut Vec<Effect>) {
        use crate::waypoints::RelativePosition;
        state.pull_trigger(
            tmpl,
            &AttachmentTable::default(),
            &inaccuracy::Template::default(),
            &mut inaccuracy::State::default(),
            1,
            crate::inventory::item::GUN_SHOTGUN,
            0,
            &OwnerContext::default(),
            Backtrack {
                owner_position: RelativePosition::NONE,
                owner_rotation: [0.0, 0.0, 0.0, 1.0],
                target: 0,
                target_position: RelativePosition::NONE,
                created: 0.0,
            },
            out,
        );
    }

    #[test]
    fn shotgun_live_trigger_schedule_omits_only_predicted_owner_echo() {
        for shots in [1, 2] {
            let tmpl = Template {
                action: 2,
                barrels: 2,
                shots_per_pull: shots,
                cooldown_after_shot: 0.167,
                ..Template::default()
            };
            let mut s = State {
                magazine: 3,
                chambered: shots,
                cocked: shots,
                ..State::default()
            };
            let mut out = Vec::new();
            pull(&mut s, &tmpl, &mut out);
            assert!(s.pump_scheduled);
            assert!((s.pump_delay - shots as f32 * 0.167).abs() < 1e-6);
            assert_eq!(
                (s.chambered, s.cocked, s.spent_shells),
                (0, 0, shots as usize)
            );
            assert_eq!(s.magazine_ammo(), 2);
            let schedules: Vec<_> = out
                .iter()
                .filter_map(|e| match e {
                    Effect::Rpc { to, payload }
                        if payload.starts_with(&[2, msg::SCHEDULE_PUMP]) =>
                    {
                        Some((*to, payload.as_slice()))
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(
                schedules,
                vec![(To::AllButOwner, &[2, msg::SCHEDULE_PUMP, shots as u8][..])]
            );
            assert!(out.iter().any(|e| matches!(e, Effect::Rpc { to: To::All, payload } if payload == &[2, msg::RESYNC_ONE, 0, 0])));
            assert!(
                out.iter()
                    .any(|e| matches!(e, Effect::Shot(shot) if shot.bullets == shots))
            );
        }
    }

    #[test]
    fn shotgun_authoritative_reload_recovery_keeps_owner_schedule() {
        // Legacy fixture without the reload-pickup chain or Stop event uses
        // an authoritative zero-delay pump after the end clip. No local
        // trigger prediction can be assumed on this path.
        let tmpl = Template {
            action: 2,
            reloader: 7,
            capacity: 6,
            ..Template::default()
        };
        let mut s = State {
            magazine: 3,
            reload: Some(ReloadJob {
                unloading: false,
                cancelled: false,
                cancel_wait_next_loop: false,
                stage: Stage::End,
                started: 0.0,
                speed: 1.0,
                sequence: Sequence {
                    length: 0.1,
                    ..Sequence::default()
                },
                next: 0,
            }),
            ..State::default()
        };
        let mut out = Vec::new();
        s.update_reload(
            &tmpl,
            &AttachmentTable::default(),
            1,
            0,
            &mut EmptyReserve,
            &OwnerContext::default(),
            0.11,
            &mut out,
        );
        assert!(s.reload.is_none() && s.pump_scheduled);
        assert_eq!(s.pump_delay, 0.0);
        assert_eq!(s.magazine_ammo(), 2);
        assert!(out.iter().any(|e| matches!(e, Effect::Rpc { to: To::All, payload } if payload == &[2, msg::SCHEDULE_PUMP, 0])));
    }

    #[test]
    fn shotgun_final_dry_hammer_schedules_zero_delay_pump_without_shell_clutter() {
        let tmpl = Template {
            action: 2,
            barrels: 2,
            shots_per_pull: 1,
            shell_clutter: vec![vec![6], vec![6]],
            ..Template::default()
        };
        let mut s = State {
            magazine: 3,
            cocked: 1,
            ..State::default()
        };
        let mut out = Vec::new();
        pull(&mut s, &tmpl, &mut out);
        assert!(s.pump_scheduled);
        assert_eq!(s.pump_delay, 0.0);
        assert!(
            matches!(out.first(), Some(Effect::Rpc { to: To::All, payload }) if payload == &[2, msg::SCHEDULE_PUMP, 0])
        );
        assert!(!out.iter().any(|e| matches!(e, Effect::Shot(_))));
        assert_eq!(s.spent_shells, 0);
        out.clear();
        s.pump(&tmpl, 1, &mut EmptyReserve, &mut out);
        assert_eq!((s.chambered, s.magazine_ammo()), (2, 0));
        assert!(
            !out.iter()
                .any(|e| matches!(e, Effect::DropMagazineClutter { .. }))
        );
    }

    #[test]
    fn shotgun_pump_emits_only_spent_shells_before_chamber_and_tube_sync() {
        let tmpl = Template {
            action: 2,
            magazine: 11,
            barrels: 2,
            shots_per_pull: 1,
            shell_clutter: vec![vec![6], vec![6]],
            ..Template::default()
        };
        for fired in [1, 2] {
            let mut s = State {
                magazine: 5,
                chambered: 2,
                cocked: 2,
                ..State::default()
            };
            let mut bank = Reserve(0);
            let mut out = Vec::new();
            for _ in 0..fired {
                pull(&mut s, &tmpl, &mut out);
            }
            assert_eq!(s.spent_shells, fired as usize);
            assert!(
                !out.iter()
                    .any(|e| matches!(e, Effect::DropMagazineClutter { .. }))
            );
            out.clear();
            s.pump(&tmpl, 1, &mut bank, &mut out);
            let count = out
                .iter()
                .take_while(|e| matches!(e, Effect::DropMagazineClutter { sync_id: 6 }))
                .count();
            assert_eq!(count, fired as usize);
            assert_eq!((s.chambered, s.magazine_ammo(), bank.0), (2, 2, 2 - fired));
            assert_eq!(s.spent_shells, 0);
            assert!(matches!(out.last_chunk::<2>().unwrap(), [
                Effect::Rpc { payload: chamber, .. },
                Effect::Rpc { payload: tube, .. }
            ] if chamber == &[2, msg::RESYNC_ONE, 2, 2] && tube.first() == Some(&11)));
            out.clear();
            s.pump(&tmpl, 1, &mut bank, &mut out);
            assert!(
                !out.iter()
                    .any(|e| matches!(e, Effect::DropMagazineClutter { .. }))
            );
        }
    }

    #[test]
    fn shotgun_two_barrel_animation_rpc_is_high_to_low() {
        let tmpl = Template {
            action: 2,
            barrels: 2,
            shots_per_pull: 2,
            ..Template::default()
        };
        let mut s = State {
            chambered: 2,
            cocked: 2,
            ..State::default()
        };
        let mut out = Vec::new();
        pull(&mut s, &tmpl, &mut out);
        assert!(out.iter().any(|e| matches!(e, Effect::Rpc { to: To::AllButOwner, payload } if payload == &[2, msg::SHOOT, 1, 0])));
        assert!(
            out.iter()
                .any(|e| matches!(e, Effect::Shot(shot) if shot.bullets == 2))
        );
        assert_eq!((s.chambered, s.cocked, s.spent_shells), (0, 0, 2));
    }

    #[test]
    #[ignore = "requires the privately extracted PB2 shotgun shell projection"]
    fn shotgun_admitted_pb2_projection_parses_and_emits_shell_clutter() {
        let path = std::env::var_os("SLRUSTED_PB2_SHOTGUN_ITEMS")
            .expect("set SLRUSTED_PB2_SHOTGUN_ITEMS to the hash-verified overlay");
        let fixture: serde_json::Value =
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let item = fixture["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["prefab"] == "GunShotgun")
            .unwrap();
        let raw: RawFirearm = serde_json::from_value(item["firearm"].clone()).unwrap();
        let tmpl = Template::parse(crate::inventory::item::GUN_SHOTGUN, &raw, &item["fields"])
            .expect("admitted PB2 shotgun template");
        assert_eq!(tmpl.shell_clutter, vec![vec![6], vec![6]]);
        assert!((tmpl.load_one_full_exit - 0.8).abs() < 1e-6);
        assert!((tmpl.load_two_full_exit - 0.8).abs() < 1e-6);
        assert!((tmpl.load_one_cancel_exit - 0.8).abs() < 1e-6);
        assert!((tmpl.load_two_cancel_exit - 0.8).abs() < 1e-6);
        assert!((tmpl.unload_cancel_exit - 0.58399624).abs() < 1e-6);
        assert!(
            tmpl.pickup
                .events
                .iter()
                .any(|(t, op)| (*t - 1.44).abs() < 1e-6 && *op == Op::Equip)
        );
        assert!(
            tmpl.equip
                .events
                .iter()
                .any(|(t, op)| (*t - 0.48).abs() < 1e-6 && *op == Op::Equip)
        );
        let mut s = State {
            magazine: 5,
            chambered: 2,
            cocked: 2,
            ..State::default()
        };
        let mut out = Vec::new();
        pull(&mut s, &tmpl, &mut out);
        pull(&mut s, &tmpl, &mut out);
        assert_eq!(s.spent_shells, 2);
        out.clear();
        s.pump(&tmpl, 1, &mut EmptyReserve, &mut out);
        assert!(matches!(
            &out[..2],
            [
                Effect::DropMagazineClutter { sync_id: 6 },
                Effect::DropMagazineClutter { sync_id: 6 },
            ]
        ));
        assert_eq!((s.chambered, s.magazine_ammo()), (2, 2));
    }

    fn load_template() -> Template {
        Template {
            reloader: 7,
            capacity: 10,
            load_one: Sequence {
                events: vec![(0.55, Op::LoadAmmo(1))],
                length: 1.0,
                loop_clip: true,
            },
            load_two: Sequence {
                events: vec![(0.35, Op::LoadAmmo(1)), (0.65, Op::LoadAmmo(1))],
                length: 1.0,
                loop_clip: true,
            },
            load_one_full_exit: 0.8,
            load_two_full_exit: 0.8,
            load_one_cancel_exit: 0.8,
            load_two_cancel_exit: 0.8,
            reload_end: Sequence {
                length: 0.4,
                ..Sequence::default()
            },
            ..Template::default()
        }
    }

    fn begin_load(tmpl: &Template, stage: Stage) -> State {
        State {
            magazine: 1,
            chambered: 2,
            reload: Some(ReloadJob {
                unloading: false,
                cancelled: false,
                cancel_wait_next_loop: false,
                stage,
                started: 0.0,
                speed: 1.0,
                sequence: if stage == Stage::LoadOne {
                    tmpl.load_one.clone()
                } else {
                    tmpl.load_two.clone()
                },
                next: 0,
            }),
            ..State::default()
        }
    }

    fn advance(s: &mut State, tmpl: &Template, now: f64, bank: &mut Reserve) {
        s.update_reload(
            tmpl,
            &AttachmentTable::default(),
            1,
            0,
            bank,
            &OwnerContext::default(),
            now,
            &mut Vec::new(),
        );
    }

    #[test]
    fn shotgun_one_shell_uses_authored_early_exit() {
        let tmpl = load_template();
        let mut s = begin_load(&tmpl, Stage::LoadOne);
        let mut bank = Reserve(1);
        advance(&mut s, &tmpl, 0.79, &mut bank);
        assert_eq!(s.reload.as_ref().unwrap().stage, Stage::LoadOne);
        assert_eq!((s.magazine_ammo(), bank.0), (1, 0));
        advance(&mut s, &tmpl, 0.81, &mut bank);
        assert_eq!(s.reload.as_ref().unwrap().stage, Stage::End);
    }

    #[test]
    fn shotgun_two_shell_finishes_current_clip_before_switching_to_one() {
        let tmpl = load_template();
        // Five shells require two complete double insertions and one single.
        let mut s = begin_load(&tmpl, Stage::LoadTwo);
        let mut bank = Reserve(5);
        for now in [0.36, 0.66, 1.0, 1.36, 1.66, 1.99] {
            advance(&mut s, &tmpl, now, &mut bank);
        }
        assert_eq!((s.magazine_ammo(), bank.0), (4, 1));
        assert_eq!(s.reload.as_ref().unwrap().stage, Stage::LoadTwo);
        advance(&mut s, &tmpl, 2.0, &mut bank);
        assert_eq!(s.reload.as_ref().unwrap().stage, Stage::LoadOne);
        advance(&mut s, &tmpl, 2.56, &mut bank);
        assert_eq!((s.magazine_ammo(), bank.0), (5, 0));
    }

    #[test]
    fn shotgun_cancel_keeps_authored_pending_insertion_until_loop_exit() {
        let tmpl = load_template();
        let mut s = begin_load(&tmpl, Stage::LoadTwo);
        let mut bank = Reserve(5);
        advance(&mut s, &tmpl, 0.36, &mut bank);
        assert_eq!((s.magazine_ammo(), bank.0), (1, 4));
        let mut out = Vec::new();
        stop_at(&mut s, &tmpl, 0.40, &mut out);
        assert!(s.reload.as_ref().unwrap().cancelled);
        assert_eq!(s.reload.as_ref().unwrap().stage, Stage::LoadTwo);
        assert_eq!(
            s.post_cancel_until, 0.0,
            "STOP command only clears animation flags"
        );
        advance(&mut s, &tmpl, 0.66, &mut bank);
        assert_eq!((s.magazine_ammo(), bank.0), (2, 3));
        advance(&mut s, &tmpl, 0.79, &mut bank);
        assert_eq!(s.reload.as_ref().unwrap().stage, Stage::LoadTwo);
        advance(&mut s, &tmpl, 0.81, &mut bank);
        assert_eq!(s.reload.as_ref().unwrap().stage, Stage::End);
        advance(&mut s, &tmpl, 1.22, &mut bank);
        assert!(s.reload.is_none());
        assert!((s.post_cancel_until - 1.92).abs() < 1e-6);
        assert!(reload_command(&mut s, &tmpl, 1.3, &mut bank).is_empty());
        assert!(s.reload.is_none());
        assert_eq!((s.magazine_ammo(), bank.0), (2, 3));
    }

    #[test]
    fn shotgun_cancel_after_loop_exit_waits_for_next_authored_exit() {
        let tmpl = load_template();
        let mut s = begin_load(&tmpl, Stage::LoadTwo);
        let mut bank = Reserve(6);
        advance(&mut s, &tmpl, 0.9, &mut bank);
        assert_eq!((s.magazine_ammo(), bank.0), (2, 4));
        stop_at(&mut s, &tmpl, 0.91, &mut Vec::new());
        advance(&mut s, &tmpl, 0.99, &mut bank);
        assert_eq!(s.reload.as_ref().unwrap().stage, Stage::LoadTwo);
        advance(&mut s, &tmpl, 1.0, &mut bank);
        advance(&mut s, &tmpl, 1.67, &mut bank);
        assert_eq!((s.magazine_ammo(), bank.0), (4, 2));
        advance(&mut s, &tmpl, 1.81, &mut bank);
        assert_eq!(s.reload.as_ref().unwrap().stage, Stage::End);
    }

    fn advance_equip(s: &mut State, tmpl: &Template, now: f64, bank: &mut Reserve) -> Vec<Effect> {
        let mut out = Vec::new();
        s.equip_update(
            tmpl,
            &AttachmentTable::default(),
            &inaccuracy::Template::default(),
            &mut inaccuracy::State::default(),
            &audio_penalty::Template::default(),
            &mut audio_penalty::State,
            1,
            crate::inventory::item::GUN_SHOTGUN,
            0,
            bank,
            &OwnerContext::default(),
            now,
            &mut out,
        );
        out
    }

    #[test]
    fn shotgun_draw_busy_follows_equip_event_not_pickup_clip_tail() {
        let tmpl = Template {
            reloader: 7,
            capacity: 6,
            barrels: 2,
            pickup: Sequence {
                length: 1.92,
                events: vec![(0.8, Op::Pump), (1.44, Op::Equip), (1.44, Op::Stop)],
                ..Sequence::default()
            },
            equip: Sequence {
                length: 0.8,
                events: vec![(0.48, Op::Equip)],
                ..Sequence::default()
            },
            ..Template::default()
        };
        let mut s = State {
            magazine: 5,
            ..State::default()
        };
        let mut bank = Reserve(3);
        s.on_equipped(
            &tmpl,
            &AttachmentTable::default(),
            1,
            0,
            &OwnerContext::default(),
            0.0,
            &mut Vec::new(),
        );
        assert!(s.busy());
        let early = reload_command(&mut s, &tmpl, 0.2, &mut bank);
        assert!(early.iter().any(|e| matches!(e, Effect::Rpc { to: To::Owner, payload } if payload == &[7, reloader::REQUEST_REJECTED])));
        advance_equip(&mut s, &tmpl, 0.81, &mut bank);
        assert_eq!((s.chambered, s.magazine_ammo()), (2, 2));
        assert!(s.busy());
        let complete = advance_equip(&mut s, &tmpl, 1.45, &mut bank);
        assert!(!s.busy());
        assert!(s.pump_idle());
        assert!(s.pump_job.is_some(), "visual tail still plays");
        assert!(complete.iter().any(
            |e| matches!(e, Effect::Rpc { to: To::All, payload } if payload == &[7, reloader::STOP])
        ));
        assert!((s.post_cancel_until - 2.15).abs() < 1e-6);

        s.on_holstered(&tmpl, 1, &mut Vec::new());
        s.on_equipped(
            &tmpl,
            &AttachmentTable::default(),
            1,
            0,
            &OwnerContext::default(),
            3.0,
            &mut Vec::new(),
        );
        assert!(s.busy());
        advance_equip(&mut s, &tmpl, 3.47, &mut bank);
        assert!(s.busy());
        let ordinary = advance_equip(&mut s, &tmpl, 3.49, &mut bank);
        assert!(!s.busy());
        assert!(
            !ordinary.iter().any(
                |e| matches!(e, Effect::Rpc { payload, .. } if payload == &[7, reloader::STOP])
            )
        );
        assert_eq!((s.chambered, s.magazine_ammo(), bank.0), (2, 2, 3));
    }

    #[test]
    fn shotgun_shell_metadata_requires_all_slots_and_a_clutter_target() {
        use serde_json::json;
        let raw: RawFirearm = serde_json::from_value(json!({"subcomponents": [
            {"script":"InventorySystem.Items.Firearms.Modules.PumpActionModule","fields":{
                "_numberOfBarrels":2, "server_shell_clutter":[[1],[1]]
            }},
            {"script":"InventorySystem.Items.Firearms.Modules.ClutterDroppingModule","fields":{}},
            {"script":"InventorySystem.Items.Firearms.Modules.MagazineModule","fields":{}}
        ]}))
        .unwrap();
        assert_eq!(shell_clutter_targets(&raw, 0), Some(vec![vec![1], vec![1]]));
        let mut raw = raw;
        raw.subcomponents[0].fields["server_shell_clutter"] = json!([[1], [2]]);
        assert_eq!(shell_clutter_targets(&raw, 0), None);
        raw.subcomponents[0].fields["server_shell_clutter"] = json!([[1]]);
        assert_eq!(shell_clutter_targets(&raw, 0), None);
        raw.subcomponents[0].fields["server_shell_clutter"] = serde_json::Value::Null;
        assert_eq!(shell_clutter_targets(&raw, 0), None);
    }

    #[test]
    fn shotgun_ordinary_pump_resyncs_chambers_before_tube() {
        let template = Template {
            action: 2,
            magazine: 11,
            barrels: 2,
            ..Template::default()
        };
        let serial = 0x1234;
        let mut state = State {
            magazine: 9, // Eight shells plus the installed-magazine marker.
            ..State::default()
        };
        let mut out = Vec::new();

        state.pump(&template, serial, &mut EmptyReserve, &mut out);

        assert_eq!((state.chambered(), state.magazine_ammo()), (2, 6));
        assert!(matches!(
            out.as_slice(),
            [
                Effect::Rpc { to: To::All, payload: chambers },
                Effect::Rpc { to: To::All, payload: tube }
            ] if chambers == &[2, msg::RESYNC_ONE, 2, 2]
                && tube == &[11, 0x34, 0x12, 7, 0, 0, 0]
        ));
    }
    #[test]
    fn shotgun_stop_after_reload_still_clears_client_animation() {
        let template = Template {
            reloader: 7,
            ..Template::default()
        };
        let mut state = State {
            late_stop_pending: true,
            reload: Some(ReloadJob {
                unloading: false,
                cancelled: false,
                cancel_wait_next_loop: false,
                stage: Stage::End,
                started: 1.0,
                speed: 1.0,
                sequence: Sequence {
                    length: 0.1,
                    ..Sequence::default()
                },
                next: 0,
            }),
            ..State::default()
        };
        let mut out = Vec::new();
        state.update_reload(
            &template,
            &AttachmentTable::default(),
            1,
            0,
            &mut EmptyReserve,
            &OwnerContext::default(),
            1.5,
            &mut out,
        );
        assert!(state.reload.is_none());
        assert!(matches!(
            out.as_slice(),
            [
                Effect::ReloadPhase { phase: 1, unloading: false },
                Effect::Rpc { to: To::All, payload },
            ] if payload == &[template.reloader, reloader::STOP]
        ));
        out.clear();
        stop(&mut state, &template, &mut out);
        assert!(matches!(
            out.as_slice(),
            [Effect::Rpc { to: To::All, payload }]
                if payload == &[template.reloader, reloader::CUSTOM, reloader::STOP_ANIMATIONS]
        ));
        assert!(state.reload.is_none());
        assert!((state.post_cancel_until - 2.2).abs() < 1e-6);

        out.clear();
        stop(&mut state, &template, &mut out);
        assert!(
            out.is_empty(),
            "idle duplicates must not elicit another broadcast"
        );
    }

    fn stop(state: &mut State, template: &Template, out: &mut Vec<Effect>) {
        stop_at(state, template, 2.0, out);
    }

    fn stop_at(state: &mut State, template: &Template, now: f64, out: &mut Vec<Effect>) {
        let handled = state
            .on_command(
                template,
                &AttachmentTable::default(),
                &inaccuracy::Template::default(),
                &mut inaccuracy::State::default(),
                &audio_penalty::Template::default(),
                &mut audio_penalty::State,
                1,
                crate::inventory::item::GUN_SHOTGUN,
                0,
                template.reloader,
                &mut NetworkReader::new(&[reloader::STOP]),
                &mut EmptyReserve,
                &OwnerContext::default(),
                now,
                out,
            )
            .unwrap();
        assert!(handled);
    }
}
