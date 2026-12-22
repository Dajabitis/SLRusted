//! `mp objimport`: a Wavefront `.obj` mesh as a schematic of `Triangle90` primitives.
//!
//! The game only has right-angled and isosceles triangles, so each triangle of the mesh is split
//! into two right-angled ones along its longest edge.

use std::collections::HashMap;

use serde_json::{Value, json};

type Vector = [f64; 3];

/// ProjectMER's `ObjTriangleConverter.MaxPrimitives`.
const MAX_PRIMITIVES: usize = 20_000;
/// `ObjTriangleConverter.MinLeg`: thinner triangles are left out.
const MIN_LEG: f64 = 0.0005;
/// The colour of faces without a material.
const DEFAULT_COLOR: Vector = [0.8; 3];
/// `BlockType.Primitive`.
const PRIMITIVE_BLOCK: i32 = 1;
/// `PrimitiveFlags.Collidable | PrimitiveFlags.Visible`.
const SOLID_AND_VISIBLE: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    pub scale: f64,
    /// Mirrors x: `.obj` files are right-handed, Unity is left-handed.
    pub flip: bool,
    /// Uses `Triangle90Solid`, which is 5 cm thick, instead of the flat `Triangle90`.
    pub solid: bool,
}

pub struct Imported {
    pub json: String,
    pub triangles: usize,
    pub primitives: usize,
    pub skipped: usize,
}

fn sub(a: Vector, b: Vector) -> Vector {
    std::array::from_fn(|i| a[i] - b[i])
}

fn along(a: Vector, d: Vector, t: f64) -> Vector {
    std::array::from_fn(|i| a[i] + d[i] * t)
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

/// Diffuse colours (`Kd`) by material name.
fn materials(mtl: &str) -> HashMap<&str, Vector> {
    let mut colors = HashMap::new();
    let mut name = None;
    for line in mtl.lines() {
        let words: Vec<_> = line.split_whitespace().collect();
        match (words.as_slice(), name) {
            (["newmtl", material, ..], _) => name = Some(*material),
            (["Kd", rest @ ..], Some(material)) => {
                if let Some(color) = numbers(rest) {
                    colors.insert(material, color);
                }
            }
            _ => {}
        }
    }
    colors
}

struct Writer {
    options: Options,
    blocks: Vec<Value>,
}

pub fn import(obj: &str, mtl: &str, options: Options) -> Result<Imported, String> {
    let colors = materials(mtl);
    let mut color = DEFAULT_COLOR;
    let mut vertices: Vec<Vector> = Vec::new();
    let mut writer = Writer {
        options,
        blocks: Vec::new(),
    };
    let (mut triangles, mut skipped) = (0, 0);
    for (line, text) in obj.lines().enumerate() {
        let words: Vec<_> = text.split_whitespace().collect();
        match words.as_slice() {
            ["v", rest @ ..] => {
                let [x, y, z] =
                    numbers(rest).ok_or_else(|| format!("line {}: bad vertex", line + 1))?;
                let x = if options.flip { -x } else { x };
                vertices.push([x, y, z].map(|c| c * options.scale));
            }
            ["usemtl", name, ..] => color = colors.get(name).copied().unwrap_or(DEFAULT_COLOR),
            ["f", corners @ ..] if corners.len() >= 3 => {
                // 1-based; negative indices count back from the last vertex.
                let corners: Option<Vec<Vector>> = corners
                    .iter()
                    .map(|corner| {
                        let index: i64 = corner.split('/').next()?.parse().ok()?;
                        let index = if index > 0 {
                            index - 1
                        } else {
                            index.checked_add(i64::try_from(vertices.len()).ok()?)?
                        };
                        vertices.get(usize::try_from(index).ok()?).copied()
                    })
                    .collect();
                let corners =
                    corners.ok_or_else(|| format!("line {}: bad vertex index", line + 1))?;
                for pair in corners[1..].windows(2) {
                    // Mirroring turns the faces inside out; the other order turns them back.
                    let (b, c) = if options.flip {
                        (pair[1], pair[0])
                    } else {
                        (pair[0], pair[1])
                    };
                    triangles += 1;
                    if !writer.triangle([corners[0], b, c], color) {
                        skipped += 1;
                    }
                    if writer.blocks.len() > MAX_PRIMITIVES {
                        return Err(format!(
                            "The mesh needs more than {MAX_PRIMITIVES} primitives. Simplify it \
                             (e.g. Blender's Decimate modifier) and try again."
                        ));
                    }
                }
            }
            _ => {}
        }
    }
    if writer.blocks.is_empty() {
        return Err("The mesh has no faces.".to_owned());
    }
    let primitives = writer.blocks.len();
    Ok(Imported {
        json: json!({ "RootObjectId": 0, "Blocks": writer.blocks }).to_string(),
        triangles,
        primitives,
        skipped,
    })
}

impl Writer {
    fn triangle(&mut self, corners: [Vector; 3], color: Vector) -> bool {
        let edge = |i: usize| length(sub(corners[(i + 1) % 3], corners[i]));
        let longest = (0..3).fold(0, |best, i| if edge(i) > edge(best) { i } else { best });
        let [p, q, r] = std::array::from_fn(|i| corners[(longest + i) % 3]);
        let base = sub(q, p);
        let normal = cross(base, sub(r, p));
        if length(base) < MIN_LEG || length(normal) == 0.0 {
            return false;
        }
        let foot = along(p, base, dot(sub(r, p), base) / dot(base, base));
        let first = self.right_angled(foot, q, r, color);
        let second = self.right_angled(foot, r, p, color);
        first || second
    }

    /// A right angle at `corner`; the front is where `corner`, `a`, `b` turn around the normal.
    fn right_angled(&mut self, corner: Vector, a: Vector, b: Vector, color: Vector) -> bool {
        let (up, left) = (sub(a, corner), sub(b, corner));
        let (height, width) = (length(up), length(left));
        if height < MIN_LEG || width < MIN_LEG {
            return false;
        }
        // The game's `Triangle90` mesh has its right angle at (0, -1, 0), a leg up to its pivot,
        // a leg to -x, and faces +z.
        let up = up.map(|c| c / height);
        let right = left.map(|c| -c / width);
        let rotation = euler_angles(right, up, cross(right, up));
        let vector = |[x, y, z]: Vector| json!({ "x": x as f32, "y": y as f32, "z": z as f32 });
        let id = self.blocks.len() + 1;
        let [red, green, blue] = color.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
        self.blocks.push(json!({
            "Name": format!("Tri{}", id - 1),
            "ObjectId": id,
            "ParentId": 0,
            "Position": vector(a),
            "Rotation": vector(rotation),
            "Scale": vector([width, height, 1.0]),
            "BlockType": PRIMITIVE_BLOCK,
            "Properties": {
                "PrimitiveType": if self.options.solid { "Triangle90Solid" } else { "Triangle90" },
                "Color": format!("#{red:02X}{green:02X}{blue:02X}FF"),
                "PrimitiveFlags": SOLID_AND_VISIBLE,
            },
        }));
        true
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::schematic::Schematic;
    use crate::transform::Transform;
    use crate::{Content, PlacedKind};

    const OPTIONS: Options = Options {
        scale: 1.0,
        flip: false,
        solid: false,
    };

    /// The placed triangles' corners (right angle, up, left), in world space, and their colours.
    fn placed(imported: &Imported) -> Vec<([Vector; 3], [f32; 4])> {
        let mut out = Vec::new();
        let mut skipped = BTreeMap::new();
        Schematic::parse(&imported.json).unwrap().place(
            Transform::new([0.0; 3], [0.0, 0.0, 0.0, 1.0], [1.0; 3]),
            &mut out,
            &mut skipped,
        );
        assert!(skipped.is_empty());
        out.iter()
            .map(|p| {
                let Content::Toy(PlacedKind::Primitive { color, .. }) = p.content else {
                    panic!("not a primitive");
                };
                let transform = Transform::new(p.position, p.rotation, p.scale);
                // The vertices of the game's mesh, in its winding order.
                let corners = [[0.0, -1.0, 0.0], [0.0; 3], [-1.0, -1.0, 0.0]]
                    .map(|v| transform.point(v).map(f64::from));
                (corners, color)
            })
            .collect()
    }

    fn area([a, b, c]: [Vector; 3]) -> Vector {
        cross(sub(b, a), sub(c, a)).map(|v| v / 2.0)
    }

    #[test]
    fn triangles_cover_the_mesh_and_face_its_way() {
        // Every orientation, including ones that look straight up and down.
        let faces = [
            [[0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [1.0, 2.0, 0.0]],
            [[0.0, 0.0, 0.0], [1.0, 2.0, 0.0], [4.0, 0.0, 0.0]],
            [[0.0, 1.0, 0.0], [3.0, 1.0, 0.0], [0.5, 1.0, 2.0]],
            [[0.0, 1.0, 0.0], [0.5, 1.0, 2.0], [3.0, 1.0, 0.0]],
            [[1.0, 2.0, 3.0], [-2.0, 0.5, 1.0], [0.3, -1.0, 4.0]],
            [[5.0, 0.0, 0.0], [5.0, 1.0, 0.0], [5.0, 0.0, 1.0]],
        ];
        for face in faces {
            let mut obj: String = face
                .iter()
                .map(|[x, y, z]| format!("v {x} {y} {z}\n"))
                .collect();
            obj.push_str("f 1/1/1 2//2 -1\n");
            let parts = placed(&import(&obj, "", OPTIONS).unwrap());
            assert!((1..=2).contains(&parts.len()));
            let total = parts.iter().fold([0.0; 3], |sum, (corners, _)| {
                along(sum, area(*corners), 1.0)
            });
            let expected = area(face);
            assert!(length(sub(total, expected)) < 1e-4, "{face:?}: {total:?}");
            let normal = expected.map(|c| c / length(expected));
            for (corners, _) in parts {
                assert!(dot(area(corners), normal) > 0.0, "{face:?} is inside out");
                for corner in corners {
                    // Inside the face: the three triangles it makes with the edges fill it.
                    let around: f64 = (0..3)
                        .map(|i| length(area([corner, face[i], face[(i + 1) % 3]])))
                        .sum();
                    assert!((around - length(expected)).abs() < 1e-4, "{face:?}");
                }
            }
        }
    }

    #[test]
    fn flipping_mirrors_x_and_keeps_faces_outward() {
        let obj = "v 0 0 0\nv 2 0 0\nv 0 2 0\nf 1 2 3\n";
        let options = Options {
            scale: 0.5,
            flip: true,
            solid: true,
        };
        let imported = import(obj, "", options).unwrap();
        assert!(imported.json.contains("Triangle90Solid"));
        let total = placed(&imported)
            .iter()
            .fold([0.0; 3], |sum, (corners, _)| {
                assert!(corners.iter().all(|c| c[0] < 1e-6));
                along(sum, area(*corners), 1.0)
            });
        assert!(length(sub(total, [0.0, 0.0, 0.5])) < 1e-5, "{total:?}");
    }

    #[test]
    fn quads_take_their_material_color() {
        let obj = "mtllib folder\\my box.mtl\nv 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\n\
                   usemtl Red\nf 1 2 3 4\nusemtl Missing\nf 1 2 3\n";
        assert_eq!(material_file(obj), Some("my box.mtl"));
        let imported = import(obj, "newmtl Red\nNs 10\nKd 1 0 0\n", OPTIONS).unwrap();
        assert_eq!(imported.triangles, 3);
        let parts = placed(&imported);
        assert_eq!(parts[0].1, [1.0, 0.0, 0.0, 1.0]);
        assert!((parts.last().unwrap().1[0] - 0.8).abs() < 0.01);
    }

    #[test]
    fn broken_meshes_are_refused() {
        for bad in [
            "",
            "v 1 2\n",
            "v 0 0 nan\n",
            "v 0 0 0\nf 1 2 3\n",
            "f 0 0 0\n",
        ] {
            assert!(import(bad, "", OPTIONS).is_err(), "{bad:?}");
        }
        let line = "v 0 0 0\nv 1 0 0\nv 2 0 0\nv 0 1 0\nf 1 2 3\nf 1 2 4\n";
        assert_eq!(import(line, "", OPTIONS).unwrap().skipped, 1);
    }
}
