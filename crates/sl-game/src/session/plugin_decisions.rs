//! What a plugin that listens like a LabAPI one needs: actions of players that wait until it has
//! decided, and the details of every hit.
//!
//! LabAPI's events let a plugin use the game while it decides. SLForge calls plugins between
//! ticks only, so the action itself waits: it is held when the player asks for it, the plugin
//! answers in its own turn, and the next tick carries it out through the normal path.

use std::borrow::Cow;
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use mirror_proto::RemoteCall;
use sl_net::ConnectionId;
use sl_net::world::World;

use super::Session;
use crate::damage::{DamageHandler, Kind};
use crate::doors::{AccessCheck, Doors, Interactor};
use crate::effects::Effect;
use crate::players::Players;

/// Bits of [`Session::plugin_listen`].
pub mod listen {
    pub const DOOR: i32 = 1;
    pub const LOCKER: i32 = 1 << 1;
    pub const GENERATOR: i32 = 1 << 2;
    pub const WARHEAD_BUTTON: i32 = 1 << 3;
    pub const ESCAPE: i32 = 1 << 4;
    pub const HITS: i32 = 1 << 5;
    /// What a role change ends: `PlayerEffectsController.OnRoleChanged`.
    pub const ROLE_EFFECTS: i32 = 1 << 6;
    /// `PlayerEvents.Hurting`, asked at once.
    pub const HURTING: i32 = 1 << 7;
    /// `PlayerEvents.Dying`, asked at once.
    pub const DYING: i32 = 1 << 8;
    /// `PlayerEvents.UpdatingEffect`, asked at once.
    pub const EFFECTS: i32 = 1 << 9;
    pub const COIN: i32 = 1 << 10;
    /// Starting to use the held item.
    pub const USE_ITEM: i32 = 1 << 11;
    /// `PlayerEvents.PickingUpItem`, asked at once like the next three.
    pub const PICK_UP: i32 = 1 << 12;
    /// `PlayerEvents.ChangingItem`.
    pub const CHANGE_ITEM: i32 = 1 << 13;
    /// `Scp096Events.AddingTarget`.
    pub const SCP096_TARGET: i32 = 1 << 14;
    /// `ServerEvents.ProjectileExploding`.
    pub const EXPLODE: i32 = 1 << 15;
    /// `PlayerEvents.ChangingRole`, asked at once like all that follow.
    pub const CHANGE_ROLE: i32 = 1 << 16;
    /// `PlayerEvents.DroppingItem`.
    pub const DROP_ITEM: i32 = 1 << 17;
    /// `PlayerEvents.Cuffing` and `Uncuffing`.
    pub const CUFF: i32 = 1 << 18;
    /// `PlayerEvents.ShootingWeapon`.
    pub const SHOOT: i32 = 1 << 19;
    /// `PlayerEvents.ReloadingWeapon` and `UnloadingWeapon`.
    pub const RELOAD: i32 = 1 << 20;
    /// `PlayerEvents.ThrowingProjectile`.
    pub const THROW: i32 = 1 << 21;
    /// `PlayerEvents.InteractingScp330`.
    pub const CANDY: i32 = 1 << 22;
    /// `PlayerEvents.TriggeringTesla`.
    pub const TESLA: i32 = 1 << 23;
    /// `PlayerEvents.EnteringPocketDimension`.
    pub const POCKET: i32 = 1 << 24;
    /// `WarheadEvents.Starting`.
    pub const WARHEAD_START: i32 = 1 << 25;
    /// `WarheadEvents.Stopping`.
    pub const WARHEAD_STOP: i32 = 1 << 26;
    /// `ServerEvents.WaveRespawning`.
    pub const WAVE: i32 = 1 << 27;
    /// `ServerEvents.RoundEnding`.
    pub const ROUND_END: i32 = 1 << 28;
    /// Everything in [`action`](super::action), asked at once.
    pub const ACTION: i32 = 1 << 29;
    pub const ALL: i32 = (1 << 30) - 1;
}

/// What a question of [`listen::ACTION`] is about, in [`Subject::action`]. The names are those of
/// LabAPI's events. `DecisionActions` of the SDK has the same numbers.
pub mod action {
    /// `item` and `detail` are the ammo and its amount, which a plugin may change.
    pub const DROP_AMMO: u8 = 1;
    /// Only tells: the ammo lies there as `net_id`.
    pub const DROPPED_AMMO: u8 = 2;
    /// The search of the pickup `net_id` may start.
    pub const SEARCH: u8 = 3;
    /// `detail` is the amount, which a plugin may lower.
    pub const PICK_UP_AMMO: u8 = 4;
    pub const PICK_UP_ARMOR: u8 = 5;
    pub const PICK_UP_CANDY: u8 = 6;
    /// `detail` is the new state.
    pub const TOGGLE_RADIO: u8 = 7;
    /// `detail` is the new range, which a plugin may change.
    pub const RADIO_RANGE: u8 = 8;
    /// `detail` is the new state, which a plugin may change.
    pub const TOGGLE_LIGHT: u8 = 9;
    pub const TOGGLE_WEAPON_LIGHT: u8 = 10;
    /// `old_item` and `detail` are the codes; a plugin may change the new one.
    pub const ATTACHMENTS: u8 = 11;
    pub const ELEVATOR: u8 = 12;
    /// `old_item` is the collider, `detail` whether it opens or starts.
    pub const GENERATOR: u8 = 13;
    pub const WARHEAD_LEVER: u8 = 14;
    /// `old_item` and `detail` are the settings; a plugin may change the new one.
    pub const SCP914_KNOB: u8 = 15;
    /// `detail` is the setting.
    pub const SCP914_START: u8 = 16;
    pub const DRY_FIRE: u8 = 17;
    pub const NOCLIP: u8 = 18;
    /// `item` is the role, `detail` whether the spawnpoint is used. A plugin may change that, the
    /// position and the rotation, which is the question's duration.
    pub const SPAWN: u8 = 19;
    /// `item` is the role, `detail` whether the inventory is emptied first. The text lists the
    /// items, then the ammo as `type:amount`.
    pub const LOADOUT: u8 = 20;
    /// `net_id` is who does it, the text the reason, which a plugin may change.
    pub const KICK: u8 = 21;
    /// The same, and `detail` is the duration in seconds, which a plugin may change too.
    pub const BAN: u8 = 22;
    /// `item` is 1 for the intercom, `detail` whether they get muted.
    pub const MUTE: u8 = 23;
    /// Only tells that light containment is sealed.
    pub const DECONTAMINATED: u8 = 24;
    /// A CASSIE announcement starts. `item` is the `Faction` of the wave it is for or -1.
    pub const ANNOUNCEMENT: u8 = 25;
    /// `net_id` is the reported player, the text the reason, which a plugin may change.
    pub const REPORT_PLAYER: u8 = 26;
    /// The same for a report to Northwood.
    pub const REPORT_CHEATER: u8 = 27;
    /// Abilities of SCPs start here. `net_id` is the target or the door.
    pub const FIRST_ABILITY: u8 = 40;
    pub const SCP049_ATTACK: u8 = 40;
    pub const SCP049_SENSE: u8 = 41;
    pub const SCP049_CALL: u8 = 42;
    pub const SCP079_CAMERA: u8 = 43;
    pub const SCP079_BLACKOUT_ROOM: u8 = 44;
    /// `detail` is the zone.
    pub const SCP079_BLACKOUT_ZONE: u8 = 45;
    pub const SCP079_LOCKDOWN: u8 = 46;
    pub const SCP079_LOCK_DOOR: u8 = 47;
    pub const SCP079_UNLOCK_DOOR: u8 = 48;
    pub const SCP079_TESLA: u8 = 49;
    pub const SCP096_CHARGE: u8 = 50;
    pub const SCP096_PRY_GATE: u8 = 51;
    pub const SCP096_TRY_NOT_TO_CRY: u8 = 52;
    pub const SCP106_ATTACK: u8 = 53;
    /// `detail` is the new state.
    pub const SCP106_STALK: u8 = 54;
    pub const SCP106_ATLAS: u8 = 55;
    pub const SCP173_BREAKNECK: u8 = 56;
    pub const SCP173_TANTRUM: u8 = 57;
    pub const SCP173_SNAP: u8 = 58;
    pub const SCP173_TELEPORT: u8 = 59;
    pub const SCP939_ATTACK: u8 = 60;
    pub const SCP939_LUNGE: u8 = 61;
    pub const SCP939_CLOUD: u8 = 62;
    pub const SCP3114_DISGUISE: u8 = 63;
    pub const SCP3114_REVEAL: u8 = 64;
    pub const SCP3114_STRANGLE: u8 = 65;
    pub const SCP3114_DANCE: u8 = 66;
}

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
    judge: Option<Judge>,
    kinds: i32,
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

pub mod player_flag {
    /// `PlayerAuthenticationManager.DoNotTrack`.
    pub const DO_NOT_TRACK: i32 = 1;
    /// `ServerRoles.RemoteAdmin`.
    pub const REMOTE_ADMIN: i32 = 1 << 1;
    /// `DisarmedPlayers.IsDisarmed`, which the session adds itself.
    pub const DISARMED: i32 = 1 << 2;
}

/// A plugin that does not answer must not stop the game: the action then goes on by itself.
const ANSWER_TIME: f64 = 0.25;
/// Actions that wait at once. Later ones are not held.
const MAX_HELD: usize = 64;
/// Hits kept for a plugin that does not take them.
const MAX_HITS: usize = 1024;

/// An action that waits for a plugin's answer.
#[derive(Clone, Debug)]
pub struct Held {
    pub id: i32,
    /// One bit of [`listen`].
    pub kind: i32,
    pub player_net_id: u32,
    pub target_net_id: u32,
    pub collider_id: u8,
    pub access: AccessCheck,
    /// The player's role; the `ItemType` for a coin or an item.
    pub role: i8,
    /// `Escape.EscapeScenarioType`, 0 when the game itself would not let the player escape.
    /// For lockers 1 is an SCP pedestal.
    pub scenario: u8,
    pub new_role: i8,
    conn: ConnectionId,
    action: Option<Action>,
    since: f64,
}

/// What a player sent, to be carried out later.
#[derive(Clone, Debug)]
pub enum Action {
    Command(RemoteCall),
    Message { id: u16, payload: Vec<u8> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Answer {
    /// The action goes on. An access the game refuses still needs `grant`.
    pub allow: bool,
    /// The player counts as holding every permission. Locks still stop them.
    pub grant: bool,
    pub new_role: i8,
    pub scenario: u8,
}

/// Something to carry out, as the player sent it.
pub struct Released {
    pub conn: ConnectionId,
    pub action: Action,
    pub grant: bool,
}

/// One hit that the game accepted.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hit {
    pub victim_net_id: u32,
    /// 0 without an attacker.
    pub attacker_net_id: u32,
    /// `DamageHandler::plugin_tag`.
    pub kind: u8,
    pub translation: u8,
    /// `AttackType` or `Subtype` of the handlers that have one.
    pub subtype: u8,
    /// `ItemType`, -1 without a weapon.
    pub weapon: i32,
    /// `HitboxType`.
    pub hitbox: u8,
    pub killed: bool,
    /// The victim's role when hit.
    pub role: i8,
    /// The victim's room when hit, -1 for none.
    pub room: i32,
    /// `StandardDamageHandler.Damage` after everything that changes it; -1 kills.
    pub damage: f32,
    pub health: f32,
    pub ahp: f32,
    pub hume_shield: f32,
    pub position: [f32; 3],
}

#[derive(Default)]
pub(super) struct PluginDecisions {
    listening: i32,
    judge: Option<Judge>,
    /// A plugin has let this player die already.
    dying: Option<ConnectionId>,
    next_id: i32,
    waiting: VecDeque<Held>,
    released: Vec<Released>,
    /// Players whose effects are kept, or not, after a role change.
    role_effects: Vec<(ConnectionId, i8, bool)>,
    /// The role an answer was made for, and the answer.
    escapes: HashMap<ConnectionId, (i8, Answer)>,
    granted: Option<ConnectionId>,
    hits: VecDeque<Hit>,
    seed: i32,
    flags: HashMap<ConnectionId, i32>,
    /// `ServerRoles.Permissions` and the address of each player.
    pub(super) accounts: HashMap<ConnectionId, (u64, String)>,
}

impl PluginDecisions {
    pub(super) fn asker(&self) -> Asker {
        Asker {
            judge: self.judge.clone(),
            kinds: self.listening,
        }
    }

    fn hold(&mut self, mut held: Held) -> bool {
        if self.waiting.len() >= MAX_HELD {
            return false;
        }
        self.next_id = self.next_id.wrapping_add(1).max(1);
        held.id = self.next_id;
        self.waiting.push_back(held);
        true
    }

    fn release(&mut self, held: Held, answer: Option<Answer>) {
        if held.kind == listen::ROLE_EFFECTS {
            let keep = answer.is_some_and(|answer| answer.allow);
            self.role_effects.push((held.conn, held.new_role, keep));
            return;
        }
        match (held.action, answer) {
            (Some(_), Some(answer)) if !answer.allow => {}
            (Some(action), answer) => self.released.push(Released {
                conn: held.conn,
                action,
                grant: answer.is_some_and(|answer| answer.grant),
            }),
            (None, Some(answer)) => {
                self.escapes.insert(held.conn, (held.role, answer));
            }
            (None, None) => {
                let own = Answer {
                    allow: held.scenario != 0,
                    grant: false,
                    new_role: held.new_role,
                    scenario: held.scenario,
                };
                self.escapes.insert(held.conn, (held.role, own));
            }
        }
    }

    fn forget(&mut self, conn: ConnectionId) {
        self.waiting.retain(|held| held.conn != conn);
        self.released.retain(|released| released.conn != conn);
        self.role_effects.retain(|&(owner, ..)| owner != conn);
        self.escapes.remove(&conn);
        self.flags.remove(&conn);
    }
}

impl Session {
    /// Which actions wait for a plugin, as bits of [`listen`]. 0 lets everything waiting go on.
    pub fn plugin_listen(&mut self, mask: i32) {
        let decisions = &mut self.plugin_decisions;
        decisions.listening = mask;
        while let Some(held) = decisions.waiting.pop_front() {
            decisions.release(held, None);
        }
        decisions.escapes.clear();
        if mask & listen::HITS == 0 {
            decisions.hits.clear();
        }
        self.effects.judge = decisions
            .judge
            .clone()
            .filter(|_| mask & listen::EFFECTS != 0);
        self.hand_out_asker();
    }

    /// For those who ask without the session. A new round may replace them.
    fn hand_out_asker(&mut self) {
        let asker = self.plugin_asker();
        if let Some(warhead) = &mut self.warhead {
            warhead.asker.0 = asker.clone();
        }
        if let Some(inventories) = &mut self.inventories {
            inventories.asker = asker;
        }
    }

    pub(crate) fn plugin_asker(&self) -> Asker {
        self.plugin_decisions.asker()
    }

    /// Asks about something a player does, where nothing but a refusal matters.
    pub(super) fn plugin_allows(
        &self,
        kind: i32,
        conn: Option<ConnectionId>,
        subject: Subject,
        position: [f32; 3],
        players: &Players,
    ) -> bool {
        let player = conn
            .and_then(|conn| players.get(conn))
            .map_or(0, |player| player.net_id);
        self.plugin_asker().allows(kind, player, subject, position)
    }

    /// Who answers questions. Which ones are asked is up to [`Self::plugin_listen`].
    pub fn set_plugin_judge(&mut self, judge: Option<Judge>) {
        self.plugin_decisions.judge = judge;
        self.plugin_listen(self.plugin_decisions.listening);
    }

    /// `PlayerEvents.Hurting`. False when a plugin stops the hit; it may also change the damage.
    pub(super) fn may_hurt(
        &self,
        victim: ConnectionId,
        attacker: Option<ConnectionId>,
        handler: &mut DamageHandler,
        health: f32,
        players: &Players,
    ) -> bool {
        let Some(question) =
            self.ask_about_hit(listen::HURTING, victim, attacker, handler, health, players)
        else {
            return true;
        };
        let damage = question.hit.damage;
        if damage.is_finite() && (damage >= 0.0 || damage == crate::damage::KILL) {
            handler.damage = damage;
        }
        question.allowed
    }

    /// `PlayerEvents.Dying`, raised by `PlayerStats.KillPlayer`.
    pub(super) fn may_die(
        &mut self,
        victim: ConnectionId,
        handler: &DamageHandler,
        players: &Players,
    ) -> bool {
        if self.plugin_decisions.dying.take() == Some(victim) {
            return true;
        }
        let attacker = handler.attacker.as_ref().and_then(|attacker| {
            self.order.iter().copied().find(|&conn| {
                players
                    .get(conn)
                    .is_some_and(|p| p.net_id == attacker.net_id)
            })
        });
        let health = self.health.get(&victim).map_or(0.0, |stats| stats.health);
        self.ask_about_hit(listen::DYING, victim, attacker, handler, health, players)
            .is_none_or(|question| question.allowed)
    }

    /// [`Self::may_die`] is not asked again for the kill that follows.
    pub(super) fn let_die(&mut self, victim: ConnectionId) {
        self.plugin_decisions.dying = Some(victim);
    }

    fn ask_about_hit(
        &self,
        kind: i32,
        victim: ConnectionId,
        attacker: Option<ConnectionId>,
        handler: &DamageHandler,
        health: f32,
        players: &Players,
    ) -> Option<Question> {
        let judge = self.plugin_decisions.judge.as_ref()?;
        if !self.plugin_listens(kind) {
            return None;
        }
        let net_id = |conn| players.get(conn).map_or(0, |player| player.net_id);
        let mut question = Question {
            kind,
            hit: Hit {
                victim_net_id: net_id(victim),
                attacker_net_id: attacker.map_or(0, net_id),
                killed: kind == listen::DYING,
                role: self
                    .role(victim)
                    .map_or(crate::roles::role::NONE, |r| r.role),
                health,
                room: self.current_room(victim).map_or(-1, |room| room as i32),
                position: self.position_of(victim),
                ..hit_of(handler)
            },
            player_net_id: net_id(victim),
            effect: Cow::Borrowed(""),
            intensity: 0,
            duration: 0.0,
            subject: Subject::default(),
            allowed: true,
        };
        judge(&mut question);
        Some(question)
    }

    /// Holds a coin flip or the start of using an item when a plugin decides about it. False lets
    /// the caller handle the message right away.
    pub fn hold_item_message(
        &mut self,
        conn: ConnectionId,
        id: u16,
        payload: &[u8],
        players: &Players,
        now: f64,
    ) -> bool {
        const ITEMS: i32 = listen::COIN | listen::USE_ITEM;
        if !self.plugin_listens(ITEMS)
            || conn < 0
            || self.interactions_blocked(conn)
            || self.has_severed_hands(conn)
        {
            return false;
        }
        let (Some(player), Some(inventories)) = (players.get(conn), &self.inventories) else {
            return false;
        };
        let Some((serial, item_type)) = inventories.current(conn) else {
            return false;
        };
        let kind = if id == self.autosync_id() {
            if !inventories.flips_coin(conn, payload, now) {
                return false;
            }
            listen::COIN
        } else if id == mirror_proto::message_id(crate::medicines::STATUS)
            && crate::medicines::starts_use(payload) == Some(serial)
        {
            listen::USE_ITEM
        } else {
            return false;
        };
        if !self.plugin_listens(kind) {
            return false;
        }
        // Asking again before the answer does not ask twice.
        let waits = |held: &Held| held.conn == conn && held.kind == kind;
        if self.plugin_decisions.waiting.iter().any(waits) {
            return true;
        }
        self.plugin_decisions.hold(Held {
            id: 0,
            kind,
            player_net_id: player.net_id,
            target_net_id: u32::from(serial),
            collider_id: 0,
            access: AccessCheck::default(),
            role: i8::try_from(item_type).unwrap_or(-1),
            scenario: 0,
            new_role: -1,
            conn,
            action: Some(Action::Message {
                id,
                payload: payload.to_vec(),
            }),
            since: now,
        })
    }

    /// What plugins ask about that the session does not know itself.
    pub fn set_plugin_view(&mut self, seed: i32, flags: impl Iterator<Item = (ConnectionId, i32)>) {
        if self.plugin_decisions.listening != 0 {
            self.plugin_decisions.seed = seed;
            self.plugin_decisions.flags.extend(flags);
            self.hand_out_asker();
        }
    }

    /// The Remote Admin permissions and the address of a player.
    pub fn set_plugin_account(&mut self, conn: ConnectionId, permissions: u64, address: &str) {
        let known = self.plugin_decisions.accounts.entry(conn).or_default();
        known.0 = permissions;
        if known.1 != address {
            address.clone_into(&mut known.1);
        }
    }

    pub fn plugin_account(&self, conn: ConnectionId) -> Option<(u64, &str)> {
        let (permissions, address) = self.plugin_decisions.accounts.get(&conn)?;
        Some((*permissions, address))
    }

    /// The height of a player's `CharacterController`, 0 for roles without a body.
    pub fn plugin_body_height(&self, conn: ConnectionId) -> f32 {
        self.roles
            .get(&conn)
            .filter(|state| state.is_alive())
            .and_then(|state| self.spawnpoints.stats(i32::from(state.role)))
            .map_or(0.0, |stats| stats.height)
    }

    /// Bits of [`player_flag`]. `None` until the server has told them.
    pub fn plugin_player_flags(&self, conn: ConnectionId) -> Option<i32> {
        let known = self.plugin_decisions.flags.get(&conn)?;
        let disarmed = i32::from(self.is_disarmed(conn)) * player_flag::DISARMED;
        Some(known | disarmed)
    }

    /// `SeedSynchronizer.Seed` and `HolidayUtils.GetActiveHoliday`.
    pub fn plugin_map(&self) -> (i32, i32) {
        (self.plugin_decisions.seed, self.config.active_holiday)
    }

    pub(super) fn plugin_listens(&self, kind: i32) -> bool {
        self.plugin_decisions.listening & kind != 0
    }

    /// Holds a player's `CmdServerInteract` when a plugin decides about it and the player can
    /// reach what they use. False lets the caller carry it out right away.
    pub fn hold_interaction(
        &mut self,
        conn: ConnectionId,
        call: &RemoteCall,
        players: &Players,
        doors: &Doors,
        world: &World,
        now: f64,
    ) -> bool {
        if self.plugin_decisions.listening == 0
            || conn < 0
            || players
                .get(conn)
                .is_none_or(|own| own.net_id != call.net_id)
            || !self.can_interact(conn)
        {
            return false;
        }
        let Ok([a, b, c, d, collider_id]) = <[u8; 5]>::try_from(call.payload.as_slice()) else {
            return false;
        };
        let target = u32::from_le_bytes([a, b, c, d]);
        if self.elevator_handles(target) || self.admin_toy_handles(target) {
            return false;
        }
        let role = self.role(conn).unwrap_or_default();
        let player = |permissions| Interactor {
            position: role.position,
            alive: true,
            permissions,
            bypass: self.has_admin_flag(conn, super::admin::admin_flag::BYPASS_MODE),
        };
        let own = player(self.door_permissions(conn));
        let (kind, access) = if self.lockers.handles(target) {
            (
                listen::LOCKER,
                self.lockers.access(target, collider_id, own, now),
            )
        } else if self.generators.handles(target) {
            (
                listen::GENERATOR,
                self.generators.access(target, collider_id, own, now),
            )
        } else if self.warhead_panels.handles(target) {
            (
                listen::WARHEAD_BUTTON,
                self.warhead_panels.access(target, collider_id, own),
            )
        } else if doors.release_point(target, collider_id).is_some() {
            return false;
        } else {
            let open = doors.interaction_target_state(world, &call.payload);
            let player = player(self.door_permissions_for(conn, open));
            (
                listen::DOOR,
                doors.access(world, target, collider_id, player),
            )
        };
        let Some(access) = access.filter(|_| self.plugin_listens(kind)) else {
            return false;
        };
        // Pressing again does not ask again.
        if self
            .plugin_decisions
            .waiting
            .iter()
            .any(|held| held.conn == conn && held.target_net_id == target)
        {
            return true;
        }
        self.plugin_decisions.hold(Held {
            id: 0,
            kind,
            player_net_id: call.net_id,
            target_net_id: target,
            collider_id,
            access,
            role: role.role,
            scenario: u8::from(self.lockers.is_scp_pedestal(target)),
            new_role: -1,
            conn,
            action: Some(Action::Command(call.clone())),
            since: now,
        })
    }

    /// The answer about a player who stands in the escape zone. Asks for the next one.
    pub(super) fn escape_answer(
        &mut self,
        conn: ConnectionId,
        player_net_id: u32,
        role: i8,
        own: Option<(u8, i8)>,
        now: f64,
    ) -> Option<Answer> {
        let decisions = &mut self.plugin_decisions;
        let answer = decisions
            .escapes
            .remove(&conn)
            .filter(|(asked, _)| *asked == role)
            .map(|(_, answer)| answer);
        if answer.is_some_and(|answer| answer.allow && answer.scenario != 0) {
            return answer;
        }
        if !decisions
            .waiting
            .iter()
            .any(|held| held.conn == conn && held.kind == listen::ESCAPE)
        {
            let (scenario, new_role) = own.unwrap_or((0, crate::roles::role::NONE));
            decisions.hold(Held {
                id: 0,
                kind: listen::ESCAPE,
                player_net_id,
                target_net_id: 0,
                collider_id: 0,
                access: AccessCheck::default(),
                role,
                scenario,
                new_role,
                conn,
                action: None,
                since: now,
            });
        }
        None
    }

    /// Ends the player's effects as the role changes, unless a plugin decides about them.
    pub(super) fn end_role_effects(
        &mut self,
        conn: ConnectionId,
        role: i8,
        new_role: i8,
        now: f64,
        players: &Players,
        world: &mut World,
    ) {
        if self.effects.is_held_before_role(conn) {
            // The role has changed again before the answer.
            self.plugin_decisions
                .waiting
                .retain(|held| held.conn != conn || held.kind != listen::ROLE_EFFECTS);
            self.plugin_decisions
                .role_effects
                .retain(|&(owner, ..)| owner != conn);
            self.effects.end_before_role(conn, players, world, None);
        }
        if self.plugin_listens(listen::ROLE_EFFECTS)
            && let Some(player) = players.get(conn)
            && self.effects.hold_before_role(conn)
        {
            let is_held = self.plugin_decisions.hold(Held {
                id: 0,
                kind: listen::ROLE_EFFECTS,
                player_net_id: player.net_id,
                target_net_id: 0,
                collider_id: 0,
                access: AccessCheck::default(),
                role,
                scenario: 0,
                new_role,
                conn,
                action: None,
                since: now,
            });
            if is_held {
                return;
            }
        }
        self.effects
            .reset(conn, players, world, kept_effect(new_role));
    }

    /// Carries out the answers about effects.
    pub(super) fn finish_role_effects(&mut self, players: &Players, world: &mut World) {
        for (conn, new_role, keep) in std::mem::take(&mut self.plugin_decisions.role_effects) {
            if keep {
                self.effects.keep_before_role(conn);
            } else {
                self.effects
                    .end_before_role(conn, players, world, kept_effect(new_role));
            }
        }
    }

    /// The first action that waits after the one with this id.
    pub fn plugin_next_held(&self, after: i32) -> Option<&Held> {
        self.plugin_decisions
            .waiting
            .iter()
            .find(|held| held.id > after)
    }

    pub fn plugin_answer(&mut self, id: i32, answer: Answer) -> bool {
        let decisions = &mut self.plugin_decisions;
        let Some(at) = decisions.waiting.iter().position(|held| held.id == id) else {
            return false;
        };
        let held = decisions.waiting.remove(at).expect("found above");
        decisions.release(held, Some(answer));
        true
    }

    /// The interactions to carry out now: those answered, and those that waited too long.
    pub fn take_released_interactions(&mut self, now: f64) -> Vec<Released> {
        let decisions = &mut self.plugin_decisions;
        while decisions
            .waiting
            .front()
            .is_some_and(|held| now - held.since > ANSWER_TIME)
        {
            let held = decisions.waiting.pop_front().expect("checked above");
            decisions.release(held, None);
        }
        std::mem::take(&mut decisions.released)
    }

    /// Gives one player every permission while their released interaction runs.
    pub fn grant_interaction(&mut self, conn: Option<ConnectionId>) {
        self.plugin_decisions.granted = conn;
    }

    pub(super) fn is_interaction_granted(&self, conn: ConnectionId) -> bool {
        self.plugin_decisions.granted == Some(conn)
    }

    pub(super) fn record_hit(&mut self, hit: Hit) {
        let hits = &mut self.plugin_decisions.hits;
        if hits.len() == MAX_HITS {
            hits.pop_front();
        }
        hits.push_back(hit);
    }

    pub fn plugin_next_hit(&mut self) -> Option<Hit> {
        self.plugin_decisions.hits.pop_front()
    }

    pub(super) fn forget_plugin_decisions(&mut self, conn: ConnectionId) {
        self.plugin_decisions.forget(conn);
    }
}

/// What the handler of a hit tells about it.
pub(super) fn hit_of(handler: &DamageHandler) -> Hit {
    let (kind, translation) = handler.plugin_tag();
    let mut hit = Hit {
        kind,
        translation,
        damage: handler.damage,
        weapon: -1,
        ..Default::default()
    };
    match &handler.kind {
        Kind::Firearm { weapon, hitbox, .. } | Kind::CustomReasonFirearm { weapon, hitbox, .. } => {
            hit.weapon = *weapon;
            hit.hitbox = *hitbox as u8;
        }
        Kind::Scp049 { attack_type } | Kind::Scp096 { attack_type } => hit.subtype = *attack_type,
        Kind::Scp3114 { subtype, .. } => hit.subtype = *subtype,
        _ => {}
    }
    hit
}

/// `BecomingFlamingo.OnRoleChanged` calls the base only for an `Scp1507Role`, so the effect
/// survives becoming a flamingo but is cleared on every other role change.
fn kept_effect(new_role: i8) -> Option<Effect> {
    crate::roles::is_flamingo(new_role).then_some(Effect::BecomingFlamingo)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(conn: ConnectionId, scenario: u8) -> Held {
        Held {
            id: 0,
            kind: listen::DOOR,
            player_net_id: 1,
            target_net_id: 2,
            collider_id: 0,
            access: AccessCheck::default(),
            role: 1,
            scenario,
            new_role: 8,
            conn,
            action: (scenario == 0).then(|| {
                Action::Command(RemoteCall {
                    net_id: 1,
                    component_index: 0,
                    function_hash: 0,
                    payload: vec![2, 0, 0, 0, 0],
                })
            }),
            since: 0.0,
        }
    }

    const REFUSED: Answer = Answer {
        allow: false,
        grant: false,
        new_role: -1,
        scenario: 0,
    };

    fn asker(kinds: i32, judge: impl Fn(&mut Question) + Send + Sync + 'static) -> Asker {
        Asker {
            judge: Some(Arc::new(judge)),
            kinds,
        }
    }

    #[test]
    fn a_plugin_changes_or_refuses_what_it_is_asked_about() {
        let subject = Subject {
            item: 1,
            ..Subject::default()
        };
        let ask = |asker: &Asker, kind| {
            asker
                .ask(kind, 1, subject, [0.0; 3], "")
                .map(|answer| answer.item)
        };
        let changes = asker(listen::CHANGE_ROLE, |question| question.subject.item = 8);
        assert_eq!(ask(&changes, listen::CHANGE_ROLE), Some(8));
        // Nobody listens for this one.
        assert_eq!(ask(&changes, listen::DROP_ITEM), Some(1));
        let refuses = asker(listen::CHANGE_ROLE, |question| question.allowed = false);
        assert_eq!(ask(&refuses, listen::CHANGE_ROLE), None);
    }

    #[test]
    fn a_refused_interaction_is_dropped_and_an_unanswered_one_goes_on() {
        let mut decisions = PluginDecisions::default();
        decisions.release(held(1, 0), Some(REFUSED));
        assert!(decisions.released.is_empty());
        decisions.release(held(1, 0), None);
        assert_eq!(decisions.released.len(), 1);
        assert!(!decisions.released[0].grant);
    }

    #[test]
    fn an_unanswered_escape_keeps_the_games_own_outcome() {
        let mut decisions = PluginDecisions::default();
        decisions.release(held(1, 1), None);
        let (role, answer) = decisions.escapes[&1];
        assert_eq!(
            (role, answer.allow, answer.new_role, answer.scenario),
            (1, true, 8, 1)
        );
    }

    #[test]
    fn unanswered_effects_end_and_allowed_ones_stay() {
        let mut decisions = PluginDecisions::default();
        let mut effects = held(1, 0);
        effects.kind = listen::ROLE_EFFECTS;
        effects.action = None;
        decisions.release(effects.clone(), None);
        let allowed = Answer {
            allow: true,
            ..REFUSED
        };
        decisions.release(effects, Some(allowed));
        assert_eq!(decisions.role_effects, [(1, 8, false), (1, 8, true)]);
    }

    #[test]
    fn a_full_queue_does_not_hold_and_leaving_empties_it() {
        let mut decisions = PluginDecisions::default();
        for _ in 0..MAX_HELD {
            assert!(decisions.hold(held(1, 0)));
        }
        assert!(!decisions.hold(held(1, 0)));
        decisions.forget(1);
        assert!(decisions.waiting.is_empty());
    }
}
