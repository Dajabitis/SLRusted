//! Owner-thread delivery of built-in PB2 SCP-953 voice events.

use sl_net::{ConnectionId, MirrorServer, world::World};

use super::Session;
use crate::damage::{DamageHandler, Health, Kind};
use crate::geometry::{angle_2d, sqr_distance};
use crate::players::Players;
use crate::roles::{is_human, role};
use crate::scp173::{DEFAULT_X_SCREEN_EDGE, Recipients, Y_SCREEN_EDGE};
use crate::scp953::voice;

impl Session {
    /// The optional ordinary PB2 pack contains no audio or subtitle strings.
    pub fn load_scp953_voice(&mut self, world: &std::path::Path) -> std::io::Result<bool> {
        self.scp953_voice = None;
        let path = world.join(voice::FILE_NAME);
        if !path.try_exists()? {
            return Ok(false);
        }
        let index = self
            .scp953_params
            .as_ref()
            .and_then(|p| p.voice_index)
            .ok_or_else(|| std::io::Error::other("roles.json has no SCP-953 voice manager"))?;
        self.scp953_voice = Some(voice::Template::load(&path, index)?);
        Ok(true)
    }

    pub(super) fn scp953_voice_grapple(
        &mut self,
        owner: ConnectionId,
        players: &Players,
        server: &mut MirrorServer,
        now: f64,
    ) {
        if let (Some(t), Some(s)) = (&self.scp953_voice, self.scp953.get_mut(&owner))
            && let Some(bytes) = s.voice.grapple(t, now)
        {
            self.send_subroutine(
                owner,
                t.sync_index,
                bytes,
                &Recipients::All,
                players,
                server,
                now,
            );
        }
    }

    pub(super) fn scp953_voice_cassie(
        &mut self,
        event: crate::cassie::Finished,
        players: &Players,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let ntf = match event {
            crate::cassie::Finished::Wave(
                crate::firearms::scp127_voice::faction::FOUNDATION_STAFF,
            ) => true,
            crate::cassie::Finished::Termination(_) => false,
            _ => return,
        };
        let Some(t) = &self.scp953_voice else { return };
        for &owner in &self.order {
            if let Some(s) = self.scp953.get_mut(&owner)
                && let Some(bytes) = s.voice.cassie(t, ntf, now)
            {
                self.send_subroutine(
                    owner,
                    t.sync_index,
                    bytes,
                    &Recipients::All,
                    players,
                    server,
                    now,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn scp953_voice_kill(
        &mut self,
        victim: ConnectionId,
        attacker: Option<ConnectionId>,
        role: i8,
        kill: &DamageHandler,
        players: &Players,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let (Some(t), Some(owner), Kind::Scp953 { damage_type, .. }) =
            (&self.scp953_voice, attacker, &kill.kind)
        else {
            return;
        };
        let team = crate::roles::team_of(role);
        let item = self
            .inventories
            .as_ref()
            .and_then(|i| i.current(victim))
            .map_or(crate::inventory::item::NONE, |(_, ty)| ty);
        if let Some(s) = self.scp953.get_mut(&owner)
            && let Some(bytes) = s.voice.kill(t, *damage_type, role, team, item, now)
        {
            self.send_subroutine(
                owner,
                t.sync_index,
                bytes,
                &Recipients::All,
                players,
                server,
                now,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn scp953_voice_pain(
        &mut self,
        victim: ConnectionId,
        health: &Health,
        health_loss: f32,
        shield_loss: f32,
        players: &Players,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let (Some(t), Some(p)) = (&self.scp953_voice, &self.scp953_params) else {
            return;
        };
        let mut previous = health.clone();
        previous.health += health_loss;
        let Some(max_shield) = self.scp_shield_max(role::SCP_953, &previous) else {
            return;
        };
        if let Some(s) = self.scp953.get_mut(&victim)
            && let Some(bytes) = s.voice.pain(
                t,
                voice::Damage {
                    health: health.health,
                    max_health: health.max_health,
                    health_loss,
                    shield: health.hume_shield,
                    max_shield,
                    shield_loss,
                    disguised: s.fully_disguised(p, now),
                },
                now,
            )
        {
            self.send_subroutine(
                victim,
                t.sync_index,
                bytes,
                &Recipients::All,
                players,
                server,
                now,
            );
        }
    }

    pub(super) fn update_scp953_voice(
        &mut self,
        players: &Players,
        world: &World,
        server: &mut MirrorServer,
        now: f64,
        dt: f32,
    ) {
        let (Some(t), Some(p)) = (&self.scp953_voice, &self.scp953_params) else {
            return;
        };
        if self.scp953.is_empty() {
            return;
        }
        let warhead = self
            .warhead
            .as_ref()
            .is_some_and(|w| w.at_voice_countdown(now));
        for &owner in &self.order {
            if !self.scp953.contains_key(&owner) {
                continue;
            }
            let Some(actor) = self.roles.get(&owner).filter(|r| r.is_alive()) else {
                continue;
            };
            let mut messages = Vec::new();
            if let Some(s) = self.scp953.get_mut(&owner) {
                messages.extend(s.voice.tick(t, dt, now));
                if warhead {
                    messages.extend(s.voice.warhead(t, now));
                }
            }
            let camera = self.camera(owner, actor);
            let edge = self
                .x_screen_edges
                .get(&owner)
                .copied()
                .unwrap_or(DEFAULT_X_SCREEN_EDGE);
            let mut distances = std::collections::BTreeMap::<i8, f32>::new();
            let mut human_visible = false;
            let radius_sq = t.teammate.radius * t.teammate.radius;
            for (&peer, other) in &self.roles {
                if peer == owner
                    || !other.is_alive()
                    || (!is_human(other.role)
                        && !t.teammate.roles.iter().any(|r| r.role == other.role))
                {
                    continue;
                }
                let target = self.camera(peer, other).position;
                let distance_sq = sqr_distance(camera.position, target);
                if distance_sq > radius_sq {
                    continue;
                }
                let local = camera.inverse_transform_point(target);
                if angle_2d([0.0, 1.0], [local[0], local[2]]) >= edge
                    || angle_2d([0.0, 1.0], [local[1], local[2]]) >= Y_SCREEN_EDGE
                    || self
                        .searches
                        .fog_blocks_sight(camera.position, target, world)
                    || self.physics.as_ref().is_some_and(|physics| {
                        physics.linecast(
                            camera.position,
                            target,
                            physics.layers().mask(&["Door", "Default"]),
                        )
                    })
                {
                    continue;
                }
                human_visible |= is_human(other.role);
                let d = distance_sq.sqrt();
                distances
                    .entry(other.role)
                    .and_modify(|p| *p = p.min(d))
                    .or_insert(d);
            }
            if let Some(s) = self.scp953.get_mut(&owner) {
                let may_speak = !human_visible || s.fully_disguised(p, now);
                for role in &t.teammate.roles {
                    if let Some(&d) = distances.get(&role.role) {
                        messages.extend(s.voice.teammate(t, role, d, may_speak, dt, now));
                    }
                }
            }
            for bytes in messages {
                self.send_subroutine(
                    owner,
                    t.sync_index,
                    bytes,
                    &Recipients::All,
                    players,
                    server,
                    now,
                );
            }
        }
    }
}
