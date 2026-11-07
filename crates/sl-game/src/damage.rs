//! Damage and death (`PlayerStats.DealDamage`, `KillPlayer`): what the victim's death screen says,
//! the ragdoll left behind (`RagdollManager.ServerSpawnRagdoll`) and the attacker's hitmarker.
//!
//! Only the instant kills of SCPs are ported (`ScpDamageHandler` with `Damage = -1`).

use std::collections::HashMap;

use mirror_proto::NetworkWriter;
use sl_net::world::World;
use sl_net::{ConnectionId, MirrorServer};
use sl_proto::{ObjectTemplate, Templates};

use crate::fpc::write_player_id;
use crate::geometry::{add, multiply, yaw_rotation};
use crate::objects::instantiate;
use crate::spawnpoints::{HumanRoleData, RagdollPrefabData, base_role};
use crate::waypoints::Waypoints;

pub const HITMARKER: &str = "Hitmarker+HitmarkerMessage";

/// `DamageHandlers.DefinedConstructors` index of `ScpDamageHandler`.
const SCP_DAMAGE_HANDLER: u8 = 4;
/// `SpectatorSpawnReason.KilledByPlayer`.
const KILLED_BY_PLAYER: u8 = 1;
/// `HitmarkerType.Regular`.
const HITMARKER_REGULAR: i32 = 1;

/// `DeathTranslations` ids.
pub mod translation {
    pub const SCP173: u8 = 16;
}

/// Who killed a player: the `Footprint` of an `AttackerDamageHandler`.
#[derive(Clone, Debug, PartialEq)]
pub struct Attacker {
    pub net_id: u32,
    pub player_id: i32,
    pub nickname: String,
    pub role: i8,
}

/// An `ScpDamageHandler` kill.
#[derive(Clone, Debug, PartialEq)]
pub struct ScpKill {
    pub attacker: Attacker,
    /// `DeathTranslation.Id`.
    pub translation: u8,
}

impl ScpKill {
    /// `AttackerDamageHandler.WriteDeathScreen`: the spectator's private spawn data.
    pub fn write_death_screen(&self, w: &mut NetworkWriter) {
        w.write_u8(KILLED_BY_PLAYER)
            .write_u32(self.attacker.net_id)
            .write_string(Some(&self.attacker.nickname))
            .write_i8(self.attacker.role);
    }

    /// `WriteDamageHandler`: the id, then `StandardDamageHandler` (the victim's velocity in
    /// cm/s), `AttackerDamageHandler` (the attacker) and `ScpDamageHandler` (the translation).
    pub fn write_handler(&self, w: &mut NetworkWriter, velocity: [f32; 3]) {
        w.write_u8(SCP_DAMAGE_HANDLER);
        // StartVelocity.y = Max(y, 0).
        let v = [velocity[0], velocity[1].max(0.0), velocity[2]];
        for c in v {
            w.write_i16((c * 100.0).round_ties_even().clamp(-32768.0, 32767.0) as i16);
        }
        write_player_id(w, self.attacker.player_id);
        w.write_u8(self.translation);
    }
}

/// `Hitmarker.HitmarkerMessage` for `SendHitmarkerDirectly(hub, size)`.
pub fn write_hitmarker(w: &mut NetworkWriter, size: f32) {
    let size = size.clamp(0.0, 2.55);
    w.write_u8((size / 2.55 * 255.0).round_ties_even() as u8)
        .write_bool(true)
        .write_i32(HITMARKER_REGULAR);
}

/// The player a ragdoll is made of, as it was when it died.
#[derive(Clone, Debug, PartialEq)]
pub struct DeadPlayer {
    pub conn: ConnectionId,
    pub player_id: i32,
    pub role: i8,
    pub nickname: String,
    /// `transform.position`.
    pub position: [f32; 3],
    pub yaw: f32,
    pub velocity: [f32; 3],
}

/// Ragdoll prefabs by role.
#[derive(Default)]
pub struct Ragdolls {
    by_role: HashMap<i8, (ObjectTemplate, RagdollPrefabData)>,
    /// `RagdollSerialGenerator`.
    last_serial: u16,
}

impl Ragdolls {
    pub fn new(roles: &[HumanRoleData], templates: &Templates) -> Self {
        let mut by_role = HashMap::new();
        for r in roles {
            let Some(data) = base_role(roles, r.role).and_then(|b| b.ragdoll.clone()) else {
                continue;
            };
            if let Some(t) = templates.prefabs.values().find(|t| t.object == data.object) {
                by_role.insert(r.role as i8, (t.clone(), data));
            }
        }
        Self {
            by_role,
            last_serial: 0,
        }
    }

    fn next_serial(&mut self) -> u16 {
        self.last_serial = if self.last_serial == u16::MAX {
            1
        } else {
            self.last_serial + 1
        };
        self.last_serial
    }

    /// `ServerSpawnRagdoll`: the prefab with `RagdollData` set, spawned for everyone.
    pub fn spawn(
        &mut self,
        world: &mut World,
        server: &mut MirrorServer,
        waypoints: &Waypoints,
        dead: &DeadPlayer,
        kill: &ScpKill,
        now: f64,
    ) -> Option<u32> {
        let (template, data) = self.by_role.get(&dead.role)?;
        let (template, data) = (template.clone(), data.clone());
        let serial = self.next_serial();
        // RagdollData: the hub's transform offset by the prefab's.
        let position = add(dead.position, data.local_position);
        let rotation = multiply(yaw_rotation(dead.yaw), data.local_rotation);
        let relative = waypoints.relative(position);
        let mut w = NetworkWriter::new();
        w.write_u8(dead.role as u8)
            .write_string(Some(&dead.nickname));
        kill.write_handler(&mut w, dead.velocity);
        relative.write(&mut w);
        // LowPrecisionQuaternion of the rotation relative to the waypoint (identity for
        // NetIdWaypoints).
        for c in rotation {
            w.write_i8((c * 127.0) as i8);
        }
        w.write_vector3(data.local_scale)
            .write_f64(now)
            .write_u16(serial);
        write_player_id(&mut w, dead.player_id);

        let mut object = instantiate(&template);
        // OnSyncDataChanged places the ragdoll before it is spawned.
        object.position = waypoints.world(&relative);
        object.rotation = rotation;
        object.scale = data.local_scale;
        let state = object.components.first_mut()?.state_mut();
        state.sync_vars.set(0, w.into_bytes());
        Some(world.spawn(server, object, None, now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn death_screen_and_handler() {
        let kill = ScpKill {
            attacker: Attacker {
                net_id: 9,
                player_id: 2,
                nickname: "a".into(),
                role: 0,
            },
            translation: translation::SCP173,
        };
        let mut w = NetworkWriter::new();
        kill.write_death_screen(&mut w);
        assert_eq!(w.as_bytes(), &[1, 9, 0, 0, 0, 2, 0, b'a', 0]);
        let mut w = NetworkWriter::new();
        kill.write_handler(&mut w, [1.0, -3.0, 0.005]);
        assert_eq!(w.as_bytes(), &[4, 100, 0, 0, 0, 0, 0, 2, 16]);
        let mut w = NetworkWriter::new();
        write_hitmarker(&mut w, 1.0);
        assert_eq!(w.as_bytes(), &[100, 1, 1, 0, 0, 0]);
    }
}
