//! Firearms with an automatic action (`AutomaticActionModule`, `MagazineModule`,
//! `AnimationTriggerReloaderModule`, `SingleBulletHitscan`): the COM-15/18/45, FSP-9, Crossvec,
//! E-11-SR, AK, Logicer, FR-MG-0 and A7.
//!
//! The item's subcomponents talk through `AutosyncMessage`s: a sync id (the subcomponent's index
//! in `AllSubcomponents`) and its own bytes. The server side of the original runs the weapon's
//! animator and acts on animation events (removing and inserting the magazine, chambering);
//! here the events of each animation state are scheduled at their frame times instead, the
//! states picked by what their events do. Attachments apply their parameters (damage,
//! penetration, magazine size, fire rate, reload and draw speed). Not ported: other inaccuracy
//! sources than the bullet's own, impact effects, spectator animation sync.

use std::collections::{HashMap, VecDeque};

use mirror_proto::{NetworkReader, NetworkWriter, ReadError};
use serde::Deserialize;

use crate::fpc::read_player_id;
use crate::waypoints::RelativePosition;

pub const AUTOSYNC_MESSAGE: &str = "InventorySystem.Items.Autosync.AutosyncMessage";
pub const ATTACHMENT_CODE: &str =
    "InventorySystem.Items.Firearms.Attachments.AttachmentCodeSync+AttachmentCodeMessage";
pub const ATTACHMENT_CODE_PACK: &str =
    "InventorySystem.Items.Firearms.Attachments.AttachmentCodeSync+AttachmentCodePackMessage";
pub const ATTACHMENTS_PREFERENCE: &str =
    "InventorySystem.Items.Firearms.Attachments.AttachmentsSetupPreference";

/// `FullAutoShotsQueue.NetworkShootRequestTimeout`.
const SHOT_TIMEOUT: f64 = 0.22;

/// `AttachmentParam`.
pub mod param {
    pub const DAMAGE_MULTIPLIER: usize = 2;
    pub const PENETRATION_MULTIPLIER: usize = 3;
    pub const FIRE_RATE_MULTIPLIER: usize = 4;
    pub const BULLET_INACCURACY_MULTIPLIER: usize = 7;
    pub const DRAW_SPEED_MULTIPLIER: usize = 10;
    pub const MAGAZINE_CAPACITY_MODIFIER: usize = 12;
    pub const RELOAD_SPEED_MULTIPLIER: usize = 20;
    /// `AttachmentParameterDefinition` mixing: additive parameters (the rest are percentages;
    /// `ShotClipIdOverride`, 15, overrides).
    pub(super) fn additive(p: usize) -> bool {
        matches!(p, 12..=14 | 21)
    }
}

/// `ItemAddReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddReason {
    AdminCommand,
    StartingItem,
    MapPickup,
}

/// What an animation event does on the server.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Op {
    RemoveMagazine,
    InsertMagazine,
    InsertEmptyMagazine,
    LoadAmmo(i32),
    CycleAction,
    UnloadChambered,
    LockBolt,
    Stop,
    Equip,
}

impl Op {
    fn parse(method: &str, int: i32, mode: i32) -> Option<Op> {
        Some(match method {
            "ServerRemoveMagazine" => Op::RemoveMagazine,
            "ServerInsertMagazine" => Op::InsertMagazine,
            "ServerInsertEmptyMagazine" => Op::InsertEmptyMagazine,
            // PersistentListenerMode.Int is 3.
            "ServerLoadAmmoFromInventory" => Op::LoadAmmo(if mode == 3 { int } else { i32::MAX }),
            "ServerCycleAction" => Op::CycleAction,
            "ServerUnloadChambered" => Op::UnloadChambered,
            "ServerLockBolt" => Op::LockBolt,
            "StopReloadingAndUnloading" => Op::Stop,
            "Equip" => Op::Equip,
            _ => return None,
        })
    }
}

/// The server events of one animation state: (seconds from the state's start, what happens),
/// and the state's length.
#[derive(Clone, Debug, Default, PartialEq)]
struct Sequence {
    events: Vec<(f32, Op)>,
    length: f32,
}

impl Sequence {
    fn has(&self, op: fn(&Op) -> bool) -> bool {
        self.events.iter().any(|(_, o)| op(o))
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Attachment {
    /// `UniqueComponentId`, what `AttachmentLink`s refer to.
    id: i64,
    slot: i64,
    /// (`AttachmentParam`, value), without UI-only ones.
    params: Vec<(usize, f32)>,
}

/// A firearm prefab.
#[derive(Clone, Debug)]
pub struct FirearmTemplate {
    pub item_type: i32,
    action: u8,
    fire_rate: f32,
    chamber_size: i32,
    open_bolt: bool,
    mag_locks_bolt: bool,
    magazine: u8,
    capacity: i32,
    pub ammo_type: i32,
    fixed_magazine: bool,
    reloader: u8,
    randomize: bool,
    pub damage: f32,
    pub penetration: f32,
    pub full_damage_distance: f32,
    pub falloff_distance: f32,
    pub inaccuracy: f32,
    attachments: Vec<Attachment>,
    reload_tactical: Option<Sequence>,
    reload_empty: Option<Sequence>,
    unload: Option<Sequence>,
    /// Loading a weapon without a magazine; with `load_chamber` for an empty chamber when the
    /// weapon has such a state (A7, COM-45), else followed by `chamber`.
    load: Option<Sequence>,
    load_chamber: Option<Sequence>,
    chamber: Option<Sequence>,
    pickup: Option<Sequence>,
    impacts: Option<ImpactEffects>,
}

/// `ImpactEffectsModule.ImpactEffectsSettings`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImpactSettings {
    /// `DecalPoolType` of bullet holes and of glass cracks.
    pub bullethole: u8,
    pub glass_crack: u8,
    pub disable_bleeding: bool,
    /// Whether a `TracerPrefab` is set (all are `HitscanBulletTracer`s).
    pub tracer: bool,
}

/// `ImpactEffectsModule`: its sync id, base settings and attachment overrides (attachment id).
#[derive(Clone, Debug, PartialEq)]
struct ImpactEffects {
    sync_id: u8,
    base: ImpactSettings,
    overrides: Vec<(i64, ImpactSettings)>,
}

fn impact_settings(v: &serde_json::Value) -> ImpactSettings {
    ImpactSettings {
        bullethole: v["BulletholeDecal"].as_u64().unwrap_or(0) as u8,
        glass_crack: v["GlassCrackDecal"].as_u64().unwrap_or(0) as u8,
        disable_bleeding: v["DisableBleeding"].as_i64().unwrap_or(0) != 0,
        tracer: v["tracer"].is_string(),
    }
}

#[derive(Deserialize)]
struct RawItems {
    items: Vec<RawItem>,
}

#[derive(Deserialize)]
struct RawItem {
    item_type: i32,
    #[serde(default)]
    firearm: Option<RawFirearm>,
}

#[derive(Deserialize)]
struct RawFirearm {
    subcomponents: Vec<RawSubcomponent>,
    events: Vec<RawEvent>,
}

#[derive(Deserialize)]
struct RawSubcomponent {
    script: String,
    #[serde(default)]
    fields: serde_json::Value,
}

#[derive(Deserialize)]
struct RawEvent {
    state: i64,
    frame: f32,
    clip: Option<RawClip>,
    calls: Vec<RawCall>,
}

#[derive(Deserialize)]
struct RawClip {
    sample_rate: f32,
    length: f32,
}

#[derive(Deserialize)]
struct RawCall {
    method: String,
    int: i32,
    mode: i32,
}

fn float(v: &serde_json::Value) -> Option<f32> {
    v.as_f64().map(|f| f as f32)
}

/// A serialized auto-property (`<Name>k__BackingField`) or field.
fn field<'a>(fields: &'a serde_json::Value, name: &str) -> &'a serde_json::Value {
    let backing = &fields[format!("<{name}>k__BackingField")];
    if backing.is_null() {
        &fields[name]
    } else {
        backing
    }
}

impl FirearmTemplate {
    fn parse(item_type: i32, raw: &RawFirearm) -> Option<Self> {
        let index = |suffix: &str| {
            raw.subcomponents
                .iter()
                .position(|s| s.script.ends_with(suffix))
        };
        let action = index(".AutomaticActionModule")?;
        let magazine = index(".MagazineModule")?;
        let reloader = index(".AnimationTriggerReloaderModule")?;
        let hitreg = index(".SingleBulletHitscan").or_else(|| index(".MultiBarrelHitscan"))?;
        let a = &raw.subcomponents[action].fields;
        let m = &raw.subcomponents[magazine].fields;
        let r = &raw.subcomponents[reloader].fields;
        let h = &raw.subcomponents[hitreg].fields;
        let attachments = raw
            .subcomponents
            .iter()
            .filter(|s| s.fields.get("_slot").is_some() && s.fields.get("_params").is_some())
            .map(|s| Attachment {
                id: field(&s.fields, "UniqueComponentId").as_i64().unwrap_or(0),
                slot: s.fields["_slot"].as_i64().unwrap_or(0),
                params: s.fields["_params"]
                    .as_array()
                    .map(|ps| {
                        ps.iter()
                            .filter(|p| p["UIOnly"].as_i64().unwrap_or(0) == 0)
                            .filter_map(|p| {
                                Some((p["Parameter"].as_u64()? as usize, float(&p["Value"])?))
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
            })
            .collect();
        // Events by animation state.
        let mut states: HashMap<i64, Sequence> = HashMap::new();
        for e in &raw.events {
            let Some(clip) = &e.clip else {
                continue;
            };
            let seq = states.entry(e.state).or_default();
            seq.length = clip.length;
            let time = e.frame / clip.sample_rate.max(1.0);
            for c in &e.calls {
                if let Some(op) = Op::parse(&c.method, c.int, c.mode) {
                    seq.events.push((time, op));
                }
            }
        }
        let mut sorted: Vec<Sequence> = states
            .into_values()
            .filter(|s| !s.events.is_empty())
            .collect();
        for s in &mut sorted {
            s.events.sort_by(|a, b| a.0.total_cmp(&b.0));
        }
        sorted.sort_by(|a, b| a.length.total_cmp(&b.length));
        let find = |pred: &dyn Fn(&Sequence) -> bool| sorted.iter().find(|s| pred(s)).cloned();
        let remove = |o: &Op| *o == Op::RemoveMagazine;
        let insert = |o: &Op| matches!(o, Op::InsertMagazine | Op::LoadAmmo(_));
        let cycle = |o: &Op| *o == Op::CycleAction;
        let unload_chambered = |o: &Op| *o == Op::UnloadChambered;
        let equip = |o: &Op| *o == Op::Equip;
        Some(Self {
            item_type,
            action: action as u8,
            fire_rate: float(field(a, "BaseFireRate")).unwrap_or(10.0),
            chamber_size: field(a, "ChamberSize").as_i64().unwrap_or(1) as i32,
            open_bolt: field(a, "OpenBolt").as_i64().unwrap_or(0) != 0,
            mag_locks_bolt: field(a, "MagLocksBolt").as_i64().unwrap_or(0) != 0,
            magazine: magazine as u8,
            capacity: m["_defaultCapacity"].as_i64().unwrap_or(0) as i32,
            ammo_type: m["_ammoType"].as_i64().unwrap_or(-1) as i32,
            fixed_magazine: m["IsFixedMagazine"].as_i64().unwrap_or(0) != 0,
            reloader: reloader as u8,
            randomize: r["_randomize"].as_i64().unwrap_or(0) != 0,
            damage: float(field(h, "BaseDamage")).unwrap_or(0.0),
            penetration: float(field(h, "BasePenetration")).unwrap_or(0.0),
            full_damage_distance: float(field(h, "FullDamageDistance")).unwrap_or(0.0),
            falloff_distance: float(field(h, "DamageFalloffDistance")).unwrap_or(1.0),
            inaccuracy: float(field(h, "BaseBulletInaccuracy")).unwrap_or(0.0),
            attachments,
            reload_empty: find(&|s| s.has(remove) && s.has(insert) && s.has(cycle)),
            reload_tactical: find(&|s| s.has(remove) && s.has(insert) && !s.has(cycle)),
            unload: find(&|s| s.has(remove) && s.has(unload_chambered) && !s.has(insert)),
            load: find(&|s| s.has(insert) && !s.has(remove) && !s.has(cycle)),
            load_chamber: find(&|s| s.has(insert) && !s.has(remove) && s.has(cycle)),
            chamber: find(&|s| s.has(cycle) && !s.has(insert) && !s.has(remove) && !s.has(equip)),
            pickup: find(&|s| s.has(equip) && s.has(cycle)),
            impacts: index(".ImpactEffectsModule").map(|i| {
                let f = &raw.subcomponents[i].fields;
                ImpactEffects {
                    sync_id: i as u8,
                    base: impact_settings(field(f, "BaseSettings")),
                    overrides: field(f, "AttachmentOverrides")
                        .as_array()
                        .map(|os| {
                            os.iter()
                                .map(|o| {
                                    (
                                        field(o, "Attachment")["Id"].as_i64().unwrap_or(0),
                                        impact_settings(field(o, "Settings")),
                                    )
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                }
            }),
        })
    }

    /// The sync ids of the action and reloader subcomponents.
    pub fn action_sync_id(&self) -> u8 {
        self.action
    }

    pub fn reloader_sync_id(&self) -> u8 {
        self.reloader
    }

    /// `ValidateAttachmentsCode`: one attachment per slot, the first of a slot by default.
    pub fn validate_code(&self, code: u32) -> u32 {
        let mut result = 0u32;
        let mut seen: Vec<i64> = Vec::new();
        for (i, a) in self.attachments.iter().enumerate().take(32) {
            if code & (1 << i) != 0 && !seen.contains(&a.slot) {
                seen.push(a.slot);
                result |= 1 << i;
            }
        }
        for (i, a) in self.attachments.iter().enumerate().take(32) {
            if !seen.contains(&a.slot) {
                seen.push(a.slot);
                result |= 1 << i;
            }
        }
        result
    }

    /// `AttachmentsValue`: the parameter mixed over the enabled attachments.
    /// `ImpactEffectsModule`: its sync id and the settings for an attachment code (the first
    /// override whose attachment is enabled, else the base settings).
    pub fn impact_effects(&self, code: u32) -> Option<(u8, Option<u8>, ImpactSettings)> {
        let fx = self.impacts.as_ref()?;
        let enabled = |id: i64| {
            self.attachments
                .iter()
                .take(32)
                .position(|a| a.id == id)
                .is_some_and(|i| code & (1 << i) != 0)
        };
        Some(match fx.overrides.iter().position(|(id, _)| enabled(*id)) {
            Some(i) => (fx.sync_id, Some(i as u8), fx.overrides[i].1),
            None => (fx.sync_id, None, fx.base),
        })
    }

    pub fn attachments_value(&self, code: u32, p: usize) -> f32 {
        let mut v = if param::additive(p) { 0.0 } else { 1.0 };
        for (i, a) in self.attachments.iter().enumerate().take(32) {
            if code & (1 << i) == 0 {
                continue;
            }
            for &(q, value) in &a.params {
                if q == p {
                    if param::additive(p) {
                        v += value;
                    } else {
                        v += value - 1.0;
                    }
                }
            }
        }
        v
    }

    fn ammo_max(&self, code: u32) -> i32 {
        self.capacity + self.attachments_value(code, param::MAGAZINE_CAPACITY_MODIFIER) as i32
    }
}

/// Firearm prefabs by item type.
#[derive(Clone, Debug, Default)]
pub struct FirearmTemplates {
    templates: HashMap<i32, FirearmTemplate>,
}

impl FirearmTemplates {
    pub fn parse(items_json: &str) -> serde_json::Result<Self> {
        let raw: RawItems = serde_json::from_str(items_json)?;
        let templates = raw
            .items
            .iter()
            .filter_map(|i| FirearmTemplate::parse(i.item_type, i.firearm.as_ref()?))
            .map(|t| (t.item_type, t))
            .collect();
        Ok(Self { templates })
    }

    pub fn get(&self, item_type: i32) -> Option<&FirearmTemplate> {
        self.templates.get(&item_type)
    }

    pub fn len(&self) -> usize {
        self.templates.len()
    }

    pub fn is_empty(&self) -> bool {
        self.templates.is_empty()
    }
}

/// Reserve ammo of a firearm's owner.
pub trait AmmoBank {
    fn ammo(&self, item_type: i32) -> u16;
    fn add_ammo(&mut self, item_type: i32, delta: i32);
}

/// `ShotBacktrackData` of a shot request.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Backtrack {
    pub owner_position: RelativePosition,
    /// The camera rotation (relative to the waypoint, which net id waypoints do not rotate).
    pub owner_rotation: [f32; 4],
    /// The player id of the primary target, 0 for none.
    pub target: i32,
    pub target_position: RelativePosition,
    pub created: f64,
}

#[derive(Clone, Copy, Debug)]
struct ShotRequest {
    predicted_reserve: u8,
    correction_version: u8,
    backtrack: Backtrack,
}

/// A shot the server fired: the hitscan runs `bullets` times from the backtracked camera.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    pub serial: u16,
    pub item_type: i32,
    pub bullets: i32,
    pub backtrack: Backtrack,
    /// Effective damage, penetration and inaccuracy with attachments.
    pub damage: f32,
    pub penetration: f32,
    pub inaccuracy: f32,
}

/// Who an Autosync RPC goes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum To {
    All,
    Owner,
    AllButOwner,
}

/// What a firearm asks for.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// An Autosync RPC of the item: the subcomponent's sync id and bytes.
    Rpc {
        to: To,
        payload: Vec<u8>,
    },
    /// `AttachmentCodeSync.ServerSetCode`.
    AttachmentCode(u32),
    /// The owner's reserve ammo changed.
    AmmoChanged,
    /// Something worth a line in the server log.
    Log(String),
    Shot(Shot),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum JobKind {
    Reload,
    Unload,
    /// Chambering after a magazine was loaded into an unloaded weapon.
    Chamber,
    /// The first draw, which cocks the weapon.
    Pickup,
}

#[derive(Clone, Debug)]
struct Job {
    kind: JobKind,
    started: f64,
    speed: f32,
    sequence: Sequence,
    next: usize,
    chamber_after: bool,
}

/// One firearm instance (by serial).
#[derive(Clone, Debug)]
pub struct Firearm {
    pub item_type: i32,
    pub code: u32,
    /// `MagazineModule.SyncData`: 0 without a magazine, else ammo + 1.
    magazine: i32,
    chambered: i32,
    cocked: bool,
    bolt_locked: bool,
    equipped: bool,
    job: Option<Job>,
    queue: VecDeque<ShotRequest>,
    /// `FullAutoRateLimiter`.
    cooldown: f32,
    last_was_ready: bool,
    last_update: Option<f64>,
}

impl Firearm {
    pub fn magazine_ammo(&self) -> i32 {
        (self.magazine - 1).max(0)
    }

    pub fn chambered(&self) -> i32 {
        self.chambered
    }

    pub fn cocked(&self) -> bool {
        self.cocked
    }

    pub fn busy(&self) -> bool {
        matches!(&self.job, Some(j) if matches!(j.kind, JobKind::Reload | JobKind::Unload | JobKind::Chamber))
    }

    fn magazine_inserted(&self) -> bool {
        self.magazine > 0
    }

    fn set_magazine_ammo(&mut self, ammo: i32) {
        if self.magazine_inserted() {
            self.magazine = ammo.max(0) + 1;
        }
    }
}

fn sub(w: &mut NetworkWriter, sync_id: u8, header: u8) {
    w.write_u8(sync_id).write_u8(header);
}

impl FirearmTemplate {
    /// `MagazineModule.ServerResyncData`.
    fn magazine_sync(&self, serial: u16, f: &Firearm) -> Effect {
        let mut w = NetworkWriter::new();
        w.write_u8(self.magazine)
            .write_u16(serial)
            .write_i32(f.magazine);
        Effect::Rpc {
            to: To::All,
            payload: w.into_bytes(),
        }
    }

    fn action_flags(&self, f: &Firearm) -> u8 {
        (f.chambered.clamp(0, 15) as u8)
            | if f.cocked { 0x10 } else { 0 }
            | if f.bolt_locked { 0x20 } else { 0 }
    }

    /// `AutomaticActionModule.ServerResync`: `RpcPublicSync`.
    fn action_sync(&self, f: &Firearm) -> Effect {
        let mut w = NetworkWriter::new();
        sub(&mut w, self.action, 1);
        w.write_u8(self.action_flags(f));
        Effect::Rpc {
            to: To::All,
            payload: w.into_bytes(),
        }
    }

    fn reloader_rpc(&self, header: u8, to: To) -> Effect {
        let mut w = NetworkWriter::new();
        sub(&mut w, self.reloader, header);
        if self.randomize && header <= 1 {
            w.write_u8(rand::random());
        }
        Effect::Rpc {
            to,
            payload: w.into_bytes(),
        }
    }

    /// `ServerCycleAction`.
    fn cycle(&self, serial: u16, f: &mut Firearm, out: &mut Vec<Effect>) {
        f.cocked = true;
        if !self.open_bolt {
            let n = f
                .magazine_ammo()
                .min(self.chamber_size - f.chambered)
                .max(0);
            f.chambered += n;
            f.set_magazine_ammo(f.magazine_ammo() - n);
            f.bolt_locked = f.chambered == 0 && self.mag_locks_bolt && f.magazine_inserted();
            out.push(self.magazine_sync(serial, f));
        }
        out.push(self.action_sync(f));
    }

    fn run(
        &self,
        serial: u16,
        f: &mut Firearm,
        op: Op,
        bank: &mut dyn AmmoBank,
        out: &mut Vec<Effect>,
    ) {
        match op {
            Op::RemoveMagazine => {
                bank.add_ammo(self.ammo_type, f.magazine_ammo());
                f.magazine = 0;
                out.push(Effect::AmmoChanged);
                out.push(self.magazine_sync(serial, f));
            }
            Op::InsertEmptyMagazine => {
                f.magazine = f.magazine.max(1);
                out.push(self.magazine_sync(serial, f));
            }
            Op::InsertMagazine => {
                f.magazine = f.magazine.max(1);
                self.load(serial, f, i32::MAX, bank, out);
            }
            Op::LoadAmmo(limit) => self.load(serial, f, limit, bank, out),
            Op::CycleAction => self.cycle(serial, f, out),
            Op::UnloadChambered => {
                bank.add_ammo(self.ammo_type, f.chambered);
                f.chambered = 0;
                out.push(Effect::AmmoChanged);
                out.push(self.action_sync(f));
            }
            Op::LockBolt => {
                f.bolt_locked = true;
                out.push(self.action_sync(f));
            }
            Op::Stop | Op::Equip => {}
        }
    }

    /// `ServerLoadAmmoFromInventory`.
    fn load(
        &self,
        serial: u16,
        f: &mut Firearm,
        limit: i32,
        bank: &mut dyn AmmoBank,
        out: &mut Vec<Effect>,
    ) {
        let room = self.ammo_max(f.code) - f.magazine_ammo();
        let n = (bank.ammo(self.ammo_type) as i32)
            .min(room)
            .min(limit)
            .max(0);
        bank.add_ammo(self.ammo_type, -n);
        f.set_magazine_ammo(f.magazine_ammo() + n);
        out.push(Effect::AmmoChanged);
        out.push(self.magazine_sync(serial, f));
    }
}

/// Every firearm on the server.
#[derive(Clone, Debug, Default)]
pub struct Firearms {
    pub templates: FirearmTemplates,
    instances: HashMap<u16, Firearm>,
}

impl Firearms {
    pub fn new(templates: FirearmTemplates) -> Self {
        Self {
            templates,
            instances: HashMap::new(),
        }
    }

    pub fn get(&self, serial: u16) -> Option<&Firearm> {
        self.instances.get(&serial)
    }

    pub fn is_firearm(&self, item_type: i32) -> bool {
        self.templates.get(item_type).is_some()
    }

    /// Attachment codes of every firearm, for `AttachmentCodePackMessage`.
    pub fn codes(&self) -> Vec<(u16, u32)> {
        self.instances.iter().map(|(s, f)| (*s, f.code)).collect()
    }

    /// The new-player sync of every firearm: (serial, item type, payload) of the magazine's and
    /// the action's `ServerOnPlayerConnected`.
    pub fn new_player_sync(&self) -> Vec<(u16, i32, Vec<u8>)> {
        let mut out = Vec::new();
        let mut by_type: HashMap<i32, Vec<(u16, &Firearm)>> = HashMap::new();
        for (s, f) in &self.instances {
            by_type.entry(f.item_type).or_default().push((*s, f));
        }
        for (t, list) in by_type {
            let Some(tmpl) = self.templates.get(t) else {
                continue;
            };
            let mut mag = NetworkWriter::new();
            mag.write_u8(tmpl.magazine);
            let mut act = NetworkWriter::new();
            sub(&mut act, tmpl.action, 5);
            for (s, f) in &list {
                mag.write_u16(*s).write_i32(f.magazine);
                act.write_u16(*s).write_u8(tmpl.action_flags(f));
            }
            out.push((0, t, mag.into_bytes()));
            out.push((0, t, act.into_bytes()));
        }
        out
    }

    /// `ServerAddItem` of a firearm: attachments (the owner's preference for personal weapons),
    /// then the magazine (`MagazineModule.OnAdded`) and the action (`OnAdded`).
    pub fn on_added(
        &mut self,
        serial: u16,
        item_type: i32,
        reason: AddReason,
        preference: u32,
        bank: &mut dyn AmmoBank,
    ) -> Vec<Effect> {
        let Some(tmpl) = self.templates.get(item_type) else {
            return Vec::new();
        };
        let mut f = Firearm {
            item_type,
            code: tmpl.validate_code(preference),
            magazine: 0,
            chambered: 0,
            cocked: false,
            bolt_locked: false,
            equipped: false,
            job: None,
            queue: VecDeque::new(),
            cooldown: 0.0,
            last_was_ready: true,
            last_update: None,
        };
        let mut out = vec![Effect::AttachmentCode(f.code)];
        if tmpl.fixed_magazine {
            f.magazine = f.magazine.max(1);
        }
        match reason {
            AddReason::AdminCommand | AddReason::MapPickup => {
                f.magazine = tmpl.ammo_max(f.code) + 1;
                out.push(tmpl.magazine_sync(serial, &f));
            }
            AddReason::StartingItem => tmpl.run(serial, &mut f, Op::InsertMagazine, bank, &mut out),
        }
        out.push(tmpl.action_sync(&f));
        self.instances.insert(serial, f);
        out
    }

    pub fn on_removed(&mut self, serial: u16) {
        self.instances.remove(&serial);
    }

    /// `Firearm.ApplyAttachmentsCode(code, reValidate: true)`.
    pub fn apply_attachment_code(&mut self, serial: u16, code: u32) -> Option<(i32, u32)> {
        let firearm = self.instances.get_mut(&serial)?;
        let template = self.templates.get(firearm.item_type)?;
        firearm.code = template.validate_code(code);
        Some((firearm.item_type, firearm.code))
    }

    /// A world pickup and its inventory item share the same serial-indexed state.
    /// Collecting it resends the current snapshot instead of running OnAdded again.
    pub fn resync(&self, serial: u16) -> Vec<Effect> {
        let Some(f) = self.instances.get(&serial) else {
            return Vec::new();
        };
        let Some(t) = self.templates.get(f.item_type) else {
            return Vec::new();
        };
        vec![
            Effect::AttachmentCode(f.code),
            t.magazine_sync(serial, f),
            t.action_sync(f),
        ]
    }

    /// The item became the held one: attachment code and magazine resync, and the first draw
    /// cocks an uncocked weapon.
    pub fn on_equipped(&mut self, serial: u16, now: f64) -> Vec<Effect> {
        let Some(f) = self.instances.get_mut(&serial) else {
            return Vec::new();
        };
        let Some(tmpl) = self.templates.get(f.item_type) else {
            return Vec::new();
        };
        f.equipped = true;
        f.queue.clear();
        f.last_update = Some(now);
        let mut out = vec![
            Effect::AttachmentCode(f.code),
            tmpl.magazine_sync(serial, f),
        ];
        if !f.cocked && f.magazine_ammo() + f.chambered > 0 {
            let speed = tmpl
                .attachments_value(f.code, param::DRAW_SPEED_MULTIPLIER)
                .max(0.05);
            let sequence = tmpl.pickup.clone().unwrap_or(Sequence {
                events: vec![(0.0, Op::CycleAction)],
                length: 0.0,
            });
            f.job = Some(Job {
                kind: JobKind::Pickup,
                started: now,
                speed,
                sequence,
                next: 0,
                chamber_after: false,
            });
        }
        out.push(tmpl.action_sync(f));
        out
    }

    /// `OnHolstered`: reloading stops, a weapon without a magazine releases its bolt.
    pub fn on_holstered(&mut self, serial: u16) -> Vec<Effect> {
        let Some(f) = self.instances.get_mut(&serial) else {
            return Vec::new();
        };
        let Some(tmpl) = self.templates.get(f.item_type) else {
            return Vec::new();
        };
        f.equipped = false;
        f.queue.clear();
        let mut out = Vec::new();
        if let Some(job) = f.job.take()
            && matches!(
                job.kind,
                JobKind::Reload | JobKind::Unload | JobKind::Chamber
            )
        {
            out.push(tmpl.reloader_rpc(2, To::All));
        }
        if !f.magazine_inserted() {
            f.bolt_locked = false;
            out.push(tmpl.action_sync(f));
        }
        out
    }

    /// An Autosync command to one of the firearm's subcomponents (`ModularAutosyncItem
    /// .ServerProcessCmd`); only while held.
    pub fn on_command(
        &mut self,
        serial: u16,
        payload: &[u8],
        bank: &mut dyn AmmoBank,
        now: f64,
    ) -> Result<Vec<Effect>, ReadError> {
        let mut r = NetworkReader::new(payload);
        let sync_id = r.read_u8()?;
        let Some(f) = self.instances.get_mut(&serial) else {
            return Ok(Vec::new());
        };
        let Some(tmpl) = self.templates.get(f.item_type) else {
            return Ok(Vec::new());
        };
        if !f.equipped {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        if sync_id == tmpl.action {
            // CmdShoot.
            if r.read_u8()? != 0 {
                return Ok(out);
            }
            let predicted_reserve = r.read_u8()?;
            let correction_version = r.read_u8()?;
            let owner_position = RelativePosition::read(&mut r)?;
            let owner_rotation = [r.read_f32()?, r.read_f32()?, r.read_f32()?, r.read_f32()?];
            let target = read_player_id(&mut r)?;
            let target_position = RelativePosition::read(&mut r)?;
            f.queue.push_back(ShotRequest {
                predicted_reserve,
                correction_version,
                backtrack: Backtrack {
                    owner_position,
                    owner_rotation,
                    target,
                    target_position,
                    created: now,
                },
            });
        } else if sync_id == tmpl.reloader {
            let header = r.read_u8()?;
            let reload = match header {
                0 => true,
                1 => false,
                _ => return Ok(out),
            };
            // IReloadUnloadValidatorModule (the magazine) and no busy module.
            let ammo_max = tmpl.ammo_max(f.code);
            let allowed = !f.busy()
                && if reload {
                    f.magazine_ammo() < ammo_max && bank.ammo(tmpl.ammo_type) > 0
                } else {
                    f.magazine_ammo() > 0
                };
            if !allowed {
                let why = if f.busy() {
                    "busy"
                } else if !reload {
                    "the magazine is empty"
                } else if f.magazine_ammo() >= ammo_max {
                    "the magazine is full"
                } else {
                    "no reserve ammo"
                };
                out.push(Effect::Log(format!(
                    "{} refused: {why} ({}/{ammo_max}, reserve {})",
                    if reload { "reload" } else { "unload" },
                    f.magazine_ammo(),
                    bank.ammo(tmpl.ammo_type)
                )));
                out.push(tmpl.reloader_rpc(3, To::Owner));
                out.push(tmpl.reloader_rpc(2, To::All));
                return Ok(out);
            }
            out.push(tmpl.reloader_rpc(header, To::All));
            out.push(Effect::Log(format!(
                "{} started ({}/{ammo_max}, reserve {})",
                if reload { "reload" } else { "unload" },
                f.magazine_ammo(),
                bank.ammo(tmpl.ammo_type)
            )));
            let speed = tmpl
                .attachments_value(f.code, param::RELOAD_SPEED_MULTIPLIER)
                .max(0.05);
            let (sequence, chamber_after) = if !reload {
                (tmpl.unload.clone(), false)
            } else if !f.magazine_inserted() {
                match &tmpl.load_chamber {
                    Some(seq) if f.chambered == 0 => (Some(seq.clone()), false),
                    _ => (tmpl.load.clone(), true),
                }
            } else if f.chambered > 0 || tmpl.reload_empty.is_none() {
                (tmpl.reload_tactical.clone(), false)
            } else {
                (tmpl.reload_empty.clone(), false)
            };
            let sequence = sequence.unwrap_or_else(|| Sequence {
                events: if reload {
                    vec![(0.0, Op::RemoveMagazine), (0.0, Op::InsertMagazine)]
                } else {
                    vec![(0.0, Op::RemoveMagazine), (0.0, Op::UnloadChambered)]
                },
                length: 0.0,
            });
            f.job = Some(Job {
                kind: if reload {
                    JobKind::Reload
                } else {
                    JobKind::Unload
                },
                started: now,
                speed,
                sequence,
                next: 0,
                chamber_after,
            });
            Self::advance(tmpl, serial, f, bank, now, &mut out);
        }
        Ok(out)
    }

    /// Runs the due events of a firearm's animation state.
    fn advance(
        tmpl: &FirearmTemplate,
        serial: u16,
        f: &mut Firearm,
        bank: &mut dyn AmmoBank,
        now: f64,
        out: &mut Vec<Effect>,
    ) {
        loop {
            let Some(job) = &mut f.job else {
                return;
            };
            let elapsed = ((now - job.started) as f32) * job.speed;
            if let Some(&(t, op)) = job.sequence.events.get(job.next) {
                if t > elapsed {
                    return;
                }
                job.next += 1;
                let kind = job.kind;
                if op == Op::Stop {
                    Self::finish(tmpl, serial, f, bank, now, out);
                    if kind != JobKind::Pickup {
                        continue;
                    }
                    return;
                }
                tmpl.run(serial, f, op, bank, out);
                continue;
            }
            if elapsed >= job.sequence.length {
                Self::finish(tmpl, serial, f, bank, now, out);
            }
            return;
        }
    }

    /// `StopReloadingAndUnloading` (or the end of the state).
    fn finish(
        tmpl: &FirearmTemplate,
        serial: u16,
        f: &mut Firearm,
        bank: &mut dyn AmmoBank,
        now: f64,
        out: &mut Vec<Effect>,
    ) {
        let Some(job) = f.job.take() else {
            return;
        };
        // A magazine loaded into a weapon with an empty chamber is followed by chambering: the
        // animators go from the load state to the chamber state on `ChamberedAmmo == 0` (whether
        // cocked or not), both reload-tagged, so the reload goes on without Stop or a new Reload,
        // which the client would play as a second reload.
        if job.chamber_after && f.chambered == 0 && f.magazine_ammo() > 0 && !tmpl.open_bolt {
            if let Some(seq) = &tmpl.chamber {
                f.job = Some(Job {
                    kind: JobKind::Chamber,
                    started: now,
                    speed: job.speed,
                    sequence: seq.clone(),
                    next: 0,
                    chamber_after: false,
                });
                Self::advance(tmpl, serial, f, bank, now, out);
                return;
            }
            tmpl.cycle(serial, f, out);
        }
        if matches!(
            job.kind,
            JobKind::Reload | JobKind::Unload | JobKind::Chamber
        ) {
            out.push(tmpl.reloader_rpc(2, To::All));
        }
    }

    /// The frame update of held firearms (`EquipUpdate`): animation events and queued shots.
    pub fn update(&mut self, serial: u16, bank: &mut dyn AmmoBank, now: f64) -> Vec<Effect> {
        let mut out = Vec::new();
        let Some(f) = self.instances.get_mut(&serial) else {
            return out;
        };
        let Some(tmpl) = self.templates.get(f.item_type) else {
            return out;
        };
        if !f.equipped {
            return out;
        }
        Self::advance(tmpl, serial, f, bank, now, &mut out);
        let dt = f.last_update.map_or(0.0, |t| (now - t) as f32);
        f.last_update = Some(now);
        // FullAutoRateLimiter.Update.
        if f.cooldown <= 0.0 {
            f.last_was_ready = true;
        } else {
            f.last_was_ready = false;
            f.cooldown -= dt;
        }
        // TryDequeue: requests older than the timeout are answered and rejected.
        let request = loop {
            if f.cooldown > 0.0 {
                return out;
            }
            let Some(req) = f.queue.pop_front() else {
                return out;
            };
            if now - req.backtrack.created < SHOT_TIMEOUT {
                break req;
            }
            out.push(Self::response(tmpl, f, &req));
            out.push(Self::rejection(tmpl, 1, 0));
        };
        if !f.cocked {
            out.push(Self::rejection(tmpl, 3, 0));
            return out;
        }
        if f.bolt_locked {
            out.push(Self::rejection(tmpl, 4, 0));
            return out;
        }
        if f.busy() {
            out.push(Self::rejection(tmpl, 2, tmpl.reloader));
            return out;
        }
        if f.chambered > 0 || (tmpl.open_bolt && f.magazine_ammo() > 0) {
            // ServerShoot.
            let fired = if tmpl.open_bolt {
                let n = f.magazine_ammo().min(tmpl.chamber_size);
                f.set_magazine_ammo(f.magazine_ammo() - n);
                n
            } else {
                std::mem::take(&mut f.chambered)
            };
            let rate = tmpl.fire_rate * tmpl.attachments_value(f.code, param::FIRE_RATE_MULTIPLIER);
            let between = 1.0 / rate.max(0.01);
            if f.last_was_ready {
                f.cooldown = between;
            } else {
                f.cooldown += between;
            }
            let mut w = NetworkWriter::new();
            sub(&mut w, tmpl.action, 3);
            w.write_u8(fired as u8);
            out.push(Effect::Rpc {
                to: To::AllButOwner,
                payload: w.into_bytes(),
            });
            tmpl.cycle(serial, f, &mut out);
            out.push(Effect::Shot(Shot {
                serial,
                item_type: f.item_type,
                bullets: fired,
                backtrack: request.backtrack,
                damage: tmpl.damage * tmpl.attachments_value(f.code, param::DAMAGE_MULTIPLIER),
                penetration: tmpl.penetration
                    * tmpl.attachments_value(f.code, param::PENETRATION_MULTIPLIER),
                inaccuracy: tmpl.inaccuracy
                    * tmpl.attachments_value(f.code, param::BULLET_INACCURACY_MULTIPLIER),
            }));
        } else {
            // Dry fire.
            f.cocked = false;
            out.push(tmpl.action_sync(f));
            let mut w = NetworkWriter::new();
            sub(&mut w, tmpl.action, 4);
            out.push(Effect::Rpc {
                to: To::All,
                payload: w.into_bytes(),
            });
        }
        out.push(Self::response(tmpl, f, &request));
        let _ = bank;
        out
    }

    /// `ServerSendResponse`: the owner's correction of its predicted ammo.
    fn response(tmpl: &FirearmTemplate, f: &Firearm, req: &ShotRequest) -> Effect {
        let mut w = NetworkWriter::new();
        sub(&mut w, tmpl.action, 2);
        let diff = req.predicted_reserve as i32 - f.magazine_ammo();
        w.write_u8(req.correction_version)
            .write_bool(f.cocked)
            .write_i16(diff as i16);
        Effect::Rpc {
            to: To::Owner,
            payload: w.into_bytes(),
        }
    }

    fn rejection(tmpl: &FirearmTemplate, reason: u8, code: u8) -> Effect {
        let mut w = NetworkWriter::new();
        sub(&mut w, tmpl.action, 6);
        w.write_u8(reason).write_u8(code);
        Effect::Rpc {
            to: To::Owner,
            payload: w.into_bytes(),
        }
    }
}

/// `AutosyncMessage`: serial, item type, length (a byte, 255 + ushort beyond) and the bytes.
pub fn write_autosync(w: &mut NetworkWriter, serial: u16, item_type: i32, payload: &[u8]) {
    w.write_u16(serial).write_u8(item_type as u8);
    let n = payload.len();
    if n < 255 {
        w.write_u8(n as u8);
    } else {
        w.write_u8(255).write_u16((n - 255) as u16);
    }
    w.write_bytes(payload);
}

/// Reads an `AutosyncMessage`: (serial, item type, payload).
pub fn read_autosync(payload: &[u8]) -> Result<(u16, i32, Vec<u8>), ReadError> {
    let mut r = NetworkReader::new(payload);
    let serial = r.read_u16()?;
    let item_type = r.read_u8()? as i32;
    let mut n = r.read_u8()? as usize;
    if n == 255 {
        n += r.read_u16()? as usize;
    }
    Ok((serial, item_type, r.read_bytes(n)?.to_vec()))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Bank(HashMap<i32, u16>);

    impl AmmoBank for Bank {
        fn ammo(&self, t: i32) -> u16 {
            self.0.get(&t).copied().unwrap_or(0)
        }
        fn add_ammo(&mut self, t: i32, delta: i32) {
            let v = self.0.entry(t).or_default();
            *v = (*v as i32 + delta).clamp(0, u16::MAX as i32) as u16;
        }
    }

    fn template() -> FirearmTemplate {
        let ev = |t: f32, op| (t, op);
        FirearmTemplate {
            item_type: 23,
            action: 0,
            fire_rate: 10.0,
            chamber_size: 1,
            open_bolt: false,
            mag_locks_bolt: false,
            magazine: 1,
            capacity: 30,
            ammo_type: 29,
            fixed_magazine: false,
            reloader: 2,
            randomize: false,
            damage: 22.3,
            penetration: 0.45,
            full_damage_distance: 20.0,
            falloff_distance: 110.0,
            inaccuracy: 0.1,
            attachments: vec![
                Attachment {
                    id: -1,
                    slot: 0,
                    params: vec![(param::MAGAZINE_CAPACITY_MODIFIER, 10.0)],
                },
                Attachment {
                    id: -2,
                    slot: 0,
                    params: vec![(param::DAMAGE_MULTIPLIER, 1.1)],
                },
                Attachment {
                    id: -3,
                    slot: 1,
                    params: vec![],
                },
            ],
            reload_tactical: Some(Sequence {
                events: vec![
                    ev(0.5, Op::RemoveMagazine),
                    ev(1.0, Op::InsertMagazine),
                    ev(2.0, Op::Stop),
                ],
                length: 3.0,
            }),
            reload_empty: Some(Sequence {
                events: vec![
                    ev(0.5, Op::RemoveMagazine),
                    ev(1.0, Op::InsertMagazine),
                    ev(1.5, Op::CycleAction),
                ],
                length: 3.0,
            }),
            unload: Some(Sequence {
                events: vec![ev(0.5, Op::RemoveMagazine), ev(1.0, Op::UnloadChambered)],
                length: 2.0,
            }),
            load: Some(Sequence {
                events: vec![ev(1.0, Op::InsertMagazine), ev(1.5, Op::Stop)],
                length: 2.0,
            }),
            load_chamber: None,
            chamber: Some(Sequence {
                events: vec![ev(0.5, Op::CycleAction), ev(1.0, Op::Stop)],
                length: 1.5,
            }),
            pickup: Some(Sequence {
                events: vec![ev(0.6, Op::CycleAction), ev(1.1, Op::Equip)],
                length: 1.6,
            }),
            impacts: Some(ImpactEffects {
                sync_id: 8,
                base: ImpactSettings {
                    bullethole: 1,
                    glass_crack: 4,
                    disable_bleeding: false,
                    tracer: true,
                },
                overrides: vec![(
                    -2,
                    ImpactSettings {
                        bullethole: 3,
                        glass_crack: 4,
                        disable_bleeding: false,
                        tracer: true,
                    },
                )],
            }),
        }
    }

    fn shoot_cmd() -> Vec<u8> {
        let mut w = NetworkWriter::new();
        w.write_u8(0).write_u8(0).write_u8(29).write_u8(0);
        RelativePosition::NONE.write(&mut w);
        for c in [0.0f32, 0.0, 0.0, 1.0] {
            w.write_f32(c);
        }
        w.write_u8(0);
        RelativePosition::NONE.write(&mut w);
        w.into_bytes()
    }

    #[test]
    fn attachments_codes_and_values() {
        let t = template();
        // The first of each slot by default; one per slot.
        assert_eq!(t.validate_code(0), 0b101);
        assert_eq!(t.validate_code(0b011), 0b101);
        assert_eq!(t.validate_code(0b010), 0b110);
        assert_eq!(t.ammo_max(0b101), 40);
        assert!((t.attachments_value(0b110, param::DAMAGE_MULTIPLIER) - 1.1).abs() < 1e-6);
        // The second attachment (id -2) overrides the impact effects.
        assert_eq!(t.impact_effects(0b101).unwrap().1, None);
        let (sync_id, over, settings) = t.impact_effects(0b110).unwrap();
        assert_eq!((sync_id, over, settings.bullethole), (8, Some(0), 3));
    }

    #[test]
    fn workstation_attachment_code_is_revalidated_before_becoming_state() {
        let mut fa = Firearms::new(FirearmTemplates {
            templates: [(23, template())].into(),
        });
        let mut bank = Bank([(29, 70u16)].into());
        fa.on_added(5, 23, AddReason::StartingItem, 0b101, &mut bank);
        assert_eq!(fa.apply_attachment_code(5, 0b011), Some((23, 0b101)));
        assert_eq!(fa.get(5).unwrap().code, 0b101);
        assert_eq!(fa.apply_attachment_code(99, 0b110), None);
    }

    #[test]
    fn load_cock_shoot_reload() {
        let mut fa = Firearms::new(FirearmTemplates {
            templates: [(23, template())].into(),
        });
        let mut bank = Bank([(29, 70u16)].into());
        // Code 0b110: no magazine extension.
        let out = fa.on_added(5, 23, AddReason::StartingItem, 0b110, &mut bank);
        assert!(out.contains(&Effect::AttachmentCode(0b110)));
        assert_eq!(fa.get(5).unwrap().magazine_ammo(), 30);
        assert_eq!(bank.ammo(29), 40);
        // The first draw cocks it.
        fa.on_equipped(5, 0.0);
        fa.update(5, &mut bank, 0.3);
        assert!(!fa.get(5).unwrap().cocked());
        fa.update(5, &mut bank, 0.7);
        let f = fa.get(5).unwrap();
        assert!(f.cocked() && f.chambered() == 1 && f.magazine_ammo() == 29);
        // Two shots queued: one now, the next after 1 / fire rate.
        fa.on_command(5, &shoot_cmd(), &mut bank, 1.0).unwrap();
        fa.on_command(5, &shoot_cmd(), &mut bank, 1.0).unwrap();
        let out = fa.update(5, &mut bank, 1.0);
        let shots = out.iter().filter(|e| matches!(e, Effect::Shot(_))).count();
        assert_eq!(shots, 1);
        assert!(
            fa.update(5, &mut bank, 1.05)
                .iter()
                .all(|e| !matches!(e, Effect::Shot(_)))
        );
        let out = fa.update(5, &mut bank, 1.11);
        assert_eq!(
            out.iter().filter(|e| matches!(e, Effect::Shot(_))).count(),
            1
        );
        assert_eq!(fa.get(5).unwrap().magazine_ammo(), 27);
        // A tactical reload (a round in the chamber): ammo back, then a fresh magazine.
        let mut reload = NetworkWriter::new();
        reload.write_u8(2).write_u8(0);
        fa.on_command(5, reload.as_bytes(), &mut bank, 2.0).unwrap();
        assert!(fa.get(5).unwrap().busy());
        fa.update(5, &mut bank, 2.6);
        assert_eq!(bank.ammo(29), 67);
        fa.update(5, &mut bank, 3.1);
        assert_eq!(fa.get(5).unwrap().magazine_ammo(), 30);
        assert_eq!(bank.ammo(29), 37);
        let out = fa.update(5, &mut bank, 4.1);
        assert!(!fa.get(5).unwrap().busy());
        assert!(
            out.iter()
                .any(|e| matches!(e, Effect::Rpc { payload, .. } if payload == &[2, 2]))
        );
    }

    /// Unloading, then reloading a cocked weapon: the load goes on into chambering as one
    /// reload (no Stop and Reload in between), and the weapon fires.
    #[test]
    fn unload_then_reload_chambers() {
        let mut fa = Firearms::new(FirearmTemplates {
            templates: [(23, template())].into(),
        });
        let mut bank = Bank([(29, 70u16)].into());
        fa.on_added(5, 23, AddReason::StartingItem, 0b110, &mut bank);
        fa.on_equipped(5, 0.0);
        fa.update(5, &mut bank, 1.0);
        assert!(fa.get(5).unwrap().cocked());
        let cmd = |header: u8| vec![2u8, header];
        fa.on_command(5, &cmd(1), &mut bank, 2.0).unwrap();
        fa.update(5, &mut bank, 4.5);
        let f = fa.get(5).unwrap();
        assert!(!f.busy() && f.chambered() == 0 && f.cocked());
        assert_eq!(bank.ammo(29), 70);
        let mut rpcs = fa.on_command(5, &cmd(0), &mut bank, 5.0).unwrap();
        let mut t = 5.0;
        while t < 9.0 {
            t += 0.1;
            rpcs.extend(fa.update(5, &mut bank, t));
        }
        let reloader: Vec<_> = rpcs
            .iter()
            .filter_map(|e| match e {
                Effect::Rpc { payload, .. } if payload[0] == 2 => Some(payload[1]),
                _ => None,
            })
            .collect();
        assert_eq!(reloader, vec![0, 2], "one reload, one stop");
        let f = fa.get(5).unwrap();
        assert!(f.chambered() == 1 && f.magazine_ammo() == 29 && !f.busy());
        fa.on_command(5, &shoot_cmd(), &mut bank, 9.0).unwrap();
        let out = fa.update(5, &mut bank, 9.0);
        assert!(out.iter().any(|e| matches!(e, Effect::Shot(_))));
    }

    #[test]
    fn autosync_round_trip() {
        let mut w = NetworkWriter::new();
        write_autosync(&mut w, 7, 23, &[1, 2, 3]);
        assert_eq!(w.as_bytes(), &[7, 0, 23, 3, 1, 2, 3]);
        assert_eq!(read_autosync(w.as_bytes()).unwrap(), (7, 23, vec![1, 2, 3]));
    }

    #[test]
    fn snapshots_keep_depleted_magazine_chamber_and_attachments() {
        let mut firearms = Firearms::new(FirearmTemplates {
            templates: HashMap::new(),
        });
        firearms.templates.templates.insert(23, template());
        firearms.on_added(
            55,
            23,
            AddReason::MapPickup,
            0b110,
            &mut Bank(HashMap::new()),
        );
        let f = firearms.instances.get_mut(&55).unwrap();
        f.magazine = 8; // seven rounds left, not a fresh magazine
        f.chambered = 1;
        f.cocked = true;
        let before = firearms.new_player_sync();
        let code = firearms.get(55).unwrap().code;
        firearms.on_holstered(55);
        let effects = firearms.resync(55);
        assert_eq!(firearms.get(55).unwrap().magazine_ammo(), 7);
        assert_eq!(firearms.get(55).unwrap().chambered(), 1);
        assert_eq!(firearms.get(55).unwrap().code, code);
        assert!(matches!(effects[0], Effect::AttachmentCode(c) if c == code));
        assert_eq!(
            firearms.new_player_sync(),
            before,
            "late join and owner transfer see identical state"
        );
    }
}
