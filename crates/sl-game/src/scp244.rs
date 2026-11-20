//! `Scp244DeployablePickup` and Hypothermia parameters extracted from their prefabs.

use serde::Deserialize;
use sl_mapgen::{curve::AnimationCurve, data::AnimationCurveData};
use sl_proto::templates::EffectSlot;

use crate::geometry::{Vec3, length, sub};
use crate::inventory::item;

pub(crate) const PICKUP: &str = "InventorySystem.Items.Usables.Scp244.Scp244DeployablePickup";
pub(crate) const HYPOTHERMIA: &str = "InventorySystem.Items.Usables.Scp244.Hypothermia.Hypothermia";

pub(crate) fn is_jar(item_type: i32) -> bool {
    matches!(item_type, item::SCP244A | item::SCP244B)
}

/// `Scp244State` sync byte.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    Idle = 0,
    Active = 1,
    Destroyed = 2,
    PickedUp = 3,
}

impl State {
    pub(crate) fn model_destroyed(self) -> bool {
        matches!(self, Self::Destroyed | Self::PickedUp)
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Settings {
    #[serde(rename = "MaxDiameter")]
    max_diameter: f32,
    #[serde(rename = "_growSpeedOverLifetime")]
    growth: AnimationCurveData,
    #[serde(rename = "_timeToDecay")]
    decay: f32,
    #[serde(rename = "_transitionDistance")]
    transition: f32,
    #[serde(rename = "_fullSubmergeDistance")]
    submerged_distance: f32,
    #[serde(rename = "_minimalInfluenceDistance")]
    minimum_influence: f32,
    #[serde(rename = "_heightRadiusRatio")]
    height_ratio: f32,
    #[serde(rename = "_activationDot")]
    activation_dot: f32,
    #[serde(rename = "_health")]
    pub(crate) health: f32,
    #[serde(rename = "_deployedPickupTime")]
    pub(crate) search_seconds: f32,
}

pub(crate) struct Fog {
    pub(crate) settings: std::sync::Arc<Settings>,
    pub(crate) state: State,
    pub(crate) health: f32,
    age: f32,
    size: f32,
    radius_at_removal: f32,
    tail: f32,
}

impl Fog {
    pub(crate) fn new(settings: std::sync::Arc<Settings>, state: State) -> Self {
        Self {
            health: settings.health,
            settings,
            state,
            age: 0.0,
            size: 0.0,
            radius_at_removal: 0.0,
            tail: 0.0,
        }
    }

    pub(crate) fn hide_model(&mut self, state: State) {
        self.radius_at_removal = self.radius();
        self.state = state;
    }

    pub(crate) fn step(&mut self, dt: f32, up_dot: f32) -> bool {
        if self.state == State::Idle && up_dot < self.settings.activation_dot {
            self.state = State::Active;
            self.age = 0.0;
        }
        if self.state == State::Active {
            self.age += dt;
            let speed = AnimationCurve::new(&self.settings.growth)
                .map_or(0.0, |curve| curve.evaluate(self.age));
            self.size = (self.size + dt * speed).clamp(0.0, 1.0);
        } else if self.state.model_destroyed() {
            self.size = (self.size - dt / self.settings.decay).max(0.0);
            if self.size == 0.0 {
                self.tail += dt;
            }
        }
        self.tail < self.settings.decay
    }

    pub(crate) fn size_byte(&self) -> u8 {
        (self.size * f32::from(u8::MAX)).round_ties_even() as u8
    }

    fn radius(&self) -> f32 {
        if self.state.model_destroyed() {
            self.radius_at_removal
        } else {
            self.size * self.settings.max_diameter / 2.0
        }
    }

    /// Radial and vertical falloff in `Scp244DeployablePickup.FogPercentForPoint`.
    pub(crate) fn exposure(&self, center: Vec3, point: Vec3) -> f32 {
        if self.state == State::Idle {
            return 0.0;
        }
        let offset = sub(center, point);
        let distance = length(offset);
        let radius = self.radius();
        if distance > radius + self.settings.transition {
            return 0.0;
        }
        let vertical = if distance == 0.0 {
            0.0
        } else {
            offset[1].abs() / distance
        };
        let adjusted = radius * (1.0 + (self.settings.height_ratio - 1.0) * vertical);
        let mut value = 1.0
            - ((distance - adjusted + self.settings.submerged_distance) / self.settings.transition)
                .clamp(0.0, 1.0);
        if self.state.model_destroyed() {
            value *= self.size;
        }
        value * (radius / self.settings.minimum_influence).min(1.0)
    }
}

#[derive(Deserialize)]
struct TemperatureSettings {
    #[serde(rename = "_maxExitTemp")]
    max_exit: f32,
    #[serde(rename = "_temperatureDrop")]
    drop: f32,
}

#[derive(Deserialize)]
struct InstantSettings {
    #[serde(rename = "_decaySpeed")]
    decay: f32,
    #[serde(rename = "_maxExposure")]
    maximum: f32,
    #[serde(rename = "_movementSpeedMultiplier")]
    movement: f32,
    #[serde(rename = "_searchTimeAdditionIncrease")]
    search_addition: f32,
    #[serde(rename = "_searchTimeMultiplierIncrease")]
    search_multiplier: f32,
}

pub(crate) struct Hypothermia {
    temperature: TemperatureSettings,
    instant: InstantSettings,
    damage: AnimationCurveData,
}

impl Hypothermia {
    pub(crate) fn load(effects: &[EffectSlot]) -> Option<Self> {
        let effect = |name: &str| {
            effects.iter().find(|slot| {
                slot.script
                    .strip_prefix("InventorySystem.Items.Usables.Scp244.Hypothermia.")
                    == Some(name)
            })
        };
        Some(Self {
            temperature: serde_json::from_value(effect("TemperatureSubEffect")?.parameters.clone())
                .ok()?,
            instant: serde_json::from_value(effect("InstantStatusSubEffect")?.parameters.clone())
                .ok()?,
            damage: serde_json::from_value(
                effect("DamageSubEffect")?
                    .parameters
                    .get("_damageOverTemperature")?
                    .clone(),
            )
            .ok()?,
        })
    }

    pub(crate) fn step(
        &self,
        cold: &mut Exposure,
        exposure: f32,
        rainbow: f32,
        can_damage: bool,
        dt: f32,
    ) -> f32 {
        cold.temperature = if exposure > 0.0 {
            cold.temperature + exposure * rainbow * dt
        } else {
            (cold.temperature - self.temperature.drop * dt).clamp(0.0, self.temperature.max_exit)
        };
        cold.instant = (cold.instant - self.instant.decay * dt)
            .max(exposure)
            .min(self.instant.maximum);
        if can_damage {
            let damage = AnimationCurve::new(&self.damage)
                .map_or(0.0, |curve| curve.evaluate(cold.temperature));
            cold.pending_damage += (damage * dt).max(0.0);
        }
        if cold.pending_damage >= 1.0 {
            std::mem::take(&mut cold.pending_damage)
        } else {
            0.0
        }
    }

    pub(crate) fn movement_multiplier(&self, cold: &Exposure, rainbow: f32) -> f32 {
        1.0 + (self.instant.movement - 1.0) * cold.instant * rainbow
    }

    pub(crate) fn search_modifiers(&self, cold: &Exposure, rainbow: f32) -> (f32, f32) {
        let intensity = cold.instant * rainbow;
        (
            1.0 + (self.instant.search_multiplier - 1.0) * intensity,
            self.instant.search_addition * intensity,
        )
    }
}

#[derive(Default)]
pub(crate) struct Exposure {
    temperature: f32,
    instant: f32,
    pending_damage: f32,
}

impl Exposure {
    pub(crate) fn active(&self) -> bool {
        self.temperature > 0.0 || self.instant > 0.0
    }
}
