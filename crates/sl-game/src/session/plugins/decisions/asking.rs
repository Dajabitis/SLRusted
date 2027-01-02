//! Asking a plugin in the middle of an action, for what cannot wait until its next turn.

use std::borrow::Cow;
use std::sync::Arc;

use super::{Hit, listen};

/// What a [`Question`] is about besides the player.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Subject {
    /// The pickup, the projectile, the Tesla gate, or the player it is done to.
    pub net_id: u32,
    pub serial: u16,
    /// `ItemType`, -1 for empty hands. A plugin may change it when it is the new role or the
    /// `RoundSummary.LeadingTeam`; for a wave it is the `Wave`.
    pub item: i32,
    /// The item held before.
    pub old_serial: u16,
    pub old_item: i32,
    /// Charges a Jailbird has performed, the candy, the size of a wave, or 1 for a target that
    /// looked at SCP-096, cuffing, unloading, a strong throw and an automatic warhead. A plugin may
    /// change the role's `RoleSpawnFlags` and whether an item is thrown (1) or dropped.
    pub detail: i32,
    /// One of [`action`] for [`listen::ACTION`], otherwise 0.
    pub action: u8,
}

/// Something a plugin decides about at once, without using the game: the server is in the middle
/// of it. Leaving the question as it is lets it happen.
pub struct Question {
    /// One bit of [`listen`].
    pub kind: i32,
    /// For hits and deaths. Only `damage` may be changed, and `health` is what the victim has.
    pub hit: Hit,
    pub player_net_id: u32,
    /// For a role the reason of the change, for an action its text.
    pub effect: Cow<'static, str>,
    /// 0 ends the effect.
    pub intensity: u8,
    /// 0 is without an end.
    pub duration: f32,
    pub subject: Subject,
    pub allowed: bool,
}

impl Question {
    fn about(kind: i32, player: u32, subject: Subject, position: [f32; 3]) -> Self {
        Self {
            kind,
            hit: Hit {
                position,
                ..Hit::default()
            },
            subject,
            ..Self::effect(player, "", 0, 0.0)
        }
    }

    pub(crate) fn effect(
        player: u32,
        effect: impl Into<Cow<'static, str>>,
        intensity: u8,
        duration: f32,
    ) -> Self {
        Self {
            kind: listen::EFFECTS,
            hit: Hit::default(),
            player_net_id: player,
            effect: effect.into(),
            intensity,
            duration,
            subject: Subject::default(),
            allowed: true,
        }
    }
}

/// Answers a [`Question`] by changing it.
pub type Judge = Arc<dyn Fn(&mut Question) + Send + Sync>;

/// Asks a plugin, if there is one that decides about the kind.
#[derive(Clone, Default)]
pub struct Asker {
    pub(super) judge: Option<Judge>,
    pub(super) kinds: i32,
}

impl Asker {
    pub(crate) fn asks(&self, kind: i32) -> bool {
        self.judge.is_some() && self.kinds & kind != 0
    }

    pub(crate) fn allows(
        &self,
        kind: i32,
        player: u32,
        subject: Subject,
        position: [f32; 3],
    ) -> bool {
        self.ask(kind, player, subject, position, "").is_some()
    }

    /// The subject as the plugin leaves it, or `None` when it refuses.
    pub(crate) fn ask(
        &self,
        kind: i32,
        player: u32,
        subject: Subject,
        position: [f32; 3],
        reason: &'static str,
    ) -> Option<Subject> {
        let Some(judge) = self.judge.as_ref().filter(|_| self.asks(kind)) else {
            return Some(subject);
        };
        let mut question = Question {
            effect: reason.into(),
            ..Question::about(kind, player, subject, position)
        };
        judge(&mut question);
        question.allowed.then_some(question.subject)
    }

    /// Asks about one of [`action`]. The question as the plugin leaves it, or `None` when it
    /// refuses.
    pub(crate) fn act(
        &self,
        player: u32,
        subject: Subject,
        position: [f32; 3],
        yaw: f32,
        text: impl Into<Cow<'static, str>>,
    ) -> Option<Question> {
        let mut question = Question {
            effect: text.into(),
            duration: yaw,
            ..Question::about(listen::ACTION, player, subject, position)
        };
        if self.asks(listen::ACTION)
            && let Some(judge) = &self.judge
        {
            judge(&mut question);
        }
        question.allowed.then_some(question)
    }

    /// [`Self::act`] in a room. Whether it is allowed.
    pub(crate) fn act_in(
        &self,
        player: u32,
        subject: Subject,
        position: [f32; 3],
        room: Option<usize>,
    ) -> bool {
        let mut question = Question::about(listen::ACTION, player, subject, position);
        question.hit.room = room.and_then(|room| i32::try_from(room).ok()).unwrap_or(-1);
        if self.asks(listen::ACTION)
            && let Some(judge) = &self.judge
        {
            judge(&mut question);
        }
        question.allowed
    }

    /// [`Self::act`] for [`listen::VOICE`].
    pub(crate) fn ask_voice(
        &self,
        player: u32,
        subject: Subject,
        text: String,
    ) -> Option<Question> {
        let mut question = Question {
            effect: text.into(),
            ..Question::about(listen::VOICE, player, subject, [0.0; 3])
        };
        if let Some(judge) = self.judge.as_ref().filter(|_| self.asks(listen::VOICE)) {
            judge(&mut question);
        }
        question.allowed.then_some(question)
    }

    /// [`Self::act`] where the place and the text do not matter.
    pub(crate) fn acts(&self, player: u32, subject: Subject) -> Option<Subject> {
        self.act(player, subject, [0.0; 3], 0.0, "")
            .map(|question| question.subject)
    }
}

impl std::fmt::Debug for Asker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Asker")
            .field("kinds", &self.kinds)
            .finish_non_exhaustive()
    }
}
