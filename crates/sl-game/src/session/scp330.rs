//! The SCP-330 bowl, timed eating, and the normal candy effects.

use std::collections::HashMap;

use mirror_proto::{RemoteCall, function_hash};
use rand::Rng;
use sl_mapgen::data::{AnimationCurveData, KeyframeData};
use sl_mapgen::pickups::{PickupSource, SpawnedPickup};
use sl_net::{ConnectionId, MirrorServer, server::RELIABLE, world::World};
use sl_proto::ObjectTemplate;

use super::{PickupSpawnState, Session};
use crate::damage::{Ahp, DamageHandler, explosion_type, translation};
use crate::effects::Effect;
use crate::geometry::{Vec3, add, euler, multiply, rotate, sqr_distance};
use crate::inventory::item;
use crate::players::Players;
use crate::scp330::{self, Candy, Selection};

/// `Scp330Interobject.MaxAmountPerLife` and `TakeCooldown`.
const SAFE_TAKES: u8 = 2;
const TAKE_COOLDOWN: f64 = 0.1;
/// `StandardDistanceVerification.DefaultMaxDistance * InteractLagCompensation`.
const BOWL_REACH: f32 = 2.42 * 1.4;
const TAKE_SOUND: &str = "System.Void Interactables.Interobjects.Scp330Interobject::RpcMakeSound()";

struct Bowl {
    component: u8,
    colliders: Vec<(u8, Vec3)>,
    uses: HashMap<ConnectionId, (u8, f64)>,
}

#[derive(Clone, Copy)]
struct Eating {
    serial: u16,
    index: usize,
    candy: Candy,
    finish: f64,
}

#[derive(Default)]
pub(super) struct State {
    bowls: HashMap<u32, Bowl>,
    eating: HashMap<ConnectionId, Eating>,
    rainbow_owner: Option<ConnectionId>,
}

impl Session {
    pub fn has_severed_hands(&self, conn: ConnectionId) -> bool {
        self.effects
            .active(conn, Effect::SeveredHands, self.simulation_now)
    }

    pub(super) fn register_candy_bowl(
        &mut self,
        net_id: u32,
        template: &ObjectTemplate,
        position: Vec3,
        rotation: [f32; 4],
    ) {
        let Some(component) = template.behaviour_index(scp330::BOWL) else {
            return;
        };
        let colliders = template
            .colliders
            .iter()
            .filter(|c| c.target.as_ref().is_some_and(|t| t.script == scp330::BOWL))
            .map(|c| (c.collider_id, add(position, rotate(rotation, c.point))))
            .collect();
        self.candy.bowls.insert(
            net_id,
            Bowl {
                component: component as u8,
                colliders,
                uses: HashMap::new(),
            },
        );
    }

    pub fn candy_bowl_handles(&self, net_id: u32) -> bool {
        self.candy.bowls.contains_key(&net_id)
    }

    /// `Scp330Interobject.ServerInteract` after standard distance verification.
    #[allow(clippy::too_many_arguments)]
    pub fn interact_candy_bowl(
        &mut self,
        conn: ConnectionId,
        net_id: u32,
        collider: u8,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let Some(role) = self
            .roles
            .get(&conn)
            .filter(|r| crate::roles::is_human(r.role))
        else {
            return;
        };
        let Some(bowl) = self.candy.bowls.get(&net_id) else {
            return;
        };
        if !self.can_interact(conn)
            || !self.fpc.contains_key(&conn)
            || !bowl.colliders.iter().any(|&(id, point)| {
                id == collider && sqr_distance(point, role.position) <= BOWL_REACH * BOWL_REACH
            })
        {
            return;
        }
        self.effects
            .disable(conn, Effect::Invisible, players, world);
        let uses = bowl.uses.get(&conn).copied();
        if uses.is_some_and(|(_, time)| now < time + TAKE_COOLDOWN) {
            return;
        }
        let punish = uses.is_some_and(|(count, _)| count >= SAFE_TAKES)
            && !self.has_admin_flag(conn, super::admin::admin_flag::GOD_MODE);
        let Some(inventory) = self.inventories.as_mut() else {
            return;
        };
        if inventory
            .grant_candy(
                conn,
                Candy::random(&mut rand::thread_rng()),
                players,
                world,
                server,
                now,
            )
            .is_none()
        {
            return;
        }
        let call = RemoteCall {
            net_id,
            component_index: bowl.component,
            function_hash: function_hash(TAKE_SOUND),
            payload: Vec::new(),
        };
        world.send_rpc(server, call, true, RELIABLE, now);
        if let Some(bowl) = self.candy.bowls.get_mut(&net_id) {
            if punish {
                bowl.uses.remove(&conn);
            } else {
                bowl.uses.insert(
                    conn,
                    (uses.map_or(1, |(count, _)| count.saturating_add(1)), now),
                );
            }
        }
        if punish {
            self.cancel_candy_use(conn);
            self.effects.enable_until_disabled(
                conn,
                Effect::SeveredHands,
                self.simulation_now,
                players,
                world,
            );
        }
    }

    /// `Scp330NetworkHandler.ServerSelectMessageReceived`.
    pub fn on_candy_selection(
        &mut self,
        conn: ConnectionId,
        payload: &[u8],
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let Some(message) = Selection::read(payload) else {
            return false;
        };
        let Some(role) = self
            .roles
            .get(&conn)
            .copied()
            .filter(|r| crate::roles::is_human(r.role))
        else {
            return true;
        };
        if self.candy.eating.contains_key(&conn)
            || self.is_disarmed(conn)
            || self.has_severed_hands(conn)
        {
            return true;
        }
        let Some(inv) = self.inventories.as_ref() else {
            return true;
        };
        if inv.current(conn) != Some((message.serial, item::SCP330)) {
            return true;
        }
        let Some(&candy) = inv
            .candies(conn, message.serial)
            .and_then(|list| list.get(message.index))
        else {
            return true;
        };
        if message.drop {
            let Some((template, weight)) = self.searches.template(item::SCP330) else {
                return true;
            };
            let camera = self.camera(conn, &role);
            let pickup = SpawnedPickup {
                item_type: item::SCP330,
                position: role.position,
                rotation: multiply(
                    euler(-camera.pitch, camera.yaw, 0.0),
                    template.local_rotation,
                ),
                weight: *weight,
                locked: false,
                source: PickupSource::Spawnpoint("dropped candy".to_owned()),
                deferred: None,
            };
            if self
                .place_pickup_with_state(
                    &pickup,
                    PickupSpawnState::Candy(candy),
                    world,
                    server,
                    now,
                )
                .is_ok()
                && let Some(inv) = self.inventories.as_mut()
            {
                inv.remove_candy(
                    conn,
                    message.serial,
                    message.index,
                    players,
                    world,
                    server,
                    now,
                );
            }
        } else if let Some(use_time) = inv.scp330_use_time().filter(|t| t.is_finite() && *t > 0.0) {
            let speed = crate::scp1853::usable_speed_multiplier(
                self.effects.intensity(conn, Effect::Scp1853),
                item::SCP330,
            )
            .max(1e-4);
            if let Some(inv) = self.inventories.as_mut() {
                inv.use_lock(message.serial, Some(false));
            }
            self.candy.eating.insert(
                conn,
                Eating {
                    serial: message.serial,
                    index: message.index,
                    candy,
                    finish: now + use_time / f64::from(speed),
                },
            );
            self.send_to_authenticated(server, &scp330::selected(message.serial, candy), now);
        }
        true
    }

    pub(super) fn reset_candy(&mut self, conn: ConnectionId) {
        for bowl in self.candy.bowls.values_mut() {
            bowl.uses.remove(&conn);
        }
        self.cancel_candy_use(conn);
        if self.candy.rainbow_owner == Some(conn) {
            self.candy.rainbow_owner = None;
        }
    }

    pub(super) fn cancel_candy_use(&mut self, conn: ConnectionId) {
        if let Some(eating) = self.candy.eating.remove(&conn)
            && let Some(inv) = self.inventories.as_mut()
        {
            inv.use_lock(eating.serial, None);
        }
    }

    pub(super) fn severed_hands_tick(
        &mut self,
        conn: ConnectionId,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        if let Some((serial, _)) = self.inventories.as_ref().and_then(|inv| inv.current(conn)) {
            let payload = [serial.to_le_bytes()[0], serial.to_le_bytes()[1], 0];
            self.on_drop(conn, &payload, players, world, server, now);
        }
        if let Some(damage) = players.factory.tick_damage(Effect::SeveredHands.script()) {
            self.deal_damage(
                conn,
                DamageHandler::universal(damage, translation::SEVERED_HANDS),
                None,
                players,
                world,
                server,
                now,
            );
        }
    }

    pub(super) fn update_candy(
        &mut self,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
        doors: Option<&crate::doors::Doors>,
    ) {
        let mut completed = Vec::new();
        self.candy.eating.retain(|&conn, eating| {
            let held = self.inventories.as_ref().and_then(|inv| inv.current(conn));
            if held != Some((eating.serial, item::SCP330)) || now >= eating.finish {
                completed.push((conn, *eating, held == Some((eating.serial, item::SCP330))));
                false
            } else {
                true
            }
        });
        for (conn, eating, finished) in completed {
            let Some(inv) = self.inventories.as_mut() else {
                continue;
            };
            inv.use_lock(eating.serial, None);
            if !finished
                || inv
                    .candies(conn, eating.serial)
                    .and_then(|list| list.get(eating.index))
                    != Some(&eating.candy)
            {
                continue;
            }
            self.apply_candy(
                conn,
                eating.serial,
                eating.candy,
                players,
                world,
                server,
                now,
                doors,
            );
            if let Some(inv) = self.inventories.as_mut() {
                inv.select_serial(conn, 0, players, world);
                inv.remove_candy(
                    conn,
                    eating.serial,
                    eating.index,
                    players,
                    world,
                    server,
                    now,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    #[allow(clippy::too_many_arguments)]
    fn apply_candy(
        &mut self,
        conn: ConnectionId,
        serial: u16,
        candy: Candy,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
        doors: Option<&crate::doors::Doors>,
    ) {
        let simulation_now = self.simulation_now;
        match candy {
            Candy::Blue => {
                // CandyBlue: AhpInstant=30 and AhpDecay=0.
                if let Some(health) = self.health.get_mut(&conn) {
                    health
                        .ahp
                        .add_process(30.0, Ahp::DEFAULT_MAX, 0.0, 0.7, 0.0, false);
                    self.send_health(conn, players, server, now);
                }
            }
            Candy::Green => {
                self.candy_regen(conn, 1.5, 80.0);
                self.effects
                    .enable(conn, Effect::Vitality, 30.0, simulation_now, players, world);
            }
            Candy::Purple => {
                self.candy_regen(conn, 1.5, 10.0);
                let intensity = self
                    .effects
                    .intensity(conn, Effect::DamageReduction)
                    .max(40);
                self.effects.extend_state(
                    conn,
                    Effect::DamageReduction,
                    intensity,
                    15.0,
                    simulation_now,
                    players,
                    world,
                );
            }
            Candy::Red => self.candy_regen(conn, 9.0, 5.0),
            Candy::Yellow => {
                if let Some(motor) = self.motors.get_mut(&conn) {
                    motor.add_stamina(0.25);
                }
                self.effects.enable(
                    conn,
                    Effect::Invigorated,
                    8.0,
                    simulation_now,
                    players,
                    world,
                );
                let intensity = self
                    .effects
                    .intensity(conn, Effect::MovementBoost)
                    .saturating_add(10);
                self.effects.extend_state(
                    conn,
                    Effect::MovementBoost,
                    intensity,
                    8.0,
                    simulation_now,
                    players,
                    world,
                );
            }
            Candy::Rainbow => {
                // CandyRainbow's previous AHP process belongs to the shared candy instance.
                let previous = self.candy.rainbow_owner.replace(conn);
                let carry = previous
                    .and_then(|old| Some(self.health.get_mut(&old)?.ahp.take_rainbow()))
                    .unwrap_or_default();
                if let Some(old) = previous.filter(|&old| old != conn) {
                    self.send_health(old, players, server, now);
                }
                if let Some(health) = self.health.get_mut(&conn) {
                    health.health = (health.health + 15.0).min(health.max_health);
                    health.ahp.add_rainbow(carry + 20.0);
                    self.send_health(conn, players, server, now);
                }
                self.effects.enable(
                    conn,
                    Effect::Invigorated,
                    5.0,
                    simulation_now,
                    players,
                    world,
                );
                self.effects.set_state(
                    conn,
                    Effect::RainbowTaste,
                    1,
                    10.0,
                    simulation_now,
                    players,
                    world,
                );
                let intensity = self
                    .effects
                    .intensity(conn, Effect::BodyshotReduction)
                    .saturating_add(1);
                self.effects.set_state(
                    conn,
                    Effect::BodyshotReduction,
                    intensity,
                    0.0,
                    simulation_now,
                    players,
                    world,
                );
            }
            Candy::Pink => {
                if let Some(attacker) = self.attacker(conn, players) {
                    self.explode_consumable(
                        self.position_of(conn),
                        explosion_type::PINK_CANDY,
                        conn,
                        &attacker,
                        players,
                        world,
                        server,
                        now,
                    );
                }
            }
            Candy::Black => {
                self.apply_black_candy(conn, serial, players, world, server, now, doors)
            }
        }
    }

    /// `Scp330Bag.AddSimpleRegeneration`: a constant health-per-second curve.
    fn candy_regen(&mut self, conn: ConnectionId, rate: f32, duration: f32) {
        let key = |time| KeyframeData {
            time,
            value: 1.0,
            in_slope: 0.0,
            out_slope: 0.0,
            weighted_mode: 0,
            in_weight: 0.0,
            out_weight: 0.0,
        };
        let curve = AnimationCurveData {
            keys: vec![key(0.0), key(1.0)],
            pre_infinity: 2,
            post_infinity: 2,
        };
        self.medicines.add_regeneration(
            conn,
            curve,
            f64::from(duration),
            rate * duration,
            self.simulation_now,
        );
    }

    #[allow(clippy::too_many_arguments)]
    #[allow(clippy::too_many_arguments)]
    fn apply_black_candy(
        &mut self,
        conn: ConnectionId,
        serial: u16,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
        doors: Option<&crate::doors::Doors>,
    ) {
        let rng = &mut rand::thread_rng();
        match rng.gen_range(0..6) {
            0 => {
                if let Some(inv) = self.inventories.as_mut() {
                    inv.duplicate_black_candy(conn, serial);
                }
            }
            1 => self.apply_candy(
                conn,
                serial,
                Candy::Pink,
                players,
                world,
                server,
                now,
                doors,
            ),
            2 => {
                for _ in 0..rng.gen_range(2..=4) {
                    if !self.roles.get(&conn).is_some_and(|r| r.is_alive()) {
                        break;
                    }
                    self.apply_candy(
                        conn,
                        serial,
                        Candy::random(rng),
                        players,
                        world,
                        server,
                        now,
                        doors,
                    );
                }
            }
            3 => self.black_candy_statuses(conn, players, world, rng),
            4 => {
                self.black_candy_teleport(conn, doors, server, now);
            }
            _ => self.vanish_from_candy(conn, players, world, server, now),
        }
    }

    /// `TeleportOutcome.ServerGrant`: move to `Scp106PocketExitFinder`'s best exit position of
    /// a random containment zone, unless the warhead detonated or is detonating. With no poses
    /// (or no physics) the candy leaves the player where they are, as the original does when
    /// `GetPosesForZone` comes back empty.
    fn black_candy_teleport(
        &mut self,
        conn: ConnectionId,
        doors: Option<&crate::doors::Doors>,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        if self
            .warhead
            .as_ref()
            .is_some_and(|warhead| warhead.detonated() || warhead.in_progress())
        {
            return false;
        }
        let Some(state) = self.roles.get(&conn).filter(|role| role.is_alive()) else {
            return false;
        };
        // `target.roleManager.CurrentRole is IFpcRole`.
        if !crate::roles::is_fpc(state.role) {
            return false;
        }
        let mut rng = rand::thread_rng();
        let zone = crate::pocket_exit::POSSIBLE_ZONES
            [rng.gen_range(0..crate::pocket_exit::POSSIBLE_ZONES.len())];
        let poses = self.pocket_exit_poses(doors, zone);
        if poses.is_empty() {
            return false;
        }
        let Some(pose) = self.pocket_exit_pose(&poses, &mut rng) else {
            return false;
        };
        let position = match self.physics.as_ref() {
            Some(physics) => {
                let (radius, height) = self.character_size(conn);
                crate::pocket_exit::safe_position_for_pose(
                    &pose,
                    crate::pocket_exit::raycast_range(zone),
                    radius,
                    height,
                    physics,
                    &mut rng,
                )
            }
            None => pose.position,
        };
        self.teleport(conn, position, server, now)
    }

    fn black_candy_statuses(
        &mut self,
        conn: ConnectionId,
        players: &Players,
        world: &mut World,
        rng: &mut impl Rng,
    ) {
        // `RandomStatusEffectsOutcome.PossibleEffects`.
        const POOL: [(Effect, f32, u8, u8); 10] = [
            (Effect::Scp207, 60.0, 1, 4),
            (Effect::AntiScp207, 60.0, 1, 4),
            (Effect::Bleeding, 20.0, 1, u8::MAX),
            (Effect::Concussed, 10.0, 1, u8::MAX),
            (Effect::Invigorated, 15.0, 1, u8::MAX),
            (Effect::Slowness, 10.0, 25, u8::MAX),
            (Effect::Flashed, 5.0, 1, u8::MAX),
            (Effect::Poisoned, 20.0, 1, u8::MAX),
            (Effect::MovementBoost, 10.0, 25, u8::MAX),
            (Effect::Lightweight, 20.0, 60, u8::MAX),
        ];
        let mut picked = [false; POOL.len()];
        for _ in 0..rng.gen_range(1..=3) {
            picked[rng.gen_range(0..POOL.len())] = true;
        }
        for ((effect, duration, minimum, maximum), picked) in POOL.into_iter().zip(picked) {
            if picked {
                let intensity = self.effects.intensity(conn, effect).clamp(minimum, maximum);
                let duration = if self.effects.is_indefinite(conn, effect) {
                    0.0
                } else {
                    duration
                };
                self.effects.set_state(
                    conn,
                    effect,
                    intensity,
                    duration,
                    self.simulation_now,
                    players,
                    world,
                );
            }
        }
    }

    fn vanish_from_candy(
        &mut self,
        conn: ConnectionId,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        if !self.has_admin_flag(conn, super::admin::admin_flag::GOD_MODE) {
            self.kill_with_drops(
                conn,
                &DamageHandler::universal(crate::damage::KILL, translation::UNKNOWN),
                players,
                world,
                server,
                now,
                false,
            );
        }
    }
}
