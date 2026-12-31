//! A schematic that does something after it spawned: its hierarchy, animations, triggers and
//! block actions. Schematics without any of these are only placed.

mod actions;
mod animator;
pub(crate) mod culling;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};

use super::User;
use super::gameplay::reaches;
use super::live::Pose;
use crate::files::actions::Event;
use crate::files::schematic::{Access, Visit, block};
use crate::math::Vec3;
use crate::math::transform::Transform;
use crate::object::placed::PlacedKind;
use crate::object::{Content, Placement, SMOOTHING};
use actions::Run;
use animator::Animator;
use culling::{View, Zone, can_be_culled};

/// Unity's `Time.maximumDeltaTime`: how far one tick can advance an animation.
const MAX_STEP: f64 = 1.0 / 3.0;
/// Action lists of one schematic running at a time; a trigger starts one every tick.
const MAX_RUNS: usize = 256;

/// Something an action does to a door, whatever its state was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DoorChange {
    Open(bool),
    Locked(bool),
    /// `DoorPermissionFlags`.
    Permissions(u16),
    RequireAll(bool),
}

#[derive(Debug)]
struct Node {
    name: String,
    block_type: i32,
    parent: usize,
    children: Vec<usize>,
    /// The local pose.
    position: Vec3,
    rotation: [f32; 4],
    scale: Vec3,
    world: Transform,
    /// `GameObject.activeSelf`.
    active: bool,
    gone: bool,
    content: Option<Content>,
    smoothing: u8,
    is_static: bool,
    /// Its place among the placements of the map object.
    part: Option<usize>,
    events: Vec<Event>,
    access: Access,
    /// The `CullingZone` and the `CullingParent` that what is below it belongs to.
    zone: Option<usize>,
    culling_parent: Option<usize>,
    /// Spawned as a child of its parent's toy, which shears it.
    rides: bool,
}

#[derive(Debug)]
struct Trigger {
    node: usize,
    /// `PrimitiveType`.
    shape: i32,
    /// `TriggerTargetType`.
    target: i32,
    inside: HashSet<User>,
}

#[derive(Debug, Default)]
pub struct Scene {
    /// The first is the schematic itself; parents come before their children.
    nodes: Vec<Node>,
    by_id: HashMap<i64, usize>,
    animators: Vec<Animator>,
    triggers: Vec<Trigger>,
    zones: Vec<Zone>,
    runs: Vec<Run>,
    seen: Option<f64>,
    /// Nodes with a new pose or content since the last [`Scene::tick`].
    changed: HashSet<usize>,
    /// Remote Admin commands and who caused them.
    pub commands: Vec<(String, Option<User>)>,
    /// By place among the placements.
    pub doors: Vec<(usize, DoorChange)>,
    pub removed: Vec<usize>,
    pub messages: Vec<String>,
    /// Who gets (or loses) a hidden block, by place among the placements.
    pub sights: Vec<(usize, User, bool)>,
    /// `Clutter` that is not there this time, with everything below it.
    pub absent: HashSet<i64>,
}

impl Scene {
    pub fn new(root: Transform) -> Self {
        let mut scene = Self::default();
        scene.nodes.push(Node {
            name: String::new(),
            block_type: block::EMPTY,
            parent: 0,
            children: Vec::new(),
            position: root.position,
            rotation: root.rotation,
            scale: [1.0; 3],
            world: root,
            active: true,
            gone: false,
            content: None,
            smoothing: 0,
            is_static: false,
            part: None,
            events: Vec::new(),
            access: Access::default(),
            zone: None,
            culling_parent: None,
            rides: false,
        });
        scene
    }

    /// Adds a block, which is spawned unless something else takes its place.
    pub fn add(&mut self, visit: &Visit, spawned: bool, actions: bool) {
        let index = self.nodes.len();
        // The schematic's own id is not among the blocks.
        let parent = self.by_id.get(&visit.parent).copied().unwrap_or(0);
        self.by_id.insert(visit.id, index);
        self.nodes[parent].children.push(index);
        let placement = visit.placement.as_ref();
        self.nodes.push(Node {
            name: visit.name.to_owned(),
            block_type: visit.block_type,
            parent,
            children: Vec::new(),
            position: visit.position,
            rotation: visit.rotation,
            scale: visit.scale,
            world: self.nodes[parent].world.turned_child(
                visit.position,
                visit.rotation,
                visit.scale,
            ),
            active: true,
            gone: false,
            content: placement.map(|p| p.content.clone()),
            smoothing: placement.map_or(SMOOTHING, |p| p.smoothing),
            is_static: placement.is_some_and(|p| p.is_static),
            part: (spawned && placement.is_some()).then_some(0),
            events: if actions { visit.events() } else { Vec::new() },
            access: visit.access(),
            zone: self.nodes[parent].zone,
            culling_parent: self.nodes[parent].culling_parent,
            rides: false,
        });
        if let Some(spec) = visit.zone() {
            self.nodes[index].zone = Some(self.add_zone(index, spec));
        } else if self.is_hidden(index)
            && let Some(zone) = self.nodes[index].zone
        {
            self.add_to_zone(zone, index);
        }
        if visit.block_type == block::CULLING_PARENT {
            self.nodes[index].culling_parent = Some(index);
        }
        if let Some(controller) = visit.animator {
            self.animators
                .push(Animator::new(index, controller.clone()));
        }
        if let Some((shape, target)) = visit.trigger() {
            self.triggers.push(Trigger {
                node: index,
                shape,
                target,
                inside: HashSet::new(),
            });
        }
    }

    /// Call when every block is added: animations take their first pose.
    pub fn start(&mut self) {
        for animator in 0..self.animators.len() {
            // Clients never look at a static toy's position again, so nothing animated is one.
            for node in self.family(self.animators[animator].node()) {
                let node = &mut self.nodes[node];
                if std::mem::take(&mut node.is_static) {
                    node.smoothing = SMOOTHING;
                }
            }
            self.bind(animator);
        }
        self.connect_zones();
        self.settle();
        self.changed.clear();
    }

    /// Whether only those in its zone have it.
    fn is_hidden(&self, index: usize) -> bool {
        let node = &self.nodes[index];
        node.zone.is_some()
            && node.part.is_some()
            && node.content.as_ref().is_some_and(can_be_culled)
    }

    /// The placements as they are now, numbered from `first`.
    pub fn placements(&mut self, first: usize) -> Vec<Placement> {
        self.find_riders();
        let mut out = Vec::new();
        for index in 0..self.nodes.len() {
            let placement = self.placement(index);
            self.nodes[index].part = placement.map(|placement| {
                out.push(placement);
                first + out.len() - 1
            });
        }
        self.changed.clear();
        out
    }

    /// Finds the primitives that need their parents, and gives parents without a toy an
    /// invisible one.
    fn find_riders(&mut self) {
        for node in &mut self.nodes {
            node.rides = false;
        }
        for index in 1..self.nodes.len() {
            if !self.is_primitive(index) || self.nodes[index].world.shear().is_none() {
                continue;
            }
            // Up to the first parent that keeps its shape by itself.
            let mut riders = vec![index];
            let mut parent = self.nodes[index].parent;
            let holds = loop {
                let node = &self.nodes[parent];
                let free = node.content.is_none() && !node.gone;
                if node.zone.is_some() || !(free || self.is_primitive(parent)) {
                    break false;
                }
                if node.rides || node.world.shear().is_none() {
                    break true;
                }
                if parent == 0 {
                    break false;
                }
                riders.push(parent);
                parent = node.parent;
            };
            // Without it the primitive is as close as a rotation and scale get.
            if !holds {
                continue;
            }
            for rider in riders {
                self.nodes[rider].rides = true;
                let parent = self.nodes[rider].parent;
                let node = &mut self.nodes[parent];
                if node.content.is_none() {
                    node.content = Some(Content::Toy(PlacedKind::Primitive {
                        shape: 0,
                        color: [0.0; 4],
                        flags: 0,
                    }));
                    node.part = Some(0);
                }
            }
        }
    }

    /// Whether it is a primitive that everyone has.
    fn is_primitive(&self, index: usize) -> bool {
        let node = &self.nodes[index];
        node.part.is_some()
            && !node.gone
            && node.zone.is_none()
            && matches!(
                node.content,
                Some(Content::Toy(PlacedKind::Primitive { .. }))
            )
    }

    /// Moves the whole schematic.
    pub fn place(&mut self, root: Transform) {
        self.nodes[0].world = root;
        self.changed.insert(0);
        self.settle();
    }

    /// A node and everything below it, parents first.
    fn family(&self, node: usize) -> Vec<usize> {
        let mut found = vec![node];
        let mut next = 0;
        while let Some(&node) = found.get(next) {
            found.extend(&self.nodes[node].children);
            next += 1;
        }
        found
    }

    /// Recomputes the world pose of what changed and everything below it.
    fn settle(&mut self) {
        let mut open: Vec<_> = self.changed.iter().copied().collect();
        // An ancestor has a lower number, so it is done before its descendants.
        open.sort_unstable();
        let mut done = HashSet::new();
        for node in open {
            if done.contains(&node) {
                continue;
            }
            for index in self.family(node) {
                done.insert(index);
                if index > 0 {
                    let node = &self.nodes[index];
                    let parent = &self.nodes[node.parent].world;
                    self.nodes[index].world =
                        parent.turned_child(node.position, node.rotation, node.scale);
                }
            }
        }
        self.changed = done;
    }

    fn is_active(&self, mut node: usize) -> bool {
        while node > 0 {
            if !self.nodes[node].active {
                return false;
            }
            node = self.nodes[node].parent;
        }
        true
    }

    fn placement(&self, index: usize) -> Option<Placement> {
        let node = &self.nodes[index];
        let content = node.content.as_ref().filter(|_| !node.gone)?;
        node.part?;
        let hidden_until_near = self.is_hidden(index);
        if let Content::CullingParent { size } = content {
            // Clients do not turn or scale the box, and what belongs to it is placed from its middle.
            return Some(Placement {
                content: Content::CullingParent {
                    size: node.world.bounds(*size),
                },
                position: node.world.position,
                rotation: [0.0, 0.0, 0.0, 1.0],
                scale: [1.0; 3],
                smoothing: 0,
                is_static: true,
                hidden: false,
                parent: None,
                local: None,
            });
        }
        let is_toy = matches!(content, Content::Toy(_)) && can_be_culled(content);
        let parent = if node.rides {
            Some(node.parent)
        } else {
            node.culling_parent.filter(|_| is_toy)
        };
        Some(Placement {
            hidden: hidden_until_near,
            parent: parent.and_then(|parent| self.nodes[parent].part),
            local: node.rides.then_some(Pose {
                position: node.position,
                rotation: node.rotation,
                scale: node.scale,
            }),
            content: if self.is_active(index) {
                content.clone()
            } else {
                hidden(content)
            },
            position: node.world.position,
            rotation: node.world.rotation,
            // `WaypointToy.BoundsSize` is the block's own scale.
            scale: if node.block_type == block::WAYPOINT {
                node.scale
            } else {
                node.world.lossy_scale()
            },
            smoothing: node.smoothing,
            is_static: node.is_static,
        })
    }

    /// Advances animations, triggers, actions and culling zones. Returns the placements that changed.
    pub fn tick(
        &mut self,
        players: &[(User, Vec3)],
        views: &[(User, View)],
        now: f64,
    ) -> Vec<(usize, Placement)> {
        let step = self.seen.replace(now).map_or(0.0, |seen| now - seen);
        let step = step.clamp(0.0, MAX_STEP) as f32;
        self.run_actions(now);
        for animator in 0..self.animators.len() {
            self.animate(animator, step);
        }
        if !self.changed.is_empty() {
            self.settle();
        }
        self.run_triggers(players, now);
        self.run_zones(views, now);
        let mut changed: Vec<_> = std::mem::take(&mut self.changed).into_iter().collect();
        changed.sort_unstable();
        changed
            .into_iter()
            .filter_map(|index| Some((self.nodes[index].part?, self.placement(index)?)))
            .collect()
    }

    /// `TriggerObject`: players entering, staying and leaving.
    fn run_triggers(&mut self, players: &[(User, Vec3)], now: f64) {
        for index in 0..self.triggers.len() {
            let trigger = &self.triggers[index];
            let (node, shape) = (trigger.node, trigger.shape);
            if self.nodes[node].events.is_empty() {
                continue;
            }
            let works = trigger.target == 1 && !self.nodes[node].gone && self.is_active(node);
            let world = &self.nodes[node].world;
            let scale = world.lossy_scale();
            let inside: HashSet<User> = players
                .iter()
                .filter(|(_, position)| works && reaches(shape, world, scale, *position))
                .map(|(user, _)| *user)
                .collect();
            let before = std::mem::take(&mut self.triggers[index].inside);
            for &(user, _) in players {
                let event = match (before.contains(&user), inside.contains(&user)) {
                    (false, true) => "OnTriggerEnter",
                    (true, true) => "OnTriggerStay",
                    // One that was switched off never tells.
                    (true, false) if works => "OnTriggerExit",
                    _ => continue,
                };
                self.start_event(node, event, Some(user), now);
            }
            self.triggers[index].inside = inside;
        }
    }

    pub fn knows(&self, id: i64) -> bool {
        self.by_id.contains_key(&id)
    }

    pub fn has(&self, part: usize) -> bool {
        self.node_of_part(part).is_some()
    }

    fn node_of_part(&self, part: usize) -> Option<usize> {
        self.nodes.iter().position(|node| node.part == Some(part))
    }

    /// Whether a player with these `DoorPermissionFlags` may use the button at this place.
    /// `ActionInteractableToy.CheckPermissions`.
    pub fn allows(&self, part: usize, held: u16) -> bool {
        let Some(node) = self.node_of_part(part).map(|node| &self.nodes[node]) else {
            return true;
        };
        let Access {
            permissions,
            require_all,
        } = node.access;
        node.events.is_empty()
            || permissions == 0
            || if require_all {
                held & permissions == permissions
            } else {
                held & permissions != 0
            }
    }

    /// A player used the button at this place.
    pub fn use_button(&mut self, part: usize, event: &str, user: User, held: u16, now: f64) {
        let Some(node) = self.node_of_part(part) else {
            return;
        };
        let event = match event {
            "OnInteraction" => {
                let content = self.nodes[node].content.as_ref();
                let locked = matches!(
                    content,
                    Some(Content::Toy(PlacedKind::Interactable { locked: true, .. }))
                );
                if locked || !self.is_active(node) {
                    return;
                }
                if self.allows(part, held) {
                    "OnInteracted"
                } else {
                    "OnAccessDenied"
                }
            }
            other => other,
        };
        self.start_event(node, event, Some(user), now);
    }
}

/// An inactive object: clients cannot be told, so what they see of it goes.
fn hidden(content: &Content) -> Content {
    let mut content = content.clone();
    if let Content::Toy(kind) = &mut content {
        match kind {
            PlacedKind::Primitive { flags, .. } => *flags = 0,
            PlacedKind::Light { intensity, .. } => *intensity = 0.0,
            PlacedKind::Text { format, .. } => format.clear(),
            PlacedKind::Interactable { locked, .. } => *locked = true,
            _ => {}
        }
    }
    content
}
