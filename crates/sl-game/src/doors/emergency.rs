use super::*;
use crate::geometry::{length, normalized, sub};

const CLICK: &str =
    "System.Void Interactables.Interobjects.EmergencyDoorRelease::RpcTriggerClick()";

#[derive(serde::Deserialize)]
struct Binding {
    target: String,
    door: usize,
    component: usize,
    collider: u8,
    timer: f32,
}

pub(super) struct Release {
    key: (u32, usize),
    component: usize,
    collider: u8,
    point: Vec3,
    delay: f32,
    remaining: f32,
}

impl Doors {
    pub fn bind_releases(
        &mut self,
        data: &[u8],
        owners: &crate::collision::SourceOwners,
        positions: &HashMap<u32, Vec3>,
    ) -> Result<usize, String> {
        let bindings: HashMap<String, Binding> =
            serde_json::from_slice(data).map_err(|e| e.to_string())?;
        let mut releases = HashMap::new();
        for ((room, source), &id) in owners {
            let Some(b) = bindings.get(source) else {
                continue;
            };
            let target = *owners
                .get(&(*room, b.target.clone()))
                .ok_or_else(|| format!("unresolved release {source}"))?;
            let key = (target, b.door);
            if !self.doors.contains_key(&key) || !b.timer.is_finite() || b.timer < 0.0 {
                return Err(format!("invalid release target {source}"));
            }
            releases.insert(
                id,
                Release {
                    key,
                    component: b.component,
                    collider: b.collider,
                    point: *positions.get(&id).ok_or("missing release position")?,
                    delay: b.timer,
                    remaining: b.timer,
                },
            );
        }
        self.releases = releases;
        Ok(self.releases.len())
    }

    pub(super) fn tick_releases(&mut self, world: &World, dt: f32) {
        let mut releases = std::mem::take(&mut self.releases);
        for button in releases.values_mut() {
            let open = self.target_state(world, button.key);
            button.remaining = if open {
                button.delay
            } else {
                (button.remaining - dt).max(0.0)
            };
        }
        self.releases = releases;
    }

    pub fn release_point(&self, id: u32, collider: u8) -> Option<Vec3> {
        self.releases
            .get(&id)
            .filter(|r| r.collider == collider)
            .map(|r| r.point)
    }

    pub fn press_release(
        &mut self,
        id: u32,
        world: &mut World,
        server: &mut MirrorServer,
        scp: bool,
        bypass: bool,
        now: f64,
    ) -> Interaction {
        let Some(b) = self.releases.get(&id) else {
            return Interaction::Ignored;
        };
        let key = b.key;
        if b.remaining > 0.0 || self.target_state(world, key) || self.destroyed(world, key) {
            return Interaction::Ignored;
        }
        let locks = self.locks_of(world, key);
        if !bypass && !lock_allows_for_interactor(locks, false, scp) {
            return Interaction::Locked(key.0);
        }
        if !self.allows_activation(world, key) {
            return Interaction::Ignored;
        }
        self.rpc(world, server, (id, b.component), CLICK, Vec::new(), now);
        self.set_target_state(world, key, true);
        let b = self.releases.get_mut(&id).unwrap();
        b.remaining = b.delay;
        Interaction::Opened(key.0)
    }

    pub(super) fn allows_activation(&self, world: &World, key: (u32, usize)) -> bool {
        let Some(door) = self.doors.get(&key) else {
            return false;
        };
        let free = |i: usize| {
            let key = (key.0, i);
            self.doors.get(&key).is_some_and(|d| {
                // `BasicDoor.AllowInteracting` also refuses while a blocked target change is
                // still pending; `PryableDoor` adds its pry animation and `BreakableDoor`
                // refuses once destroyed. Checkpoint sub doors inherit those overrides.
                d.anim_cooldown <= 0.0
                    && !d.anim_pending
                    && d.pry_cooldown <= 0.0
                    && !self.destroyed(world, key)
            })
        };
        match door.kind {
            Kind::Basic => free(key.1),
            Kind::Checkpoint => self
                .checkpoints
                .get(&key)
                .is_some_and(|c| c.sequence == IDLE && c.sub_doors.iter().all(|&i| free(i))),
            Kind::NoInteraction => false,
        }
    }
}

impl crate::session::Session {
    pub fn verify_release(
        &mut self,
        conn: sl_net::ConnectionId,
        id: u32,
        point: Vec3,
        players: &crate::players::Players,
        world: &mut World,
    ) -> bool {
        let Some(role) = self.role(conn) else {
            return false;
        };
        if self.physics().is_none()
            || !self.can_interact(conn)
            || self.interactions_blocked(conn)
            || length(sub(role.position, point)) > MAX_DISTANCE
        {
            return false;
        }
        // `StandardDistanceVerification._cancel268`: the effect is disabled after the
        // early gates and reach check, before `RaycastDistanceVerification`'s linecast.
        self.effects
            .disable(conn, crate::effects::Effect::Invisible, players, world);
        let Some(physics) = self.physics() else {
            return false;
        };
        let origin = self.camera(conn, &role).position;
        let delta = sub(point, origin);
        let distance = length(delta);
        if !distance.is_finite() {
            return false;
        }
        let dir = normalized(delta);
        let filter = sl_physics::Filter::solid(physics.layers().mask(&[
            "Default",
            "Glass",
            "Door",
            "InteractableNoPlayerCollision",
        ]));
        // Room-prefab colliders keep their room index as owner. The release's
        // authored Glass collider carries its net id as group.
        physics.raycast(origin, dir, distance, filter).is_none()
            || physics
                .sphere_cast(origin, 0.025, dir, 5.0, filter)
                .is_some_and(|hit| hit.group == id)
    }
}
