"""Collision geometry of the facility: the colliders of every room prefab and room connector.

Writes colliders.json:
  layers            the 32 physics layer names (TagManager)
  collision_matrix  per layer, the bit mask of the layers it collides with (DynamicsManager)
  meshes            MeshCollider meshes, each once: vertices (float32 x, y, z) and triangle
                    indices (uint32), base64 little-endian
  terrains          TerrainCollider heightmaps: resolution, scale and heights (int16, base64)
  prefabs           by "room:<mapgen room key>", "connector:<prefab name>", "structure:<prefab
                    name>" (the structure distributor's spawnables) and "elevator:<prefab name>"
                    (elevator chambers): the colliders of the prefab, in prefab root space

A collider has its layer, whether it is a trigger (Unity's queries hit triggers by default), the
matrix from its GameObject to the prefab root (3x4, rows), its shape and the path of the closest
NetworkIdentity above it (doors move their panels; the server enables them by door state).
Only colliders that are enabled and active in the hierarchy are kept.
"""

from __future__ import annotations

import base64
import struct

from UnityPy.helpers.MeshHelper import MeshHandler

from mapgen import _mul, _trs

SHAPES = {"BoxCollider", "SphereCollider", "CapsuleCollider", "MeshCollider", "TerrainCollider"}


def _b64(fmt: str, values) -> str:
    return base64.b64encode(struct.pack(f"<{len(values)}{fmt}", *values)).decode("ascii")


class _Collector:
    def __init__(self, ex):
        self.ex = ex
        self.meshes: list[dict] = []
        self.mesh_index: dict[tuple[str, int], int] = {}
        self.terrains: list[dict] = []
        self.failures = 0

    def mesh(self, collider) -> int | None:
        ref = collider.m_Mesh
        if ref is None or not ref.m_PathID:
            return None
        try:
            reader = ref.deref()
        except Exception:  # noqa: BLE001
            self.failures += 1
            return None
        key = (reader.assets_file.name, reader.path_id)
        if key not in self.mesh_index:
            try:
                h = MeshHandler(reader.read())
                h.process()
                vertices = [c for v in h.m_Vertices for c in v[:3]]
                indices = [i for group in h.get_triangles() for tri in group for i in tri]
            except Exception:  # noqa: BLE001 - unreadable meshes are reported, not fatal
                self.failures += 1
                return None
            self.mesh_index[key] = len(self.meshes)
            self.meshes.append({"vertices": _b64("f", vertices), "indices": _b64("I", indices)})
        return self.mesh_index[key]

    def terrain(self, collider) -> int | None:
        try:
            data = collider.m_TerrainData.read()
        except Exception:  # noqa: BLE001
            self.failures += 1
            return None
        hm = data.m_Heightmap
        s = hm.m_Scale
        self.terrains.append({
            "resolution": hm.m_Resolution,
            "scale": [s.x, s.y, s.z],
            "heights": _b64("h", list(hm.m_Heights)),
        })
        return len(self.terrains) - 1

    def prefab(self, root_go) -> list[dict]:
        out = []

        def walk(go, path: str, matrix, active: bool, identity: str | None):
            active = active and bool(go.m_IsActive)
            transform = None
            for comp in go.m_Component:
                reader = comp.component.deref()
                kind = reader.type.name
                if kind in ("Transform", "RectTransform"):
                    transform = transform or reader.read()
                elif kind == "MonoBehaviour" and self.ex.script_name(reader) == "Mirror.NetworkIdentity":
                    identity = path
            for comp in go.m_Component:
                reader = comp.component.deref()
                kind = reader.type.name
                if kind not in SHAPES or not active:
                    continue
                c = reader.read()
                if not getattr(c, "m_Enabled", True):
                    continue
                entry = {
                    "layer": go.m_Layer,
                    "trigger": bool(getattr(c, "m_IsTrigger", False)),
                    "matrix": [x for row in matrix[:3] for x in row],
                    "identity": identity,
                    "path": path,
                }
                if kind == "BoxCollider":
                    entry.update(shape="box", center=_v(c.m_Center), size=_v(c.m_Size))
                elif kind == "SphereCollider":
                    entry.update(shape="sphere", center=_v(c.m_Center), radius=c.m_Radius)
                elif kind == "CapsuleCollider":
                    entry.update(shape="capsule", center=_v(c.m_Center), radius=c.m_Radius,
                                 height=c.m_Height, direction=c.m_Direction)
                elif kind == "MeshCollider":
                    mesh = self.mesh(c)
                    if mesh is None:
                        continue
                    entry.update(shape="mesh", mesh=mesh, convex=bool(c.m_Convex))
                else:
                    terrain = self.terrain(c)
                    if terrain is None:
                        continue
                    entry.update(shape="terrain", terrain=terrain)
                out.append(entry)
            if transform is None:
                return
            for child_ptr in transform.m_Children:
                child = child_ptr.read()
                child_go = child.m_GameObject.read()
                walk(child_go, f"{path}/{child_go.m_Name}", _mul(matrix, _trs(child)), active, identity)

        root_transform = next(
            c.component.read() for c in root_go.m_Component
            if c.component.deref().type.name in ("Transform", "RectTransform")
        )
        s = root_transform.m_LocalScale
        walk(root_go, root_go.m_Name, [[s.x, 0, 0, 0], [0, s.y, 0, 0], [0, 0, s.z, 0], [0, 0, 0, 1]], True, None)
        return out


def _v(v) -> list[float]:
    return [v.x, v.y, v.z]


def _physics_settings(ex) -> tuple[list[str], list[int]]:
    env = ex.load("globalgamemanagers")
    layers, matrix = None, None
    for sf in list(env.files.values()):
        for obj in list(getattr(sf, "objects", {}).values()):
            if obj.type.name == "TagManager":
                layers = list(obj.read_typetree()["layers"])
            elif obj.type.name == "PhysicsManager":
                matrix = list(obj.read_typetree()["m_LayerCollisionMatrix"])
    if layers is None or matrix is None:
        raise RuntimeError("TagManager or PhysicsManager missing from globalgamemanagers")
    return layers, matrix


def extract_colliders(ex) -> dict:
    """Run after extract_mapgen and extract_elevators, which record the prefab roots."""
    layers, matrix = _physics_settings(ex)
    collector = _Collector(ex)
    prefabs: dict[str, list[dict]] = {}
    for key, go in ex.room_game_objects.items():
        prefabs[f"room:{key}"] = collector.prefab(go)
    for name, go in ex.connector_game_objects.items():
        prefabs[f"connector:{name}"] = collector.prefab(go)
    for name, go in ex.structure_game_objects.items():
        prefabs[f"structure:{name}"] = collector.prefab(go)
    for name, go in ex.chamber_game_objects.items():
        prefabs[f"elevator:{name}"] = collector.prefab(go)
    return {
        "layers": layers,
        "collision_matrix": matrix,
        "meshes": collector.meshes,
        "terrains": collector.terrains,
        "prefabs": prefabs,
        "failures": collector.failures,
    }
