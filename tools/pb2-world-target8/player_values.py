"""Read only gameplay fields. Retain the indices of every other Player attachment."""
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

SLOTS = "c3c42115d63d6fd33ad3177a44dc08c4b15da8665dbdb1ff4f101b82009fbd44"
WAVE14 = "378de288cd4d0f84c6cb1cadc10a1c4be2fcc2d050b8e86f0e1fa9f977eddc0c"


def export(ref, prior, slots, contracts):
    catalog = json.loads(e.pinned(prior, CATALOG))
    report = json.loads(e.pinned(slots, SLOTS))
    metadata = json.loads(e.pinned(contracts, WAVE14))
    types = {x["name"]: x for x in metadata["contracts"]["behaviours"]}
    rel = "SCPSL_Data/resources.assets"
    src, = UnityPy.load(e.pinned(ref / rel, catalog["inputs"][rel])).files.values()
    gen = room_values.generator(ref, str(src.unity_version),
                                ("Unity.RenderPipelines.HighDefinition.Runtime.dll",
                                 "Unity.RenderPipelines.Core.Runtime.dll"))
    owner, = [r for r in catalog["rows"] if r["source_key"] == report["source_key"]]
    report["owner"] = owner
    for slot in report["slots"]:
        if slot["scope"] != "gameplay":
            continue
        name = slot["script"]
        obj = src.objects[slot["component"]]
        node = gen.get_nodes_up("Northwood.SCPSL.dll", name)
        native = get_typetree_node(obj.class_id, obj.version)
        node.m_Children = list(native.m_Children) + list(node.m_Children[4:])
        registry = node.m_Children[-1].m_Type == "ManagedReferencesRegistry"
        if registry:
            e.guard(name == "InventorySystem.Searching.SearchCoordinator", "Unexpected registry")
            node.m_Children = list(node.m_Children[:-1])
        slot["registry_excluded"] = registry
        tree = obj.read_typetree(nodes=node, check_read=not registry)
        e.guard(slot["enabled"] == bool(tree["m_Enabled"]), "Header disagreement")
        fields = room_values.declared(types, name)
        slot.update(assembly=types[name]["assembly"], **room_sync.settings(tree),
                    authored={k: tree[k] for k in fields if k in tree},
                    absent=sorted(fields.keys() - tree.keys()))
        if name == "AmbientSoundPlayer":
            slot["settings"] = dict(minTime=tree["minTime"], maxTime=tree["maxTime"],
                                    ambient_cues=[dict(repeatable=bool(c["repeatable"]), played=bool(c["played"]))
                                                  for c in tree["clips"]])
        if name == "PlayerEffectsController":
            ptr = tree["effectsGameObject"]
            e.guard(ptr["m_FileID"] == 0, "External effect tree")
            report["effects_root"] = ptr["m_PathID"]
    return report


if __name__ == "__main__":
    ref, prior, slots, contracts, output = map(Path, sys.argv[1:])
    report = export(ref, prior, slots, contracts)
    raw = json.dumps(report, indent=2, allow_nan=False)
    with output.open("x", encoding="utf8") as file:
        file.write(raw)
    print(report["effects_root"])
