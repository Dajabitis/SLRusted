"""Locker chamber animations for the server's collision world.

`LockerChamber._animator` drives the chamber's flap with an `isOpen` bool, exactly like a door's
`MainAnimator`, but the chamber is not a `NetworkBehaviour`: its clips never reach
`identities.json`, and `mapgen.json` keeps only `has_animator` and the interaction cooldown. The
clips rotate the flap (a hinged leaf) and can also move a `BoxCollider`'s centre, so the server
needs more than the translation-only door panels.

`locker_anim.json` (written by `extract.py ... lockers`) carries, per locker prefab and chamber
path, the two state durations and the animated transforms of the clip that runs closed -> open:
hierarchy path from the locker's identity root, translation delta, rotation delta as a quaternion,
the pivot those rotations are about, and any `m_Center` shift of a collider under them. All of it
is in the identity root's space, which is what the collision world places colliders in.

It also carries `compiled_curves`: the exact streamed polynomial keys of both states, with each
binding's authored local pose and hierarchy chain. The server evaluates them when they are
complete, which reproduces the original curve shape rather than a linear interpolation. The
linear `panels` above stay as the fallback for clips this evaluator cannot drive.
"""

from __future__ import annotations

from door_anim import _matrix_quat, _path_to, _pose_relative, _transform, door_animation

LOCKER_SCRIPTS = {
    "MapGeneration.Distributors.Locker",
    "MapGeneration.Distributors.PedestalScpLocker",
    "MapGeneration.Distributors.ExperimentalWeaponLocker",
    "MapGeneration.Distributors.PersonnelLocker",
}
CHAMBER_SCRIPTS = {
    "MapGeneration.Distributors.LockerChamber",
    "MapGeneration.Distributors.PrecisionLockerChamber",
}


def _chambers(ex, root_go) -> list[dict]:
    """Every `LockerChamber` under a locker's identity that has an animator with panel travel."""
    out: list[dict] = []

    waypoints = {}

    def walk(go):
        for comp in go.m_Component:
            reader = comp.component.deref()
            if reader.type.name != "MonoBehaviour":
                continue
            script = ex.script_name(reader)
            if script == "RelativePositioning.LockerWaypoint":
                tree = ex.typetree(reader, script)
                if tree:
                    chamber = ex.pptr(reader, tree["_trackedChamber"]).read().m_GameObject.read()
                    pose = _pose_relative(go, root_go)
                    bounds = tree["_localBounds"]
                    xyz = lambda v: [v[k] for k in ("x", "y", "z")]
                    waypoints[_path_to(chamber, root_go)] = {
                        "path": _path_to(go, root_go),
                        "position": [row[3] for row in pose[:3]],
                        "rotation": _matrix_quat(pose),
                        "center": xyz(bounds["m_Center"]),
                        "extents": xyz(bounds["m_Extent"]),
                    }
                continue
            if script not in CHAMBER_SCRIPTS:
                continue
            tree = ex.typetree(reader, script)
            if not tree or not (tree.get("_animator") or {}).get("m_PathID"):
                continue
            path = _path_to(go, root_go)
            if path is None:
                continue
            anim = door_animation(
                ex,
                reader,
                tree,
                root_go,
                anim_field="_animator",
                with_rotation=True,
                with_authored=True,
            )
            if anim is None or not anim.get("panels"):
                continue
            out.append(
                {
                    "path": path,
                    "open_time": anim["open_time"],
                    "close_time": anim["close_time"],
                    "panels": anim["panels"],
                    "compiled_curves": anim["compiled_curves"],
                }
            )
        transform = _transform(go)
        for child in transform.m_Children if transform is not None else []:
            walk(child.read().m_GameObject.read())

    walk(root_go)
    for chamber in out:
        if chamber["path"] in waypoints:
            chamber["pickup_waypoint"] = waypoints[chamber["path"]]
    return out


def _same(a, b, tolerance: float = 1e-5) -> bool:
    """Structural equality with float tolerance (room copies differ only in the last bits)."""
    if isinstance(a, dict) and isinstance(b, dict):
        return a.keys() == b.keys() and all(_same(a[k], b[k], tolerance) for k in a)
    if isinstance(a, list) and isinstance(b, list):
        return len(a) == len(b) and all(_same(x, y, tolerance) for x, y in zip(a, b))
    if isinstance(a, float) and isinstance(b, float):
        return abs(a - b) <= tolerance
    return a == b


def _object_key(go):
    reader = go.object_reader
    return reader.assets_file.name, reader.path_id


def _structure_owners(ex, facility_scene: str, names: set[str]) -> dict:
    from mapgen import SCRIPT_STRUCTURE_DISTRIBUTOR

    level = f"level{ex.build_scenes().index(facility_scene)}"
    found = list(ex.monobehaviours(ex.load(level), {SCRIPT_STRUCTURE_DISTRIBUTOR}))
    if len(found) != 1:
        raise ValueError("cannot resolve locker structure owners")
    _, obj, script = found[0]
    tree = ex.typetree(obj, script)
    settings_reader = ex.pptr(obj, tree["Settings"]).deref()
    settings = ex.typetree(settings_reader, ex.script_name(settings_reader))
    owners = {}
    for ref in settings["SpawnableStructures"]:
        reader = ex.pptr(settings_reader, ref).deref()
        go = reader.read().m_GameObject.read()
        if go.m_Name not in names:
            continue
        key = _object_key(go)
        if key in owners or go.m_Name in owners.values():
            raise ValueError(f"duplicate locker structure owner: {go.m_Name}")
        owners[key] = go.m_Name
    return owners


def _owner_path(ex, go, structure_owners: dict):
    names = [go.m_Name]
    root = go
    transform = _transform(root)
    while transform is not None and transform.m_Father.m_PathID:
        root = transform.m_Father.read().m_GameObject.read()
        names.append(root.m_Name)
        transform = _transform(root)
    room_keys = []
    for comp in root.m_Component:
        reader = comp.component.deref()
        if reader.type.name == "MonoBehaviour" and ex.script_name(reader) == "MapGeneration.SpawnableRoom":
            room_keys.append(f"room:{reader.assets_file.name}:{reader.path_id}")
    if len(room_keys) == 1:
        return room_keys[0], "/".join(reversed(names))
    if not room_keys and len(names) == 1 and _object_key(root) in structure_owners:
        name = structure_owners[_object_key(root)]
        return f"structure:{name}", name
    raise ValueError(f"unresolved locker owner: {'/'.join(reversed(names))}")


def _split_animation(candidates: list[tuple[dict, tuple[str, str]]]) -> dict:
    """Keep the old base for known owners; a genuinely different room gets an exact override."""
    owners = [owner for _, owner in candidates]
    if len(set(owners)) != len(owners):
        raise ValueError("duplicate locker animation owner/path")
    bases = [entry for entry, owner in candidates if owner[0].startswith("structure:")]
    if not bases or any(not _same(bases[0]["chambers"], b["chambers"]) for b in bases[1:]):
        raise ValueError("no consistent distributed locker animation base")
    first = candidates[0][0]
    base = first if all(_same(first["chambers"], b["chambers"]) for b in bases) else bases[0]
    result = {**base, "base_owners": [], "owner_overrides": []}
    for entry, (owner, path) in sorted(candidates, key=lambda row: row[1]):
        alias = {"owner_key": owner, "locker_path": path}
        if _same(base["chambers"], entry["chambers"]):
            result["base_owners"].append(alias)
        else:
            result["owner_overrides"].append({**alias, "chambers": entry["chambers"]})
    if not result["owner_overrides"]:
        return base
    return result


def extract_locker_animations(ex, prefab_files: list[str], facility_scene: str) -> dict:
    """Animated locker chambers, by name unless actual room owners have different animations."""
    candidates: dict[str, list[tuple[dict, object]]] = {}
    for source_file, obj, _ in ex.monobehaviours(ex.load(*prefab_files), LOCKER_SCRIPTS):
        go = ex.game_object(obj)
        if go is None:
            continue
        chambers = _chambers(ex, go)
        if chambers:
            name = go.m_Name
            entry = {"object": name, "file": source_file.name, "chambers": chambers}
            candidates.setdefault(name, []).append((entry, go))
    split_names = {
        name for name, rows in candidates.items()
        if any(not _same(rows[0][0]["chambers"], entry["chambers"]) for entry, _ in rows[1:])
    }
    structure_owners = _structure_owners(ex, facility_scene, split_names) if split_names else {}
    prefabs = []
    conflicts = []
    for name in sorted(candidates):
        rows = candidates[name]
        if name not in split_names:
            prefabs.append(rows[0][0])
            continue
        try:
            prefabs.append(_split_animation([
                (entry, _owner_path(ex, go, structure_owners)) for entry, go in rows
            ]))
        except ValueError as exc:
            conflicts.append(f"{name}: {exc}")
    return {"prefabs": prefabs, "conflicts": conflicts}
