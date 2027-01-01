"""Authored SpawnableClutterConnector target subtrees and room ClutterBlockers.

Only decorative connector colliders are marked. Bounds keep the signed rotated size
vector: the native method applies Abs only after rotating into world space.
"""
from __future__ import annotations

from mapgen import _key, _mul, _trs, _qmul, _qrotate

BLOCKER = "MapGeneration.Clutter.ClutterBlocker"
CONNECTOR = "MapGeneration.RoomConnectors.SpawnableClutterConnector"
ROOM = "MapGeneration.SpawnableRoom"
MARKER = "_clutter_target_source"


def go_key(go):
    return (go.assets_file.name, go.object_reader.path_id)


def transform_of(go):
    for component in go.m_Component:
        obj = component.component.deref()
        if obj.type.name in ("Transform", "RectTransform"):
            return obj.read()
    raise ValueError(f"missing Transform for {go.m_Name}")


def walk(go, active=True):
    active = active and bool(go.m_IsActive)
    yield go, active
    for child in transform_of(go).m_Children:
        yield from walk(child.read().m_GameObject.read(), active)


def vec(value):
    return [float(value[a]) for a in "xyz"]


def local_pose(root, target):
    chain = []
    while go_key(target.m_GameObject.read()) != go_key(root):
        chain.append(target)
        if not target.m_Father:
            raise ValueError("ClutterBlocker target outside prefab")
        target = target.m_Father.read()
    s = target.m_LocalScale
    matrix = [[s.x, 0, 0, 0], [0, s.y, 0, 0], [0, 0, s.z, 0], [0, 0, 0, 1]]
    rotation = [0, 0, 0, 1]
    for transform in reversed(chain):
        matrix = _mul(matrix, _trs(transform))
        q = transform.m_LocalRotation
        rotation = _qmul(rotation, [q.x, q.y, q.z, q.w])
    return [matrix[i][3] for i in range(3)], rotation


def bounds_local(bounds, position, rotation):
    center = _qrotate(rotation, vec(bounds["m_Center"]))
    size_vector = _qrotate(rotation, [2 * x for x in vec(bounds["m_Extent"])])
    return {"center": [a + b for a, b in zip(position, center)], "size_vector": size_vector}


def room_blockers(ex, root, components=None):
    """Only active blockers in an already-spawned room (Awake precedes connector Start)."""
    if components is None:
        components = [reader for go, active in walk(root) if active
                      for component in go.m_Component if (reader := component.component.deref()).type.name == "MonoBehaviour"
                      and ex.script_name(reader) == BLOCKER]
    result = []
    for reader in components:
        go = ex.game_object(reader)
        transform = transform_of(go)
        active = True
        while True:
            active = active and bool(transform.m_GameObject.read().m_IsActive)
            if go_key(transform.m_GameObject.read()) == go_key(root):
                break
            if not transform.m_Father:
                raise ValueError("ClutterBlocker outside room root")
            transform = transform.m_Father.read()
        if not active:
            continue
        tree = ex.typetree(reader, BLOCKER)
        if tree is None:
            raise ValueError(f"missing ClutterBlocker data {_key(reader)}")
        target = ex.pptr(reader, tree["_targetTransform"]).deref().read()
        position, rotation = local_pose(root, target)
        result.append({"source": _key(reader), **bounds_local(tree["_blockingBounds"], position, rotation)})
    return result


def connector_targets(ex, root):
    readers = [reader for component in root.m_Component
               if (reader := component.component.deref()).type.name == "MonoBehaviour"
               and ex.script_name(reader) == CONNECTOR]
    if not readers:
        return {}, []
    if len(readers) != 1:
        raise ValueError("ambiguous SpawnableClutterConnector source")
    reader = readers[0]
    tree = ex.typetree(reader, CONNECTOR)
    if tree is None:
        raise ValueError(f"missing connector target table {_key(reader)}")
    all_nodes = {go_key(go) for go, _ in walk(root)}
    marks, targets = {}, []
    for entry in tree["_clutter"]:
        target = ex.pptr(reader, entry["TargetClutter"]).deref().read()
        k = go_key(target)
        if k not in all_nodes or k == go_key(root) or k in marks:
            raise ValueError("invalid or duplicate connector clutter target")
        # Never tag an independently networked object or a nested/overlapping target.
        for go, _ in walk(target):
            if any((obj := c.component.deref()).type.name == "MonoBehaviour"
                   and ex.script_name(obj) == "Mirror.NetworkIdentity" for c in go.m_Component):
                raise ValueError("networked clutter target is not decorative")
        source = f"{k[0]}:{k[1]}"
        marks[k] = source
        targets.append({"source": source, **bounds_local(entry["_bounds"], [0, 0, 0], [0, 0, 0, 1])})
    return marks, targets


def row_bindings(rows, indices):
    return [{"index": i, "path": rows[i]["path"], "matrix": rows[i]["matrix"],
             "identity_source": rows[i].get("identity_source")} for i in indices]


def bind_targets(rows, targets):
    """Record exact collector row indices, then remove temporary ancestry marks."""
    by_source = {target["source"]: [] for target in targets}
    for index, row in enumerate(rows):
        source = row.pop(MARKER, None)
        if source is not None:
            if source not in by_source:
                raise ValueError("unknown clutter source marker")
            if (row["layer"] != 0 or row.get("trigger") or row.get("pit_killer")
                    or row.get("keycard_reader") is not None or row.get("wall_panel")
                    or row.get("animated") or row.get("attachments")):
                raise ValueError(f"non-decorative clutter collider {source}")
            by_source[source].append(index)
    return [{**target, "collider_indices": by_source[target["source"]],
             "row_bindings": row_bindings(rows, by_source[target["source"]])} for target in targets
            if by_source[target["source"]]]