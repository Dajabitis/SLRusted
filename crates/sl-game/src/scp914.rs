//! SCP-914 control cycle and extracted item-processor recipes.

use std::collections::HashMap;

pub mod knob {
    pub const ROUGH: u8 = 0;
    pub const COARSE: u8 = 1;
    pub const ONE_TO_ONE: u8 = 2;
    pub const FINE: u8 = 3;
    pub const VERY_FINE: u8 = 4;
    pub const COUNT: u8 = 5;
}

pub mod mode {
    pub const DROPPED: u8 = 1;
    pub const INVENTORY: u8 = 2;
    pub const HELD: u8 = 6;
    pub const DROPPED_AND_PLAYER_TELEPORT: u8 = 5;
    pub const DROPPED_AND_INVENTORY: u8 = 3;
    pub const DROPPED_AND_HELD: u8 = 7;
}

pub mod interact {
    pub const CHANGE_MODE: u8 = 0;
    pub const ACTIVATE: u8 = 1;
}

/// Code-authored ItemType outputs verified against the 14.2.9 ItemType schema.
pub mod item_type {
    pub const NONE: i32 = crate::inventory::item::NONE;
    pub const PARTICLE_DISRUPTOR: i32 = crate::inventory::item::PARTICLE_DISRUPTOR;
    pub const SCP2176: i32 = crate::inventory::item::SCP2176;
    pub const SCP1344: i32 = crate::inventory::item::SCP1344;
    pub const JAILBIRD: i32 = crate::inventory::item::JAILBIRD;
    pub const FLASHLIGHT: i32 = crate::inventory::item::FLASHLIGHT;
    pub const GUN_E11SR: i32 = crate::inventory::item::GUN_E11SR;
    pub const GRENADE_FLASH: i32 = crate::inventory::item::GRENADE_FLASH;
    pub const ADRENALINE: i32 = crate::inventory::item::ADRENALINE;
    pub const COIN: i32 = crate::inventory::item::COIN;
    pub const RADIO: i32 = crate::inventory::item::RADIO;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Config {
    pub knob_change_cooldown: f64,
    pub total_sequence_time: f64,
    pub door_close_time: f64,
    pub item_upgrade_time: f64,
    pub door_open_time: f64,
    pub mode: u8,
}

impl Config {
    pub fn from_template(
        template: &sl_proto::ObjectTemplate,
    ) -> Result<(Self, [f32; 3], Chamber, [f32; 3]), String> {
        let i = template
            .behaviour_index("Scp914.Scp914Controller")
            .ok_or("Scp914Controller component missing")?;
        let settings = &template.behaviours[i].settings;
        let number = |name: &str| {
            settings
                .get(name)
                .and_then(serde_json::Value::as_f64)
                .ok_or_else(|| {
                    format!("SCP-914 setting {name} missing; regenerate identities.json")
                })
        };
        let vec3 = |v: &serde_json::Value, key: &str| -> Result<[f32; 3], String> {
            vec3_value(
                v.get(key)
                    .ok_or_else(|| format!("SCP-914 transform missing {key}"))?,
            )
        };
        let chamber_size = vec3_value(
            settings
                .get("ChamberSize")
                .ok_or("SCP-914 ChamberSize missing; regenerate identities.json")?,
        )?;
        let intake = settings
            .get("IntakeChamber")
            .ok_or("SCP-914 IntakeChamber missing; regenerate identities.json")?;
        let output = settings
            .get("OutputChamber")
            .ok_or("SCP-914 OutputChamber missing; regenerate identities.json")?;
        let intake_pos = vec3(intake, "local_position")?;
        let intake_rot = serde_json::from_value::<[f32; 4]>(
            intake
                .get("local_rotation")
                .cloned()
                .ok_or("IntakeChamber local_rotation missing")?,
        )
        .map_err(|e| e.to_string())?;
        let output_pos = vec3(output, "local_position")?;
        let config = Self {
            knob_change_cooldown: number("KnobChangeCooldown")?,
            total_sequence_time: number("TotalSequenceTime")?,
            door_close_time: number("DoorCloseTime")?,
            item_upgrade_time: number("ItemUpgradeTime")?,
            door_open_time: number("DoorOpenTime")?,
            mode: mode::DROPPED_AND_HELD,
        };
        Ok((
            config,
            intake_pos,
            Chamber {
                local_rotation: intake_rot,
                half_extents: chamber_size.map(|v| v * 0.5),
            },
            output_pos,
        ))
    }

    pub fn validate(self) -> Result<Self, &'static str> {
        let times = [
            self.knob_change_cooldown,
            self.total_sequence_time,
            self.door_close_time,
            self.item_upgrade_time,
            self.door_open_time,
        ];
        if times.iter().any(|v| !(*v as f32).is_finite() || *v < 0.0) {
            return Err("SCP-914 timings must be finite and nonnegative");
        }
        // `Enum.TryParse<Scp914Mode>` also accepts numeric values with unnamed
        // bits; the upgrade logic only tests the named flags, so any byte passes.
        Ok(self)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Chamber {
    pub local_rotation: [f32; 4],
    pub half_extents: [f32; 3],
}

#[derive(Clone, Debug)]
pub struct Instance {
    pub net_id: u32,
    pub template: sl_proto::ObjectTemplate,
    pub behaviour_index: u8,
    pub controller: Controller,
    pub intake_position: [f32; 3],
    pub intake_rotation: [f32; 4],
    pub output_position: [f32; 3],
    pub doors: Vec<u32>,
    pub chamber: Chamber,
}

impl Instance {
    pub fn from_template(
        net_id: u32,
        template: &sl_proto::ObjectTemplate,
        root_position: [f32; 3],
        root_rotation: [f32; 4],
        doors: Vec<u32>,
        doors_open: bool,
    ) -> Result<Self, String> {
        let (config, intake_local, chamber, output_local) = Config::from_template(template)?;
        let intake_position = transform(root_position, root_rotation, intake_local);
        let output_position = transform(root_position, root_rotation, output_local);
        let intake_rotation = quat_mul(root_rotation, chamber.local_rotation);
        let initial_setting = knob::ROUGH;
        let controller =
            Controller::new(config, initial_setting, doors_open).map_err(str::to_owned)?;
        let behaviour_index = u8::try_from(
            template
                .behaviour_index("Scp914.Scp914Controller")
                .unwrap_or(usize::MAX),
        )
        .map_err(|_| "SCP-914 component index exceeds protocol range".to_owned())?;
        Ok(Self {
            net_id,
            template: template.clone(),
            behaviour_index,
            controller,
            intake_position,
            intake_rotation,
            output_position,
            doors,
            chamber,
        })
    }

    /// `Scp914Controller.ConfigMode` (`914_mode` server config).
    pub fn set_mode(&mut self, mode: u8) {
        self.controller.set_mode(mode);
    }

    pub fn contains(&self, position: [f32; 3]) -> bool {
        sub(position, self.intake_position)
            .iter()
            .zip(self.intake_half_extents())
            .all(|(p, h)| p.abs() <= h)
    }

    /// `Scp914Controller.IntakeChamberSize` supplies world-axis extents to `Physics.OverlapBox`.
    pub(crate) fn intake_half_extents(&self) -> [f32; 3] {
        let [x, y, z] = quat_rotate(self.intake_rotation, self.chamber.half_extents);
        [z.abs(), y.abs(), x.abs()]
    }

    pub fn move_to_output(&self, position: [f32; 3]) -> [f32; 3] {
        add(position, sub(self.output_position, self.intake_position))
    }
}

fn transform(position: [f32; 3], rotation: [f32; 4], local: [f32; 3]) -> [f32; 3] {
    add(position, quat_rotate(rotation, local))
}
fn vec3_value(v: &serde_json::Value) -> Result<[f32; 3], String> {
    if let Ok(a) = serde_json::from_value::<[f32; 3]>(v.clone()) {
        return Ok(a);
    }
    ["x", "y", "z"]
        .map(|k| {
            v.get(k)
                .and_then(serde_json::Value::as_f64)
                .map(|n| n as f32)
                .ok_or_else(|| format!("missing vector field {k}"))
        })
        .into_iter()
        .collect::<Result<Vec<_>, _>>()?
        .try_into()
        .map_err(|_| "invalid vector".into())
}
fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn quat_mul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}
fn quat_rotate(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let qv = [q[0], q[1], q[2]];
    let t = [
        2.0 * (qv[1] * v[2] - qv[2] * v[1]),
        2.0 * (qv[2] * v[0] - qv[0] * v[2]),
        2.0 * (qv[0] * v[1] - qv[1] * v[0]),
    ];
    [
        v[0] + q[3] * t[0] + qv[1] * t[2] - qv[2] * t[1],
        v[1] + q[3] * t[1] + qv[2] * t[0] - qv[0] * t[2],
        v[2] + q[3] * t[2] + qv[0] * t[1] - qv[1] * t[0],
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    KnobChanged { previous: u8, current: u8 },
    BeginCycle,
    CloseDoors,
    UpgradeContents { setting: u8, mode: u8 },
    OpenDoors,
    CycleFinished,
}

#[derive(Clone, Debug)]
pub struct Controller {
    config: Config,
    setting: u8,
    remaining_cooldown: f32,
    upgrading: bool,
    items_upgraded: bool,
    doors_open: bool,
}

impl Controller {
    pub fn new(
        config: Config,
        initial_setting: u8,
        doors_open: bool,
    ) -> Result<Self, &'static str> {
        let config = config.validate()?;
        if initial_setting >= knob::COUNT {
            return Err("SCP-914 knob setting is invalid");
        }
        Ok(Self {
            config,
            setting: initial_setting,
            remaining_cooldown: 0.0,
            upgrading: false,
            items_upgraded: false,
            doors_open,
        })
    }

    pub fn setting(&self) -> u8 {
        self.setting
    }

    /// `Scp914Controller.ConfigMode` (the `914_mode` server config).
    pub fn set_mode(&mut self, mode: u8) {
        self.config.mode = mode;
    }

    pub fn mode(&self) -> u8 {
        self.config.mode
    }
    pub fn remaining_cooldown(&self) -> f64 {
        f64::from(self.remaining_cooldown)
    }
    pub fn upgrading(&self) -> bool {
        self.upgrading
    }
    pub fn doors_open(&self) -> bool {
        self.doors_open
    }
    pub fn set_doors_open(&mut self, open: bool) {
        self.doors_open = open;
    }

    /// What an interaction comes to: the action, the setting now and the one after.
    pub(crate) fn next_interaction(&self, collider: u8) -> Option<(u8, u8, u8)> {
        use crate::session::plugins::decisions::action;
        if self.remaining_cooldown > 0.0 {
            return None;
        }
        let now = self.setting;
        match collider {
            interact::CHANGE_MODE => Some((action::SCP914_KNOB, now, (now + 1) % knob::COUNT)),
            interact::ACTIVATE => Some((action::SCP914_START, now, now)),
            _ => None,
        }
    }

    /// Scp914Controller.ServerInteract: interaction cooldown applies to both the knob and cycle.
    pub fn interact(&mut self, collider: u8, requested_setting: Option<u8>) -> Option<Event> {
        if self.remaining_cooldown > 0.0 {
            return None;
        }
        match collider {
            interact::CHANGE_MODE => {
                let previous = self.setting;
                self.setting = requested_setting
                    .filter(|s| *s < knob::COUNT)
                    .unwrap_or((previous + 1) % knob::COUNT);
                self.remaining_cooldown = self.config.knob_change_cooldown as f32;
                Some(Event::KnobChanged {
                    previous,
                    current: self.setting,
                })
            }
            interact::ACTIVATE => {
                self.remaining_cooldown = self.config.total_sequence_time as f32;
                self.upgrading = true;
                self.items_upgraded = false;
                Some(Event::BeginCycle)
            }
            _ => None,
        }
    }

    /// Mirrors the controller's ordered time gates, including at-most-once item processing.
    pub fn update(&mut self, delta: f64) -> Vec<Event> {
        let frame_delta = delta as f32;
        if !frame_delta.is_finite() || delta < 0.0 {
            return Vec::new();
        }
        let mut events = Vec::new();
        if self.upgrading {
            // PB1 UpdateServerside reads its float stopwatch at frame start.
            // The same RemainingCooldown gates the knob, phases and cycle end.
            let elapsed = self.config.total_sequence_time as f32 - self.remaining_cooldown;
            if elapsed >= self.config.door_close_time as f32
                && elapsed < self.config.door_open_time as f32
                && self.doors_open
            {
                self.doors_open = false;
                events.push(Event::CloseDoors);
            } else if elapsed >= self.config.item_upgrade_time as f32 && !self.items_upgraded {
                self.items_upgraded = true;
                events.push(Event::UpgradeContents {
                    setting: self.setting,
                    mode: self.config.mode,
                });
            } else if elapsed >= self.config.door_open_time as f32 && !self.doors_open {
                self.doors_open = true;
                events.push(Event::OpenDoors);
            }
        }
        if self.remaining_cooldown >= 0.0 {
            self.remaining_cooldown -= frame_delta;
            if self.remaining_cooldown < 0.0 && self.upgrading {
                self.upgrading = false;
                events.push(Event::CycleFinished);
            }
        }
        events
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct WeightedOutput {
    pub chance: f32,
    pub targets: Vec<i32>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Processor {
    Standard {
        outputs: [Vec<i32>; 5],
        fire_upgrade_trigger: bool,
    },
    Firearm([Vec<WeightedOutput>; 5]),
    Ammo {
        previous: i32,
        one_to_one: i32,
        next: i32,
    },
    Disruptor,
    Scp1344([Vec<i32>; 5]),
    Scp2176([Vec<i32>; 5]),
    Scp244([Vec<i32>; 5]),
    MicroHid([Vec<i32>; 5]),
    /// Processor subclasses that need stateful handling are explicit and never silently treated
    /// as a standard processor. Their rules come from the named game code paths.
    Custom {
        source: String,
        fields: serde_json::Value,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum SpecialAction {
    Items(Vec<i32>),
    Preserve,
    PreserveAndCharge,
    SetMicroHid {
        broken: Option<bool>,
        energy: Option<f32>,
    },
    /// `JailbirdItem.ServerOnUpgraded` / `JailbirdPickup.ServerOnUpgraded` (`_fireUpgradeTrigger`):
    /// Coarse sets the AlmostBroken usage, anything else resets it. The serial is kept.
    SetJailbird {
        coarse: bool,
    },
    /// `RadioItem.ServerOnUpgraded` / `RadioPickup.ServerOnUpgraded` (`_fireUpgradeTrigger`):
    /// restore the battery to 100%, keeping enabled, range and loudspeaker mode. The serial is
    /// kept, so inventory radios emit a status diff and ground radios move in place.
    RechargeRadio,
    ShatterProjectile,
    SetScp244Destroyed,
    SetScp244PickedUp,
    Unsupported(String),
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ItemState {
    pub microhid_broken: bool,
    pub scp244_model_destroyed: bool,
    pub scp244_active: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RecipeResult {
    pub item_types: Vec<i32>,
    pub preserve_source: bool,
    pub fire_upgrade_trigger: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Recipes {
    by_item: HashMap<i32, Processor>,
}

fn field_item(fields: &serde_json::Value, key: &str) -> Result<i32, String> {
    fields
        .get(key)
        .and_then(serde_json::Value::as_i64)
        .map(|n| n as i32)
        .ok_or_else(|| format!("missing or invalid serialized processor field {key}"))
}

fn read_ints(value: &serde_json::Value) -> Result<Vec<i32>, String> {
    value
        .as_array()
        .ok_or("processor output is not an array")?
        .iter()
        .map(|v| {
            v.as_i64()
                .map(|n| n as i32)
                .ok_or_else(|| "invalid output ItemType".to_owned())
        })
        .collect()
}

fn read_standard(fields: &serde_json::Value) -> Result<[Vec<i32>; 5], String> {
    let keys = [
        "_roughOutputs",
        "_coarseOutputs",
        "_oneToOneOutputs",
        "_fineOutputs",
        "_veryFineOutputs",
    ];
    let mut result: [Vec<i32>; 5] = std::array::from_fn(|_| Vec::new());
    for (i, key) in keys.iter().enumerate() {
        result[i] = read_ints(
            fields
                .get(key)
                .ok_or_else(|| format!("missing processor output field {key}"))?,
        )?;
    }
    Ok(result)
}

fn read_firearm(fields: &serde_json::Value) -> Result<[Vec<WeightedOutput>; 5], String> {
    let keys = [
        "_roughOutputs",
        "_coarseOutputs",
        "_oneToOneOutputs",
        "_fineOutputs",
        "_veryFineOutputs",
    ];
    let mut result: [Vec<WeightedOutput>; 5] = std::array::from_fn(|_| Vec::new());
    for (i, key) in keys.iter().enumerate() {
        let values = fields
            .get(key)
            .and_then(serde_json::Value::as_array)
            .ok_or_else(|| format!("missing firearm output field {key}"))?;
        result[i] = values
            .iter()
            .map(|v| {
                Ok(WeightedOutput {
                    chance: v
                        .get("Chance")
                        .and_then(serde_json::Value::as_f64)
                        .ok_or_else(|| format!("invalid Chance in {key}"))?
                        as f32,
                    targets: read_ints(
                        v.get("TargetItems")
                            .ok_or_else(|| format!("missing TargetItems in {key}"))?,
                    )?,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
    }
    Ok(result)
}

impl Recipes {
    pub fn insert(&mut self, item_type: i32, processor: Processor) {
        self.by_item.insert(item_type, processor);
    }
    pub fn processor(&self, item_type: i32) -> Option<&Processor> {
        self.by_item.get(&item_type)
    }

    /// Parses the optional per-item processor descriptor emitted by the asset extractor.
    pub fn from_items_value(value: &serde_json::Value) -> Result<Self, String> {
        let rows = value
            .get("items")
            .and_then(serde_json::Value::as_array)
            .ok_or("items.json is missing items[]")?;
        let mut result = Self::default();
        for row in rows {
            let Some(item_type) = row.get("item_type").and_then(serde_json::Value::as_i64) else {
                continue;
            };
            let Some(raw) = row.get("scp914") else {
                return Err(format!(
                    "item {item_type} has no SCP-914 processor field; regenerate items.json"
                ));
            };
            if raw.is_null() {
                continue;
            }
            let script = raw
                .get("script")
                .and_then(serde_json::Value::as_str)
                .ok_or_else(|| format!("item {item_type} processor has no script"))?;
            let fields = raw.get("fields").cloned().unwrap_or_default();
            let processor = match script.rsplit('.').next().unwrap_or(script) {
                "StandardItemProcessor" | "UsableItemProcessor" => Processor::Standard {
                    outputs: read_standard(&fields)?,
                    // Unity serializes bools as 0/1 integers (`as_bool` is false for a number).
                    fire_upgrade_trigger: fields.get("_fireUpgradeTrigger").is_some_and(|v| {
                        v.as_bool().unwrap_or(false) || v.as_i64().is_some_and(|n| n != 0)
                    }),
                },
                "FirearmItemProcessor" => Processor::Firearm(read_firearm(&fields)?),
                "AmmoItemProcessor" => Processor::Ammo {
                    previous: field_item(&fields, "_previousAmmo")?,
                    one_to_one: field_item(&fields, "_oneToOne")?,
                    next: field_item(&fields, "_nextAmmo")?,
                },
                "DisruptorItemProcessor" => Processor::Disruptor,
                "MicroHidItemProcessor" => Processor::MicroHid(read_standard(&fields)?),
                "Scp1344ItemProcessor" => Processor::Scp1344(read_standard(&fields)?),
                "Scp2176ItemProcessor" => Processor::Scp2176(read_standard(&fields)?),
                "Scp244ItemProcessor" => Processor::Scp244(read_standard(&fields)?),
                other => Processor::Custom {
                    source: other.to_owned(),
                    fields,
                },
            };
            result.insert(item_type as i32, processor);
        }
        Ok(result)
    }

    pub fn action(&self, item_type: i32, setting: u8, random: f32) -> Option<SpecialAction> {
        self.action_with_state(item_type, setting, random, ItemState::default())
    }

    pub fn action_with_state(
        &self,
        item_type: i32,
        setting: u8,
        random: f32,
        state: ItemState,
    ) -> Option<SpecialAction> {
        if setting >= knob::COUNT || !random.is_finite() || !(0.0..=1.0).contains(&random) {
            return None;
        }
        let processor = self.by_item.get(&item_type)?;
        Some(match processor {
            Processor::MicroHid(_) if setting == knob::COARSE && state.microhid_broken => {
                SpecialAction::SetMicroHid {
                    broken: None,
                    energy: Some(random),
                }
            }
            Processor::MicroHid(_) if setting == knob::COARSE => SpecialAction::SetMicroHid {
                broken: Some(true),
                energy: None,
            },
            Processor::MicroHid(_) if setting == knob::FINE => SpecialAction::SetMicroHid {
                broken: None,
                energy: Some(1.0),
            },
            Processor::MicroHid(_) if setting == knob::VERY_FINE => SpecialAction::SetMicroHid {
                broken: Some(false),
                energy: Some(1.0),
            },
            Processor::MicroHid(recipes) => SpecialAction::Items(select_output(
                &recipes[usize::from(setting)],
                item_type,
                random,
            )),
            Processor::Disruptor if setting == knob::FINE || setting == knob::VERY_FINE => {
                SpecialAction::PreserveAndCharge
            }
            Processor::Scp244(_) if state.scp244_model_destroyed => SpecialAction::Preserve,
            Processor::Scp244(recipes)
                if select_output(&recipes[usize::from(setting)], item_type, random).first()
                    == Some(&item_type::NONE)
                    && !state.scp244_model_destroyed =>
            {
                SpecialAction::SetScp244Destroyed
            }
            Processor::Scp244(recipes)
                if state.scp244_active
                    && select_output(&recipes[usize::from(setting)], item_type, random)
                        != vec![item_type] =>
            {
                SpecialAction::SetScp244PickedUp
            }
            Processor::Scp2176(_) if setting == knob::ROUGH => SpecialAction::ShatterProjectile,
            Processor::Scp2176(_) if setting == knob::VERY_FINE && random < 0.2 => {
                SpecialAction::Preserve
            }
            // `_fireUpgradeTrigger` on the Jailbird's standard processor whose output keeps
            // the item (Coarse/Fine): run `IUpgradeTrigger.ServerOnUpgraded` in place.
            Processor::Standard {
                fire_upgrade_trigger: true,
                ..
            } if item_type == item_type::JAILBIRD
                && self
                    .upgrade(item_type, setting, random)
                    .is_some_and(|r| r.preserve_source) =>
            {
                SpecialAction::SetJailbird {
                    coarse: setting == knob::COARSE,
                }
            }
            // The radio's standard processor keeps the same item on OneToOne and Fine. Its
            // upgrade trigger only refills the battery; Rough/Coarse destroy it and VeryFine
            // replaces it, so no trigger fires there.
            Processor::Standard {
                fire_upgrade_trigger: true,
                ..
            } if item_type == item_type::RADIO
                && self
                    .upgrade(item_type, setting, random)
                    .is_some_and(|r| r.preserve_source) =>
            {
                SpecialAction::RechargeRadio
            }
            Processor::Custom { source, .. } => SpecialAction::Unsupported(source.clone()),
            _ => SpecialAction::Items(self.upgrade(item_type, setting, random)?.item_types),
        })
    }

    /// Returns `None` for a missing processor so callers must report unavailable extraction.
    pub fn upgrade(&self, item_type: i32, setting: u8, random: f32) -> Option<RecipeResult> {
        if setting >= knob::COUNT || !random.is_finite() || !(0.0..=1.0).contains(&random) {
            return None;
        }
        let processor = self.by_item.get(&item_type)?;
        let output = match processor {
            Processor::Standard {
                outputs: recipes, ..
            } => {
                let choices = &recipes[usize::from(setting)];
                if choices.is_empty() {
                    vec![item_type]
                } else {
                    vec![choices[((random * choices.len() as f32) as usize).min(choices.len() - 1)]]
                }
            }
            Processor::Firearm(recipes) => {
                let choices = &recipes[usize::from(setting)];
                if choices.is_empty() {
                    vec![item_type]
                } else {
                    let mut cumulative = 0.0;
                    choices
                        .iter()
                        .find_map(|choice| {
                            cumulative += choice.chance;
                            (cumulative >= random).then_some(choice.targets.clone())
                        })
                        .unwrap_or_else(|| vec![item_type::NONE])
                }
            }
            Processor::Ammo {
                previous,
                one_to_one,
                next,
            } => vec![match setting {
                knob::ROUGH | knob::COARSE => *previous,
                knob::ONE_TO_ONE => *one_to_one,
                knob::FINE | knob::VERY_FINE => *next,
                _ => return None,
            }],
            Processor::Disruptor => vec![match setting {
                knob::ROUGH => item_type::FLASHLIGHT,
                knob::COARSE => item_type::GUN_E11SR,
                knob::ONE_TO_ONE => item_type::JAILBIRD,
                _ => item_type,
            }],
            Processor::Scp1344(_) if setting == knob::ONE_TO_ONE => {
                vec![item_type::GRENADE_FLASH, item_type::ADRENALINE]
            }
            Processor::Scp1344(_) if setting == knob::VERY_FINE => vec![
                item_type::ADRENALINE,
                item_type::ADRENALINE,
                item_type::SCP2176,
            ],
            Processor::Scp2176(_) if setting == knob::ROUGH => vec![],
            Processor::Scp2176(_) if setting == knob::ONE_TO_ONE => {
                vec![item_type::COIN; 12]
            }
            Processor::Scp2176(_) if setting == knob::VERY_FINE && random >= 0.2 => {
                vec![item_type::FLASHLIGHT]
            }
            Processor::Scp2176(_) if setting == knob::VERY_FINE => vec![item_type],
            Processor::Scp1344(recipes)
            | Processor::Scp2176(recipes)
            | Processor::Scp244(recipes) => {
                select_output(&recipes[usize::from(setting)], item_type, random)
            }
            Processor::MicroHid(recipes) => {
                let choices = &recipes[usize::from(setting)];
                if choices.is_empty() {
                    vec![item_type]
                } else {
                    vec![choices[((random * choices.len() as f32) as usize).min(choices.len() - 1)]]
                }
            }
            Processor::Custom { .. } => return None,
        };
        Some(RecipeResult {
            preserve_source: output.as_slice() == [item_type],
            item_types: output,
            fire_upgrade_trigger: matches!(
                processor,
                Processor::Standard {
                    fire_upgrade_trigger: true,
                    ..
                }
            ),
        })
    }
}

fn select_output(choices: &[i32], input: i32, random: f32) -> Vec<i32> {
    if choices.is_empty() {
        vec![input]
    } else {
        vec![choices[((random * choices.len() as f32) as usize).min(choices.len() - 1)]]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn special_action_microhid_coarse_breaks_unbroken_instance() {
        let mut recipes = Recipes::default();
        recipes.insert(
            crate::inventory::item::MICRO_HID,
            Processor::MicroHid(std::array::from_fn(|_| Vec::new())),
        );
        let action = recipes.action_with_state(
            crate::inventory::item::MICRO_HID,
            knob::COARSE,
            0.25,
            ItemState::default(),
        );
        assert_eq!(
            action,
            Some(SpecialAction::SetMicroHid {
                broken: Some(true),
                energy: None
            })
        );
    }

    #[test]
    fn special_action_microhid_coarse_recharges_broken_instance() {
        let mut recipes = Recipes::default();
        recipes.insert(
            crate::inventory::item::MICRO_HID,
            Processor::MicroHid(std::array::from_fn(|_| Vec::new())),
        );
        let action = recipes.action_with_state(
            crate::inventory::item::MICRO_HID,
            knob::COARSE,
            0.25,
            ItemState {
                microhid_broken: true,
                ..ItemState::default()
            },
        );
        assert_eq!(
            action,
            Some(SpecialAction::SetMicroHid {
                broken: None,
                energy: Some(0.25)
            })
        );
    }

    #[test]
    fn special_action_scp244_destroyed_model_is_preserved() {
        let mut recipes = Recipes::default();
        recipes.insert(
            crate::inventory::item::SCP244A,
            Processor::Scp244(std::array::from_fn(|_| Vec::new())),
        );
        let action = recipes.action_with_state(
            crate::inventory::item::SCP244A,
            knob::FINE,
            0.5,
            ItemState {
                scp244_model_destroyed: true,
                ..ItemState::default()
            },
        );
        assert_eq!(action, Some(SpecialAction::Preserve));
    }

    #[test]
    fn cycle_observes_close_process_open_order_once() {
        // Regular and Christmas PB1 LCZ_914 chamber settings.
        let cfg = Config {
            knob_change_cooldown: 0.15,
            total_sequence_time: 16.0,
            door_close_time: 0.8,
            item_upgrade_time: 10.0,
            door_open_time: 13.5,
            mode: mode::DROPPED_AND_HELD,
        };
        let mut c = Controller::new(cfg, knob::ROUGH, true).unwrap();
        assert_eq!(
            c.interact(interact::ACTIVATE, None),
            Some(Event::BeginCycle)
        );
        assert!(c.update(1.0).is_empty(), "new cycle samples elapsed zero");
        assert!(c.doors_open());
        assert_eq!(c.update(9.0), vec![Event::CloseDoors]);
        assert_eq!(
            c.update(3.5),
            vec![Event::UpgradeContents {
                setting: knob::ROUGH,
                mode: mode::DROPPED_AND_HELD
            }]
        );
        assert_eq!(c.update(2.5), vec![Event::OpenDoors]);
        assert_eq!(c.remaining_cooldown(), 0.0);
        assert!(c.upgrading(), "exact zero is still a native active cycle");
        assert!(c.update(0.0).is_empty());
        assert_eq!(c.update(0.125), vec![Event::CycleFinished]);
        assert!(!c.upgrading());
        assert!(c.update(1.0).is_empty());
        assert_eq!(c.remaining_cooldown(), -0.125);
    }
    #[test]
    fn standard_processor_reads_unity_integer_upgrade_trigger() {
        let value = serde_json::json!({
            "items": [{
                "item_type": crate::inventory::item::RADIO,
                "scp914": {
                    "script": "StandardItemProcessor",
                    "fields": {
                        "_roughOutputs": [-1],
                        "_coarseOutputs": [-1],
                        "_oneToOneOutputs": [crate::inventory::item::RADIO],
                        "_fineOutputs": [crate::inventory::item::RADIO],
                        "_veryFineOutputs": [crate::inventory::item::FLASHLIGHT],
                        "_fireUpgradeTrigger": 1
                    }
                }
            }]
        });
        let recipes = Recipes::from_items_value(&value).unwrap();
        assert!(matches!(
            recipes.processor(crate::inventory::item::RADIO),
            Some(Processor::Standard {
                fire_upgrade_trigger: true,
                ..
            })
        ));
        for setting in [knob::ONE_TO_ONE, knob::FINE] {
            assert_eq!(
                recipes.action(crate::inventory::item::RADIO, setting, 0.0),
                Some(SpecialAction::RechargeRadio)
            );
        }
        assert_eq!(
            recipes.action(crate::inventory::item::RADIO, knob::COARSE, 0.0),
            Some(SpecialAction::Items(vec![item_type::NONE]))
        );
    }

    #[test]
    fn processor_missing_is_explicit_and_standard_uses_extracted_choices() {
        let mut recipes = Recipes::default();
        assert!(recipes.upgrade(900, knob::FINE, 0.1).is_none());
        recipes.insert(
            900,
            Processor::Standard {
                outputs: [
                    vec![],
                    vec![],
                    vec![
                        crate::inventory::item::RADIO,
                        crate::inventory::item::FLASHLIGHT,
                    ],
                    vec![],
                    vec![],
                ],
                fire_upgrade_trigger: false,
            },
        );
        assert_eq!(
            recipes
                .upgrade(900, knob::ONE_TO_ONE, 0.75)
                .unwrap()
                .item_types,
            vec![15]
        );
    }
}
