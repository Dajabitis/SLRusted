"""Read only native component order and script references of sealed PB2 room objects."""
import argparse
import json
import math
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import authored_mirror_five as e

ROOM = 'dcb6ef47c057fea18b8c59ae028c9172147110f81945313a252ce0f89d94f4c0'


def scan(source, scripts, owner, *, record_missing=False):
    seen = set()
    rows = []
    geometry = {}
    attachments = {}

    def local(ptr):
        e.guard(ptr.m_FileID == 0 and ptr.m_PathID in source.objects, 'External or missing object')
        return source.objects[ptr.m_PathID]

    def visit(go, parent=None, expected=None, prefix=""):
        e.guard(go.type.name == 'GameObject' and go.path_id not in seen, 'Invalid hierarchy')
        seen.add(go.path_id)
        transform = None
        native = go.read()
        path = prefix + native.m_Name
        for slot in native.m_Component:
            obj = local(slot.component)
            if obj.type.name in ('Transform', 'RectTransform'):
                e.guard(transform is None and expected in (None, obj.path_id), 'Transform disagreement')
                transform = obj
            elif obj.type.name == 'MonoBehaviour':
                head = obj.parse_monobehaviour_head()
                e.guard(local(head.m_GameObject) is go, 'Component owner disagreement')
                ptr = head.m_Script
                if record_missing and not ptr.m_FileID and not ptr.m_PathID:
                    attachments[obj.path_id] = dict(path=path, enabled=bool(head.m_Enabled))
                    rows.append([obj.path_id, None, None])
                    continue
                if not ptr.m_FileID and ptr.m_PathID:
                    script = source.objects[ptr.m_PathID]
                else:
                    e.guard(1 <= ptr.m_FileID <= len(source.externals)
                        and source.externals[ptr.m_FileID - 1].path == e.META, f'Unknown script source {path} {ptr.m_FileID} {ptr.m_PathID}')
                    script = scripts.objects[ptr.m_PathID]
                e.guard(script.type.name == 'MonoScript', 'Missing script')
                cls = script.read()
                attachments[obj.path_id] = dict(path=path, enabled=bool(head.m_Enabled))
                rows.append([obj.path_id, cls.m_AssemblyName.removesuffix('.dll'),
                             '.'.join(filter(None, (cls.m_Namespace, cls.m_ClassName)))])
        e.guard(transform is not None, 'Missing transform')
        tree = transform.read()
        e.guard(local(tree.m_GameObject) is go, 'Transform owner disagreement')
        if parent is None:
            for field in ("Scale", "Position", "Rotation"):
                vector = getattr(tree, "m_Local" + field)
                values = [getattr(vector, axis) for axis in ("xyzw" if field == "Rotation" else "xyz")]
                e.guard(all(map(math.isfinite, values)), "Invalid local transform")
                geometry["local_" + field.lower()] = values
            geometry["object"] = native.m_Name
        if parent is not None:
            e.guard(local(tree.m_Father) is parent, 'Child parent disagreement')
        for ptr in tree.m_Children:
            child = local(ptr)
            e.guard(child.type.name in ('Transform', 'RectTransform'), 'Wrong child type')
            visit(local(child.read().m_GameObject), transform, child.path_id, path + "/")

    visit(source.objects[owner])
    return rows, geometry, attachments


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('reference', 'rooms', 'output'):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    rooms = json.loads(e.pinned(args.rooms, ROOM))
    source, scripts, *_ = e._open(args.reference)
    result = {}
    details = {}
    for room in rooms['rows']:
        key = room['source_key']
        rows, geometry, attachments = scan(source, scripts, int(room['game_object_key'].split(':')[1]))
        ids = [i for i, asm, name in rows if (asm, name) == ('Mirror', 'Mirror.NetworkIdentity')]
        e.guard(int(key.split(':')[1]) in ids, 'Identity missing')
        result[key] = rows
        details[key] = dict(**geometry, attachments=attachments)
    with args.output.open('x', encoding='utf8') as out:
        json.dump(dict(room_sha256=ROOM, complete_runtime=False, rows=result, details=details), out, indent=2)


if __name__ == '__main__':
    main()
