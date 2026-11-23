//! SCP-559 (`Scp559Cake`): the Christmas cake NetworkBehaviour. Spawns at a
//! `Scp559Spawnpoint` in the room with the most humans not already under `Scp559Effect`,
//! stays 120 s, hides 30 s, repeats. A human interaction takes a slice (10 per appearance)
//! and enables `Scp559Effect` until healed by SCP-500 or a role change.

use sl_net::MirrorServer;
use sl_net::world::World;
use sl_proto::ObjectTemplate;

use crate::geometry::{Vec3, add, sqr_distance};
use crate::objects::{instantiate, set_sync_var};
use crate::roles::is_human;

/// The `Scp559Cake` component.
pub const SCRIPT: &str = "Scp559Cake";
/// `Scp559Cake.TryGetSpawnPoint`: the pedestal-less spawnpoint sinks the cake by this much.
const HIDE_PEDESTAL_DROP: f32 = 1.042;

/// The cake's serialized settings (`Scp559Cake` fields from identities.json).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CakeParams {
    pub max_slices: u8,
    pub spawned_duration: f32,
    pub respawn_time: f32,
    pub cake_radius: f32,
}

impl CakeParams {
    pub fn from_template(template: &ObjectTemplate) -> Option<Self> {
        let b = &template.behaviours[template.behaviour_index(SCRIPT)?];
        let f = |name: &str| b.settings.get(name)?.as_f64().map(|v| v as f32);
        Some(Self {
            max_slices: b.settings.get("_maxSlices")?.as_u64()? as u8,
            spawned_duration: f("_spawnedDuration")?,
            respawn_time: f("_respawnTime")?,
            cake_radius: f("_cakeRadius")?,
        })
    }
}

/// A `Scp559Spawnpoint` placed in a generated room (world pose).
#[derive(Clone, Copy, Debug)]
pub struct CakeSpot {
    pub position: Vec3,
    pub hide_pedestal: bool,
}

/// What the session does for the cake this frame.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    SyncVar(&'static str, serde_json::Value),
}

/// The server-side cake (`Scp559Cake`'s SyncVars and cycle timer).
#[derive(Clone, Debug)]
pub struct Cake {
    pub net_id: u32,
    template: ObjectTemplate,
    pub remaining_slices: u8,
    pub is_spawned: bool,
    pub has_pedestal: bool,
    pub position: Vec3,
    remaining_time: f32,
}

impl Cake {
    /// Spawns the object hidden (`_isSpawned` false, the cycle starts after `respawn_time`).
    pub fn spawn(
        template: &ObjectTemplate,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Option<Self> {
        let params = CakeParams::from_template(template)?;
        let mut object = instantiate(template);
        object.position = [0.0; 3];
        let net_id = world.spawn(server, object, None, now);
        Some(Self {
            net_id,
            template: template.clone(),
            remaining_slices: 0,
            is_spawned: false,
            has_pedestal: false,
            position: [0.0; 3],
            remaining_time: params.respawn_time,
        })
    }

    fn sync(&self, name: &'static str, value: serde_json::Value) -> Action {
        Action::SyncVar(name, value)
    }

    /// `Scp559Cake.UpdateServer`: the appear/hide cycle. `pick_spot` runs
    /// `TryGetSpawnPoint` (the session counts humans per room and checks the sphere).
    pub fn update(
        &mut self,
        p: &CakeParams,
        dt: f32,
        round_started: bool,
        round_length: f64,
        mut pick_spot: impl FnMut() -> Option<CakeSpot>,
    ) -> Vec<Action> {
        let mut out = Vec::new();
        self.remaining_time -= dt;
        if self.remaining_time > 0.0 {
            return out;
        }
        if self.is_spawned {
            self.is_spawned = false;
            out.push(self.sync("_isSpawned", serde_json::json!(false)));
            self.remaining_time = p.respawn_time;
        } else if round_started
            && round_length >= f64::from(p.respawn_time)
            && let Some(spot) = pick_spot()
        {
            let position = if spot.hide_pedestal {
                add(spot.position, [0.0, -HIDE_PEDESTAL_DROP, 0.0])
            } else {
                spot.position
            };
            self.position = position;
            out.push(self.sync(
                "_position",
                serde_json::json!({"x": position[0], "y": position[1], "z": position[2]}),
            ));
            self.is_spawned = true;
            out.push(self.sync("_isSpawned", serde_json::json!(true)));
            self.has_pedestal = !spot.hide_pedestal;
            out.push(self.sync("_hasPedestal", serde_json::json!(self.has_pedestal)));
            self.remaining_slices = p.max_slices;
            out.push(self.sync("_remainingSlices", serde_json::json!(self.remaining_slices)));
            self.remaining_time = p.spawned_duration;
        }
        out
    }

    /// `Scp559Cake.ServerInteract`: a human takes a slice when not already affected.
    /// Returns whether `Scp559Effect` should be enabled.
    pub fn interact(&mut self, role: i8, already_affected: bool) -> Option<Action> {
        if !self.is_spawned || !is_human(role) || self.remaining_slices == 0 || already_affected {
            return None;
        }
        self.remaining_slices -= 1;
        Some(self.sync("_remainingSlices", serde_json::json!(self.remaining_slices)))
    }

    /// Applies an `Action::SyncVar` to the networked object (and moves it for `_position`,
    /// the `SetPosition` hook).
    pub fn apply_sync(
        &mut self,
        schema: &sl_proto::Schema,
        world: &mut World,
        name: &str,
        value: serde_json::Value,
    ) {
        if let Some(object) = world.get_mut(self.net_id) {
            let _ = set_sync_var(schema, &self.template, object, SCRIPT, name, value);
            if name == "_position" {
                object.position = self.position;
            }
        }
    }
}

/// `Scp559Cake.TryGetSpawnPoint`: among the rooms with the most humans lacking the effect,
/// the spawnpoints whose sphere is clear, picked at random. `humans` are
/// `(room index, has the effect)` for every human; `spots` are the room's spawnpoints;
/// `clear` answers the `Physics.CheckSphere` on Pickup|Hitbox.
pub fn pick_spawnpoint(
    humans: &[(usize, bool)],
    spots: &[(usize, CakeSpot)],
    cake_radius: f32,
    clear: impl Fn(Vec3, f32) -> bool,
    rng: &mut impl rand::Rng,
) -> Option<CakeSpot> {
    use rand::seq::SliceRandom;
    let mut counts: std::collections::HashMap<usize, i32> = std::collections::HashMap::new();
    let mut best = 0;
    for &(room, affected) in humans {
        if !spots.iter().any(|(r, _)| *r == room) {
            continue;
        }
        let count = counts.entry(room).or_insert(0);
        if !affected {
            *count += 1;
        }
        best = best.max(*count);
    }
    let possible: Vec<CakeSpot> = spots
        .iter()
        .filter(|(room, _)| counts.get(room).is_some_and(|c| *c >= best))
        .map(|(_, spot)| *spot)
        .filter(|spot| clear(spot.position, cake_radius))
        .collect();
    possible.choose(rng).copied()
}

/// The interaction distance check (`StandardDistanceVerification.Default`, 2.42 m) is the
/// session's; this helper only exposes the cake's position for it.
pub fn within_reach(cake: &Cake, position: Vec3, max_distance_sqr: f32) -> bool {
    sqr_distance(cake.position, position) <= max_distance_sqr
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params() -> CakeParams {
        CakeParams {
            max_slices: 10,
            spawned_duration: 120.0,
            respawn_time: 30.0,
            cake_radius: 0.35,
        }
    }

    fn cake() -> Cake {
        Cake {
            net_id: 1,
            template: ObjectTemplate {
                scene_id: 0,
                asset_id: 0,
                server_only: false,
                object: "SCP-559 Cake".into(),
                local_scale: [1.0; 3],
                local_position: [0.0; 3],
                local_rotation: [0.0, 0.0, 0.0, 1.0],
                net_id_waypoint: false,
                colliders: Vec::new(),
                behaviours: Vec::new(),
            },
            remaining_slices: 0,
            is_spawned: false,
            has_pedestal: false,
            position: [0.0; 3],
            remaining_time: 0.0,
        }
    }

    #[test]
    fn cycle_spawns_then_hides() {
        let mut c = cake();
        let p = params();
        let spot = CakeSpot {
            position: [1.0, 2.0, 3.0],
            hide_pedestal: false,
        };
        let out = c.update(&p, 0.1, true, 60.0, || Some(spot));
        assert!(c.is_spawned);
        assert_eq!(c.remaining_slices, 10);
        assert!(c.has_pedestal);
        assert_eq!(c.position, [1.0, 2.0, 3.0]);
        assert!(out.iter().any(
            |a| matches!(a, Action::SyncVar("_isSpawned", v) if v == &serde_json::json!(true))
        ));
        // 120 s later it hides.
        let out = c.update(&p, 121.0, true, 200.0, || Some(spot));
        assert!(!c.is_spawned);
        assert!(out.iter().any(
            |a| matches!(a, Action::SyncVar("_isSpawned", v) if v == &serde_json::json!(false))
        ));
    }

    #[test]
    fn hide_pedestal_drops_the_cake() {
        let mut c = cake();
        let p = params();
        let spot = CakeSpot {
            position: [0.0, 5.0, 0.0],
            hide_pedestal: true,
        };
        c.update(&p, 0.1, true, 60.0, || Some(spot));
        assert!(!c.has_pedestal);
        assert!((c.position[1] - (5.0 - 1.042)).abs() < 1e-4);
    }

    #[test]
    fn interact_takes_one_slice_per_human() {
        let mut c = cake();
        let p = params();
        c.update(&p, 0.1, true, 60.0, || {
            Some(CakeSpot {
                position: [0.0; 3],
                hide_pedestal: false,
            })
        });
        assert!(c.interact(crate::roles::role::CLASS_D, false).is_some());
        assert_eq!(c.remaining_slices, 9);
        // Already affected: no slice.
        assert!(c.interact(crate::roles::role::CLASS_D, true).is_none());
        assert_eq!(c.remaining_slices, 9);
        // SCPs cannot eat.
        assert!(c.interact(crate::roles::role::SCP_173, false).is_none());
        // Empty cake refuses.
        c.remaining_slices = 0;
        assert!(c.interact(crate::roles::role::CLASS_D, false).is_none());
    }

    #[test]
    fn spawnpoint_prefers_the_room_with_most_uneffected_humans() {
        let mut rng = rand::thread_rng();
        let spots = [
            (
                0,
                CakeSpot {
                    position: [0.0; 3],
                    hide_pedestal: false,
                },
            ),
            (
                1,
                CakeSpot {
                    position: [10.0, 0.0, 0.0],
                    hide_pedestal: false,
                },
            ),
        ];
        // Room 1 has two humans without the effect, room 0 one affected.
        let humans = [(0, true), (1, false), (1, false)];
        let spot = pick_spawnpoint(&humans, &spots, 0.35, |_, _| true, &mut rng).unwrap();
        assert_eq!(spot.position, [10.0, 0.0, 0.0]);
        // A blocked sphere excludes the spot.
        assert!(pick_spawnpoint(&humans, &spots, 0.35, |_, _| false, &mut rng).is_none());
    }
}
