"""Networked objects with their NetworkBehaviours, for spawn messages.

For every NetworkIdentity in the Facility scene and in the prefab files, the behaviours in
`GetComponentsInChildren<NetworkBehaviour>(includeInactive: true)` order (depth-first pre-order,
a GameObject's components before its children), each with its sync settings and the serialized
values of its SyncVar fields (names from the schema, across the class hierarchy). Those values
are what a freshly instantiated object holds before server code changes them.
"""

from __future__ import annotations

import json
from pathlib import Path

SCRIPT_IDENTITY = "Mirror.NetworkIdentity"
SCRIPT_EFFECTS = "PlayerEffectsController"


def _jsonable(v):
    if isinstance(v, dict):
        return {k: _jsonable(x) for k, x in v.items()}
    if isinstance(v, (list, tuple)):
        return [_jsonable(x) for x in v]
    if isinstance(v, bytes):
        return list(v)
    if isinstance(v, float) and v != v:
        return None
    return v


class Behaviours:
    def __init__(self, schema_path: Path):
        schema = json.loads(schema_path.read_text(encoding="utf-8"))
        self.by_name = {b["name"]: b for b in schema["behaviours"]}

    def sync_var_names(self, script: str) -> list[str]:
        """SyncVar field names, base class first (dirty bit order)."""
        chain = []
        name = script
        while name in self.by_name:
            chain.append(self.by_name[name])
            name = self.by_name[name]["base"]
        return [v["name"] for b in reversed(chain) for v in b["sync_vars"]]


def _transform(go):
    for comp in go.m_Component:
        reader = comp.component.deref()
        if reader.type.name in ("Transform", "RectTransform"):
            return reader.read()
    return None


def _behaviours(ex, info: Behaviours, root_go) -> list[dict]:
    result = []

    def walk(go, path: str):
        for comp in go.m_Component:
            reader = comp.component.deref()
            if reader.type.name != "MonoBehaviour":
                continue
            script = ex.script_name(reader)
            if script not in info.by_name:
                continue
            tree = ex.typetree(reader, script)
            entry = {"script": script, "path": path, "enabled": bool(reader.get_raw_data()[12])}
            if tree is None:
                entry["typetree"] = False
            else:
                entry["sync_mode"] = tree.get("syncMode", 0)
                entry["sync_direction"] = tree.get("syncDirection", 0)
                entry["sync_interval"] = tree.get("syncInterval", 0.0)
                entry["sync_vars"] = {n: _jsonable(tree.get(n)) for n in info.sync_var_names(script)}
                if script == SCRIPT_EFFECTS:
                    entry["effects"] = _effects(ex, ex.pptr(reader, tree["effectsGameObject"]).read())
            result.append(entry)
        transform = _transform(go)
        if transform is None:
            return
        for child_ptr in transform.m_Children:
            child_go = child_ptr.read().m_GameObject.read()
            walk(child_go, f"{path}/{child_go.m_Name}")

    walk(root_go, root_go.m_Name)
    return result


def _effects(ex, root_go) -> list[dict]:
    """MonoBehaviours under `effectsGameObject` in GetComponentsInChildren order, with whether
    their GameObject is active in the hierarchy (the effect lookup skips inactive ones)."""
    result = []

    def walk(go, active: bool):
        active = active and bool(go.m_IsActive)
        for comp in go.m_Component:
            reader = comp.component.deref()
            if reader.type.name == "MonoBehaviour":
                result.append({"script": ex.script_name(reader), "object": go.m_Name, "active": active})
        transform = _transform(go)
        for child_ptr in transform.m_Children if transform is not None else []:
            walk(child_ptr.read().m_GameObject.read(), active)

    # Awake runs on the prefab instance, whose effects root is activated only in Start.
    walk(root_go, True)
    return result


def _identity(ex, info: Behaviours, obj) -> dict | None:
    tree = ex.typetree(obj, SCRIPT_IDENTITY)
    go = ex.game_object(obj)
    if tree is None or go is None:
        return None
    t = _transform(go)
    s = t.m_LocalScale if t is not None else None
    return {
        "scene_id": f"{tree['sceneId']:016X}",
        "asset_id": tree["_assetId"],
        "server_only": bool(tree.get("serverOnly")),
        "visible": tree.get("visible", 0),
        "object": go.m_Name,
        "is_root": t is None or t.m_Father.m_PathID == 0,
        "local_scale": [s.x, s.y, s.z] if s is not None else [1.0, 1.0, 1.0],
        "local_position": [t.m_LocalPosition.x, t.m_LocalPosition.y, t.m_LocalPosition.z] if t is not None else [0.0] * 3,
        "local_rotation": [t.m_LocalRotation.x, t.m_LocalRotation.y, t.m_LocalRotation.z, t.m_LocalRotation.w]
        if t is not None else [0.0, 0.0, 0.0, 1.0],
        "behaviours": _behaviours(ex, info, go),
        "net_id_waypoint": any(
            c.component.deref().type.name == "MonoBehaviour"
            and ex.script_name(c.component.deref()) == "RelativePositioning.NetIdWaypoint"
            for c in go.m_Component
        ),
    }


def _path_from_root(go) -> tuple[str, str]:
    """(root object name, path from the root, root name included), like the map generator's."""
    names = [go.m_Name]
    t = _transform(go)
    while t is not None and t.m_Father.m_PathID != 0:
        go = t.m_Father.read().m_GameObject.read()
        names.append(go.m_Name)
        t = _transform(go)
    return names[-1], "/".join(reversed(names))


def extract_identities(ex, scene_file: str, prefab_files: list[str], schema_path: Path) -> dict:
    info = Behaviours(schema_path)

    scene = []
    for _, obj, _ in ex.monobehaviours(ex.load(scene_file), {SCRIPT_IDENTITY}):
        entry = _identity(ex, info, obj)
        if entry is not None:
            scene.append(entry)
    scene.sort(key=lambda x: x["scene_id"])

    # A prefab's own root wins over copies nested in other prefabs (rooms).
    # Identities inside other prefabs (rooms): their own copy, by root prefab and path.
    prefabs: dict[int, dict] = {}
    nested: dict[tuple[str, str], dict] = {}
    for sf, obj, _ in ex.monobehaviours(ex.load(*prefab_files), {SCRIPT_IDENTITY}):
        entry = _identity(ex, info, obj)
        if entry is None:
            continue
        if not entry["is_root"]:
            root, path = _path_from_root(ex.game_object(obj))
            nested.setdefault((root, path), {**entry, "root": root, "path": path, "file": sf.name})
        if not entry["asset_id"]:
            continue
        entry["file"] = sf.name
        current = prefabs.get(entry["asset_id"])
        if current is None or (entry["is_root"] and not current["is_root"]):
            prefabs[entry["asset_id"]] = entry
    return {
        "scene": scene,
        "prefabs": sorted(prefabs.values(), key=lambda x: x["asset_id"]),
        "nested": [nested[k] for k in sorted(nested)],
    }
