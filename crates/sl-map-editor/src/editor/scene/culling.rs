//! `CullingZone`: blocks that players receive only while they are in or near the zone.

use std::collections::{HashMap, HashSet};

use super::Scene;
use crate::editor::User;
use crate::editor::gameplay::reaches;
use crate::editor::live::SPAWN_BUDGET;
use crate::files::schematic::ZoneSpec;
use crate::math::Vec3;
use crate::math::transform::Transform;
use crate::object::Content;
use crate::object::placed::PlacedKind;

/// `CullingZoneObject.ExitDebounceSeconds`.
const LEAVE_SECONDS: f64 = 60.0;

/// Where a connected player looks from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum View {
    /// Their own place, or that of the player or camera they watch.
    From(Vec3),
    Everywhere,
    Nowhere,
}

#[derive(Debug, Default)]
struct Viewer {
    /// How many of the zone's blocks they have.
    shown: usize,
    left: Option<f64>,
}

#[derive(Debug)]
pub(super) struct Zone {
    node: usize,
    spec: ZoneSpec,
    /// Zones that are shown together with this one.
    connected: Vec<usize>,
    blocks: Vec<usize>,
    viewers: HashMap<User, Viewer>,
}

/// Whether clients can do without it while they do not see it. What moves players or what they move
/// with has to stay.
pub(super) fn can_be_culled(content: &Content) -> bool {
    match content {
        Content::Toy(kind) => !matches!(
            kind,
            PlacedKind::Blocker { .. } | PlacedKind::Waypoint { .. } | PlacedKind::Camera { .. }
        ),
        Content::Prefab(_) => true,
        _ => false,
    }
}

fn contains(spec: &ZoneSpec, world: &Transform, position: Vec3) -> bool {
    let scale = world.lossy_scale().map(f32::abs);
    let [x, y, _] = spec.size.map(f32::abs);
    match spec.shape {
        0 => {
            let area = world.turned_child(spec.center, [0.0, 0.0, 0.0, 1.0], spec.size);
            reaches(3, &area, area.lossy_scale(), position)
        }
        2 => {
            let width = 2.0 * x * scale[0].max(scale[2]);
            reaches(1, world, [width, y * scale[1] / 2.0, width], position)
        }
        _ => {
            let width = 2.0 * x * scale[0].max(scale[1]).max(scale[2]);
            reaches(0, world, [width; 3], position)
        }
    }
}

impl Scene {
    pub(super) fn add_zone(&mut self, node: usize, spec: ZoneSpec) -> usize {
        self.zones.push(Zone {
            node,
            spec,
            connected: Vec::new(),
            blocks: Vec::new(),
            viewers: HashMap::new(),
        });
        self.zones.len() - 1
    }

    pub(super) fn add_to_zone(&mut self, zone: usize, node: usize) {
        self.zones[zone].blocks.push(node);
    }

    pub(super) fn connect_zones(&mut self) {
        for index in 0..self.zones.len() {
            let nodes: Vec<_> = self.zones[index]
                .spec
                .connected
                .iter()
                .filter_map(|id| self.by_id.get(id))
                .collect();
            let zones = self.zones.iter().enumerate();
            let connected = zones.filter(|(_, zone)| nodes.contains(&&zone.node));
            self.zones[index].connected = connected.map(|(index, _)| index).collect();
        }
    }

    /// Shows zones to those who came and hides them from those who are long gone.
    pub(super) fn run_zones(&mut self, views: &[(User, View)], now: f64) {
        if self.zones.is_empty() {
            return;
        }
        let mut wanted: Vec<HashSet<User>> = vec![HashSet::new(); self.zones.len()];
        for (index, zone) in self.zones.iter().enumerate() {
            let world = &self.nodes[zone.node].world;
            let works = !self.nodes[zone.node].gone && self.is_active(zone.node);
            for &(user, view) in views {
                let inside = match view {
                    View::From(position) => works && contains(&zone.spec, world, position),
                    View::Everywhere => true,
                    View::Nowhere => false,
                };
                if inside {
                    for &zone in zone.connected.iter().chain([&index]) {
                        wanted[zone].insert(user);
                    }
                }
            }
        }
        let present: HashSet<User> = views.iter().map(|(user, _)| *user).collect();
        let Self {
            zones,
            nodes,
            sights,
            ..
        } = self;
        for (zone, wanted) in zones.iter_mut().zip(wanted) {
            // Those who disconnected have nothing to hide from.
            zone.viewers.retain(|user, _| present.contains(user));
            for &user in &wanted {
                zone.viewers.entry(user).or_default().left = None;
            }
            let blocks = &zone.blocks;
            let mut tell = |user: User, range: std::ops::Range<usize>, shown: bool| {
                let parts = blocks[range].iter().filter_map(|node| nodes[*node].part);
                sights.extend(parts.map(|part| (part, user, shown)));
            };
            let per_tick = match zone.spec.per_tick {
                0 => SPAWN_BUDGET,
                n => n.min(SPAWN_BUDGET),
            };
            zone.viewers.retain(|&user, viewer| {
                if wanted.contains(&user) {
                    let to = (viewer.shown + per_tick).min(blocks.len());
                    tell(user, viewer.shown..to, true);
                    viewer.shown = to;
                    return true;
                }
                let stays = now - *viewer.left.get_or_insert(now) < LEAVE_SECONDS;
                if !stays {
                    tell(user, 0..viewer.shown, false);
                }
                stays
            });
        }
    }

    /// Who should have the block at this place, which was only spawned now.
    pub fn viewers_of(&self, part: usize) -> Vec<User> {
        let Some(node) = self.node_of_part(part) else {
            return Vec::new();
        };
        let Some(zone) = self.nodes[node].zone.map(|zone| &self.zones[zone]) else {
            return Vec::new();
        };
        let Some(place) = zone.blocks.iter().position(|block| *block == node) else {
            return Vec::new();
        };
        let viewers = zone.viewers.iter();
        viewers
            .filter(|(_, viewer)| place < viewer.shown)
            .map(|(user, _)| *user)
            .collect()
    }

    pub fn has_zones(&self) -> bool {
        !self.zones.is_empty()
    }
}
