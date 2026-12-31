//! `mp objimport`: a Wavefront `.obj` mesh as a schematic of quads and triangles.
//!
//! Rectangles become one `Quad`, triangles with two equal sides one `Triangle`, right-angled ones
//! one `Triangle90`. Other triangles are one of these under an invisible parent that shears them,
//! which many share, see [`shear`]; solid ones, and those no parent is found for, are split into two
//! right-angled ones along their longest edge.

mod shear;

use std::collections::HashMap;

use serde::Serialize;

use super::schematic::block;
use shear::{Axes, Parent, Shape};

type Vector = [f64; 3];
type Color = [f64; 4];

/// ProjectMER's `ObjTriangleConverter.MaxPrimitives`.
const MAX_PRIMITIVES: usize = 20_000;
/// At most two triangles share a primitive, so a larger mesh cannot fit.
const MAX_TRIANGLES: usize = 2 * MAX_PRIMITIVES;
/// `ObjTriangleConverter.MinLeg`: thinner shapes are left out.
const MIN_LEG: f64 = 0.0005;
/// Larger faces are taken as convex: cutting ears off takes the cube of their corners.
const MAX_CONCAVE_CORNERS: usize = 512;
/// The colour of faces without a material.
const DEFAULT_COLOR: Color = [0.8, 0.8, 0.8, 1.0];
/// The schematic's own id, which no block may have.
const ROOT: usize = 0;
/// `PrimitiveFlags.Collidable | PrimitiveFlags.Visible`.
const SOLID_AND_VISIBLE: u8 = 3;
/// The thickness of the game's `Triangle90Solid` mesh, given to the other solid shapes too.
const THICKNESS: f64 = 0.05;
/// How far shapes reach over their edges, so that no light shows between neighbours. It only has to
/// outweigh the rounding of world positions (0.03 mm at 300 m): more shows as a ledge on corners.
const OVERLAP: f64 = 0.00005;
/// About how far the sharp corners of a narrow triangle may reach out for it.
const LONGEST_TIP: f64 = 0.001;
/// The right angle of the game's `Triangle90` meshes is this much too far in, for its width.
const RIGHT_ANGLE_GAP: f64 = 0.0005;
/// The thickness of its `TriangleSolid` mesh.
const TRIANGLE_THICKNESS: f64 = 0.025;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    pub scale: f64,
    /// Mirrors x: `.obj` files are right-handed, Unity is left-handed.
    pub flip: bool,
    /// Uses shapes 5 cm thick instead of flat ones.
    pub solid: bool,
}

pub struct Imported {
    pub json: String,
    /// Triangles in the mesh.
    pub triangles: usize,
    pub quads: usize,
    /// Its objects, the invisible parents among them.
    pub primitives: usize,
    pub skipped: usize,
}

fn sub(a: Vector, b: Vector) -> Vector {
    std::array::from_fn(|i| a[i] - b[i])
}

fn along(a: Vector, d: Vector, t: f64) -> Vector {
    std::array::from_fn(|i| a[i] + d[i] * t)
}

fn middle(a: Vector, b: Vector) -> Vector {
    std::array::from_fn(|i| (a[i] + b[i]) / 2.0)
}

fn dot(a: Vector, b: Vector) -> f64 {
    (0..3).map(|i| a[i] * b[i]).sum()
}

fn cross(a: Vector, b: Vector) -> Vector {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn length(a: Vector) -> f64 {
    dot(a, a).sqrt()
}

/// The normal of a triangle, as long as twice its area.
fn normal([a, b, c]: [Vector; 3]) -> Vector {
    cross(sub(b, a), sub(c, a))
}

/// How far a shape may be from the exact one: hidden by the overlap, and small beside the shape.
fn tolerance(shortest: f64) -> f64 {
    (OVERLAP / 2.0).min(shortest * 0.01)
}

/// `Quaternion.eulerAngles`, in degrees, of the rotation whose local axes are these.
fn euler_angles(right: Vector, up: Vector, forward: Vector) -> Vector {
    let level = right[1].hypot(up[1]);
    let x = (-forward[1]).atan2(level);
    let (y, z) = if level > 1e-6 {
        (forward[0].atan2(forward[2]), right[1].atan2(up[1]))
    } else {
        // Straight up or down, yaw and roll are the same turn.
        ((-right[2]).atan2(right[0]), 0.0)
    };
    [x, y, z].map(f64::to_degrees)
}

/// The numbers after a line's keyword.
fn numbers(words: &[&str]) -> Option<Vector> {
    let mut out = [0.0; 3];
    for (value, word) in out.iter_mut().zip(words.get(..3)?) {
        *value = word.parse().ok().filter(|v: &f64| v.is_finite())?;
    }
    Some(out)
}

/// The file a mesh takes its colours from (`mtllib`), without its folder.
pub fn material_file(obj: &str) -> Option<&str> {
    let path = obj
        .lines()
        .find_map(|line| line.trim().strip_prefix("mtllib "))?;
    path.trim().rsplit(['/', '\\']).next()
}

/// `Color.gamma` of one channel.
fn linear_to_srgb(c: f64) -> f64 {
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// Diffuse colours (`Kd`) and opacity (`d`, or `Tr` for its opposite) by material name.
fn materials(mtl: &str) -> HashMap<&str, Color> {
    // The format does not say which colour space it uses. Blender writes its linear values as they
    // are, while the game's colours are sRGB; other programs mostly write what they display.
    let linear = mtl
        .lines()
        .next()
        .is_some_and(|l| l.starts_with("# Blender"));
    let mut colors = HashMap::new();
    let mut current = None;
    for line in mtl.lines() {
        let words: Vec<_> = line.split_whitespace().collect();
        if let ["newmtl", name, ..] = *words {
            current = Some(name);
            colors.insert(name, DEFAULT_COLOR);
            continue;
        }
        let Some(color) = current.and_then(|name| colors.get_mut(name)) else {
            continue;
        };
        let opacity = |word: &str| word.parse().ok().filter(|v: &f64| v.is_finite());
        match *words {
            ["Kd", ref rest @ ..] => {
                if let Some(rgb) = numbers(rest) {
                    for (channel, value) in color.iter_mut().zip(rgb) {
                        let value = value.clamp(0.0, 1.0);
                        *channel = if linear { linear_to_srgb(value) } else { value };
                    }
                }
            }
            ["d", value] => color[3] = opacity(value).unwrap_or(color[3]),
            ["Tr", value] => color[3] = opacity(value).map_or(color[3], |v| 1.0 - v),
            _ => {}
        }
    }
    colors
}

/// Cuts a face into triangles of vertex indices, keeping its winding.
fn triangulate(face: &[usize], vertices: &[Vector]) -> Vec<[usize; 3]> {
    let at = |i: usize| vertices[i];
    // Newell's normal, which holds for concave faces too.
    let facing = (1..face.len().saturating_sub(1)).fold([0.0; 3], |sum, i| {
        along(
            sum,
            normal([at(face[0]), at(face[i]), at(face[i + 1])]),
            1.0,
        )
    });
    let turn = |a, b, c| dot(normal([at(a), at(b), at(c)]), facing);
    let fan = |rest: &[usize]| -> Vec<[usize; 3]> {
        rest.windows(2)
            .skip(1)
            .map(|pair| [rest[0], pair[0], pair[1]])
            .collect()
    };
    let mut rest = face.to_vec();
    let corner = |rest: &[usize], i: usize| {
        let n = rest.len();
        (rest[(i + n - 1) % n], rest[i], rest[(i + 1) % n])
    };
    let convex = (0..rest.len()).all(|i| {
        let (a, b, c) = corner(&rest, i);
        turn(a, b, c) >= 0.0
    });
    if convex || rest.len() > MAX_CONCAVE_CORNERS {
        return fan(&rest);
    }
    let mut out = Vec::new();
    while rest.len() > 3 {
        let ear = (0..rest.len()).find(|&i| {
            let (a, b, c) = corner(&rest, i);
            turn(a, b, c) > 0.0
                && !rest.iter().any(|&p| {
                    ![a, b, c].contains(&p)
                        && turn(a, b, p) >= 0.0
                        && turn(b, c, p) >= 0.0
                        && turn(c, a, p) >= 0.0
                })
        });
        // A face that crosses itself has no ear left; what remains is filled as it comes.
        let Some(i) = ear else { break };
        let (a, b, c) = corner(&rest, i);
        out.push([a, b, c]);
        rest.remove(i);
    }
    out.extend(fan(&rest));
    out
}

struct Triangle {
    /// Vertices, equal for equal positions.
    corners: [usize; 3],
    color: Color,
}

fn too_large() -> String {
    format!(
        "The mesh needs more than {MAX_PRIMITIVES} primitives. Simplify it (e.g. Blender's \
         Decimate modifier) and try again."
    )
}

fn read(obj: &str, mtl: &str, options: Options) -> Result<(Vec<Vector>, Vec<Triangle>), String> {
    let colors = materials(mtl);
    let mut color = DEFAULT_COLOR;
    let mut vertices: Vec<Vector> = Vec::new();
    // Faces that touch may repeat a vertex: each is known by the first at its position.
    let mut firsts: Vec<usize> = Vec::new();
    let mut known: HashMap<[u64; 3], usize> = HashMap::new();
    let mut triangles = Vec::new();
    for (line, text) in obj.lines().enumerate() {
        let words: Vec<_> = text.split_whitespace().collect();
        match words.as_slice() {
            ["v", rest @ ..] => {
                let [x, y, z] =
                    numbers(rest).ok_or_else(|| format!("line {}: bad vertex", line + 1))?;
                let x = if options.flip { -x } else { x };
                // Adding zero makes -0 and 0 the same.
                let vertex = [x, y, z].map(|c| c * options.scale + 0.0);
                let first = *known
                    .entry(vertex.map(f64::to_bits))
                    .or_insert(vertices.len());
                firsts.push(first);
                vertices.push(vertex);
            }
            ["usemtl", name, ..] => color = colors.get(name).copied().unwrap_or(DEFAULT_COLOR),
            ["f", corners @ ..] if corners.len() >= 3 => {
                // 1-based; negative indices count back from the last vertex.
                let corners: Option<Vec<usize>> = corners
                    .iter()
                    .map(|corner| {
                        let index: i64 = corner.split('/').next()?.parse().ok()?;
                        let index = if index > 0 {
                            index - 1
                        } else {
                            index.checked_add(i64::try_from(firsts.len()).ok()?)?
                        };
                        firsts.get(usize::try_from(index).ok()?).copied()
                    })
                    .collect();
                let mut corners =
                    corners.ok_or_else(|| format!("line {}: bad vertex index", line + 1))?;
                // Mirroring turns the faces inside out; the other order turns them back.
                if options.flip {
                    corners.reverse();
                }
                triangles.extend(
                    triangulate(&corners, &vertices)
                        .into_iter()
                        .map(|corners| Triangle { corners, color }),
                );
                if triangles.len() > MAX_TRIANGLES {
                    return Err(too_large());
                }
            }
            _ => {}
        }
    }
    Ok((vertices, triangles))
}

/// The corners from a right angle on, in winding order; `at` gives their positions.
fn right_angle<T: Copy>(corners: [T; 3], at: impl Fn(T) -> Vector) -> Option<[T; 3]> {
    (0..3).find_map(|i| {
        let [r, p, q] = std::array::from_fn(|k| corners[(i + k) % 3]);
        let (a, b) = (sub(at(p), at(r)), sub(at(q), at(r)));
        let shortest = length(a).min(length(b));
        // How far an end is from where a right angle would put it.
        let lean = dot(a, b).abs() / shortest;
        (shortest > 0.0 && lean <= tolerance(shortest)).then_some([r, p, q])
    })
}

/// Pairs of triangles that make a rectangle, by index, with its corner and its legs' ends.
fn rectangles(
    triangles: &[Triangle],
    vertices: &[Vector],
) -> (Vec<(usize, [usize; 3])>, Vec<bool>) {
    let mut found = Vec::new();
    let mut used = vec![false; triangles.len()];
    let angles: Vec<_> = triangles
        .iter()
        .map(|t| right_angle(t.corners, |i| vertices[i]))
        .collect();
    // The two halves see their diagonal in opposite directions.
    let mut open: HashMap<[usize; 2], Vec<usize>> = HashMap::new();
    for (i, angle) in angles.iter().enumerate() {
        let Some([r, p, q]) = *angle else { continue };
        let shortest =
            length(sub(vertices[p], vertices[r])).min(length(sub(vertices[q], vertices[r])));
        let opposite = along(vertices[p], sub(vertices[q], vertices[r]), 1.0);
        let waiting = open.entry([q, p]).or_default();
        let partner = waiting.iter().position(|&other| {
            angles[other].is_some_and(|[corner, ..]| {
                length(sub(vertices[corner], opposite)) <= tolerance(shortest)
            }) && triangles[other].color == triangles[i].color
        });
        if let Some(at) = partner {
            used[waiting.swap_remove(at)] = true;
            used[i] = true;
            found.push((i, [r, p, q]));
        } else {
            open.entry([p, q]).or_default().push(i);
        }
    }
    (found, used)
}

#[derive(Serialize)]
struct Point {
    x: f32,
    y: f32,
    z: f32,
}

impl From<Vector> for Point {
    fn from([x, y, z]: Vector) -> Self {
        Self {
            x: x as f32,
            y: y as f32,
            z: z as f32,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
struct Properties {
    primitive_type: &'static str,
    color: String,
    primitive_flags: u8,
}

/// A schematic's block, as `Schematic` reads it.
#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
struct Block {
    name: String,
    object_id: usize,
    parent_id: usize,
    position: Point,
    rotation: Point,
    scale: Point,
    block_type: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    properties: Option<Properties>,
}

#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
struct File {
    root_object_id: usize,
    blocks: Vec<Block>,
}

/// How far a triangle with these sides reaches over its edges. Where shapes overlap a transparent
/// colour would show twice, so those only meet.
fn overlap(shortest: f64, longest: f64, color: Color) -> f64 {
    if color[3] < 1.0 {
        0.0
    } else {
        OVERLAP.min(LONGEST_TIP / 2.0 * shortest / longest)
    }
}

/// A triangle no primitive has the shape of, grown by its overlap.
struct Odd {
    corners: [Vector; 3],
    /// As it is in the mesh.
    exact: [Vector; 3],
    color: Color,
}

impl Odd {
    /// Each edge as the base of a `Triangle`, then each corner as the right angle of a
    /// `Triangle90`; with where the primitive goes.
    fn ways(&self) -> [(Axes, Vector); 6] {
        std::array::from_fn(|way| {
            let [p, q, r] = std::array::from_fn(|k| self.corners[(way + k) % 3]);
            if way < 3 {
                let foot = middle(p, q);
                let (x, y) = (sub(q, p), sub(r, foot));
                return (Axes { x, y }, middle(foot, r));
            }
            // The mesh's corners are (-gap, -1), (0, 0) and (-1, -1).
            let x = sub(p, r).map(|c| c / (1.0 - RIGHT_ANGLE_GAP));
            let y = along(sub(q, p), x, -RIGHT_ANGLE_GAP);
            (Axes { x, y }, q)
        })
    }
}

struct Writer {
    solid: bool,
    blocks: Vec<Block>,
    odd: Vec<Odd>,
}

pub fn import(obj: &str, mtl: &str, options: Options) -> Result<Imported, String> {
    let (vertices, triangles) = read(obj, mtl, options)?;
    let mut writer = Writer {
        solid: options.solid,
        blocks: Vec::new(),
        odd: Vec::new(),
    };
    let mut skipped = 0;
    let (rectangles, used) = rectangles(&triangles, &vertices);
    for (triangle, corners) in rectangles {
        if !writer.rectangle(corners.map(|i| vertices[i]), triangles[triangle].color) {
            skipped += 2;
        }
    }
    let quads = writer.blocks.len();
    for (triangle, _) in triangles.iter().zip(used).filter(|(_, used)| !used) {
        if !writer.triangle(triangle.corners.map(|i| vertices[i]), triangle.color) {
            skipped += 1;
        }
        if writer.blocks.len() + writer.odd.len() > MAX_PRIMITIVES {
            return Err(too_large());
        }
    }
    writer.shear();
    if writer.blocks.len() > MAX_PRIMITIVES {
        return Err(too_large());
    }
    let primitives = writer.blocks.len();
    if primitives == 0 {
        return Err("The mesh has no faces.".to_owned());
    }
    let file = File {
        root_object_id: ROOT,
        blocks: writer.blocks,
    };
    Ok(Imported {
        json: serde_json::to_string(&file).map_err(|e| e.to_string())?,
        triangles: triangles.len(),
        quads,
        primitives,
        skipped,
    })
}

impl Writer {
    /// A rectangle with a corner at `r`, whose front is where `r`, `p`, `q` turn around.
    fn rectangle(&mut self, [r, p, q]: [Vector; 3], color: Color) -> bool {
        let (across, up) = (sub(p, r), sub(q, r));
        let (width, height) = (length(across), length(up));
        if width < MIN_LEG || height < MIN_LEG {
            return false;
        }
        let right = across.map(|c| c / width);
        let front = cross(right, up);
        let front = front.map(|c| c / length(front));
        let center = middle(p, q);
        let edge = 2.0 * overlap(1.0, 1.0, color);
        let (width, height) = (width + edge, height + edge);
        if self.solid {
            // The front face stays where the mesh has it.
            let center = along(center, front, -THICKNESS / 2.0);
            let axes = [right, cross(front, right), front];
            self.block("Cube", center, axes, [width, height, THICKNESS], color);
        } else {
            // Unity's quad faces its -z.
            let forward = front.map(|c| -c);
            let axes = [right, cross(forward, right), forward];
            self.block("Quad", center, axes, [width, height, 1.0], color);
        }
        true
    }

    fn triangle(&mut self, corners: [Vector; 3], color: Color) -> bool {
        let facing = normal(corners);
        let edge = |i: usize| length(sub(corners[(i + 1) % 3], corners[i]));
        let longest = (0..3).fold(0, |best, i| if edge(i) > edge(best) { i } else { best });
        let double_area = length(facing);
        // The height on the longest edge is the smallest.
        if edge(longest) == 0.0 || double_area / edge(longest) < MIN_LEG {
            return false;
        }
        let front = facing.map(|c| c / double_area);
        for i in 0..3 {
            let [p, q, apex] = std::array::from_fn(|k| corners[(i + k) % 3]);
            let (width, foot) = (edge(i), middle(p, q));
            let up = sub(apex, foot);
            let height = length(up);
            let lean = dot(up, sub(q, p)).abs() / width;
            if lean <= tolerance(width.min(height)) {
                // The mesh of `Triangle` is centred, one unit wide and high, and faces +z.
                let up = up.map(|c| c / height);
                let axes = [cross(up, front), up, front];
                let (shape, depth) = if self.solid {
                    ("TriangleSolid", THICKNESS / TRIANGLE_THICKNESS)
                } else {
                    ("Triangle", 1.0)
                };
                // Grown around the centre of its inscribed circle, every side moves out alike.
                let radius = double_area / (edge(0) + edge(1) + edge(2));
                let grown = 1.0 + overlap(width.min(height), edge(longest), color) / radius;
                let inner = along(foot, up, radius);
                let center = along(inner, sub(middle(foot, apex), inner), grown);
                let (width, height) = (width * grown, height * grown);
                self.block(shape, center, axes, [width, height, depth], color);
                return true;
            }
        }
        if let Some([r, p, q]) = right_angle(corners, |corner| corner) {
            return self.right_angled(r, p, q, front, color);
        }
        if !self.solid {
            // Grown around the centre of its inscribed circle, every side moves out alike.
            let around = edge(0) + edge(1) + edge(2);
            let inner = (0..3).fold([0.0; 3], |sum, i| {
                along(sum, corners[i], edge((i + 1) % 3) / around)
            });
            let shortest = double_area / edge(longest);
            let grown = 1.0 + overlap(shortest, edge(longest), color) / (double_area / around);
            self.odd.push(Odd {
                corners: corners.map(|corner| along(inner, sub(corner, inner), grown)),
                exact: corners,
                color,
            });
            return true;
        }
        self.halves(corners, front, color)
    }

    /// Two right-angled triangles that make up another.
    fn halves(&mut self, corners: [Vector; 3], front: Vector, color: Color) -> bool {
        let edge = |i: usize| length(sub(corners[(i + 1) % 3], corners[i]));
        let longest = (0..3).fold(0, |best, i| if edge(i) > edge(best) { i } else { best });
        let [p, q, r] = std::array::from_fn(|i| corners[(longest + i) % 3]);
        let base = sub(q, p);
        let foot = along(p, base, dot(sub(r, p), base) / dot(base, base));
        let first = self.right_angled(foot, q, r, front, color);
        let second = self.right_angled(foot, r, p, front, color);
        first || second
    }

    /// Places the triangles that need a parent.
    fn shear(&mut self) {
        let odd = std::mem::take(&mut self.odd);
        let shapes: Vec<Shape> = odd
            .iter()
            .map(|odd| {
                let double_area = length(normal(odd.exact));
                let longest = (0..3)
                    .map(|i| length(sub(odd.exact[(i + 1) % 3], odd.exact[i])))
                    .fold(0.0, f64::max);
                Shape {
                    ways: odd.ways().map(|(axes, _)| axes).to_vec(),
                    tolerance: tolerance(double_area / longest),
                }
            })
            .collect();
        let mut alone = vec![true; odd.len()];
        for group in shear::group(&shapes) {
            let count = group.shapes.len() as f64;
            let places = group.shapes.iter().map(|&(i, way)| odd[i].ways()[way].1);
            let origin = places.fold([0.0; 3], |sum, place| along(sum, place, 1.0 / count));
            let id = self.parent(origin, &group.parent);
            for (i, way) in group.shapes {
                alone[i] = false;
                let (axes, place) = odd[i].ways()[way];
                self.child(
                    id,
                    &group.parent,
                    sub(place, origin),
                    axes,
                    way,
                    odd[i].color,
                );
            }
        }
        for (odd, _) in odd.iter().zip(alone).filter(|(_, alone)| *alone) {
            let facing = normal(odd.exact);
            let front = facing.map(|c| c / length(facing));
            self.halves(odd.exact, front, odd.color);
        }
    }

    fn parent(&mut self, position: Vector, parent: &Parent) -> usize {
        let id = self.blocks.len() + 1;
        let [right, up, forward] = parent.axes;
        self.blocks.push(Block {
            name: format!("Shear{id}"),
            object_id: id,
            parent_id: ROOT,
            position: position.into(),
            rotation: euler_angles(right, up, forward).into(),
            scale: parent.scale.into(),
            block_type: block::EMPTY,
            properties: None,
        });
        id
    }

    /// A triangle under the parent that shears it. `offset` is from the parent.
    fn child(
        &mut self,
        id: usize,
        parent: &Parent,
        offset: Vector,
        axes: Axes,
        way: usize,
        color: Color,
    ) {
        let (mut x, mut y) = (parent.inverse(axes.x), parent.inverse(axes.y));
        let mut position = parent.inverse(offset);
        // What is missing to a right angle is taken from the side that moves less by it. Half of
        // it goes to either end.
        let lean = dot(x, y);
        let (by_x, by_y) = (lean / dot(x, x), lean / dot(y, y));
        // Where the middle of the mesh is, seen from its pivot.
        let [middle_x, middle_y] = if way < 3 { [0.0, 0.0] } else { [-0.5, -0.5] };
        if by_x.abs() * length(axes.x) <= by_y.abs() * length(axes.y) {
            position = along(position, x, middle_y * by_x);
            y = along(y, x, -by_x);
        } else {
            position = along(position, y, middle_x * by_y);
            x = along(x, y, -by_y);
        }
        let (width, height) = (length(x), length(y));
        let (right, up) = (x.map(|c| c / width), y.map(|c| c / height));
        let shape = if way < 3 { "Triangle" } else { "Triangle90" };
        let axes = [right, up, cross(right, up)];
        self.block(shape, position, axes, [width, height, 1.0], color);
        if let Some(block) = self.blocks.last_mut() {
            block.parent_id = id;
        }
    }

    /// A right angle at `corner`; the front is where `corner`, `a`, `b` turn around.
    fn right_angled(
        &mut self,
        corner: Vector,
        a: Vector,
        b: Vector,
        front: Vector,
        color: Color,
    ) -> bool {
        let up = sub(a, corner);
        let (height, width) = (length(up), length(sub(b, corner)));
        if height < MIN_LEG || width < MIN_LEG {
            return false;
        }
        // The game's `Triangle90` mesh has its right angle at (0, -1, 0), a leg up to its pivot,
        // a leg to -x, and faces +z.
        let up = up.map(|c| c / height);
        let right = cross(up, front);
        // The legs move out by `edge`, the slope by as much, and the leg up also over the gap.
        let edge = overlap(height.min(width), height.hypot(width), color);
        let gap = if edge > 0.0 {
            RIGHT_ANGLE_GAP * width
        } else {
            0.0
        };
        let grown = 1.0
            + edge * height.hypot(width) / (width * height)
            + (edge + gap) / width
            + edge / height;
        let corner = along(along(corner, right, edge + gap), up, -edge);
        let (width, height) = (width * grown, height * grown);
        let top = along(corner, up, height);
        let shape = if self.solid {
            "Triangle90Solid"
        } else {
            "Triangle90"
        };
        self.block(shape, top, [right, up, front], [width, height, 1.0], color);
        true
    }

    /// `axes` are the shape's right, up and forward.
    fn block(
        &mut self,
        shape: &'static str,
        position: Vector,
        axes: [Vector; 3],
        scale: Vector,
        color: Color,
    ) {
        let id = self.blocks.len() + 1;
        let [red, green, blue, alpha] = color.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
        let [right, up, forward] = axes;
        self.blocks.push(Block {
            name: format!("{shape}{id}"),
            object_id: id,
            parent_id: ROOT,
            position: position.into(),
            rotation: euler_angles(right, up, forward).into(),
            scale: scale.into(),
            block_type: block::PRIMITIVE,
            properties: Some(Properties {
                primitive_type: shape,
                color: format!("#{red:02X}{green:02X}{blue:02X}{alpha:02X}"),
                primitive_flags: SOLID_AND_VISIBLE,
            }),
        });
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use rand::rngs::StdRng;
    use rand::{Rng, SeedableRng};

    use super::*;
    use crate::editor::scene::Scene;
    use crate::files::schematic::Schematic;
    use crate::math::transform::Transform;
    use crate::{Content, PlacedKind};

    const OPTIONS: Options = Options {
        scale: 1.0,
        flip: false,
        solid: false,
    };

    const CUBE: &str = "v -1 -1 1\nv -1 1 1\nv -1 -1 -1\nv -1 1 -1\nv 1 -1 1\nv 1 1 1\n\
        v 1 -1 -1\nv 1 1 -1\nf 1 2 4 3\nf 3 4 8 7\nf 7 8 6 5\nf 5 6 2 1\nf 3 7 5 1\nf 8 4 2 6\n";

    struct Part {
        shape: i32,
        /// The outline in winding order seen from the front.
        corners: Vec<Vector>,
        color: [f32; 4],
    }

    /// What the schematic places, with the vertices of the game's meshes, in world space.
    fn placed(imported: &Imported) -> Vec<Part> {
        let mut skipped = BTreeMap::new();
        let root = Transform::new([0.0; 3], [0.0, 0.0, 0.0, 1.0], [1.0; 3]);
        let mut scene = Scene::new(root);
        Schematic::parse(&imported.json).unwrap().place(
            root,
            0,
            |visit| scene.add(&visit, true, true),
            &mut skipped,
        );
        scene.start();
        let out = scene.placements(0);
        assert!(skipped.is_empty());
        assert_eq!(out.len(), imported.primitives);
        // As a client puts them together: a toy under its parent, or by itself.
        let mut transforms: Vec<Transform> = Vec::new();
        for p in &out {
            transforms.push(match p.local {
                Some(l) => {
                    transforms[p.parent.unwrap()].turned_child(l.position, l.rotation, l.scale)
                }
                None => Transform::new(p.position, p.rotation, p.scale),
            });
        }
        out.iter()
            .zip(transforms)
            .filter(|(p, _)| {
                !matches!(
                    p.content,
                    Content::Toy(PlacedKind::Primitive { flags: 0, .. })
                )
            })
            .map(|(p, transform)| {
                let Content::Toy(PlacedKind::Primitive { color, shape, .. }) = p.content else {
                    panic!("not a primitive");
                };
                let mesh: &[[f32; 3]] = match shape {
                    // The cube's front.
                    3 => &[
                        [-0.5, -0.5, 0.5],
                        [0.5, -0.5, 0.5],
                        [0.5, 0.5, 0.5],
                        [-0.5, 0.5, 0.5],
                    ],
                    5 => &[
                        [-0.5, -0.5, 0.0],
                        [-0.5, 0.5, 0.0],
                        [0.5, 0.5, 0.0],
                        [0.5, -0.5, 0.0],
                    ],
                    7 | 8 => &[[0.5, -0.5, 0.0], [0.0, 0.5, 0.0], [-0.5, -0.5, 0.0]],
                    9 | 10 => &[[-0.0005, -1.0, 0.0], [0.0, 0.0001, 0.0], [-1.0, -1.0, 0.0]],
                    other => panic!("shape {other}"),
                };
                Part {
                    shape,
                    corners: mesh
                        .iter()
                        .map(|v| transform.point(*v).map(f64::from))
                        .collect(),
                    color,
                }
            })
            .collect()
    }

    /// The area of a flat outline, along its normal.
    fn area(corners: &[Vector]) -> Vector {
        (1..corners.len() - 1).fold([0.0; 3], |sum, i| {
            along(sum, normal([corners[0], corners[i], corners[i + 1]]), 0.5)
        })
    }

    fn shapes(parts: &[Part]) -> Vec<i32> {
        parts.iter().map(|p| p.shape).collect()
    }

    /// Imports one face and checks that its parts fill it exactly, facing its way.
    fn check_face(face: &[Vector], options: Options) -> Vec<Part> {
        let mut obj: String = face
            .iter()
            .map(|[x, y, z]| format!("v {x} {y} {z}\n"))
            .collect();
        obj.push('f');
        for i in 1..=face.len() {
            obj.push_str(&format!(" {i}/{i}/1"));
        }
        let parts = placed(&import(&obj, "", options).unwrap());
        let expected = area(face);
        let front = expected.map(|c| c / length(expected));
        // Every point of the face is behind a part, seams and edges included.
        let corners: Vec<usize> = (0..face.len()).collect();
        for [a, b, c] in triangulate(&corners, face) {
            for (i, j) in (0..=40).flat_map(|i| (0..=40 - i).map(move |j| (i, j))) {
                let (u, v) = (f64::from(i) / 40.0, f64::from(j) / 40.0);
                let point = along(
                    along(face[a], sub(face[b], face[a]), u),
                    sub(face[c], face[a]),
                    v,
                );
                let covered = parts.iter().any(|part| {
                    let n = part.corners.len();
                    (0..n).all(|k| {
                        let edge = [part.corners[k], part.corners[(k + 1) % n], point];
                        dot(normal(edge), front) > 0.0
                    })
                });
                assert!(covered, "{face:?}: a gap at {point:?}");
            }
        }
        // Nothing reaches out of it by more than the overlap.
        let extra = parts.iter().map(|p| length(area(&p.corners))).sum::<f64>() - length(expected);
        assert!((0.0..0.01).contains(&extra), "{face:?}: {extra}");
        for part in &parts {
            assert!(
                dot(area(&part.corners), front) > 0.0,
                "{face:?}: inside out"
            );
            for corner in &part.corners {
                assert!(dot(sub(*corner, face[0]), front).abs() < 1e-4, "{face:?}");
            }
        }
        parts
    }

    #[test]
    fn every_triangle_is_filled_and_faces_its_way() {
        // Every orientation, including ones that look straight up and down.
        let faces = [
            [[0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [1.0, 2.0, 0.0]],
            [[0.0, 0.0, 0.0], [1.0, 2.0, 0.0], [4.0, 0.0, 0.0]],
            [[0.0, 1.0, 0.0], [3.0, 1.0, 0.0], [0.5, 1.0, 2.0]],
            [[0.0, 1.0, 0.0], [0.5, 1.0, 2.0], [3.0, 1.0, 0.0]],
            [[1.0, 2.0, 3.0], [-2.0, 0.5, 1.0], [0.3, -1.0, 4.0]],
            // Almost, but not quite, isosceles.
            [[0.0, 0.0, 0.0], [0.0695, 0.0, 0.0], [0.0344, 0.0354, 0.0]],
        ];
        for face in faces {
            for solid in [false, true] {
                let parts = check_face(&face, Options { solid, ..OPTIONS });
                assert_eq!(shapes(&parts), if solid { [10, 10] } else { [9, 9] });
            }
        }
    }

    #[test]
    fn simple_shapes_take_one_primitive() {
        let turned = |[x, y]: [f64; 2]| [x * 0.6, y, x * 0.8];
        let cases: [(&[[f64; 2]], i32, i32); 4] = [
            (&[[0.0, 0.0], [3.0, 0.0], [3.0, 2.0], [0.0, 2.0]], 5, 3),
            // Its base is the shortest side.
            (&[[-1.0, 0.0], [1.0, 0.0], [0.0, 5.0]], 7, 8),
            (&[[-2.0, 0.0], [2.0, 0.0], [0.0, 1.0]], 7, 8),
            (&[[0.0, 0.0], [3.0, 0.0], [0.0, 2.0]], 9, 10),
        ];
        for (face, flat, solid) in cases {
            let mut face: Vec<Vector> = face.iter().map(|p| turned(*p)).collect();
            for _ in 0..2 {
                assert_eq!(shapes(&check_face(&face, OPTIONS)), [flat]);
                let options = Options {
                    solid: true,
                    ..OPTIONS
                };
                assert_eq!(shapes(&check_face(&face, options)), [solid]);
                face.reverse();
            }
        }
    }

    #[test]
    fn concave_faces_keep_their_notch() {
        // An L: cut from its first corner, it would cover the notch.
        let l = [
            [2.0, 0.0, 0.0],
            [2.0, 1.0, 0.0],
            [1.0, 1.0, 0.0],
            [1.0, 3.0, 0.0],
            [0.0, 3.0, 0.0],
            [0.0, 0.0, 0.0],
        ];
        for start in 0..l.len() {
            let mut face = l;
            face.rotate_left(start);
            let parts = check_face(&face, OPTIONS);
            for part in parts {
                let n = part.corners.len() as f64;
                let center = part
                    .corners
                    .iter()
                    .fold([0.0; 3], |sum, c| along(sum, *c, 1.0 / n));
                assert!(center[0] < 1.0 || center[1] < 1.0, "covers the notch");
            }
        }
    }

    #[test]
    fn a_cube_is_six_outward_quads() {
        let triangulated: String = CUBE
            .lines()
            .map(|line| match line.strip_prefix("f ") {
                Some(face) => {
                    let c: Vec<_> = face.split(' ').collect();
                    format!(
                        "f {} {} {}\nf {} {} {}\n",
                        c[0], c[1], c[2], c[0], c[2], c[3]
                    )
                }
                None => format!("{line}\n"),
            })
            .collect();
        for (obj, flip, solid) in [
            (CUBE, false, false),
            (CUBE, true, false),
            (CUBE, true, true),
            (&triangulated, true, false),
        ] {
            let options = Options {
                scale: 0.5,
                flip,
                solid,
            };
            let imported = import(obj, "", options).unwrap();
            assert_eq!((imported.triangles, imported.quads), (12, 6));
            let parts = placed(&imported);
            assert_eq!(shapes(&parts), [if solid { 3 } else { 5 }; 6]);
            for part in parts {
                let out = area(&part.corners);
                assert!((length(out) - 1.0).abs() < 0.01);
                let out = out.map(|c| c / length(out));
                for corner in part.corners {
                    assert!((dot(corner, out) - 0.5).abs() < 1e-5, "{corner:?} {out:?}");
                }
            }
        }
    }

    #[test]
    fn colors_split_quads_and_follow_blender() {
        assert_eq!(
            material_file("mtllib folder\\my box.mtl\n"),
            Some("my box.mtl")
        );
        let obj = "v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nusemtl Glass\nf 1 2 3\n\
                   usemtl Missing\nf 1 3 4\n";
        let mtl = "newmtl Glass\nTr 0.6\nKd 0.5 0 1\n";
        let color = |mtl: &str| {
            let parts = placed(&import(obj, mtl, OPTIONS).unwrap());
            assert_eq!(parts.len(), 2);
            assert!((parts[1].color[0] - 0.8).abs() < 0.01);
            parts[0].color.map(|c| (c * 255.0).round() as u8)
        };
        assert_eq!(color(mtl), [128, 0, 255, 102]);
        // Linear 0.5 is sRGB 188.
        let mtl = "# Blender 5.3.1 MTL File: 'None'\nnewmtl Glass\nKd 0.5 0 1\nd 0.4\n";
        assert_eq!(color(mtl), [188, 0, 255, 102]);
    }

    #[test]
    fn narrow_and_transparent_shapes_stay_in_place() {
        let reach = |mtl: &str, x: f64| {
            let obj = format!("v 0 0 0\nv {x} 0 0\nv 0 0.002 0\nusemtl M\nf 1 2 3\n");
            let parts = placed(&import(&obj, mtl, OPTIONS).unwrap());
            let corners = parts.iter().flat_map(|p| &p.corners);
            corners.map(|c| c[0] - x).fold(f64::MIN, f64::max)
        };
        assert!((1e-4..0.004).contains(&reach("", 2.0)));
        // The game's mesh itself is 0.01% too long.
        assert!(reach("newmtl M\nd 0.5\n", 2.0).abs() < 3e-4);
    }

    #[test]
    fn many_odd_triangles_share_their_parents() {
        // A bumpy sheet: no two triangles alike, none of a shape the game has.
        let mut rng = StdRng::seed_from_u64(3);
        let side = 13;
        let mut obj = String::new();
        for (x, z) in (0..side).flat_map(|x| (0..side).map(move |z| (x, z))) {
            let mut near = |v: i32| f64::from(v) * 0.1 + rng.gen_range(-0.03..0.03);
            let (x, y, z) = (near(x), near(0), near(z));
            obj.push_str(&format!("v {x} {y} {z}\n"));
        }
        for (x, z) in (0..side - 1).flat_map(|x| (0..side - 1).map(move |z| (x, z))) {
            let a = x * side + z + 1;
            obj.push_str(&format!("f {a} {} {}\n", a + 1, a + side + 1));
            obj.push_str(&format!("f {a} {} {}\n", a + side + 1, a + side));
        }
        let imported = import(&obj, "", OPTIONS).unwrap();
        assert_eq!((imported.triangles, imported.skipped), (288, 0));
        // Two for each before.
        assert!(imported.primitives < 370, "{}", imported.primitives);
        assert_eq!(import(&obj, "", OPTIONS).unwrap().json, imported.json);

        let parts = placed(&imported);
        let (vertices, triangles) = read(&obj, "", OPTIONS).unwrap();
        for triangle in &triangles {
            let [a, b, c] = triangle.corners.map(|i| vertices[i]);
            let front = normal([a, b, c]);
            let front = front.map(|v| v / length(front));
            for (i, j) in (0..=8).flat_map(|i| (0..=8 - i).map(move |j| (i, j))) {
                let (u, v) = (f64::from(i) / 8.0, f64::from(j) / 8.0);
                let point = along(along(a, sub(b, a), u), sub(c, a), v);
                let covered = parts.iter().any(|part| {
                    let n = part.corners.len();
                    dot(sub(part.corners[0], point), front).abs() < 1e-4
                        && (0..n).all(|k| {
                            let edge = [part.corners[k], part.corners[(k + 1) % n], point];
                            dot(normal(edge), front) > 0.0
                        })
                });
                assert!(covered, "a gap at {point:?}");
            }
        }
        let area_of = |corners: &[Vector]| length(area(corners));
        let made: f64 = parts.iter().map(|p| area_of(&p.corners)).sum();
        let mesh: f64 = triangles
            .iter()
            .map(|t| area_of(&t.corners.map(|i| vertices[i])))
            .sum();
        assert!((1.0..1.01).contains(&(made / mesh)), "{made} for {mesh}");
    }

    #[test]
    fn broken_meshes_are_refused() {
        for bad in [
            "",
            "v 1 2\n",
            "v 0 0 nan\n",
            "v 0 0 0\nf 1 2 3\n",
            "f 0 0 0\n",
            "v 1 1 1\nf 1 1 1 1\n",
        ] {
            assert!(import(bad, "", OPTIONS).is_err(), "{bad:?}");
        }
        let line = "v 0 0 0\nv 1 0 0\nv 2 0 0\nv 0 1 0\nf 1 2 3\nf 1 2 4\n";
        assert_eq!(import(line, "", OPTIONS).unwrap().skipped, 1);
    }
}
