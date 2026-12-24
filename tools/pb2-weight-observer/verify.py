"""Verify the scoped, owner-operated stock-template observation. Never start a server."""
import argparse
import csv
import hashlib
import io
import json
import math
from pathlib import Path
import re
import struct
import sys
import uuid

VERSION = "15.0.0-public-beta-2-78f82a89"
GAME = "089a01e2-f047-4e00-bc30-fadd70a8a3f2"
API = "6581733d-ea82-4e93-a4d3-9b7e9255341c"
VERSIONING = "92f0a68b-79b9-47b6-abec-f48465ad9158"
MODEL_SHA = "11f611fd3869ad9203acc29e098c43cd0a3c806e1287acefe4717472812a2d14"
IDS = (0,1,2,3,4,5,6,7,8,9,10,11,13,19,20,21,22,23,24,27,28,29,30,39,40,41,47,48,52,53,61,62,63,64,65,66)
COLUMNS = "id\titem_type\tprefab\tconcrete_class\tweight_f32_hex"
HEXBITS = re.compile(r"[0-9a-f]{8}\Z")

def sha(data):
    return hashlib.sha256(data).hexdigest()

def validate(condition, message):
    if not condition:
        raise ValueError(message)

def read_model(raw):
    validate(sha(raw) == MODEL_SHA, "Private diagnostic model SHA mismatch")
    rows = tuple(csv.DictReader(io.StringIO(raw.decode("utf-8"), newline="")))
    validate(tuple(int(row["item_id"]) for row in rows) == IDS, "Model ID mismatch")
    return rows

def compare(raw, model, run_id, observer_mvid):
    for identifier in (run_id, observer_mvid):
        value = uuid.UUID(identifier)
        validate(value.int and str(value) == identifier, "Expected canonical nonzero UUID")
    validate(0 < len(raw) <= 65536 and b"\r" not in raw and raw.endswith(b"\n"), "Invalid capture framing")
    lines = raw.decode("utf-8").split("\n")[:-1]
    expected_header = "\t".join(("pb2-template-weights-v1", VERSION, "MapGenerated", run_id, observer_mvid, GAME, API, VERSIONING))
    validate(len(lines) == len(IDS) + 2 and lines[:2] == [expected_header, COLUMNS], "Header, target, phase or row count mismatch")
    validate(tuple(int(row["item_id"]) for row in model) == IDS, "Not the selected 36-item model")
    differences = []
    for line, row, expected_id in zip(lines[2:], model, IDS):
        parts = line.split("\t")
        validate(len(parts) == 5, "Invalid observation row")
        id_text, name, prefab, concrete, bits = parts
        validate((id_text,name,prefab,concrete) == (str(expected_id),row["item_type_name"],row["prefab"],row["item_class"]),
                 f"Expected registered template {expected_id} and exact identity")
        validate(HEXBITS.fullmatch(bits), f"Invalid f32 encoding for {expected_id}")
        kg = struct.unpack(">f", bytes.fromhex(bits))[0]
        validate(math.isfinite(kg) and kg >= 0, f"Invalid kg for {expected_id}")
        predicted = row["local_model_f32_bits_hex"]
        if bits != predicted:
            differences.append({"item_id":expected_id,"name":name,"stock_bits":bits,"model_bits":predicted,"stock_kg":kg})
    return differences

def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("capture","model","observer","build-receipt","server-log","out"):
        parser.add_argument("--"+key, type=Path, required=True)
    parser.add_argument("--run-id",required=True)
    args = parser.parse_args(argv)
    try:
        # Refuse to overwrite any run receipt. A failure is an error, not zero accepted rows.
        validate(not args.out.exists(), "Use a fresh output receipt")
        validate(args.capture.name == f"template-weights-{args.run_id}.tsv","Wrong capture filename")
        model = read_model(args.model.read_bytes())
        build_bytes = args.build_receipt.read_bytes()
        build = json.loads(build_bytes)
        validate(build["scope"] == "compile-only" and build["version"] == VERSION and build["steam_build"] == 27538155,
                 "Build receipt scope/version mismatch")
        observer_hash = sha(args.observer.read_bytes())
        validate(build["observer_sha256"].lower() == observer_hash,"Observer DLL differs from build receipt")
        raw = args.capture.read_bytes()
        differences = compare(raw, model, args.run_id, build["observer_mvid"])
        log = args.server_log.read_bytes()
        marker = ("PB2 weight capture complete: 36 registered templates; " + args.run_id).encode("ascii")
        validate(log.count(marker) == 1, "Expected one success marker for this exact run in its private server log")
        report = {"scope":"PB2 template.Weight only, subject to independent review of stock process/build and isolation",
                  "build":27538155,"version":VERSION,"run_id":args.run_id,"capture_valid":True,"template_count":36,
                  "model_bit_equal":36-len(differences),"differences":differences,
                  "model_sha256":MODEL_SHA,"capture_sha256":sha(raw),"server_log_sha256":sha(log),
                  "observer_sha256":observer_hash,"observer_mvid":build["observer_mvid"],"build_receipt_sha256":sha(build_bytes)}
        with args.out.open("x", encoding="utf-8",newline="\n") as out:
            json.dump(report,out,indent=2,ensure_ascii=True,allow_nan=False)
            out.write("\n")
        return 1 if differences else 0
    except (OSError,ValueError,KeyError,TypeError) as err:
        print(f"Capture not admitted: {err}",file=sys.stderr)
        return 2

if __name__ == "__main__":
    sys.exit(main())
