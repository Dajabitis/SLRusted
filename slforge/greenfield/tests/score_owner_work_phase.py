"""Score startup owner-work ordering from an existing paired offline CLI receipt."""
import argparse
import json
from pathlib import Path


PREFIX = "SLFORGE_OWNER_WORK:witness.owner-work:"
EXPECTED = ("enabled:0", "work:1", "disabled:RanToCompletion:1")


def need(condition, reason):
    if not condition:
        raise RuntimeError(reason)


def score(root, head):
    receipt = json.loads((root / "receipt.json").read_text(encoding="utf-8"))
    need(receipt["head"] == head and receipt["exit"] == 0 and receipt["result"] == "PASS", "Not the requested passing CLI arm")
    need(receipt["rows"] == list(EXPECTED) and receipt["costs"] == [[1, 0, 0]], "Unexpected work/cost evidence")
    raw = (root / "stdout.log").read_text(encoding="utf-8").splitlines()

    def unique_marker(pattern):
        hits = [index + 1 for index, row in enumerate(raw) if pattern in row]
        need(len(hits) == 1, f"Expected exactly one {pattern!r} marker, got {hits}")
        return hits[0]

    markers = dict(enabled=unique_marker(PREFIX + EXPECTED[0]),
                   listener=unique_marker("listening on UDP 127.0.0.1:"),
                   collision=unique_marker("collision world: "),
                   physics_tail=unique_marker("door panels: "),
                   ran=unique_marker(PREFIX + EXPECTED[1]),
                   stopped=unique_marker(PREFIX + EXPECTED[2]))
    need(list(markers.values()) == sorted(set(markers.values())), f"Invalid startup order: {markers}")
    return {"backend": receipt["backend"], "observed_lines": markers,
            "exact_native": receipt["native_sha256"], "fixture": receipt["fixture_sha256"]}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--paired-results", required=True, type=Path)
    parser.add_argument("--head", required=True)
    args = parser.parse_args()
    arms = [score(args.paired_results / name, args.head) for name in ("named", "greenfield")]
    need([arm["backend"] for arm in arms] == ["named", "greenfield"], "Passing receipts select wrong backends")
    need(arms[0]["exact_native"] == arms[1]["exact_native"] and arms[0]["fixture"] == arms[1]["fixture"], "Paired inputs differ")
    print(json.dumps({"result": "PASS", "head": args.head, "arms": arms,
                      "scope": "Production initial physics ordering only; no restart or OwnerScope refusal"}, indent=2))


if __name__ == "__main__":
    main()
