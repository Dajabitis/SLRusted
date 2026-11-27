//! `Locker`s: the lockers built into rooms and those the structure distributor places (gun
//! lockers, SCP pedestals, wall medkits, the experimental weapon locker...). Players open their
//! chambers with the chamber's permissions; the items inside stay locked until the chamber is
//! first opened, and some are only spawned then.

use std::collections::HashMap;

use mirror_proto::{NetworkWriter, RemoteCall, function_hash};
use sl_mapgen::data::LockerData;
use sl_mapgen::pickups::{LockerRef, SpawnedPickup};
use sl_net::MirrorServer;
use sl_net::server::RELIABLE;
use sl_net::world::World;
use sl_proto::ObjectTemplate;

use crate::doors::{Interactor, MAX_DISTANCE, PermissionFeedback, check_permissions};
use crate::geometry::{add, rotate};

const RPC_DENIED: &str = "System.Void MapGeneration.Distributors.Locker::RpcPlayDenied(System.Byte,Interactables.Interobjects.DoorUtils.DoorPermissionFlags)";
/// `Locker.DeniedCooldownDuration`.
const DENIED_COOLDOWN: f64 = 1.0;

/// What a chamber interaction did.
#[derive(Clone, Debug, PartialEq)]
pub enum LockerInteraction {
    /// Not a locker chamber the player can use now (too far, animating, no door).
    Ignored,
    Denied,
    Toggled {
        chamber: usize,
        open: bool,
        /// On the chamber's first opening (`OnFirstTimeOpen`): the pickups inside to unlock and
        /// the ones held back to spawn now.
        unlock: Vec<u32>,
        spawn: Vec<SpawnedPickup>,
    },
}

struct Chamber {
    permissions: u16,
    /// `AnimatorSet`: chambers without a door are open from the start and cannot be toggled.
    has_door: bool,
    animation_time: f64,
    open: bool,
    ever_opened: bool,
    /// `CanInteract`: the door animation ends.
    busy_until: f64,
    /// `Content`: pickups spawned in the chamber.
    content: Vec<u32>,
    /// `ToBeSpawned`: pickups spawned on the first opening.
    held_back: Vec<SpawnedPickup>,
}

struct Locker {
    /// The `Locker` component (the one with `OpenedChambers`).
    component: usize,
    opened_index: usize,
    /// `CheckTogglePerms` is always false: the Micro-HID pedestal never opens.
    toggleable: bool,
    chambers: Vec<Chamber>,
    /// Interactable colliders: (collider id = chamber index, world point).
    colliders: Vec<(u8, [f32; 3])>,
    denied_until: f64,
}

#[derive(Default)]
pub struct Lockers {
    lockers: HashMap<u32, Locker>,
    by_ref: HashMap<LockerRef, u32>,
    /// Micro-HID pedestals by the net id of the door that unlocks their Micro-HID.
    hid_doors: HashMap<u32, u32>,
}

impl Lockers {
    /// Registers a spawned locker. Chambers without a door count as opened.
    pub fn add(
        &mut self,
        net_id: u32,
        reference: LockerRef,
        data: &LockerData,
        t: &ObjectTemplate,
        world_position: [f32; 3],
        world_rotation: [f32; 4],
    ) -> bool {
        let Some((component, opened_index)) = t
            .behaviours
            .iter()
            .enumerate()
            .find_map(|(i, b)| b.sync_var_index("OpenedChambers").map(|v| (i, v)))
        else {
            return false;
        };
        let script = &t.behaviours[component].script;
        let colliders = t
            .colliders
            .iter()
            .filter(|c| c.target.as_ref().is_some_and(|tg| &tg.script == script))
            .map(|c| {
                (
                    c.collider_id,
                    add(world_position, rotate(world_rotation, c.point)),
                )
            })
            .collect();
        let chambers = data
            .chambers
            .iter()
            .map(|c| Chamber {
                permissions: c.required_permissions as u16,
                has_door: c.has_animator,
                animation_time: c.animation_time as f64,
                open: !c.has_animator,
                ever_opened: !c.has_animator,
                busy_until: 0.0,
                content: Vec::new(),
                held_back: Vec::new(),
            })
            .collect();
        self.lockers.insert(
            net_id,
            Locker {
                component,
                opened_index,
                toggleable: !data.is_micro_hid_pedestal(),
                chambers,
                colliders,
                denied_until: 0.0,
            },
        );
        self.by_ref.insert(reference, net_id);
        true
    }

    /// The net id of a spawned locker.
    pub fn net_id(&self, reference: LockerRef) -> Option<u32> {
        self.by_ref.get(&reference).copied()
    }

    pub fn len(&self) -> usize {
        self.lockers.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lockers.is_empty()
    }

    pub fn handles(&self, net_id: u32) -> bool {
        self.lockers.contains_key(&net_id)
    }

    /// A pickup spawned in a chamber (`Content`).
    pub fn add_content(&mut self, reference: LockerRef, chamber: usize, pickup: u32) {
        if let Some(c) = self.chamber_mut(reference, chamber) {
            c.content.push(pickup);
        }
    }

    /// Whether this is a `MicroHIDPedestal` (its chamber never toggles).
    pub fn is_micro_hid_pedestal(&self, reference: LockerRef) -> bool {
        self.by_ref
            .get(&reference)
            .and_then(|net_id| self.lockers.get(net_id))
            .is_some_and(|l| !l.toggleable)
    }

    /// A pickup held back until the chamber first opens (`SpawnOnFirstChamberOpening`).
    pub fn hold_back(&mut self, reference: LockerRef, chamber: usize, pickup: SpawnedPickup) {
        if let Some(c) = self.chamber_mut(reference, chamber) {
            c.held_back.push(pickup);
        }
    }

    /// `MicroHIDPedestal._hidDoor`: the door that unlocks this pedestal's Micro-HID.
    pub fn set_hid_door(&mut self, pedestal: u32, door: u32) {
        self.hid_doors.insert(door, pedestal);
    }

    /// `MicroHIDPedestal.UpdateLockStatus`: when a pedestal's door opens, its Micro-HID is
    /// unlocked (once). Returns the pickups to unlock.
    pub fn on_door_opened(&mut self, door: u32) -> Vec<u32> {
        let Some(pedestal) = self.hid_doors.remove(&door) else {
            return Vec::new();
        };
        self.lockers
            .get(&pedestal)
            .map(|l| l.chambers.iter().flat_map(|c| c.content.clone()).collect())
            .unwrap_or_default()
    }

    /// A collected or destroyed pickup leaves its chamber.
    pub fn forget_pickup(&mut self, pickup: u32) {
        for l in self.lockers.values_mut() {
            for c in &mut l.chambers {
                c.content.retain(|p| *p != pickup);
            }
        }
    }

    /// Removes `pickup` from its chamber and, if it was a `MicroHIDPedestal`, marks chamber 0
    /// opened (`OpenedChambers = 1`) on `world`.
    pub fn forget_pickup_in_world(&mut self, world: &mut World, pickup: u32) {
        for (&net_id, l) in &mut self.lockers {
            let mut removed = false;
            for c in &mut l.chambers {
                let before = c.content.len();
                c.content.retain(|p| *p != pickup);
                removed |= c.content.len() != before;
            }
            if removed && !l.toggleable {
                if let Some(c) = l.chambers.first_mut() {
                    c.open = true;
                    c.ever_opened = true;
                }
                if let Some(o) = world.get_mut(net_id) {
                    o.components[l.component]
                        .state_mut()
                        .sync_vars
                        .set(l.opened_index, 1u16.to_le_bytes().to_vec());
                }
            }
        }
    }

    fn chamber_mut(&mut self, reference: LockerRef, chamber: usize) -> Option<&mut Chamber> {
        let net_id = self.by_ref.get(&reference)?;
        self.lockers.get_mut(net_id)?.chambers.get_mut(chamber)
    }

    /// `Locker.ServerInteract` (`CmdServerInteract` with the chamber as the collider id), with
    /// the player's permissions from the held keycard.
    #[allow(clippy::too_many_arguments)]
    pub fn interact_with_feedback(
        &mut self,
        world: &mut World,
        server: &mut MirrorServer,
        net_id: u32,
        collider_id: u8,
        player: Interactor,
        now: f64,
    ) -> (LockerInteraction, Option<PermissionFeedback>) {
        let metadata = self.lockers.get(&net_id).and_then(|locker| {
            let chamber = locker.chambers.get(usize::from(collider_id))?;
            (locker.toggleable && !player.bypass && chamber.permissions != 0)
                .then_some((chamber.permissions, now >= locker.denied_until))
        });
        let result = self.interact(world, server, net_id, collider_id, player, now);
        let feedback = metadata.and_then(|(required, denial_ready)| {
            let success = match &result {
                LockerInteraction::Toggled { .. } => true,
                LockerInteraction::Denied if denial_ready => false,
                _ => return None,
            };
            Some(PermissionFeedback {
                required,
                success,
                requester: None,
            })
        });
        (result, feedback)
    }

    /// The interaction without the optional permission-provider feedback.
    pub fn interact(
        &mut self,
        world: &mut World,
        server: &mut MirrorServer,
        net_id: u32,
        collider_id: u8,
        player: Interactor,
        now: f64,
    ) -> LockerInteraction {
        let Some(l) = self.lockers.get_mut(&net_id) else {
            return LockerInteraction::Ignored;
        };
        // InteractableCollider + StandardDistanceVerification.
        let Some(&(_, point)) = l.colliders.iter().find(|(id, _)| *id == collider_id) else {
            return LockerInteraction::Ignored;
        };
        let distance = (0..3)
            .map(|k| (player.position[k] - point[k]).powi(2))
            .sum::<f32>()
            .sqrt();
        if !player.alive || distance > MAX_DISTANCE {
            return LockerInteraction::Ignored;
        }
        let index = collider_id as usize;
        // Chambers.TryGet + CanInteract.
        let Some(chamber) = l.chambers.get_mut(index) else {
            return LockerInteraction::Ignored;
        };
        if !chamber.has_door || now < chamber.busy_until {
            return LockerInteraction::Ignored;
        }
        // LockerChamber.CheckPermissions: every required permission (none needed if none set).
        let allowed =
            l.toggleable && check_permissions(chamber.permissions, true, player.permissions);
        if !allowed {
            if now >= l.denied_until {
                l.denied_until = now + DENIED_COOLDOWN;
                let mut w = NetworkWriter::new();
                w.write_u8(collider_id).write_u16(player.permissions);
                let call = RemoteCall {
                    net_id,
                    component_index: l.component as u8,
                    function_hash: function_hash(RPC_DENIED),
                    payload: w.into_bytes(),
                };
                world.send_rpc(server, call, true, RELIABLE, now);
            }
            return LockerInteraction::Denied;
        }
        // LockerChamber.SetDoor.
        chamber.open = !chamber.open;
        chamber.busy_until = now + chamber.animation_time;
        let (mut unlock, mut spawn) = (Vec::new(), Vec::new());
        if chamber.open && !chamber.ever_opened {
            chamber.ever_opened = true;
            unlock = chamber.content.clone();
            spawn = std::mem::take(&mut chamber.held_back);
        }
        let open = chamber.open;
        // RefreshOpenedSyncvar: a bit per open chamber.
        let opened = l
            .chambers
            .iter()
            .enumerate()
            .filter(|(_, c)| c.open)
            .fold(0u16, |m, (i, _)| m | (1 << i));
        if let Some(o) = world.get_mut(net_id) {
            o.components[l.component]
                .state_mut()
                .sync_vars
                .set(l.opened_index, opened.to_le_bytes().to_vec());
        }
        LockerInteraction::Toggled {
            chamber: index,
            open,
            unlock,
            spawn,
        }
    }

    /// Every locker's net id.
    pub fn ids(&self) -> Vec<u32> {
        let mut ids: Vec<u32> = self.lockers.keys().copied().collect();
        ids.sort_unstable();
        ids
    }

    /// A locker's chambers: (required permissions, has a door, pickups inside).
    pub fn chambers(&self, net_id: u32) -> Vec<(u16, bool, Vec<u32>)> {
        self.lockers.get(&net_id).map_or_else(Vec::new, |l| {
            l.chambers
                .iter()
                .map(|c| (c.permissions, c.has_door, c.content.clone()))
                .collect()
        })
    }

    /// Where a chamber's interactable collider is.
    pub fn chamber_point(&self, net_id: u32, chamber: u8) -> Option<[f32; 3]> {
        let l = self.lockers.get(&net_id)?;
        l.colliders
            .iter()
            .find(|(id, _)| *id == chamber)
            .map(|(_, p)| *p)
    }

    /// `OpenedChambers` of a locker.
    pub fn opened(&self, world: &World, net_id: u32) -> Option<u16> {
        let l = self.lockers.get(&net_id)?;
        let bytes = world.get(net_id)?.components[l.component]
            .state()
            .sync_vars
            .get(l.opened_index)
            .to_vec();
        Some(u16::from_le_bytes([bytes[0], bytes[1]]))
    }
}
