//! `colliders.json` (from `tools/asset-extract`): collider data per prefab, turned into meshes
//! and placed where the map generator put the prefabs.

use std::collections::HashMap;
use std::path::Path;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::Deserialize;

use crate::math::{Affine, Vec3, add, cross, dot, scale, sub};
use crate::{Layers, PhysicsWorld, TriangleMesh};

/// Heightmap samples per terrain triangle edge (the surface terrain is 1025² at 14 cm).
const TERRAIN_STEP: usize = 4;
/// `TerrainData.kMaxHeight`.
const TERRAIN_MAX_HEIGHT: f32 = 32766.0;
const SPHERE_SEGMENTS: usize = 12;
const SPHERE_RINGS: usize = 8;

#[derive(Debug, thiserror::Error)]
pub enum DataError {
    #[error("{0}: {1}")]
    Io(String, std::io::Error),
    #[error("{0}: {1}")]
    Json(String, serde_json::Error),
    #[error("{0}")]
    Invalid(String),
}

#[derive(Clone, Debug, Deserialize)]
pub struct MeshData {
    pub vertices: String,
    pub indices: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct TerrainData {
    pub resolution: usize,
    pub scale: [f32; 3],
    pub heights: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "shape", rename_all = "lowercase")]
pub enum Shape {
    Box {
        center: Vec3,
        size: Vec3,
    },
    Sphere {
        center: Vec3,
        radius: f32,
    },
    Capsule {
        center: Vec3,
        radius: f32,
        height: f32,
        direction: u8,
    },
    Mesh {
        mesh: usize,
        #[serde(default)]
        convex: bool,
    },
    Terrain {
        terrain: usize,
    },
}

#[derive(Clone, Debug, Deserialize)]
pub struct ColliderData {
    pub layer: u8,
    #[serde(default)]
    pub trigger: bool,
    /// GameObject to prefab root, 3x4 rows.
    pub matrix: [f32; 12],
    /// The closest `NetworkIdentity` above the collider (hierarchy path).
    pub identity: Option<String>,
    pub path: String,
    #[serde(flatten)]
    pub shape: Shape,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ColliderFile {
    pub layers: Vec<String>,
    pub collision_matrix: Vec<u32>,
    pub meshes: Vec<MeshData>,
    pub terrains: Vec<TerrainData>,
    /// By "room:<mapgen room key>" and "connector:<prefab name>".
    pub prefabs: HashMap<String, Vec<ColliderData>>,
}

impl ColliderFile {
    pub fn load(path: &Path) -> Result<Self, DataError> {
        let name = path.display().to_string();
        let text = std::fs::read_to_string(path).map_err(|e| DataError::Io(name.clone(), e))?;
        serde_json::from_str(&text).map_err(|e| DataError::Json(name, e))
    }
}

fn decode(b64: &str) -> Result<Vec<u8>, DataError> {
    STANDARD
        .decode(b64)
        .map_err(|e| DataError::Invalid(format!("base64: {e}")))
}

fn mesh_from_data(m: &MeshData) -> Result<TriangleMesh, DataError> {
    let v = decode(&m.vertices)?;
    let i = decode(&m.indices)?;
    let floats: Vec<f32> = v
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect();
    let vertices: Vec<Vec3> = floats
        .as_chunks::<3>()
        .0
        .iter()
        .map(|c| [c[0], c[1], c[2]])
        .collect();
    let indices: Vec<u32> = i
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect();
    let triangles = indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|t| [t[0], t[1], t[2]])
        .collect();
    Ok(TriangleMesh::new(vertices, triangles))
}

/// Triangles wound so that their front faces away from `inside(point)`.
fn outward(
    vertices: Vec<Vec3>,
    triangles: Vec<[u32; 3]>,
    inside: impl Fn(Vec3) -> Vec3,
) -> TriangleMesh {
    let triangles = triangles
        .into_iter()
        .map(|[a, b, c]| {
            let (pa, pb, pc) = (
                vertices[a as usize],
                vertices[b as usize],
                vertices[c as usize],
            );
            let centroid = scale(add(add(pa, pb), pc), 1.0 / 3.0);
            let n = cross(sub(pb, pa), sub(pc, pa));
            if dot(n, sub(centroid, inside(centroid))) < 0.0 {
                [a, c, b]
            } else {
                [a, b, c]
            }
        })
        .collect();
    TriangleMesh::new(vertices, triangles)
}

/// A box collider as 12 triangles.
pub fn box_mesh(center: Vec3, size: Vec3) -> TriangleMesh {
    let h = size.map(|s| s.abs() * 0.5);
    let vertices: Vec<Vec3> = (0..8)
        .map(|k| {
            [
                center[0] + if k & 1 == 0 { -h[0] } else { h[0] },
                center[1] + if k & 2 == 0 { -h[1] } else { h[1] },
                center[2] + if k & 4 == 0 { -h[2] } else { h[2] },
            ]
        })
        .collect();
    let faces = [
        [0, 2, 6, 4],
        [1, 3, 7, 5],
        [0, 1, 5, 4],
        [2, 3, 7, 6],
        [0, 1, 3, 2],
        [4, 5, 7, 6],
    ];
    let triangles = faces
        .iter()
        .flat_map(|f| [[f[0], f[1], f[2]], [f[0], f[2], f[3]]])
        .collect();
    outward(vertices, triangles, |_| center)
}

/// A capsule along `axis` (a sphere when `half_segment` is 0) as rings of vertices.
fn capsule_mesh(center: Vec3, radius: f32, half_segment: f32, axis: usize) -> TriangleMesh {
    // Built along y, then the axes are swapped.
    let mut rings: Vec<Vec<Vec3>> = Vec::new();
    for half in [-1.0f32, 1.0] {
        for r in 0..=SPHERE_RINGS / 2 {
            let lat = std::f32::consts::FRAC_PI_2 * (r as f32 / (SPHERE_RINGS / 2) as f32);
            let lat = if half < 0.0 {
                -std::f32::consts::FRAC_PI_2 + lat
            } else {
                lat
            };
            let y = lat.sin() * radius + half * half_segment;
            let ring_r = lat.cos() * radius;
            rings.push(
                (0..SPHERE_SEGMENTS)
                    .map(|s| {
                        let a = std::f32::consts::TAU * s as f32 / SPHERE_SEGMENTS as f32;
                        [a.cos() * ring_r, y, a.sin() * ring_r]
                    })
                    .collect(),
            );
        }
    }
    let swap = |p: Vec3| -> Vec3 {
        match axis {
            0 => [p[1], p[0], p[2]],
            2 => [p[0], p[2], p[1]],
            _ => p,
        }
    };
    let mut vertices = Vec::new();
    let mut triangles = Vec::new();
    for ring in &rings {
        vertices.extend(ring.iter().map(|&p| add(center, swap(p))));
    }
    let n = SPHERE_SEGMENTS as u32;
    for r in 0..rings.len() as u32 - 1 {
        for s in 0..n {
            let a = r * n + s;
            let b = r * n + (s + 1) % n;
            let c = (r + 1) * n + s;
            let d = (r + 1) * n + (s + 1) % n;
            triangles.push([a, b, d]);
            triangles.push([a, d, c]);
        }
    }
    // Outward from the closest point on the segment.
    outward(vertices, triangles, move |p| {
        let local = sub(p, center);
        let along = local[axis].clamp(-half_segment, half_segment);
        let mut c = center;
        c[axis] += along;
        c
    })
}

fn terrain_mesh(t: &TerrainData) -> Result<TriangleMesh, DataError> {
    let raw = decode(&t.heights)?;
    let heights: Vec<i16> = raw
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| i16::from_le_bytes([c[0], c[1]]))
        .collect();
    let res = t.resolution;
    if heights.len() < res * res || res < 2 {
        return Err(DataError::Invalid("terrain heightmap too small".into()));
    }
    let samples: Vec<usize> = (0..res)
        .step_by(TERRAIN_STEP)
        .chain(std::iter::once(res - 1))
        .collect();
    let mut samples = samples;
    samples.dedup();
    let n = samples.len();
    let mut vertices = Vec::with_capacity(n * n);
    // heights[z * resolution + x].
    for &z in &samples {
        for &x in &samples {
            let h = heights[z * res + x] as f32 / TERRAIN_MAX_HEIGHT;
            vertices.push([x as f32 * t.scale[0], h * t.scale[1], z as f32 * t.scale[2]]);
        }
    }
    let mut triangles = Vec::with_capacity((n - 1) * (n - 1) * 2);
    for z in 0..n as u32 - 1 {
        for x in 0..n as u32 - 1 {
            let a = z * n as u32 + x;
            let b = a + 1;
            let c = a + n as u32;
            let d = c + 1;
            triangles.push([a, c, b]);
            triangles.push([b, c, d]);
        }
    }
    // Facing up.
    Ok(outward(vertices, triangles, |p| [p[0], p[1] - 1.0, p[2]]))
}

/// Builds the collision world from prefabs placed in the world.
pub struct WorldBuilder<'a> {
    data: &'a ColliderFile,
    meshes: Vec<TriangleMesh>,
    /// Shared meshes of `data.meshes`, by index, once built.
    shared: HashMap<usize, usize>,
    terrains: HashMap<usize, usize>,
    placed: Vec<(usize, Affine, u8, bool, u32)>,
}

impl<'a> WorldBuilder<'a> {
    pub fn new(data: &'a ColliderFile) -> Self {
        Self {
            data,
            meshes: Vec::new(),
            shared: HashMap::new(),
            terrains: HashMap::new(),
            placed: Vec::new(),
        }
    }

    /// Places a prefab's colliders at a position and rotation. `group` gives the group of each
    /// collider (0 for always on). Returns false for an unknown prefab.
    pub fn add_prefab(
        &mut self,
        key: &str,
        position: Vec3,
        rotation: [f32; 4],
        mut group: impl FnMut(&ColliderData) -> u32,
    ) -> Result<bool, DataError> {
        let Some(colliders) = self.data.prefabs.get(key) else {
            return Ok(false);
        };
        let root = Affine::from_pose(position, rotation);
        for c in colliders {
            let local = Affine::from_rows(&c.matrix);
            let mut transform = root.then(&local);
            let mesh = match &c.shape {
                Shape::Box { center, size } => self.push(box_mesh(*center, *size)),
                Shape::Sphere { center, radius } => {
                    self.push(capsule_mesh(*center, *radius, 0.0, 1))
                }
                Shape::Capsule {
                    center,
                    radius,
                    height,
                    direction,
                } => {
                    let half_segment = (height * 0.5 - radius).max(0.0);
                    self.push(capsule_mesh(
                        *center,
                        *radius,
                        half_segment,
                        (*direction as usize).min(2),
                    ))
                }
                Shape::Mesh { mesh, .. } => match self.shared.get(mesh) {
                    Some(&m) => m,
                    None => {
                        let data =
                            self.data.meshes.get(*mesh).ok_or_else(|| {
                                DataError::Invalid(format!("mesh {mesh} missing"))
                            })?;
                        let m = self.push(mesh_from_data(data)?);
                        self.shared.insert(*mesh, m);
                        m
                    }
                },
                Shape::Terrain { terrain } => {
                    // Terrains ignore rotation and scale.
                    transform = Affine::translation(transform.point([0.0; 3]));
                    match self.terrains.get(terrain) {
                        Some(&m) => m,
                        None => {
                            let data = self.data.terrains.get(*terrain).ok_or_else(|| {
                                DataError::Invalid(format!("terrain {terrain} missing"))
                            })?;
                            let m = self.push(terrain_mesh(data)?);
                            self.terrains.insert(*terrain, m);
                            m
                        }
                    }
                }
            };
            self.placed
                .push((mesh, transform, c.layer, c.trigger, group(c)));
        }
        Ok(true)
    }

    fn push(&mut self, mesh: TriangleMesh) -> usize {
        self.meshes.push(mesh);
        self.meshes.len() - 1
    }

    pub fn build(self) -> PhysicsWorld {
        let layers = Layers {
            names: self.data.layers.clone(),
            collision_matrix: self.data.collision_matrix.clone(),
        };
        PhysicsWorld::new(layers, self.meshes, self.placed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn primitives_face_outward() {
        let world = PhysicsWorld::new(
            Layers {
                names: vec!["Default".into()],
                collision_matrix: vec![1],
            },
            vec![capsule_mesh([0.0; 3], 0.5, 0.5, 1)],
            vec![(0, Affine::translation([0.0, 0.0, 3.0]), 0, false, 0)],
        );
        let hit = world
            .raycast([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 10.0, 1)
            .unwrap();
        assert!((hit.distance - 2.5).abs() < 0.02, "{hit:?}");
        // The top of the capsule is 1 m above its center.
        let top = world
            .raycast([0.0, 3.0, 3.0], [0.0, -1.0, 0.0], 10.0, 1)
            .unwrap();
        assert!((top.distance - 2.0).abs() < 0.02, "{top:?}");
        let boxed = box_mesh([0.0; 3], [2.0, 2.0, 2.0]);
        assert_eq!(boxed.triangles.len(), 12);
    }

    #[test]
    fn json_shapes() {
        let c: ColliderData = serde_json::from_str(
            r#"{"layer": 27, "trigger": false, "matrix": [1,0,0,0, 0,1,0,0, 0,0,1,0],
                "identity": "Door", "path": "Door/Panel", "shape": "box",
                "center": [0, 1, 0], "size": [1, 2, 0.1]}"#,
        )
        .unwrap();
        assert!(matches!(c.shape, Shape::Box { .. }));
        assert_eq!(c.identity.as_deref(), Some("Door"));
    }
}
