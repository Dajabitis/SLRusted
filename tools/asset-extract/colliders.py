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

from items import item_prefabs, _has_pptr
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
        self.materials: dict[tuple[str, int], dict] = {}
        self.failures = 0

    def material(self, collider):
        ref = collider.m_Material
        if ref is None or not ref.m_PathID:
            return None
        reader = ref.deref()
        key = reader.assets_file.name, reader.path_id
        if key not in self.materials:
            data = reader.read_typetree()
            self.materials[key] = {
                "friction": data["m_DynamicFriction"],
                "static_friction": data["m_StaticFriction"],
                "restitution": data["m_Bounciness"],
                "friction_combine": data["m_FrictionCombine"],
                "restitution_combine": data["m_BounceCombine"],
            }
        return self.materials[key]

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

    def prefab(self, root_go, enabled_colliders=(), attachments=None) -> list[dict]:
        out = []
        attachments = attachments or {}

        def walk(go, key, path: str, matrix, active: bool, identity: str | None, conditions=()):
            mask = attachments.get(key)
            if mask is not None:
                conditions = (*conditions, mask)
            active = active and (mask is not None or bool(go.m_IsActive))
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
                if not getattr(c, "m_Enabled", True) and (reader.assets_file.name, reader.path_id) not in enabled_colliders:
                    continue
                entry = {
                    "layer": go.m_Layer,
                    "trigger": bool(getattr(c, "m_IsTrigger", False)),
                    "matrix": [x for row in matrix[:3] for x in row],
                    "identity": identity,
                    "path": path,
                }
                material = self.material(c)
                if material is not None:
                    entry["material"] = material
                if conditions:
                    entry["attachments"] = conditions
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
                key = child.m_GameObject.deref()
                walk(child_go, (key.assets_file.name, key.path_id), f"{path}/{child_go.m_Name}",
                     _mul(matrix, _trs(child)), active, identity, conditions)

        root_transform = next(
            c.component.read() for c in root_go.m_Component
            if c.component.deref().type.name in ("Transform", "RectTransform")
        )
        s = root_transform.m_LocalScale
        root = root_transform.m_GameObject.deref()
        walk(root_go, (root.assets_file.name, root.path_id), root_go.m_Name,
             [[s.x, 0, 0, 0], [0, s.y, 0, 0], [0, 0, s.z, 0], [0, 0, 0, 1]], True, None)
        return out


def _v(v) -> list[float]:
    return [v.x, v.y, v.z]


def _physics_settings(ex):
    env = ex.load("globalgamemanagers")
    layers, matrix, gravity, fixed_step, contact_settings = None, None, None, None, None
    for sf in list(env.files.values()):
        for obj in list(getattr(sf, "objects", {}).values()):
            if obj.type.name == "TagManager":
                layers = list(obj.read_typetree()["layers"])
            elif obj.type.name == "PhysicsManager":
                settings = obj.read_typetree()
                matrix = list(settings["m_LayerCollisionMatrix"])
                gravity = list(settings["m_Gravity"].values())
                contact_settings = {
                    "bounce_threshold": settings["m_BounceThreshold"],
                    "contact_offset": settings["m_DefaultContactOffset"],
                    "max_depenetration_velocity": settings["m_DefaultMaxDepenetrationVelocity"],
                    "max_angular_speed": settings["m_DefaultMaxAngularSpeed"],
                    "sleep_energy_threshold": settings["m_SleepThreshold"],
                    "solver_iterations": settings["m_DefaultSolverIterations"],
                    "solver_velocity_iterations": settings["m_DefaultSolverVelocityIterations"],
                    "friction_type": settings["m_FrictionType"],
                    "improved_patch_friction": settings["m_ImprovedPatchFriction"],
                }
            elif obj.type.name == "TimeManager":
                step = obj.read_typetree()["Fixed Timestep"]
                rate = step["m_Rate"]
                fixed_step = step["m_Count"] * rate["m_Denominator"] / rate["m_Numerator"]
    if layers is None or matrix is None or gravity is None or fixed_step is None:
        raise RuntimeError("TagManager, PhysicsManager or TimeManager missing from globalgamemanagers")
    return layers, matrix, gravity, fixed_step, contact_settings


def _pickup_bodies(ex, collector, prefabs):
    bodies, variants = {}, {}
    for owner, _, item in item_prefabs(ex):
        for field in ("PickupDropModel", "Projectile"):
            ref = item.get(field)
            if not _has_pptr(ref):
                continue
            go = ex.pptr(owner, ref).deref().read().m_GameObject.read()
            rigidbody, asset_id, rotation = None, None, None
            for component in go.m_Component:
                reader = component.component.deref()
                if reader.type.name == "Rigidbody":
                    rigidbody = reader.read_typetree()
                elif reader.type.name in ("Transform", "RectTransform"):
                    q = reader.read().m_LocalRotation
                    rotation = [q.x, q.y, q.z, q.w]
                elif reader.type.name == "MonoBehaviour" and ex.script_name(reader) == "Mirror.NetworkIdentity":
                    asset_id = ex.typetree(reader, "Mirror.NetworkIdentity")["_assetId"]
            if rigidbody is None or not asset_id:
                continue
            key = f"pickup:{asset_id}"
            if asset_id not in bodies:
                prefabs[key] = collector.prefab(go)
                bodies[asset_id] = {
                    "mass": rigidbody["m_Mass"],
                    "rotation": rotation,
                    "linear_damping": rigidbody.get("m_LinearDamping", rigidbody.get("m_Drag")),
                    "angular_damping": rigidbody.get("m_AngularDamping", rigidbody.get("m_AngularDrag")),
                    "gravity": bool(rigidbody["m_UseGravity"]),
                    "kinematic": bool(rigidbody["m_IsKinematic"]),
                    "constraints": rigidbody["m_Constraints"],
                    "center_of_mass": None if rigidbody["m_ImplicitCom"] else list(rigidbody["m_CenterOfMass"].values()),
                    "inertia": None if rigidbody["m_ImplicitTensor"] else {
                        "principal": list(rigidbody["m_InertiaTensor"].values()),
                        "rotation": list(rigidbody["m_InertiaRotation"].values()),
                    },
                }
            worldmodel = item.get("<WorldModel>k__BackingField")
            if field == "PickupDropModel" and _has_pptr(worldmodel):
                model = ex.pptr(owner, worldmodel).deref()
                spec = ex.typetree(model, ex.script_name(model))

                def object_key(ref):
                    obj = ex.pptr(model, ref).deref()
                    return obj.assets_file.name, obj.path_id

                enabled = {object_key(ref) for ref in spec["<Colliders>k__BackingField"] if _has_pptr(ref)}
                attachments = {}
                for i, group in enumerate(spec["<Attachments>k__BackingField"]):
                    for ref in group["Group"]:
                        if _has_pptr(ref) and i < 32:
                            obj = object_key(ref)
                            attachments[obj] = attachments.get(obj, 0) | (1 << i)
                item_type = item["ItemTypeId"]
                variants[item_type] = asset_id
                prefabs[f"pickup-item:{item_type}"] = prefabs[key] + collector.prefab(
                    model.read().m_GameObject.read(), enabled, attachments
                )
    return bodies, variants


def extract_colliders(ex) -> dict:
    """Run after extract_mapgen and extract_elevators, which record the prefab roots."""
    layers, matrix, gravity, fixed_step, contact_settings = _physics_settings(ex)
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
    bodies, variants = _pickup_bodies(ex, collector, prefabs)
    return {
        "layers": layers,
        "collision_matrix": matrix,
        "dynamics": {"gravity": gravity, "fixed_step": fixed_step, "contact_settings": contact_settings,
                     "pickups": bodies, "variants": variants},
        "meshes": collector.meshes,
        "terrains": collector.terrains,
        "prefabs": prefabs,
        "failures": collector.failures,
    }
