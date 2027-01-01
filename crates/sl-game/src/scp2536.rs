//! SCP-2536 (`Scp2536Controller` + `Scp2536GiftController`): the Christmas tree. A minute
//! into the round it starts teleporting: every 10 s it looks for a player near a
//! `Scp2536Spawnpoint`, plays that team's spawn sound for 3 s, moves there with the gifts
//! wrapped, stays visible 20 s, plays the disappear animation, hides 1.3 s later and rests 60 s.
//!
//! A gift interaction unwraps one box and grants one gift of the 25 `Scp2536GiftBase`
//! subclasses in `UrgencyLevel` order: the first whose `CanBeGranted` passes, with the item
//! gifts' weighted reward roll. An SCP gets only anomalous gifts, once per SCP for the round,
//! and `Naughty`/`NonStandardWeapons` never come from the roll.
//!
//! None of this exists in a stock 14.2.9 round (`ActiveHoliday = None`).

use std::collections::{HashMap, HashSet};

use mirror_proto::{NetworkWriter, RemoteCall, function_hash};
use rand::Rng;
use sl_net::world::World;
use sl_net::{ConnectionId, MirrorServer};
use sl_proto::ObjectTemplate;

use crate::geometry::{Vec3, sqr_distance};
use crate::inventory::item;
use crate::objects::instantiate;
use crate::roles::{is_flamingo, is_human, is_scp, role};

/// The tree's two components.
pub const CONTROLLER: &str = "Christmas.Scp2536.Scp2536Controller";
pub const GIFTS: &str = "Christmas.Scp2536.Scp2536GiftController";

pub const RPC_MOVE_TREE: &str = "System.Void Christmas.Scp2536.Scp2536Controller::RpcMoveTree(UnityEngine.Vector3,UnityEngine.Quaternion,System.Byte)";
pub const RPC_HIDE_TREE: &str = "System.Void Christmas.Scp2536.Scp2536Controller::RpcHideTree()";
pub const RPC_PLAY_DISAPPEAR: &str =
    "System.Void Christmas.Scp2536.Scp2536Controller::RpcPlayDisappear()";
pub const RPC_PLAY_TEAM_SPAWN: &str = "System.Void Christmas.Scp2536.Scp2536Controller::RpcPlayTeamSpawn(PlayerRoles.Team,UnityEngine.Vector3)";
pub const RPC_SET_GIFT_STATE: &str = "System.Void Christmas.Scp2536.Scp2536GiftController::RpcSetGiftState(System.Int32,System.Boolean)";

/// `Scp2536Controller` timings.
pub const INITIAL_DELAY: f64 = 60.0;
const RETRY_TIME: f64 = 10.0;
const APPEAR_DELAY: f64 = 3.0;
pub const APPEARANCE_LIFETIME: f64 = 20.0;
const DISAPPEAR_DELAY: f64 = 1.3;
pub const TIME_BETWEEN_APPEARANCES: f64 = 60.0;
pub const SCP_GUARANTEE_FREQUENCY: i32 = 5;
/// `Scp2536Controller._minDistanceSqr` / `_maxDistanceSqr`.
pub const DEFAULT_MIN_DISTANCE_SQR: f32 = 2.0;
pub const DEFAULT_MAX_DISTANCE_SQR: f32 = 300.0;
/// `Scp2536GiftController.InteractionCooldown`.
pub const INTERACTION_COOLDOWN: f64 = 0.7;
/// `Scp2536GiftController.ServerInteract`: the inventory must have room for a gift.
pub const MAX_ITEMS: usize = 8;

/// `Christmas.Scp2536.UrgencyLevel`.
pub mod urgency {
    pub const ZERO: i32 = 0;
    pub const EXCLUSIVE: i32 = 1;
    pub const ONE: i32 = 2;
    pub const TWO: i32 = 3;
    pub const THREE: i32 = 4;
    pub const FOUR: i32 = 5;
    pub const FIVE: i32 = 6;
    pub const SIX: i32 = 7;
}

/// What a gift grants.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GiftKind {
    /// `Scp2536ItemGift`: the weighted reward roll; `ammo` mirrors `GrantAmmoReward`.
    Item {
        rewards: &'static [(i32, f32)],
        ammo: bool,
    },
    /// `GrantAllRewards` (Emergency): every item, dropping the last when full.
    AllItems,
    /// `NonStandardWeapons`, only through `CanOverrideGift`.
    NonStandard,
    /// Any other gift; see `SpecialGift`.
    Special(SpecialGift),
}

/// The non-item gifts and the item gifts with side effects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpecialGift {
    Naughty,
    KeycardUpgrade,
    LastStand,
    StarterCard,
    Tape,
    CandyBag,
    BuddyInABox,
    FlyingCorpse,
    HealthBoost,
    HumeShieldRefresh,
    NoPresent,
    SpeedBoost,
    TemporaryFocus,
    VigorBoost,
    ZombieInABox,
    TargetFinder,
    AbilityCooldownReset,
    Scp1576,
}

/// One gift of `Scp2536GiftController.Gifts`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GiftDef {
    pub urgency: i32,
    /// `IgnoredByRandomness`: never chosen by the random roll.
    pub ignored_by_randomness: bool,
    /// `Scp2536AnomalousGiftBase`: SCPs only, once per SCP for the round.
    pub anomalous: bool,
    /// `ITimeLimitedGift`: available between these round lengths.
    pub time_limited: Option<(f64, f64)>,
    pub kind: GiftKind,
}

impl GiftDef {
    /// `ITimeLimitedGift.IsAvailable` at `round_length`.
    pub fn available(&self, round_length: f64) -> bool {
        match self.time_limited {
            Some((from, to)) => round_length > from && round_length < to,
            None => true,
        }
    }
}

const EMERGENCY: &[(i32, f32)] = &[(item::SCP500, 100.0), (item::SCP207, 100.0)];
/// The reward tables the session needs after the choice (`GiftKind` is `Copy`, not `&'static`).
pub const EMERGENCY_REWARDS: &[(i32, f32)] = EMERGENCY;
pub const NON_STANDARD_REWARDS: &[(i32, f32)] = NON_STANDARD;
pub const LAST_STAND_REWARDS: &[(i32, f32)] = LAST_STAND;
pub const NAUGHTY_REWARDS: &[(i32, f32)] = NAUGHTY;
const THROWABLES: &[(i32, f32)] = &[
    (item::GRENADE_HE, 40.0),
    (item::GRENADE_FLASH, 45.0),
    (item::SCP018, 5.0),
    (item::SCP2176, 10.0),
];
const MEDICAL: &[(i32, f32)] = &[
    (item::MEDKIT, 50.0),
    (item::PAINKILLERS, 40.0),
    (item::ANTI_SCP207, 10.0),
];
const TIER_ONE: &[(i32, f32)] = &[(item::GUN_COM15, 50.0), (item::GUN_COM18, 50.0)];
const TIER_TWO: &[(i32, f32)] = &[
    (item::GUN_FSP9, 30.0),
    (item::GUN_CROSSVEC, 45.0),
    (item::GUN_A7, 10.0),
    (item::GUN_REVOLVER, 15.0),
];
const TIER_THREE: &[(i32, f32)] = &[
    (item::GUN_E11SR, 35.0),
    (item::GUN_AK, 35.0),
    (item::GUN_SHOTGUN, 30.0),
];
const TIER_FOUR: &[(i32, f32)] = &[(item::GUN_LOGICER, 50.0), (item::GUN_FRMG0, 50.0)];
const NON_STANDARD: &[(i32, f32)] = &[
    (item::PARTICLE_DISRUPTOR, 25.0),
    (item::JAILBIRD, 25.0),
    (item::GUN_COM45, 10.0),
    (item::SCP021J, 40.0),
];
const LAST_STAND: &[(i32, f32)] = &[
    (item::GUN_LOGICER, 100.0),
    (item::SCP500, 100.0),
    (item::SCP1853, 100.0),
];
const NAUGHTY: &[(i32, f32)] = &[
    (item::COAL, 45.0),
    (item::SPECIAL_COAL, 5.0),
    (item::GRENADE_FLASH, 10.0),
    (item::GRENADE_HE, 10.0),
    (item::SCP018, 10.0),
    (item::NONE, 10.0),
    (item::SCP021J, 10.0),
];
const BUDDY_REWARD: &[(i32, f32)] = &[(item::ADRENALINE, 100.0)];

/// The 25 gifts of `Scp2536GiftController`'s static constructor, urgency-ordered with stable
/// ties (`OrderBy` is stable, so equal urgencies keep the declaration order).
pub fn gift_table() -> Vec<GiftDef> {
    use SpecialGift::*;
    let def = |urgency, ignored_by_randomness, anomalous, time_limited, kind| GiftDef {
        urgency,
        ignored_by_randomness,
        anomalous,
        time_limited,
        kind,
    };
    let mut gifts = vec![
        def(
            urgency::EXCLUSIVE,
            true,
            false,
            None,
            GiftKind::Special(Naughty),
        ),
        def(
            urgency::THREE,
            false,
            false,
            None,
            GiftKind::Item {
                rewards: EMERGENCY,
                ammo: true,
            },
        ),
        def(
            urgency::FIVE,
            false,
            false,
            None,
            GiftKind::Item {
                rewards: THROWABLES,
                ammo: false,
            },
        ),
        def(
            urgency::FIVE,
            false,
            false,
            None,
            GiftKind::Special(KeycardUpgrade),
        ),
        // LastStand: 360 s to the end of the round.
        def(
            urgency::FOUR,
            false,
            false,
            Some((360.0, f64::INFINITY)),
            GiftKind::Special(LastStand),
        ),
        def(
            urgency::FIVE,
            false,
            false,
            None,
            GiftKind::Item {
                rewards: MEDICAL,
                ammo: true,
            },
        ),
        def(
            urgency::FIVE,
            false,
            false,
            None,
            GiftKind::Special(StarterCard),
        ),
        // The weapon tiers: 120/240, 240/360, 360/600, 600+ seconds.
        def(
            urgency::FIVE,
            false,
            false,
            Some((120.0, 240.0)),
            GiftKind::Item {
                rewards: TIER_ONE,
                ammo: true,
            },
        ),
        def(
            urgency::FIVE,
            false,
            false,
            Some((240.0, 360.0)),
            GiftKind::Item {
                rewards: TIER_TWO,
                ammo: true,
            },
        ),
        def(
            urgency::FIVE,
            false,
            false,
            Some((360.0, 600.0)),
            GiftKind::Item {
                rewards: TIER_THREE,
                ammo: true,
            },
        ),
        def(
            urgency::FIVE,
            false,
            false,
            Some((600.0, 0.0)),
            GiftKind::Item {
                rewards: TIER_FOUR,
                ammo: true,
            },
        ),
        def(urgency::EXCLUSIVE, true, false, None, GiftKind::NonStandard),
        def(urgency::ZERO, false, false, None, GiftKind::Special(Tape)),
        def(
            urgency::FIVE,
            false,
            false,
            None,
            GiftKind::Special(CandyBag),
        ),
        def(
            urgency::TWO,
            false,
            false,
            None,
            GiftKind::Item {
                rewards: BUDDY_REWARD,
                ammo: false,
            },
        ),
        def(
            urgency::THREE,
            false,
            true,
            None,
            GiftKind::Special(FlyingCorpse),
        ),
        def(
            urgency::TWO,
            false,
            true,
            None,
            GiftKind::Special(HealthBoost),
        ),
        def(
            urgency::FOUR,
            false,
            true,
            None,
            GiftKind::Special(HumeShieldRefresh),
        ),
        def(
            urgency::THREE,
            false,
            true,
            None,
            GiftKind::Special(NoPresent),
        ),
        def(
            urgency::SIX,
            false,
            true,
            None,
            GiftKind::Special(SpeedBoost),
        ),
        def(
            urgency::THREE,
            false,
            true,
            None,
            GiftKind::Special(TemporaryFocus),
        ),
        def(
            urgency::THREE,
            false,
            true,
            None,
            GiftKind::Special(VigorBoost),
        ),
        def(
            urgency::THREE,
            false,
            true,
            None,
            GiftKind::Special(ZombieInABox),
        ),
        def(
            urgency::ONE,
            false,
            true,
            None,
            GiftKind::Special(TargetFinder),
        ),
        def(
            urgency::FIVE,
            false,
            true,
            None,
            GiftKind::Special(AbilityCooldownReset),
        ),
    ];
    // OrderBy is stable: equal urgencies keep the declaration order.
    gifts.sort_by_key(|g| g.urgency);
    gifts
}

// The `Scp1576` gift is not in the table: its own class is the 26th gift and is only reachable
// while its static flag allows it, so it stays out of the 25-entry roster above.

/// `Scp2536ItemGift.GenerateRandomReward`: a draw in `[0, sum)` against the cumulative weights.
pub fn roll_reward(rewards: &[(i32, f32)], rng: &mut impl Rng) -> i32 {
    let sum: f32 = rewards.iter().map(|(_, w)| *w).sum();
    let mut value = rng.gen_range(0.0..sum.max(f32::EPSILON));
    let mut result = rewards.first().map_or(item::NONE, |(i, _)| *i);
    for &(reward, weight) in rewards {
        result = reward;
        value -= weight;
        if value <= 0.0 {
            return reward;
        }
    }
    result
}

/// `Scp2536GiftController.ServerGrantRandomGift`: the first gift in urgency order whose
/// `CanBeGranted` passes, else `Naughty`.
///
/// `scp` turns on the anomalous-only rule; `allowed` answers each gift's `CanBeGranted`.
pub fn choose_gift(
    gifts: &[GiftDef],
    scp: bool,
    round_length: f64,
    mut allowed: impl FnMut(&GiftDef) -> bool,
) -> usize {
    for (index, gift) in gifts.iter().enumerate() {
        if gift.ignored_by_randomness
            || (gift.anomalous != scp)
            || !gift.available(round_length)
            || !allowed(gift)
        {
            continue;
        }
        return index;
    }
    gifts
        .iter()
        .position(|g| matches!(g.kind, GiftKind::Special(SpecialGift::Naughty)))
        .unwrap_or(0)
}

/// `NonStandardWeapons.CanOverrideGift`: a 15% chance to replace a weapon tier.
pub fn can_override_gift(kind: GiftKind, rng: &mut impl Rng) -> bool {
    if !matches!(kind, GiftKind::Item { .. }) {
        return false;
    }
    rng.gen_range(1..=100) <= 15
}

/// `KeycardUpgrade.UpgradeKeycard`: the next card up the hierarchy.
pub fn upgrade_keycard(keycard: i32, rng: &mut impl Rng) -> i32 {
    let mut pick = |options: &[i32]| options[rng.gen_range(0..options.len())];
    match keycard {
        item::KEYCARD_JANITOR => pick(&[item::KEYCARD_ZONE_MANAGER, item::KEYCARD_SCIENTIST]),
        item::KEYCARD_SCIENTIST => item::KEYCARD_RESEARCH_COORDINATOR,
        item::KEYCARD_RESEARCH_COORDINATOR => item::KEYCARD_FACILITY_MANAGER,
        item::KEYCARD_ZONE_MANAGER => {
            pick(&[item::KEYCARD_FACILITY_MANAGER, item::KEYCARD_MTF_OPERATIVE])
        }
        item::KEYCARD_GUARD | item::KEYCARD_MTF_PRIVATE => item::KEYCARD_MTF_OPERATIVE,
        item::KEYCARD_MTF_OPERATIVE => item::KEYCARD_MTF_CAPTAIN,
        item::KEYCARD_CONTAINMENT_ENGINEER => item::KEYCARD_FACILITY_MANAGER,
        _ => item::KEYCARD_CHAOS_INSURGENCY,
    }
}

/// A `Scp2536Spawnpoint` placed in the map, with the room (for the clutter check).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TreeSpot {
    pub position: Vec3,
    pub rotation: [f32; 4],
    pub room: usize,
}

/// A player as the tree's target search sees them.
#[derive(Clone, Copy, Debug)]
pub struct Candidate {
    pub conn: ConnectionId,
    pub net_id: u32,
    pub team: i32,
    /// `IFpcRole` (humans and the first person SCPs).
    pub fpc: bool,
    pub role: i8,
    pub position: Vec3,
}

/// What the session does for the tree.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// `RpcPlayTeamSpawn(team, position)`.
    PlayTeamSpawn { team: i32, position: Vec3 },
    /// `RpcMoveTree(position, rotation, randomSeed)`.
    MoveTree {
        position: Vec3,
        rotation: [f32; 4],
        seed: u8,
    },
    /// `RpcPlayDisappear()`.
    PlayDisappear,
    /// `RpcHideTree()`.
    HideTree,
    /// `Scp2536GiftController.ServerPrepareGifts`: wrap every box.
    PrepareGifts,
    /// `RpcSetGiftState(index, wrapped)`.
    GiftState { index: usize, wrapped: bool },
}

/// The controller's phase.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    /// `Timing.WaitForSeconds(60)` after the round start.
    Waiting(f64),
    /// The 10 s between two target searches.
    Searching(f64),
    /// `RpcPlayTeamSpawn`, then 3 s.
    Appearing(f64, ConnectionId),
    /// The tree stands at the spot until this time.
    Visible(f64),
    /// `RpcPlayDisappear`, then 1.3 s.
    Vanishing(f64),
    /// 60 s between appearances.
    Resting(f64),
}

/// The server-side tree (`Scp2536Controller`'s coroutine, gift boxes and gift state).
#[derive(Clone, Debug)]
pub struct Tree {
    pub net_id: u32,
    controller_component: u8,
    gift_component: u8,
    /// `_hidden`: true until the first appearance and after every hide.
    pub hidden: bool,
    /// The players already served since the last `_ignoredPlayers.Clear()`.
    served: HashSet<u32>,
    /// `_manifestationTracker`: SCPs are guaranteed on every fifth manifestation.
    manifestations: i32,
    pub phase: Phase,
    /// `GiftBoxes[i].CanBeOpen`.
    open: Vec<bool>,
}

impl Tree {
    /// Spawns the tree object (hidden at the origin).
    pub fn spawn(
        template: &ObjectTemplate,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Option<Self> {
        let controller_component = template.behaviour_index(CONTROLLER)? as u8;
        let gift_component = template.behaviour_index(GIFTS)? as u8;
        let boxes = Self::box_count(template).max(1);
        let mut object = instantiate(template);
        object.position = [0.0; 3];
        let net_id = world.spawn(server, object, None, now);
        Some(Self {
            net_id,
            controller_component,
            gift_component,
            hidden: true,
            served: HashSet::new(),
            manifestations: 1,
            phase: Phase::Waiting(now + INITIAL_DELAY),
            open: vec![false; boxes],
        })
    }

    /// `Scp2536GiftController.GiftBoxes.Length`: the prefab's gift-holder colliders.
    pub fn box_count(template: &ObjectTemplate) -> usize {
        template
            .colliders
            .iter()
            .filter(|c| c.target.as_ref().is_some_and(|t| t.script == GIFTS))
            .count()
    }

    pub fn controller_component(&self) -> u8 {
        self.controller_component
    }

    pub fn gift_component(&self) -> u8 {
        self.gift_component
    }

    pub fn box_states(&self) -> &[bool] {
        &self.open
    }

    /// `Scp2536Controller.PrevalidateTarget`: the flamingo roles never get gifts.
    pub fn targetable(role_id: i8) -> bool {
        !is_flamingo(role_id)
    }

    /// `CanFindPosition`: the closest `Scp2536Spawnpoint` between the two squared distances.
    pub fn closest_spot(
        position: Vec3,
        spots: &[TreeSpot],
        min_distance_sqr: f32,
        max_distance_sqr: f32,
        mut blocked: impl FnMut(&TreeSpot) -> bool,
    ) -> Option<TreeSpot> {
        let mut best: Option<(f32, TreeSpot)> = None;
        for spot in spots {
            if blocked(spot) {
                continue;
            }
            let distance = sqr_distance(position, spot.position);
            if distance > max_distance_sqr || distance < min_distance_sqr {
                continue;
            }
            if best.is_none_or(|(b, _)| distance < b) {
                best = Some((distance, *spot));
            }
        }
        best.map(|(_, spot)| spot)
    }

    /// `Scp2536Controller.ServerFindTarget`: the team order is `AllHubs` order, the pick is
    /// one of the teams at random, or the SCPs when they are guaranteed.
    pub fn find_target(
        &self,
        candidates: &[Candidate],
        spots: &[TreeSpot],
        min_distance_sqr: f32,
        max_distance_sqr: f32,
        mut blocked: impl FnMut(&TreeSpot) -> bool,
        rng: &mut impl Rng,
    ) -> Option<(ConnectionId, i32)> {
        let guaranteed =
            self.manifestations > 0 && self.manifestations % SCP_GUARANTEE_FREQUENCY == 0;
        let mut teams: Vec<i32> = Vec::new();
        for c in candidates {
            if !Self::targetable(c.role) {
                continue;
            }
            let whitelisted = matches!(
                c.team,
                t if t == crate::roles::team::CLASS_D as i32
                    || t == crate::roles::team::SCIENTISTS as i32
                    || t == crate::roles::team::FOUNDATION_FORCES as i32
                    || t == crate::roles::team::CHAOS_INSURGENCY as i32
            );
            if !teams.contains(&c.team) && ((guaranteed && c.team == 0) || whitelisted) {
                teams.push(c.team);
            }
        }
        if teams.is_empty() {
            return None;
        }
        let team = if guaranteed {
            crate::roles::team::SCPS as i32
        } else {
            let index = rng.gen_range(0..teams.len());
            teams
                .get(index)
                .copied()
                .unwrap_or(crate::roles::team::CLASS_D as i32)
        };
        let eligible: Vec<&Candidate> = candidates
            .iter()
            .filter(|c| {
                c.team == team
                    && Self::targetable(c.role)
                    && !self.served.contains(&c.net_id)
                    && c.fpc
                    && c.role != role::SCP_049_2
            })
            .collect();
        let mut candidates_with_spots: Vec<(&Candidate, TreeSpot)> = Vec::new();
        for c in &eligible {
            if let Some(spot) = Self::closest_spot(
                c.position,
                spots,
                min_distance_sqr,
                max_distance_sqr,
                &mut blocked,
            ) {
                candidates_with_spots.push((c, spot));
            }
        }
        if candidates_with_spots.is_empty() {
            return None;
        }
        let index = rng.gen_range(0..candidates_with_spots.len());
        let (chosen, _) = candidates_with_spots[index];
        Some((chosen.conn, team))
    }

    /// `ServerFindTarget` plus the `RpcPlayTeamSpawn` it sends (`UsingLoop` body).
    #[allow(clippy::too_many_arguments)]
    fn search(
        &mut self,
        candidates: &[Candidate],
        spots: &[TreeSpot],
        min_distance_sqr: f32,
        max_distance_sqr: f32,
        blocked: &mut impl FnMut(&TreeSpot) -> bool,
        now: f64,
        rng: &mut impl Rng,
    ) -> Vec<Action> {
        let mut out = Vec::new();
        match self.find_target(
            candidates,
            spots,
            min_distance_sqr,
            max_distance_sqr,
            &mut *blocked,
            rng,
        ) {
            Some((conn, team)) => {
                if let Some(candidate) = candidates.iter().find(|c| c.conn == conn) {
                    let spot = Self::closest_spot(
                        candidate.position,
                        spots,
                        min_distance_sqr,
                        max_distance_sqr,
                        &mut *blocked,
                    );
                    out.push(Action::PlayTeamSpawn {
                        team,
                        position: spot.map_or(candidate.position, |s| s.position),
                    });
                    self.served.insert(candidate.net_id);
                }
                self.manifestations += 1;
                self.phase = Phase::Appearing(now + APPEAR_DELAY, conn);
            }
            None => {
                // `_ignoredPlayers.Clear()` when nobody is left.
                self.served.clear();
                self.phase = Phase::Searching(now + RETRY_TIME);
            }
        }
        out
    }

    pub(crate) fn admin_move(&mut self, position: Vec3, now: f64) -> [Action; 2] {
        self.hidden = false;
        self.open.fill(true);
        if !matches!(self.phase, Phase::Visible(_)) {
            self.phase = Phase::Visible(now + APPEARANCE_LIFETIME);
        }
        [
            Action::MoveTree {
                position,
                rotation: [0.0, 0.0, 0.0, 1.0],
                seed: 0,
            },
            Action::PrepareGifts,
        ]
    }

    /// `TeleportingLogicCoroutine` for this frame.
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        round_started: bool,
        candidates: &[Candidate],
        spots: &[TreeSpot],
        min_distance_sqr: f32,
        max_distance_sqr: f32,
        mut blocked: impl FnMut(&TreeSpot) -> bool,
        now: f64,
        rng: &mut impl Rng,
    ) -> Vec<Action> {
        let mut out = Vec::new();
        match self.phase {
            // `WaitForSeconds(60)` then the loop's `WaitForSeconds(10)` before the first search.
            Phase::Waiting(deadline) => {
                if round_started && now >= deadline {
                    self.phase = Phase::Searching(now);
                }
                if self.phase == Phase::Waiting(deadline) {
                    return out;
                }
                out.extend(self.search(
                    candidates,
                    spots,
                    min_distance_sqr,
                    max_distance_sqr,
                    &mut blocked,
                    now,
                    rng,
                ));
            }
            Phase::Searching(deadline) => {
                if now < deadline {
                    return out;
                }
                out.extend(self.search(
                    candidates,
                    spots,
                    min_distance_sqr,
                    max_distance_sqr,
                    &mut blocked,
                    now,
                    rng,
                ));
            }
            Phase::Appearing(deadline, target) => {
                if now < deadline {
                    return out;
                }
                let spot = candidates.iter().find(|c| c.conn == target).and_then(|c| {
                    Self::closest_spot(
                        c.position,
                        spots,
                        min_distance_sqr,
                        max_distance_sqr,
                        &mut blocked,
                    )
                });
                let Some(spot) = spot else {
                    self.phase = Phase::Searching(now + RETRY_TIME);
                    return out;
                };
                self.open.iter_mut().for_each(|b| *b = true);
                out.push(Action::PrepareGifts);
                out.push(Action::MoveTree {
                    position: spot.position,
                    rotation: spot.rotation,
                    seed: rng.r#gen::<u8>(),
                });
                self.hidden = false;
                self.phase = Phase::Visible(now + APPEARANCE_LIFETIME);
            }
            Phase::Visible(deadline) => {
                if now >= deadline {
                    out.push(Action::PlayDisappear);
                    self.phase = Phase::Vanishing(now + DISAPPEAR_DELAY);
                }
            }
            Phase::Vanishing(deadline) => {
                if now >= deadline {
                    out.push(Action::HideTree);
                    self.hidden = true;
                    self.phase = Phase::Resting(now + TIME_BETWEEN_APPEARANCES);
                }
            }
            Phase::Resting(deadline) => {
                if now >= deadline {
                    self.phase = Phase::Searching(now);
                }
            }
        }
        out
    }

    /// `Scp2536GiftController.ServerInteract`: the box index a player may open now, if any.
    #[allow(clippy::too_many_arguments)]
    pub fn interact(
        &mut self,
        conn: ConnectionId,
        collider: u8,
        role_id: i8,
        item_count: usize,
        scp_already_served: bool,
        now: f64,
        cooldowns: &mut HashMap<ConnectionId, f64>,
    ) -> Option<usize> {
        if self.hidden || !Self::targetable(role_id) {
            return None;
        }
        let scp = is_scp(role_id);
        if (!is_human(role_id) && !scp) || (scp && scp_already_served) {
            return None;
        }
        let index = (collider as usize) % self.open.len().max(1);
        if !*self.open.get(index)? {
            return None;
        }
        if item_count >= MAX_ITEMS {
            return None;
        }
        if cooldowns
            .get(&conn)
            .is_some_and(|last| now - last < INTERACTION_COOLDOWN)
        {
            return None;
        }
        cooldowns.insert(conn, now);
        self.open[index] = false;
        Some(index)
    }
}

/// The `RpcSetGiftState(index, wrapped)` call of the gift component.
pub fn gift_state_call(tree: &Tree, index: usize, wrapped: bool) -> RemoteCall {
    let mut w = NetworkWriter::new();
    w.write_i32(index as i32).write_bool(wrapped);
    RemoteCall {
        net_id: tree.net_id,
        component_index: tree.gift_component(),
        function_hash: function_hash(RPC_SET_GIFT_STATE),
        payload: w.into_bytes(),
    }
}

/// The controller RPC of an `Action` (the session writes and broadcasts it).
pub fn controller_call(tree: &Tree, signature: &str, payload: Vec<u8>) -> RemoteCall {
    RemoteCall {
        net_id: tree.net_id,
        component_index: tree.controller_component(),
        function_hash: function_hash(signature),
        payload,
    }
}

/// `RpcMoveTree`'s payload: `Vector3`, `Quaternion`, `byte`.
pub fn move_tree_payload(position: Vec3, rotation: [f32; 4], seed: u8) -> Vec<u8> {
    let mut w = NetworkWriter::new();
    w.write_vector3(position);
    // Unity quaternions serialize the same four floats as Mirror's WriteQuaternion.
    for c in rotation {
        w.write_f32(c);
    }
    w.write_u8(seed);
    w.into_bytes()
}

/// `RpcPlayTeamSpawn`'s payload: the `Team` byte and the `Vector3`.
pub fn play_team_spawn_payload(team: i32, position: Vec3) -> Vec<u8> {
    let mut w = NetworkWriter::new();
    w.write_u8(team as u8);
    w.write_vector3(position);
    w.into_bytes()
}

/// The tree's SyncVar-free state: nothing to apply on `Action::MoveTree` beyond the pose.
pub fn apply_tree_pose(world: &mut World, net_id: u32, position: Vec3, rotation: [f32; 4]) {
    if let Some(object) = world.get_mut(net_id) {
        object.position = position;
        object.rotation = rotation;
    }
}

/// Places the tree at its new pose before the `RpcMoveTree` goes out.
pub fn apply_tree_pose_for(action: &Action, world: &mut World, net_id: u32) {
    if let Action::MoveTree {
        position, rotation, ..
    } = action
    {
        apply_tree_pose(world, net_id, *position, *rotation);
    }
}

/// `Scp2536GiftController.ServerGrantRandomGift` with `NonStandardWeapons.CanOverrideGift`:
/// the chosen index, replaced by `NonStandardWeapons` 15% of the time for a weapon tier.
pub fn choose_gift_with_override(
    gifts: &[GiftDef],
    scp: bool,
    round_length: f64,
    allowed: impl FnMut(&GiftDef) -> bool,
    rng: &mut impl Rng,
) -> usize {
    let index = choose_gift(gifts, scp, round_length, allowed);
    if can_override_gift(gifts[index].kind, rng)
        && let Some(non_standard) = gifts
            .iter()
            .position(|g| matches!(g.kind, GiftKind::NonStandard))
    {
        return non_standard;
    }
    index
}

/// The gift system's round-scoped state (`Scp2536AnomalousGiftBase.GlobalObtainedBy`,
/// `LastStand._hasBeenGranted`, the interaction cooldowns, `TapeGift`).
#[derive(Clone, Debug, Default)]
pub struct Gifts {
    /// `GlobalObtainedBy`: net ids of the SCPs that already got an anomalous gift.
    pub anomalous_served: HashSet<u32>,
    /// `LastStand._hasBeenGranted`.
    pub last_stand_granted: bool,
    /// `Scp2536GiftController._cooldowns`.
    pub cooldowns: HashMap<ConnectionId, f64>,
    /// `TapeGift._spawnChances` and `_canSpawn`.
    pub tape_chances: f32,
    pub tape_can_spawn: bool,
    /// `LastGiven.Elapsed` (seconds since the tape gift).
    pub last_tape: Option<f64>,
    /// `Scp1576._hasBeenGranted`.
    pub scp1576_granted: bool,
}

impl Gifts {
    /// `Reset` of every gift at a new round; `TapeGift` keeps its chances.
    pub fn new_round(&mut self) {
        self.anomalous_served.clear();
        self.last_stand_granted = false;
        self.cooldowns.clear();
        self.scp1576_granted = false;
    }

    /// `TapeGift.Init`'s `SeedSynchronizer.OnGenerationFinished` handler.
    pub fn roll_tape(&mut self, seed: i32) {
        let mut rng = sl_mapgen::DotNetRandom::new(seed);
        let roll = rng.next_double() * 100.0;
        self.tape_can_spawn = f64::from(self.tape_chances) >= roll;
        if !self.tape_can_spawn {
            self.tape_chances += 20.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(now: f64) -> Tree {
        Tree {
            net_id: 1,
            controller_component: 0,
            gift_component: 1,
            hidden: true,
            served: HashSet::new(),
            manifestations: 1,
            phase: Phase::Waiting(now + INITIAL_DELAY),
            open: vec![true; 5],
        }
    }

    fn candidate(conn: ConnectionId, team: i32, role_id: i8) -> Candidate {
        Candidate {
            conn,
            net_id: conn as u32 + 100,
            team,
            fpc: true,
            role: role_id,
            position: [0.0, 0.0, 0.0],
        }
    }

    fn spots() -> [TreeSpot; 1] {
        [TreeSpot {
            position: [3.0, 0.0, 4.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            room: 0,
        }]
    }

    #[test]
    fn admin_move_shows_tree_and_prepares_gifts() {
        let mut tree = Tree {
            net_id: 1,
            controller_component: 0,
            gift_component: 1,
            hidden: true,
            served: HashSet::new(),
            manifestations: 1,
            phase: Phase::Waiting(60.0),
            open: vec![false; 3],
        };
        let actions = tree.admin_move([1.0, 2.0, 3.0], 10.0);
        assert!(
            matches!(actions, [Action::MoveTree { position, seed: 0, .. }, Action::PrepareGifts] if position == [1.0, 2.0, 3.0])
        );
        assert!(!tree.hidden);
        assert!(tree.box_states().iter().all(|&open| open));
        assert_eq!(tree.phase, Phase::Visible(10.0 + APPEARANCE_LIFETIME));
    }

    #[test]
    fn gift_table_is_urgency_ordered() {
        let gifts = gift_table();
        assert_eq!(gifts.len(), 25);
        for pair in gifts.windows(2) {
            assert!(pair[0].urgency <= pair[1].urgency, "{pair:?}");
        }
        // Zero first (Tape), Six last (SpeedBoost).
        assert_eq!(gifts[0].kind, GiftKind::Special(SpecialGift::Tape));
        assert_eq!(gifts[24].kind, GiftKind::Special(SpecialGift::SpeedBoost));
        // Naughty and NonStandardWeapons never come from the roll.
        assert!(gifts.iter().filter(|g| g.ignored_by_randomness).count() == 2);
    }

    #[test]
    fn weighted_roll_follows_the_weights() {
        let rewards = [(1, 90.0), (2, 10.0)];
        let mut rng = rand::thread_rng();
        let ones = (0..4000)
            .filter(|_| roll_reward(&rewards, &mut rng) == 1)
            .count();
        assert!((3200..3900).contains(&ones), "{ones}");
    }

    #[test]
    fn choose_gift_honours_urgency_time_windows_and_the_scp_rule() {
        let gifts = gift_table();
        // At 100 s only the untimed human gifts are open; the Tape is first.
        let index = choose_gift(&gifts, false, 100.0, |_| true);
        assert_eq!(gifts[index].kind, GiftKind::Special(SpecialGift::Tape));
        // An SCP never gets a human gift: the lowest-urgency anomalous gift wins.
        let index = choose_gift(&gifts, true, 100.0, |_| true);
        assert!(gifts[index].anomalous);
        assert_eq!(
            gifts[index].kind,
            GiftKind::Special(SpecialGift::TargetFinder)
        );
        // Refusing everything falls back to Naughty.
        let index = choose_gift(&gifts, false, 100.0, |_| false);
        assert_eq!(gifts[index].kind, GiftKind::Special(SpecialGift::Naughty));
    }

    #[test]
    fn weapon_tiers_open_at_their_round_lengths() {
        let gifts = gift_table();
        let tier = |rewards: &'static [(i32, f32)]| {
            gifts
                .iter()
                .find(|g| {
                    g.kind
                        == GiftKind::Item {
                            rewards,
                            ammo: true,
                        }
                })
                .copied()
        };
        assert!(tier(TIER_ONE).is_some_and(|g| !g.available(100.0) && g.available(150.0)));
        assert!(tier(TIER_TWO).is_some_and(|g| !g.available(150.0) && g.available(300.0)));
        assert!(tier(TIER_THREE).is_some_and(|g| !g.available(300.0) && g.available(400.0)));
        // `TierFourWeapons.SecondsUntilUnavailable` is 0, so `IsAvailable` never holds: the
        // tier is never offered (kept as in 14.2.9, not "fixed").
        assert!(tier(TIER_FOUR).is_some_and(|g| !g.available(400.0) && !g.available(700.0)));
    }

    #[test]
    fn keycard_upgrades_follow_the_hierarchy() {
        let mut rng = rand::thread_rng();
        assert_eq!(
            upgrade_keycard(item::KEYCARD_SCIENTIST, &mut rng),
            item::KEYCARD_RESEARCH_COORDINATOR
        );
        assert_eq!(
            upgrade_keycard(item::KEYCARD_MTF_OPERATIVE, &mut rng),
            item::KEYCARD_MTF_CAPTAIN
        );
        assert_eq!(
            upgrade_keycard(item::KEYCARD_O5, &mut rng),
            item::KEYCARD_CHAOS_INSURGENCY
        );
        for _ in 0..50 {
            let upgraded = upgrade_keycard(item::KEYCARD_JANITOR, &mut rng);
            assert!(
                upgraded == item::KEYCARD_ZONE_MANAGER || upgraded == item::KEYCARD_SCIENTIST,
                "{upgraded}"
            );
        }
    }

    #[test]
    fn appearance_cycle_sounds_then_moves_then_hides() {
        let mut tree = tree(0.0);
        let mut rng = rand::thread_rng();
        let candidates = [candidate(
            1,
            crate::roles::team::FOUNDATION_FORCES as i32,
            role::NTF_PRIVATE,
        )];
        let spots = spots();
        // Before the 60 s nothing happens.
        assert!(
            tree.update(
                true,
                &candidates,
                &spots,
                DEFAULT_MIN_DISTANCE_SQR,
                DEFAULT_MAX_DISTANCE_SQR,
                |_| false,
                30.0,
                &mut rng
            )
            .is_empty()
        );
        // The 61 s search plays the team sound.
        let actions = tree.update(
            true,
            &candidates,
            &spots,
            DEFAULT_MIN_DISTANCE_SQR,
            DEFAULT_MAX_DISTANCE_SQR,
            |_| false,
            61.0,
            &mut rng,
        );
        assert!(
            actions
                .iter()
                .any(|a| matches!(a, Action::PlayTeamSpawn { .. }))
        );
        // 3 s later it moves and wraps the gifts.
        let actions = tree.update(
            true,
            &candidates,
            &spots,
            DEFAULT_MIN_DISTANCE_SQR,
            DEFAULT_MAX_DISTANCE_SQR,
            |_| false,
            64.1,
            &mut rng,
        );
        assert!(actions.iter().any(|a| matches!(a, Action::PrepareGifts)));
        assert!(actions.iter().any(|a| matches!(a, Action::MoveTree { .. })));
        assert!(!tree.hidden);
        assert!(tree.box_states().iter().all(|b| *b));
        // 20 s of visibility, then the disappear and the hide.
        let actions = tree.update(
            true,
            &candidates,
            &spots,
            DEFAULT_MIN_DISTANCE_SQR,
            DEFAULT_MAX_DISTANCE_SQR,
            |_| false,
            84.2,
            &mut rng,
        );
        assert!(actions.iter().any(|a| matches!(a, Action::PlayDisappear)));
        let actions = tree.update(
            true,
            &candidates,
            &spots,
            DEFAULT_MIN_DISTANCE_SQR,
            DEFAULT_MAX_DISTANCE_SQR,
            |_| false,
            85.6,
            &mut rng,
        );
        assert!(actions.iter().any(|a| matches!(a, Action::HideTree)));
        assert!(tree.hidden);
    }

    #[test]
    fn every_fifth_manifestation_serves_an_scp() {
        let mut tree = tree(0.0);
        tree.manifestations = 5;
        let mut rng = rand::thread_rng();
        // A human and an SCP in range; the SCP must be chosen.
        let candidates = [
            candidate(1, crate::roles::team::CLASS_D as i32, role::CLASS_D),
            candidate(2, crate::roles::team::SCPS as i32, role::SCP_173),
        ];
        let target = tree.find_target(
            &candidates,
            &spots(),
            DEFAULT_MIN_DISTANCE_SQR,
            DEFAULT_MAX_DISTANCE_SQR,
            |_| false,
            &mut rng,
        );
        assert_eq!(target.map(|(c, _)| c), Some(2));
    }

    #[test]
    fn gift_interaction_respects_the_cooldown_and_the_box() {
        let mut tree = tree(0.0);
        tree.hidden = false;
        let mut cooldowns = HashMap::new();
        let index = tree.interact(1, 0, role::CLASS_D, 0, false, 10.0, &mut cooldowns);
        assert_eq!(index, Some(0));
        assert!(!tree.open[0]);
        // Within the cooldown: refused, and the same box is empty anyway.
        assert_eq!(
            tree.interact(1, 1, role::CLASS_D, 0, false, 10.5, &mut cooldowns),
            None
        );
        // After it, another box opens.
        assert_eq!(
            tree.interact(1, 1, role::CLASS_D, 0, false, 10.8, &mut cooldowns),
            Some(1)
        );
        // A full inventory refuses.
        assert_eq!(
            tree.interact(1, 2, role::CLASS_D, MAX_ITEMS, false, 20.0, &mut cooldowns),
            None
        );
        // An SCP that already got an anomalous gift is refused.
        assert_eq!(
            tree.interact(1, 2, role::SCP_173, 0, true, 20.0, &mut cooldowns),
            None
        );
        // A flamingo is never served.
        assert_eq!(
            tree.interact(1, 2, role::FLAMINGO, 0, false, 20.0, &mut cooldowns),
            None
        );
    }

    #[test]
    fn closest_spot_skips_blocked_and_out_of_range_points() {
        let spots = [
            TreeSpot {
                position: [3.0, 0.0, 4.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                room: 0,
            },
            TreeSpot {
                position: [0.5, 0.0, 0.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                room: 1,
            },
            TreeSpot {
                position: [100.0, 0.0, 0.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                room: 2,
            },
        ];
        // 5 m away wins; the 0.5 m spot is inside the minimum distance, the 100 m one too far.
        let spot = Tree::closest_spot([0.0; 3], &spots, 2.0, 300.0, |_| false).unwrap();
        assert_eq!(spot.position, [3.0, 0.0, 4.0]);
        // Blocked: none left.
        assert!(Tree::closest_spot([0.0; 3], &spots, 2.0, 300.0, |_| true).is_none());
    }

    #[test]
    fn tape_gift_raises_its_chances_on_failure() {
        // `_spawnChances` starts at 30: a roll of 0..100 under it turns the gift on.
        let mut gifts = Gifts {
            tape_chances: 100.0,
            ..Gifts::default()
        };
        gifts.roll_tape(12345);
        assert!(gifts.tape_can_spawn);
        assert_eq!(gifts.tape_chances, 100.0);
        // No chance left: the flag stays off and the chances grow by 20 for the next round.
        let mut failing = Gifts::default();
        failing.roll_tape(12345);
        assert!(!failing.tape_can_spawn);
        assert!((failing.tape_chances - 20.0).abs() < 1e-6);
    }
}
