//! Versioned PB2 animation attachment data. The ordinary model-root transform
//! is supplied on the owner thread; the authored attachment is a constant child
//! binding, proven against all model Animator clips by the extraction tool.
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    path::Path,
};

use super::pb2_pose::Pose;
use crate::geometry::{Vec3, add, length, multiply, normalize_quaternion, rotate, scale, sub};
use serde::Deserialize;

const VERSION: &str = "15.0.0-public-beta-2-78f82a89";
const BUILD: u32 = 27538155;
const RESOURCES: &str = "17ec0ebb3f6ce8b9143e0e5a49ecb14bc0d1d1376dfa7c05c48fe30d6dbc5500";
const ASSEMBLY: &str = "06ddfa991973e17487e5382d1010c524a4d0e4200ebce5d5a4064c8ee470e0f2";

#[derive(Deserialize)]
struct Source {
    format: String,
    version: String,
    build: u32,
    source_sha256: BTreeMap<String, String>,
}

impl Source {
    fn valid(&self, format: &str) -> bool {
        self.format == format
            && self.version == VERSION
            && self.build == BUILD
            && self.source_sha256.len() == 2
            && self
                .source_sha256
                .get("resources.assets")
                .is_some_and(|s| s == RESOURCES)
            && self
                .source_sha256
                .get("Managed/Northwood.SCPSL.dll")
                .is_some_and(|s| s == ASSEMBLY)
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
struct Transform {
    id: i64,
    file: String,
    pos: Vec3,
    rot: [f32; 4],
    scale: Vec3,
}

#[derive(Clone, Copy, Deserialize)]
struct RelativePose {
    position: Vec3,
    rotation: [f32; 4],
    scale: f32,
}

#[derive(Deserialize)]
struct Clip {
    id: i64,
    start: f32,
    stop: f32,
    sample_rate: f32,
    attachment_transform_curves: u32,
}

#[derive(Deserialize)]
struct AttachmentFile {
    #[serde(flatten)]
    source: Source,
    scope: String,
    automatic_root_motion: bool,
    constant_in_all_controller_clips: bool,
    world_motion_requires_model_transform: bool,
    controller_clip_references: usize,
    clips: Vec<Clip>,
    model_root_bind: Transform,
    attachment_chain: Vec<Transform>,
    model_relative_pose: RelativePose,
}

#[derive(Deserialize)]
struct Pause {
    #[serde(rename = "_pauseDragging")]
    dragging: u8,
    #[serde(rename = "_pauseModelTracking")]
    tracking: u8,
}

#[derive(Deserialize)]
struct Pounce {
    path: Vec<Transform>,
}

#[derive(Deserialize)]
struct PoseFile {
    #[serde(flatten)]
    source: Source,
    simulator: Vec<Transform>,
    animator: Vec<Transform>,
    pause: Pause,
    pounce_attachments: Vec<Pounce>,
    native_components: Vec<serde_json::Value>,
}

fn unit(q: [f32; 4]) -> bool {
    let n = q.iter().map(|x| x * x).sum::<f32>();
    n.is_finite() && (n - 1.0).abs() <= 1e-4
}

fn valid_pose(p: Pose) -> bool {
    p.position.into_iter().all(f32::is_finite) && unit(p.rotation)
}

fn compose(chain: &[Transform]) -> Option<RelativePose> {
    let mut result = RelativePose {
        position: [0.; 3],
        rotation: [0., 0., 0., 1.],
        scale: 1.,
    };
    let mut ids = BTreeSet::new();
    for t in chain {
        if t.file != "resources.assets"
            || !ids.insert(t.id)
            || !unit(t.rot)
            || !t.pos.into_iter().all(f32::is_finite)
            || !t
                .scale
                .into_iter()
                .all(|v| v.is_finite() && v > 0. && (v - t.scale[0]).abs() <= 1e-6)
        {
            return None;
        }
        result.position = add(
            result.position,
            rotate(result.rotation, scale(t.pos, result.scale)),
        );
        result.rotation = normalize_quaternion(multiply(result.rotation, t.rot));
        result.scale *= t.scale[0];
    }
    (valid_pose(Pose {
        position: result.position,
        rotation: result.rotation,
    }) && result.scale.is_finite())
    .then_some(result)
}

fn near_rotation(a: [f32; 4], b: [f32; 4]) -> bool {
    unit(a)
        && unit(b)
        && (1.0 - a.iter().zip(b).map(|(x, y)| x * y).sum::<f32>().abs()).abs() < 1e-5
}

pub struct Prefab {
    model_bind: RelativePose,
    attachment: RelativePose,
    initial: Pose,
    pub(crate) pause_drag: bool,
}

impl Prefab {
    pub fn load(world: &Path) -> io::Result<Self> {
        Self::decode(
            &std::fs::read(world.join("grapple-pose-pb2-v1.json"))?,
            &std::fs::read(world.join("grapple-attachment-pb2-v1.json"))?,
        )
    }

    fn decode(pose: &[u8], attachment: &[u8]) -> io::Result<Self> {
        let p: PoseFile = serde_json::from_slice(pose)?;
        let a: AttachmentFile = serde_json::from_slice(attachment)?;
        Self::from_files(p, a).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "inconsistent or incomplete PB2 grapple attachment evidence",
            )
        })
    }

    fn from_files(p: PoseFile, a: AttachmentFile) -> Option<Self> {
        if !p.source.valid("sl-scp953-pose-pb2-authored-v1")
            || !a.source.valid("sl-scp953-pb2-attachment-binding-v1")
            || a.scope != "serialized-model-relative-binding-only"
            || a.automatic_root_motion
            || !a.constant_in_all_controller_clips
            || !a.world_motion_requires_model_transform
            || a.controller_clip_references != 44
            || a.clips.len() != 36
            || p.pause.dragging > 1
            || p.pause.tracking != 0
            || !p.native_components.is_empty()
            || p.simulator.is_empty()
            || p.animator.len() <= p.simulator.len()
            || !p.animator.starts_with(&p.simulator)
            || a.attachment_chain.is_empty()
            || p.pounce_attachments.len() != 1
        {
            return None;
        }
        let mut clips = BTreeSet::new();
        if a.clips.iter().any(|c| {
            !clips.insert(c.id)
                || c.attachment_transform_curves != 0
                || ![c.start, c.stop, c.sample_rate]
                    .into_iter()
                    .all(f32::is_finite)
                || c.stop < c.start
                || c.sample_rate <= 0.
        }) {
            return None;
        }
        let mut chain = vec![a.model_root_bind.clone()];
        chain.extend(a.attachment_chain.iter().cloned());
        if chain != p.pounce_attachments[0].path {
            return None;
        }
        compose(&chain)?;
        let model_bind = compose(&chain[..1])?;
        let attachment = compose(&chain[1..])?;
        let reported = a.model_relative_pose;
        if !reported.position.into_iter().all(f32::is_finite)
            || !reported.scale.is_finite()
            || length(sub(reported.position, attachment.position)) > 1e-5
            || !near_rotation(reported.rotation, attachment.rotation)
            || (reported.scale - attachment.scale).abs() > 1e-5
        {
            return None;
        }
        // The extracted reveal model's offset rotation is identity. Keep this
        // restriction explicit: a rotated non-uniform parent needs full TRS.
        if !near_rotation(model_bind.rotation, [0., 0., 0., 1.]) {
            return None;
        }
        let initial = compose(&p.animator)?;
        Some(Self {
            model_bind,
            attachment,
            initial: Pose {
                position: initial.position,
                rotation: initial.rotation,
            },
            pause_drag: p.pause.dragging != 0,
        })
    }

    pub(crate) fn initial(&self) -> Pose {
        self.initial
    }

    /// CharacterModel.OnPlayerMove applies model offsets in owner space. The
    /// authored model scale and player's scale both apply to the child point.
    pub(crate) fn attachment(
        &self,
        owner: Pose,
        owner_scale: Vec3,
        model_offset: Vec3,
    ) -> Option<Pose> {
        if !valid_pose(owner)
            || !owner_scale.into_iter().all(|v| v.is_finite() && v > 0.)
            || !model_offset.into_iter().all(f32::is_finite)
        {
            return None;
        }
        let offset = add(
            add(self.model_bind.position, model_offset),
            scale(self.attachment.position, self.model_bind.scale),
        );
        let scaled = std::array::from_fn(|i| offset[i] * owner_scale[i]);
        let pose = Pose {
            position: add(owner.position, rotate(owner.rotation, scaled)),
            rotation: normalize_quaternion(multiply(owner.rotation, self.attachment.rotation)),
        };
        valid_pose(pose).then_some(pose)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn transform(id: i64, pos: Vec3, scale: f32) -> Transform {
        Transform {
            id,
            file: "resources.assets".to_owned(),
            pos,
            rot: [0., 0., 0., 1.],
            scale: [scale; 3],
        }
    }
    fn source(format: &str) -> Source {
        Source {
            format: format.to_owned(),
            version: VERSION.to_owned(),
            build: BUILD,
            source_sha256: BTreeMap::from([
                ("resources.assets".into(), RESOURCES.into()),
                ("Managed/Northwood.SCPSL.dll".into(), ASSEMBLY.into()),
            ]),
        }
    }
    fn fixture() -> (PoseFile, AttachmentFile) {
        let root = transform(1, [0., -2., 0.], 2.);
        let child = transform(2, [1., 0.5, -1.], 1.);
        let initial = transform(3, [0., 0., 0.], 1.);
        let p = PoseFile {
            source: source("sl-scp953-pose-pb2-authored-v1"),
            simulator: vec![initial.clone()],
            animator: vec![initial, transform(4, [0., 1., 0.], 1.)],
            pause: Pause {
                dragging: 0,
                tracking: 0,
            },
            pounce_attachments: vec![Pounce {
                path: vec![root.clone(), child.clone()],
            }],
            native_components: vec![],
        };
        let a = AttachmentFile {
            source: source("sl-scp953-pb2-attachment-binding-v1"),
            scope: "serialized-model-relative-binding-only".into(),
            automatic_root_motion: false,
            constant_in_all_controller_clips: true,
            world_motion_requires_model_transform: true,
            controller_clip_references: 44,
            clips: (1..=36)
                .map(|id| Clip {
                    id,
                    start: 0.,
                    stop: 1.,
                    sample_rate: 60.,
                    attachment_transform_curves: 0,
                })
                .collect(),
            model_root_bind: root,
            attachment_chain: vec![child],
            model_relative_pose: RelativePose {
                position: [1., 0.5, -1.],
                rotation: [0., 0., 0., 1.],
                scale: 1.,
            },
        };
        (p, a)
    }
    #[test]
    fn pb2_attachment_uses_model_scale_offsets_owner_yaw_and_position() {
        let (p, a) = fixture();
        let prefab = Prefab::from_files(p, a).unwrap();
        let pose = prefab
            .attachment(
                Pose {
                    position: [10., 5., 20.],
                    rotation: crate::geometry::yaw_rotation(90.),
                },
                [2., 3., 4.],
                [0., 0., 0.5],
            )
            .unwrap();
        assert!(length(sub(pose.position, [4., 2., 16.])) < 1e-4);
        assert!(near_rotation(
            pose.rotation,
            crate::geometry::yaw_rotation(90.)
        ));
        assert_eq!(prefab.initial().position, [0., 1., 0.]);
    }
    #[test]
    fn pb2_simulator_follows_attachment_resets_and_retains_terminal_pose() {
        use crate::scp953::{fate, physics::Simulator};
        let (p, a) = fixture();
        let prefab = Prefab::from_files(p, a).unwrap();
        for terminal in [fate::ABANDONED, fate::DISGUISED] {
            let mut sim = Simulator::spawn_pb2(&prefab, 1);
            let target = Pose {
                position: [8., 2., 4.],
                rotation: [0., 0., 0., 1.],
            };
            assert_eq!(sim.root().unwrap().0, [0., 1., 0.]);
            assert!(sim.bodies().is_none());
            sim.simulate_pb2(&prefab, Some(target), 0.02);
            let first = sim.root().unwrap();
            assert_eq!(first.0[1], 2.);
            assert!(first.0[0] > 0. && first.0[0] < 8.);
            sim.simulate_pb2(&prefab, None, 0.02);
            assert_eq!(sim.root(), Some(first));
            sim.simulate_pb2(&prefab, Some(target), 0.02);
            let last = sim.root().unwrap();
            assert!(last.0[0] > first.0[0]);
            sim.finish_drag(terminal);
            assert!(sim.owner.is_none());
            assert_eq!(sim.root(), Some(last));
            sim.simulate_pb2(
                &prefab,
                Some(Pose {
                    position: [100., 100., 100.],
                    ..target
                }),
                0.02,
            );
            assert_eq!(sim.root(), Some(last));
        }
    }

    #[test]
    fn pb2_attachment_rejects_moving_binding_missing_clip_mismatch_and_old_version() {
        let (p, mut a) = fixture();
        a.clips[0].attachment_transform_curves = 1;
        assert!(Prefab::from_files(p, a).is_none());
        let (p, mut a) = fixture();
        a.clips.pop();
        assert!(Prefab::from_files(p, a).is_none());
        let (p, mut a) = fixture();
        a.attachment_chain[0].pos[0] += 1.;
        assert!(Prefab::from_files(p, a).is_none());
        let (mut p, a) = fixture();
        p.source.version = "PB1".into();
        assert!(Prefab::from_files(p, a).is_none());
        let (p, mut a) = fixture();
        a.model_relative_pose.position[0] += 1.;
        assert!(Prefab::from_files(p, a).is_none());
    }
}
