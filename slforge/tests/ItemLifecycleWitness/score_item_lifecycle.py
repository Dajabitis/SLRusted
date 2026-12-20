"""Strict witness behind real item events; reuse the first scalar cohort scorer."""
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
                        choices=("named", "green", "green-idle", "green-scp914", "green-off", "old-off", "old-requested"))
    args = parser.parse_args()
    native = args.native.read_text(encoding="utf-8")
    managed = args.managed.read_text(encoding="utf-8")
    require("test result: ok. 1 passed;" in native, "missing single-test success marker")
    if args.case == "old-requested":
        require("private Greenfield item lifecycle post cohort requested but its full event prefix is unsupported"
                in native + "\n" + args.stderr.read_text(encoding="utf-8"), "wrong startup refusal")
        require("ITEM_POST_OLD_REFUSED_AND_RETIRED" in native, "missing retirement marker")
        require(managed.splitlines() == ["enable", "disable"], "refused owner did not retire cleanly")
        require("SCALAR_NATIVE " not in native, "unexpected native event in startup-only refusal")
        print(json.dumps({"case": args.case, "refused": True, "game_callbacks": 0}))
        return
    require(args.costs is not None, "missing exact cost report")
    require(f"ITEM_POST_INSTALLED case={args.case}" in native, "wrong installed case")
    require("ITEM_POST_STOP_NATIVE_ONLY route=17" in native, "missing post-stop native event")
    matches = re.findall(r"ITEM_POST_SERIAL (medkit|reload)=(\d+)", native)
    require(len(matches) == 2 and {tag for tag, _ in matches} == {"medkit", "reload"}, "missing exact native serials")
    values = {tag: int(v) for tag, v in matches}
    require(len(set(values.values())) == 2 and all(0 < v <= 65535 for v in values.values()), "invalid native serials")
    catalog = json.loads((here / "trace-catalog.json").read_text())
    for _, rows in catalog["phases"]:
        for _, _, fields in rows:
            fields[0] = values[fields[0]]
    report = common["score"](catalog, native, managed, json.loads(args.costs.read_text()),
                             args.case in ("named", "green", "green-scp914"))
    print(json.dumps(dict(report, case=args.case, post_stop_native_only=1), sort_keys=True))


if __name__ == "__main__":
    main()
