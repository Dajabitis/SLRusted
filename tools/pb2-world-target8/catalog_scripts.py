"""Native script membership for level2 and resource identity owners. No script bodies."""
import json
import sys
from pathlib import Path

import UnityPy
sys.path.insert(0, str(Path(__file__).resolve().parent))
import authored_mirror_five as e
from room_script_order import scan

CATALOG = "ffb6b1fd5bb2f4ba75b6e944d91460d205e980dfffcd93f3c2fd9efde4458247"


def export(ref, prior):
    data = json.loads(e.pinned(prior, CATALOG))
    rows = {}
    def load(name):
        rel = "SCPSL_Data/" + name
        src, = UnityPy.load(e.pinned(ref / rel, data["inputs"][rel])).files.values()
        return src
    scripts = load(e.META)
    for name in ("level2", "resources.assets"):
        source = load(name)
        for row in data["rows"]:
            key = row["source_key"]
            if not key.startswith(name + ":"):
                continue
            owner = int(row["game_object_key"].split(":")[1])
            slots, geometry, attachments = scan(source, scripts, owner, record_missing=True)
            e.guard(all(row[k] == v for k, v in geometry.items()), "Owner geometry mismatch")
            e.guard(any(f"{name}:{i}" == key and a == "Mirror" and n == "Mirror.NetworkIdentity"
                        for i, a, n in slots), "Owner identity missing")
            rows[key] = [dict(component=i, assembly=a, script=n, **attachments[i]) for i, a, n in slots]
    return dict(complete_runtime=False, catalog_sha256=CATALOG, rows=rows)


if __name__ == "__main__":
    ref, prior, output = map(Path, sys.argv[1:])
    report = export(ref, prior)
    with output.open("x", encoding="utf8") as file:
        json.dump(report, file, indent=2)
    print(len(report["rows"]))
