"""Admit one public-registry observation, not a PB2 runtime package."""
import argparse
import hashlib
import json
import math
from pathlib import Path
import re
import struct
import uuid

VERSION = "15.0.0-public-beta-2-78f82a89"
MODULES = ("089a01e2-f047-4e00-bc30-fadd70a8a3f2", "6581733d-ea82-4e93-a4d3-9b7e9255341c", "92f0a68b-79b9-47b6-abec-f48465ad9158")
BINARY = "e71525a90796f30cc6cf6f34ccd624b7d7a1fabc3006e96d480ae5618d1fa08e"
MODULE = "28695605-0fbe-414f-adf5-8609561c0f6f"
KINDS = ("room", "door", "locker", "generator")
COLUMNS = "kind\tunity_entity_id\ttype\tobject_name\tworld_x_f32\tworld_y_f32\tworld_z_f32"
def check(ok, error):
    if not ok:
        raise ValueError(error)
def sha(raw):
    return hashlib.sha256(raw).hexdigest()
def read_rows(raw, run):
    token = uuid.UUID(run)
    check(token.int and str(token) == run, "Noncanonical or empty run UUID")
    check(0 < len(raw) <= 64 * 1024 * 1024 and raw.endswith(b"\n") and b"\r" not in raw and b"\0" not in raw, "Invalid framing")
    lines = raw.decode("utf-8").split("\n")[:-1]
    expected = "\t".join(("pb2-public-world-v1", VERSION, "MapGenerated", run, MODULE, *MODULES))
    check(4 <= len(lines) <= 100003 and lines[:2] == [expected, COLUMNS], "Wrong reference, phase, header or scope")
    counts = dict.fromkeys(KINDS, 0)
    seen = set()
    for row in lines[2:-1]:
        fields = row.split("\t")
        check(len(fields) == 7, "Wrong schema")
        kind, entity_id, label, name, *coords = fields
        check(kind in counts and all(0 < len(x) <= 1024 for x in (entity_id, label, name)), "Invalid row identity")
        check((kind, entity_id) not in seen, "Registry entry reported twice")
        seen.add((kind, entity_id))
        for x in coords:
            check(re.fullmatch(r"[a-f0-9]{8}", x) and math.isfinite(struct.unpack(">f", bytes.fromhex(x))[0]), "Not a finite original f32")
        counts[kind] += 1
    check(counts["room"] > 0 and lines[-1].split("\t") == ["totals", *(str(n) for n in counts.values())], "Empty room registry or mismatched totals")
    return counts

def validate_marker(log, run):
    marker = ("PB2 public world capture complete: " + run).encode("ascii")
    matches = [line for line in log.splitlines() if marker in line]
    check(len(matches) == 1 and matches[0].count(marker) == 1 and matches[0].endswith(marker),
          "Missing, duplicate or malformed completion line for this run")
    prefix = matches[0][:-len(marker)]
    check(not prefix or prefix.endswith((b" ", b"\t")), "Invalid completion message boundary")

def admit(run, raw, plugin, compile_raw, log):
    meta = json.loads(compile_raw)
    check(meta["scope"] == "compile-only" and meta["version"] == VERSION and meta["steam_build"] == 27538155
          and meta["observer_mvid"] == MODULE and meta["observer_sha256"].lower() == BINARY and sha(plugin) == BINARY, "Wrong observer binary or receipt")
    counts = read_rows(raw, run)
    validate_marker(log, run)
    return {"scope":"Four ordinary public registries at one MapGenerated; requires independent launcher/isolation provenance",
            "build":27538155,"version":VERSION,"run":run,"complete_runtime":False,"counts":counts,
            "capture_sha256":sha(raw),"server_log_sha256":sha(log),"observer_sha256":BINARY,"build_receipt_sha256":sha(compile_raw)}
def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("capture","plugin","build-receipt","server-log","out"):
        parser.add_argument("--"+key, required=True, type=Path)
    parser.add_argument("--run-id", required=True)
    args = parser.parse_args()
    try:
        check(args.capture.name == "observed-world-" + args.run_id + ".tsv", "Wrong capture file")
        check(args.capture.stat().st_size <= 64 * 1024 * 1024, "Oversize capture")
        r = admit(args.run_id, args.capture.read_bytes(), args.plugin.read_bytes(), args.build_receipt.read_bytes(), args.server_log.read_bytes())
        with args.out.open("x", encoding="utf-8", newline="\n") as out:
            json.dump(r, out, indent=2, allow_nan=False)
            out.write("\n")
    except (OSError, ValueError, TypeError, KeyError) as error:
        parser.exit(2, "Not admitted: " + str(error) + "\n")
if __name__ == "__main__":
    main()
