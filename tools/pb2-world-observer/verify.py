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
# Independently pinned platform-specific public modules and observed compiler outputs.
PROFILES = {
    "windows": ("6a4c5aa3bd9f582fc03b68d26e43383172963e410a1f3a1b5e45f66e1751ab2c", "58712786-4e56-48c0-b904-544ca38a3f8a", ("089a01e2-f047-4e00-bc30-fadd70a8a3f2","6581733d-ea82-4e93-a4d3-9b7e9255341c","92f0a68b-79b9-47b6-abec-f48465ad9158","71b5209e-d55b-4da0-b6ef-fab89fbdf824")),
    "linux": ("e8421581b2928f1e1d526afd940c3abd90eede5a79e67a8a9b1c96d852bbc6d2", "3ac3bb44-08fe-4fe3-928b-b8e54c428a94", ("220bfbd5-0aa5-4073-a9d1-93711487ac78","6581733d-ea82-4e93-a4d3-9b7e9255341c","f0e0f183-baa8-480c-a9a8-beef054553d5","ecd95327-1a6d-4731-b171-c569015c6318")),
}
DIAGNOSTIC_PROFILES = {"linux": ("6d12d3f1e233e0cd86a9197eacd2b878941880f94c939be6a9cdbd70fcba7776", "b6d7cafd-a210-4383-9fac-8618ddaa5f50")}
KINDS = ("room", "door", "locker", "generator")
COLUMNS = "kind\tunity_entity_id\ttype\tobject_name\tworld_x_f32\tworld_y_f32\tworld_z_f32\tmirror_identity\tasset_id_u32\tscene_id_u64\tnet_id_u32"
def check(ok, error):
    if not ok:
        raise ValueError(error)
def sha(raw):
    return hashlib.sha256(raw).hexdigest()
def read_rows(raw, run, profile, module=None):
    _, original, modules = PROFILES[profile]
    if module is None: module=original
    check(module in {original, DIAGNOSTIC_PROFILES.get(profile,(None,None))[1]}, "Unreviewed observer module")
    token = uuid.UUID(run)
    check(token.int and str(token) == run, "Noncanonical or empty run UUID")
    check(0 < len(raw) <= 64 * 1024 * 1024 and raw.endswith(b"\n") and b"\r" not in raw and b"\0" not in raw, "Invalid framing")
    lines = raw.decode("utf-8").split("\n")[:-1]
    expected = "\t".join(("pb2-public-world-v2", VERSION, "MapGenerated", run, module, *modules, profile))
    check(4 <= len(lines) <= 100003 and lines[:2] == [expected, COLUMNS], "Wrong reference, phase, header or scope")
    counts = dict.fromkeys(KINDS, 0)
    seen = set()
    for row in lines[2:-1]:
        fields = row.split("\t")
        check(len(fields) == 11, "Wrong schema")
        kind, entity_id, label, name, *coords = fields[:7]
        state, asset, scene, net = fields[7:]
        check(kind in counts and all(0 < len(x) <= 1024 for x in (entity_id, label, name)), "Invalid row identity")
        check((kind, entity_id) not in seen, "Registry entry reported twice")
        seen.add((kind, entity_id))
        for x in coords:
            check(re.fullmatch(r"[a-f0-9]{8}", x) and math.isfinite(struct.unpack(">f", bytes.fromhex(x))[0]), "Not a finite original f32")
        if state == "present":
            check(kind != "room", "Room registry has no documented direct NetworkIdentity")
            for value, bits in ((asset,32),(scene,64),(net,32)):
                check(re.fullmatch(r"0|[1-9][0-9]{0,19}", value) and int(value) < 1 << bits, "Invalid Mirror identifier encoding")
        else:
            check(state == ("no_public_identity" if kind == "room" else "none_at_callback") and (asset,scene,net) == ("-","-","-"), "Unavailable identity cannot supply ID fields")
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
    profile = meta["platform"]
    original_bin, original_module, _ = PROFILES[profile]
    binary, module = sha(plugin), meta["observer_mvid"]
    approved = {(original_bin,original_module)}
    if profile in DIAGNOSTIC_PROFILES: approved.add(DIAGNOSTIC_PROFILES[profile])
    check((binary,module) in approved,"Unreviewed observer binary/module pair")
    check(meta["scope"] == "compile-only" and meta["version"] == VERSION and meta["steam_build"] == 27538155
          and meta["observer_mvid"] == module and meta["observer_sha256"].lower() == binary, "Wrong observer binary or receipt")
    counts = read_rows(raw, run, profile, module)
    validate_marker(log, run)
    return {"scope":"Four ordinary public registries at one MapGenerated; requires independent launcher/isolation provenance",
            "build":27538155,"version":VERSION,"run":run,"platform":profile,"complete_runtime":False,"counts":counts,
            "capture_sha256":sha(raw),"server_log_sha256":sha(log),"observer_sha256":binary,"build_receipt_sha256":sha(compile_raw)}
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
