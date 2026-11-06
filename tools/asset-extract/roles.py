"""Role prefabs: human roles (`HumanRole`) and SCPs (`FpcStandardScp`) with their spawnpoints.

Writes roles.json: for every HumanRole prefab, its `_roleId`, `_team`, whether its GameObject is
active (inactive roles are not loaded), and the spawnpoint handler's script with its
`RoomRoleSpawnpoint` entries.
"""

from __future__ import annotations

SCRIPT_HUMAN_ROLE = "PlayerRoles.HumanRole"
# FpcStandardScp subclasses (the playable SCPs and SCP-049-2).
SCP_ROLE_SCRIPTS = {
    "PlayerRoles.PlayableScps.Scp049.Scp049Role",
    "PlayerRoles.PlayableScps.Scp049.Zombies.ZombieRole",
    "PlayerRoles.PlayableScps.Scp096.Scp096Role",
    "PlayerRoles.PlayableScps.Scp106.Scp106Role",
    "PlayerRoles.PlayableScps.Scp173.Scp173Role",
    "PlayerRoles.PlayableScps.Scp3114.Scp3114Role",
    "PlayerRoles.PlayableScps.Scp939.Scp939Role",
}


def _json_float(v):
    """Infinite tangents as strings, like mapgen.json (JSON has no infinity)."""
    if isinstance(v, float) and v in (float("inf"), float("-inf")):
        return "Infinity" if v > 0 else "-Infinity"
    return v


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


def _handler(ex, obj, ref) -> dict | None:
    if not ref or not ref.get("m_PathID"):
        return None
    reader = ex.pptr(obj, ref).deref()
    handler_script = ex.script_name(reader)
    handler_tree = ex.typetree(reader, handler_script) or {}
    return {
        "script": handler_script,
        # StandardSpawnpointHandler lists spawnpoints; ScpStandardSpawnpoint has a single one.
        "spawnpoints": [_spawnpoint(sp) for sp in handler_tree.get("Spawnpoints") or []]
        + ([_spawnpoint(handler_tree["_roomSpawnpoint"])] if "_roomSpawnpoint" in handler_tree else []),
    }


def _hume_shield(ex, obj, ref) -> dict | None:
    """DynamicHumeShieldController: shield over health, regeneration rate and cooldown."""
    if not ref or not ref.get("m_PathID"):
        return None
    reader = ex.pptr(obj, ref).deref()
    script = ex.script_name(reader)
    tree = ex.typetree(reader, script) or {}
    curve = tree.get("ShieldOverHealth")
    return {
        "script": script,
        "curve": None if curve is None else {
            "keys": [
                {k: _json_float(key[k]) for k in ("time", "value", "inSlope", "outSlope", "weightedMode", "inWeight", "outWeight")}
                for key in curve["m_Curve"]
            ],
            "pre_infinity": curve["m_PreInfinity"],
            "post_infinity": curve["m_PostInfinity"],
        },
        "regeneration_rate": tree.get("RegenerationRate", 0.0),
        "regeneration_cooldown": tree.get("RegenerationCooldown", 0.0),
    }


def extract_roles(ex, files: list[str]) -> list[dict]:
    roles = []
    env = ex.load(*files)
    for _, obj, script in ex.monobehaviours(env, {SCRIPT_HUMAN_ROLE} | SCP_ROLE_SCRIPTS):
        tree = ex.typetree(obj, script)
        go = ex.game_object(obj)
        if tree is None or go is None:
            continue
        human = script == SCRIPT_HUMAN_ROLE
        entry = {
            "role": tree["_roleId"] if human else tree["_roleTypeId"],
            # Team.SCPs for FpcStandardScp.
            "team": tree["_team"] if human else 0,
            "script": script,
            "object": go.m_Name,
            "active": bool(go.m_IsActive),
            "spawnpoint_handler": _handler(ex, obj, tree.get("_spawnpointHandler")),
        }
        if not human:
            entry["max_health"] = tree.get("_maxHealth", 0)
            entry["hume_shield"] = _hume_shield(ex, obj, tree.get("<HumeShieldModule>k__BackingField"))
        roles.append(entry)
    roles.sort(key=lambda r: (r["role"], r["object"]))
    return roles
