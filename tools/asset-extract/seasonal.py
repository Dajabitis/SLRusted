"""Holiday spawnables and seasonal room spawnpoints for SLRusted.

Writes seasonal.json from the user's own installation:
  * the Facility scene's `HolidaySpawner.Spawnables` (HolidaySpawnable /
    HolidaySpawnableGroup): available holidays, spawn chances, group members;
  * `Scp2536Spawnpoint` and `Scp559Spawnpoint` positions inside the room prefabs
    (relative to the room root, like mapgen.json's other spawnpoints), so the
    Christmas tree and cake can find their spots on a holiday map.

Nothing extracted here may be committed or redistributed (see PLAN.md §2).
"""

from __future__ import annotations

SCRIPT_HOLIDAY_SPAWNER = "MapGeneration.Holidays.HolidaySpawner"
SCRIPT_HOLIDAY_SPAWNABLE = "MapGeneration.Holidays.HolidaySpawnable"
SCRIPT_HOLIDAY_GROUP = "MapGeneration.Holidays.HolidaySpawnableGroup"
SEASONAL_SPAWNPOINT_SCRIPTS = {
    "Christmas.Scp2536.Scp2536Spawnpoint": "scp2536",
    "Scp559Spawnpoint": "scp559",
}


def _transform_of(go):
    for comp in go.m_Component:
        reader = comp.component.deref()
        if reader.type.name in ("Transform", "RectTransform"):
            return reader.read()
    return None


def _local_pose(go):
    t = _transform_of(go)
    if t is None:
        return [0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0]
    p, r = t.m_LocalPosition, t.m_LocalRotation
    return [p.x, p.y, p.z], [r.x, r.y, r.z, r.w]


def _root_and_path(go):
    names = [go.m_Name]
    t = _transform_of(go)
    while t is not None and t.m_Father.m_PathID:
        go = t.m_Father.read().m_GameObject.read()
        names.append(go.m_Name)
        t = _transform_of(go)
    return names[-1], "/".join(reversed(names))


def _spawnable(ex, reader) -> dict:
    script = ex.script_name(reader)
    tree = ex.typetree(reader, script) or {}
    go = reader.read().m_GameObject.read()
    entry = {
        "object": go.m_Name,
        "script": script,
        "holidays": list(tree.get("AvailableHolidays") or []),
        "base_chance": tree.get("BaseSpawnChance", 100.0),
        "fail_increment": tree.get("FailIncrementAmount", 0.0),
        "max_chance": tree.get("MaxSpawnChance", 100.0),
    }
    if script == SCRIPT_HOLIDAY_GROUP:
        entry["sub_spawnables"] = [
            _spawnable(ex, ex.pptr(reader, ref).deref())
            for ref in tree.get("<SubSpawnables>k__BackingField") or []
            if ref and ref.get("m_PathID")
        ]
    return entry


def extract_seasonal(ex, scene_file: str, prefab_files: list[str]) -> dict:
    # HolidaySpawner lives in the Facility scene (GameManager/Holidays Spawner).
    env = ex.load(scene_file)
    spawners = [
        (obj, ex.typetree(obj, script))
        for _, obj, script in ex.monobehaviours(env, {SCRIPT_HOLIDAY_SPAWNER})
    ]
    spawnables = []
    for obj, tree in spawners:
        if tree is None:
            continue
        for ref in tree.get("Spawnables") or []:
            if ref and ref.get("m_PathID"):
                spawnables.append(_spawnable(ex, ex.pptr(obj, ref).deref()))

    # Seasonal spawnpoints inside room prefabs, relative to the room root.
    spawnpoints: dict[str, list[dict]] = {}
    env = ex.load(*prefab_files)
    for _, obj, script in ex.monobehaviours(env, set(SEASONAL_SPAWNPOINT_SCRIPTS)):
        go = ex.game_object(obj)
        if go is None or not go.m_IsActive:
            continue
        root, path = _root_and_path(go)
        pos, rot = _local_pose(go)
        # The pose relative to the room root: walk up accumulating transforms.
        rel_pos, rel_rot = _relative_to_root(go)
        tree = ex.typetree(obj, script) or {}
        entry = {
            "kind": SEASONAL_SPAWNPOINT_SCRIPTS[script],
            "path": path,
            "local_position": rel_pos,
            "local_rotation": rel_rot,
        }
        if script == "Scp559Spawnpoint":
            entry["hide_pedestal"] = bool(tree.get("HidePedestal", False))
        spawnpoints.setdefault(root, []).append(entry)
    return {"spawnables": spawnables, "spawnpoints": spawnpoints}


def _relative_to_root(go):
    """The GameObject's pose relative to its prefab root (root transform excluded)."""
    from mapgen import _mul, _qmul, _trs

    matrix = [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0], [0, 0, 0, 1]]
    rotation = [0.0, 0.0, 0.0, 1.0]
    t = _transform_of(go)
    while t is not None and t.m_Father.m_PathID:
        matrix = _mul(_trs(t), matrix)
        r = t.m_LocalRotation
        rotation = _qmul([r.x, r.y, r.z, r.w], rotation)
        t = t.m_Father.read()
    return [matrix[0][3], matrix[1][3], matrix[2][3]], rotation
