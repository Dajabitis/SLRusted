//! Interaction routing: a collider belongs to the interactive object it targets, not to the
//! identity that carries it. The SCP-330 chamber's only panel is on the control desk's monitor
//! (`TouchScreenPanel`, collider id 22) and opens the inner door, whose own identity has no
//! colliders; the client addresses `component.Target.netIdentity`, so the server has to resolve
//! the same way. Needs the extracted data (skipped otherwise).

// Strict fixture mode (REV-0601): a missing fixture must fail instead of
// reporting a silent PASS; the default developer run still records the skip.
macro_rules! strict_fixture_missing {
    () => {{
        assert_ne!(
            std::env::var("SLRUSTED_STRICT_FIXTURES").as_deref(),
            Ok("1"),
            "missing fixture under SLRUSTED_STRICT_FIXTURES=1"
        );
        eprintln!("skipped: missing fixture");
    }};
}
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use mirror_proto::NetworkWriter;
use sl_game::doors::{Doors, Interaction, Interactor};
use sl_game::geometry::{add, rotate};
use sl_game::map::{apply_spawn_state, map_objects};
use sl_mapgen::{MapGenData, MapGenerator};
use sl_net::world::World;
use sl_net::{MirrorServer, ServerConfig};
use sl_proto::{ObjectTemplate, Schema, Templates};

struct Spawn {
    net_id: u32,
    instance: usize,
    path: String,
    template: ObjectTemplate,
    position: [f32; 3],
    rotation: [f32; 4],
}

impl Spawn {
    /// A collider's extracted point (identity-root space) in world space, as `Doors::add`
    /// places it.
    fn world_point(&self, point: [f32; 3]) -> [f32; 3] {
        add(self.position, rotate(self.rotation, point))
    }
}

struct Fixture {
    doors: Doors,
    world: World,
    server: MirrorServer,
    owners: HashMap<(usize, String), u32>,
    spawns: Vec<Spawn>,
}

impl Fixture {
    fn new() -> Option<Self> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let paths = [
            root.join("schema/schema.json"),
            root.join("world/identities.json"),
            root.join("world/mapgen.json"),
        ];
        if paths.iter().any(|p| !p.exists()) {
            eprintln!("skipped: extracted data missing");
            return None;
        }
        let schema = Arc::new(Schema::load(&paths[0]).unwrap());
        let templates = Templates::load(&schema, &paths[1]).unwrap();
        let facility = MapGenerator::new(&MapGenData::load(&paths[2]).unwrap())
            .unwrap()
            .generate(12345);
        let mut server = MirrorServer::new(ServerConfig::default());
        let mut world = World::new();
        let (mut map, _) = map_objects(&facility, &templates);
        let mut clock = 0;
        apply_spawn_state(&schema, &mut map, &mut clock).unwrap();
        let mut doors = Doors::new(schema.clone());
        let mut owners = HashMap::new();
        let mut spawns = Vec::new();
        for o in map {
            let (t, p, r) = (o.template.clone(), o.world_position, o.world_rotation);
            let net_id = world.spawn(&mut server, o.object, None, 0.0);
            owners.insert((o.instance, o.path.clone()), net_id);
            doors.add(net_id, &t, p, r);
            doors.set_object_path(net_id, o.path.clone());
            spawns.push(Spawn {
                net_id,
                instance: o.instance,
                path: o.path,
                template: t,
                position: p,
                rotation: r,
            });
        }
        doors.initialize_airlocks(&mut world, &owners);
        // `initialize_airlocks` sets TargetStates, which starts every door's `_cooldownDuration`
        // (1.5 s); let that elapse so the interactions below are not rejected as busy.
        doors.update(&mut world, 2.0);
        Some(Self {
            doors,
            world,
            server,
            owners,
            spawns,
        })
    }

    fn payload(net_id: u32, collider: u8) -> Vec<u8> {
        let mut w = NetworkWriter::new();
        w.write_u32(net_id).write_u8(collider);
        w.into_bytes()
    }

    fn interact(
        &mut self,
        net_id: u32,
        collider: u8,
        at: [f32; 3],
        permissions: u16,
    ) -> Interaction {
        let payload = Self::payload(net_id, collider);
        self.doors.interact(
            &mut self.world,
            &mut self.server,
            &payload,
            Interactor {
                position: at,
                alive: true,
                permissions,
                bypass: false,
            },
            1.0,
        )
    }

    /// The door component an interact collider targets: `(component index, is nested)`.
    fn target_component(
        &self,
        template: &ObjectTemplate,
        collider_id: u8,
    ) -> Option<(usize, bool)> {
        let collider = template
            .colliders
            .iter()
            .find(|c| c.collider_id == collider_id)?;
        let target = collider.target.as_ref()?;
        let component = template.behaviours.iter().position(|b| {
            b.door.is_some()
                && b.script == target.script
                && b.path.rsplit('/').next() == Some(target.object.as_str())
        })?;
        Some((component, template.behaviours[component].path.contains('/')))
    }

    /// The first interact collider that belongs to a door on a nested `NetworkIdentity`:
    /// `(child net id, collider id, verification point, host object path)`.
    fn nested_panel(&self) -> Option<(u32, u8, [f32; 3], String)> {
        for spawn in &self.spawns {
            for collider in &spawn.template.colliders {
                let Some((component, nested)) =
                    self.target_component(&spawn.template, collider.collider_id)
                else {
                    continue;
                };
                if !nested {
                    continue;
                }
                let behaviour = &spawn.template.behaviours[component];
                let prefix = format!("{}/", spawn.template.object);
                let suffix = behaviour.path.strip_prefix(&prefix)?;
                let child = *self
                    .owners
                    .get(&(spawn.instance, format!("{}/{suffix}", spawn.path)))?;
                return Some((
                    child,
                    collider.collider_id,
                    spawn.world_point(collider.point),
                    spawn.path.clone(),
                ));
            }
        }
        None
    }

    /// The first interact collider of a door that sits on its own identity, with no permissions:
    /// `(net id, collider id, verification point)`.
    fn own_panel(&self) -> Option<(u32, u8, [f32; 3])> {
        for spawn in &self.spawns {
            // The door's own component (its path has no slash).
            let Some(component) = spawn
                .template
                .behaviours
                .iter()
                .position(|b| b.door.is_some() && !b.path.contains('/'))
            else {
                continue;
            };
            let Some(door) = &spawn.template.behaviours[component].door else {
                continue;
            };
            if door.permissions != 0 {
                continue;
            }
            if let Some(collider) = spawn.template.colliders.iter().find(|c| {
                c.collider_id != 0 && {
                    match self.target_component(&spawn.template, c.collider_id) {
                        Some((target, false)) => target == component,
                        _ => false,
                    }
                }
            }) {
                return Some((
                    spawn.net_id,
                    collider.collider_id,
                    spawn.world_point(collider.point),
                ));
            }
        }
        None
    }

    fn open(&self, net_id: u32) -> bool {
        self.doors
            .target_states(&self.world, net_id)
            .first()
            .copied()
            .unwrap_or(false)
    }
}

/// A panel that sits on a sibling object (the SCP-330 control desk) must open the door it
/// targets, through the identity the client sends.
#[test]
fn a_panel_on_a_sibling_object_opens_the_nested_door() {
    let Some(mut f) = Fixture::new() else {
        strict_fixture_missing!();
        return;
    };
    let Some((child, collider, point, host)) = f.nested_panel() else {
        panic!("no nested-door panel in the facility; regenerate identities.json");
    };
    let was_open = f.open(child);
    // The panel point is deliberately far from the door (the SCP-330 desk panel is ~6 m away),
    // so the player is verified against the panel, not against the door.
    let result = f.interact(child, collider, point, 0);
    assert_eq!(
        result,
        if was_open {
            Interaction::Closed(child)
        } else {
            Interaction::Opened(child)
        },
        "host {host} panel {collider} on door {child}"
    );
    assert_eq!(
        f.open(child),
        !was_open,
        "the door the panel targets toggled"
    );

    // Out of reach of the panel: no interaction.
    let far = [point[0] + 10.0, point[1], point[2]];
    let result = f.interact(child, collider, far, 0);
    assert_eq!(result, Interaction::Ignored, "10 m away from the panel");

    // The nested door animates on its own object: its mirror copy keeps the state in step.
    for _ in 0..30 {
        f.doors.update(&mut f.world, 0.1);
    }
    let state = f.doors.physics_state(&f.world, child);
    let progress = if was_open {
        state.progress
    } else {
        1.0 - state.progress
    };
    assert!(
        state.progress.is_finite() && progress < 0.5,
        "nested door {child} stayed at progress {} after the panel toggled it",
        state.progress
    );
}

/// The SCP-330 chamber: the control desk's monitor panel (collider 22) is the only interact
/// collider of the inner door, about six metres away from it. The panel must open the door.
#[test]
fn the_scp330_chamber_panel_opens_the_inner_door() {
    let Some(mut f) = Fixture::new() else {
        strict_fixture_missing!();
        return;
    };
    let panel = f.spawns.iter().find_map(|spawn| {
        if !spawn.path.starts_with("LCZ_330/All") {
            return None;
        }
        spawn.template.colliders.iter().find_map(|collider| {
            let (component, nested) = f.target_component(&spawn.template, collider.collider_id)?;
            if !nested {
                return None;
            }
            let behaviour = &spawn.template.behaviours[component];
            if behaviour.script != "Interactables.Interobjects.BreakableDoor" {
                return None;
            }
            let prefix = format!("{}/", spawn.template.object);
            let suffix = behaviour.path.strip_prefix(&prefix)?;
            let child = *f
                .owners
                .get(&(spawn.instance, format!("{}/{suffix}", spawn.path)))?;
            Some((
                child,
                collider.collider_id,
                spawn.world_point(collider.point),
                spawn.path.clone(),
            ))
        })
    });
    let Some((door, collider, point, host)) = panel else {
        panic!(
            "the SCP-330 chamber has no panel targeting its inner door; regenerate identities.json"
        );
    };
    // The panel is the control desk's monitor, not the door: far enough that a door-local check
    // would reject the interaction.
    let door_position = f
        .spawns
        .iter()
        .find(|s| s.net_id == door)
        .map(|s| s.template.local_position)
        .unwrap_or_default();
    let _ = door_position;
    let was_open = f.open(door);
    let result = f.interact(door, collider, point, 0);
    assert_eq!(
        result,
        if was_open {
            Interaction::Closed(door)
        } else {
            Interaction::Opened(door)
        },
        "{host} panel {collider}"
    );
    assert_eq!(f.open(door), !was_open, "the chamber door toggled");
}

/// A door whose collider lives on its own identity keeps working.
#[test]
fn a_door_collider_on_its_own_object_still_works() {
    let Some(mut f) = Fixture::new() else {
        strict_fixture_missing!();
        return;
    };
    let Some((net_id, collider, point)) = f.own_panel() else {
        panic!("no permission-less door with its own collider; regenerate identities.json");
    };
    let was_open = f.open(net_id);
    let result = f.interact(net_id, collider, point, 0);
    assert_eq!(
        result,
        if was_open {
            Interaction::Closed(net_id)
        } else {
            Interaction::Opened(net_id)
        },
        "door {net_id} collider {collider}"
    );
    assert_eq!(f.open(net_id), !was_open);
    let far = [point[0] + 10.0, point[1], point[2]];
    assert_eq!(
        f.interact(net_id, collider, far, 0),
        Interaction::Ignored,
        "10 m away from the door"
    );
}
