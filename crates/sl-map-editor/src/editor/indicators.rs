//! `IIndicatorDefinition`: visible stand-ins for objects that cannot be seen.

use crate::files::map::Body;
use crate::files::values::PREFAB_TYPES;
use crate::math::transform::Transform;
use crate::math::{Vec3, add, euler, rotate};
use crate::object::placed::PlacedKind;
use crate::object::{CABIN_CENTER, CABIN_SIZE, Catalog, Content, Placement, SMOOTHING};

/// `PrimitiveType` and `PrimitiveFlags.Visible`.
const SPHERE: i32 = 0;
const CAPSULE: i32 = 1;
const CYLINDER: i32 = 2;
const CUBE: i32 = 3;
const VISIBLE: u8 = 2;

const SMALL: Vec3 = [0.25; 3];
/// Nothing chosen yet: no target, no role.
const UNSET: [f32; 4] = [1.0, 1.0, 1.0, 0.25];

pub fn of(body: &Body, frames: &[Transform], scale: Vec3, catalog: &Catalog) -> Vec<Placement> {
    let mut out = Vec::new();
    for at in frames {
        let mut mark = |shape, color, flags, position, rotation, scale| {
            out.push(Placement {
                content: Content::Toy(PlacedKind::Primitive {
                    shape,
                    color,
                    flags,
                }),
                position,
                rotation,
                scale,
                smoothing: SMOOTHING,
                hidden: false,
                parent: None,
                is_static: false,
            });
        };
        match body {
            Body::Object(Content::Toy(kind)) => match kind {
                PlacedKind::Light { color, .. } => {
                    let color = [color[0], color[1], color[2], 0.9];
                    mark(SPHERE, color, VISIBLE, at.position, at.rotation, SMALL);
                }
                PlacedKind::Text { .. } => {
                    let color = [1.0, 1.0, 1.0, 0.9];
                    mark(CUBE, color, VISIBLE, at.position, at.rotation, SMALL);
                }
                PlacedKind::Interactable { shape, .. } => {
                    let shape = [CUBE, SPHERE, CAPSULE][(*shape).clamp(0, 2) as usize];
                    let color = [1.0, 1.0, 0.0, 0.9];
                    mark(shape, color, VISIBLE, at.position, at.rotation, scale);
                }
                PlacedKind::Blocker { shape, .. } => {
                    let color = [1.0, 0.0, 0.0, 0.5];
                    mark(*shape, color, VISIBLE, at.position, at.rotation, scale);
                }
                // Its bounds are drawn by the toy; this is only there to be aimed at.
                PlacedKind::Waypoint { .. } => {
                    mark(CUBE, [1.0; 4], 0, at.position, at.rotation, scale);
                }
                _ => {}
            },
            Body::Items { .. } => {
                let color = [0.0, 1.0, 0.0, 0.9];
                mark(CUBE, color, VISIBLE, at.position, at.rotation, SMALL);
            }
            Body::PlayerSpawn { roles } => {
                let colors: Vec<_> = roles.iter().map(|role| role_color(role, catalog)).collect();
                let color = if colors.is_empty() {
                    UNSET
                } else {
                    let mean =
                        |i: usize| colors.iter().map(|c| c[i]).sum::<f32>() / colors.len() as f32;
                    [mean(0), mean(1), mean(2), 1.0]
                };
                let flat = [1.0, 0.001, 1.0];
                let upright = euler(0.0, 0.0, 0.0);
                mark(CYLINDER, color, VISIBLE, at.position, upright, flat);
                let (position, rotation) = arrow(at, 1.6);
                mark(CUBE, color, VISIBLE, position, rotation, [0.1, 0.1, 1.0]);
            }
            Body::Teleport { targets, .. } => {
                let color = if targets.is_empty() {
                    UNSET
                } else {
                    [0.11, 0.98, 0.92, 0.5]
                };
                mark(CUBE, color, VISIBLE, at.position, at.rotation, scale);
                let (position, rotation) = arrow(at, 0.6);
                mark(CUBE, color, VISIBLE, position, rotation, [0.1, 0.1, 1.0]);
            }
            // Where the cabin stops at the top.
            Body::Object(Content::Elevator(elevator)) => {
                let offset = rotate(at.rotation, add(elevator.top_offset, CABIN_CENTER));
                let color = [0.11, 0.98, 0.92, 0.3];
                let position = add(at.position, offset);
                mark(CUBE, color, VISIBLE, position, at.rotation, CABIN_SIZE);
            }
            Body::Object(Content::Prefab(kind)) => {
                let color = [1.0, 0.0, 0.0, 0.5];
                match PREFAB_TYPES
                    .iter()
                    .find(|(_, k)| k == kind)
                    .map(|(n, _)| *n)
                {
                    // Nothing but the box they work in.
                    Some("BarbedWire" | "MetalGate") => {
                        mark(CUBE, color, VISIBLE, at.position, at.rotation, scale);
                    }
                    // Without a collider the Tool Gun could not aim at them.
                    Some(
                        "BrokenElectricalBox"
                        | "Sinkhole"
                        | "Tantrum"
                        | "TantrumBrownCandy"
                        | "AmnesticCloud"
                        | "LandlinePhone",
                    ) => mark(CUBE, color, VISIBLE, at.position, at.rotation, SMALL),
                    _ => {}
                }
            }
            Body::Object(_) | Body::Schematic(_) => {}
        }
    }
    out
}

fn role_color(role: &str, catalog: &Catalog) -> [f32; 4] {
    catalog
        .roles
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(role))
        .map_or([1.0; 4], |(_, color)| *color)
}

/// Where a player arriving at `at` looks: pitch (up is positive) and yaw. The pitch is the
/// object's Euler X taken as is, like `Player.LookRotation = transform.eulerAngles`.
pub fn look(at: &Transform) -> [f32; 2] {
    let [x, y, z] = rotate(at.rotation, [0.0, 0.0, 1.0]);
    let yaw = x.atan2(z).to_degrees();
    [
        -y.clamp(-1.0, 1.0).asin().to_degrees(),
        if yaw < 0.0 { yaw + 360.0 } else { yaw },
    ]
}

/// A bar a meter ahead, pointing where an arriving player looks.
fn arrow(at: &Transform, height: f32) -> (Vec3, [f32; 4]) {
    let [pitch, yaw] = look(at);
    let rotation = euler(-pitch, yaw, 0.0);
    let ahead = rotate(rotation, [0.0, 0.0, 1.0]);
    (add(add(at.position, [0.0, height, 0.0]), ahead), rotation)
}
