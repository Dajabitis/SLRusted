//! Player inventories: starting loadouts on role change (`InventoryItemProvider`,
//! `StartingInventories`), the client's item list (`TargetRefreshItems`, `TargetRefreshAmmo`),
//! selecting an item (`CmdSelectItem` → `CurItem`) and the door permissions of the held keycard.
//!
//! Items are tracked by type and serial only; item behaviour (firearms, medical items...) is
//! not ported yet.

use std::collections::HashMap;

use mirror_proto::{NetworkReader, NetworkWriter, RemoteCall, function_hash};
use serde::Deserialize;
use serde_json::json;
use sl_net::server::RELIABLE;
use sl_net::world::World;
use sl_net::{ConnectionId, MirrorServer};

use crate::players::Players;
use crate::roles::role;

const INVENTORY: &str = "InventorySystem.Inventory";
pub const CMD_SELECT_ITEM: &str =
    "System.Void InventorySystem.Inventory::CmdSelectItem(System.UInt16)";
const TARGET_REFRESH_ITEMS: &str = "System.Void InventorySystem.Inventory::TargetRefreshItems(InventorySystem.Items.ItemIdentifier[])";
const TARGET_REFRESH_AMMO: &str =
    "System.Void InventorySystem.Inventory::TargetRefreshAmmo(System.Byte[],System.UInt16[])";

/// `ItemType` values used by the loadouts.
pub mod item {
    pub const KEYCARD_SCIENTIST: i32 = 1;
    pub const KEYCARD_GUARD: i32 = 4;
    pub const KEYCARD_MTF_PRIVATE: i32 = 5;
    pub const KEYCARD_MTF_OPERATIVE: i32 = 7;
    pub const KEYCARD_MTF_CAPTAIN: i32 = 8;
    pub const RADIO: i32 = 12;
    pub const MEDKIT: i32 = 14;
    pub const GUN_E11SR: i32 = 20;
    pub const GUN_CROSSVEC: i32 = 21;
    pub const AMMO_556: i32 = 22;
    pub const GUN_FSP9: i32 = 23;
    pub const GRENADE_HE: i32 = 25;
    pub const GRENADE_FLASH: i32 = 26;
    pub const AMMO_9: i32 = 29;
    pub const ADRENALINE: i32 = 33;
    pub const ARMOR_LIGHT: i32 = 36;
    pub const ARMOR_COMBAT: i32 = 37;
    pub const ARMOR_HEAVY: i32 = 38;
    pub const GUN_FRMG0: i32 = 52;
}

/// `UserInventory` limit for non-ammo items.
const MAX_ITEMS: usize = 8;

/// `StartingInventories.DefinedInventories`: items and reserve ammo (roles spawned so far).
fn loadout(r: i8) -> (&'static [i32], &'static [(i32, u16)]) {
    use item::*;
    match r {
        role::SCIENTIST => (&[KEYCARD_SCIENTIST, MEDKIT], &[]),
        role::FACILITY_GUARD => (
            &[
                KEYCARD_GUARD,
                GUN_FSP9,
                MEDKIT,
                GRENADE_FLASH,
                RADIO,
                ARMOR_LIGHT,
            ],
            &[(AMMO_9, 60)],
        ),
        13 => (
            &[
                KEYCARD_MTF_OPERATIVE,
                GUN_CROSSVEC,
                MEDKIT,
                RADIO,
                ARMOR_COMBAT,
            ],
            &[(AMMO_9, 160), (AMMO_556, 40)],
        ),
        11 => (
            &[
                KEYCARD_MTF_OPERATIVE,
                GUN_E11SR,
                MEDKIT,
                GRENADE_HE,
                RADIO,
                ARMOR_COMBAT,
            ],
            &[(AMMO_9, 40), (AMMO_556, 120)],
        ),
        4 => (
            &[
                KEYCARD_MTF_OPERATIVE,
                GUN_E11SR,
                MEDKIT,
                MEDKIT,
                GRENADE_HE,
                RADIO,
                ARMOR_COMBAT,
            ],
            &[(AMMO_9, 40), (AMMO_556, 150)],
        ),
        12 => (
            &[
                KEYCARD_MTF_CAPTAIN,
                GUN_FRMG0,
                ADRENALINE,
                MEDKIT,
                GRENADE_HE,
                RADIO,
                ARMOR_HEAVY,
            ],
            &[(AMMO_9, 40), (AMMO_556, 230)],
        ),
        _ => (&[], &[]),
    }
}

#[derive(Deserialize)]
struct RawItems {
    items: Vec<RawItem>,
}

#[derive(Deserialize)]
struct RawItem {
    item_type: i32,
    category: i32,
    #[serde(default)]
    keycard_details: Option<Vec<RawDetail>>,
}

#[derive(Deserialize)]
struct RawDetail {
    script: String,
    #[serde(default)]
    fields: HashMap<String, serde_json::Value>,
}

/// `KeycardLevels.AdminLevels`.
const ADMIN_LEVELS: [u16; 4] = [0, 1 | 4, 2, 8];

/// `KeycardLevels.Permissions`.
pub fn level_permissions(containment: i64, armory: i64, admin: i64) -> u16 {
    let mut flags = 0u16;
    for i in 0..containment.clamp(0, 3) {
        flags |= 16 << i;
    }
    for j in 0..armory.clamp(0, 3) {
        flags |= 128 << j;
    }
    for k in 0..admin.clamp(0, 3) {
        flags |= ADMIN_LEVELS[k as usize + 1];
    }
    flags
}

/// Item facts the server needs: categories and keycard permissions (`items.json`).
#[derive(Debug, Default)]
pub struct ItemData {
    /// `PredefinedPermsDetail` of each keycard.
    pub keycard_permissions: HashMap<i32, u16>,
    /// `ItemCategory.Ammo` items (they do not take inventory slots).
    pub ammo: Vec<i32>,
}

impl ItemData {
    pub fn parse(items_json: &str) -> serde_json::Result<Self> {
        let raw: RawItems = serde_json::from_str(items_json)?;
        let mut data = ItemData::default();
        for i in raw.items {
            // ItemCategory.Ammo is 9.
            if i.category == 9 {
                data.ammo.push(i.item_type);
            }
            for d in i.keycard_details.iter().flatten() {
                if d.script.ends_with("PredefinedPermsDetail") {
                    let level = |k: &str| d.fields.get(k).and_then(|v| v.as_i64()).unwrap_or(0);
                    data.keycard_permissions.insert(
                        i.item_type,
                        level_permissions(
                            level("_containmentLevel"),
                            level("_armoryLevel"),
                            level("_adminLevel"),
                        ),
                    );
                }
            }
        }
        Ok(data)
    }
}

#[derive(Debug, Default, Clone)]
struct PlayerInventory {
    /// (serial, item type), in the order they were added.
    items: Vec<(u16, i32)>,
    ammo: Vec<(i32, u16)>,
    current: u16,
}

pub struct Inventories {
    data: ItemData,
    serial: u16,
    players: HashMap<ConnectionId, PlayerInventory>,
}

impl Inventories {
    pub fn new(data: ItemData) -> Self {
        Self {
            data,
            serial: 0,
            players: HashMap::new(),
        }
    }

    pub fn command_hash() -> u16 {
        function_hash(CMD_SELECT_ITEM)
    }

    /// `ItemSerialGenerator.GenerateNext`.
    fn next_serial(&mut self) -> u16 {
        if self.serial > 65000 {
            self.serial = 0;
        }
        self.serial += 1;
        self.serial
    }

    pub fn items(&self, conn: ConnectionId) -> Vec<(u16, i32)> {
        self.players
            .get(&conn)
            .map(|p| p.items.clone())
            .unwrap_or_default()
    }

    pub fn on_disconnected(&mut self, conn: ConnectionId) {
        self.players.remove(&conn);
    }

    /// The door permissions the player holds: those of the keycard in hand
    /// (`DoorPermissionsPolicy.CheckPermissions` via `CurInstance`).
    pub fn held_permissions(&self, conn: ConnectionId) -> u16 {
        let Some(p) = self.players.get(&conn) else {
            return 0;
        };
        let Some(&(_, t)) = p
            .items
            .iter()
            .find(|(s, _)| *s == p.current && p.current != 0)
        else {
            return 0;
        };
        self.data.keycard_permissions.get(&t).copied().unwrap_or(0)
    }

    /// `ServerGrantLoadout` on a role change: the inventory is reset, then the role's ammo and
    /// items are added and sent to the owner.
    pub fn grant_loadout(
        &mut self,
        conn: ConnectionId,
        r: i8,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let (items, ammo) = loadout(r);
        let mut inv = PlayerInventory {
            ammo: ammo.to_vec(),
            ..Default::default()
        };
        let had_item = self.players.get(&conn).is_some_and(|p| p.current != 0);
        for &t in items {
            if inv.items.len() >= MAX_ITEMS && !self.data.ammo.contains(&t) {
                continue;
            }
            let serial = self.next_serial();
            inv.items.push((serial, t));
        }
        self.players.insert(conn, inv);
        if had_item {
            self.set_current(conn, 0, -1, players, world);
        }
        self.send(conn, players, world, server, now);
    }

    fn set_current(
        &mut self,
        conn: ConnectionId,
        serial: u16,
        item_type: i32,
        players: &Players,
        world: &mut World,
    ) {
        if let Some(p) = self.players.get_mut(&conn) {
            p.current = serial;
        }
        let Some(handle) = players.get(conn) else {
            return;
        };
        if let Some(object) = world.get_mut(handle.net_id) {
            let _ = players.factory.set(
                object,
                INVENTORY,
                "CurItem",
                json!({ "TypeId": item_type, "SerialNumber": serial }),
            );
        }
    }

    /// `TargetRefreshItems` and `TargetRefreshAmmo` to the owner.
    fn send(
        &self,
        conn: ConnectionId,
        players: &Players,
        world: &World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let (Some(handle), Some(component), Some(inv)) = (
            players.get(conn),
            players.factory.component_index(INVENTORY),
            self.players.get(&conn),
        ) else {
            return;
        };
        let mut items = NetworkWriter::new();
        items.write_array_len(Some(inv.items.len()));
        for (serial, t) in &inv.items {
            // ItemIdentifier: ItemType (written as an int), serial.
            items.write_i32(*t).write_u16(*serial);
        }
        let mut ammo = NetworkWriter::new();
        let keys: Vec<u8> = inv.ammo.iter().map(|(t, _)| *t as u8).collect();
        ammo.write_bytes_and_size(Some(&keys));
        ammo.write_array_len(Some(inv.ammo.len()));
        for (_, n) in &inv.ammo {
            ammo.write_u16(*n);
        }
        for (signature, payload) in [(TARGET_REFRESH_ITEMS, items), (TARGET_REFRESH_AMMO, ammo)] {
            let call = RemoteCall {
                net_id: handle.net_id,
                component_index: component,
                function_hash: function_hash(signature),
                payload: payload.into_bytes(),
            };
            world.send_target_rpc(server, call, Some(conn), RELIABLE, now);
        }
    }

    /// `CmdSelectItem(serial)` → `ServerSelectItem` (every item allows equipping and holstering).
    pub fn select(
        &mut self,
        conn: ConnectionId,
        payload: &[u8],
        players: &Players,
        world: &mut World,
    ) -> Option<(u16, i32)> {
        let serial = NetworkReader::new(payload).read_u16().ok()?;
        let p = self.players.get(&conn)?;
        if serial == p.current {
            return None;
        }
        if serial == 0 {
            self.set_current(conn, 0, -1, players, world);
            return Some((0, -1));
        }
        let &(_, t) = p.items.iter().find(|(s, _)| *s == serial)?;
        self.set_current(conn, serial, t, players, world);
        Some((serial, t))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keycard_levels() {
        // Scientist: containment 2.
        assert_eq!(level_permissions(2, 0, 0), 16 | 32);
        // Guard: 1/1/1 → containment one, armory one, checkpoints and intercom.
        assert_eq!(level_permissions(1, 1, 1), 16 | 128 | 1 | 4);
        // O5: everything but SCP override.
        assert_eq!(
            level_permissions(3, 3, 3),
            16 | 32 | 64 | 128 | 256 | 512 | 1 | 4 | 2 | 8
        );
    }
}
