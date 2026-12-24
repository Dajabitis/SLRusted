"""Verify shared Mirror headers only. No derived type tree is requested."""
import json
import sys
from pathlib import Path

import UnityPy
from UnityPy.helpers.Tpk import get_typetree_node
sys.path.insert(0, str(Path(__file__).resolve().parent))
import authored_mirror_five as e
import room_sync
from player_effects import PLAYER
from catalog_scripts import CATALOG


def export(ref, prior, player):
    catalog = json.loads(e.pinned(prior, CATALOG))
    report = json.loads(e.pinned(player, PLAYER))
    rel = "SCPSL_Data/resources.assets"
    src, = UnityPy.load(e.pinned(ref / rel, catalog["inputs"][rel])).files.values()
    node = room_sync.mirror_node(ref, str(src.unity_version), catalog["inputs"])
    owner_id = int(report["owner"]["game_object_key"].split(":")[1])
    for index, slot in enumerate(report["slots"]):
        e.guard(slot["index"] == index, "Index mismatch")
        obj = src.objects[slot["component"]]
        head = obj.parse_monobehaviour_head()
        e.guard(head.m_GameObject.m_FileID == 0 and head.m_GameObject.m_PathID == owner_id, "Owner")
        native = get_typetree_node(obj.class_id, obj.version)
        e.guard(tuple((c.m_Type, c.m_Name) for c in native.m_Children) == e.FIELDS[:4], "Header")
        node.m_Children = list(native.m_Children) + list(node.m_Children[4:])
        tree = obj.read_typetree(nodes=node, check_read=False)
        e.guard(bool(tree["m_Enabled"]) == slot["enabled"], "Native enabled flag")
        for field in ("m_Script", "m_GameObject"):
            ptr = getattr(head, field)
            e.guard(tree[field]["m_FileID"] == ptr.m_FileID and tree[field]["m_PathID"] == ptr.m_PathID,
                    "Pointer disagreement")
        for k, v in room_sync.settings(tree).items():
            e.guard(slot.setdefault(k, v) == v, "Gameplay and Mirror prefix disagree")
    return report


if __name__ == "__main__":
    ref, prior, player, output = map(Path, sys.argv[1:])
    report = export(ref, prior, player)
    with output.open("x", encoding="utf8") as file:
        json.dump(report, file, indent=2, allow_nan=False)
    print(len(report["slots"]))
