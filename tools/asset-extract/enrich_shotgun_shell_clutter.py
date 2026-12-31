"""Project exact stock GunShotgun cosmetic shell callbacks into a separate items.json.

The pinned source items file is not modified and the destination must not exist.
Output is a local/private game data artifact, not for Git.
"""

from __future__ import annotations

import argparse
import copy
import hashlib
import json
from pathlib import Path

from extract import Extractor
from items import item_prefabs, shotgun_shell_clutter

FIELD = "server_shell_clutter"
PUMP = "InventorySystem.Items.Firearms.Modules.PumpActionModule"
UID = "<UniqueComponentId>k__BackingField"


def digest(path: Path) -> str:
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def enrich(document: dict, data_dir: Path) -> tuple[int, list[list[int]]]:
    entries = [item for item in document["items"] if item.get("prefab") == "GunShotgun"]
    if len(entries) != 1:
        raise ValueError("base items must contain exactly one GunShotgun")
    base = entries[0]
    modules = base["firearm"]["subcomponents"]

    ex = Extractor(data_dir)
    stock = [
        (reader, tree)
        for reader, _, tree in item_prefabs(ex)
        if tree and tree.get("ItemTypeId") == base["item_type"]
    ]
    if len(stock) != 1 or ex.game_object(stock[0][0]).m_Name != "GunShotgun":
        raise ValueError("different source prefab or item type")
    reader, tree = stock[0]
    sub = [ex.pptr(reader, ref).deref() for ref in tree["<AllSubcomponents>k__BackingField"]]
    scripts = [ex.script_name(module) for module in sub]
    if scripts != [module["script"] for module in modules] or scripts.count(PUMP) != 1:
        raise ValueError("base and vanilla module order differ")
    action = scripts.index(PUMP)
    raw_fields = ex.typetree(sub[action], PUMP)
    base_fields = modules[action]["fields"]
    if (
        raw_fields is None
        or raw_fields.get(UID) != base_fields.get(UID)
        or raw_fields.get("_numberOfBarrels") != base_fields.get("_numberOfBarrels")
        or FIELD in base_fields
    ):
        raise ValueError("pump template differs or field is already present")
    sub_by_path = {
        (module.assets_file.name, module.path_id): (idx, script, None)
        for idx, (module, script) in enumerate(zip(sub, scripts))
    }
    slots = shotgun_shell_clutter(ex, sub[action], raw_fields, sub_by_path)
    if not slots or not all(slots):
        raise ValueError("missing or unsupported authored shell callbacks")
    for idx in set(sum(slots, [])):
        raw_target = ex.typetree(sub[idx], scripts[idx])
        if not raw_target or raw_target.get(UID) != modules[idx]["fields"].get(UID):
            raise ValueError("clutter binding differs from the base items data")
    base_fields[FIELD] = slots
    return action, slots


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("scpsl_data", type=Path)
    parser.add_argument("base_items", type=Path)
    parser.add_argument("destination", type=Path)
    parser.add_argument("--base-sha256", required=True, help="exact SHA-256 of the admitted base")
    args = parser.parse_args()
    base_sha = digest(args.base_items)
    if base_sha != args.base_sha256.lower():
        raise ValueError(f"base SHA-256 mismatch (observed {base_sha})")
    if args.destination.resolve() == args.base_items.resolve() or args.destination.exists():
        raise ValueError("the destination must be a new separate file")
    original = json.loads(args.base_items.read_bytes())
    projected = copy.deepcopy(original)
    action, slots = enrich(projected, args.scpsl_data)
    # Assert semantic add-only and serialize the complete original structure
    # (including all other items and firearm animation data).
    patched = next(item for item in projected["items"] if item["prefab"] == "GunShotgun")
    fields = patched["firearm"]["subcomponents"][action]["fields"]
    fields.pop(FIELD)
    if projected != original:
        raise RuntimeError("projection introduced unrelated changes")
    fields[FIELD] = slots
    with args.destination.open("x", encoding="utf-8", newline="\n") as out:
        json.dump(projected, out, ensure_ascii=False, indent=2, allow_nan=False)
        out.write("\n")
    print(f"base_sha256={base_sha}")
    print(f"profile=GunShotgun pump_sync_id={action} shell_slots={slots}")
    print(f"destination_sha256={digest(args.destination)}")


if __name__ == "__main__":
    main()
