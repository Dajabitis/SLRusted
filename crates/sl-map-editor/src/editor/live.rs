//! What map objects have in the world, and the queue that puts it there over several ticks.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::Arc;

use super::LoadedMap;
use crate::Content;
use crate::files::map::Body;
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
    pickups: Vec<u32>,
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
    pub(crate) jobs: Vec<(Job, Placement)>,
}

impl Work {
    pub fn placements(&self) -> impl Iterator<Item = &Placement> {
        self.jobs.iter().map(|(_, placement)| placement)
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
}

fn pose(p: &Placement) -> Pose {
    Pose {
        position: p.position,
        rotation: p.rotation,
        scale: p.scale,
    }
}

/// Whether moving a toy is enough to turn one placement into the other.
fn moves_to(from: &Placement, to: &Placement) -> bool {
    if pose(from) == pose(to) {
        return from == to;
    }
    from.content == to.content
        && from.smoothing == to.smoothing
        && !matches!(from.content, Content::Pickup { .. })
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
            .extend(group.toys.into_iter().map(|(_, toy)| toy));
        self.remove_pickups.extend(group.pickups);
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
    }

    pub fn is_idle(&self) -> bool {
        self.jobs.is_empty()
            && self.remove_toys.is_empty()
            && self.remove_pickups.is_empty()
            && self.move_order.is_empty()
    }

    pub fn nothing_queued(&self) -> bool {
        self.jobs.is_empty()
    }

    pub(super) fn take(&mut self, maps: &BTreeMap<String, LoadedMap>) -> Work {
        let mut work = Work::default();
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
        let group = maps
            .get_mut(&*job.map)
            .and_then(|map| map.live.iter_mut().find(|live| *live.id == *job.object))
            .map(|live| match job.part {
                Part::Body => &mut live.body,
                Part::Marks => &mut live.marks,
            });
        let Some(group) = group else {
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
            Spawned::Pickup(id) => group.pickups.push(id),
            Spawned::Nothing | Spawned::Failed(_) => {}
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
