"""Add confirmed stock reader IDs to an admitted local collider export.

Produces a separate private data file with one additive field. No proximity,
names-only guesses, or edits to original colliders.json.
"""
from __future__ import annotations

import argparse
import copy
import hashlib
import json
from pathlib import Path

from colliders import KEYCARD_BUTTON_SCRIPTS, SHAPES, _transform_of, keycard_reader_id
from extract import Extractor
from mapgen import _key


def digest(path: Path) -> str:
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def stock_readers(data_dir: Path) -> dict[tuple[str, str], tuple[int, str, int]]:
    ex = Extractor(data_dir)
    env = ex.load("resources.assets", "sharedassets2.assets")
    result = {}
    for _, reader, _ in ex.monobehaviours(env, KEYCARD_BUTTON_SCRIPTS):
        go = ex.game_object(reader)
        if go is None:
            continue
        colliders = [
            comp.component.deref() for comp in go.m_Component
            if comp.component.deref().type.name in SHAPES
        ]
        # Stock PB2 has precisely one solid collider per reader.
        if len(colliders) != 1:
            continue
        collider = colliders[0].read()
        if getattr(collider, "m_IsTrigger", False) or not getattr(collider, "m_Enabled", True):
            continue
        transform = _transform_of(go)
        path = [go.m_Name]
        identity_source = None
        while transform is not None:
            parent = transform.m_GameObject.read()
            identities = [
                comp.component.deref() for comp in parent.m_Component
                if comp.component.deref().type.name == "MonoBehaviour"
                and ex.script_name(comp.component.deref()) == "Mirror.NetworkIdentity"
            ]
            if len(identities) == 1:
                identity_source = _key(identities[0])
                break
            if identities or not transform.m_Father:
                break
            transform = transform.m_Father.read()
            path.append(transform.m_GameObject.read().m_Name)
        if identity_source is None:
            continue
        collider_id = keycard_reader_id(ex, go, identity_source)
        if collider_id is None:
            continue
        key = (identity_source, "/".join(reversed(path)))
        shape = colliders[0].type.name
        if key in result:
            raise ValueError(f"duplicate exact reader identity/path: {key}")
        result[key] = (collider_id, shape, go.m_Layer)
    return result


def enrich(document: dict, reader_metadata: dict) -> int:
    shapes = {"BoxCollider":"box","SphereCollider":"sphere","CapsuleCollider":"capsule",
              "MeshCollider":"mesh","TerrainCollider":"terrain"}
    added = 0
    for colliders in document["prefabs"].values():
        for collider in colliders:
            if "keycard_reader" in collider:
                raise ValueError("base already contains reader markers")
            if collider.get("trigger") or not collider.get("identity_source") or not collider.get("identity"):
                continue
            parent_path = collider["identity"]
            path = collider["path"]
            if path != parent_path and not path.startswith(parent_path + "/"):
                continue
            relative = parent_path.rsplit("/", 1)[-1] + path[len(parent_path):]
            key = (collider["identity_source"], relative)
            evidence = reader_metadata.get(key)
            if evidence is None:
                continue
            collider_id, shape, layer = evidence
            if shape not in shapes or collider["shape"] != shapes[shape] or collider["layer"] != layer:
                raise ValueError(f"reader shape/layer changed: {key}")
            collider["keycard_reader"] = collider_id
            added += 1
    if not added:
        raise ValueError("no exact reader matches in admitted collider data")
    return added


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("scpsl_data", type=Path)
    parser.add_argument("base_colliders", type=Path)
    parser.add_argument("destination", type=Path)
    parser.add_argument("--base-sha256", required=True)
    args = parser.parse_args()
    base_sha = digest(args.base_colliders)
    if base_sha != args.base_sha256.lower():
        raise ValueError(f"base SHA-256 mismatch (observed {base_sha})")
    if args.destination.resolve() == args.base_colliders.resolve() or args.destination.exists():
        raise ValueError("destination must be a new separate file")
    original = json.loads(args.base_colliders.read_bytes())
    projected = copy.deepcopy(original)
    metadata = stock_readers(args.scpsl_data)
    added = enrich(projected, metadata)
    checked = copy.deepcopy(projected)
    removed = 0
    for colliders in checked["prefabs"].values():
        for collider in colliders:
            if "keycard_reader" in collider:
                collider.pop("keycard_reader")
                removed += 1
    if removed != added or checked != original:
        raise ValueError("non-additive change")
    with args.destination.open("x", encoding="utf-8", newline="\n") as out:
        json.dump(projected, out, ensure_ascii=False, indent=2, allow_nan=False)
        out.write("\n")
    print(f"base_sha256={base_sha}")
    print(f"exact_stock_readers={len(metadata)} marked_colliders={added}")
    print(f"destination_sha256={digest(args.destination)}")


if __name__ == "__main__":
    main()
