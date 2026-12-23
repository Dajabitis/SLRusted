"""Export ordinary, directly owned Unity components for the pinned PB2 room-46 cohort.

Reads native Unity GameObjects/Transforms/colliders and the standard MonoBehaviour
*header only*. Never reads script payloads, compiled game code or a behaviour schema.
Output is spatial/type evidence, not an input accepted by the stock template loader.
"""

import argparse
from collections import Counter
import hashlib
import json
import math
from pathlib import Path


VERSION = "15.0.0-public-beta-2-78f82a89"
BUILD = 27538155
ROOM_ASSET = "sharedassets2.assets"
SCRIPT_ASSET = "globalgamemanagers.assets"
INPUT_PINS = {
    "inventory.json": "806784f116f23433e70e079418ac9c6216af2b4dbf5f7b1cf153b91d052ebd2e",
    "version-evidence.json": "455cd12d4d53b10cf619a8ec1b5c3de724248ebfcc2a2658cce619ca4adea340",
    "PB2-ROOM828-ORDINARY-SOURCE-LEDGER.json": "753a7ff9e31fc55fe1ac6409e554105ce3476d6a02d42d453ece3ed0609ce585",
    "local-classifier71-acc738e3/output/local_gameplay_classification.json":
        "17fd47d335810a17be293e5a0791923585e925f29a20b63d12b6e77cf8b07066",
    "geometry-only-retry1/world/mapgen.json": "9e3eb76017b6a8eceaf08c33faee5523618d06abf0305d309f36b7723b07a39c",
}

# Explicit ordinary object roles: public LabAPI Warhead wrapper and existing
# SLRusted ordinary object consumers. Presence != stock initialization/behavior.
ROLES = {
    "AlphaWarheadController": "warhead controller",
    "AlphaWarheadNukesitePanel": "nukesite panel",
    "AlphaWarheadOutsitePanel": "outside warhead panel",
    "AlphaWarheadActivationPanel": "warhead activation panel",
    "BlastDoor": "moving blast door",
    "SqueakSpawner": "shelter mouse spawner",
    "PocketDimensionTeleport": "pocket dimension exit candidate",
    "PlayerRoles.Voice.Intercom": "intercom",
    "PlayerRoles.Voice.IntercomDisplay": "intercom display",
    "MapGeneration.Distributors.EmergencyGenerator": "emergency generator",
    "RelativePositioning.NetIdWaypoint": "relative position waypoint",
    "Interactables.InteractableCollider": "interaction surface",
    "Interactables.Interobjects.EmergencyDoorRelease": "emergency door release control",
}
NATIVE = {"Transform", "AudioSource", "BoxCollider", "MeshFilter", "SphereCollider", "Animator", "LODGroup"}
IDENTITY = "Mirror.NetworkIdentity"


def check(ok, message):
    if not ok:
        raise ValueError(message)


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def read_pinned(path, pin):
    raw = path.read_bytes()
    check(hashlib.sha256(raw).hexdigest() == pin, "input changed: " + path.name)
    return json.loads(raw)


def flag(value):
    check(type(value) in (bool, int) and value in (0, 1), "invalid native bool")
    return bool(value)


def vec(value, fields="xyz"):
    values = [getattr(value, f) for f in fields]
    check(all(type(x) in (int, float) and math.isfinite(x) for x in values), "invalid authored vector")
    return values


def geometry(kind, component):
    if kind not in {"BoxCollider", "SphereCollider"}:
        return {}
    shape = {"center": vec(component.m_Center), "is_trigger": flag(component.m_IsTrigger),
             "enabled": flag(component.m_Enabled)}
    if kind == "BoxCollider":
        shape["size"] = vec(component.m_Size)
        check(all(x >= 0 for x in shape["size"]), "negative box extent")
    else:
        radius = component.m_Radius
        check(math.isfinite(radius) and radius >= 0, "invalid sphere radius")
        shape["radius"] = radius
    return shape


def one(rows, label):
    rows = list(rows)
    check(len(rows) == 1, "expected exactly one " + label)
    return rows[0]


def index(rows):
    by_key = {r["source_key"]: r for r in rows}
    check(len(by_key) == len(rows), "duplicate source")
    return by_key


def cohort(ledger, classifier, rooms):
    selected = index([x for x in ledger["rows"] if x["category"] == "unknown_direct_logic"])
    direct = index([x for x in classifier["rows"] if x["category"] == "genuinely_unknown"])
    check(set(selected) == set(direct), "classifier cohort differs")
    for key, row in sorted(selected.items()):
        r = direct[key]
        owner = rooms[row["room_key"]]
        m = one((x for x in owner["identities"] if x["source_key"] == key), "map anchor")
        check(row["root"] == r["root"] == owner["prefab"] and row["room_key"] == r["room_key"]
              and m["path"] == row["path"] == r["path"], "owner/path differs")
        yield key, r, m


class AssetHeaders:
    def __init__(self, source, scripts):
        self.source = source
        self.scripts = scripts

    def local(self, ptr, kind=None):
        check(ptr.m_FileID == 0 and ptr.m_PathID in self.source.objects, "nonlocal/missing owner link")
        obj = self.source.objects[ptr.m_PathID]
        check(kind is None or obj.type.name == kind, "component class differs")
        return obj

    def script(self, mb):
        head = mb.parse_monobehaviour_head()
        ptr = head.m_Script
        check(1 <= ptr.m_FileID <= len(self.source.externals), "unexpected script file ID")
        check(self.source.externals[ptr.m_FileID - 1].path == SCRIPT_ASSET, "unexpected script asset")
        obj = self.scripts.objects.get(ptr.m_PathID)
        check(obj is not None and obj.type.name == "MonoScript", "invalid script header")
        script = obj.read()
        return head, (script.m_Namespace + "." + script.m_ClassName).lstrip(".")

    def hierarchy(self, go):
        parent_ids = set()
        names = []
        starting_transform = None
        active = True
        while True:
            names.append(go.m_Name)
            active &= flag(go.m_IsActive)
            trans = one((self.local(p.component) for p in go.m_Component
                         if self.local(p.component).type.name == "Transform"), "transform")
            check(trans.path_id not in parent_ids, "hierarchy cycle")
            parent_ids.add(trans.path_id)
            t = trans.read()
            if starting_transform is None:
                starting_transform = t
            if t.m_Father.m_PathID == 0:
                return "/".join(reversed(names)), starting_transform, active
            parent = self.local(t.m_Father, "Transform").read()
            go = self.local(parent.m_GameObject, "GameObject").read()

    def project(self, source, ref, m):
        file, ident = source.split(":")
        check(file == ROOM_ASSET and str(int(ident)) == ident, "unexpected identity source")
        id_obj = self.source.objects[int(ident)]
        check(id_obj.type.name == "MonoBehaviour", "not a behaviour header")
        id_head, id_type = self.script(id_obj)
        check(id_type == IDENTITY, "not an identity")
        obj = self.local(id_head.m_GameObject, "GameObject")
        go = obj.read()
        path, t, active = self.hierarchy(go)
        check(path == ref["path"] and path.split("/")[0] == ref["root"]
              and m["object"] == go.m_Name and flag(go.m_IsActive) == ref["active_self"]
              and active == m["active"], "authored owner/path/active mismatch")
        check(self.local(t.m_GameObject, "GameObject").path_id == obj.path_id, "wrong transform owner")
        native = Counter()
        known = []
        omitted = 0
        marker = 0
        components = []
        seen = set()
        for ordinal, member in enumerate(go.m_Component):
            component = self.local(member.component)
            check(component.path_id not in seen, "duplicate direct component")
            seen.add(component.path_id)
            kind = component.type.name
            entry = {"source_key": f"{file}:{component.path_id}", "ordinal": ordinal}
            if kind == "MonoBehaviour":
                head, klass = self.script(component)
                check(self.local(head.m_GameObject, "GameObject").path_id == obj.path_id, "wrong component owner")
                if klass == IDENTITY:
                    check(component.path_id == id_obj.path_id, "second identity")
                    marker += 1
                    continue
                if klass not in ROLES:
                    omitted += 1
                    continue
                entry.update(type=klass, role=ROLES[klass], enabled=flag(head.m_Enabled))
                known.append(klass)
            else:
                check(kind in NATIVE, "unexpected non-ordinary native direct type")
                native[kind] += 1
                entry["type"] = kind
                if kind in {"BoxCollider", "SphereCollider"}:
                    shape = component.read()
                    check(self.local(shape.m_GameObject, "GameObject").path_id == obj.path_id, "wrong shape owner")
                    entry.update(geometry(kind, shape))
            components.append(entry)
        check(marker == 1 and native == ref["known_native_counts"], "native inventory differs")
        earlier = ref["known_gameplay_headers"] + ref["known_container_headers"]
        unknown = ref["unknown_counts"]
        check(set(unknown) <= {"unreviewed_mono"} and all(s in known for s in earlier)
              and omitted + len(known) == len(earlier) + unknown.get("unreviewed_mono", 0),
              "direct coverage differs from sealed inventory")
        return {"source_key": source, "room_key": ref["room_key"], "prefab": ref["root"], "path": path,
                "object": go.m_Name, "game_object_key": f"{file}:{obj.path_id}", "active": active,
                "active_self": flag(go.m_IsActive), "local_position": vec(t.m_LocalPosition),
                "local_rotation": vec(t.m_LocalRotation, "xyzw"), "local_scale": vec(t.m_LocalScale),
                "components": components, "direct_roles": known,
                "unreviewed_mono_count": omitted}


PREVIOUS_SHA = "997f8295ebe2bb760ddd4203338ac65d49ea183332a2dbc5692b929a1b8f104f"


PREVIOUS_V2_SHA = "75c6058dd2501c190d023fea4d7f9619db200f85d7ec46b84c1edc6894859e54"


def approved_parent(path):
    raw = path.read_bytes()
    pin = hashlib.sha256(raw).hexdigest()
    allowed = {PREVIOUS_SHA: "ordinary-world46-v1", PREVIOUS_V2_SHA: "ordinary-world46-v2"}
    check(pin in allowed, "unverified refinement parent")
    result = json.loads(raw)
    check(result["format"] == allowed[pin], "parent format differs")
    return result, pin


def refinement_roles(old):
    if old["unreviewed_mono_count"] == 0:
        return set()
    if (old["source_key"] == "sharedassets2.assets:413480" and old["prefab"] == "EZ_Shelter"
            and old["path"] == "EZ_Shelter/Mice"):
        return {"SqueakSpawner"}
    if "Interactables.InteractableCollider" in old["direct_roles"]:
        return {"Interactables.Interobjects.EmergencyDoorRelease"}
    return set()


def refine(reader, reference_rows, previous):
    check(previous["build"] == BUILD and previous["version"] == VERSION
          and previous["format"] in {"ordinary-world46-v1", "ordinary-world46-v2"} and previous["complete_runtime"] is False,
          "unexpected parent output scope")
    index_by_id = index(previous["rows"])
    seen = set(); result = []; reread = 0
    for key, ref, m in reference_rows:
        old = index_by_id[key]
        check(key not in seen and old["room_key"] == ref["room_key"] and old["prefab"] == ref["root"]
              and old["path"] == m["path"], "previous capture owner mismatch")
        seen.add(key)
        allowed = refinement_roles(old)
        if allowed:
            row = reader.project(key, ref, m)
            before = {k:v for k,v in old.items() if k not in {"components","direct_roles","unreviewed_mono_count"}}
            check(all(row[k] == v for k,v in before.items()), "parent pose or ownership changed")
            known = {c["source_key"]:c for c in row["components"]}
            check(all(known.get(c["source_key"]) == c for c in old["components"]), "prior component changed")
            new_roles = Counter(row["direct_roles"]) - Counter(old["direct_roles"])
            check(set(new_roles) <= allowed
                  and row["unreviewed_mono_count"] + sum(new_roles.values()) == old["unreviewed_mono_count"],
                  "unrelated script classification changed")
            reread += 1
        else:
            row = old
        result.append(row)
    check(seen == set(index_by_id), "parent cohort differs")
    return result, reread


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--reference", type=Path, required=True)
    parser.add_argument("--derived", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--previous", type=Path, help="Reuse sealed v1/v2 and revisit only reviewed, unresolved sources")
    args = parser.parse_args()
    check(args.output.name == "ordinary_world46.json" and not args.output.exists(), "fresh private output required")
    loaded = [read_pinned((args.reference if i < 2 else args.derived) / name, pin)
              for i, (name, pin) in enumerate(INPUT_PINS.items())]
    inv, ver, ledger, classifier, mapping = loaded
    check(ver["effectiveVersion"] == VERSION and int(inv["steamBuildId"]) == ver["steamBuildId"] == BUILD,
          "wrong build")
    pins = {}
    files = []
    import UnityPy
    for name in (ROOM_ASSET, SCRIPT_ASSET):
        rel = "SCPSL_Data/" + name
        trusted = one((x for x in inv["files"] if x["path"] == rel), "inventory pin")
        path = args.reference / rel
        pins[rel] = digest(path)
        check(pins[rel].lower() == trusted["sha256"].lower(), "untrusted game asset: " + name)
        file = one(UnityPy.load(str(path)).files.values(), "serialized file")
        check(file.name == name, "wrong Unity file")
        files.append(file)
    reader = AssetHeaders(*files)
    selected = cohort(ledger, classifier, mapping["rooms"])
    if args.previous:
        previous, previous_sha = approved_parent(args.previous)
        rows, reread = refine(reader, selected, previous)
        pins["previous/ordinary_world46.json"] = previous_sha
    else:
        rows = [reader.project(k, ref, m) for k, ref, m in selected]
        reread = len(rows)
    check(len(rows) == 46, "not the PB2 opaque46 cohort")
    coverage = {"rows": len(rows), "rows_with_public_role": sum(bool(r["direct_roles"]) for r in rows),
                "all_direct_scripts_recognized": sum(r["unreviewed_mono_count"] == 0 for r in rows),
                "unreviewed_mono_count": sum(r["unreviewed_mono_count"] for r in rows),
                "public_role_instances": dict(sorted(Counter(n for r in rows for n in r["direct_roles"]).items()))}
    result = {"reread_rows": reread, "format": "ordinary-world46-v3", "complete_runtime": False, "build": BUILD,
              "version": VERSION, "inputs": {**INPUT_PINS, **pins}, "unitypy": UnityPy.__version__,
              "coverage": coverage, "rows": rows}
    with args.output.open("x", encoding="utf-8", newline="\n") as f:
        json.dump(result, f, sort_keys=True, indent=2, allow_nan=False)
        f.write("\n")
    print(json.dumps(coverage, sort_keys=True))
    print(digest(args.output))


if __name__ == "__main__":
    main()
