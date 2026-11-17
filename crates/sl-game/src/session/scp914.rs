//! Session integration for the SCP-914 control cycle and player/pickup processing.

use mirror_proto::{NetworkWriter, RemoteCall, function_hash};
use serde_json::json;
use sl_net::world::World;
use sl_net::{ConnectionId, MirrorServer, server::RELIABLE};
use sl_proto::ObjectTemplate;

use super::{Log, Session};
use crate::doors::{Doors, MAX_DISTANCE};
use crate::geometry::{add, rotate, sqr_distance};
use crate::objects::set_sync_var;
use crate::players::Players;

const SCRIPT: &str = "Scp914.Scp914Controller";
const RPC_PLAY_SOUND: &str = "System.Void Scp914.Scp914Controller::RpcPlaySound(System.Byte)";

impl Session {
    pub fn set_scp914_recipes(&mut self, recipes: crate::scp914::Recipes) {
        self.scp914_recipes = recipes;
    }

    pub fn add_scp914(
        &mut self,
        id: u32,
        template: &ObjectTemplate,
        root_position: [f32; 3],
        root_rotation: [f32; 4],
    ) -> Result<(), String> {
        let b = &template.behaviours[template
            .behaviour_index(SCRIPT)
            .ok_or("SCP-914 Controller component missing")?];
        let names = b
            .settings
            .get("Doors")
            .and_then(serde_json::Value::as_array)
            .ok_or("SCP-914 Doors missing; regenerate identities.json")?;
        let doors = names
            .iter()
            .map(|v| {
                v.as_str()
                    .ok_or_else(|| "invalid SCP-914 door name".to_owned())
                    .and_then(|name| {
                        self.facility
                            .find_named_near(name, root_position)
                            .ok_or_else(|| format!("SCP-914 door {name} not found in facility"))
                    })
            })
            .collect::<Result<Vec<_>, _>>()?;
        let doors_open = true;
        self.scp914 = Some(crate::scp914::Instance::from_template(
            id,
            template,
            root_position,
            root_rotation,
            doors,
            doors_open,
        )?);
        Ok(())
    }

    pub fn scp914_handles(&self, id: u32) -> bool {
        self.scp914.as_ref().is_some_and(|s| s.net_id == id)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn interact_scp914(
        &mut self,
        conn: ConnectionId,
        id: u32,
        collider: u8,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        if !self.can_interact(conn) || !self.scp914_handles(id) {
            return false;
        }
        let Some(state) = self.roles.get(&conn) else {
            return false;
        };
        let Some(station) = self.scp914.as_mut() else {
            return false;
        };
        let Some(target) = station.template.colliders.iter().find(|c| {
            c.collider_id == collider && c.target.as_ref().is_some_and(|t| t.script == SCRIPT)
        }) else {
            return false;
        };
        let point = add(
            self.facility
                .objects
                .get(&id)
                .map_or([0.0; 3], |o| o.position),
            rotate(
                self.facility
                    .objects
                    .get(&id)
                    .map_or([0.0, 0.0, 0.0, 1.0], |o| o.rotation),
                target.point,
            ),
        );
        if !state.position.iter().all(|v| v.is_finite())
            || sqr_distance(state.position, point) > MAX_DISTANCE.powi(2)
        {
            return false;
        }
        let event = station.controller.interact(collider, None);
        let Some(event) = event else { return true };
        match event {
            crate::scp914::Event::KnobChanged { current, .. } => {
                if let Some(object) = world.get_mut(id) {
                    let _ = set_sync_var(
                        &self.schema,
                        &station.template,
                        object,
                        SCRIPT,
                        "_knobSetting",
                        json!(current),
                    );
                }
                self.scp914_sound(0, world, server, now);
            }
            crate::scp914::Event::BeginCycle => self.scp914_sound(1, world, server, now),
            _ => {}
        }
        let _ = players;
        true
    }

    pub fn update_scp914(
        &mut self,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        doors: &mut Doors,
        now: f64,
        dt: f64,
    ) -> Vec<Log> {
        let Some(station) = self.scp914.as_mut() else {
            return Vec::new();
        };
        let events = station.controller.update(dt);
        let snapshot = station.clone();
        let _ = station;
        let mut logs = Vec::new();
        for event in events {
            match event {
                crate::scp914::Event::CloseDoors => {
                    for id in &snapshot.doors {
                        doors.set_open(world, *id, false);
                    }
                    if let Some(s) = self.scp914.as_mut() {
                        s.controller.set_doors_open(false);
                    }
                }
                crate::scp914::Event::OpenDoors => {
                    for id in &snapshot.doors {
                        doors.set_open(world, *id, true);
                    }
                    if let Some(s) = self.scp914.as_mut() {
                        s.controller.set_doors_open(true);
                    }
                }
                crate::scp914::Event::UpgradeContents { setting, mode } => {
                    self.scp914_upgrade_players(
                        players, world, server, now, setting, mode, &snapshot,
                    );
                    logs.extend(
                        self.scp914_upgrade_items(world, server, now, setting, mode, &snapshot),
                    );
                }
                _ => {}
            }
        }
        logs
    }

    #[allow(clippy::too_many_arguments)]
    fn scp914_upgrade_players(
        &mut self,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
        setting: u8,
        mode: u8,
        station: &crate::scp914::Instance,
    ) {
        let inventory_mode =
            mode & crate::scp914::mode::INVENTORY == crate::scp914::mode::INVENTORY;
        let held_only =
            inventory_mode && mode & crate::scp914::mode::HELD == crate::scp914::mode::HELD;
        let mut moving = Vec::new();
        for &conn in &self.order {
            let Some(role) = self.roles.get(&conn) else {
                continue;
            };
            if !role.is_alive() || !station.contains(role.position) {
                continue;
            }
            if self.physics.as_ref().is_some_and(|p| {
                p.linecast(
                    role.position,
                    station.intake_position,
                    p.layers.mask(&["Default", "Door"]),
                )
            }) {
                continue;
            }
            moving.push(conn);
        }
        for conn in moving {
            let Some(position) = self.roles.get(&conn).map(|r| r.position) else {
                continue;
            };
            let output = station.move_to_output(position);
            self.teleport(conn, output, server, now);
            if inventory_mode {
                self.scp914_upgrade_inventory(
                    conn, players, world, server, now, setting, held_only,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn scp914_upgrade_inventory(
        &mut self,
        conn: ConnectionId,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
        setting: u8,
        held_only: bool,
    ) {
        let Some(inventory) = self.inventories.as_ref() else {
            return;
        };
        let held = inventory.current(conn).map(|(serial, _)| serial);
        let items = inventory.items(conn);
        for (serial, item_type) in items {
            if held_only && Some(serial) != held {
                continue;
            }
            let Some(action) =
                self.scp914_recipes
                    .action(item_type, setting, rand::random::<f32>())
            else {
                continue;
            };
            let outputs = match action {
                crate::scp914::SpecialAction::Items(outputs) => outputs,
                crate::scp914::SpecialAction::PreserveAndCharge => {
                    if let Some(inv) = self.inventories.as_mut() {
                        let effects = inv.firearms.on_scp914_recharge(serial);
                        for e in effects {
                            let _ = e;
                        }
                        inv.refresh(conn, players, world, server, now);
                    }
                    continue;
                }
                crate::scp914::SpecialAction::SetMicroHid { broken, energy } => {
                    if let Some(inv) = self.inventories.as_mut() {
                        let _ = inv.microhids.set_scp914_state(serial, broken, energy);
                    }
                    continue;
                }
                _ => continue,
            };
            if outputs.as_slice() == [item_type] {
                continue;
            }
            let Some(inv) = self.inventories.as_mut() else {
                return;
            };
            if inv
                .release_item(conn, serial, players, world, server, now)
                .is_none()
            {
                continue;
            }
            for target in outputs
                .into_iter()
                .filter(|t| *t != crate::scp914::item_type::NONE)
            {
                inv.give(conn, target, 1, players, world, server, now);
            }
        }
    }

    fn scp914_upgrade_items(
        &mut self,
        _world: &mut World,
        _server: &mut MirrorServer,
        _now: f64,
        _setting: u8,
        _mode: u8,
        _station: &crate::scp914::Instance,
    ) -> Vec<Log> {
        // Pending: authoritative pickup replacement and state preservation (STATUS.md section 5).
        Vec::new()
    }

    fn scp914_sound(&self, sound: u8, world: &mut World, server: &mut MirrorServer, now: f64) {
        let Some(station) = self.scp914.as_ref() else {
            return;
        };
        let mut writer = NetworkWriter::new();
        writer.write_u8(sound);
        world.send_rpc(
            server,
            RemoteCall {
                net_id: station.net_id,
                component_index: station.behaviour_index,
                function_hash: function_hash(RPC_PLAY_SOUND),
                payload: writer.into_bytes(),
            },
            true,
            RELIABLE,
            now,
        );
    }
}
