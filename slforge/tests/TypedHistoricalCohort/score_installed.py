"""Read-only scorer adapter for four typed-only installed witness groups."""

import argparse
import importlib.util
import json
from pathlib import Path
import re


POST = {
    "intercom": "IntercomPostWitness",
    "custom-effect-post": "CustomEffectPostWitness",
    "item-completed": "ItemUseCompletedWitness",
}
POST_CASES = {"named", "green", "green-idle", "green-off"}
BEFORE_CASES = {"named", "green", "green-item", "idle", "off", "fault"}
BEFORE_SELECTOR = (
    "slforge::tests::public_api::before_custom_effect_boot::"
    "installed_before_custom_effect_applied_preserves_real_commit"
)
FAULT_MESSAGE = "SLForge greenfield BeforeCustomEffectApplied: invalid managed response"


def need(condition, reason):
    if not condition:
        raise ValueError(reason)


def score_before(root, case):
    # The exact Rust selector checks actual Session state, staged transaction,
    # owned trace, costs, native decisions and retirement. This adapter does
    # not reconstruct or weaken those assertions.
    stdout = (root / "stdout.log").read_text(encoding="utf-8-sig")
    stderr = (root / "stderr.log").read_text(encoding="utf-8-sig")
    witness = (root / "witness.log").read_text(encoding="utf-8-sig").splitlines()
    active = case not in {"idle", "off"}
    committed = 2 if case in {"idle", "off", "fault"} else 1
    marker = f"BEFORE_CUSTOM_EFFECT_PASS case={case} delivered={str(active).lower()} committed={committed}"
    need(stdout.count(marker) == 1 and stdout.count("BEFORE_CUSTOM_EFFECT_PASS ") == 1,
         "unexpected actual native outcome marker")
    need(f"test {BEFORE_SELECTOR} ... " in stdout and
         re.search(r"^test result: ok\. 1 passed; 0 failed;", stdout, re.M),
         "missing exact libtest result")
    fault_diagnostics = (stdout + "\n" + stderr).count(FAULT_MESSAGE)
    need(fault_diagnostics == (2 if case == "fault" else 0),
         "wrong invalid managed response diagnostic count")
    need(witness[0:1] == ["enable"] and witness[-1:] == ["disable"],
         "managed lifecycle witness was not complete")
    if active:
        # Capture the actual fixture actor once; exact equality of the whole
        # managed trajectory, not line filtering that can hide duplicates.
        row = re.fullmatch(r"typed;((?:\d+;){3}\d+);probe:regen;2;False", witness[1])
        need(row is not None, "missing typed BeforeCustomEffect actor")
        actor = row[1]
        expected = ["enable", witness[1], "TryGetPlayer:denied", "GetPlayer:denied",
                    "typed-throw", "after;20;False", f"typed;{actor};probe:regen;3;False",
                    "after;3;True", "after-throw", f"typed;{actor};probe:regen;4;True",
                    "after;4;True", "disable"]
    else:
        expected = ["enable", "disable"]
    need(witness == expected, "mismatched staged/typed lifecycle witness")
    return {"delivered": active, "committed": committed, "fault_diagnostics": fault_diagnostics}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--group", required=True, choices=sorted([*POST, "before-custom-effect"]))
    parser.add_argument("--case", required=True)
    parser.add_argument("--root", required=True, type=Path)
    parser.add_argument("--exit", required=True, type=int)
    args = parser.parse_args()
    need(args.exit == 0, "native test did not exit zero")
    if args.group == "before-custom-effect":
        need(args.case in BEFORE_CASES, "unexpected BeforeCustomEffect arm")
        result = score_before(args.root, args.case)
    else:
        need(args.case in POST_CASES, "unexpected post-event arm")
        source = Path(__file__).resolve().parents[1] / POST[args.group] / "verify_installed.py"
        spec = importlib.util.spec_from_file_location("tracked_post_scorer", source)
        need(spec is not None and spec.loader is not None, "tracked post scorer missing")
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        result = module.score(args.root, args.case)
    print(json.dumps({"group": args.group, "case": args.case, "status": "PASS", "receipt": result},
                     ensure_ascii=True, sort_keys=True))


if __name__ == "__main__":
    main()
