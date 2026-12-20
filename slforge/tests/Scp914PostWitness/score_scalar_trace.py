"""Strict offline trace scorer; a scoring success is not a binary/provenance receipt."""
import argparse
import collections
import json
from pathlib import Path


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def score(catalog, stdout, plugin, costs, delivery):
    names = catalog["routes"]
    expected = {}
    for phase, rows in catalog["phases"]:
        require(phase not in expected, f"duplicate catalog phase {phase}")
        expected[phase] = rows
    observed = {}
    phase = None
    for line in stdout.splitlines():
        # libtest may print its selected test name in front of the first marker.
        if line.startswith("test ") and " ... SCALAR_NATIVE_PHASE " in line and not observed:
            line = line.split(" ... ", 1)[1]
        if line.startswith("SCALAR_NATIVE_PHASE "):
            phase = line.removeprefix("SCALAR_NATIVE_PHASE ")
            require(phase not in observed, f"duplicate phase {phase}")
            observed[phase] = []
        elif line.startswith("SCALAR_NATIVE "):
            require(phase is not None, "native row before phase")
            observed[phase].append(line.removeprefix("SCALAR_NATIVE "))
    require(list(observed) == list(expected), "missing, extra or unordered phases")
    owner = None
    native = []
    for phase, rows in observed.items():
        require(len(rows) == len(expected[phase]), f"{phase}: native count differs")
        for raw, (route, actor, extras) in zip(rows, expected[phase]):
            row = tuple(map(int, raw.split(";")))
            require(len(row) == len(extras) + 5 and row[0] == route and row[5:] == tuple(extras),
                    f"{phase}: exact route or payload mismatch")
            require(str(route) in names, f"{phase}: unknown route")
            who = row[1:5]
            if actor == "none":
                require(who == (-1, 0, 0, 0), f"{phase}: invalid absent actor")
            else:
                require(actor == "owner" and who[0] >= 0 and who[1] > 0 and who[3] > 0,
                        f"{phase}: invalid actor")
                owner = who if owner is None else owner
                require(who == owner, f"{phase}: actor incarnation changed")
            native.append((route, raw))
    wanted = ["enable"]
    if delivery:
        wanted.extend(f"{stage};{raw}" for _, raw in native for stage in ("typed", "virtual"))
    wanted.append("disable")
    require(plugin.splitlines() == wanted, "managed lifecycle, typed/virtual ordering or payload mismatch")
    expected_costs = collections.Counter(names[str(route)] for route, _ in native) if delivery else {}
    got = {}
    for row in costs:
        operation = row["operation"]
        require(operation not in got and operation in names.values(), "unexpected cost operation")
        require(row["calls"] > 0 and row["rejections"] == 0 and row["dropped_records"] == 0,
                "invalid charge count or lost cost records")
        got[operation] = row["calls"]
    require(dict(expected_costs) == got, "costs differ from one charge per native event")
    return {"phases": list(observed), "native": len(native),
            "typed": len(native) if delivery else 0, "virtual": len(native) if delivery else 0,
            "costs": got}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--catalog", type=Path, default=Path(__file__).with_name("trace-catalog.json"))
    parser.add_argument("--native", type=Path, required=True)
    parser.add_argument("--managed", type=Path, required=True)
    parser.add_argument("--costs", type=Path)
    parser.add_argument("--stderr", type=Path)
    parser.add_argument("--case", required=True,
                        choices=("named", "green", "green-arrival", "green-idle", "green-off", "old-off", "old-requested"))
    args = parser.parse_args()
    native = args.native.read_text(encoding="utf-8")
    managed = args.managed.read_text(encoding="utf-8")
    require("test result: ok. 1 passed;" in native, "missing single-test success marker")
    if args.case == "old-requested":
        require(args.stderr is not None, "preserve raw stderr on the refusal arm")
        diagnostic = native + "\n" + args.stderr.read_text(encoding="utf-8")
        require("private Greenfield SCP-914 post cohort requested but its full event prefix is unsupported"
                in diagnostic, "wrong startup refusal")
        require("SCP914_POST_OLD_REFUSED_AND_RETIRED" in native, "missing refusal retirement")
        require(managed.splitlines() == ["enable", "disable"], "refused owner did not retire cleanly")
        require("SCALAR_NATIVE " not in native, "unexpected native event in startup-only refusal")
        print(json.dumps({"case": args.case, "refused": True, "game_callbacks": 0}))
        return
    require(args.costs is not None, "missing exact cost report")
    require(f"SCP914_POST_INSTALLED case={args.case} native=5" in native, "wrong installed case")
    require("SCP914_POST_STOP_NATIVE_ONLY route=64" in native, "missing actual post-stop native event")
    report = score(json.loads(args.catalog.read_text()), native, managed, json.loads(args.costs.read_text()),
                   args.case in ("named", "green", "green-arrival"))
    print(json.dumps(dict(report, case=args.case, post_stop_native_only=1), sort_keys=True))


if __name__ == "__main__":
    main()
