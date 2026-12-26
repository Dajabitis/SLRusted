//! Asks plugins about the abilities of SCPs.
//!
//! An ability first runs on the SCP's own state and only then on the world, so a refused one is
//! taken back by keeping the state from before and dropping what it would have done.

use sl_net::ConnectionId;

use super::decisions::{Subject, action, listen};
use crate::players::Players;
use crate::roles::PlayerRole;
use crate::session::Session;
use crate::{scp049, scp079, scp096, scp106, scp173, scp939, scp3114};

/// What an SCP is about to do.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Ability {
    /// One of [`action`].
    pub action: u8,
    pub target: Option<ConnectionId>,
    /// The door, when there is no target.
    pub net_id: u32,
    pub detail: i32,
    pub position: [f32; 3],
}

impl Ability {
    fn new(action: u8) -> Self {
        Self {
            action,
            ..Self::default()
        }
    }

    fn at(action: u8, target: ConnectionId) -> Self {
        Self {
            target: Some(target),
            ..Self::new(action)
        }
    }

    fn state(action: u8, on: bool) -> Self {
        Self {
            detail: i32::from(on),
            ..Self::new(action)
        }
    }
}

/// The ability that a command of an SCP came to, told from its state before and after.
pub(crate) trait UsesAbility: Clone {
    type Action;
    fn ability(before: &Self, after: &Self, actions: &[Self::Action]) -> Option<Ability>;

    /// A hit that is asked about by itself, so that the others still count.
    fn hit(_: &Self::Action) -> Option<Ability> {
        None
    }
}

impl UsesAbility for scp049::Scp049 {
    type Action = scp049::Action;

    fn ability(before: &Self, after: &Self, actions: &[scp049::Action]) -> Option<Ability> {
        let attack = actions.iter().find_map(|a| match a {
            scp049::Action::Damage { target, .. } => Some((*target, true)),
            scp049::Action::CardiacArrest { target, .. } => Some((*target, false)),
            _ => None,
        });
        if let Some((target, kills)) = attack {
            return Some(Ability {
                detail: i32::from(kills),
                ..Ability::at(action::SCP049_ATTACK, target)
            });
        }
        if let Some(target) = after.sense_target_conn()
            && before.sense_target_conn() != Some(target)
        {
            return Some(Ability::at(action::SCP049_SENSE, target));
        }
        (after.call_triggered && !before.call_triggered).then(|| Ability::new(action::SCP049_CALL))
    }
}

impl UsesAbility for scp079::Scp079 {
    type Action = scp079::Action;

    fn ability(before: &Self, after: &Self, actions: &[scp079::Action]) -> Option<Ability> {
        for a in actions {
            match a {
                scp079::Action::CameraChanged => {
                    return Some(Ability {
                        detail: i32::from(after.camera),
                        ..Ability::new(action::SCP079_CAMERA)
                    });
                }
                scp079::Action::BlackoutRoom { .. } => {
                    return Some(Ability::new(action::SCP079_BLACKOUT_ROOM));
                }
                scp079::Action::BlackoutZone { zone, .. } => {
                    return Some(Ability {
                        detail: *zone,
                        ..Ability::new(action::SCP079_BLACKOUT_ZONE)
                    });
                }
                _ => {}
            }
        }
        if after.lockdown_room.is_some() && before.lockdown_room.is_none() {
            return Some(Ability::new(action::SCP079_LOCKDOWN));
        }
        let door = |action, net_id| Ability {
            net_id,
            ..Ability::new(action)
        };
        match (before.locked_door, after.locked_door) {
            (old, Some(new)) if old != Some(new) => Some(door(action::SCP079_LOCK_DOOR, new)),
            (Some(old), None) => Some(door(action::SCP079_UNLOCK_DOOR, old)),
            _ => None,
        }
    }
}

impl UsesAbility for scp096::Scp096 {
    type Action = scp096::Action;

    fn ability(before: &Self, after: &Self, actions: &[scp096::Action]) -> Option<Ability> {
        let gate = actions.iter().find_map(|a| match a {
            scp096::Action::PryGate { gate } => Some(gate.net_id),
            _ => None,
        });
        if let Some(net_id) = gate {
            return Some(Ability {
                net_id,
                ..Ability::new(action::SCP096_PRY_GATE)
            });
        }
        if after.is_charging() && !before.is_charging() {
            return Some(Ability::new(action::SCP096_CHARGE));
        }
        (after.is_trying_not_to_cry() && !before.is_trying_not_to_cry())
            .then(|| Ability::new(action::SCP096_TRY_NOT_TO_CRY))
    }
}

impl UsesAbility for scp106::Scp106 {
    type Action = scp106::Action;

    fn ability(before: &Self, after: &Self, actions: &[scp106::Action]) -> Option<Ability> {
        let target = actions.iter().find_map(|a| match a {
            scp106::Action::Damage { target, .. } | scp106::Action::Capture { target } => {
                Some(*target)
            }
            _ => None,
        });
        if let Some(target) = target {
            return Some(Ability::at(action::SCP106_ATTACK, target));
        }
        if after.stalk_active != before.stalk_active {
            return Some(Ability::state(action::SCP106_STALK, after.stalk_active));
        }
        (after.atlas_active && !before.atlas_active).then(|| Ability {
            position: after.atlas_destination(),
            ..Ability::new(action::SCP106_ATLAS)
        })
    }
}

impl UsesAbility for scp173::Scp173 {
    type Action = scp173::Action;

    fn ability(before: &Self, after: &Self, actions: &[scp173::Action]) -> Option<Ability> {
        for a in actions {
            match a {
                scp173::Action::Teleport(position) => {
                    return Some(Ability {
                        position: *position,
                        ..Ability::new(action::SCP173_TELEPORT)
                    });
                }
                scp173::Action::Tantrum(_) => return Some(Ability::new(action::SCP173_TANTRUM)),
                _ => {}
            }
        }
        (after.breakneck_active() != before.breakneck_active())
            .then(|| Ability::state(action::SCP173_BREAKNECK, after.breakneck_active()))
    }

    fn hit(a: &scp173::Action) -> Option<Ability> {
        match a {
            scp173::Action::Kill(target) => Some(Ability::at(action::SCP173_SNAP, *target)),
            _ => None,
        }
    }
}

impl UsesAbility for scp939::Scp939 {
    type Action = scp939::Action;

    fn ability(before: &Self, after: &Self, actions: &[scp939::Action]) -> Option<Ability> {
        use scp939::lunge_state::TRIGGERED;
        if after.lunge_state == TRIGGERED && before.lunge_state != TRIGGERED {
            return Some(Ability::new(action::SCP939_LUNGE));
        }
        actions
            .iter()
            .any(|a| matches!(a, scp939::Action::SpawnCloud { .. }))
            .then(|| Ability::new(action::SCP939_CLOUD))
    }

    fn hit(a: &scp939::Action) -> Option<Ability> {
        match a {
            scp939::Action::Damage { target, .. } => {
                Some(Ability::at(action::SCP939_ATTACK, *target))
            }
            _ => None,
        }
    }
}

impl UsesAbility for scp3114::Scp3114 {
    type Action = scp3114::Action;

    fn ability(before: &Self, after: &Self, _: &[scp3114::Action]) -> Option<Ability> {
        if after.is_disguising() && !before.is_disguising() {
            return Some(Ability::new(action::SCP3114_DISGUISE));
        }
        if before.disguised() && !after.disguised() {
            return Some(Ability::new(action::SCP3114_REVEAL));
        }
        if let Some(target) = &after.target
            && before.target.is_none()
        {
            return Some(Ability::at(action::SCP3114_STRANGLE, target.victim));
        }
        (after.dancing && !before.dancing).then(|| Ability {
            detail: i32::from(after.dance_id()),
            ..Ability::new(action::SCP3114_DANCE)
        })
    }
}

impl Session {
    pub(crate) fn asks_about_actions(&self) -> bool {
        self.plugin_asker().asks(listen::ACTION)
    }

    /// The state of an SCP to go back to, when plugins may refuse what comes next.
    pub(crate) fn before_ability<S: UsesAbility>(&self, state: &S) -> Option<S> {
        self.asks_about_actions().then(|| state.clone())
    }

    /// Takes back an ability that plugins refuse. True when it did.
    pub(crate) fn judge_ability<S: UsesAbility>(
        &self,
        owner: ConnectionId,
        before: Option<S>,
        after: &mut S,
        actions: &mut Vec<S::Action>,
    ) -> bool {
        let Some(before) = before else {
            return false;
        };
        if let Some(ability) = S::ability(&before, after, actions)
            && !self.allows_ability(owner, ability)
        {
            *after = before;
            actions.clear();
            return true;
        }
        actions.retain(|a| S::hit(a).is_none_or(|hit| self.allows_ability(owner, hit)));
        false
    }

    pub(crate) fn allows_ability(&self, owner: ConnectionId, ability: Ability) -> bool {
        let net_id = |conn| self.players_net_id(conn).unwrap_or(0);
        // What SCP-079 does, it does where its camera is.
        let camera = self.scp079.get(&owner).map(|scp| scp.camera);
        let camera = match ability.action {
            action::SCP079_CAMERA => u16::try_from(ability.detail).ok(),
            _ => camera,
        };
        let subject = Subject {
            net_id: ability.target.map_or(ability.net_id, net_id),
            item: -1,
            detail: ability.detail,
            action: ability.action,
            ..Subject::default()
        };
        let position = camera
            .filter(|_| ability.position == [0.0; 3])
            .and_then(|camera| self.scp079_cameras.position_of(camera))
            .unwrap_or(ability.position);
        let room = camera.and_then(|camera| self.scp079_camera_room(camera));
        self.plugin_asker()
            .act_in(net_id(owner), subject, position, room)
    }

    /// `PlayerEvents.Spawning`. `before` is where the player was.
    pub(in crate::session) fn ask_about_spawn(
        &self,
        conn: ConnectionId,
        state: &mut PlayerRole,
        before: PlayerRole,
        players: &Players,
    ) {
        if !self.asks_about_actions() {
            return;
        }
        let subject = Subject {
            item: i32::from(state.role),
            detail: i32::from(state.spawn_flags & crate::roles::spawn_flags::USE_SPAWNPOINT != 0),
            action: action::SPAWN,
            ..Subject::default()
        };
        let player = players.get(conn).map_or(0, |player| player.net_id);
        let answer = self
            .plugin_asker()
            .act(player, subject, state.position, state.yaw, "")
            .filter(|answer| answer.subject.detail != 0);
        match answer {
            Some(answer)
                if answer.hit.position.iter().all(|v| v.is_finite())
                    && answer.duration.is_finite() =>
            {
                state.position = answer.hit.position;
                state.yaw = answer.duration;
            }
            _ => {
                state.position = before.position;
                state.yaw = before.yaw;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hit_is_told_from_the_other_actions() {
        let hit = scp173::Scp173::hit(&scp173::Action::Kill(3));
        assert_eq!(hit, Some(Ability::at(action::SCP173_SNAP, 3)));
        assert_eq!(scp173::Scp173::hit(&scp173::Action::Hitmarker), None);
    }

    #[test]
    fn breakneck_speeds_are_told_both_ways() {
        let mut fast = scp173::Scp173::spawn(0.0);
        let slow = fast.clone();
        fast.set_breakneck_since(Some(1.0));
        let told = |before, after| scp173::Scp173::ability(before, after, &[]);
        let ability = |on| Some(Ability::state(action::SCP173_BREAKNECK, on));
        assert_eq!(told(&slow, &fast), ability(true));
        assert_eq!(told(&fast, &slow), ability(false));
        assert_eq!(told(&slow, &slow), None);
    }
}
