//! `AudioModule` clip registry and third-person gunshot/animation sound broadcasts.
//!
//! Every firearm's `AudioModule` keeps a list of registered clips: the action module's
//! `RegisterClip` calls run first (subcomponent order), then `AudioModule.OnInit` appends
//! `_eventClips`. Animation events reference clips by asset; the registry maps them to the
//! wire index. `ServerSend` writes (index u8, channel u8, range*20 u16, pitch byte) and goes
//! to every player but the owner within `range + 20` metres.

use std::collections::HashMap;

use super::types::{AudioRequest, Effect, RawFirearm, field, float};

/// `AudioPooling.MixerChannel` values used by firearm audio.
pub mod channel {
    pub const DEFAULT_SFX: u8 = 0;
    pub const WEAPONS: u8 = 2;
    pub const NO_DUCKING: u8 = 4;
}

/// `AudioModule.ServerSendToNearbyPlayers`' `SendDistanceBuffer`.
pub const SEND_DISTANCE_BUFFER: f32 = 20.0;

/// One `AutomaticActionModule.GunshotDefinition`.
#[derive(Clone, Debug)]
pub struct GunshotDef {
    pub clip_id: i32,
    pub min_chambered: i32,
    pub max_chambered: i32,
    /// Registered indices of `RandomSounds`.
    pub sounds: Vec<u8>,
}

#[derive(Clone, Debug, Default)]
pub struct AudioTemplate {
    pub sync_id: u8,
    pub gunshot_range: f32,
    /// Registered clip index by asset path id (for animation event audio calls).
    pub by_path: HashMap<i64, u8>,
    /// The next free index in the `AudioModule` registry.
    next_index: u8,
    pub gunshots: Vec<GunshotDef>,
}

impl AudioTemplate {
    /// Builds the registry for a firearm. `action_clips` are the clips the action module
    /// registers in its `OnInit`, in order (before `_eventClips`).
    pub(crate) fn parse(
        raw: &RawFirearm,
        action_clips: &[&serde_json::Value],
        gunshots: Vec<GunshotDef>,
    ) -> Option<Self> {
        let index = raw
            .subcomponent_index(".AudioModule")
            .or_else(|| raw.subcomponent_index(".DisruptorAudioModule"))?;
        let fields = &raw.subcomponents[index].fields;
        let mut by_path = HashMap::new();
        let mut next_index = 0u8;
        let mut register = |clip: &serde_json::Value| {
            if let Some(path) = clip["path_id"].as_i64()
                && !by_path.contains_key(&path)
            {
                by_path.insert(path, next_index);
                next_index = next_index.saturating_add(1);
            }
        };
        for clip in action_clips {
            register(clip);
        }
        if let Some(events) = fields["_eventClips"].as_array() {
            for clip in events {
                register(clip);
            }
        }
        Some(Self {
            sync_id: index as u8,
            gunshot_range: float(field(fields, "BaseGunshotRange")).unwrap_or(0.0),
            by_path,
            next_index,
            gunshots,
        })
    }

    /// Register clips a submodule adds *after* `AudioModule.OnInit`, in the order it
    /// registers them (`DisruptorAudioModule.OnInit` registers its eight firing clips there).
    /// Duplicate assets keep the index they already had (`AudioModule.RegisterClip`).
    pub(crate) fn register_late(&mut self, clips: &[&serde_json::Value]) -> Option<Vec<u8>> {
        let mut indices = Vec::with_capacity(clips.len());
        for clip in clips {
            let path = clip["path_id"].as_i64()?;
            let index = match self.by_path.get(&path) {
                Some(&index) => index,
                None => {
                    let index = self.next_index;
                    self.next_index = self.next_index.checked_add(1)?;
                    self.by_path.insert(path, index);
                    index
                }
            };
            indices.push(index);
        }
        Some(indices)
    }

    /// The registered index of an animation event's audio clip argument.
    pub fn index_of(&self, object: &serde_json::Value) -> Option<u8> {
        if object["kind"].as_str() != Some("audio_clip") {
            return None;
        }
        self.by_path.get(&object["path_id"].as_i64()?).copied()
    }

    /// `AudioModule.PlayGunshot`: the Weapons channel at the attachment-scaled range.
    pub fn gunshot(&self, clip_index: u8, loudness_multiplier: f32) -> Effect {
        Effect::Audio(AudioRequest {
            sync_id: self.sync_id,
            clip_index,
            channel: channel::WEAPONS,
            range: self.gunshot_range * loudness_multiplier,
            pitch: 1.0,
        })
    }

    /// `PlayNormal` (12 m) / `PlayQuiet` (5 m) on the DefaultSfx channel.
    pub fn clip(&self, clip_index: u8, quiet: bool, pitch: f32) -> Effect {
        Effect::Audio(AudioRequest {
            sync_id: self.sync_id,
            clip_index,
            channel: channel::DEFAULT_SFX,
            range: if quiet { 5.0 } else { 12.0 },
            pitch,
        })
    }

    /// An animation-event audio call (`PlayQuiet`/`PlayNormal` invoked from a clip on the
    /// server animator): resolves the registered index and applies the invoking state's
    /// speed multiplier as the pitch (`EventInvocationDetails.ParamSpeed`).
    pub(crate) fn event_clip(&self, path_id: i64, quiet: bool, speed: f32) -> Option<Effect> {
        let index = self.by_path.get(&path_id).copied()?;
        Some(self.clip(index, quiet, speed))
    }

    /// `AutomaticActionModule.PlayFire`: the definition matching the `ShotClipIdOverride`
    /// and the number of chambers fired.
    pub fn automatic_gunshot(
        &self,
        clip_id_override: i32,
        chambers_fired: i32,
        loudness_multiplier: f32,
    ) -> Option<Effect> {
        let def = self
            .gunshots
            .iter()
            .find(|d| {
                d.clip_id == clip_id_override
                    && d.min_chambered <= chambers_fired
                    && d.max_chambered >= chambers_fired
            })
            .filter(|d| !d.sounds.is_empty())?;
        let index = def.sounds[rand::random::<u32>() as usize % def.sounds.len()];
        Some(self.gunshot(index, loudness_multiplier))
    }
}

/// Parses `AutomaticActionModule._gunshotSounds` into definitions with registered indices.
pub fn gunshot_defs(
    action_fields: &serde_json::Value,
    registry: &HashMap<i64, u8>,
) -> Vec<GunshotDef> {
    action_fields["_gunshotSounds"]
        .as_array()
        .map(|defs| {
            defs.iter()
                .filter_map(|d| {
                    Some(GunshotDef {
                        clip_id: d["ClipId"].as_i64()? as i32,
                        min_chambered: d["MinChamberedRounds"].as_i64()? as i32,
                        max_chambered: d["MaxChamberedRounds"].as_i64()? as i32,
                        sounds: d["RandomSounds"]
                            .as_array()?
                            .iter()
                            .filter_map(|c| registry.get(&c["path_id"].as_i64()?).copied())
                            .collect(),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}
