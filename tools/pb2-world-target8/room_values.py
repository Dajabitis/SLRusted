"""Join only serialized SyncVar fields from exact PB2 authored behaviours."""
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import room_sync as sync
import authored_mirror_five as e
from UnityPy.helpers.Tpk import get_typetree_node

SYNC = "955c40a62e1f550977f7de043e8b2447acaa58d8e1869f513c119252d55ec502"
CONTRACT = "1e4575808c08fda6703fc50167645bfa0a5f0dba69d4d268ee86e09b027b2eac"


def declared(types, name):
    fields = {}
    while name != "Mirror.NetworkBehaviour":
        info = types[name]
        for field in info["sync_vars"]:
            e.guard(field["name"] not in fields, "Ambiguous field")
            fields[field["name"]] = field["type"]
        name = info["base"]
    return fields


def generator(ref, version, extra=()):
    gen = sync.TypeTreeGenerator(version)
    inventory = json.loads(e.pinned(ref / 'inventory.json', e.INVENTORY))
    pins = {f["path"]: f["sha256"].lower() for f in inventory["files"]}
    for dll in (*e.REFS, "UnityEngine.PhysicsModule.dll", "UnityEngine.AudioModule.dll",
                "UnityEngine.AnimationModule.dll",
                "UnityEngine.ParticleSystemModule.dll", "UnityEngine.UI.dll", "Unity.TextMeshPro.dll", "UnityEngine.UIModule.dll", *extra, "Northwood.SCPSL.dll"):
        path = "SCPSL_Data/Managed/" + dll
        gen.load_dll(e.pinned(ref / path, pins[path]))
    return gen


def export(ref, prior, contracts):
    data = json.loads(e.pinned(prior, SYNC))
    contract = json.loads(e.pinned(contracts, CONTRACT))
    types = {x["name"]: x for x in contract["contracts"]["behaviours"]}
    source, _, version, _, _ = e._open(ref)
    gen = generator(ref, version)
    cache = {}
    values = {}
    for row in data["rows"]:
        for slot in row["ordered_components"]:
            name = slot["type"]
            key = slot["component"]
            if name not in types or key in values:
                continue
            fields = declared(types, name)
            if not fields:
                continue
            obj = source.objects[key]
            if name not in cache:
                node = gen.get_nodes_up("Northwood.SCPSL.dll", name)
                native = get_typetree_node(obj.class_id, obj.version)
                node.m_Children = list(native.m_Children) + list(node.m_Children[4:])
                cache[name] = node
            tree = obj.read_typetree(nodes=cache[name], check_read=True)
            e.guard(all(slot[k] == v for k, v in sync.settings(tree).items()), "Prefix mismatch")
            actual = {k: tree[k] for k in fields if k in tree}
            values[key] = dict(type=name, authored=actual, absent=sorted(fields.keys() - actual.keys()))
    return dict(build=27538155, complete_runtime=False, sync_sha256=SYNC,
                contracts_sha256=CONTRACT, components=values)


if __name__ == "__main__":
    ref, prior, contracts, output = map(Path, sys.argv[1:])
    report = export(ref, prior, contracts)
    raw = json.dumps(report, indent=2, allow_nan=False)
    with output.open("x", encoding="utf8") as file:
        file.write(raw)
    print(len(report["components"]))
