"""Extract PocketWorld trigger collider geometry and generator inputs.

Writes only local, ignored data. Trigger shapes are kept in the same prefab-root geometry format
as colliders.json so the server can reproduce Unity's OnTriggerEnter overlap checks.
"""

from __future__ import annotations

from colliders import _Collector


def extract_pocket(ex) -> dict:
    """Return PocketWorld's exact enabled trigger collider shapes keyed by identity path."""
    roots = [go for go in ex.room_game_objects.values() if go.m_Name == "PocketWorld"]
    if len(roots) != 1:
        raise RuntimeError(f"expected one PocketWorld prefab, found {len(roots)}")
    colliders = _Collector(ex).prefab(roots[0])
    teleports = {}
    for collider in colliders:
        if not collider["trigger"]:
            continue
        identity = collider.get("identity")
        path = collider.get("path", "")
        if not identity or "Teleport" not in identity:
            continue
        teleports.setdefault(identity, []).append(collider)
    if not teleports:
        raise RuntimeError("PocketWorld has no extracted PocketDimensionTeleport trigger colliders")
    return {
        "prefab": "PocketWorld",
        "teleports": [
            {"identity": identity, "colliders": shapes}
            for identity, shapes in sorted(teleports.items())
        ],
    }
