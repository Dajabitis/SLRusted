"""Shared synthetic fixtures for the audit and diff tests.

Everything here is invented: names, ids and values are NOT the game's. Real extracted data
must never be committed; these fixtures exist so the tools can be tested without the game.
"""

from __future__ import annotations

import copy
import json
from pathlib import Path


def stable_hash(text: str) -> int:
    h = 23
    for ch in text:
        h = (h * 31 + ord(ch)) & 0xFFFFFFFF
    if h >= 0x80000000:
        h -= 0x100000000
    return h & 0xFFFF


def make_schema() -> dict:
    """A tiny invented schema in the shape tools/schema-extract produces."""
    messages = []
    for name, fields in (
        ("Synthetic.PingMessage", [("Value", "System.Int32")]),
        ("Synthetic.PongMessage", [("Value", "System.Int32"), ("Tag", "System.String")]),
        ("Synthetic.RemovedMessage", []),
        ("Synthetic.Unicode+Сообщение", [("Text", "System.String")]),
    ):
        messages.append({
            "name": name,
            "assembly": "Synthetic",
            "id": stable_hash(name),
            "fields": [{"name": f, "type": t} for f, t in fields],
            "writer": "Mirror.GeneratedNetworkCode::_Write_" + name.replace("+", "/"),
            "write_steps": [
                {"field": f, "call": "Mirror.NetworkWriterExtensions::WriteInt" if t == "System.Int32"
                 else "Mirror.NetworkWriterExtensions::WriteString"}
                for f, t in fields
            ],
        })
    cmd_sig = "System.Void Synthetic.Thing::CmdDoStuff(System.UInt16)"
    rpc_sig = "System.Void Synthetic.Thing::RpcNotify(System.String)"
    target_sig = "System.Void Synthetic.Thing::TargetTell(Mirror.NetworkConnection,System.Byte)"
    schema = {
        "game_version": "1.2.3",
        "extractor": "synthetic",
        "messages": messages,
        "behaviours": [
            {
                "name": "Mirror.NetworkBehaviour", "assembly": "Mirror", "base": None,
                "is_abstract": True, "overrides_on_serialize": False,
                "sync_vars": [], "sync_objects": [], "remote_calls": [],
            },
            {
                "name": "Synthetic.BaseThing", "assembly": "Synthetic", "base": "Mirror.NetworkBehaviour",
                "is_abstract": True, "overrides_on_serialize": False,
                "sync_vars": [
                    {"name": "BaseValue", "type": "System.Int32", "hook": None, "dirty_bit": 1},
                ],
                "sync_objects": [], "remote_calls": [],
            },
            {
                "name": "Synthetic.Thing", "assembly": "Synthetic", "base": "Synthetic.BaseThing",
                "is_abstract": False, "overrides_on_serialize": False,
                "sync_vars": [
                    {"name": "State", "type": "System.Byte", "hook": None, "dirty_bit": 2},
                    {"name": "Label", "type": "System.String", "hook": None, "dirty_bit": 4},
                ],
                "sync_objects": [{"name": "Entries", "type": "Mirror.SyncList`1<System.Byte>"}],
                "remote_calls": [
                    {"kind": "Command", "signature": cmd_sig, "hash": stable_hash(cmd_sig), "requires_authority": True},
                    {"kind": "ClientRpc", "signature": rpc_sig, "hash": stable_hash(rpc_sig)},
                    {"kind": "TargetRpc", "signature": target_sig, "hash": stable_hash(target_sig)},
                ],
            },
        ],
        "enums": [
            {"name": "Synthetic.ItemType", "underlying": "System.Int32", "is_flags": False,
             "values": [{"name": "None", "value": -1}, {"name": "Alpha", "value": 0}, {"name": "Beta", "value": 1}]},
            {"name": "Synthetic.RoleTypeId", "underlying": "System.SByte", "is_flags": False,
             "values": [{"name": "Scp000", "value": 0}, {"name": "HumanA", "value": 1}, {"name": "HumanB", "value": 2}]},
        ],
        "writers": {
            "System.Int32": "Mirror.NetworkWriterExtensions::WriteInt",
            "System.String": "Mirror.NetworkWriterExtensions::WriteString",
            "System.Byte": "Mirror.NetworkWriterExtensions::WriteByte",
            "System.UInt16": "Mirror.NetworkWriterExtensions::WriteUShort",
            "Synthetic.Custom": "Synthetic.CustomSerializer::WriteCustom",
        },
        "generated_writers": {m["name"]: m["write_steps"] for m in messages},
        "status_effects": {"Synthetic.Effects.Happy": None, "Synthetic.Effects.Sad": None},
        "item_weights": {},
        "holiday_items": {},
        "static_batching_blockers": [],
        "hazard_chance_keys": {},
        "warnings": [],
    }
    return schema


def make_identities() -> dict:
    return {
        "scene": [
            {"scene_id": "00000000000000A1", "asset_id": 111, "server_only": False,
             "object": "SceneThing", "local_scale": [1, 1, 1], "local_position": [0, 0, 0],
             "local_rotation": [0, 0, 0, 1],
             "behaviours": [{"script": "Synthetic.Thing", "path": "SceneThing", "enabled": True,
                             "sync_vars": {"State": 1, "Label": "hi"}, "settings": {}}]},
        ],
        "prefabs": [
            {"scene_id": "0000000000000000", "asset_id": 222, "server_only": False,
             "object": "ThingPrefab", "local_scale": [1, 1, 1], "local_position": [0, 0, 0],
             "local_rotation": [0, 0, 0, 1],
             "behaviours": [{"script": "Synthetic.Thing", "path": "ThingPrefab", "enabled": True,
                             "sync_vars": {"State": 0}, "settings": {}}]},
        ],
        "nested": [
            {"root": "RoomA", "path": "RoomA/Inner", "scene_id": "0000000000000000", "asset_id": 333,
             "server_only": False, "object": "Inner", "local_scale": [1, 1, 1],
             "local_position": [1, 0, 0], "local_rotation": [0, 0, 0, 1],
             "behaviours": []},
        ],
    }


def make_items() -> dict:
    return {"items": [
        {"item_type": 0, "script": "Synthetic.Items.Alpha", "category": 1, "prefab": "Alpha",
         "fields": {"_weight": 0.5}, "pickup": {"asset_id": 444, "prefab": "AlphaPickup"}},
        {"item_type": 1, "script": "Synthetic.Items.Beta", "category": 2, "prefab": "Beta",
         "fields": {"_weight": 1.5}, "pickup": {"asset_id": 555, "prefab": "BetaPickup"}},
    ]}


def make_roles() -> list:
    return [
        {"role": 0, "team": 0, "script": "Synthetic.Roles.Scp000", "object": "SCP-000",
         "max_health": 2000, "subroutines": [
             {"script": "Synthetic.Scp000.AbilityOne", "fields": {"Cooldown": 5.0}},
             {"script": "Synthetic.Scp000.AbilityTwo", "fields": {"Range": 3.0}},
         ]},
        {"role": 1, "team": 1, "script": "Synthetic.Roles.HumanA", "object": "HumanA",
         "max_health": 100, "subroutines": []},
        {"role": 2, "team": 3, "script": "Synthetic.Roles.HumanB", "object": "HumanB",
         "max_health": 100, "subroutines": []},
    ]


def make_mapgen() -> dict:
    return {
        "rooms": {
            "synthetic.assets:1001": {
                "prefab": "RoomA", "name": 1, "shape": 1, "zone": 1,
                "min_amount": 1, "max_amount": 1,
                "identities": [{"path": "RoomA/Inner", "local_position": [1, 0, 0]}],
                "connector_spawnpoints": [{"path": "RoomA/Door", "local_position": [5, 0, 0]}],
                "renderer_bounds": [[0, 0, 0]],
            },
        },
        "connectors": {"c1": {"prefab": "ConnA", "asset_id": 666, "is_door": True}},
        "generators": [], "pair_definitions": [], "structures": [], "item_scenarios": [],
    }


def make_colliders() -> dict:
    return {
        "layers": ["Default", "Wall"],
        "collision_matrix": [[True, True], [True, False]],
        "dynamics": {"gravity": -9.81, "fixed_step": 0.02},
        "meshes": [{"vertices": "AAAA", "indices": "AAAA"}],
        "terrains": [],
        "prefabs": {
            "room:synthetic.assets:1001": [
                {"layer": 1, "trigger": False, "matrix": [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0],
                 "path": "RoomA/Wall", "shape": "box"},
            ],
        },
        "failures": 0,
    }


def make_manifest() -> dict:
    return {"unity_version": "6000.0.1f1", "build_scenes": ["Assets/Menu.unity", "Assets/Facility.unity"],
            "typetree_failures": {}}


def write_export(root: Path, schema=None, identities=None, items=None, roles=None,
                 mapgen=None, colliders=None, manifest=None) -> None:
    (root / "schema").mkdir(parents=True, exist_ok=True)
    (root / "world").mkdir(parents=True, exist_ok=True)
    (root / "schema" / "schema.json").write_text(
        json.dumps(schema if schema is not None else make_schema(), indent=1), encoding="utf-8")
    for name, value, default in (
        ("identities.json", identities, make_identities),
        ("items.json", items, make_items),
        ("roles.json", roles, make_roles),
        ("mapgen.json", mapgen, make_mapgen),
        ("colliders.json", colliders, make_colliders),
        ("world_manifest.json", manifest, make_manifest),
    ):
        (root / "world" / name).write_text(
            json.dumps(value if value is not None else default(), indent=1), encoding="utf-8")


def mutated(kind: str) -> dict:
    """A schema/export section with one specific breaking change applied."""
    s = make_schema()
    if kind == "new_message":
        s["messages"].append({"name": "Synthetic.ExtraMessage", "assembly": "Synthetic",
                              "id": stable_hash("Synthetic.ExtraMessage"), "fields": [], "write_steps": []})
    elif kind == "removed_message":
        s["messages"] = [m for m in s["messages"] if m["name"] != "Synthetic.RemovedMessage"]
    elif kind == "rpc_hash":
        rc = s["behaviours"][2]["remote_calls"][1]
        rc["signature"] = "System.Void Synthetic.Thing::RpcNotify(System.String,System.Byte)"
        rc["hash"] = stable_hash(rc["signature"])
    elif kind == "payload":
        m = next(m for m in s["messages"] if m["name"] == "Synthetic.PingMessage")
        m["fields"].append({"name": "Extra", "type": "System.Byte"})
        m["write_steps"].append({"field": "Extra", "call": "Mirror.NetworkWriterExtensions::WriteByte"})
    elif kind == "dirty_bit":
        svs = s["behaviours"][2]["sync_vars"]
        svs[0], svs[1] = svs[1], svs[0]
        svs[0]["dirty_bit"], svs[1]["dirty_bit"] = 2, 4
    elif kind == "enum_value":
        s["enums"][0]["values"][2]["value"] = 7
    elif kind == "reorder":
        s["messages"] = list(reversed(s["messages"]))
        s["behaviours"] = list(reversed(s["behaviours"]))
        s["enums"] = list(reversed(s["enums"]))
    elif kind == "custom_writer":
        s["writers"]["Synthetic.Custom"] = "Synthetic.CustomSerializer::WriteCustomV2"
    else:
        raise ValueError(kind)
    return s


def make_workspace(root: Path) -> None:
    """A tiny fake Rust workspace exercising the scanner's matcher."""
    crate = root / "crates" / "fake-game" / "src"
    crate.mkdir(parents=True)
    (root / "crates" / "fake-game" / "tests").mkdir(parents=True)
    (root / "Cargo.toml").write_text("[workspace]\nmembers = [\"crates/*\"]\n", encoding="utf-8")
    (crate / "lib.rs").write_text(
        '''pub mod protocol {
    pub const PING: &str = "Synthetic.PingMessage";
    pub const CMD_DO_STUFF: &str = "System.Void Synthetic.Thing::CmdDoStuff(System.UInt16)";
    pub const RPC_NOTIFY: &str = "System.Void Synthetic.Thing::RpcNotify(System.String)";
}
pub mod item {
    pub const NONE: i32 = -1;
    pub const ALPHA: i32 = 0;
}
pub mod role {
    pub const SCP_000: i8 = 0;
    pub const HUMAN_A: i8 = 1;
}
pub fn send_ping(w: &mut Vec<u8>) {
    let id = message_id(protocol::PING);
    w.push(id as u8);
}
pub fn handle_state(t: &Thing) -> u8 {
    let i = t.sync_var_index("State").unwrap();
    i as u8
}
#[cfg(test)]
mod tests {
    #[test]
    fn ping_roundtrip() {
        let _ = "Synthetic.PingMessage";
    }
}
''', encoding="utf-8")
    main = root / "crates" / "fake-server" / "src"
    main.mkdir(parents=True)
    (main / "main.rs").write_text(
        '''fn run() {
    let cmd_hash = function_hash(fake_game::protocol::CMD_DO_STUFF);
    match event {
        Event::Message { conn, id, payload }
            if id == message_id(fake_game::protocol::PING) =>
        {
            session.on_ping(conn, &payload);
        }
        Event::Command { conn, call } if call.function_hash == cmd_hash => {
            session.on_do_stuff(conn, &call.payload);
        }
        _ => {}
    }
}
''', encoding="utf-8")
    (root / "crates" / "fake-game" / "tests" / "wire.rs").write_text(
        '''#[test]
fn ping_bytes() {
    let name = "Synthetic.PingMessage";
    assert!(!name.is_empty());
}
#[test]
fn orphan() {
    let name = "Synthetic.GoneMessage";
    assert!(!name.is_empty());
}
''', encoding="utf-8")