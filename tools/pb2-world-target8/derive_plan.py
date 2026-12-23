"""Derive the eight addressed relative paths; do not copy licensed names into the repository."""
import argparse
import hashlib
import json
from pathlib import Path
SOURCE = "ce18406749d84ac072a3cad70aa76e4b06a579b368b5e00ef9bc283c4da84572"
PLAN = "d3bc9a0b1a0c0bbe1e60afc88d965f91f1d15b6bc0ad9dead3055a37fd957e3b"
def derive(data):
    if hashlib.sha256(data).hexdigest() != SOURCE: raise ValueError("Wrong authored-source projection")
    rows = []
    for row in json.loads(data)["rows"]:
        if row["unreviewed_mono_count"] == 0: continue
        root = row["prefab"]
        if not row["path"].startswith(root+"/"): raise ValueError("Nonrelative authored path")
        rows.append("\t".join((row["source_key"],root,row["path"][len(root)+1:])))
    raw = ("\n".join(rows)+"\n").encode()
    if len(rows) != 8 or hashlib.sha256(raw).hexdigest() != PLAN: raise ValueError("Wrong derived path manifest")
    return raw
if __name__ == "__main__":
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("sealed_projection",type=Path);p.add_argument("new_plan",type=Path)
    a=p.parse_args();plan=derive(a.sealed_projection.read_bytes())
    with a.new_plan.open("xb") as f: f.write(plan)
