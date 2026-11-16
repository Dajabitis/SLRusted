//! `Respawning.Objectives`: completion feed packets for objectives already rewarded by Session.

use mirror_proto::{NetworkWriter, message_id, pack};

pub const COMPLETION_MESSAGE: &str = "Respawning.ObjectiveCompletionMessage";

/// `FactionInfluenceManager.Objectives` initialization order in game version 14.2.9.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ObjectiveIndex {
    HumanKill = 0,
    Escape = 1,
    Generator = 2,
    ScpItemPickup = 3,
    HumanDamage = 4,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HubFootprint {
    pub nickname: String,
    pub role: i8,
}

impl HubFootprint {
    pub fn new(nickname: impl Into<String>, role: i8) -> Self {
        Self {
            nickname: nickname.into(),
            role,
        }
    }

    fn write(&self, w: &mut NetworkWriter) {
        w.write_string(Some(&self.nickname)).write_i8(self.role);
    }
}

/// Encodes one `ObjectiveCompletionMessage` payload. Reward effects remain owned by `Waves`.
#[derive(Clone, Debug, PartialEq)]
pub enum Completion {
    Kill {
        actor: HubFootprint,
        victim: HubFootprint,
        influence: f32,
        time: f32,
    },
    Escape {
        actor: HubFootprint,
        influence: f32,
        time: f32,
    },
    Generator {
        actor: HubFootprint,
        influence: f32,
        time: f32,
    },
    ScpItemPickup {
        actor: HubFootprint,
        item_type: u8,
        influence: f32,
        time: f32,
    },
    Damage {
        actor: HubFootprint,
        victim: HubFootprint,
        influence: f32,
        time: f32,
    },
}

impl Completion {
    pub fn packet(&self) -> Vec<u8> {
        let (index, actor, influence, time) = match self {
            Self::Kill {
                actor,
                influence,
                time,
                ..
            } => (ObjectiveIndex::HumanKill, actor, *influence, *time),
            Self::Escape {
                actor,
                influence,
                time,
            } => (ObjectiveIndex::Escape, actor, *influence, *time),
            Self::Generator {
                actor,
                influence,
                time,
            } => (ObjectiveIndex::Generator, actor, *influence, *time),
            Self::ScpItemPickup {
                actor,
                influence,
                time,
                ..
            } => (ObjectiveIndex::ScpItemPickup, actor, *influence, *time),
            Self::Damage {
                actor,
                influence,
                time,
                ..
            } => (ObjectiveIndex::HumanDamage, actor, *influence, *time),
        };
        let mut w = NetworkWriter::new();
        w.write_i32(index as i32)
            .write_f32(influence)
            .write_f32(time);
        actor.write(&mut w);
        match self {
            Self::Kill { victim, .. } | Self::Damage { victim, .. } => victim.write(&mut w),
            Self::ScpItemPickup { item_type, .. } => {
                w.write_u8(*item_type);
            }
            Self::Escape { .. } | Self::Generator { .. } => {}
        }
        pack(message_id(COMPLETION_MESSAGE), w.as_bytes())
    }
}
