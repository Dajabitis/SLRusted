"""Verify the independently pinned five leaves and the newly exported local candidate."""
import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "private-data-admission"))
import admit


PAIR = {
    admit.IDS: "3f9084fa9f9b201ecfa8ff7b722ca76800c155a2e86abec3418afd8e642c0420",
    admit.SCHEMA: "e058b413aa472839fa7b408e96c0cbd9ed7ec481e7b6ea235fd4f2acd2af7214",
}


def check_pair(candidate):
    """Regression pins for the boot-tested local pair, not independent admission."""
    for name, digest in PAIR.items():
        admit.require(admit.digest_file(candidate / name)["sha256"] == digest, "Changed PB2 pair: " + name)
    validate_slots(candidate)


def stage(root, inventory, candidate):
    proof = admit.admit(root, inventory)
    check_pair(candidate)
    copy_world(root, candidate, proof)


def validate_slots(candidate):
    for name in (admit.SCHEMA, admit.IDS):
        admit.inspect_pair(candidate / name, name)
    schema = json.loads((candidate / admit.SCHEMA).read_bytes())
    world = json.loads((candidate / admit.IDS).read_bytes())
    types = {x["name"] for x in schema["behaviours"]}
    for kind in ("scene", "prefabs", "nested"):
        for owner in world[kind]:
            for slot in owner["behaviours"]:
                admit.require(slot["script"] in types and slot.get("typetree", True), "Unknown or unread slot")


def copy_world(root, candidate, proof):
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
    if len(sys.argv) == 3 and sys.argv[1] == "--check":
        candidate = Path(sys.argv[2])
        check_pair(candidate)
        receipt = json.loads((candidate / "local-receipt.json").read_bytes())
        expected = set(PAIR).union(*(names for _, names in admit.ORDINARY.values()))
        admit.require(receipt["build"] == 27538155 and set(receipt["files"]) == expected, "Unexpected runtime")
        for name in sorted(expected):
            admit.require(admit.digest_file(candidate / name) == receipt["files"][name], "Changed " + name)
        print(len(expected), "runtime files verified")
    else:
        stage(*map(Path, sys.argv[1:]))
