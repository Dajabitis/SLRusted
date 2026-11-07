//! Player inventories: starting loadouts on role change (`InventoryItemProvider`,
//! `StartingInventories`), the client's item list (`TargetRefreshItems`, `TargetRefreshAmmo`),
//! selecting an item (`CmdSelectItem` → `CurItem`) and the door permissions of the held keycard.
//!
//! Items are tracked by type and serial; firearms with an automatic action work (see
//! `firearms`), other item behaviour (medical items, grenades...) is not ported yet.

use std::collections::HashMap;

use mirror_proto::{NetworkReader, NetworkWriter, RemoteCall, function_hash};
use serde::Deserialize;
use serde_json::json;
use sl_net::server::RELIABLE;
use sl_net::world::World;
use sl_net::{ConnectionId, MirrorServer};

use crate::firearms::{AddReason, AmmoBank, Effect, FirearmTemplates, Firearms};
use crate::players::Players;
use crate::roles::role;

const INVENTORY: &str = "InventorySystem.Inventory";
pub const CMD_SELECT_ITEM: &str =
    "System.Void InventorySystem.Inventory::CmdSelectItem(System.UInt16)";
pub const CMD_DROP_ITEM: &str =
    "System.Void InventorySystem.Inventory::CmdDropItem(System.UInt16,System.Boolean)";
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
    #[serde(default)]
    fields: HashMap<String, serde_json::Value>,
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
    pub categories: HashMap<i32, i32>,
    /// `PredefinedPermsDetail` of each keycard.
    pub keycard_permissions: HashMap<i32, u16>,
    /// `ItemCategory.Ammo` items (they do not take inventory slots).
    pub ammo: Vec<i32>,
    /// `BodyArmor`: helmet and vest efficacy.
    pub armor: HashMap<i32, (i32, i32)>,
    pub firearms: FirearmTemplates,
}

impl ItemData {
    pub fn parse(items_json: &str) -> serde_json::Result<Self> {
        let raw: RawItems = serde_json::from_str(items_json)?;
        let mut data = ItemData::default();
        for i in raw.items {
            data.categories.insert(i.item_type, i.category);
            // ItemCategory.Ammo is 8; 9 is body armor.
            if i.category == 8 {
                data.ammo.push(i.item_type);
            }
            if let (Some(h), Some(v)) = (
                i.fields.get("HelmetEfficacy").and_then(|v| v.as_i64()),
                i.fields.get("VestEfficacy").and_then(|v| v.as_i64()),
            ) {
                data.armor.insert(i.item_type, (h as i32, v as i32));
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
        data.firearms = FirearmTemplates::parse(items_json)?;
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

impl AmmoBank for PlayerInventory {
    fn ammo(&self, item_type: i32) -> u16 {
        self.ammo
            .iter()
            .find(|(t, _)| *t == item_type)
            .map_or(0, |(_, n)| *n)
    }

    /// `ServerAddAmmo` (ammo at 0 leaves the list).
    fn add_ammo(&mut self, item_type: i32, delta: i32) {
        let current = self.ammo(item_type) as i32;
        let new = (current + delta).clamp(0, u16::MAX as i32) as u16;
        self.ammo.retain(|(t, _)| *t != item_type);
        if new > 0 {
            self.ammo.push((item_type, new));
        }
    }
}

/// Something a firearm asked for, with the item it is about.
#[derive(Clone, Debug, PartialEq)]
pub struct Outgoing {
    pub owner: ConnectionId,
    pub serial: u16,
    pub item_type: i32,
    pub effect: Effect,
}

pub struct Inventories {
    data: ItemData,
    serial: u16,
    players: HashMap<ConnectionId, PlayerInventory>,
    pub firearms: Firearms,
    /// `AttachmentsServerHandler.PlayerPreferences`: attachment codes by weapon.
    preferences: HashMap<ConnectionId, HashMap<i32, u32>>,
    /// Firearm effects waiting to be sent.
    outbox: Vec<Outgoing>,
    /// The time of the last update.
    last_now: f64,
}

impl Inventories {
    pub fn new(data: ItemData) -> Self {
        let firearms = Firearms::new(data.firearms.clone());
        Self {
            data,
            serial: 0,
            players: HashMap::new(),
            firearms,
            preferences: HashMap::new(),
            outbox: Vec::new(),
            last_now: 0.0,
        }
    }

    /// Firearm effects since the last call.
    pub fn take_outbox(&mut self) -> Vec<Outgoing> {
        std::mem::take(&mut self.outbox)
    }

    fn push_effects(
        &mut self,
        owner: ConnectionId,
        serial: u16,
        item_type: i32,
        effects: Vec<Effect>,
    ) {
        self.outbox
            .extend(effects.into_iter().map(|effect| Outgoing {
                owner,
                serial,
                item_type,
                effect,
            }));
    }

    /// The item in hand: (serial, item type).
    pub fn current(&self, conn: ConnectionId) -> Option<(u16, i32)> {
        let p = self.players.get(&conn)?;
        p.items
            .iter()
            .copied()
            .find(|(s, _)| *s == p.current && p.current != 0)
    }

    /// `Inventory.TryGetBodyArmor`: helmet and vest efficacy of the armor carried.
    pub fn body_armor(&self, conn: ConnectionId) -> Option<(i32, i32)> {
        let p = self.players.get(&conn)?;
        p.items
            .iter()
            .find_map(|(_, t)| self.data.armor.get(t).copied())
    }

    pub fn is_ammo(&self, item_type: i32) -> bool {
        self.data.ammo.contains(&item_type)
    }

    /// Ordinary items and supported automatic firearms. Ammo, armor and SCP items
    /// need specialized pickup completors that are not handled here yet.
    pub fn can_collect(&self, conn: ConnectionId, item_type: i32) -> bool {
        let Some(&category) = self.data.categories.get(&item_type) else {
            return false;
        };
        let limit = match category {
            0 => MAX_ITEMS,
            1 | 2 => 3,
            3 => 1,
            4 if self.firearms.is_firearm(item_type) => 1,
            5 => 2,
            _ => return false,
        };
        let Some(inv) = self.players.get(&conn) else {
            return false;
        };
        inv.items.len() < MAX_ITEMS
            && inv
                .items
                .iter()
                .filter(|(_, t)| self.data.categories.get(t) == Some(&category))
                .count()
                < limit
    }

    /// Transfer the pickup's original serial, without creating a replacement item.
    #[allow(clippy::too_many_arguments)]
    pub fn collect(
        &mut self,
        conn: ConnectionId,
        serial: u16,
        item_type: i32,
        players: &Players,
        world: &World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        if serial == 0
            || players.get(conn).is_none()
            || !self.can_collect(conn, item_type)
            || self
                .players
                .values()
                .any(|p| p.items.iter().any(|(s, _)| *s == serial))
        {
            return false;
        }
        if self.firearms.is_firearm(item_type)
            && !self
                .firearms
                .get(serial)
                .is_some_and(|f| f.item_type == item_type)
        {
            return false;
        }
        self.players
            .get_mut(&conn)
            .unwrap()
            .items
            .push((serial, item_type));
        let effects = self.firearms.resync(serial);
        self.push_effects(conn, serial, item_type, effects);
        self.send(conn, players, world, server, now);
        true
    }

    /// Initialize a map firearm once, before its pickup is spawned. Its serial is retained
    /// when collected, including magazine, chamber and attachment code.
    pub fn distribute_pickup(&mut self, serial: u16, item_type: i32) {
        if self.firearms.is_firearm(item_type) {
            let mut bank = PlayerInventory::default();
            self.firearms
                .on_added(serial, item_type, AddReason::MapPickup, 0, &mut bank);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn release_item(
        &mut self,
        conn: ConnectionId,
        serial: u16,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Option<i32> {
        let p = self.players.get(&conn)?;
        let &(_, item_type) = p.items.iter().find(|(s, _)| *s == serial)?;
        let category = self.data.categories.get(&item_type).copied()?;
        if !matches!(category, 0 | 1 | 2 | 3 | 5)
            && !(category == 4 && self.firearms.is_firearm(item_type))
        {
            return None;
        }
        let effects = self.firearms.on_holstered(serial);
        self.push_effects(conn, serial, item_type, effects);
        if self.current(conn).is_some_and(|(s, _)| s == serial) {
            self.set_current(conn, 0, -1, players, world);
        }
        self.players
            .get_mut(&conn)?
            .items
            .retain(|(s, _)| *s != serial);
        // Firearms stay in the serial-indexed registry while on the ground.
        self.send(conn, players, world, server, now);
        Some(item_type)
    }

    /// `AttachmentsSetupPreference`: the attachment code a player wants on a weapon.
    pub fn on_preference(&mut self, conn: ConnectionId, payload: &[u8]) -> bool {
        let mut r = NetworkReader::new(payload);
        let (Ok(weapon), Ok(code)) = (r.read_u8(), r.read_u32()) else {
            return false;
        };
        self.preferences
            .entry(conn)
            .or_default()
            .insert(weapon as i32, code);
        true
    }

    fn preference(&self, conn: ConnectionId, item_type: i32) -> u32 {
        self.preferences
            .get(&conn)
            .and_then(|p| p.get(&item_type))
            .copied()
            .unwrap_or(0)
    }

    /// Adds an item to a player (`ServerAddItem`); firearms get their attachments and magazine.
    fn add_item(&mut self, conn: ConnectionId, item_type: i32, reason: AddReason) -> Option<u16> {
        let p = self.players.get(&conn)?;
        if p.items.len() >= MAX_ITEMS {
            return None;
        }
        let serial = self.next_serial();
        let preference = self.preference(conn, item_type);
        let inv = self.players.get_mut(&conn)?;
        inv.items.push((serial, item_type));
        if self.firearms.is_firearm(item_type) {
            let effects = self
                .firearms
                .on_added(serial, item_type, reason, preference, inv);
            self.push_effects(conn, serial, item_type, effects);
        }
        Some(serial)
    }

    /// The `give` console command: an item (`ItemAddReason.AdminCommand`, so firearms come
    /// loaded) or, for ammo, that many rounds.
    #[allow(clippy::too_many_arguments)]
    pub fn give(
        &mut self,
        conn: ConnectionId,
        item_type: i32,
        amount: u16,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Option<u16> {
        self.players.entry(conn).or_default();
        let result = if self.is_ammo(item_type) {
            self.players
                .get_mut(&conn)?
                .add_ammo(item_type, amount as i32);
            Some(0)
        } else {
            self.add_item(conn, item_type, AddReason::AdminCommand)
        };
        self.send(conn, players, world, server, now);
        result
    }

    /// `TargetRefreshAmmo` after firearms moved ammo.
    pub fn refresh(
        &self,
        conn: ConnectionId,
        players: &Players,
        world: &World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        self.send(conn, players, world, server, now);
    }

    /// An `AutosyncMessage` from a client about one of its items. An error is a message that
    /// does not deserialize.
    pub fn on_autosync(
        &mut self,
        conn: ConnectionId,
        payload: &[u8],
        now: f64,
    ) -> Result<(), mirror_proto::ReadError> {
        let (serial, item_type, data) = crate::firearms::read_autosync(payload)?;
        let Some(inv) = self.players.get_mut(&conn) else {
            return Ok(());
        };
        if !inv.items.contains(&(serial, item_type)) {
            return Ok(());
        }
        let effects = self.firearms.on_command(serial, &data, inv, now)?;
        self.push_effects(conn, serial, item_type, effects);
        Ok(())
    }

    /// The frame update of firearms in hand.
    pub fn update(&mut self, now: f64) {
        self.last_now = now;
        let held: Vec<(ConnectionId, u16, i32)> = self
            .players
            .iter()
            .filter_map(|(c, p)| {
                p.items
                    .iter()
                    .find(|(s, _)| *s == p.current && p.current != 0)
                    .map(|(s, t)| (*c, *s, *t))
            })
            .filter(|(_, _, t)| self.firearms.is_firearm(*t))
            .collect();
        for (conn, serial, item_type) in held {
            let Some(inv) = self.players.get_mut(&conn) else {
                continue;
            };
            let effects = self.firearms.update(serial, inv, now);
            self.push_effects(conn, serial, item_type, effects);
        }
    }

    pub fn command_hash() -> u16 {
        function_hash(CMD_SELECT_ITEM)
    }

    /// `ItemSerialGenerator.GenerateNext`.
    pub fn next_serial(&mut self) -> u16 {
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
        if let Some(p) = self.players.remove(&conn) {
            for (s, _) in p.items {
                self.firearms.on_removed(s);
            }
        }
        self.preferences.remove(&conn);
        self.outbox.retain(|o| o.owner != conn);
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
        let had_item = self.players.get(&conn).is_some_and(|p| p.current != 0);
        if let Some(old) = self.players.get(&conn) {
            for (s, _) in old.items.clone() {
                self.firearms.on_removed(s);
            }
        }
        // Ammo first: starting firearms load their magazine from it.
        self.players.insert(
            conn,
            PlayerInventory {
                ammo: ammo.to_vec(),
                ..Default::default()
            },
        );
        for &t in items {
            self.add_item(conn, t, AddReason::StartingItem);
        }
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
        let previous = self.current(conn);
        let next = if serial == 0 {
            None
        } else {
            Some(*p.items.iter().find(|(s, _)| *s == serial)?)
        };
        // OnHolstered, then OnEquipped.
        if let Some((s, t)) = previous {
            let effects = self.firearms.on_holstered(s);
            self.push_effects(conn, s, t, effects);
        }
        match next {
            None => {
                self.set_current(conn, 0, -1, players, world);
                Some((0, -1))
            }
            Some((s, t)) => {
                self.set_current(conn, s, t, players, world);
                let effects = self.firearms.on_equipped(s, self.last_now);
                self.push_effects(conn, s, t, effects);
                Some((s, t))
            }
        }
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
