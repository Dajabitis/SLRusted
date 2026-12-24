"""Read authored PB2 level2 fields. Never infer server-initialized state."""
import json
import sys
from pathlib import Path

import UnityPy
from UnityPy.helpers.Tpk import get_typetree_node
sys.path.insert(0, str(Path(__file__).resolve().parent))
import authored_mirror_five as e
import room_values
import room_sync
from catalog_scripts import CATALOG

SCRIPTS = "89f2a65305357f74a4333470863ed80db5b1799f7e31e53dcf19979811e709d4"
WAVE8 = "8d752df72536cf3fd6c603abf25dcd88a266971e7fcc7b1b19ad78c8c7918011"


def export(ref, prior, scripts, contracts, *, wave=WAVE8, asset="level2"):
    catalog = json.loads(e.pinned(prior, CATALOG))
    order = json.loads(e.pinned(scripts, SCRIPTS))["rows"]
    contract = json.loads(e.pinned(contracts, wave))
    types = {x["name"]: x for x in contract["contracts"]["behaviours"]}
    rel = "SCPSL_Data/" + asset
    source, = UnityPy.load(e.pinned(ref / rel, catalog["inputs"][rel])).files.values()
    extra = ("Unity.RenderPipelines.HighDefinition.Runtime.dll", "Unity.RenderPipelines.Core.Runtime.dll")
    gen = room_values.generator(ref, str(source.unity_version), extra if asset == "resources.assets" else ())
    scene = []
    for row in catalog["rows"]:
        key = row["source_key"]
        if not key.startswith(asset + ":"):
            continue
        slots = []
        for slot in order[key]:
            name = slot["script"]
            if slot["assembly"] != "Northwood.SCPSL" or name not in types:
                continue
            obj = source.objects[slot["component"]]
            node = gen.get_nodes_up("Northwood.SCPSL.dll", name)
            native = get_typetree_node(obj.class_id, obj.version)
            node.m_Children = list(native.m_Children) + list(node.m_Children[4:])
            registry = node.m_Children[-1].m_Type == "ManagedReferencesRegistry"
            if registry:
                e.guard(name == "AlphaWarheadController", f"Unexpected reference registry {name}")
                node.m_Children = list(node.m_Children[:-1])
            tree = obj.read_typetree(nodes=node, check_read=not registry)
            fields = room_values.declared(types, name)
            e.guard(bool(tree["m_Enabled"]) == slot["enabled"], "Scene header mismatch")
            slots.append(dict(**slot, **room_sync.settings(tree), registry_excluded=registry,
                              authored={k: tree[k] for k in fields if k in tree},
                              absent=sorted(fields.keys() - tree.keys())))
        scene.append(dict(**row, known_slots=slots))
    return dict(complete_runtime=False, build=27538155, catalog_sha256=CATALOG,
                scripts_sha256=SCRIPTS, contracts_sha256=wave, scene=scene)


if __name__ == "__main__":
    ref, prior, scripts, contracts, output = map(Path, sys.argv[1:])
    report = export(ref, prior, scripts, contracts)
    raw = json.dumps(report, indent=2, allow_nan=False)
    with output.open("x", encoding="utf8") as file:
        file.write(raw)
    print([(r["object"], len(r["known_slots"])) for r in report["scene"]])
