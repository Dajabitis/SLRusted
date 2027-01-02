//! The numbers that SLForge and the server share about decisions.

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
    /// [`action::VOICE`](super::action::VOICE) and what follows from it, far too many for
    /// [`ACTION`].
    pub const VOICE: i32 = 1 << 30;
    pub const ALL: i32 = i32::MAX;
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
    /// Only tells what `cleanup corpses` has done: `item` is 1 with an amount in `detail`, the text
    /// is its answer.
    pub const CLEANED_CORPSES: u8 = 28;
    /// Somebody steps into the sinkhole `net_id`; `item` is 1 for one that a plugin has made.
    pub const SINKHOLE: u8 = 29;
    /// A command is about to run. `item` is the `CommandType`, `detail` whether it exists. The text
    /// is its name and its arguments with U+001F between them; a plugin may change it.
    pub const COMMAND: u8 = 30;
    /// A command has run. `detail` is whether it worked. After the text above come U+001E and the
    /// answer. A plugin may change both, and cannot refuse.
    pub const COMMAND_DONE: u8 = 31;
    /// The text may be changed.
    pub const ADMIN_CHAT: u8 = 32;
    /// `item` is the `BanType`, the text the line of the ban's file. A plugin may change both.
    pub const BAN_ISSUE: u8 = 33;
    /// The same with the old ban in a second line.
    pub const BAN_UPDATE: u8 = 34;
    /// Nothing may be changed. The text is empty when there is no such ban.
    pub const BAN_REVOKE: u8 = 35;
    /// Asked as [`listen::VOICE`](super::listen::VOICE). `item` is the `VoiceChatChannel`, the text
    /// the sound in base64; a plugin may change both. It sets `detail` to hear of every listener.
    pub const VOICE: u8 = 36;
    /// The same for the listener `net_id`, also for channel 0, which they do not hear.
    pub const VOICE_HEARD: u8 = 37;
    /// `item` is the `ObjectiveIndex`, `net_id` the victim or the generator, the text an
    /// `ObjectiveReward` as JSON, which a plugin may change.
    pub const OBJECTIVE: u8 = 38;
    /// `item` is the `Faction` and the duration its new influence. A plugin may change both.
    pub const INFLUENCE: u8 = 39;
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
    /// `item` is the `Faction`, `detail` the influence it takes, `serial` which one it is.
    pub const MILESTONE: u8 = 70;
}

pub mod player_flag {
    /// `PlayerAuthenticationManager.DoNotTrack`.
    pub const DO_NOT_TRACK: i32 = 1;
    /// `ServerRoles.RemoteAdmin`.
    pub const REMOTE_ADMIN: i32 = 1 << 1;
    /// `DisarmedPlayers.IsDisarmed`, which the session adds itself.
    pub const DISARMED: i32 = 1 << 2;
}
