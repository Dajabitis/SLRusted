"""Extracts everything the facility generator needs into a single self-contained document.

Layout of mapgen.json (consumed by crates/sl-mapgen):
  pair_definitions  MapAtlasInterpreter.PairDefinitions, in order
  generators        SeedSynchronizer._zoneGenerators, in execution order; each is one of
                      kind "atlas" / "lcz" / "ez": an AtlasZoneGenerator (or subclass)
                      kind "single": a SingleRoomZoneGenerator
  rooms             every SpawnableRoom referenced by a generator (incl. holiday variants),
                    keyed by a stable id ("<file>:<path id>"), with its RoomIdentifier data

Atlas pixels are stored as hex RGBA rows in Unity's texture orientation (row 0 is the bottom),
which is what Texture2D.GetPixel(x, y) indexes.
"""

from __future__ import annotations

import math

from PIL import Image

SCRIPT_SEED_SYNCHRONIZER = "MapGeneration.SeedSynchronizer"
SCRIPT_INTERPRETER = "MapGeneration.MapAtlasInterpreter"
ROOM_IDENTIFIER_SCRIPTS = {"MapGeneration.RoomIdentifier", "MapGeneration.Rooms.MultiLevelRoomIdentifier"}
SPAWNPOINT_SCRIPTS = {
    "MapGeneration.RoomConnectors.Spawners.SimpleRoomConnectorSpawnpoint": "simple",
    "MapGeneration.RoomConnectors.Spawners.AdvancedRoomConnectorSpawnpoint": "advanced",
}
SCRIPT_STRUCTURE_SPAWNPOINT = "MapGeneration.Distributors.StructureSpawnpoint"
SCRIPT_DOOR_NAMETAG = "Interactables.Interobjects.DoorUtils.DoorNametagExtension"
SCRIPT_STRUCTURE_DISTRIBUTOR = "MapGeneration.Distributors.StructureDistributor"
SCRIPT_CONNECTOR_SETTINGS = "MapGeneration.RoomConnectors.RoomConnectorDistributorSettings"
GENERATOR_KINDS = {
    "MapGeneration.AtlasZoneGenerator": "atlas",
    "MapGeneration.LightContainmentZoneGenerator": "lcz",
    "MapGeneration.EntranceZoneGenerator": "ez",
    "MapGeneration.SingleRoomZoneGenerator": "single",
}


def extract_mapgen(ex, scene_file: str) -> dict:
    env = ex.load(scene_file)
    wanted = {SCRIPT_SEED_SYNCHRONIZER, SCRIPT_INTERPRETER}
    found = {script: (obj, ex.typetree(obj, script)) for _, obj, script in ex.monobehaviours(env, wanted)}
    if set(found) != wanted:
        raise RuntimeError(f"map generation components missing: {wanted - set(found)}")

    interp_obj, interp = found[SCRIPT_INTERPRETER]
    pair_definitions = [
        {
            "color": _color32(p["GlyphColor"]["rgba"]),
            "center_offset": [p["GlyphCenterOffset"]["x"], p["GlyphCenterOffset"]["y"]],
            "shape": p["RoomShape"],
            "specific_rooms": list(p["SpecificRooms"]),
            "rotations": list(p["RoomRotations"]),
        }
        for p in interp["<PairDefinitions>k__BackingField"]
    ]

    sync_obj, sync = found[SCRIPT_SEED_SYNCHRONIZER]
    generator_readers = [ex.pptr(sync_obj, ref).deref() for ref in sync["_zoneGenerators"]]
    generator_index = {_key(r): i for i, r in enumerate(generator_readers)}

    rooms: dict[str, dict] = {}
    generators = []
    for reader in generator_readers:
        script = ex.script_name(reader)
        kind = GENERATOR_KINDS.get(script)
        if kind is None:
            raise RuntimeError(f"unknown zone generator {script}")
        tree = ex.typetree(reader, script)
        go = ex.game_object(reader)
        gen = {"kind": kind, "object": go.m_Name if go else None, "target_zone": tree["TargetZone"]}
        if kind == "single":
            pose = tree["_spawnPosition"]
            gen["room"] = _room(ex, reader, tree["Prefab"], rooms)
            gen["position"] = _vec(pose["position"], "xyz")
            gen["rotation"] = _vec(pose["rotation"], "xyzw")
        else:
            gen["zone_height"] = tree["_zoneHeight"]
            gen["atlases"] = [_atlas(ex, reader, ref) for ref in tree["Atlases"]]
            gen["compatible_rooms"] = [_room(ex, reader, ref, rooms) for ref in tree["CompatibleRooms"]]
            if kind == "ez":
                gen["hcz_generator"] = generator_index[_key(ex.pptr(reader, tree["_hcz"]).deref())]
                gen["hard_position_offset"] = _vec(tree["_hardPositionOffset"], "xyz")
                gen["hard_rotation_offset"] = tree["_hardRotationOffset"]
        generators.append(gen)

    return {
        "pair_definitions": pair_definitions,
        "generators": generators,
        "rooms": rooms,
        "connectors": extract_connectors(ex),
        "structures": extract_structures(ex, scene_file),
    }


def _json_float(v):
    """JSON has no infinities (stepped curve tangents); write them as strings."""
    if isinstance(v, float) and math.isinf(v):
        return "Infinity" if v > 0 else "-Infinity"
    return v


def _asset_id_and_door(ex, go) -> tuple[int | None, bool]:
    """NetworkIdentity asset id of a prefab root, and whether it carries a DoorVariant."""
    asset_id, is_door = None, False
    for comp in go.m_Component:
        r = comp.component.deref()
        if r.type.name != "MonoBehaviour":
            continue
        script = ex.script_name(r)
        if script == "Mirror.NetworkIdentity":
            asset_id = ex.typetree(r, script)["_assetId"]
        elif script.startswith("Interactables.Interobjects.") and script.endswith("Door"):
            is_door = True
    return asset_id, is_door


def extract_structures(ex, scene_file: str) -> dict:
    """StructureDistributor settings: delays and the spawnable structures in settings order."""
    env = ex.load(scene_file)
    found = [(obj, ex.typetree(obj, script)) for _, obj, script in ex.monobehaviours(env, {SCRIPT_STRUCTURE_DISTRIBUTOR})]
    if len(found) != 1:
        raise RuntimeError(f"expected one StructureDistributor, found {len(found)}")
    obj, tree = found[0]
    settings_reader = ex.pptr(obj, tree["Settings"]).deref()
    settings = ex.typetree(settings_reader, ex.script_name(settings_reader))
    templates = []
    for ref in settings["SpawnableStructures"]:
        reader = ex.pptr(settings_reader, ref).deref()
        st = ex.typetree(reader, ex.script_name(reader))
        go = reader.read().m_GameObject.read()
        asset_id, _ = _asset_id_and_door(ex, go)
        curve = st["MinMaxProbability"]
        templates.append({
            "prefab": go.m_Name,
            "script": ex.script_name(reader),
            "asset_id": asset_id,
            "structure_type": st["StructureType"],
            "curve": {
                "keys": [
                    {k: _json_float(key[k]) for k in ("time", "value", "inSlope", "outSlope", "weightedMode", "inWeight", "outWeight")}
                    for key in curve["m_Curve"]
                ],
                "pre_infinity": curve["m_PreInfinity"],
                "post_infinity": curve["m_PostInfinity"],
            },
        })
    return {
        "spawner_delay": settings["SpawnerDelay"],
        "unfreeze_delay": settings["UnfreezeDelay"],
        "templates": templates,
    }


def extract_connectors(ex) -> list[dict]:
    """RoomConnectorDistributorSettings.RegisteredConnectors, in registration order."""
    env = ex.load("resources.assets")
    found = [(obj, ex.typetree(obj, script)) for _, obj, script in ex.monobehaviours(env, {SCRIPT_CONNECTOR_SETTINGS})]
    if len(found) != 1:
        # Resources.LoadAll order would matter with several presets; not needed for 14.2.9.
        raise RuntimeError(f"expected one connector settings preset, found {len(found)}")
    settings_obj, settings = found[0]
    result, seen = [], set()
    for ref in settings["SpawnableConnectors"]:
        reader = ex.pptr(settings_obj, ref).deref()
        if _key(reader) in seen:
            continue
        seen.add(_key(reader))
        tree = ex.typetree(reader, ex.script_name(reader))
        go = reader.read().m_GameObject.read()
        asset_id, is_door = _asset_id_and_door(ex, go)
        data = tree["SpawnData"]
        result.append({
            "prefab": go.m_Name,
            "script": ex.script_name(reader),
            "asset_id": asset_id,
            "is_door": is_door,
            "type": data["ConnectorType"],
            "min_instances": data["MinInstances"],
            "max_instances": data["MaxInstances"],
            "min_percent": data["MinPercent"],
            "max_percent": data["MaxPercent"],
        })
    return result


def _key(reader) -> str:
    return f"{reader.assets_file.name}:{reader.path_id}"


def _vec(v: dict, axes: str) -> list[float]:
    return [v[a] for a in axes]


def _color32(rgba: int) -> list[int]:
    # Color32 is serialized as a packed uint with r in the lowest byte.
    return [(rgba >> shift) & 0xFF for shift in (0, 8, 16, 24)]


def _atlas(ex, owner, ref: dict) -> dict:
    tex = ex.pptr(owner, ref).read()
    image = tex.image.convert("RGBA").transpose(Image.FLIP_TOP_BOTTOM)  # back to Unity orientation
    width, height = image.size
    raw = image.tobytes()
    rows = [raw[y * width * 4:(y + 1) * width * 4].hex() for y in range(height)]
    return {"name": tex.m_Name, "width": width, "height": height, "rows": rows}


def _room(ex, owner, ref: dict, rooms: dict[str, dict]) -> str:
    """Registers the referenced SpawnableRoom (and its holiday variants) and returns its id."""
    reader = ex.pptr(owner, ref).deref()
    key = _key(reader)
    if key in rooms:
        return key
    tree = ex.typetree(reader, "MapGeneration.SpawnableRoom")
    go = reader.read().m_GameObject.read()
    identifier = None
    for comp in go.m_Component:
        comp_reader = comp.component.read().object_reader
        if comp_reader.type.name == "MonoBehaviour" and ex.script_name(comp_reader) in ROOM_IDENTIFIER_SCRIPTS:
            identifier = ex.typetree(comp_reader, ex.script_name(comp_reader))
            break
    if identifier is None:
        seen = [(c.component.read().object_reader.type.name,
                 ex.script_name(c.component.read().object_reader)) for c in go.m_Component]
        raise RuntimeError(f"room {go.m_Name} has no RoomIdentifier; components: {seen}")

    identities, spawnpoints, structure_spawnpoints, nametags = _hierarchy(ex, go)
    rooms[key] = {}  # reserve before recursing into variants
    variants = [
        {"holiday": v["<Holiday>k__BackingField"], "room": _room(ex, reader, v["<Result>k__BackingField"], rooms)}
        for v in tree.get("HolidayVariants", [])
        if v["<Result>k__BackingField"]["m_PathID"] != 0
    ]
    rooms[key] = {
        "prefab": go.m_Name,
        "name": identifier["Name"],
        "shape": identifier["Shape"],
        "zone": identifier["Zone"],
        "min_amount": tree["MinAmount"],
        "max_amount": tree["MaxAmount"],
        "chance_multiplier": tree["ChanceMultiplier"],
        "adjacent_chance_multiplier": tree["AdjacentChanceMultiplier"],
        "first_chance_multiplier": tree["FirstChanceMultiplier"],
        "special_room": bool(tree["SpecialRoom"]),
        "holiday_variants": variants,
        "identities": identities,
        "connector_spawnpoints": spawnpoints,
        "structure_spawnpoints": structure_spawnpoints,
        "door_nametags": nametags,
    }
    return key


def _hierarchy(ex, root_go) -> tuple[list[dict], list[dict], list[dict], list[dict]]:
    """Walks a room prefab: NetworkIdentities, room connector and structure spawnpoints, door nametags.

    The walk is a depth-first pre-order over the hierarchy (a GameObject's own components first,
    then its children in sibling order), which is the order of GetComponentsInChildren and the
    order Instantiate wakes components up in. Positions and rotations are relative to the room
    root, whose own position and rotation are replaced by Instantiate while its scale is kept.
    """
    identities, spawnpoints, structure_spawnpoints, nametags = [], [], [], []

    def walk(go, path: str, matrix, rotation, active: bool):
        active = active and bool(go.m_IsActive)
        transform = None
        for comp in go.m_Component:
            reader = comp.component.deref()
            kind = reader.type.name
            if kind in ("Transform", "RectTransform"):
                if transform is None:
                    transform = reader.read()
                continue
            if kind != "MonoBehaviour":
                continue
            script = ex.script_name(reader)
            local_position = [matrix[0][3], matrix[1][3], matrix[2][3]]
            if script == "Mirror.NetworkIdentity":
                identities.append({"path": path, "object": go.m_Name, "local_position": local_position})
            elif script in SPAWNPOINT_SCRIPTS:
                tree = ex.typetree(reader, script)
                spawnpoint = {
                    "kind": SPAWNPOINT_SCRIPTS[script],
                    "path": path,
                    "active": active,
                    "local_position": local_position,
                    "local_rotation": rotation,
                    "desired_nametag": tree["DesiredNametag"],
                    "connector_priority": tree["ConnectorPriority"],
                    "spawn_priority": tree["SpawnPriority"],
                    "fallback_type": tree["_fallbackType"],
                }
                if spawnpoint["kind"] == "simple":
                    spawnpoint["types"] = list(tree["RoomConnectorTypes"])
                else:
                    spawnpoint["connectors"] = [
                        {"chance": c["Chance"], "types": list(c["RoomConnectorTypes"])} for c in tree["Connectors"]
                    ]
                spawnpoints.append(spawnpoint)
            elif script == SCRIPT_STRUCTURE_SPAWNPOINT:
                tree = ex.typetree(reader, script)
                structure_spawnpoints.append({
                    "path": path,
                    "active": active,
                    "local_position": local_position,
                    "local_rotation": rotation,
                    "compatible": list(tree["CompatibleStructures"]),
                    "trigger_door_name": tree["TriggerDoorName"],
                })
            elif script == SCRIPT_DOOR_NAMETAG:
                tree = ex.typetree(reader, script)
                nametags.append({"path": path, "active": active, "nametag": tree["_nametag"]})
        if transform is None:
            return
        for child_ptr in transform.m_Children:
            child = child_ptr.read()
            child_go = child.m_GameObject.read()
            q = child.m_LocalRotation
            walk(child_go, f"{path}/{child_go.m_Name}", _mul(matrix, _trs(child)),
                 _qmul(rotation, [q.x, q.y, q.z, q.w]), active)

    root_transform = next(
        c.component.read() for c in root_go.m_Component if c.component.deref().type.name in ("Transform", "RectTransform")
    )
    s = root_transform.m_LocalScale
    walk(root_go, root_go.m_Name, [[s.x, 0, 0, 0], [0, s.y, 0, 0], [0, 0, s.z, 0], [0, 0, 0, 1]],
         [0.0, 0.0, 0.0, 1.0], True)
    return identities, spawnpoints, structure_spawnpoints, nametags


def _qmul(a, b) -> list[float]:
    ax, ay, az, aw = a
    bx, by, bz, bw = b
    return [
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ]


def _trs(t) -> list[list[float]]:
    """Local transform matrix of a Transform (Unity applies scale, then rotation, then translation)."""
    p, q, s = t.m_LocalPosition, t.m_LocalRotation, t.m_LocalScale
    x, y, z, w = q.x, q.y, q.z, q.w
    r = [
        [1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)],
        [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)],
        [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)],
    ]
    scale = (s.x, s.y, s.z)
    m = [[r[i][j] * scale[j] for j in range(3)] + [(p.x, p.y, p.z)[i]] for i in range(3)]
    m.append([0.0, 0.0, 0.0, 1.0])
    return m


def _mul(a, b):
    return [[sum(a[i][k] * b[k][j] for k in range(4)) for j in range(4)] for i in range(4)]
