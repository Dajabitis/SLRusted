//! A bounding volume hierarchy over boxes (median split on the widest centroid axis).

use crate::math::{Aabb, Vec3};

const LEAF_SIZE: usize = 4;

#[derive(Clone, Debug)]
struct Node {
    bounds: Aabb,
    /// Leaf: first index into `items`; inner: the right child (the left one follows the node).
    first_or_right: u32,
    /// Items in a leaf, 0 for inner nodes.
    count: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Bvh {
    nodes: Vec<Node>,
    /// Item indices, leaves pointing into ranges of it.
    items: Vec<u32>,
    /// Item boxes, by item.
    boxes: Vec<Aabb>,
}

impl Bvh {
    pub fn build(boxes: &[Aabb]) -> Self {
        let mut bvh = Bvh {
            nodes: Vec::with_capacity(boxes.len() * 2 / LEAF_SIZE + 1),
            items: (0..boxes.len() as u32).collect(),
            boxes: boxes.to_vec(),
        };
        if !boxes.is_empty() {
            let centers: Vec<Vec3> = boxes.iter().map(Aabb::center).collect();
            bvh.split(boxes, &centers, 0, boxes.len());
        }
        bvh
    }

    fn split(&mut self, boxes: &[Aabb], centers: &[Vec3], start: usize, end: usize) -> usize {
        let mut bounds = Aabb::EMPTY;
        let mut centroid_bounds = Aabb::EMPTY;
        for &i in &self.items[start..end] {
            bounds = bounds.union(&boxes[i as usize]);
            centroid_bounds.grow(centers[i as usize]);
        }
        let index = self.nodes.len();
        self.nodes.push(Node {
            bounds,
            first_or_right: start as u32,
            count: (end - start) as u32,
        });
        if end - start <= LEAF_SIZE {
            return index;
        }
        let extent: Vec3 = std::array::from_fn(|i| centroid_bounds.max[i] - centroid_bounds.min[i]);
        let axis = (0..3)
            .max_by(|&a, &b| extent[a].total_cmp(&extent[b]))
            .unwrap_or(0);
        if extent[axis] <= 0.0 {
            return index;
        }
        let mid = (start + end) / 2;
        self.items[start..end].select_nth_unstable_by(mid - start, |&a, &b| {
            centers[a as usize][axis].total_cmp(&centers[b as usize][axis])
        });
        self.split(boxes, centers, start, mid);
        let right = self.split(boxes, centers, mid, end);
        self.nodes[index].first_or_right = right as u32;
        self.nodes[index].count = 0;
        index
    }

    /// Items whose box the ray enters within `max(item)`: `visit` gets each and returns the new
    /// maximum distance (to stop at the closest hit) or `None` to stop.
    pub fn ray(
        &self,
        origin: Vec3,
        dir: Vec3,
        mut max: f32,
        mut visit: impl FnMut(u32, f32) -> Option<f32>,
    ) {
        if self.nodes.is_empty() {
            return;
        }
        let inv: Vec3 = dir.map(|d| 1.0 / d);
        let mut stack = vec![0usize];
        while let Some(n) = stack.pop() {
            let node = &self.nodes[n];
            if node.bounds.ray(origin, inv, max).is_none() {
                continue;
            }
            if node.count > 0 {
                let first = node.first_or_right as usize;
                for &item in &self.items[first..first + node.count as usize] {
                    if self.boxes[item as usize].ray(origin, inv, max).is_none() {
                        continue;
                    }
                    match visit(item, max) {
                        Some(m) => max = max.min(m),
                        None => return,
                    }
                }
            } else {
                stack.push(node.first_or_right as usize);
                stack.push(n + 1);
            }
        }
    }

    /// Items whose box overlaps `query`; `visit` returns false to stop.
    pub fn overlap(&self, query: &Aabb, mut visit: impl FnMut(u32) -> bool) {
        if self.nodes.is_empty() {
            return;
        }
        let mut stack = vec![0usize];
        while let Some(n) = stack.pop() {
            let node = &self.nodes[n];
            if !node.bounds.overlaps(query) {
                continue;
            }
            if node.count > 0 {
                let first = node.first_or_right as usize;
                for &item in &self.items[first..first + node.count as usize] {
                    if !self.boxes[item as usize].overlaps(query) {
                        continue;
                    }
                    if !visit(item) {
                        return;
                    }
                }
            } else {
                stack.push(node.first_or_right as usize);
                stack.push(n + 1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_boxes() {
        let boxes: Vec<Aabb> = (0..100)
            .map(|i| Aabb {
                min: [i as f32, 0.0, 0.0],
                max: [i as f32 + 0.5, 1.0, 1.0],
            })
            .collect();
        let bvh = Bvh::build(&boxes);
        let mut hits = Vec::new();
        bvh.overlap(
            &Aabb {
                min: [10.2, 0.2, 0.2],
                max: [12.1, 0.3, 0.3],
            },
            |i| {
                hits.push(i);
                true
            },
        );
        hits.sort();
        assert_eq!(hits, vec![10, 11, 12]);
        let mut seen = Vec::new();
        bvh.ray([-1.0, 0.5, 0.5], [1.0, 0.0, 0.0], 5.0, |i, max| {
            seen.push(i);
            Some(max)
        });
        seen.sort();
        assert_eq!(seen, vec![0, 1, 2, 3, 4]);
    }
}
