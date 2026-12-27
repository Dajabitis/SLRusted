//! The map editor's `Prefab`: decorations, hazards, checkpoints and other pieces of the game.
//! What the server knows from the facility works here too; the rest is only solid.

use sl_map_editor::{PREFAB_TYPES, Pose};
use sl_net::server::RELIABLE;
use sl_net::world::{NetObject, World};
use sl_net::{ConnectionId, MirrorServer};
use sl_proto::templates::ObjectTemplate;

use super::{Kind, Session, checked};
use crate::doors::Doors;
use crate::effects::Effect;
use crate::geometry::{Vec3, add};
use crate::objects::instantiate;
use crate::players::Players;
use crate::roles::{self, role, team};
use crate::scp173::TANTRUM_HEIGHT;
use crate::session::plugins::decisions::{Subject, action, listen};
use crate::session::tantrum;

/// `BarbedWireHazard.EffectDuration`.
const WIRE_SECONDS: f32 = 0.05;
/// `SinkholeEnvironmentalHazard` and the `Sinkhole` prefab's distances.
const SINKHOLE_SECONDS: f32 = 1.0;
const SINKHOLE_DISTANCE: f32 = 4.5;
const SINKHOLE_HEIGHT: f32 = 1.28;
/// `TantrumEnvironmentalHazard.OnStay` and `OnExit`.
const STAINED_SECONDS: f32 = 1.0;
const STAINED_AFTER_SECONDS: f32 = 2.0;
/// `MaxDistance` of `TantrumObj (Brown Candy)`.
const CANDY_DISTANCE: f32 = 1.5;
const TRIGGER_ALARM: &str = "System.Void Hazards.MetalGateHazard::RpcTriggerAlarm()";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Hazard {
    BarbedWire,
    MetalGate,
    Sinkhole,
    Tantrum,
    BrownCandy,
    Cloud,
}

/// `PrefabManager`'s mirror and game prefabs, by [`PREFAB_TYPES`].
const PREFABS: [(&str, Kind); 26] = [
    ("Broken Electrical Box Open Connector", Kind::Clutter),
    ("Simple Boxes Open Connector", Kind::Clutter),
    ("Pipes Short Open Connector", Kind::Clutter),
    ("Boxes Ladder Open Connector", Kind::Clutter),
    ("Tank-Supported Shelf Open Connector", Kind::Clutter),
    ("Angled Fences Open Connector", Kind::Clutter),
    ("Huge Orange Pipes Open Connector", Kind::Clutter),
    ("Pipes Long Open Connector", Kind::Clutter),
    ("EmergencySurfaceGeneratorStructure", Kind::Structure),
    ("Barbed Wire", Kind::Hazard(Hazard::BarbedWire)),
    ("MetalGate", Kind::Hazard(Hazard::MetalGate)),
    ("Sinkhole", Kind::Hazard(Hazard::Sinkhole)),
    ("TantrumObj", Kind::Hazard(Hazard::Tantrum)),
    ("TantrumObj (Brown Candy)", Kind::Hazard(Hazard::BrownCandy)),
    ("Amnestic Cloud Hazard", Kind::Hazard(Hazard::Cloud)),
    ("Checkpoint Gate", Kind::Door),
    ("Checkpoint Single", Kind::Door),
    ("Airlock Doors", Kind::Door),
    ("Landline Phone", Kind::Phone),
    ("BlastDoor", Kind::Door),
    ("914 Door", Kind::Door),
    ("EngineerPersonnelLocker", Kind::Locker),
    ("FacilityGuardPersonnelLocker", Kind::Locker),
    ("OfficeWorkerPersonnelLocker", Kind::Locker),
    ("ScientistPersonnelLocker", Kind::Locker),
    ("VacantPersonnelLocker", Kind::Locker),
];

const _: () = assert!(PREFABS.len() == PREFAB_TYPES.len());

pub(super) fn is_prefab(name: &str) -> bool {
    PREFABS.iter().any(|(prefab, _)| *prefab == name)
}

#[derive(Debug)]
pub(super) struct PlacedHazard {
    hazard: Hazard,
    pose: Pose,
    inside: Vec<ConnectionId>,
    /// It only does something to players when a plugin says so.
    by_plugin: bool,
}

impl PlacedHazard {
    pub fn new(hazard: Hazard, pose: Pose) -> Self {
        Self {
            hazard,
            pose,
            inside: Vec::new(),
            by_plugin: false,
        }
    }
}

/// `EnvironmentalHazard.IsInArea`.
fn in_area(source: Vec3, player: Vec3, distance: f32, height: f32) -> bool {
    let (x, z) = (player[0] - source[0], player[2] - source[2]);
    (player[1] - source[1]).abs() <= height && x * x + z * z <= distance * distance
}

/// Where the hazard says it is: a tantrum hangs over the ground it covers.
fn synced_position(hazard: Hazard, position: Vec3) -> Vec3 {
    match hazard {
        Hazard::Tantrum | Hazard::BrownCandy => add(position, [0.0, TANTRUM_HEIGHT, 0.0]),
        _ => position,
    }
}

impl Session {
    /// `SerializableMirrorPrefab` and `SerializableGamePrefab.SpawnOrUpdateObject`.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::session) fn spawn_map_prefab(
        &mut self,
        kind: i32,
        hidden: bool,
        pose: &Pose,
        doors: &mut Doors,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Result<u32, String> {
        let pose = checked(pose).ok_or("a prefab has an unusable position or scale")?;
        let (name, kind) = *usize::try_from(kind)
            .ok()
            .and_then(|kind| PREFABS.get(kind))
            .ok_or("unknown prefab type")?;
        let contents = self.map_objects.lockers.personnel(name);
        let kind = match kind {
            // Data from before these were extracted: it cannot be opened.
            Kind::Locker if contents.is_none() => Kind::Structure,
            kind => kind,
        };
        let mut template = self.map_prefab(kind, name)?;
        for behaviour in &mut template.behaviours {
            if behaviour.door.is_some()
                && let Some(id) = behaviour.sync_var_index("DoorId")
            {
                let id_bytes = vec![doors.next_door_id()];
                behaviour.state.sync_vars.set(id, id_bytes);
            }
        }
        let mut object = instantiate(&template);
        object.force_hidden = hidden;
        if let Kind::Hazard(hazard) = kind {
            self.sync_map_hazard(hazard, pose.position, &mut object);
        }
        let id = self.spawn_map_object(kind, template, object, &pose, doors, world, server, now);
        doors.add_airlock(world, id);
        if let Some(contents) = contents {
            self.set_up_map_locker(id, contents, Vec::new(), &pose, now);
        }
        Ok(id)
    }

    /// The SyncVars clients place a hazard by; without them it goes to the first waypoint.
    pub(super) fn sync_map_hazard(&self, hazard: Hazard, position: Vec3, object: &mut NetObject) {
        let Some(component) = object.components.first_mut() else {
            return;
        };
        let relative = self.waypoints.relative(synced_position(hazard, position));
        let mut w = mirror_proto::NetworkWriter::new();
        relative.write(&mut w);
        let vars = &mut component.state_mut().sync_vars;
        match hazard {
            Hazard::Tantrum | Hazard::BrownCandy => {
                vars.set(0, w.into_bytes());
            }
            Hazard::Cloud => {
                // `_syncHoldTime`, `_syncState`, `_syncOwner` and `_syncPos`: a full-sized cloud
                // of nobody.
                vars.set(0, vec![u8::MAX]);
                vars.set(1, vec![crate::scp939::cloud_state::CREATED]);
                vars.set(2, 0u32.to_le_bytes().to_vec());
                vars.set(3, w.into_bytes());
            }
            Hazard::BarbedWire | Hazard::MetalGate | Hazard::Sinkhole => {}
        }
    }

    /// The `MaxDistance` of a cloud held as long as possible, its height and its amnesia.
    fn map_cloud(&self) -> Option<(f32, f32, f32)> {
        let p = self.scp939_params.as_ref()?;
        let range = sl_mapgen::curve::AnimationCurve::new(&p.cloud_range_over_held).ok()?;
        Some((
            range.evaluate(p.cloud_max_hold),
            p.cloud_max_height_distance,
            p.cloud_amnesia_duration,
        ))
    }

    /// What the placed hazards do to players. They last until the map is unloaded, unlike
    /// SCP-173's and SCP-939's own.
    pub(in crate::session) fn update_map_hazards(
        &mut self,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        if self.map_objects.hazards.is_empty() {
            return;
        }
        let cloud = self.map_cloud();
        let mut hazards = std::mem::take(&mut self.map_objects.hazards);
        // Those of plugins go with the round.
        hazards.retain(|&id, placed| !placed.by_plugin || world.get(id).is_some());
        let asker = self.plugin_asker();
        let bodies: Vec<_> = self
            .roles
            .iter()
            .filter(|(conn, role)| {
                **conn != super::super::HOST_CONNECTION
                    && role.is_alive()
                    && self.fpc.contains_key(conn)
            })
            .map(|(conn, state)| (*conn, state.role, state.position))
            .collect();
        for (&net_id, placed) in &mut hazards {
            let (hazard, pose) = (placed.hazard, placed.pose);
            let source = synced_position(hazard, pose.position);
            let mut inside: Vec<_> = bodies
                .iter()
                .filter(|(conn, role, at)| match hazard {
                    Hazard::BarbedWire => pose.touches(*at) && !self.resists_wire(*conn),
                    Hazard::MetalGate => pose.touches(*at),
                    _ if roles::is_scp(*role) => false,
                    Hazard::Sinkhole => in_area(source, *at, SINKHOLE_DISTANCE, SINKHOLE_HEIGHT),
                    Hazard::Tantrum | Hazard::BrownCandy => {
                        let distance = if hazard == Hazard::Tantrum {
                            tantrum::MAX_DISTANCE
                        } else {
                            CANDY_DISTANCE
                        };
                        let source = add(source, tantrum::SOURCE_OFFSET);
                        in_area(source, *at, distance, tantrum::MAX_HEIGHT_DISTANCE)
                    }
                    Hazard::Cloud => {
                        !roles::is_flamingo(*role)
                            && self.effects.intensity(*conn, Effect::Invigorated) == 0
                            && cloud.is_some_and(|(distance, height, _)| {
                                in_area(source, *at, distance, height)
                            })
                    }
                })
                .map(|(conn, ..)| *conn)
                .collect();
            if hazard == Hazard::Sinkhole {
                // `SinkholeEnvironmentalHazard.OnEnter`, asked again while it is refused.
                inside.retain(|conn| {
                    placed.inside.contains(conn)
                        || (!placed.by_plugin || asker.asks(listen::ACTION))
                            && asker.act_in(
                                players.get(*conn).map_or(0, |player| player.net_id),
                                Subject {
                                    net_id,
                                    item: i32::from(placed.by_plugin),
                                    action: action::SINKHOLE,
                                    ..Subject::default()
                                },
                                source,
                                None,
                            )
                });
            }
            let (effect, seconds) = match hazard {
                Hazard::BarbedWire => (Effect::BarbedWire, WIRE_SECONDS),
                Hazard::Sinkhole => (Effect::Sinkhole, SINKHOLE_SECONDS),
                Hazard::Tantrum | Hazard::BrownCandy => (Effect::Stained, STAINED_SECONDS),
                Hazard::Cloud => (Effect::AmnesiaVision, cloud.map_or(0.0, |c| c.2)),
                Hazard::MetalGate => {
                    let mut entered = inside.iter().filter(|c| !placed.inside.contains(c));
                    if entered.any(|conn| self.sets_off_alarm(*conn, now)) {
                        let call = mirror_proto::RemoteCall {
                            net_id,
                            component_index: 0,
                            function_hash: mirror_proto::function_hash(TRIGGER_ALARM),
                            payload: Vec::new(),
                        };
                        world.send_rpc(server, call, true, RELIABLE, now);
                    }
                    placed.inside = inside;
                    continue;
                }
            };
            let time = self.simulation_now;
            for &conn in &inside {
                self.effects
                    .enable(conn, effect, seconds, time, players, world);
            }
            if effect == Effect::Stained {
                let left = placed.inside.iter().filter(|c| !inside.contains(c));
                for &conn in left.filter(|c| bodies.iter().any(|(body, ..)| body == *c)) {
                    self.effects
                        .enable(conn, effect, STAINED_AFTER_SECONDS, time, players, world);
                }
            }
            placed.inside = inside;
        }
        self.map_objects.hazards = hazards;
    }

    pub(in crate::session) fn add_plugin_sinkhole(&mut self, net_id: u32, pose: Pose) {
        let placed = PlacedHazard {
            by_plugin: true,
            ..PlacedHazard::new(Hazard::Sinkhole, pose)
        };
        self.map_objects.hazards.insert(net_id, placed);
    }

    /// Whether it was one of [`Self::add_plugin_sinkhole`].
    pub(in crate::session) fn remove_plugin_sinkhole(&mut self, net_id: u32) -> bool {
        let hazards = &mut self.map_objects.hazards;
        let known = hazards.get(&net_id).is_some_and(|placed| placed.by_plugin);
        if known {
            hazards.remove(&net_id);
        }
        known
    }

    /// `MetalGateHazard.OnPlayerDetected` with the prefab's teams and role. The items' `Metal`
    /// flag is not in the extracted data, so only soldiers, ammunition and SCP-173 ring.
    fn sets_off_alarm(&self, conn: ConnectionId, now: f64) -> bool {
        let shown = self
            .scp3114_stolen_role(conn)
            .unwrap_or_else(|| self.scp953_presented_role(conn, now));
        shown == role::SCP_173
            || matches!(
                roles::team_of(shown),
                team::FOUNDATION_FORCES | team::CHAOS_INSURGENCY
            )
            || self
                .inventories
                .as_ref()
                .is_some_and(|i| i.carried_ammo(conn).iter().any(|(_, n)| *n > 0))
    }

    /// The phone goes on under its new id when it is moved.
    pub(super) fn settle_map_phone(
        &mut self,
        net_id: u32,
        old_id: Option<u32>,
        template: &ObjectTemplate,
        pose: &Pose,
    ) {
        match old_id {
            Some(old) => self.move_phone(old, net_id, template, pose.position, pose.rotation),
            None => self.add_phone(net_id, template, pose.position, pose.rotation),
        }
    }
}
