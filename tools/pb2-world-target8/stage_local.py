"""Verify the independently pinned five leaves and the newly exported local candidate."""
import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "private-data-admission"))
import admit


def stage(root, inventory, candidate):
    proof = admit.admit(root, inventory)
    for name in (admit.SCHEMA, admit.IDS):
        admit.inspect_pair(candidate / name, name)
    schema = json.loads((candidate / admit.SCHEMA).read_bytes())
    world = json.loads((candidate / admit.IDS).read_bytes())
    types = {x["name"] for x in schema["behaviours"]}
    for kind in ("scene", "prefabs", "nested"):
        for owner in world[kind]:
            for slot in owner["behaviours"]:
                admit.require(slot["script"] in types and slot.get("typetree", True), "Unknown or unread slot")
    for scope, (_, names) in admit.ORDINARY.items():
        for name in names:
            src = root / scope / name
            dst = candidate / name
            admit.require(not dst.exists(), "Use a fresh candidate")
            admit.require(admit.digest_file(src, dst) == admit.check_leaf(proof["files"][name], name), "Changed leaf")
    files = {k: admit.digest_file(candidate / k) for k in (*proof["files"], admit.IDS, admit.SCHEMA)}
    result = dict(build=27538155, files=files, classification="local runtime candidate",
                  independent_pair_admission=False, redistributable=False)
    with (candidate / "local-receipt.json").open("x", encoding="utf8") as file:
        json.dump(result, file, indent=2)
    print(len(files), "leaves checked")


if __name__ == "__main__":
    stage(*map(Path, sys.argv[1:]))
