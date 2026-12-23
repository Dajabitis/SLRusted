"""Project verified PB2 gameplay records into the ordinary Rust schema DTOs, not a server schema."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import tempfile

VERSION = "15.0.0-public-beta-2-78f82a89"
BUILD = 27538155
INVENTORY = "806784f116f23433e70e079418ac9c6216af2b4dbf5f7b1cf153b91d052ebd2e"
VERSION_EVIDENCE = "455cd12d4d53b10cf619a8ec1b5c3de724248ebfcc2a2658cce619ca4adea340"
METADATA = "466b070b9f08e75a7ac6f9e49df857b09a6151ffd70fb1c141814f15a74d6e23"
ITEM_RULES = "c9423241f4ff2e4da1bc3a7549d07affa8709662b837f6ada71cec0e6edea61d"
FILENAME = "pb2-ordinary-schema-fragment.json"


def pinned_input(path, expected):
    data = path.read_bytes()
    if hashlib.sha256(data).hexdigest() != expected:
        raise ValueError(f"{path.name}: bytes differ from the qualified PB2 input")
    return json.loads(data)


def effect_dto(row, known_holidays):
    if row.get("present") is not True or row.get("supported") is not True:
        raise ValueError("unavailable effect metadata cannot describe an active effect")
    if set(row) == {"present", "supported"}:
        return None  # Rust: Some(None) means an ordinary non-holiday effect.
    if set(row) != {"present", "supported", "holiday_rule"}:
        raise ValueError("unrecognized effect record")
    rule = row["holiday_rule"]
    if not isinstance(rule, dict) or rule.get("source") != "code":
        raise ValueError("a seasonal effect needs an observed explicit holiday rule")
    holidays = rule.get("holidays")
    if not isinstance(holidays, list) or not holidays or any(
        type(n) is not int or n not in known_holidays for n in holidays
    ):
        raise ValueError("missing or unrecognized seasonal effect holiday")
    return {"holidays": holidays}


def keyed_enums(records):
    result = {}
    for record in records:
        name = record["name"]
        if name in result:
            raise ValueError(f"duplicate enum: {name}")
        # Keep declaration order, numeric aliases and signed sentinels.
        result[name] = [{"name": v["name"], "value": v["value"]} for v in record["values"]]
    return result


def make_fragment(metadata, items):
    for obj in (metadata, items):
        if (obj["game_version"], obj["source_inventory_sha256"].lower()) != (VERSION, INVENTORY):
            raise ValueError("mismatched PB2 reference")
    if (metadata["steam_build_id"] != BUILD or metadata["complete_runtime"] is not False
            or metadata["unavailable"] != [] or metadata["version_evidence_sha256"].lower() != VERSION_EVIDENCE):
        raise ValueError("metadata version or scope mismatch")
    if items["scope"] != "ordinary-items-only; not full production schema":
        raise ValueError("unexpected item-rule source")

    enums = keyed_enums(metadata["enums"])
    for name, values in keyed_enums(items["enums"]).items():
        if enums.get(name) != values:
            raise ValueError(f"enum sources disagree: {name}")
    for name, rule in metadata["item_weights"].items():
        if items["item_weights"].get(name) != rule:
            raise ValueError(f"weight sources disagree: {name}")
    if items["holiday_items"] != metadata["holiday_items"]:
        raise ValueError("holiday-item sources disagree")
    holiday_ids = {v["value"] for v in enums["MapGeneration.Holidays.HolidayType"]}
    return {
        "format": "slrusted-ordinary-schema-fragment-v1",
        "complete_runtime": False,
        "provenance": {
            "build_label": VERSION, "steam_build_id": BUILD, "reference_inventory_sha256": INVENTORY,
            "version_evidence_sha256": VERSION_EVIDENCE, "metadata_sha256": METADATA, "items_sha256": ITEM_RULES,
        },
        "sections": {
            "enums": [{"name": name, "values": values} for name, values in enums.items()],
            "item_weights": {
                name: {k: v for k, v in rule.items() if k in ("kind", "declared_in", "value", "field")}
                for name, rule in items["item_weights"].items()
            },
            "holiday_items": {
                name: {k: v for k, v in rule.items() if k in ("source", "field", "holidays")}
                for name, rule in items["holiday_items"].items()
            },
            "status_effects": {name: effect_dto(row, holiday_ids) for name, row in metadata["status_effects"].items()},
        },
    }


def export(metadata, items, directory):
    result = make_fragment(pinned_input(metadata, METADATA), pinned_input(items, ITEM_RULES))
    data = (json.dumps(result, indent=2, ensure_ascii=False, allow_nan=False) + "\n").encode("utf-8")
    target = directory / FILENAME
    # Publish only a complete file, and never replace an existing observation.
    with tempfile.NamedTemporaryFile(dir=directory, delete=False) as staging:
        tmp = Path(staging.name)
        try:
            staging.write(data)
            staging.flush()
            os.fsync(staging.fileno())
        except BaseException:
            staging.close()
            tmp.unlink()
            raise
    try:
        os.link(tmp, target)
    finally:
        tmp.unlink()
    return target, hashlib.sha256(data).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("metadata", type=Path, help="qualified 12-enum ordinary-gameplay-metadata.json")
    parser.add_argument("items", type=Path, help="qualified 33-rule ordinary items schema projection")
    parser.add_argument("private_directory", type=Path, help="existing private output directory")
    args = parser.parse_args()
    try:
        target, digest = export(args.metadata, args.items, args.private_directory)
    except (OSError, ValueError, KeyError) as err:
        parser.exit(1, f"PB2 ordinary fragment refused: {err}\n")
    print(f"{target}\nsha256={digest}\ncomplete_runtime=false")


if __name__ == "__main__":
    main()
