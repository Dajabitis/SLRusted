//! What map objects have in the world, and the queue that puts it there over several ticks.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::Arc;

use super::gameplay::touches;
use super::scene::{DoorChange, Scene};
use super::{LoadedMap, MapEditor, User};
use crate::Content;
use crate::files::map::Body;
use crate::files::schematic::Schematic;
use crate::math::Vec3;
use crate::math::transform::Transform;
use crate::object::Placement;
use crate::object::placed::PlacedKind;

/// Spawned per tick: fast to appear, without stalling the tick or flooding the connections.
pub const SPAWN_BUDGET: usize = 128;
const REMOVE_BUDGET: usize = 128;
const MOVE_BUDGET: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub position: Vec3,
    pub rotation: [f32; 4],
    pub scale: Vec3,
}

impl Pose {
    /// Whether a player whose body's middle is at `player` touches a box of this size.
    pub fn touches(&self, player: Vec3) -> bool {
        let at = Transform::new(self.position, self.rotation, self.scale);
        touches(&at, self.scale, player)
    }
}

/// What became of a [`Work`] placement.
#[derive(Clone, Debug)]
pub enum Spawned {
    /// Anything but a pickup, by net id.
    Toy(u32),
    Pickup(u32),
    /// Its chance did not come up.
    Nothing,
    Failed(String),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Body,
    Marks,
}

/// Placements that are spawned, moved and removed together.
#[derive(Debug, Default)]
pub struct Group {
    parts: Vec<Placement>,
    toys: Vec<(usize, u32)>,
    pickups: Vec<(usize, u32)>,
    /// Placements that were removed by themselves.
    gone: Vec<usize>,
    /// Placements still queued.
    waiting: usize,
}

impl Group {
    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }

    pub fn has(&self, toy: u32) -> bool {
        self.toys.iter().any(|(_, id)| *id == toy)
    }

    pub fn renumber(&mut self, old: u32, new: u32) -> bool {
        let toy = self.toys.iter_mut().find(|(_, id)| *id == old);
        toy.map(|(_, id)| *id = new).is_some()
    }

    pub fn toy(&self, part: usize) -> Option<u32> {
        // They are spawned in order.
        let found = self.toys.binary_search_by_key(&part, |(part, _)| *part);
        found.ok().map(|at| self.toys[at].1)
    }

    /// The placement a toy was made for.
    pub fn part_of(&self, toy: u32) -> Option<usize> {
        let found = self.toys.iter().find(|(_, id)| *id == toy);
        found.map(|(part, _)| *part)
    }
}

/// A map object in the world.
#[derive(Debug, Default)]
pub struct Live {
    pub id: String,
    /// Its own transform in every room it is anchored to.
    pub frames: Vec<Transform>,
    pub scale: Vec3,
    pub object: Option<Body>,
    /// Shows its indicator although indicators are off.
    pub marked: bool,
    pub body: Group,
    pub marks: Group,
    /// The schematic it shows, one scene per room if something happens in it.
    pub schematic: Option<Arc<Schematic>>,
    pub scenes: Vec<Scene>,
    /// Decides which `Clutter` its schematic has.
    pub seed: u64,
}

/// Something about a spawned object that is not where it is.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    /// What the toy looks and works like, with its `MovementSmoothing`.
    Toy(PlacedKind, u8),
    Door(DoorChange),
}

#[derive(Debug)]
pub struct Job {
    map: Arc<str>,
    object: Arc<str>,
    part: Part,
    index: usize,
}

/// One tick's work, handed to the session.
#[derive(Debug, Default)]
pub struct Work {
    /// Everything but pickups.
    pub remove_toys: Vec<u32>,
    pub remove_pickups: Vec<u32>,
    /// Everything but pickups.
    pub moves: Vec<(u32, Pose)>,
    pub changes: Vec<(u32, Change)>,
    /// Who gets or loses an object that is hidden from everyone else.
    pub sights: Vec<(u32, User, bool)>,
    pub(crate) jobs: Vec<(Job, Placement)>,
}

impl Work {
    pub fn placements(&self) -> impl Iterator<Item = &Placement> {
        self.jobs.iter().map(|(_, placement)| placement)
    }

    /// The net id of every placement's parent, or 0. `spawned` knows those of this work, by
    /// their place in it.
    pub fn parents(
        &self,
        editor: &MapEditor,
        spawned: impl Fn(usize) -> Option<u32>,
    ) -> impl Iterator<Item = u32> {
        self.jobs
            .iter()
            .enumerate()
            .map(
                move |(place, (job, placement))| match self.parent_here(place) {
                    Some(index) => spawned(index),
                    None => editor
                        .body_of(&job.map, &job.object)?
                        .toy(placement.parent?),
                },
            )
            .map(Option::unwrap_or_default)
    }

    /// The place in this work of a placement's parent.
    pub fn parent_here(&self, place: usize) -> Option<usize> {
        let (job, placement) = self.jobs.get(place)?;
        let parent = placement.parent?;
        self.jobs.iter().position(|(other, _)| {
            other.index == parent
                && other.part == job.part
                && other.object == job.object
                && other.map == job.map
        })
    }
}

#[derive(Debug, Default)]
pub struct Spawner {
    jobs: VecDeque<Job>,
    remove_toys: VecDeque<u32>,
    remove_pickups: VecDeque<u32>,
    /// Only a toy's latest pose is sent; `move_order` keeps the queue fair.
    moves: HashMap<u32, Pose>,
    move_order: VecDeque<u32>,
    changes: Vec<(u32, Change)>,
    sights: Vec<(u32, User, bool)>,
}

/// What its toy is moved by.
fn pose(p: &Placement) -> Pose {
    p.local.unwrap_or(Pose {
        position: p.position,
        rotation: p.rotation,
        scale: p.scale,
    })
}

/// Whether moving a toy is enough to turn one placement into the other.
fn moves_to(from: &Placement, to: &Placement) -> bool {
    if pose(from) == pose(to) {
        // One that rides on another goes where that goes.
        return from.content == to.content
            && (from.smoothing, from.is_static) == (to.smoothing, to.is_static)
            && (from.hidden, from.parent) == (to.hidden, to.parent)
            && from.local.is_some() == to.local.is_some();
    }
    from.content == to.content
        && from.smoothing == to.smoothing
        && (from.hidden, from.parent) == (to.hidden, to.parent)
        && from.local.is_some() == to.local.is_some()
        && !matches!(
            from.content,
            Content::Pickup { .. } | Content::CullingParent { .. }
        )
        // Clients never look at a static toy's position again.
        && !from.is_static
        && !to.is_static
        // A waypoint's scale is its bounds, which it reads when it spawns.
        && (from.scale == to.scale
            || !matches!(from.content, Content::Toy(PlacedKind::Waypoint { .. })))
}

impl Spawner {
    /// Makes a group consist of `wanted`, moving its toys when nothing else changed.
    pub fn replace(
        &mut self,
        map: &str,
        id: &str,
        part: Part,
        group: &mut Group,
        wanted: Vec<Placement>,
    ) {
        let movable = group.waiting == 0
            && group.parts.len() == wanted.len()
            && group.toys.len() == wanted.len()
            && group.parts.iter().zip(&wanted).all(|(a, b)| moves_to(a, b));
        if movable {
            for &(index, toy) in &group.toys {
                let to = pose(&wanted[index]);
                if to != pose(&group.parts[index]) && self.moves.insert(toy, to).is_none() {
                    self.move_order.push_back(toy);
                }
            }
            group.parts = wanted;
            return;
        }
        self.clear(map, id, part, group);
        group.waiting = wanted.len();
        group.parts = wanted;
        let (map, object): (Arc<str>, Arc<str>) = (map.into(), id.into());
        self.jobs.extend((0..group.parts.len()).map(|index| Job {
            map: map.clone(),
            object: object.clone(),
            part,
            index,
        }));
    }

    fn clear(&mut self, map: &str, id: &str, part: Part, group: &mut Group) {
        if group.waiting > 0 {
            self.jobs
                .retain(|job| job.part != part || *job.object != *id || *job.map != *map);
        }
        let group = std::mem::take(group);
        self.remove_toys
            // Clients would take what belongs to a culling parent away with it.
            .extend(group.toys.into_iter().rev().map(|(_, toy)| toy));
        self.remove_pickups
            .extend(group.pickups.into_iter().map(|(_, pickup)| pickup));
    }

    /// Changes one placement. Only toys move: everything else would have to be spawned again.
    pub fn update(&mut self, group: &mut Group, part: usize, mut to: Placement) {
        let toy = group.toy(part);
        let Some(from) = group.parts.get_mut(part) else {
            return;
        };
        let Content::Toy(kind) = &to.content else {
            return;
        };
        if let Some(toy) = toy {
            if (&from.content, from.smoothing) != (&to.content, to.smoothing) {
                self.changes
                    .push((toy, Change::Toy(kind.clone(), to.smoothing)));
            }
            if to.is_static {
                (to.position, to.rotation, to.scale) = (from.position, from.rotation, from.scale);
                to.local = from.local;
            } else if pose(from) != pose(&to) && self.moves.insert(toy, pose(&to)).is_none() {
                self.move_order.push_back(toy);
            }
        }
        *from = to;
    }

    pub fn change_door(&mut self, group: &mut Group, part: usize, change: DoorChange) {
        if let Some(door) = group.toy(part) {
            self.changes.push((door, Change::Door(change)));
        }
        if let Some(Placement {
            content: Content::Door(door),
            ..
        }) = group.parts.get_mut(part)
        {
            match change {
                DoorChange::Open(open) => door.open = open,
                DoorChange::Locked(locked) => door.locked = locked,
                DoorChange::Permissions(permissions) => door.permissions = permissions,
                DoorChange::RequireAll(all) => door.require_all = all,
            }
        }
    }

    /// Removes one placement for good.
    pub fn remove(&mut self, group: &mut Group, part: usize) {
        if let Some(toy) = group.toy(part) {
            self.remove_toys.push_back(toy);
        }
        let pickup = group.pickups.iter().find(|(p, _)| *p == part);
        self.remove_pickups.extend(pickup.map(|(_, id)| *id));
        group.toys.retain(|(p, _)| *p != part);
        group.pickups.retain(|(p, _)| *p != part);
        group.gone.push(part);
    }

    pub fn retire(&mut self, map: &str, mut live: Live) {
        self.clear(map, &live.id, Part::Body, &mut live.body);
        self.clear(map, &live.id, Part::Marks, &mut live.marks);
    }

    /// What is still queued for an object goes to its new net id.
    pub fn renumber(&mut self, old: u32, new: u32) {
        if let Some(pose) = self.moves.remove(&old) {
            self.moves.insert(new, pose);
        }
        self.move_order
            .iter_mut()
            .chain(&mut self.remove_toys)
            .filter(|id| **id == old)
            .for_each(|id| *id = new);
        let changes = self.changes.iter_mut().filter(|(id, _)| *id == old);
        changes.for_each(|(id, _)| *id = new);
        let sights = self.sights.iter_mut().filter(|(id, ..)| *id == old);
        sights.for_each(|(id, ..)| *id = new);
    }

    pub fn show_to(&mut self, group: &Group, part: usize, user: User, shown: bool) {
        // One that is not there yet is shown when it lands.
        if let Some(toy) = group.toy(part) {
            self.sights.push((toy, user, shown));
        }
    }

    /// Shows a hidden object that was only spawned now to everyone in its zone.
    pub fn show_spawned(&mut self, live: &Live, part: usize) {
        if live.body.parts.get(part).is_some_and(|p| p.hidden) {
            for user in live.scenes.iter().flat_map(|scene| scene.viewers_of(part)) {
                self.show_to(&live.body, part, user, true);
            }
        }
    }

    pub fn is_idle(&self) -> bool {
        self.jobs.is_empty()
            && self.remove_toys.is_empty()
            && self.remove_pickups.is_empty()
            && self.move_order.is_empty()
            && self.changes.is_empty()
            && self.sights.is_empty()
    }

    pub fn nothing_queued(&self) -> bool {
        self.jobs.is_empty()
    }

    pub(super) fn take(&mut self, maps: &BTreeMap<String, LoadedMap>) -> Work {
        let mut work = Work {
            changes: std::mem::take(&mut self.changes),
            sights: std::mem::take(&mut self.sights),
            ..Work::default()
        };
        let count = |len: usize, budget: usize| len.min(budget);
        let n = count(self.remove_toys.len(), REMOVE_BUDGET);
        work.remove_toys = self.remove_toys.drain(..n).collect();
        let n = count(self.remove_pickups.len(), REMOVE_BUDGET);
        work.remove_pickups = self.remove_pickups.drain(..n).collect();
        let n = count(self.move_order.len(), MOVE_BUDGET);
        for toy in self.move_order.drain(..n) {
            work.moves.extend(self.moves.remove(&toy).map(|p| (toy, p)));
        }
        let n = count(self.jobs.len(), SPAWN_BUDGET);
        for job in self.jobs.drain(..n) {
            let placement = maps
                .get(&*job.map)
                .and_then(|map| map.live.iter().find(|live| *live.id == *job.object))
                .and_then(|live| live.group(job.part).parts.get(job.index));
            if let Some(placement) = placement.cloned() {
                work.jobs.push((job, placement));
            }
        }
        work
    }

    /// Files a spawned placement under its object, or removes it again when that is gone.
    pub(super) fn landed(
        &mut self,
        maps: &mut BTreeMap<String, LoadedMap>,
        job: &Job,
        result: Spawned,
    ) {
        let mut live = maps
            .get_mut(&*job.map)
            .and_then(|map| map.live.iter_mut().find(|live| *live.id == *job.object));
        let group = live.as_deref_mut().map(|live| match job.part {
            Part::Body => &mut live.body,
            Part::Marks => &mut live.marks,
        });
        let Some(group) = group.filter(|group| !group.gone.contains(&job.index)) else {
            match result {
                Spawned::Toy(id) => self.remove_toys.push_back(id),
                Spawned::Pickup(id) => self.remove_pickups.push_back(id),
                Spawned::Nothing | Spawned::Failed(_) => {}
            }
            return;
        };
        group.waiting = group.waiting.saturating_sub(1);
        match result {
            Spawned::Toy(id) => group.toys.push((job.index, id)),
            Spawned::Pickup(id) => group.pickups.push((job.index, id)),
            Spawned::Nothing | Spawned::Failed(_) => {}
        }
        if job.part == Part::Body
            && let Some(live) = live
        {
            self.show_spawned(live, job.index);
        }
    }
}

impl Live {
    fn group(&self, part: Part) -> &Group {
        match part {
            Part::Body => &self.body,
            Part::Marks => &self.marks,
        }
    }
}
