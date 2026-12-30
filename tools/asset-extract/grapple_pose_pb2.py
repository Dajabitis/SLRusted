"""Private authored geometry receipt for the exact 15.0 PB2 grapple pose model.

This is not the old eleven-body rig fixture. Only the pinned native resources
file is followed; unresolved/external references fail rather than substitute.
"""
import hashlib
import json
import math
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from grapple_rig import Extractor, POUNCE, SIM, field, ts

VERSION = "15.0.0-public-beta-2-78f82a89"
BUILD = 27538155
SOURCE_HASHES = {
    "resources.assets": "17ec0ebb3f6ce8b9143e0e5a49ecb14bc0d1d1376dfa7c05c48fe30d6dbc5500",
    "Managed/Northwood.SCPSL.dll": "06ddfa991973e17487e5382d1010c524a4d0e4200ebce5d5a4064c8ee470e0f2",
}


def digest(path):
    checksum = hashlib.sha256()
    with path.open("rb") as source:
        for chunk in iter(lambda: source.read(1024 * 1024), b""):
            checksum.update(chunk)
    return checksum.hexdigest()


def verify_source(data):
    receipt = json.loads((data.parent / "version-evidence.json").read_text(encoding="utf-8-sig"))
    if receipt["effectiveVersion"] != VERSION or receipt["steamBuildId"] != BUILD:
        raise ValueError("requires exact PB2 reference")
    actual = {name: digest(data / name) for name in SOURCE_HASHES}
    if actual != SOURCE_HASHES:
        raise ValueError("PB2 reference bytes do not match")
    return actual


class AuthoredPose:
    def __init__(self, data):
        self.ex = Extractor(data)
        env = self.ex.load("resources.assets")
        roots = [value for value in env.files.values() if getattr(value, "name", None) == "resources.assets"]
        if len(roots) != 1:
            raise ValueError("expected one pinned native resources file")
        self.origin = roots[0]

    def key(self, reader):
        if reader.assets_file is not self.origin:
            raise ValueError("reference leaves pinned resources file")
        return (reader.assets_file.name, reader.path_id)

    def reader(self, ref, kind=None):
        obj = ref.deref()
        self.key(obj)
        if kind is not None and obj.type.name != kind:
            raise ValueError(f"expected native {kind}")
        return obj

    def resolved(self, owner, ref, kind):
        if not ref["m_PathID"]:
            raise ValueError(f"missing {kind} reference")
        return self.reader(self.ex.pptr(owner, ref), kind)

    def transform(self, go, component):
        owned = {self.key(self.reader(ref)): self.reader(ref) for ref in go.m_Components}
        if self.key(component) not in owned:
            raise ValueError("component not linked from its GameObject")
        transforms = [value for value in owned.values() if value.type.name == "Transform"]
        if len(transforms) != 1:
            raise ValueError("expected one native Transform")
        node = transforms[0].read()
        if self.key(self.reader(node.m_GameObject, "GameObject")) != self.key(go.object_reader):
            raise ValueError("Transform owner does not match GameObject")
        return node

    def owner(self, obj, tree):
        go = self.resolved(obj, tree["m_GameObject"], "GameObject").read()
        return self.transform(go, obj)

    def point(self, obj, tree, name):
        return self.resolved(obj, field(tree, name), "Transform").read()

    def pose(self, node):
        self.key(node.object_reader)
        go = self.reader(node.m_GameObject, "GameObject").read()
        if self.key(self.transform(go, node.object_reader).object_reader) != self.key(node.object_reader):
            raise ValueError("transform differs from owner link")
        value = ts(node)
        value["file"] = node.object_reader.assets_file.name
        numbers = value["pos"] + value["rot"] + value["scale"]
        if not all(math.isfinite(x) for x in numbers) or sum(x * x for x in value["rot"]) <= 0:
            raise ValueError("invalid authored transform")
        return value

    def hierarchy(self, node):
        result, seen = [], set()
        while node:
            ident = self.key(node.object_reader)
            if ident in seen:
                raise ValueError("cyclic authored transform hierarchy")
            seen.add(ident)
            result.append(self.pose(node))
            if not node.m_Father.m_PathID:
                break
            parent = self.reader(node.m_Father, "Transform").read()
            if ident not in {self.key(self.reader(ref, "Transform")) for ref in parent.m_Children}:
                raise ValueError("parent does not link back to child")
            node = parent
        return result[::-1]

    def native_inventory(self, root):
        result, seen = [], set()
        def visit(node):
            ident = self.key(node.object_reader)
            if ident in seen:
                raise ValueError("duplicate transform in simulator subtree")
            seen.add(ident)
            go = self.reader(node.m_GameObject, "GameObject").read()
            for ref in go.m_Components:
                obj = self.reader(ref)
                kind = obj.type.name
                if kind.endswith("Collider") or kind in {"CharacterController", "Rigidbody", "ConfigurableJoint"}:
                    values = obj.read_typetree(check_read=True)
                    if self.key(self.resolved(obj, values["m_GameObject"], "GameObject")) != self.key(go.object_reader):
                        raise ValueError("native component owner does not match")
                    record = {"type": kind, "component": list(self.key(obj)), "owner": self.hierarchy(node)}
                    for name in ("m_Enabled", "m_IsTrigger", "m_Center", "m_Size", "m_Radius", "m_Height", "m_Direction", "m_Convex"):
                        if name in values:
                            record[name] = values[name]
                    result.append(record)
            for ref in node.m_Children:
                child = self.reader(ref, "Transform").read()
                if self.key(self.reader(child.m_Father, "Transform")) != ident:
                    raise ValueError("child parent does not link back")
                visit(child)
        visit(root)
        if len({tuple(entry["component"]) for entry in result}) != len(result):
            raise ValueError("duplicate native component reference")
        return sorted(result, key=lambda entry: entry["component"])


def ids(path):
    return [(entry["file"], entry["id"]) for entry in path]


def extract(data):
    source_hashes = verify_source(data)
    reader = AuthoredPose(data)
    items = {SIM: [], POUNCE: []}
    for obj in reader.origin.objects.values():
        if obj.type.name != "MonoBehaviour":
            continue
        script = reader.ex.script_name(obj)
        if script in items:
            items[script].append(obj)
    if len(items[SIM]) != 1 or not items[POUNCE]:
        raise ValueError("unexpected simulator or pounce component multiplicity")
    sim = items[SIM][0]
    tree = sim.read_typetree(check_read=True)
    simulator = reader.owner(sim, tree)
    animator = reader.resolved(sim, field(tree, "Animator"), "Animator")
    animated_root = reader.owner(animator, animator.read_typetree(check_read=True))
    root = reader.hierarchy(simulator)
    animated = reader.hierarchy(animated_root)
    if len(animated) <= len(root) or ids(animated)[:len(root)] != ids(root):
        raise ValueError("animator root is not a child of simulator")
    points = {}
    for name in ("HandIKPose", "VictimPovSource"):
        path = reader.hierarchy(reader.point(sim, tree, name))
        if ids(path)[:len(root)] != ids(root):
            raise ValueError(f"unbound simulator reference: {name}")
        points[name] = path
    attachments = []
    for obj in items[POUNCE]:
        data_tree = obj.read_typetree(check_read=True)
        if not field(data_tree, "RootAttachmentPoint")["m_PathID"]:
            continue
        owner_path = reader.hierarchy(reader.owner(obj, data_tree))
        path = reader.hierarchy(reader.point(obj, data_tree, "RootAttachmentPoint"))
        if ids(owner_path)[0] != ids(path)[0]:
            raise ValueError("pounce attachment is outside its authored owner root")
        attachments.append({"component": list(reader.key(obj)), "owner": owner_path, "path": path})
    if not attachments:
        raise ValueError("no authored pounce attachment")
    flags = {name: tree[name] for name in ("_pauseDragging", "_pauseModelTracking")}
    if not all(type(value) in {int, bool} and value in (0, 1) for value in flags.values()):
        raise ValueError("invalid authored pause flag")
    return {"format": "sl-scp953-pose-pb2-authored-v1", "version": VERSION, "build": BUILD,
            "source_sha256": source_hashes, "unity": reader.ex.unity_version,
            "simulator": root, "animator": animated, "points": points, "pause": flags,
            "pounce_attachments": sorted(attachments, key=lambda item: item["component"]),
            "native_components": reader.native_inventory(simulator)}


def write_pose(data, output):
    if output.name != "grapple-pose-pb2-v1.json" or output.exists():
        raise ValueError("choose a fresh grapple-pose-pb2-v1.json destination")
    result = extract(data)
    payload = json.dumps(result, indent=1, allow_nan=False) + "\n"
    with output.open("x", encoding="utf-8") as target:
        target.write(payload)
    print("authored references:", len(result["points"]), "attachment candidates:", len(result["pounce_attachments"]),
          "native components:", len(result["native_components"]))


if __name__ == "__main__":
    write_pose(*map(Path, sys.argv[1:]))
