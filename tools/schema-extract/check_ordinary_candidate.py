"""Read-only preflight: compare a sanctioned PB2 schema to confirmed ordinary source values.

A passing result is *not* full schema admission, provenance authentication, or a startup test.
"""

import argparse
import hashlib
import json
from pathlib import Path
import re
import struct

FRAGMENT = "1c602818de724aaf9ef012f6fdfebaef9a3b47d6cd2ebb43c28c095906d411a2"
FAMILIES = {"messages": list, "behaviours": list, "writers": dict, "generated_writers": dict}


def fail_duplicates(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError("duplicate JSON key")
        result[key] = value
    return result


def checked_json(path, expected):
    if not re.fullmatch(r"[a-fA-F0-9]{64}", expected):
        raise ValueError("invalid expected SHA-256")
    raw = path.read_bytes()
    if hashlib.sha256(raw).hexdigest() != expected.lower():
        raise ValueError("input SHA-256 does not match the independently supplied pin")
    def invalid_number(_):
        raise ValueError("invalid JSON number")
    return json.loads(raw, object_pairs_hook=fail_duplicates, parse_constant=invalid_number)


def same_json(a, b):
    # Preserve type distinctions, particularly true versus 1 in numeric enum/holiday fields.
    return json.dumps(a, sort_keys=True, allow_nan=False) == json.dumps(b, sort_keys=True, allow_nan=False)


def envelope_is_well_typed(name, value):
    # Check generic DTO shape, not individual game identities or writer implementations.
    def string(v):
        return isinstance(v, str) and bool(v)
    if name == "messages":
        return all(isinstance(row, dict) and string(row.get("name"))
                   and type(row.get("id")) is int and 0 <= row["id"] <= 65535 for row in value)
    if name == "behaviours":
        return all(isinstance(row, dict) and string(row.get("name"))
                   and type(row.get("is_abstract")) is bool and type(row.get("overrides_on_serialize")) is bool
                   and all(isinstance(row.get(k), list) and all(isinstance(entry, dict) for entry in row[k])
                           for k in ("sync_vars", "sync_objects", "remote_calls"))
                   for row in value)
    if name == "writers":
        return all(string(k) and string(v) for k, v in value.items())
    return all(string(k) and isinstance(steps, list)
               and all(isinstance(step, dict) and string(step.get("call")) for step in steps)
               for k, steps in value.items())


def observed_game_version(fragment):
    if (fragment.get("format") != "slrusted-ordinary-schema-fragment-v2"
            or fragment.get("complete_runtime") is not False):
        raise ValueError("expected the pinned partial ordinary schema v2 receipt")
    stock = fragment["stock_observations"]
    octets = stock["version_bytes"]
    if (not isinstance(octets, list) or len(octets) != 3
            or not all(type(n) is int and 0 <= n <= 255 for n in octets)):
        raise ValueError("invalid observed stock version bytes")
    version = ".".join(map(str, octets))
    if stock["game_version"] != version:
        raise ValueError("observed stock version does not match the recorded bytes")
    return version


def check(candidate, expected, game_version):
    if not isinstance(candidate, dict) or ("complete_runtime" in candidate and candidate["complete_runtime"] is not True):
        raise ValueError("candidate is not a stock schema or declares itself partial")
    if candidate.get("game_version") != game_version:
        raise ValueError(f"incompatible game_version (observed stock version: {game_version}; build evidence is separate)")
    for name, kind in FAMILIES.items():
        collection = candidate.get(name)
        if not isinstance(collection, kind) or not collection or not envelope_is_well_typed(name, collection):
            raise ValueError(f"{name}: required, nonempty stock family unavailable")
    # Do not inspect or report private/authentication fields. Check only the ordinary projections.
    by_name = {}
    ordinary_short_names = {row["name"].rsplit(".", 1)[-1] for row in expected["enums"]}
    resolved = set()
    for row in candidate.get("enums", []):
        name = row["name"]
        if not isinstance(name, str) or not name:
            raise ValueError("invalid enum declaration name")
        short = name.rsplit(".", 1)[-1]
        if short in ordinary_short_names:
            if short in resolved:
                raise ValueError("ambiguous ordinary enum short name")
            resolved.add(short)
        if name in by_name:
            raise ValueError("ambiguous enum definition")
        by_name[name] = row["values"]
    for row in expected["enums"]:
        values = by_name.get(row["name"])
        if not isinstance(values, list) or not same_json(
            [{k: entry[k] for k in ("name", "value")} for entry in values], row["values"]
        ):
            raise ValueError("qualified ordinary enum name/value/order mismatch")
    for section in ("item_weights", "holiday_items"):
        actual = candidate.get(section)
        if not isinstance(actual, dict):
            raise ValueError(f"{section}: missing ordinary rule dictionary")
        for key, rule in expected[section].items():
            v = actual.get(key)
            if not isinstance(v, dict):
                raise ValueError(f"{section}: qualified ordinary rule missing")
            projected = {k: v.get(k) for k in rule}
            reference = dict(rule)
            if section == "item_weights" and "value" in rule:
                # The stock reader uses f32; integer vs fractional spelling is not semantic.
                for record in (projected, reference):
                    value = record["value"]
                    if type(value) not in (int, float):
                        raise ValueError("constant item weight is not a JSON number")
                    try:
                        record["value"] = struct.pack("<f", value).hex()
                    except (OverflowError, struct.error):
                        raise ValueError("constant item weight is outside the Rust f32 domain") from None
            if not same_json(projected, reference):
                raise ValueError(f"{section}: qualified ordinary rule mismatch")
    effects = candidate.get("status_effects")
    if not isinstance(effects, dict):
        raise ValueError("status_effects: missing dictionary")
    for name, rule in expected["status_effects"].items():
        if name not in effects:
            raise ValueError("qualified ordinary effect missing")
        actual = effects[name]
        if rule is None:
            if actual is not None:
                raise ValueError("unconditional effect does not match stock DTO")
        elif not isinstance(actual, dict) or not same_json(actual.get("holidays"), rule["holidays"]):
            raise ValueError("seasonal effect missing or misrepresented")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("sanctioned_schema", type=Path)
    parser.add_argument("ordinary_fragment", type=Path)
    parser.add_argument("--approved-sha256", required=True, help="from a trusted, independent PB2 handoff")
    args = parser.parse_args()
    try:
        fragment = checked_json(args.ordinary_fragment, FRAGMENT)
        game_version = observed_game_version(fragment)
        candidate = checked_json(args.sanctioned_schema, args.approved_sha256)
        check(candidate, fragment["sections"], game_version)
    except (OSError, ValueError, KeyError, TypeError) as err:
        parser.exit(1, f"NOT ADMITTED: {err}\n")
    print("MATCH: pinned ordinary PB2 fields and four nonempty family envelopes only.")
    print("Full runtime / network catalogue completeness / public provenance / client parity: NOT TESTED.")


if __name__ == "__main__":
    main()
