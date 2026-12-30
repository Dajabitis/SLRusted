"""Scoped authored gameplay settings for the Surface Emergency Generator.

This projection has no full-template or schema generation. Only six explicit
gameplay values are copied. Source component IDs are local asset provenance.
"""
from __future__ import annotations

import copy
import math

SCRIPT = "MapGeneration.Distributors.EmergencyGenerator"
TIMINGS = (
    "_deniedCooldownTime",
    "_doorToggleCooldownTime",
    "_unlockCooldownTime",
    "_leverDelay",
    "_postWarheadActivationTimeSeconds",
)
FIELDS = ("_requiredPermission", *TIMINGS)


def settings_from_tree(tree: dict) -> dict:
    missing = [key for key in FIELDS if key not in tree]
    if missing:
        raise ValueError("Missing authored generator settings: " + ", ".join(missing))
    permission = tree["_requiredPermission"]
    if type(permission) is not int or not 0 <= permission <= 65535:
        raise ValueError("Invalid authored gameplay permission value")
    result = {"_requiredPermission": permission}
    for key in TIMINGS:
        value = tree[key]
        if type(value) not in (int, float) or not math.isfinite(value) or value < 0:
            raise ValueError("Invalid authored generator timing: " + key)
        result[key] = value
    return result


def collider_proofs(colliders, owner_name):
    """Use only the exact generator's authored collider ownership and position."""
    rows = []
    paths = set()
    for collider in colliders:
        target = collider.get("target") or {}
        if target.get("script") != SCRIPT:
            continue
        path = collider["path"]
        point = collider["point"]
        cid = collider["collider_id"]
        if (target.get("object") != owner_name or target.get("same_identity_root") is not True
                or not path.startswith(owner_name + "/") or path in paths
                or type(cid) is not int or cid not in (0, 1)
                or len(point) != 3 or not all(type(v) in (int, float) and math.isfinite(v) for v in point)):
            raise ValueError("Invalid authored generator collider ownership")
        paths.add(path)
        rows.append({"collider_id": cid, "path": path, "point": point, "same_identity_root": True})
    if sum(c["collider_id"] == 1 for c in rows) != 1 or not any(c["collider_id"] == 0 for c in rows):
        raise ValueError("Incomplete authored generator collider cohort")
    return sorted(rows, key=lambda row: row["path"])


def extract_emergency_generator_settings(ex, files: list[str], collider_reader=None) -> dict:
    """Read only the exact generator class; fail rather than guess a value."""
    if collider_reader is None:
        from identities import _colliders as collider_reader
    rows = []
    seen = set()
    for sf, obj, script in ex.monobehaviours(ex.load(*files), {SCRIPT}):
        if script != SCRIPT:
            raise ValueError("Unexpected generator class")
        tree = ex.typetree(obj, script)
        if tree is None:
            raise ValueError("Generator type tree unavailable")
        owner = ex.game_object(obj)
        if owner is None or not isinstance(owner.m_Name, str) or not owner.m_Name:
            raise ValueError("Generator owner missing")
        key = (sf.name, obj.path_id)
        if key in seen:
            raise ValueError("Duplicate generator component")
        seen.add(key)
        rows.append({
            "file": sf.name,
            "object": owner.m_Name,
            "component_path_id": obj.path_id,
            "settings": settings_from_tree(tree),
            "colliders": collider_proofs(collider_reader(ex, owner), owner.m_Name),
        })
    if not rows:
        raise ValueError("No authored EmergencyGenerator components found")
    rows.sort(key=lambda row: (row["file"], row["object"], row["component_path_id"]))
    return {"scope": SCRIPT, "complete_runtime": False, "generators": rows}


def apply_settings(identities: dict, projection: dict) -> tuple[dict, int]:
    """Fill only absent ordinary settings in matching existing local templates.

    No identity, schema, synchronization or new collider is generated.
    Existing contradictory settings or ambiguous authored rows fail closed.
    """
    if projection.get("scope") != SCRIPT or projection.get("complete_runtime") is not False:
        raise ValueError("Unexpected ordinary generator projection")
    by_owner = {}
    for row in projection["generators"]:
        key = (row["file"], row["object"])
        if set(row["settings"]) != set(FIELDS):
            raise ValueError("Unexpected settings fields")
        settings = settings_from_tree(row["settings"])
        proof = collider_proofs([
            {**c, "target": {"script": SCRIPT, "object": row["object"],
                           "same_identity_root": c.get("same_identity_root")}}
            for c in row["colliders"]
        ], row["object"])
        value = (settings, proof)
        if key in by_owner and by_owner[key] != value:
            raise ValueError("Conflicting authored generator settings or colliders")
        by_owner[key] = value
    result = copy.deepcopy(identities)
    matched = 0
    for family in ("scene", "prefabs", "nested"):
        for owner in result[family]:
            for behaviour in owner["behaviours"]:
                if behaviour["script"] != SCRIPT:
                    continue
                key = (owner.get("file"), owner.get("object"))
                if key not in by_owner or behaviour.get("path") != owner.get("object"):
                    raise ValueError("Generator template has no exact authored owner match")
                matches = sum(b["script"] == SCRIPT for b in owner["behaviours"])
                if matches != 1:
                    raise ValueError("Ambiguous generator template")
                settings = behaviour["settings"]
                if not isinstance(settings, dict):
                    raise ValueError("Invalid generator settings container")
                authored, proof = by_owner[key]
                for name, value in authored.items():
                    if name in settings and settings[name] != value:
                        raise ValueError("Existing generator setting conflicts: " + name)
                    settings.setdefault(name, value)
                by_path = {c["path"]: c for c in proof}
                seen = set()
                for collider in owner["colliders"]:
                    target = collider.get("target") or {}
                    if target.get("script") != SCRIPT:
                        continue
                    path = collider["path"]
                    expected = by_path.get(path)
                    point = collider["point"]
                    if (expected is None or path in seen or target.get("object") != owner["object"]
                            or collider["collider_id"] != expected["collider_id"]
                            or len(point) != 3 or not all(math.isclose(a, b, rel_tol=1e-6, abs_tol=1e-5)
                                                       for a, b in zip(point, expected["point"], strict=True))
                            or ("same_identity_root" in target and target["same_identity_root"] is not True)):
                        raise ValueError("Existing generator collider differs from authored proof")
                    seen.add(path)
                    target["same_identity_root"] = True
                if seen != set(by_path):
                    raise ValueError("Incomplete existing generator collider cohort")
                matched += 1
    if not matched:
        raise ValueError("No matching existing generator template")
    return result, matched


def main():
    """Apply the ordinary sidecar to a new local copy only."""
    import argparse
    import hashlib
    import json
    from pathlib import Path

    parser = argparse.ArgumentParser(description=main.__doc__)
    parser.add_argument("--apply", action="store_true", required=True)
    parser.add_argument("identities", type=Path)
    parser.add_argument("projection", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    if args.output.exists() or args.output.is_symlink():
        raise ValueError("Output must be new; never overwrite existing identities")

    def unique(pairs):
        obj = {}
        for key, val in pairs:
            if key in obj:
                raise ValueError("Duplicate JSON key")
            obj[key] = val
        return obj

    source = args.identities.read_bytes()
    projection = args.projection.read_bytes()
    derivative, matched = apply_settings(
        json.loads(source, object_pairs_hook=unique),
        json.loads(projection, object_pairs_hook=unique),
    )
    encoded = (json.dumps(derivative, indent=1, allow_nan=False) + "\n").encode("utf-8")
    with args.output.open("xb") as file:
        file.write(encoded)
    print(json.dumps({
        "classification": "local ordinary generator settings overlay; no independent admission",
        "templates_matched": matched,
        "input_sha256": hashlib.sha256(source).hexdigest(),
        "projection_sha256": hashlib.sha256(projection).hexdigest(),
        "output_sha256": hashlib.sha256(encoded).hexdigest(),
    }))


if __name__ == "__main__":
    main()
