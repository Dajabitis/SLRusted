"""Human role prefabs: role id, team and spawnpoints (`HumanRole._spawnpointHandler`).

Writes roles.json: for every HumanRole prefab, its `_roleId`, `_team`, whether its GameObject is
active (inactive roles are not loaded), and the spawnpoint handler's script with its
`RoomRoleSpawnpoint` entries.
"""

from __future__ import annotations

SCRIPT_HUMAN_ROLE = "PlayerRoles.HumanRole"


def _vec(v) -> list[float]:
    return [v["x"], v["y"], v["z"]]


def _spawnpoint(sp: dict) -> dict:
    return {
        "room": sp["_fName"],
        "zone": sp["_fZone"],
        "shape": sp["_fShape"],
        "local_point": _vec(sp["_localPoint"]),
        "look_angle": sp["_lookAngle"],
        "angle_variation": sp["_angleVar"],
        "width": sp["_width"],
        "length": sp["_length"],
        "width_points": sp["_wNum"],
        "length_points": sp["_lNum"],
        "require_distance_from": list(sp.get("_requireDistanceFrom") or []),
        "distance_required": sp.get("_distanceRequiredMeters", 0),
    }


def extract_roles(ex, files: list[str]) -> list[dict]:
    roles = []
    env = ex.load(*files)
    for _, obj, script in ex.monobehaviours(env, {SCRIPT_HUMAN_ROLE}):
        tree = ex.typetree(obj, script)
        go = ex.game_object(obj)
        if tree is None or go is None:
            continue
        handler = None
        ref = tree.get("_spawnpointHandler")
        if ref and ref.get("m_PathID"):
            reader = ex.pptr(obj, ref).deref()
            handler_script = ex.script_name(reader)
            handler_tree = ex.typetree(reader, handler_script) or {}
            handler = {
                "script": handler_script,
                "spawnpoints": [_spawnpoint(sp) for sp in handler_tree.get("Spawnpoints") or []],
            }
        roles.append({
            "role": tree["_roleId"],
            "team": tree["_team"],
            "object": go.m_Name,
            "active": bool(go.m_IsActive),
            "spawnpoint_handler": handler,
        })
    roles.sort(key=lambda r: (r["role"], r["object"]))
    return roles
