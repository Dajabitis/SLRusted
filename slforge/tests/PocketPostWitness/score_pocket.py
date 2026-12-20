"""Strict witness behind real Pocket owner events; reuse the first scalar cohort scorer."""
import argparse
import json
import re
import runpy
from pathlib import Path

here = Path(__file__).resolve().parent
common = runpy.run_path(str(here.parent / "Scp914PostWitness/score_scalar_trace.py"))
require = common["require"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--native", type=Path, required=True)
    parser.add_argument("--stderr", type=Path, required=True)
    parser.add_argument("--managed", type=Path, required=True)
    parser.add_argument("--costs", type=Path)
    parser.add_argument("--case", required=True,
                        choices=("named", "green", "green-idle", "green-item", "green-off", "old-off", "old-requested"))
    args = parser.parse_args()
    native = args.native.read_text(encoding="utf-8")
    managed = args.managed.read_text(encoding="utf-8")
    require("test result: ok. 1 passed;" in native, "missing single-test success marker")
    if args.case == "old-requested":
        require("private Greenfield pocket post cohort requested but its full event prefix is unsupported"
                in native + "\n" + args.stderr.read_text(encoding="utf-8"), "wrong startup refusal")
        require("POCKET_POST_OLD_REFUSED_AND_RETIRED" in native, "missing retirement marker")
        require(managed.splitlines() == ["enable", "disable"], "refused owner did not retire cleanly")
        require("SCALAR_NATIVE " not in native, "unexpected native event in startup-only refusal")
        print(json.dumps({"case": args.case, "refused": True, "game_callbacks": 0}))
        return
    require(args.costs is not None, "missing exact cost report")
    require(f"POCKET_POST_INSTALLED case={args.case}" in native, "wrong installed case")
    require("POCKET_POST_STOP_NATIVE_ONLY route=43" in native, "missing post-stop native event")
    matches = re.findall(r"POCKET_POST_ATTACKER (-?\d+;\d+;-?\d+;\d+)", native)
    require(len(matches) == 1, "missing actual SCP-106 actor identity")
    attacker = list(map(int, matches[0].split(";")))
    require(attacker[0] >= 0 and attacker[1] > 0 and attacker[3] > 0, "invalid actor identity")
    catalog = json.loads((here / "trace-catalog.json").read_text())
    for _, rows in catalog["phases"]:
        for _, _, fields in rows:
            if fields == ["attacker"]:
                fields[:] = attacker
    capture = re.search(r"^SCALAR_NATIVE 43;(-?\d+);", native, re.MULTILINE)
    require(capture is not None and int(capture[1]) != attacker[0], "capture victim cannot be the capturing SCP-106")
    report = common["score"](catalog, native, managed, json.loads(args.costs.read_text()),
                             args.case in ("named", "green", "green-item"))
    print(json.dumps(dict(report, case=args.case, post_stop_native_only=1), sort_keys=True))


if __name__ == "__main__":
    main()
