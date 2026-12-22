"""Check an ordinary Snowpile projection against its exact authored room owners."""
import argparse
import json
import math
from pathlib import Path


def valid_placement(row):
    if any(type(row.get(field)) is not bool for field in ("active", "active_self")):
        return False
    for field, size in (("local_position", 3), ("local_rotation", 4), ("local_scale", 3)):
        vector = row.get(field)
        if not isinstance(vector, list) or len(vector) != size:
            return False
        if not all(type(v) in (float, int) and math.isfinite(v) for v in vector):
            return False
    return True


def check(mapgen, projection):
    if projection.get("complete_runtime") is not False:
        raise ValueError("expected an ordinary, incomplete-runtime projection")
    owners = {}
    for room_key, room in mapgen["rooms"].items():
        for item in room["identities"]:
            key = item["source_key"]
            if key in owners:
                raise ValueError(f"duplicate room identity: {key}")
            owners[key] = room_key, item
    component_keys = set()
    settings_by_owner = {}
    for row in projection["nested"]:
        for component in row["components"]:
            if component["script"] != "Snowpile":
                continue
            key = row["source_key"]
            owner = owners.get(key)
            if owner is None or owner[0] != row["room_key"] or owner[1]["path"] != row["path"]:
                raise ValueError(f"unmatched Snowpile room identity: {key}")
            if not valid_placement(row) or not valid_placement(owner[1]):
                raise ValueError(f"invalid room placement types: {key}")
            if any(row[field] != owner[1][field] for field in
                   ("active", "active_self", "local_position", "local_rotation", "local_scale")):
                raise ValueError(f"room placement mismatch: {key}")
            source = component["component_source"]
            if not isinstance(source, str) or not source or source in component_keys or key in settings_by_owner:
                raise ValueError(f"duplicate or missing Snowpile source: {key}")
            settings = component["settings"]
            uses = settings.get("_remainingUses")
            regen = settings.get("_regenerate")
            duration = settings.get("_regenerationDuration")
            if (type(uses) is not int or uses < 0 or type(regen) is not bool
                    or type(duration) not in (int, float) or not math.isfinite(duration) or duration < 0):
                raise ValueError(f"invalid Snowpile settings: {key}")
            component_keys.add(source)
            settings_by_owner[key] = (uses, regen, duration)
    if not settings_by_owner:
        raise ValueError("no Snowpile components found")
    return settings_by_owner


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mapgen", type=Path)
    parser.add_argument("projection", type=Path)
    args = parser.parse_args()
    values = check(*(json.loads(path.read_bytes()) for path in (args.mapgen, args.projection)))
    print(json.dumps({"scope": "authored room owner, placement and settings only",
                      "sources": len(values), "regenerating": sum(v[1] for v in values.values()),
                      "complete_runtime": False}))
