"""Add only exact stock room-clutter conflict metadata to a private collider export.

No existing rows are changed; target row indices are bound by regenerated exact
source geometry (including mesh payload), never by path or proximity alone.
"""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path

from clutter_conflicts import BLOCKER, CONNECTOR, ROOM, bind_targets, connector_targets, go_key, room_blockers, transform_of, row_bindings
from colliders import _Collector
from extract import Extractor, PREFAB_FILES
from mapgen import _key


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def indexed_signature(row, meshes):
    entry = dict(row)
    if entry["shape"] == "mesh":
        value = meshes[entry["mesh"]]
        entry["mesh"] = hashlib.sha256(json.dumps(value, sort_keys=True).encode()).hexdigest()
    return json.dumps(entry, sort_keys=True, separators=(",", ":"), allow_nan=False)


def bind_existing(old, old_meshes, fresh, fresh_meshes, targets):
    if len(old) != len(fresh):
        raise ValueError("connector source collider count changed")
    old_signatures = [indexed_signature(row, old_meshes) for row in old]
    new_signatures = [indexed_signature(row, fresh_meshes) for row in fresh]
    # The importer uses exact row indices. Require a unique exact binding of every
    # marked collider; preserve the base ordering, not a regenerated row index.
    if sorted(old_signatures) != sorted(new_signatures):
        raise ValueError("connector source collider geometry or identity changed")
    result = []
    for target in targets:
        indices = []
        for i in target["collider_indices"]:
            matches = [j for j, sig in enumerate(old_signatures) if sig == new_signatures[i]]
            if len(matches) != 1:
                raise ValueError("ambiguous exact target collider row")
            indices.extend(matches)
        result.append({**target, "collider_indices": sorted(indices), "row_bindings": row_bindings(old, sorted(indices))})
    return result


def extract(ex, base):
    rooms, connectors, blockers = {}, {}, []
    env = ex.load(*PREFAB_FILES)
    for _, reader, script in ex.monobehaviours(env, {ROOM, CONNECTOR, BLOCKER}):
        go = ex.game_object(reader)
        if go is None:
            continue
        if script == ROOM:
            key = "room:" + _key(reader)
            if key in base["prefabs"]:
                rooms[go_key(go)] = (key, go)
        elif script == CONNECTOR:
            key = "connector:" + go.m_Name
            if key in base["prefabs"]:
                if key in connectors:
                    raise ValueError(f"duplicate connector source {key}")
                connectors[key] = go
        else:
            blockers.append((reader, go))
    grouped = {}
    for reader, go in blockers:
        t = transform_of(go)
        while True:
            k = go_key(t.m_GameObject.read())
            if k in rooms:
                grouped.setdefault(k, []).append(reader)
                break
            if not t.m_Father:
                break
            t = t.m_Father.read()
    result = {"room_blockers": {}, "connector_targets": {}, "unresolved_connectors": []}
    for k, entries in grouped.items():
        name, room = rooms[k]
        values = room_blockers(ex, room, entries)
        if values:
            result["room_blockers"][name] = values
    for name, go in connectors.items():
        try:
            marks, targets = connector_targets(ex, go)
            collector = _Collector(ex)
            fresh = collector.prefab(go, clutter_marks=marks)
            bound = bind_targets(fresh, targets)
            if not bound:
                continue
            result["connector_targets"][name] = bind_existing(base["prefabs"][name], base["meshes"], fresh,
                                                                 collector.meshes, bound)
        except ValueError as error:
            result["unresolved_connectors"].append({"prefab": name, "reason": str(error)})
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("dedicated_data", type=Path)
    parser.add_argument("base_colliders", type=Path)
    parser.add_argument("destination", type=Path)
    parser.add_argument("--base-sha256", required=True)
    args = parser.parse_args()
    if digest(args.base_colliders) != args.base_sha256.lower():
        raise ValueError("base collider SHA mismatch")
    if args.destination.resolve() == args.base_colliders.resolve() or args.destination.exists():
        raise ValueError("choose a separate new destination")
    base = json.loads(args.base_colliders.read_bytes())
    if "clutter_conflicts" in base:
        raise ValueError("base already contains clutter metadata")
    metadata = extract(Extractor(args.dedicated_data), base)
    if not metadata["room_blockers"] or not metadata["connector_targets"]:
        raise ValueError("no exact room blockers/connector targets recovered")
    base["clutter_conflicts"] = metadata
    with args.destination.open("x", encoding="utf-8", newline="\n") as out:
        json.dump(base, out, ensure_ascii=False, indent=2, allow_nan=False)
        out.write("\n")
    print(f"room_prefabs={len(metadata['room_blockers'])} blockers={sum(map(len,metadata['room_blockers'].values()))}")
    print(f"connector_prefabs={len(metadata['connector_targets'])} targets={sum(map(len,metadata['connector_targets'].values()))}")
    for entry in metadata["unresolved_connectors"]:
        print(f"retained unverified connector: {entry}")
    print(f"sha256={digest(args.destination)}")


if __name__ == "__main__":
    main()