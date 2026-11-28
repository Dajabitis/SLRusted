"""Elevator chambers (`ElevatorManager` in the Facility scene): the default chamber prefab and the
custom ones of some groups, with their timings, bounds and movement curves.

Writes elevators.json: {"default": chamber, "custom": [{"group", "chamber"}]}, a chamber being
its network asset id, object name, ElevatorChamber settings and the panels animated by its inner
door Animator (closed -> open travel in chamber-root space, paths from the prefab root). The
floor doors are separate objects and are extracted with the identities.
"""

from __future__ import annotations

from door_anim import door_animation

SCRIPT_MANAGER = "Interactables.Interobjects.ElevatorManager"
SCRIPT_CHAMBER = "Interactables.Interobjects.ElevatorChamber"


def _vec(v) -> list[float]:
    return [v["x"], v["y"], v["z"]]


def _curve(c) -> dict:
    def f(v):
        if isinstance(v, float) and v in (float("inf"), float("-inf")):
            return "Infinity" if v > 0 else "-Infinity"
        return v
    return {
        "keys": [
            {k: f(key[k]) for k in ("time", "value", "inSlope", "outSlope", "weightedMode", "inWeight", "outWeight")}
            for key in c["m_Curve"]
        ],
        "pre_infinity": c["m_PreInfinity"],
        "post_infinity": c["m_PostInfinity"],
    }


def _chamber(ex, owner, ref) -> dict:
    reader = ex.pptr(owner, ref).deref()
    tree = ex.typetree(reader, SCRIPT_CHAMBER)
    go = reader.read().m_GameObject.read()
    ex.chamber_game_objects[go.m_Name] = go
    asset_id = None
    for comp in go.m_Component:
        r = comp.component.deref()
        if r.type.name == "MonoBehaviour" and ex.script_name(r) == "Mirror.NetworkIdentity":
            asset_id = ex.typetree(r, "Mirror.NetworkIdentity")["_assetId"]
    # `ElevatorChamber.SetInnerDoor`: the bool drives `_doorAnimator`, which slides the inner
    # leaves of the custom chambers (the gate chambers' leaf is a separate Door collider and is
    # extracted with the floor doors). Only translations are needed: the leaves slide, they do not
    # rotate. The paths from the animator are prefixed with the prefab root to match colliders.json.
    animation = door_animation(ex, reader, tree, go, anim_field="_doorAnimator")
    panels = (
        [
            {"path": f"{go.m_Name}/{p['path']}", "delta": p["delta"]}
            for p in animation["panels"]
            if "delta" in p
        ]
        if animation is not None
        else []
    )
    return {
        "asset_id": asset_id,
        "object": go.m_Name,
        "door_panels": panels,
        "bounds_center": _vec(tree["_boundsCenter"]),
        "bounds_size": tree["_boundsSize"],
        "bounds_height": tree["_boundsHeight"],
        "door_open_time": tree["_doorOpenTime"],
        "door_close_time": tree["_doorCloseTime"],
        "animation_time": tree["_animationTime"],
        "rotation_time": tree["_rotationTime"],
        "lag_compensation": tree["_serverLagCompensation"],
        "translation_curve": _curve(tree["_translationCurve"]),
        "rotation_curve": _curve(tree["_rotationCurve"]),
    }


def extract_elevators(ex, scene_file: str) -> dict:
    env = ex.load(scene_file)
    found = [(obj, ex.typetree(obj, SCRIPT_MANAGER)) for _, obj, _ in ex.monobehaviours(env, {SCRIPT_MANAGER})]
    if len(found) != 1:
        raise RuntimeError(f"expected one ElevatorManager, found {len(found)}")
    obj, tree = found[0]
    return {
        "default": _chamber(ex, obj, tree["_defaultChamber"]),
        "custom": [{"group": c["Group"], "chamber": _chamber(ex, obj, c["Prefab"])} for c in tree["_customChambers"]],
    }
