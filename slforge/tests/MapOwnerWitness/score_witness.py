"""Read-only scoring of the Map owner-command witness (never launches a process)."""
import argparse
import hashlib
import json
from pathlib import Path
import re


EXPECTED = ("enable", "before", "after", "disable")


def need(condition, reason):
    if not condition:
        raise ValueError(reason)


def score(log, sdk, pin):
    raw = log.read_text(encoding="utf-8-sig")
    rows = [json.loads(line.split("SLFORGE_MAP_OWNER:", 1)[1])
            for line in raw.splitlines() if "SLFORGE_MAP_OWNER:" in line]
    need(tuple(row["stage"] for row in rows) == EXPECTED, "Missing, duplicate or reordered witness")
    en, pre, post, off = rows
    need(len({row["generation"] for row in rows}) == 1
         and re.fullmatch(r"[a-f0-9]{32}", en["generation"]) is not None
         and all(row["plugin"] == "witness.local.map-owner" for row in rows),
         "Different plugin identity or generation")
    need([(row["captures"], row["restarts"]) for row in rows] == [(0, 0), (1, 0), (2, 1), (2, 1)],
         "Unexpected phase counts")
    need(re.fullmatch(r"[a-f0-9]{64}", pin) is not None
         and hashlib.sha256(sdk.read_bytes()).hexdigest() == pin
         and all(row["assembly"] and Path(row["assembly"]).resolve() == sdk for row in rows),
         "Witness loaded an unexpected SDK path or hash")
    need(all(row["gameplay"] is True and row["world"] > 0 and row["rooms"] > 0
             and row["doors"] >= row["linked"] > 0 and row["pickups"] >= 0
             for row in (pre, post)) and pre["world"] != post["world"], "No real replacement map observed")
    need(pre["reusedDoorId"] is False and type(post["reusedDoorId"]) is bool,
         "Invalid door reuse observation")
    need("Map owner witness:" not in raw and "greenfield startup complete" not in raw
         and "offline mode: players are not authenticated" in raw
         and "managed host has no GameplayApiV1" not in raw, "Wrong backend/setup or owner action failed")
    return {"scope": "Map witness only; require supervisor receipt separately",
            "before": pre, "after": post, "sdk_sha256": pin,
            "stdout_sha256": hashlib.sha256(log.read_bytes()).hexdigest()}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("stdout", type=lambda p: Path(p).resolve())
    parser.add_argument("staged_sdk", type=lambda p: Path(p).resolve())
    parser.add_argument("sdk_sha256")
    args = parser.parse_args()
    print(json.dumps(score(args.stdout, args.staged_sdk, args.sdk_sha256), indent=2))
