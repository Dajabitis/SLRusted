"""Inventory PB2 Mirror identity envelopes, without reading unrelated script bodies."""
import gc
import json
import sys
from pathlib import Path

import UnityPy
sys.path.insert(0, str(Path(__file__).resolve().parent))
import authored_mirror_five as e


def hierarchy(src, transform, name):
    path = [name]
    visited = set()
    while transform.m_Father.m_PathID:
        parent = transform.m_Father
        e.guard(not parent.m_FileID and parent.m_PathID not in visited, "Invalid parent chain")
        visited.add(parent.m_PathID)
        transform = src.objects[parent.m_PathID].read()
        e.guard(not transform.m_GameObject.m_FileID, "External parent owner")
        path.append(src.objects[transform.m_GameObject.m_PathID].read().m_Name)
    return path[-1], "/".join(reversed(path))


def inventory(reference):
    rooms, scripts, version, node, pins = e._open(reference)
    identity = rooms.objects[391180].parse_monobehaviour_head().m_Script.m_PathID
    inv = json.loads(e.pinned(reference / "inventory.json", e.INVENTORY))
    names = [f"level{i}" for i in range(6)] + [f"sharedassets{i}.assets" for i in range(6)]
    names.append("resources.assets")
    rows = []
    for name in names:
        if name == e.ROOM:
            src = rooms
        else:
            rel = "SCPSL_Data/" + name
            digest, = [f["sha256"].lower() for f in inv["files"] if f["path"] == rel]
            pins[rel] = digest
            src, = UnityPy.load(e.pinned(reference / rel, digest)).files.values()
        e.guard(str(src.unity_version) == version, "Unity version mismatch")
        refs = {i for i, x in enumerate(src.externals, 1) if x.path == e.META}
        count = 0
        for obj in src.objects.values():
            if obj.type.name != "MonoBehaviour":
                continue
            head = obj.parse_monobehaviour_head()
            if head.m_Script.m_FileID not in refs or head.m_Script.m_PathID != identity:
                continue
            go, row = e._read(src, scripts, node, obj.path_id)
            row.update(source_key=f"{name}:{obj.path_id}", object=go.m_Name,
                       game_object_key=f"{name}:{head.m_GameObject.m_PathID}")
            transforms = [src.objects[c.component.m_PathID] for c in go.m_Component
                          if c.component.m_FileID == 0 and
                          src.objects[c.component.m_PathID].type.name in ("Transform", "RectTransform")]
            transform, = transforms
            tr = transform.read()
            e.guard(tr.m_GameObject.m_PathID == head.m_GameObject.m_PathID and
                    tr.m_GameObject.m_FileID == tr.m_Father.m_FileID == 0, "Owner mismatch")
            row["parent_transform_id"] = tr.m_Father.m_PathID
            for field in ("Position", "Scale", "Rotation"):
                v = getattr(tr, "m_Local" + field)
                row["local_" + field.lower()] = [getattr(v, a) for a in ("xyzw" if field == "Rotation" else "xyz")]
            row["root"], row["path"] = hierarchy(src, tr, go.m_Name)
            rows.append(row)
            count += 1
        print(name, count)
        del src
        gc.collect()
    scene, nested, groups = [], [], {}
    for row in rows:
        key = row["source_key"]
        if key.startswith("level"):
            scene.append(key)
            continue
        if row["parent_transform_id"]:
            nested.append(key)
        group = groups.setdefault(row["authored_asset_id"], dict(roots=[], copies=[]))
        group["copies" if row["parent_transform_id"] else "roots"].append(key)
    return dict(build=27538155, complete_runtime=False, inputs=pins, rows=rows,
                scene_keys=scene, nested_keys=nested, asset_groups=groups)


if __name__ == "__main__":
    root, output = map(Path, sys.argv[1:])
    raw = json.dumps(inventory(root), allow_nan=False, indent=2)
    with output.open("x", encoding="utf8") as file:
        file.write(raw)
