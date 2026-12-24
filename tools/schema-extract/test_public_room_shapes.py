"""Offline integration test for the fixed PB2 Room.Shape producer (requires private PB2 inputs)."""

import argparse
import collections
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile

LABELS = ["Undefined", "Endroom", "Straight", "Curve", "TShape", "XShape"]
NAME = "pb2-public-room-shapes.json"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reference", type=Path)
    parser.add_argument("mapgen", type=Path)
    parser.add_argument("private_temp_parent", type=Path)
    args = parser.parse_args()
    script = Path(__file__).with_name("export-public-room-shapes.ps1")
    with tempfile.TemporaryDirectory(dir=args.private_temp_parent) as tmp:
        tmp = Path(tmp)
        def run(source, output):
            return subprocess.run(["pwsh", "-NoProfile", "-File", str(script),
                                   "-Reference", str(args.reference), "-Mapgen", str(source),
                                   "-PrivateDirectory", str(output)], capture_output=True, timeout=40)
        ok = run(args.mapgen, tmp)
        if ok.returncode:
            raise RuntimeError(ok.stderr.decode(errors="replace"))
        output = tmp / NAME
        observed = json.loads(output.read_bytes())
        values = observed["enum"]["values"]
        assert observed["complete_runtime"] is False
        assert [(v["value"], v["name"]) for v in values] == list(enumerate(LABELS))
        actual_map = json.loads(args.mapgen.read_bytes())
        rows = observed["authored_rooms"]
        assert len(rows) == len({row["source"] for row in rows}) == len(actual_map["rooms"]) == 158
        for row in rows:
            expected = actual_map["rooms"][row["source"]]["shape"]
            assert (row["shape"], row["shape_name"]) == (expected, LABELS[expected])
        pairs = observed["pair_definitions"]
        assert len(pairs) == len(actual_map["pair_definitions"]) == 17
        for i, (row, source) in enumerate(zip(pairs, actual_map["pair_definitions"])):
            assert row == {"index": i, "shape": source["shape"], "shape_name": LABELS[source["shape"]]}
        assert collections.Counter(r["shape"] for r in rows) == {0: 3, 1: 44, 2: 57, 3: 22, 4: 22, 5: 10}

        first_hash = hashlib.sha256(output.read_bytes()).digest()
        repeat = run(args.mapgen, tmp)
        assert repeat.returncode and b"Output already exists" in repeat.stderr
        assert hashlib.sha256(output.read_bytes()).digest() == first_hash

        wrong = tmp / "wrong"
        wrong.mkdir()
        tampered = wrong / "unqualified-map.json"
        tampered.write_bytes(b"{}")
        refusal = run(tampered, wrong)
        assert refusal.returncode and b"Unqualified input" in refusal.stderr
        assert list(wrong.iterdir()) == [tampered]
        print("PASS: public enum, 158 exact source shapes, 17 ordered pairs, overwrite refusal, changed-input refusal")


if __name__ == "__main__":
    main()
