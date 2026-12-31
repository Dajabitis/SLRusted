"""Add only authored PersonnelLocker tables/animations to an existing private PB2 world.

Reads stock local Dedicated assets, matches the existing five structure and identity
roots by asset id and prefab, and writes a new overlay. Never writes to the input
bundle or game installation. No extracted game data is committed.
"""
from __future__ import annotations

import argparse
import json
from pathlib import Path

from extract import Extractor, PREFAB_FILES
from locker_anim import _chambers
from mapgen import _asset_id_and_door, _locker

SCRIPT = "MapGeneration.Distributors.PersonnelLocker"


def enrich(ex, mapgen, identities, locker_anim):
    target = {}
    for entry in mapgen["structures"]["templates"]:
        if entry["script"] == SCRIPT:
            key = (entry["prefab"], entry["asset_id"])
            if key in target:
                raise ValueError(f"duplicate PersonnelLocker template: {key}")
            target[key] = entry
    if len(target) != 5:
        raise ValueError(f"expected five PB2 PersonnelLocker templates, got {len(target)}")
    identities_by_key = {
        (i["object"], i["asset_id"]): i for i in identities["prefabs"]
        if any(b["script"] == SCRIPT for b in i["behaviours"])
    }
    if set(identities_by_key) != set(target):
        raise ValueError("PersonnelLocker identity/structure mismatch")
    by_name = {}
    for entry in locker_anim["prefabs"]:
        if entry["object"] in by_name:
            raise ValueError(f"ambiguous animation object: {entry['object']}")
        by_name[entry["object"]] = entry
    seen = set()
    for file, obj, _ in ex.monobehaviours(ex.load(*PREFAB_FILES), {SCRIPT}):
        go = ex.game_object(obj)
        if go is None:
            continue
        asset_id, _ = _asset_id_and_door(ex, go)
        key = (go.m_Name, asset_id)
        if key not in target or key in seen:
            raise ValueError(f"unexpected/duplicate PersonnelLocker source: {key}")
        seen.add(key)
        locker = _locker(ex, go)
        data = locker["personnel"]
        if len(locker["chambers"]) != 2 or not data["loots"]:
            raise ValueError(f"incomplete PersonnelLocker data: {key}")
        if any(not c["has_animator"] or not c["spawn_on_first_opening"] or c["required_permissions"]
               or c["animation_time"] != 1.0 or not c["spawnpoint"] for c in locker["chambers"]):
            raise ValueError(f"unexpected PB2 chamber contract: {key}")
        ident = identities_by_key[key]
        if sorted(c["collider_id"] for c in ident["colliders"]) != [0, 1]:
            raise ValueError(f"missing chamber colliders: {key}")
        if target[key]["locker"] not in (None, locker):
            raise ValueError(f"refusing to overwrite differing existing locker data: {key}")
        target[key]["locker"] = locker
        chambers = _chambers(ex, go)
        chamber_paths = {c["path"] for c in locker["chambers"]}
        # Animation paths are relative to the locker root, authored chamber data
        # includes the prefab name. Both must account for Door and Drawer.
        animation_paths = {c["path"] for c in chambers}
        if len(chambers) != 2 or {
            p.removeprefix(go.m_Name + "/") for p in chamber_paths
        } != {p.removeprefix(go.m_Name + "/") for p in animation_paths}:
            raise ValueError(f"missing authored PersonnelLocker animations: {key}")
        entry = {"object": go.m_Name, "file": file.name, "chambers": chambers}
        if go.m_Name in by_name and by_name[go.m_Name] != entry:
            raise ValueError(f"refusing to overwrite differing animation: {key}")
        if go.m_Name not in by_name:
            locker_anim["prefabs"].append(entry)
        print(f"{key}: owner={data['owner']}, chambers={len(chambers)}, bundles={len(data['loots'])}")
    if seen != set(target):
        raise ValueError(f"missing source roots: {set(target) - seen}")
    return len(seen)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("dedicated_data", type=Path)
    parser.add_argument("base_world", type=Path)
    parser.add_argument("output_world", type=Path)
    args = parser.parse_args()
    base = args.base_world.resolve()
    out = args.output_world.resolve()
    if base == out or out.is_relative_to(base):
        raise ValueError("choose a separate, new output directory")
    mapgen, identities, anims = (
        json.loads((base / name).read_text(encoding="utf-8-sig"))
        for name in ("mapgen.json", "identities.json", "locker_anim.json")
    )
    ex = Extractor(args.dedicated_data)
    count = enrich(ex, mapgen, identities, anims)
    out.mkdir(parents=True, exist_ok=False)
    for name, value in (("mapgen.json", mapgen), ("locker_anim.json", anims)):
        with (out / name).open("x", encoding="utf-8") as file:
            json.dump(value, file, indent=1, allow_nan=False)
    print(f"added or verified only {count} matched authored PersonnelLocker entries")


if __name__ == "__main__":
    main()
