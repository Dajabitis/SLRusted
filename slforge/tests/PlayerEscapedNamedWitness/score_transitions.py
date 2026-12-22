"""Score one already executed and independently pinned PlayerTransitions fixture."""
import argparse
import json
from pathlib import Path
import re


CASES = ("active", "idle", "green", "green-idle", "green-off", "old-requested")
MARKERS = {
    "39": "PLAYER_ESCAPED_NAMED_INSTALLED",
    "40": "PLAYER_TELEPORTED_NAMED_INSTALLED",
}


def need(condition, message):
    if not condition:
        raise SystemExit(message)


def score(stdout, witness, event, case, exit_code):
    need(exit_code == 0 and stdout.count("test result: ok. 1 passed;") == 1, "wrong or skipped selector")
    if case == "old-requested":
        need(event == "39" and stdout.count("PLAYER_TRANSITIONS_OLD_REFUSED_AND_RETIRED") == 1 and
             stdout.count("private Greenfield player transitions requested but its full event prefix is unsupported") == 1 and
             stdout.count("SLForge: greenfield shutdown acknowledged") == 1 and witness == ["enable", "disable"],
             "old provider did not explicitly refuse and retire")
        return {"case": case, "explicit_refusal": True, "owner_retired": True, "typed": 0}
    active = case in ("active", "green")
    need(stdout.count(f"{MARKERS[event]} case={case} native=2 managed={int(active)}") == 1,
         "missing exact native fixture receipt")
    need(len(witness) == 2 + active and witness[0] == "enable" and witness[-1] == "disable",
         "wrong managed lifecycle or callback count")
    if active:
        fields = witness[1].split(";")
        need(len(fields) == (8 if event == "39" else 12) and fields[:2] == ["typed", event] and
             all(re.fullmatch(r"-?\d+", v) for v in fields[2:]), "wrong copied managed payload widths")
    return {"case": case, "route": int(event), "native_receipt": 2, "typed": int(active),
            "scope": "exact Rust selector asserts phases, identities, payload, cost and native retirement"}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--event", choices=("39", "40"), required=True)
    parser.add_argument("--case", choices=CASES, required=True)
    parser.add_argument("--exit", type=int, required=True)
    parser.add_argument("--stdout", type=Path, required=True)
    parser.add_argument("--witness", type=Path, required=True)
    opt = parser.parse_args()
    print(json.dumps(score(opt.stdout.read_text(encoding="utf-8-sig"),
                           opt.witness.read_text(encoding="utf-8-sig").splitlines(),
                           opt.event, opt.case, opt.exit)))


if __name__ == "__main__":
    main()
