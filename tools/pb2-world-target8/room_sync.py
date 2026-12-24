"""Read the shared Mirror.NetworkBehaviour prefix only on classified PB2 components."""
import json
import math
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import authored_mirror_five as e
from UnityPy.helpers.TypeTreeGenerator import TypeTreeGenerator
from UnityPy.helpers.Tpk import get_typetree_node

SLOTS = "6697100565053e2d9cde5d975f0f51b034358636380adfa0d0882852e23822ef"


def settings(tree):
    direction, mode, interval = (tree[k] for k in ("syncDirection", "syncMode", "syncInterval"))
    e.guard(direction in (0, 1) and mode in (0, 1), "Unknown Mirror sync enum")
    e.guard(math.isfinite(interval) and interval >= 0, "Invalid sync interval")
    return dict(sync_direction=direction, sync_mode=mode, sync_interval=interval)


def mirror_node(reference, version, pins):
    gen = TypeTreeGenerator(version)
    for name in e.REFS:
        rel = 'SCPSL_Data/Managed/' + name
        gen.load_dll(e.pinned(reference / rel, pins[rel]))
    node = gen.get_nodes_up('Mirror.dll', 'Mirror.NetworkBehaviour')
    layout = tuple((c.m_Type, c.m_Name) for c in node.m_Children)
    e.guard(layout == e.FIELDS[:4] + (('int', 'syncDirection'), ('int', 'syncMode'),
                                    ('float', 'syncInterval')), "Unexpected sync layout")
    return node


def export(reference, slots):
    data = json.loads(e.pinned(slots, SLOTS))
    source, scripts, version, _, pins = e._open(reference)
    node = mirror_node(reference, version, pins)
    seen = {}
    for row in data["rows"]:
        for slot in row["ordered_components"]:
            key = slot["component"]
            obj = source.objects[key]
            head = obj.parse_monobehaviour_head()
            ptr = head.m_Script
            e.guard(1 <= ptr.m_FileID <= len(source.externals)
                    and source.externals[ptr.m_FileID - 1].path == e.META, "Wrong script source")
            cls = scripts.objects[ptr.m_PathID].read()
            e.guard(cls.m_AssemblyName.removesuffix(".dll") == slot["assembly"]
                    and ".".join(filter(None, (cls.m_Namespace, cls.m_ClassName))) == slot["type"],
                    "Slot type disagreement")
            native = get_typetree_node(obj.class_id, obj.version)
            e.guard(tuple((c.m_Type, c.m_Name) for c in native.m_Children) == e.FIELDS[:4], "Header")
            node.m_Children = list(native.m_Children) + list(node.m_Children[4:])
            # Intentionally stop before all derived-class fields.
            tree = obj.read_typetree(nodes=node, check_read=False)
            e.guard(bool(tree["m_Enabled"]) == slot["enabled"], "Enabled disagreement")
            for field in ("m_Script", "m_GameObject"):
                expected = getattr(head, field)
                actual = tree[field]
                for attr in ("m_FileID", "m_PathID"):
                    value = actual[attr] if isinstance(actual, dict) else getattr(actual, attr)
                    e.guard(value == getattr(expected, attr), "Header pointer disagreement")
            value = settings(tree)
            e.guard(seen.setdefault(key, value) == value, "Conflicting nested component")
            slot.update(value)
    data.update(slot_sha256=SLOTS, distinct_components=len(seen))
    return data


if __name__ == "__main__":
    ref, slots, output = map(Path, sys.argv[1:])
    report = export(ref, slots)
    with output.open("x", encoding="utf8") as file:
        json.dump(report, file, indent=2, allow_nan=False)
    print(report["distinct_components"])
