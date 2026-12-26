//! SCP-106 (`Scp106Role` and its subroutines): the attack that corrodes and captures
//! (`Scp106Attack`), the stalk that submerges (`Scp106StalkAbility` + `Scp106SinkholeController`),
//! Hunter's Atlas (`Scp106HuntersAtlasAbility`) and the vigor that pays for them
//! (`Scp106VigorAbilityBase`, `VigorStat`).
//!
//! The attack's range and line of sight, and the atlas destination search, run against the
//! collision world (`sl-physics`); without one (no colliders.json) the attack only checks the
//! distance and the atlas refuses every destination.

use mirror_proto::{NetworkReader, NetworkWriter, ReadError};
use sl_mapgen::data::AnimationCurveData;
use sl_net::ConnectionId;

use crate::fpc::read_player_id;
use crate::geometry::{
    Bounds, Camera, Vec3, add, dot, normalized, rotate, scale, sqr_distance, sub,
};
use crate::roles::role;
use crate::scp173::{Recipients, is_enemy_of_scps};
use crate::spawnpoints::{HumanRoleData, base_role};
use crate::subroutines::AbilityCooldown;
use crate::waypoints::{RelativePosition, Waypoints};

/// `Scp106Attack`.
pub const TARGET_TRACE_TIME: f64 = 0.35;
const VIGOR_CAPTURE_REWARD: f32 = 0.3;
const COOLDOWN_REDUCTION_REWARD: f64 = 5.0;
pub const CORRODING_TIME: f32 = 20.0;
/// `Scp106StalkAbility`.
const VIGOR_REGENERATION: f32 = 0.03;
const VIGOR_STALK_COST_STATIONARY: f32 = 0.06;
const VIGOR_STALK_COST_MOVING: f32 = 0.09;
const MIN_VIGOR_TO_SUBMERGE: f32 = 0.35;
const MOVEMENT_RANGE: f32 = 5.0;
const MOVEMENT_TIMER: f64 = 2.0;
/// `Scp106SinkholeController`.
const EMERGE_COOLDOWN: f64 = 5.0;
/// `Scp106VigorAbilityBase` defaults.
const STALK_SUBMERGE_TIME: f32 = 3.1;
const EMERGE_TIME: f32 = 1.0;
/// `Scp106HuntersAtlasAbility`.
pub const ATLAS_COST_PER_METER: f32 = 0.015;
const ATLAS_SUBMERGE_TIME: f32 = 2.0;
const ATLAS_BASE_COST: f32 = 0.15;
const ATLAS_HEIGHT_TOLERANCE: f32 = 100.0;
const ATLAS_DOOR_HEIGHT_TOLERANCE: f32 = 40.0;
const ATLAS_SYNC_ACCURACY: f32 = 50.0;
const ATLAS_GROUND_DETECTOR_HEIGHT: f32 = 2.0;
const ATLAS_HEIGHT_OFFSET: f32 = 0.2;
const ATLAS_MAX_RETAKE_RANGE: f32 = 15.0;
/// `Scp106MovementModule`.
const SPEED_BOOST_DURATION: f32 = 5.0;
pub const SPEED_BOOST_MULTIPLIER: f32 = 1.175;
const SLOWDOWN_TRANSITION_SPEED: f32 = 5.5;
const SUBMERGING_LERP: f32 = 1.5;
/// `Scp106StalkAbility.RpcType`.
pub mod stalk_rpc {
    pub const ACTIVE: u8 = 0;
    pub const INACTIVE: u8 = 1;
    pub const NOT_ENOUGH_VIGOR: u8 = 2;
}

/// SCP-106's prefab data: subroutine sync indices and serialized settings.
#[derive(Clone, Debug)]
pub struct Scp106Params {
    pub sinkhole: u8,
    pub attack: u8,
    pub stalk: u8,
    pub visibility: u8,
    pub atlas: u8,
    /// `Scp106Attack._maxRangeSqr` / `_hitCooldown` / `_missCooldown` / `_damage`.
    pub max_range_sqr: f32,
    pub hit_cooldown: f64,
    pub miss_cooldown: f64,
    pub damage: f32,
    /// `Scp106Attack._dotOverDistance`.
    pub dot_over_distance: AnimationCurveData,
    /// `Scp106MovementModule`: walk (normal), sneak (slowdown) and stalk speeds.
    pub normal_speed: f32,
    pub slowdown_speed: f32,
    pub stalk_speed: f32,
    pub radius: f32,
    pub height: f32,
    /// `Scp106Model._submergeAnim` / `_appearAnim`: model-root Y offset over
    /// submerge progress. `None` when the extracted data has no curves (offset 0).
    pub submerge_curve: Option<AnimationCurveData>,
    pub appear_curve: Option<AnimationCurveData>,
}

impl Scp106Params {
    /// Scp106SinkholeController.Awake filters AllSubroutines to Scp106VigorAbilityBase.
    fn vigor_slot(&self, index: u8) -> u8 {
        [self.attack, self.stalk, self.atlas]
            .into_iter()
            .filter(|&i| i < index)
            .count() as u8
    }

    pub fn from_roles(roles: &[HumanRoleData]) -> Option<Self> {
        let data = base_role(roles, i32::from(role::SCP_106))?;
        let index = |name: &str| {
            data.subroutines
                .iter()
                .position(|s| s.script.ends_with(name))
                .map(|i| i as u8 + 1)
        };
        let attack = data
            .subroutines
            .iter()
            .find(|s| s.script.ends_with(".Scp106Attack"))?;
        let float = |v: &serde_json::Value| v.as_f64().map(|f| f as f32);
        let movement = data.movement.as_ref()?;
        Some(Self {
            sinkhole: index(".Scp106SinkholeController")?,
            attack: index(".Scp106Attack")?,
            stalk: index(".Scp106StalkAbility")?,
            visibility: index(".Scp106StalkVisibilityController")?,
            atlas: index(".Scp106HuntersAtlasAbility")?,
            max_range_sqr: float(&attack.fields["_maxRangeSqr"])?,
            hit_cooldown: attack.fields["_hitCooldown"].as_f64()?,
            miss_cooldown: attack.fields["_missCooldown"].as_f64()?,
            damage: float(&attack.fields["_damage"])?,
            dot_over_distance: serde_json::from_value(attack.fields["_dotOverDistance"].clone())
                .ok()?,
            normal_speed: movement.walk_speed,
            slowdown_speed: movement.sneak_speed,
            stalk_speed: movement.stalk_speed?,
            radius: movement.radius,
            height: movement.height,
            submerge_curve: movement
                .submerge_curves
                .as_ref()
                .map(|c| c.submerge.clone()),
            appear_curve: movement.submerge_curves.as_ref().map(|c| c.appear.clone()),
        })
    }
}

/// The collision world with the masks SCP-106's abilities query.
#[derive(Clone)]
pub struct Collisions<'a> {
    pub world: &'a sl_physics::PhysicsWorld,
    /// `PlayerRolesUtils.AttackMask` for the attack's line of sight.
    attack: u32,
    /// `FpcStateProcessor.Mask` minus the passable doors/glass (the atlas destination search).
    absolute: u32,
    /// `Door|Glass` for the atlas `TryClearPath` raycast.
    passable_mask: u32,
    door_layer: Option<u8>,
    glass_layer: Option<u8>,
    /// Net ids of passable doors right now (atlas path classification).
    passable_doors: Vec<u32>,
    /// Net ids of Tesla gates (their killer colliders carry the gate as owner).
    tesla_ids: Vec<u32>,
}

impl<'a> Collisions<'a> {
    pub fn new(
        world: &'a sl_physics::PhysicsWorld,
        passable_doors: Vec<u32>,
        tesla_ids: Vec<u32>,
    ) -> Self {
        let l = &world.layers();
        let player = l
            .index("Player")
            .map_or(l.mask(&["Default"]), |p| l.colliding_with(p));
        Self {
            world,
            attack: l.mask(&["Default", "Door", "Glass"]),
            absolute: player & !l.mask(&["Door", "Glass"]),
            passable_mask: l.mask(&["Door", "Glass"]),
            door_layer: l.index("Door"),
            glass_layer: l.index("Glass"),
            passable_doors,
            tesla_ids,
        }
    }
}

/// What SCP-106's checks run against.
#[derive(Clone)]
pub struct Context<'a> {
    pub waypoints: &'a Waypoints,
    pub collisions: Option<Collisions<'a>>,
    pub now: f64,
}

/// SCP-106 itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Me {
    pub conn: ConnectionId,
    pub position: Vec3,
    pub camera: Camera,
    pub grounded: bool,
    /// `FpcMotor.MovementDetected` (the client moved this frame).
    pub movement_detected: bool,
    pub recent: Bounds,
}

/// Another player as SCP-106's attack sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub conn: ConnectionId,
    pub player_id: i32,
    pub team: i32,
    pub fpc: bool,
    pub recent: Bounds,
    /// `Corroding.IsEnabled`.
    pub corroding: bool,
    /// `Traumatized.IsEnabled`.
    pub traumatized: bool,
}

/// A door the atlas may emerge from (`SafeLocationFinder.GetLocations` over
/// `IScp106PassableDoor`s of the destination room).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AtlasDoor {
    pub net_id: u32,
    pub position: Vec3,
    /// The room (prefab instance) the door belongs to.
    pub room: usize,
}

/// What the session does for SCP-106.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Rpc {
        index: u8,
        payload: Vec<u8>,
        to: Recipients,
    },
    /// `DealDamage(ScpDamageHandler(Owner, damage, PocketDecay))`.
    Damage { target: ConnectionId, damage: f32 },
    /// `Corroding.AttackerHub = Owner; EnableEffect<Corroding>(20)`.
    Corrode { target: ConnectionId },
    /// `EnableEffect<PocketCorroding>()`: the session captures into the pocket dimension.
    Capture { target: ConnectionId },
    /// `Hitmarker.SendHitmarkerDirectly(owner, 1)`.
    Hitmarker,
    /// `VigorStat.CurValue` (the session syncs the stat).
    Vigor(f32),
    /// `ServerOverridePosition` (the atlas emergence).
    Teleport(Vec3),
}

/// The server-side state of one SCP-106.
#[derive(Clone, Debug)]
pub struct Scp106 {
    /// `VigorStat.CurValue`.
    pub vigor: f32,
    sent_vigor_byte: u8,
    /// `Scp106Attack._nextAttack`.
    next_attack: f64,
    /// `Scp106StalkAbility.StalkActive`.
    pub stalk_active: bool,
    /// `Scp106StalkVisibilityController.SyncDamage`: player id to damage byte,
    /// refreshed only while stalking and kept (stale) afterwards.
    pub sync_damage: std::collections::HashMap<i32, u8>,
    stalk_rpc_type: u8,
    next_visibility: f64,
    /// `Scp106StalkAbility._lastPosition` / `_movementTime` / `_isMoving`.
    last_position: Vec3,
    movement_time: f64,
    is_moving: bool,
    /// `Scp106SinkholeController`.
    pub submerged: bool,
    transition_duration: f32,
    toggle_time: f64,
    /// `_submergeCooldown` (InconsistentAbilityCooldown).
    pub submerge_cooldown: AbilityCooldown,
    /// The filtered vigor ability index (`_lastActiveVigorAbility`).
    last_vigor_slot: Option<u8>,
    /// `Scp106HuntersAtlasAbility`.
    pub(crate) atlas_active: bool,
    atlas_destination: Vec3,
    /// `_syncRoom`: the room sent with the atlas command (not re-resolved from the
    /// destination point at emergence).
    atlas_room: Option<usize>,
    atlas_estimated_cost: f32,
    /// `Scp106MovementModule`.
    cur_slowdown: f32,
    slowdown_target: f32,
    movement_speed: f32,
    speed_boost_remaining: f32,
}

/// The scope of state kept when an SCP-106 prefab is reused.
pub struct PoolState {
    sync_damage: std::collections::HashMap<i32, u8>,
    stalk_rpc_type: u8,
    last_position: Vec3,
    // Update stops while the native pooled GameObject is inactive.
    speed_boost_remaining: f32,
}

impl Scp106 {
    /// `SpawnObject` / `ResetObject`: vigor starts at 0 (`VigorStat.ClassChanged`).
    pub fn spawn(p: &Scp106Params, _position: Vec3) -> Self {
        Self {
            vigor: 0.0,
            sent_vigor_byte: 0,
            next_attack: 0.0,
            stalk_active: false,
            sync_damage: std::collections::HashMap::new(),
            // `_rpcType` is never assigned by `Awake`/`ResetObject`: a fresh instance
            // holds StalkActive (0), which a spectator snapshot before the first
            // toggle writes verbatim.
            stalk_rpc_type: stalk_rpc::ACTIVE,
            next_visibility: f64::NEG_INFINITY,
            // `_lastPosition` is likewise never initialized (zero, then stale pooled
            // positions): the first movement check measures from there.
            last_position: [0.0; 3],
            movement_time: 0.0,
            is_moving: false,
            submerged: false,
            transition_duration: 0.0,
            toggle_time: f64::NEG_INFINITY,
            submerge_cooldown: AbilityCooldown::default(),
            last_vigor_slot: None,
            atlas_active: false,
            atlas_destination: [0.0; 3],
            atlas_room: None,
            atlas_estimated_cost: 0.0,
            cur_slowdown: 0.0,
            slowdown_target: 0.0,
            movement_speed: p.normal_speed,
            speed_boost_remaining: 0.0,
        }
    }

    /// `Scp106SinkholeController.IsDuringAnimation`.
    pub fn during_animation(&self, now: f64) -> bool {
        now - self.toggle_time < f64::from(self.transition_duration)
    }

    /// `Scp106SinkholeController.SubmergeProgress`.
    pub fn submerge_progress(&self, now: f64) -> f32 {
        if self.transition_duration <= 0.0 {
            return if self.submerged { 1.0 } else { 0.0 };
        }
        let mut p = ((now - self.toggle_time) / f64::from(self.transition_duration)) as f32;
        if !self.submerged {
            p = 1.0 - p;
        }
        p.clamp(0.0, 1.0)
    }

    /// `Scp106Model.LateUpdate`: the model root's Y offset — the active
    /// direction's curve evaluated at the submerge progress. Visual/model only;
    /// the authoritative FPC position never includes it.
    pub fn model_offset_y(&self, p: &Scp106Params, now: f64) -> f32 {
        let curve = if self.submerged {
            p.submerge_curve.as_ref()
        } else {
            p.appear_curve.as_ref()
        };
        let Some(curve) = curve else { return 0.0 };
        sl_mapgen::curve::AnimationCurve::new(curve)
            .map_or(0.0, |c| c.evaluate(self.submerge_progress(now)))
    }

    /// `Scp106SinkholeController.IsHidden`.
    pub fn is_hidden(&self, now: f64) -> bool {
        self.submerged && !self.during_animation(now)
    }

    /// `Scp106MovementModule.MovementSpeed`: the current speed (with the boost).
    pub fn speed(&self) -> f32 {
        self.movement_speed
    }

    fn rpc(&self, index: u8, payload: Vec<u8>) -> Action {
        Action::Rpc {
            index,
            payload,
            to: Recipients::All,
        }
    }

    pub fn stalk_rpc_type(&self) -> u8 {
        self.stalk_rpc_type
    }

    pub fn last_position(&self) -> Vec3 {
        self.last_position
    }

    /// Capture the last pooled instance's fields that the native reset leaves intact.
    pub fn pool_state(&self) -> PoolState {
        PoolState {
            sync_damage: self.sync_damage.clone(),
            stalk_rpc_type: self.stalk_rpc_type,
            last_position: self.last_position,
            speed_boost_remaining: self.speed_boost_remaining,
        }
    }

    pub fn restore_pool_state(&mut self, state: PoolState) {
        self.sync_damage = state.sync_damage;
        self.stalk_rpc_type = state.stalk_rpc_type;
        self.last_position = state.last_position;
        self.speed_boost_remaining = state.speed_boost_remaining;
    }

    /// The room sent with the accepted atlas command (`_syncRoom`).
    pub fn atlas_room(&self) -> Option<usize> {
        self.atlas_room
    }

    /// The atlas destination point sent with the command.
    pub fn atlas_destination(&self) -> Vec3 {
        self.atlas_destination
    }

    /// Whether the atlas emergence runs on this tick (fully submerged).
    pub fn atlas_emerging(&self, now: f64) -> bool {
        self.atlas_active && self.submerge_progress(now) >= 1.0
    }

    fn vigor(&mut self, amount: f32, out: &mut Vec<Action>) {
        let value = amount.clamp(0.0, 1.0);
        self.vigor = value;
        // VigorStat.CheckDirty: only a changed byte is synced.
        let byte = crate::stats::vigor_byte(value);
        if byte != self.sent_vigor_byte {
            self.sent_vigor_byte = byte;
            out.push(Action::Vigor(value));
        }
    }

    /// `VigorBoost.ServerGrant`: `VigorStat.CurValue = MaxValue` (normalized 1.0 here).
    pub fn boost_vigor_to_max(&mut self, out: &mut Vec<Action>) {
        self.vigor(1.0, out);
    }

    /// `Scp106Attack.SendCooldown`: the RPC reaches the owner and its spectators.
    fn attack_rpc(
        &self,
        p: &Scp106Params,
        owner: ConnectionId,
        spectators: &[ConnectionId],
    ) -> Action {
        let mut w = NetworkWriter::new();
        w.write_f64(self.next_attack);
        let mut to = spectators.to_vec();
        to.push(owner);
        to.sort_unstable();
        to.dedup();
        Action::Rpc {
            index: p.attack,
            payload: w.into_bytes(),
            to: Recipients::Only(to),
        }
    }

    pub(crate) fn stalk_rpc(&self, p: &Scp106Params, position: Vec3, to: Recipients) -> Action {
        let mut w = NetworkWriter::new();
        w.write_u8(self.stalk_rpc_type);
        if self.stalk_rpc_type == stalk_rpc::INACTIVE {
            w.write_vector3(position);
        }
        Action::Rpc {
            index: p.stalk,
            payload: w.into_bytes(),
            to,
        }
    }

    /// Scp106StalkVisibilityController.UpdateServer uses a running stopwatch across toggles.
    pub(crate) fn visibility_due(&mut self, now: f64) -> bool {
        if !self.stalk_active || now < self.next_visibility {
            return false;
        }
        self.next_visibility = now + f64::from(0.08_f32);
        true
    }

    /// Scp106StalkVisibilityController.RefreshDamageDictionary.
    pub(crate) fn visible_damage(traumatized: bool, missing: f32, distance: f32) -> Option<u8> {
        if traumatized {
            return Some(0);
        }
        let damage = missing.floor();
        (damage != 0.0 && distance - 5.0 <= damage * 0.3 + 4.0).then_some(damage as u8)
    }

    fn sinkhole_rpc(&self, p: &Scp106Params) -> Action {
        let mut w = NetworkWriter::new();
        w.write_bool(self.submerged)
            .write_f32(self.transition_duration)
            .write_u8(self.last_vigor_slot.unwrap_or(u8::MAX));
        self.submerge_cooldown.write(&mut w);
        self.rpc(p.sinkhole, w.into_bytes())
    }

    fn atlas_rpc(&self, p: &Scp106Params, position: Vec3) -> Action {
        let mut w = NetworkWriter::new();
        w.write_bool(self.atlas_active);
        if !self.atlas_active {
            w.write_vector3(position);
        }
        self.rpc(p.atlas, w.into_bytes())
    }

    /// `Scp106Attack.ServerProcessCmd` + `VerifyShot` + `ServerShoot`.
    #[allow(clippy::too_many_arguments)]
    fn on_attack(
        &mut self,
        p: &Scp106Params,
        ctx: &Context,
        r: &mut NetworkReader,
        me: &Me,
        targets: &[Target],
        owner: ConnectionId,
        spectators: &[ConnectionId],
        out: &mut Vec<Action>,
    ) -> Result<(), ReadError> {
        let now = ctx.now;
        let id = read_player_id(r)?;
        let claimed_target = RelativePosition::read(r)?;
        let cam_rotation = crate::geometry::read_claim_rotation(r)?;
        let claimed_owner = RelativePosition::read(r)?;
        if r.remaining() != 0 {
            return Err(ReadError::InvalidData("trailing SCP-106 attack data"));
        }
        if self.next_attack > now || self.submerge_progress(now) > 0.0 {
            return Ok(());
        }
        let Some(target) = targets.iter().find(|t| t.player_id == id && id != 0) else {
            return Ok(());
        };
        if !target.fpc || !is_enemy_of_scps(target.team) {
            return Ok(());
        }
        // FpcBacktracker(owner, claimedOwnerPosition, rotation): 0.1 s backtrack.
        let owner_position = me.recent.closest_point(ctx.waypoints.world(&claimed_owner));
        let forward = rotate(cam_rotation, [0.0, 0.0, 1.0]);
        // FpcBacktracker(target, claimedTargetPosition, 0.35).
        let claimed = ctx.waypoints.world(&claimed_target);
        let target_position = target.recent.closest_point(claimed);
        let vector = sub(target_position, owner_position);
        let sqr = vector[0] * vector[0] + vector[1] * vector[1] + vector[2] * vector[2];
        if sqr > p.max_range_sqr {
            return Ok(());
        }
        let blocked = ctx
            .collisions
            .as_ref()
            .is_some_and(|c| c.world.linecast(owner_position, target_position, c.attack));
        if blocked {
            return Ok(());
        }
        // The dot check flattens both directions (VerifyShot zeroes their y).
        let flat = |v: Vec3| normalized([v[0], 0.0, v[2]]);
        let curve = sl_mapgen::curve::AnimationCurve::new(&p.dot_over_distance)
            .map(|c| c.evaluate(sqr))
            .unwrap_or(0.0);
        if curve > dot(flat(vector), flat(forward)) {
            // SendCooldown(_missCooldown): 0 in the prefab, so nothing is sent.
            if p.miss_cooldown > 0.0 {
                self.next_attack = now + p.miss_cooldown;
                out.push(self.attack_rpc(p, owner, spectators));
            }
            return Ok(());
        }
        // ServerShoot.
        if target.traumatized {
            out.push(Action::Damage {
                target: target.conn,
                damage: crate::damage::KILL,
            });
            self.vigor(self.vigor + VIGOR_CAPTURE_REWARD, out);
            self.hit_reward(p, now, owner, spectators, out);
            return Ok(());
        }
        if !target.corroding {
            out.push(Action::Damage {
                target: target.conn,
                damage: p.damage,
            });
            out.push(Action::Corrode {
                target: target.conn,
            });
        } else {
            // The capture: PocketCorroding teleports the victim into the pocket dimension.
            out.push(Action::Capture {
                target: target.conn,
            });
            self.vigor(self.vigor + VIGOR_CAPTURE_REWARD, out);
        }
        self.hit_reward(p, now, owner, spectators, out);
        Ok(())
    }

    fn hit_reward(
        &mut self,
        p: &Scp106Params,
        now: f64,
        owner: ConnectionId,
        spectators: &[ConnectionId],
        out: &mut Vec<Action>,
    ) {
        self.next_attack = now + p.hit_cooldown;
        // ReduceSinkholeCooldown: -5 s on the submerge cooldown.
        self.submerge_cooldown.next_use -= COOLDOWN_REDUCTION_REWARD;
        out.push(self.attack_rpc(p, owner, spectators));
        out.push(self.sinkhole_rpc(p));
        out.push(Action::Hitmarker);
    }

    /// `Scp106StalkAbility.ServerProcessCmd`.
    fn on_stalk(&mut self, p: &Scp106Params, ctx: &Context, me: &Me, out: &mut Vec<Action>) {
        let now = ctx.now;
        if self.during_animation(now) || !self.submerge_cooldown.is_ready(now) || !me.grounded {
            return;
        }
        if self.stalk_active {
            self.set_stalk(p, false, me.position, out);
        } else if self.vigor < MIN_VIGOR_TO_SUBMERGE {
            self.stalk_rpc_type = stalk_rpc::NOT_ENOUGH_VIGOR;
            // ServerSendRpc(toAll: false): the owner only.
            out.push(self.stalk_rpc(p, me.position, Recipients::Only(vec![me.conn])));
        } else {
            self.set_stalk(p, true, me.position, out);
        }
    }

    fn set_stalk(&mut self, p: &Scp106Params, active: bool, position: Vec3, out: &mut Vec<Action>) {
        if self.stalk_active == active {
            return;
        }
        self.stalk_active = active;
        self.stalk_rpc_type = if active {
            stalk_rpc::ACTIVE
        } else {
            stalk_rpc::INACTIVE
        };
        out.push(self.stalk_rpc(p, position, Recipients::All));
    }

    /// `Scp106HuntersAtlasAbility.ServerProcessCmd`.
    fn on_atlas(
        &mut self,
        p: &Scp106Params,
        ctx: &Context,
        r: &mut NetworkReader,
        me: &Me,
        room_at: &dyn Fn(Vec3) -> Option<usize>,
        out: &mut Vec<Action>,
    ) -> Result<(), ReadError> {
        let now = ctx.now;
        let room_position = RelativePosition::read(r)?;
        let dx = r.read_i16()?;
        let dz = r.read_i16()?;
        if r.remaining() != 0 {
            return Err(ReadError::InvalidData("trailing Atlas data"));
        }
        if self.submerge_progress(now) > 0.0 || !self.submerge_cooldown.is_ready(now) {
            return Ok(());
        }
        let position = ctx.waypoints.world(&room_position);
        let Some(sent_room) = room_at(position) else {
            return Ok(());
        };
        let destination = add(
            position,
            [
                f32::from(dx) / ATLAS_SYNC_ACCURACY,
                0.0,
                f32::from(dz) / ATLAS_SYNC_ACCURACY,
            ],
        );
        if (me.position[1] - destination[1]).abs() > ATLAS_HEIGHT_TOLERANCE {
            return Ok(());
        }
        let flat = sqr_distance(
            [me.position[0], 0.0, me.position[2]],
            [destination[0], 0.0, destination[2]],
        )
        .sqrt();
        let cost = flat * ATLAS_COST_PER_METER;
        // The 0.25 threshold is a client UI check. ServerProcessCmd compares the estimate.
        if cost > self.vigor {
            return Ok(());
        }
        self.atlas_destination = destination;
        self.atlas_room = Some(sent_room);
        self.atlas_estimated_cost = cost;
        self.atlas_active = true;
        out.push(self.atlas_rpc(p, me.position));
        Ok(())
    }

    /// `Scp106SinkholeController.ServerSetSubmerged`.
    fn set_submerged(
        &mut self,
        p: &Scp106Params,
        submerged: bool,
        anim_time: f32,
        now: f64,
        out: &mut Vec<Action>,
    ) {
        if self.submerged == submerged {
            return;
        }
        if !submerged {
            self.submerge_cooldown.trigger(EMERGE_COOLDOWN, now);
            // GrantSpeedBoost: transition + 5 s of x1.175 speed after emerging.
            self.speed_boost_remaining = anim_time + SPEED_BOOST_DURATION;
        }
        self.submerged = submerged;
        self.transition_duration = anim_time;
        self.toggle_time = now;
        out.push(self.sinkhole_rpc(p));
    }

    /// The per-frame update: the sinkhole state machine, the vigor drain/regen, the atlas
    /// emergence and the movement speed.
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        p: &Scp106Params,
        ctx: &Context,
        me: &Me,
        doors: &[AtlasDoor],
        room_at: &dyn Fn(Vec3) -> Option<usize>,
        dt: f32,
        out: &mut Vec<Action>,
    ) {
        let now = ctx.now;
        // Scp106StalkAbility.UpdateServerside.
        if !self.during_animation(now) {
            if self.stalk_active {
                let cost = if me.movement_detected {
                    VIGOR_STALK_COST_MOVING
                } else {
                    VIGOR_STALK_COST_STATIONARY
                };
                self.vigor(self.vigor - dt * cost, out);
                if self.vigor == 0.0 && me.grounded {
                    self.set_stalk(p, false, me.position, out);
                }
            } else {
                // UpdateMovementState: moving 5 m within 2 s regenerates vigor.
                if crate::geometry::length(sub(me.position, self.last_position)) > MOVEMENT_RANGE {
                    self.last_position = me.position;
                    self.movement_time = now + MOVEMENT_TIMER;
                    self.is_moving = true;
                }
                if now > self.movement_time {
                    self.is_moving = false;
                }
                if self.is_moving {
                    self.vigor(self.vigor + VIGOR_REGENERATION * dt, out);
                }
            }
        }
        // Scp106HuntersAtlasAbility.UpdateServerside: emerge at the safe position once fully
        // submerged.
        if self.atlas_active && self.submerge_progress(now) >= 1.0 {
            let safe = self.atlas_safe_position(p, ctx, me, doors, room_at);
            let flat = sqr_distance(
                [safe[0], 0.0, safe[2]],
                [me.position[0], 0.0, me.position[2]],
            )
            .sqrt();
            let cost = self.atlas_estimated_cost.min(flat * ATLAS_COST_PER_METER) + ATLAS_BASE_COST;
            self.vigor(self.vigor - cost, out);
            out.push(Action::Teleport(safe));
            self.atlas_active = false;
            out.push(self.atlas_rpc(p, safe));
        }
        // Scp106SinkholeController.Update: the vigor abilities want submersion.
        if self.stalk_active {
            self.last_vigor_slot = Some(p.vigor_slot(p.stalk));
            self.set_submerged(p, true, STALK_SUBMERGE_TIME, now, out);
        } else if self.atlas_active {
            self.last_vigor_slot = Some(p.vigor_slot(p.atlas));
            self.set_submerged(p, true, ATLAS_SUBMERGE_TIME, now, out);
        } else {
            if !self.submerged && self.submerge_progress(now) <= 0.0 {
                self.last_vigor_slot = None;
            }
            self.set_submerged(p, false, EMERGE_TIME, now, out);
        }
        // Scp106MovementModule.Update.
        self.cur_slowdown = crate::geometry::move_towards(
            self.cur_slowdown,
            self.slowdown_target,
            dt * SLOWDOWN_TRANSITION_SPEED,
        );
        let mut speed = if self.during_animation(now) {
            self.movement_speed + (0.0 - self.movement_speed) * (SUBMERGING_LERP * dt).min(1.0)
        } else if self.submerged {
            p.stalk_speed
        } else {
            p.normal_speed + (p.slowdown_speed - p.normal_speed) * self.cur_slowdown
        };
        if self.speed_boost_remaining > 0.0 {
            self.speed_boost_remaining -= dt;
            speed *= SPEED_BOOST_MULTIPLIER;
        }
        self.movement_speed = speed;
    }

    /// `Scp106HuntersAtlasAbility.GetSafePosition`: the closest passable door of the destination
    /// room, walked toward the destination until a safe spot is found.
    fn atlas_safe_position(
        &self,
        p: &Scp106Params,
        ctx: &Context,
        me: &Me,
        doors: &[AtlasDoor],
        room_at: &dyn Fn(Vec3) -> Option<usize>,
    ) -> Vec3 {
        let Some(c) = ctx.collisions.clone() else {
            return me.position;
        };
        // The sent room (`_syncRoom`) identifies the candidates; the destination
        // point is only re-resolved for states built without a command.
        let Some(destination_room) = self.atlas_room.or_else(|| room_at(self.atlas_destination))
        else {
            return me.position;
        };
        let mut best = me.position;
        let mut best_sqr = f32::MAX;
        for door in doors {
            if door.room != destination_room {
                continue;
            }
            if (door.position[1] - self.atlas_destination[1]).abs() > ATLAS_DOOR_HEIGHT_TOLERANCE {
                continue;
            }
            let position = self.atlas_closest_door_position(p, &c, door.position);
            let sqr = sqr_distance(
                [position[0], 0.0, position[2]],
                [self.atlas_destination[0], 0.0, self.atlas_destination[2]],
            );
            if sqr <= best_sqr {
                best_sqr = sqr;
                best = position;
            }
        }
        best
    }

    /// `Scp106HuntersAtlasAbility.ClosestDoorPosition` + `TrySphereCast`.
    fn atlas_closest_door_position(
        &self,
        p: &Scp106Params,
        c: &Collisions,
        door_pos: Vec3,
    ) -> Vec3 {
        let vector = sub(self.atlas_destination, door_pos);
        let mut dir = normalized([vector[0], 0.0, vector[2]]);
        if dir == [0.0; 3] {
            dir = [0.0, 0.0, 1.0];
        }
        let mut num = crate::geometry::length([vector[0], 0.0, vector[2]]);
        let origin = add(door_pos, [0.0, ATLAS_HEIGHT_OFFSET + p.radius, 0.0]);
        loop {
            if let Some(pos) = self.atlas_try_sphere_cast(p, c, origin, dir, num) {
                return pos;
            }
            num = ATLAS_MAX_RETAKE_RANGE.min(num - p.radius);
            if num < p.radius {
                break;
            }
        }
        add(door_pos, [0.0, p.height, 0.0])
    }

    fn atlas_try_sphere_cast(
        &self,
        p: &Scp106Params,
        c: &Collisions,
        origin: Vec3,
        dir: Vec3,
        max_dis: f32,
    ) -> Option<Vec3> {
        let point = match c
            .world
            .sphere_cast(origin, p.radius, dir, max_dis + p.radius, c.absolute)
        {
            Some(hit) => add(hit.point, scale(hit.normal, 1.1 * p.radius)),
            None => add(origin, scale(dir, max_dis)),
        };
        // The ground below the candidate point.
        let ground = c.world.raycast(
            add(point, [0.0, ATLAS_HEIGHT_OFFSET, 0.0]),
            [0.0, -1.0, 0.0],
            ATLAS_GROUND_DETECTOR_HEIGHT,
            c.absolute,
        )?;
        // Any TeslaGate killer collider overlapping the ground point rejects the
        // candidate (`Physics.OverlapSphereNonAlloc(groundPoint, radius * 2)`).
        if !c.tesla_ids.is_empty()
            && c.world
                .overlap_sphere(ground.point, p.radius * 2.0, u32::MAX)
                .iter()
                .any(|hit| {
                    c.world
                        .instance(hit.instance)
                        .is_some_and(|inst| c.tesla_ids.contains(&inst.owner))
                })
        {
            return None;
        }
        let pos = add(ground.point, [0.0, ATLAS_HEIGHT_OFFSET + p.radius, 0.0]);
        // CheckCapsule from pos up to height - radius - 0.2.
        let top = add(pos, [0.0, p.height - p.radius - ATLAS_HEIGHT_OFFSET, 0.0]);
        if capsule_overlaps(c.world, pos, top, p.radius, c.absolute) {
            return None;
        }
        let returned = add(ground.point, [0.0, p.height, 0.0]);
        // `TryClearPath(pos, …)` starts at the low candidate point, before the
        // height raise for the return value. Door parentage decides first
        // (`GetSlowdownFromCollider`): a door's glass is passable only with its
        // door, whatever its shape; other glass only as a box.
        for hit in c.world.raycast_all(pos, dir, max_dis, c.passable_mask) {
            let Some(inst) = c.world.instance(hit.instance) else {
                continue;
            };
            let passable = if c.passable_doors.contains(&inst.group) && inst.group != 0 {
                true
            } else if Some(inst.layer) == c.door_layer {
                false
            } else {
                Some(inst.layer) == c.glass_layer && inst.shape == sl_physics::Shape::Box
            };
            if !passable {
                return None;
            }
        }
        Some(returned)
    }

    /// `Scp106MovementModule.ProcessColliders`: the slowdown target from the colliders the
    /// player's capsule touches (passable doors and glass slow, everything else blocks).
    pub fn set_slowdown_target(&mut self, target: f32) {
        self.slowdown_target = if self.submerged { 1.0 } else { target };
    }

    pub fn slowdown_target(&self) -> f32 {
        self.slowdown_target
    }

    /// A `SubroutineMessage` from SCP-106's owner.
    #[allow(clippy::too_many_arguments)]
    pub fn on_command(
        &mut self,
        p: &Scp106Params,
        ctx: &Context,
        index: u8,
        payload: &[u8],
        me: &Me,
        targets: &[Target],
        room_at: &dyn Fn(Vec3) -> Option<usize>,
        owner: ConnectionId,
        spectators: &[ConnectionId],
    ) -> Result<Vec<Action>, ReadError> {
        let mut r = NetworkReader::new(payload);
        let mut out = Vec::new();
        if index == p.attack {
            self.on_attack(p, ctx, &mut r, me, targets, owner, spectators, &mut out)?;
        } else if index == p.stalk {
            if !payload.is_empty() {
                return Err(ReadError::InvalidData("unexpected Stalk data"));
            }
            self.on_stalk(p, ctx, me, &mut out);
        } else if index == p.atlas {
            self.on_atlas(p, ctx, &mut r, me, room_at, &mut out)?;
        }
        Ok(out)
    }
}

/// `Physics.CheckCapsule` against the collision world (sampled along the segment).
fn capsule_overlaps(
    world: &sl_physics::PhysicsWorld,
    a: Vec3,
    b: Vec3,
    radius: f32,
    mask: u32,
) -> bool {
    let steps = 8;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let p = add(a, scale(sub(b, a), t));
        if world.check_sphere(p, radius, mask) {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    static W: std::sync::LazyLock<Waypoints> = std::sync::LazyLock::new(Waypoints::default);

    fn curve() -> AnimationCurveData {
        serde_json::from_value(serde_json::json!({
            "keys": [
                {"time": 0.0, "value": 0.0, "inSlope": 2.0966, "outSlope": 2.0966, "weightedMode": 0, "inWeight": 0.3333, "outWeight": 0.3333},
                {"time": 0.09, "value": 0.63, "inSlope": 4.3214, "outSlope": 4.3214, "weightedMode": 0, "inWeight": 0.3333, "outWeight": 0.3333},
                {"time": 0.23, "value": 0.86, "inSlope": 0.222, "outSlope": 0.222, "weightedMode": 0, "inWeight": 1.0, "outWeight": 0.6052},
                {"time": 1.0, "value": 0.96, "inSlope": 0.0366, "outSlope": 0.0366, "weightedMode": 0, "inWeight": 0.3333, "outWeight": 0.4887},
                {"time": 2.1, "value": 0.975, "inSlope": 0.0024, "outSlope": 0.0024, "weightedMode": 0, "inWeight": 0.3333, "outWeight": 0.6334},
                {"time": 3.72, "value": 0.98, "inSlope": 0.0031, "outSlope": 0.0031, "weightedMode": 0, "inWeight": 0.3333, "outWeight": 0.0}
            ],
            "pre_infinity": 2, "post_infinity": 2
        })).unwrap()
    }

    fn params() -> Scp106Params {
        Scp106Params {
            sinkhole: 1,
            attack: 2,
            stalk: 3,
            visibility: 4,
            atlas: 5,
            max_range_sqr: 2.1,
            hit_cooldown: 1.25,
            miss_cooldown: 0.0,
            damage: 40.0,
            dot_over_distance: curve(),
            normal_speed: 4.6,
            slowdown_speed: 2.0,
            stalk_speed: 7.0,
            radius: 0.36,
            height: 1.8,
            submerge_curve: None,
            appear_curve: None,
        }
    }

    fn ctx(now: f64) -> Context<'static> {
        Context {
            waypoints: &W,
            collisions: None,
            now,
        }
    }

    fn me() -> Me {
        Me {
            conn: 1,
            position: [0.0, 0.9, 0.0],
            camera: Camera {
                position: [0.0, 1.528, 0.0],
                yaw: 0.0,
                pitch: 0.0,
            },
            grounded: true,
            movement_detected: false,
            recent: Bounds::point([0.0, 0.9, 0.0]),
        }
    }

    fn target(conn: ConnectionId, position: Vec3) -> Target {
        Target {
            conn,
            player_id: conn + 1,
            team: 4,
            fpc: true,
            recent: Bounds::point(position),
            corroding: false,
            traumatized: false,
        }
    }

    fn no_room(_: Vec3) -> Option<usize> {
        Some(0)
    }

    fn attack_payload(target_id: i32, target_z: f32) -> Vec<u8> {
        let mut w = NetworkWriter::new();
        crate::fpc::write_player_id(&mut w, target_id);
        RelativePosition {
            waypoint: 32,
            x: 0,
            y: 0,
            z: (target_z * 256.0) as i16,
            out_of_range: false,
        }
        .write(&mut w);
        for c in [0.0f32, 0.0, 0.0, 1.0] {
            w.write_f32(c);
        }
        RelativePosition {
            waypoint: 32,
            x: 0,
            y: 0,
            z: 0,
            out_of_range: false,
        }
        .write(&mut w);
        w.into_bytes()
    }

    #[test]
    fn malformed_abilities_do_not_change_vigor_or_stalk() {
        let p = params();
        let mut s = Scp106::spawn(&p, me().position);
        s.vigor = 1.0;
        for index in [p.stalk, p.attack, p.atlas] {
            let mut payload = attack_payload(6, 1.0);
            payload.push(1);
            assert!(
                s.on_command(&p, &ctx(1.0), index, &payload, &me(), &[], &no_room, 1, &[])
                    .is_err()
            );
        }
        assert!(!s.stalk_active && !s.atlas_active);
        assert_eq!(s.vigor, 1.0);
    }

    #[test]
    fn attack_corrodes_then_captures() {
        let p = params();
        let mut s = Scp106::spawn(&p, [0.0, 0.9, 0.0]);
        let t = target(5, [0.0, 0.9, 1.0]);
        let out = s
            .on_command(
                &p,
                &ctx(1.0),
                p.attack,
                &attack_payload(6, 1.0),
                &me(),
                std::slice::from_ref(&t),
                &no_room,
                1,
                &[],
            )
            .unwrap();
        assert!(out.contains(&Action::Damage {
            target: 5,
            damage: 40.0
        }));
        assert!(out.contains(&Action::Corrode { target: 5 }));
        assert!(out.contains(&Action::Hitmarker));
        // The hit cooldown refuses a second attack.
        let out = s
            .on_command(
                &p,
                &ctx(1.5),
                p.attack,
                &attack_payload(6, 1.0),
                &me(),
                std::slice::from_ref(&t),
                &no_room,
                1,
                &[],
            )
            .unwrap();
        assert!(out.is_empty());
        // A corroding target is captured, +0.3 vigor.
        let mut corroded = target(5, [0.0, 0.9, 1.0]);
        corroded.corroding = true;
        let out = s
            .on_command(
                &p,
                &ctx(2.3),
                p.attack,
                &attack_payload(6, 1.0),
                &me(),
                std::slice::from_ref(&corroded),
                &no_room,
                1,
                &[],
            )
            .unwrap();
        assert!(out.contains(&Action::Capture { target: 5 }));
        assert!(out.contains(&Action::Vigor(0.3)));
        // The sinkhole cooldown was reduced by 5 s (it was ready, so it stays ready).
        assert!(s.submerge_cooldown.is_ready(2.3));
    }

    #[test]
    fn attack_instakills_a_traumatized_target() {
        let p = params();
        let mut s = Scp106::spawn(&p, [0.0, 0.9, 0.0]);
        let mut t = target(5, [0.0, 0.9, 1.0]);
        t.traumatized = true;
        let out = s
            .on_command(
                &p,
                &ctx(1.0),
                p.attack,
                &attack_payload(6, 1.0),
                &me(),
                std::slice::from_ref(&t),
                &no_room,
                1,
                &[],
            )
            .unwrap();
        assert!(out.contains(&Action::Damage {
            target: 5,
            damage: crate::damage::KILL
        }));
    }

    #[test]
    fn attack_refuses_far_and_off_axis_targets() {
        let p = params();
        let mut s = Scp106::spawn(&p, [0.0, 0.9, 0.0]);
        // Beyond sqrt(2.1) ~ 1.45 m.
        let far = target(5, [0.0, 0.9, 2.0]);
        let out = s
            .on_command(
                &p,
                &ctx(1.0),
                p.attack,
                &attack_payload(6, 2.0),
                &me(),
                std::slice::from_ref(&far),
                &no_room,
                1,
                &[],
            )
            .unwrap();
        assert!(out.is_empty());
        // Behind the camera: the dot is below the curve.
        let behind = target(5, [0.0, 0.9, -1.0]);
        let out = s
            .on_command(
                &p,
                &ctx(1.0),
                p.attack,
                &attack_payload(6, -1.0),
                &me(),
                std::slice::from_ref(&behind),
                &no_room,
                1,
                &[],
            )
            .unwrap();
        assert!(out.is_empty());
    }

    #[test]
    fn stalk_needs_vigor_and_drains_it() {
        let p = params();
        let mut s = Scp106::spawn(&p, [0.0, 0.9, 0.0]);
        // Without vigor the stalk is refused (NotEnoughVigor to the owner).
        let out = s
            .on_command(&p, &ctx(1.0), p.stalk, &[], &me(), &[], &no_room, 1, &[])
            .unwrap();
        assert!(!s.stalk_active);
        assert!(out.iter().any(|a| matches!(a, Action::Rpc { index: 3, payload, .. } if payload == &vec![stalk_rpc::NOT_ENOUGH_VIGOR])));
        // With vigor the stalk starts and submerges after 3.1 s.
        s.vigor = 0.5;
        let out = s
            .on_command(&p, &ctx(2.0), p.stalk, &[], &me(), &[], &no_room, 1, &[])
            .unwrap();
        assert!(s.stalk_active);
        assert!(out.iter().any(|a| matches!(a, Action::Rpc { index: 3, payload, .. } if payload[0] == stalk_rpc::ACTIVE)));
        let mut now = 2.0;
        for _ in 0..40 {
            now += 0.1;
            let mut out = Vec::new();
            s.update(&p, &ctx(now), &me(), &[], &no_room, 0.1, &mut out);
        }
        assert!(s.submerged);
        assert!(s.is_hidden(now));
        // The vigor drained (0.06/s stationary for ~4 s).
        assert!(s.vigor < 0.5);
        // Ending the stalk emerges (the sinkhole RPC goes out on the next update) and starts
        // the 5 s cooldown.
        s.on_command(
            &p,
            &ctx(now + 0.1),
            p.stalk,
            &[],
            &me(),
            &[],
            &no_room,
            1,
            &[],
        )
        .unwrap();
        assert!(!s.stalk_active);
        let mut out = Vec::new();
        s.update(&p, &ctx(now + 0.2), &me(), &[], &no_room, 0.1, &mut out);
        assert!(
            out.iter()
                .any(|a| matches!(a, Action::Rpc { index: 1, .. }))
        );
        assert!(!s.submerged);
    }

    #[test]
    fn sinkhole_serializes_filtered_ability_and_emergence_clock() {
        let p = params();
        for (atlas, slot) in [(false, 1u8), (true, 2u8)] {
            let mut s = Scp106::spawn(&p, me().position);
            s.vigor = 1.0;
            s.stalk_active = !atlas;
            s.atlas_active = atlas;
            let mut out = Vec::new();
            s.update(&p, &ctx(1.0), &me(), &[], &no_room, 0.01, &mut out);
            let check = |actions: &[Action],
                         submerged: bool,
                         duration: f32,
                         ability: u8,
                         next: f64,
                         start: f64| {
                let mut expected = NetworkWriter::new();
                expected
                    .write_bool(submerged)
                    .write_f32(duration)
                    .write_u8(ability)
                    .write_f64(next)
                    .write_f64(start);
                assert!(actions.iter().any(|a| matches!(a, Action::Rpc {index,payload,to: Recipients::All} if *index==p.sinkhole && payload==expected.as_bytes())), "{actions:?}");
            };
            check(&out, true, if atlas { 2.0 } else { 3.1 }, slot, 1.0, 0.0);
            s.stalk_active = false;
            s.atlas_active = false;
            out.clear();
            s.update(&p, &ctx(5.0), &me(), &[], &no_room, 0.01, &mut out);
            check(&out, false, 1.0, slot, 10.0, 5.0);
            s.update(&p, &ctx(6.0), &me(), &[], &no_room, 0.01, &mut out);
            assert_eq!(s.speed(), p.normal_speed * 1.175);
            check(&[s.sinkhole_rpc(&p)], false, 1.0, u8::MAX, 10.0, 5.0);
        }
    }

    #[test]
    fn stalk_visibility_distance_and_send_boundaries() {
        let mut s = Scp106::spawn(&params(), me().position);
        assert!(!s.visibility_due(2.0));
        s.stalk_active = true;
        assert!(s.visibility_due(2.0));
        assert!(!s.visibility_due(2.079));
        assert!(s.visibility_due(2.08));
        assert_eq!(Scp106::visible_damage(false, 0.9, 1.0), None);
        assert_eq!(Scp106::visible_damage(false, 10.9, 12.0), Some(10));
        assert_eq!(Scp106::visible_damage(false, 10.9, 12.01), None);
        assert_eq!(Scp106::visible_damage(true, 0.0, 100.0), Some(0));
        assert_eq!(Scp106::visible_damage(false, 300.0, 95.0), Some(u8::MAX));
    }

    #[test]
    fn vigor_regenerates_while_moving() {
        let p = params();
        let mut s = Scp106::spawn(&p, [0.0, 0.9, 0.0]);
        let mut me = me();
        // Move 6 m: the movement detector fires.
        me.position = [0.0, 0.9, 6.0];
        me.recent = Bounds::point(me.position);
        let mut out = Vec::new();
        s.update(&p, &ctx(1.0), &me, &[], &no_room, 0.1, &mut out);
        assert!(s.is_moving);
        // While moving, vigor regenerates 0.03/s.
        for i in 0..10 {
            let mut out = Vec::new();
            s.update(
                &p,
                &ctx(1.1 + f64::from(i) * 0.1),
                &me,
                &[],
                &no_room,
                0.1,
                &mut out,
            );
        }
        assert!(s.vigor > 0.0);
    }

    #[test]
    fn atlas_costs_vigor_and_teleports() {
        let p = params();
        let mut s = Scp106::spawn(&p, [0.0, 0.9, 0.0]);
        s.vigor = 0.5;
        // The destination is 10 m away in the same room (cost 0.15).
        let mut payload = NetworkWriter::new();
        RelativePosition {
            waypoint: 32,
            x: 0,
            y: 0,
            z: 0,
            out_of_range: false,
        }
        .write(&mut payload);
        payload.write_i16(500).write_i16(0); // 10 m in x.
        let out = s
            .on_command(
                &p,
                &ctx(1.0),
                p.atlas,
                payload.as_bytes(),
                &me(),
                &[],
                &no_room,
                1,
                &[],
            )
            .unwrap();
        assert!(s.atlas_active);
        assert!(
            out.iter()
                .any(|a| matches!(a, Action::Rpc { index: 5, .. }))
        );
        // Without a collision world the safe position is the current one; the atlas still
        // completes (the original would search doors). Run until fully submerged (2 s).
        let mut now = 1.0;
        let mut teleported = false;
        for _ in 0..30 {
            now += 0.1;
            let mut out = Vec::new();
            s.update(&p, &ctx(now), &me(), &[], &no_room, 0.1, &mut out);
            if out.iter().any(|a| matches!(a, Action::Teleport(_))) {
                teleported = true;
            }
        }
        assert!(teleported);
        assert!(!s.atlas_active);
        // The cost was deducted (0.15 base + the distance cost, clamped).
        assert!(s.vigor < 0.5);
    }

    #[test]
    fn atlas_refuses_without_vigor() {
        let p = params();
        let mut s = Scp106::spawn(&p, [0.0, 0.9, 0.0]);
        s.vigor = 0.1; // Less than the 10 m estimate.
        let mut payload = NetworkWriter::new();
        RelativePosition {
            waypoint: 32,
            x: 0,
            y: 0,
            z: 0,
            out_of_range: false,
        }
        .write(&mut payload);
        payload.write_i16(500).write_i16(0);
        let out = s
            .on_command(
                &p,
                &ctx(1.0),
                p.atlas,
                payload.as_bytes(),
                &me(),
                &[],
                &no_room,
                1,
                &[],
            )
            .unwrap();
        assert!(!s.atlas_active);
        assert!(out.is_empty());
        for (vigor, accepted) in [(0.1, false), (0.2, true)] {
            s.vigor = vigor;
            s.on_command(
                &p,
                &ctx(1.0),
                p.atlas,
                payload.as_bytes(),
                &me(),
                &[],
                &|_| Some(0),
                1,
                &[],
            )
            .unwrap();
            assert_eq!(s.atlas_active, accepted);
        }
    }

    /// Attack payload with an x/z claim (the shared builder only plans z).
    fn attack_payload_xz(target_id: i32, x: f32, z: f32) -> Vec<u8> {
        let mut w = NetworkWriter::new();
        crate::fpc::write_player_id(&mut w, target_id);
        RelativePosition {
            waypoint: 32,
            x: (x * 256.0) as i16,
            y: 0,
            z: (z * 256.0) as i16,
            out_of_range: false,
        }
        .write(&mut w);
        for c in [0.0f32, 0.0, 0.0, 1.0] {
            w.write_f32(c);
        }
        RelativePosition {
            waypoint: 32,
            x: 0,
            y: 0,
            z: 0,
            out_of_range: false,
        }
        .write(&mut w);
        w.into_bytes()
    }

    #[test]
    fn attack_dot_curve_boundary_and_range_boundary() {
        let p = params();
        // At sqr-dist ~0.09 the curve threshold is ~0.63: dot 0.60 refuses (and
        // consumes no cooldown), dot 0.66 lands.
        for (x, z, lands) in [(0.24f32, 0.18f32, false), (0.227, 0.199, true)] {
            let mut s = Scp106::spawn(&p, [0.0, 0.9, 0.0]);
            let t = target(5, [x, 0.9, z]);
            let out = s
                .on_command(
                    &p,
                    &ctx(1.0),
                    p.attack,
                    &attack_payload_xz(6, x, z),
                    &me(),
                    std::slice::from_ref(&t),
                    &no_room,
                    1,
                    &[],
                )
                .unwrap();
            assert_eq!(
                out.iter().any(|a| matches!(a, Action::Damage { .. })),
                lands,
                "x={x} z={z}"
            );
            if !lands {
                // No cooldown was consumed: a valid retry at the same instant lands.
                let t = target(5, [0.0, 0.9, 1.0]);
                let out = s
                    .on_command(
                        &p,
                        &ctx(1.0),
                        p.attack,
                        &attack_payload(6, 1.0),
                        &me(),
                        std::slice::from_ref(&t),
                        &no_room,
                        1,
                        &[],
                    )
                    .unwrap();
                assert!(out.iter().any(|a| matches!(a, Action::Damage { .. })));
            }
        }
        // Range: sqr 2.1 is the limit (z = 370/256 inside, 372/256 outside).
        for (z, lands) in [(370.0 / 256.0, true), (372.0 / 256.0, false)] {
            let mut s = Scp106::spawn(&p, [0.0, 0.9, 0.0]);
            let t = target(5, [0.0, 0.9, z]);
            let out = s
                .on_command(
                    &p,
                    &ctx(1.0),
                    p.attack,
                    &attack_payload_xz(6, 0.0, z),
                    &me(),
                    std::slice::from_ref(&t),
                    &no_room,
                    1,
                    &[],
                )
                .unwrap();
            assert_eq!(
                out.iter().any(|a| matches!(a, Action::Damage { .. })),
                lands,
                "z={z}"
            );
        }
    }

    #[test]
    fn attack_refused_while_submerging() {
        let p = params();
        let mut s = Scp106::spawn(&p, [0.0, 0.9, 0.0]);
        s.submerged = true;
        s.transition_duration = 3.1;
        s.toggle_time = 0.9;
        let t = target(5, [0.0, 0.9, 1.0]);
        let out = s
            .on_command(
                &p,
                &ctx(1.0),
                p.attack,
                &attack_payload(6, 1.0),
                &me(),
                std::slice::from_ref(&t),
                &no_room,
                1,
                &[],
            )
            .unwrap();
        assert!(out.is_empty(), "submerge progress > 0 refuses the attack");
    }

    #[test]
    fn atlas_refuses_an_unknown_room() {
        let p = params();
        let mut s = Scp106::spawn(&p, [0.0, 0.9, 0.0]);
        s.vigor = 1.0;
        let mut payload = NetworkWriter::new();
        RelativePosition {
            waypoint: 32,
            x: 0,
            y: 0,
            z: 0,
            out_of_range: false,
        }
        .write(&mut payload);
        payload.write_i16(500).write_i16(0);
        let out = s
            .on_command(
                &p,
                &ctx(1.0),
                p.atlas,
                payload.as_bytes(),
                &me(),
                &[],
                &|_| None,
                1,
                &[],
            )
            .unwrap();
        assert!(!s.atlas_active);
        assert!(out.is_empty());
    }

    #[test]
    fn model_offset_follows_the_submerge_curves() {
        // `Scp106Model`: the model root sinks along up * curve(progress), the
        // submerge curve while targeted submerged and the appear curve while not.
        let offset_curve = |end: f32| {
            serde_json::from_value(serde_json::json!({
                "keys": [
                    {"time": 0.0, "value": 0.0, "inSlope": 0.0, "outSlope": 0.0, "weightedMode": 0, "inWeight": 0.3333, "outWeight": 0.3333},
                    {"time": 1.0, "value": end, "inSlope": 0.0, "outSlope": 0.0, "weightedMode": 0, "inWeight": 0.3333, "outWeight": 0.3333}
                ],
                "pre_infinity": 2, "post_infinity": 2
            }))
            .unwrap()
        };
        let mut p = params();
        p.submerge_curve = Some(offset_curve(-2.1));
        // The real appear curve is asymmetric: clamped at 0 until progress
        // 0.94, then plunging to -2.1. A distinct curve here pins the
        // submerge/appear selection (identical curves would let a swap pass).
        p.appear_curve = Some(
            serde_json::from_value(serde_json::json!({
                "keys": [
                    {"time": 0.94, "value": 0.0, "inSlope": 0.0, "outSlope": 0.0, "weightedMode": 0, "inWeight": 0.3333, "outWeight": 0.3333},
                    {"time": 1.0, "value": -2.1, "inSlope": 0.0, "outSlope": 0.0, "weightedMode": 0, "inWeight": 0.3333, "outWeight": 0.3333}
                ],
                "pre_infinity": 2, "post_infinity": 2
            }))
            .unwrap(),
        );

        let mut s = Scp106::spawn(&p, [0.0, 0.9, 0.0]);
        assert_eq!(
            s.model_offset_y(&p, 1.0),
            0.0,
            "at the surface before any toggle"
        );

        s.submerged = true;
        s.transition_duration = 3.1;
        s.toggle_time = 0.0;
        assert!(
            (s.model_offset_y(&p, 1.55) + 1.05).abs() < 1e-4,
            "halfway down"
        );
        assert!(
            (s.model_offset_y(&p, 3.1) + 2.1).abs() < 1e-4,
            "fully submerged"
        );

        s.submerged = false;
        s.transition_duration = 1.0;
        assert!(
            (s.model_offset_y(&p, 0.0) + 2.1).abs() < 1e-4,
            "emergence starts from the fully submerged offset"
        );
        assert!(
            s.model_offset_y(&p, 0.5).abs() < 1e-4,
            "the appear curve stays clamped at 0 for progress <= 0.94"
        );
        assert!((s.model_offset_y(&p, 1.0)).abs() < 1e-4, "surfaced again");
    }

    #[test]
    fn pooled_state_round_trips_into_the_next_spawn() {
        // The pooled subroutine objects keep SyncDamage, the stalk RPC type and
        // the movement-detector anchor across lives (`ResetObject` clears none).
        let p = params();
        let mut a = Scp106::spawn(&p, [1.0, 2.0, 3.0]);
        a.sync_damage.insert(7, 42);
        a.stalk_rpc_type = stalk_rpc::INACTIVE;
        a.last_position = [4.0, 5.0, 6.0];

        let mut b = Scp106::spawn(&p, [0.0; 3]);
        b.restore_pool_state(a.pool_state());
        assert_eq!(b.sync_damage.get(&7), Some(&42));
        assert_eq!(b.stalk_rpc_type(), stalk_rpc::INACTIVE);
        assert_eq!(b.last_position(), [4.0, 5.0, 6.0]);
    }

    #[test]
    fn emergence_boost_pauses_while_the_prefab_is_inactive() {
        let p = params();
        let owner = me();
        let mut a = Scp106::spawn(&p, owner.position);
        a.vigor = 1.0;
        let mut out = Vec::new();
        a.on_stalk(&p, &ctx(1.0), &owner, &mut out);
        assert!(a.stalk_active);
        a.update(&p, &ctx(1.0), &owner, &[], &no_room, 0.125, &mut out);
        assert!(a.submerged);
        a.on_stalk(&p, &ctx(5.125), &owner, &mut out);
        assert!(!a.stalk_active);
        a.update(&p, &ctx(5.125), &owner, &[], &no_room, 0.125, &mut out);
        for tick in 1..=9 {
            a.update(
                &p,
                &ctx(5.125 + f64::from(tick) * 0.125),
                &owner,
                &[],
                &no_room,
                0.125,
                &mut out,
            );
        }
        let boosted = p.normal_speed * SPEED_BOOST_MULTIPLIER;
        assert_eq!(a.speed(), boosted);
        assert_eq!(a.speed_boost_remaining, 4.75);

        let mut fresh = Scp106::spawn(&p, owner.position);
        fresh.update(&p, &ctx(100.0), &owner, &[], &no_room, 0.125, &mut out);
        assert_eq!(fresh.speed(), p.normal_speed);

        let mut reused = Scp106::spawn(&p, owner.position);
        reused.restore_pool_state(a.pool_state());
        for tick in 1..=38 {
            reused.update(
                &p,
                &ctx(100.0 + f64::from(tick) * 0.125),
                &owner,
                &[],
                &no_room,
                0.125,
                &mut out,
            );
            assert_eq!(reused.speed(), boosted);
        }
        assert_eq!(reused.speed_boost_remaining, 0.0);
        reused.update(&p, &ctx(104.875), &owner, &[], &no_room, 0.125, &mut out);
        assert_eq!(reused.speed(), p.normal_speed);
    }

    #[test]
    fn vigor_boost_fills_to_max() {
        let p = params();
        let mut s = Scp106::spawn(&p, [0.0, 0.0, 0.0]);
        s.vigor = 0.3;
        let mut out = Vec::new();
        s.boost_vigor_to_max(&mut out);
        assert_eq!(s.vigor, 1.0);
        assert_eq!(out, vec![Action::Vigor(1.0)]);
    }
}
