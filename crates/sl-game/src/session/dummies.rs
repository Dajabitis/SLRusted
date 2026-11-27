//! Server-side movement for `PlayerFollower` dummy components.

use mirror_proto::NetworkWriter;
use sl_net::{ConnectionId, MirrorServer, world::World};

use super::Session;
use crate::geometry::{add, length, scale, sub};
use crate::players::Players;

// `PlayerFollower.Init` defaults in the dedicated server.
const MAX_DISTANCE: f32 = 20.0;
const MIN_DISTANCE: f32 = 1.75;
const FOLLOW_SPEED: f32 = 30.0;
// `FpcMouseLook.GetSyncValues` maps vertical look to this range.
const MAX_LOOK_ANGLE: f32 = 88.0;

#[derive(Clone, Copy)]
enum DummyActionKind {
    /// A `DummyAction` with a `null` callback: a category header, not a callable action.
    Category,
    Horizontal(f32),
    Vertical(f32),
    Move([f32; 2], f32),
    Jump,
    Equip(u16),
    Holster,
    Drop(u16),
    Use(u16, bool),
    CandyEat(u16, usize),
    CandyDrop(u16, usize),
}

struct DummyAction {
    group: String,
    name: String,
    kind: DummyActionKind,
}

/// `DummyActionCollector.AddCategory`: the panel gets a real catalogue entry with a
/// `null` callback, and `ActionDummyCommand` treats it as the current module.
fn category(name: &str) -> DummyAction {
    DummyAction {
        group: name.to_owned(),
        name: name.to_owned(),
        kind: DummyActionKind::Category,
    }
}

/// The actions exposed by `FirstPersonMovementModule.PopulateDummyActions`.
fn movement_actions() -> Vec<DummyAction> {
    let mut actions = vec![category("MouseLook")];
    for angle in [1, 10, 45, 180] {
        for (axis, sign, delta) in [
            ("CurrentHorizontal", '-', -(angle as f32)),
            ("CurrentHorizontal", '+', angle as f32),
            ("CurrentVertical", '-', -(angle as f32)),
            ("CurrentVertical", '+', angle as f32),
        ] {
            actions.push(DummyAction {
                group: "MouseLook".to_owned(),
                name: format!("{axis}{sign}{angle}"),
                kind: if axis == "CurrentHorizontal" {
                    DummyActionKind::Horizontal(delta)
                } else {
                    DummyActionKind::Vertical(delta)
                },
            });
        }
    }
    actions.push(category("Motor"));
    for (distance, label) in [(0.05, "0.05"), (0.2, "0.2"), (0.5, "0.5"), (1.5, "1.5")] {
        for (direction, vector) in [
            ("left", [-1.0, 0.0]),
            ("right", [1.0, 0.0]),
            ("forward", [0.0, 1.0]),
            ("back", [0.0, -1.0]),
        ] {
            actions.push(DummyAction {
                group: "Motor".to_owned(),
                name: format!("Walk {direction} {label}m"),
                kind: DummyActionKind::Move(vector, distance),
            });
        }
    }
    actions.push(category("FpcJumpController"));
    actions.push(DummyAction {
        group: "FpcJumpController".to_owned(),
        name: "Jump".to_owned(),
        kind: DummyActionKind::Jump,
    });
    actions
}

impl Session {
    /// The implemented entries of `DummyActionCollector.ServerGetActions` for this dummy.
    /// The root providers are attached in the prefab's order: `Inventory` first, then
    /// `PlayerRoleManager`.
    fn collect_dummy_actions(&self, dummy: ConnectionId) -> Vec<DummyAction> {
        let mut actions = Vec::new();
        if let Some(inventory) = &self.inventories {
            let current = self.inventory_current(dummy);
            let human = self
                .roles
                .get(&dummy)
                .is_some_and(|r| crate::roles::is_human(r.role));
            // `Inventory.PopulateDummyActions` calls the same provider twice per item:
            // once under the serial category and once under the `(ANY)` category.
            let add_item_actions =
                |group: &str, serial: u16, item_type: i32, actions: &mut Vec<DummyAction>| {
                    let equipped = current == serial;
                    if !equipped && inventory.dummy_can_equip(serial, item_type) {
                        actions.push(DummyAction {
                            group: group.to_owned(),
                            name: "Equip".to_owned(),
                            kind: DummyActionKind::Equip(serial),
                        });
                    }
                    if equipped && inventory.allow_holster(serial) {
                        actions.push(DummyAction {
                            group: group.to_owned(),
                            name: "Holster".to_owned(),
                            kind: DummyActionKind::Holster,
                        });
                    }
                    if human
                        && inventory.dummy_can_drop(serial, item_type)
                        && self.searches.has_drop_template(item_type)
                    {
                        actions.push(DummyAction {
                            group: group.to_owned(),
                            name: "Drop".to_owned(),
                            kind: DummyActionKind::Drop(serial),
                        });
                    }
                    if human && equipped && inventory.is_usable(item_type) {
                        for (name, start) in
                            [("UsableItem->Start", true), ("UsableItem->Cancel", false)]
                        {
                            actions.push(DummyAction {
                                group: group.to_owned(),
                                name: name.to_owned(),
                                kind: DummyActionKind::Use(serial, start),
                            });
                        }
                    }
                    // `Scp330Bag.PopulateDummyActions`: one eat and one drop action per candy,
                    // listed eat-first when the bag is equipped.
                    if human && equipped && item_type == crate::inventory::item::SCP330 {
                        let candies = inventory.candies(dummy, serial).unwrap_or_default();
                        for (index, candy) in candies.iter().enumerate() {
                            actions.push(DummyAction {
                                group: group.to_owned(),
                                name: format!("Scp330Bag->Eat_{index}_{candy:?}"),
                                kind: DummyActionKind::CandyEat(serial, index),
                            });
                        }
                        for (index, candy) in candies.iter().enumerate() {
                            actions.push(DummyAction {
                                group: group.to_owned(),
                                name: format!("Scp330Bag->Drop_{index}_{candy:?}"),
                                kind: DummyActionKind::CandyDrop(serial, index),
                            });
                        }
                    }
                };
            for (serial, item_type) in inventory.items(dummy) {
                let Some(name) = self.schema.enum_name("ItemType", i64::from(item_type)) else {
                    continue;
                };
                let serial_group = format!("{name} (#{serial})");
                actions.push(category(&serial_group));
                add_item_actions(&serial_group, serial, item_type, &mut actions);
                let any_group = format!("{name} (ANY)");
                actions.push(category(&any_group));
                add_item_actions(&any_group, serial, item_type, &mut actions);
            }
        }
        if self.fpc.contains_key(&dummy) && self.motors.contains_key(&dummy) {
            actions.extend(movement_actions());
        }
        actions
    }

    pub fn dummy_actions(&self, dummy: ConnectionId) -> Vec<(String, String, bool)> {
        self.collect_dummy_actions(dummy)
            .into_iter()
            .map(|action| {
                let category = matches!(action.kind, DummyActionKind::Category);
                (action.group, action.name, category)
            })
            .collect()
    }

    /// `ActionDummyCommand`: a category header selects the following actions, and only
    /// entries under that header with the requested name are invoked. Repeated `(ANY)`
    /// categories are therefore executed once per item, not as one merged action.
    #[allow(clippy::too_many_arguments)]
    pub fn execute_dummy_action(
        &mut self,
        dummy: ConnectionId,
        group: &str,
        name: &str,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> usize {
        let module = group.replace(' ', "_");
        let wanted = name.replace(' ', "_");
        let mut selected = false;
        let mut count = 0;
        for action in self.collect_dummy_actions(dummy) {
            let action_name = action.name.replace(' ', "_");
            if matches!(action.kind, DummyActionKind::Category) {
                selected = action_name == module;
                continue;
            }
            if !selected || action_name != wanted {
                continue;
            }
            count += 1;
            match action.kind {
                DummyActionKind::Equip(serial) => {
                    self.select_inventory_item(dummy, serial, players, world, server, now);
                    continue;
                }
                DummyActionKind::Holster => {
                    self.select_inventory_item(dummy, 0, players, world, server, now);
                    continue;
                }
                DummyActionKind::Drop(serial) => {
                    let mut payload = NetworkWriter::new();
                    payload.write_u16(serial).write_bool(false);
                    self.on_drop(dummy, payload.as_bytes(), players, world, server, now);
                    continue;
                }
                DummyActionKind::Use(serial, start) => {
                    let mut payload = NetworkWriter::new();
                    payload.write_u8(u8::from(!start)).write_u16(serial);
                    self.on_usable(dummy, payload.as_bytes(), server, now);
                    continue;
                }
                DummyActionKind::CandyEat(serial, index) => {
                    self.dummy_candy(dummy, serial, index, false, players, world, server, now);
                    continue;
                }
                DummyActionKind::CandyDrop(serial, index) => {
                    self.dummy_candy(dummy, serial, index, true, players, world, server, now);
                    continue;
                }
                DummyActionKind::Category => continue,
                _ => {}
            }
            let Some(role) = self.roles.get(&dummy).copied() else {
                continue;
            };
            let Some(state) = self.fpc.get(&dummy).copied() else {
                continue;
            };
            let pitch = -MAX_LOOK_ANGLE
                + (2.0 * MAX_LOOK_ANGLE) * f32::from(state.rot_v) / f32::from(u16::MAX);
            match action.kind {
                DummyActionKind::Horizontal(delta) => {
                    self.dummy_look(dummy, role.yaw + delta, pitch)
                }
                DummyActionKind::Vertical(delta) => self.dummy_look(dummy, role.yaw, pitch + delta),
                DummyActionKind::Move(local, distance) => {
                    let yaw = role.yaw.to_radians();
                    let right = [yaw.cos(), 0.0, -yaw.sin()];
                    let forward = [yaw.sin(), 0.0, yaw.cos()];
                    let direction = add(scale(right, local[0]), scale(forward, local[1]));
                    let position = self
                        .waypoints
                        .relative(add(role.position, scale(direction, distance)));
                    if let Some(motor) = self.motors.get_mut(&dummy) {
                        motor.set_dummy_received(position);
                    }
                }
                DummyActionKind::Jump => {
                    let Some(stats) = self.spawnpoints.stats(role.role as i32) else {
                        continue;
                    };
                    let effect = crate::effects::Effect::Lightweight;
                    let multiplier = effect.jump_multiplier(self.effects.intensity(dummy, effect));
                    if multiplier > 0.0 {
                        if let Some(motor) = self.motors.get_mut(&dummy) {
                            motor.force_dummy_jump(stats.speeds.jump * multiplier);
                        }
                        if let Some(state) = self.fpc.get_mut(&dummy) {
                            state.grounded = false;
                        }
                    }
                }
                DummyActionKind::Category
                | DummyActionKind::Equip(_)
                | DummyActionKind::Holster
                | DummyActionKind::Drop(_)
                | DummyActionKind::Use(_, _)
                | DummyActionKind::CandyEat(_, _)
                | DummyActionKind::CandyDrop(_, _) => {}
            }
        }
        count
    }

    fn dummy_look(&mut self, dummy: ConnectionId, yaw: f32, pitch: f32) {
        if let Some(role) = self.roles.get_mut(&dummy) {
            role.yaw = yaw.rem_euclid(360.0);
        }
        if let Some(state) = self.fpc.get_mut(&dummy) {
            state.rot_h = crate::roles::sync_horizontal(
                self.waypoints.relative_yaw(state.position.waypoint, yaw),
            );
            state.rot_v = (((pitch.clamp(-MAX_LOOK_ANGLE, MAX_LOOK_ANGLE) + MAX_LOOK_ANGLE)
                / (2.0 * MAX_LOOK_ANGLE))
                * f32::from(u16::MAX))
            .round_ties_even() as u16;
        }
    }

    /// `Scp330NetworkHandler.ServerSelectCandy` / `ServerDropCandy` on a dummy's bag.
    #[allow(clippy::too_many_arguments)]
    fn dummy_candy(
        &mut self,
        dummy: ConnectionId,
        serial: u16,
        index: usize,
        drop: bool,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let Some(value) = i8::try_from(index + 1).ok() else {
            return;
        };
        let mut payload = NetworkWriter::new();
        payload
            .write_u16(serial)
            .write_i8(if drop { -value } else { value });
        self.on_candy_selection(dummy, payload.as_bytes(), players, world, server, now);
    }

    /// Add or remove the follower, as `FollowDummyCommand` does.
    pub fn toggle_dummy_follow(&mut self, dummy: ConnectionId, target: ConnectionId) {
        if self.dummy_followers.remove(&dummy).is_none() {
            self.dummy_followers.insert(dummy, target);
        }
    }

    pub fn dummy_follow_target(&self, dummy: ConnectionId) -> Option<ConnectionId> {
        self.dummy_followers.get(&dummy).copied()
    }

    pub(super) fn update_dummy_followers(&mut self, server: &mut MirrorServer, dt: f32, now: f64) {
        let followers: Vec<_> = self.dummy_followers.iter().map(|(&d, &t)| (d, t)).collect();
        for (dummy, target) in followers {
            let positions = self.roles.get(&dummy).zip(self.roles.get(&target));
            let Some((from, to)) = positions.map(|(a, b)| (a.position, b.position)) else {
                self.dummy_followers.remove(&dummy);
                continue;
            };
            if !self.fpc.contains_key(&dummy) || !self.fpc.contains_key(&target) {
                self.dummy_followers.remove(&dummy);
                continue;
            }
            let direction = sub(to, from);
            let distance = length(direction);
            if !distance.is_finite() {
                self.dummy_followers.remove(&dummy);
            } else if distance > MAX_DISTANCE {
                self.teleport(dummy, to, server, now);
            } else if distance >= MIN_DISTANCE {
                let destination = add(from, scale(direction, dt * FOLLOW_SPEED / distance));
                let relative = self.waypoints.relative(destination);
                if let Some(motor) = self.motors.get_mut(&dummy) {
                    motor.set_dummy_received(relative);
                }
                let yaw = direction[0].atan2(direction[2]).to_degrees();
                let horizontal = (direction[0].powi(2) + direction[2].powi(2)).sqrt();
                let pitch = direction[1].atan2(horizontal).to_degrees();
                self.dummy_look(dummy, yaw, pitch);
            }
        }
    }
}
