//! Finds invisible parents that let any triangle be one primitive.
//!
//! The game only has isosceles and right-angled triangles, but a turned child of a non-uniformly
//! scaled parent is sheared into another shape. A parent `P` fits a triangle spanned by `x` and
//! `y` when they are at a right angle before it, `(P⁻¹x)·(P⁻¹y) = 0`. That is one linear equation
//! for the symmetric matrix `M = (PPᵀ)⁻¹`, whose shape has five unknowns: some parent fits any
//! five triangles, and in a mesh of many it fits a lot more of them within the tolerance.

use rand::rngs::StdRng;
use rand::seq::SliceRandom;
use rand::{Rng, SeedableRng};

use super::{Vector, cross, dot, length};

/// Parents tried for each one that is kept, and tries to improve on the best of them.
const TRIES: usize = 160;
const REFINEMENTS: usize = 60;
/// A parent fitted to this many triangles is judged by them, however many there are.
const SAMPLE: usize = 1500;
/// Triangles that fix a parent.
const FIXING: usize = 5;
/// The longest side of a parent over its shortest: a flatter one would lose precision.
const MAX_STRETCH: f64 = 12.0;

/// A symmetric matrix: xx, yy, zz, xy, xz, yz.
type Symmetric = [f64; 6];

/// One way a shape's sides can be the axes of a primitive.
#[derive(Clone, Copy, Debug)]
pub struct Axes {
    pub x: Vector,
    pub y: Vector,
}

/// The ways one shape can be made, and how far its corners may be off.
pub struct Shape {
    pub ways: Vec<Axes>,
    pub tolerance: f64,
}

/// A parent at the origin: its axes and their scales.
#[derive(Clone, Copy, Debug)]
pub struct Parent {
    pub axes: [Vector; 3],
    pub scale: Vector,
}

pub struct Group {
    pub parent: Parent,
    /// Shapes and which of their ways it is, by index.
    pub shapes: Vec<(usize, usize)>,
}

impl Parent {
    /// A vector as the parent's children see it.
    pub fn inverse(&self, v: Vector) -> Vector {
        std::array::from_fn(|i| dot(self.axes[i], v) / self.scale[i])
    }

    /// The parent with this `M`, or none if it is not one or too flat.
    fn new(m: &Symmetric) -> Option<Self> {
        let (values, axes) = eigen(m);
        let sign = values[0].signum();
        let values = values.map(|v| v * sign);
        let (low, high) = values
            .iter()
            .fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
        if low <= 0.0 || high > low * MAX_STRETCH * MAX_STRETCH {
            return None;
        }
        let [x, y, z] = axes;
        // Three axes at right angles, but not the mirror image of a rotation.
        let z = if dot(cross(x, y), z) < 0.0 {
            z.map(|c| -c)
        } else {
            z
        };
        let middle = (values[0] * values[1] * values[2]).cbrt();
        Some(Self {
            axes: [x, y, z],
            scale: values.map(|v| (middle / v).sqrt()),
        })
    }

    /// How far the corners are off when `way` is made under this parent, the axes of the shape
    /// moved to a right angle around its middle.
    pub fn error(&self, way: &Axes) -> f64 {
        let (x, y) = (self.inverse(way.x), self.inverse(way.y));
        let lean = dot(x, y).abs();
        let by_x = lean / dot(x, x) * length(way.x);
        let by_y = lean / dot(y, y) * length(way.y);
        by_x.min(by_y) / 2.0
    }

    /// The best way to make a shape, if one is good enough.
    fn fit(&self, shape: &Shape) -> Option<usize> {
        let errors = shape.ways.iter().map(|way| self.error(way)).enumerate();
        let best = errors.min_by(|(_, a), (_, b)| a.total_cmp(b));
        best.filter(|(_, error)| *error <= shape.tolerance)
            .map(|(way, _)| way)
    }
}

/// Eigenvalues and vectors by Jacobi's rotations.
fn eigen(m: &Symmetric) -> (Vector, [Vector; 3]) {
    let mut a = [[m[0], m[3], m[4]], [m[3], m[1], m[5]], [m[4], m[5], m[2]]];
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..12 {
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if a[p][q].abs() < 1e-300 {
                continue;
            }
            let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
            let t = 1.0f64.copysign(theta) / (theta.abs() + theta.hypot(1.0));
            let c = 1.0 / t.hypot(1.0);
            let s = t * c;
            for row in &mut a {
                (row[p], row[q]) = (c * row[p] - s * row[q], s * row[p] + c * row[q]);
            }
            // The vectors are the rows.
            for rows in [&mut a, &mut v] {
                let (first, second) = (rows[p], rows[q]);
                rows[p] = std::array::from_fn(|k| c * first[k] - s * second[k]);
                rows[q] = std::array::from_fn(|k| s * first[k] + c * second[k]);
            }
        }
    }
    ([a[0][0], a[1][1], a[2][2]], v)
}

/// The matrix for which every one of these is at a right angle.
fn solve(ways: [Axes; FIXING]) -> Option<Symmetric> {
    let mut rows = ways.map(|Axes { x, y }| {
        let size = length(x) * length(y);
        [
            x[0] * y[0],
            x[1] * y[1],
            x[2] * y[2],
            x[0] * y[1] + x[1] * y[0],
            x[0] * y[2] + x[2] * y[0],
            x[1] * y[2] + x[2] * y[1],
        ]
        .map(|v| v / size)
    });
    // Gauss-Jordan: one column is left free.
    let mut pivots = [0; FIXING];
    let mut free = [true; 6];
    for step in 0..FIXING {
        let (row, column) = (step..FIXING)
            .flat_map(|row| (0..6).map(move |column| (row, column)))
            .max_by(|a, b| rows[a.0][a.1].abs().total_cmp(&rows[b.0][b.1].abs()))?;
        let pivot = rows[row][column];
        if pivot.abs() < 1e-9 {
            return None;
        }
        rows.swap(step, row);
        rows[step] = rows[step].map(|v| v / pivot);
        let used = rows[step];
        for (other, row) in rows.iter_mut().enumerate() {
            if other != step {
                let factor = row[column];
                *row = std::array::from_fn(|k| row[k] - factor * used[k]);
            }
        }
        pivots[step] = column;
        free[column] = false;
    }
    let free = free.iter().position(|free| *free)?;
    let mut out = [0.0; 6];
    out[free] = 1.0;
    for (row, pivot) in rows.iter().zip(pivots) {
        out[pivot] = -row[free];
    }
    Some(out)
}

/// Puts shapes under as few parents as it finds. The rest is left out.
pub fn group(shapes: &[Shape]) -> Vec<Group> {
    // The same mesh gives the same schematic.
    let mut rng = StdRng::seed_from_u64(0);
    let mut left: Vec<usize> = (0..shapes.len())
        .filter(|&i| !shapes[i].ways.is_empty())
        .collect();
    let mut out = Vec::new();
    while left.len() >= FIXING {
        left.shuffle(&mut rng);
        let sample = &left[..left.len().min(SAMPLE)];
        let fitting = |parent: &Parent| -> Vec<usize> {
            let fits = |i: &usize| parent.fit(&shapes[*i]).is_some();
            sample.iter().copied().filter(fits).collect()
        };
        let mut best: Option<(Parent, Vec<usize>)> = None;
        for attempt in 0..TRIES + REFINEMENTS {
            let known = best.as_ref().filter(|_| attempt >= TRIES);
            let from = known.map_or(sample, |(_, fitting)| fitting);
            let mut chosen = from.choose_multiple(&mut rng, FIXING);
            let ways: Option<Vec<Axes>> = (0..FIXING)
                .map(|_| {
                    let shape = &shapes[*chosen.next()?];
                    let way = match known {
                        Some((parent, _)) => parent.fit(shape)?,
                        None => rng.gen_range(0..shape.ways.len()),
                    };
                    Some(shape.ways[way])
                })
                .collect();
            let parent = ways
                .and_then(|ways| ways.try_into().ok())
                .and_then(solve)
                .and_then(|m| Parent::new(&m));
            let Some(parent) = parent else { continue };
            let found = fitting(&parent);
            if best.as_ref().is_none_or(|(_, b)| found.len() > b.len()) {
                best = Some((parent, found));
            }
        }
        let Some((parent, _)) = best else { break };
        let mut members = Vec::new();
        left.retain(|&shape| match parent.fit(&shapes[shape]) {
            Some(way) => {
                members.push((shape, way));
                false
            }
            None => true,
        });
        // A shape without a parent takes two primitives.
        if members.len() < 2 {
            break;
        }
        members.sort_unstable();
        out.push(Group {
            parent,
            shapes: members,
        });
    }
    out
}
