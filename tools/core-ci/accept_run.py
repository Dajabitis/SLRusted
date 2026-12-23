"""Accept a nominated exact run from its terminal receipt AND raw libtest evidence. Never runs Cargo."""
import argparse
import hashlib
import importlib.util
import json
from pathlib import Path
import re
import sys

spec = importlib.util.spec_from_file_location("core", Path(__file__).with_name("core.py"))
core = importlib.util.module_from_spec(spec)
spec.loader.exec_module(core)


def read(path):
    return path.read_text(encoding="utf-8-sig")


def checked_run(directory, name):
    if read(directory / (name + ".rc")).strip() != "0":
        raise ValueError(f"{name}: process did not exit zero")
    return read(directory / (name + ".stdout")), read(directory / (name + ".stderr"))


def accept(nomination, expected_hash, run_dir, platform):
    if hashlib.sha256(nomination.read_bytes()).hexdigest() != expected_hash.lower():
        raise ValueError("nomination SHA-256 mismatch")
    plan = core.load(nomination)
    wanted = plan["targets"][platform]
    if (not wanted or not any(row["new"] for row in wanted.values())
            or not re.fullmatch(r"[a-f0-9]{40}", plan["production_sha"])
            or not re.fullmatch(r"[a-f0-9]{40}", plan["catalog_git"])):
        raise ValueError("invalid nomination")
    report = {"platform": platform, "production_sha": plan["production_sha"],
              "catalog_git": plan["catalog_git"], "nomination_sha256": expected_hash.lower(),
              "full_parity": "NOT RUN", "verified_by_target": {}}
    terminal = run_dir / "receipt.json"
    if not terminal.is_file():
        return dict(report, status="NOT RUN", reason="no terminal receipt")
    receipt = core.load(terminal)
    if receipt["status"] in {"ADMITTING", "RUNNING"}:
        return dict(report, status="HOLD", reason="run is not terminal")
    if (receipt["status"] != "SCOPED_PASS" or receipt["platform"] != platform
            or receipt["production_sha"] != plan["production_sha"] or receipt["catalog_git"] != plan["catalog_git"]
            or receipt["admission_sha256"] != expected_hash.lower() or set(receipt["tests"]) != set(wanted)):
        raise ValueError("terminal receipt does not match the nominated experiment")
    for target, row in sorted(wanted.items()):
        if not re.fullmatch(r"[A-Za-z0-9_-]+", target):
            raise ValueError("invalid target")
        elected, previous, item = row["new"], row["previously_passed"], receipt["tests"][target]
        if (len(set(previous + elected)) != len(previous) + len(elected)
                or len(previous) + len(elected) != row["catalog_core_count"] or elected != sorted(elected)
                or item["selected"] != len(elected) or sorted(item["passed"]) != elected
                or item["sha256"] != row["artifact"]["sha256"] or not re.fullmatch(r"[a-f0-9]{64}", item["sha256"])):
            raise ValueError(f"{target}: digest, duplicate or selector mismatch")
        if not all(core.IDENT.fullmatch(n) for n in elected + previous):
            raise ValueError(f"{target}: malformed selector")
        names_output, err = checked_run(run_dir, target + "-list")
        ignored_output, ignored_err = checked_run(run_dir, target + "-ignored")
        listed, ignored = core.declarations(names_output), core.declarations(ignored_output)
        if err.strip() or ignored_err.strip() or not ignored <= listed or not set(elected) <= listed - ignored:
            raise ValueError(f"{target}: selection is not an ordinary, listed, nonignored case")
        names = {path.name for path in run_dir.glob(target + "-batch-*.*")}
        expected = set()
        for i, batch in enumerate(core.selector_batches(elected)):
            name = f"{target}-batch-{i}"
            expected.update(name + "." + s for s in ("stdout", "stderr", "rc"))
            stdout, stderr = checked_run(run_dir, name)
            core.verify_run(stdout, stderr, batch)
        if names != expected:
            raise ValueError(f"{target}: unexpected or incomplete batch files")
        report["verified_by_target"][target] = {"newly_passed": len(elected), "executable_sha256": item["sha256"]}
    return dict(report, status="SCOPED PASS", newly_passed=sum(len(r["new"]) for r in wanted.values()))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--nomination", type=Path, required=True)
    parser.add_argument("--nomination-sha256", required=True, help="trusted digest supplied by the coordinator")
    parser.add_argument("--run-dir", type=Path, required=True)
    parser.add_argument("--platform", required=True, choices=["Windows", "Linux"])
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    try:
        result = accept(args.nomination, args.nomination_sha256, args.run_dir, args.platform)
    except (OSError, ValueError, KeyError, TypeError) as err:
        result = {"status": "FAIL", "reason": str(err), "full_parity": "NOT RUN"}
    core.store(args.out, result)
    print(f"{result['status']}: {args.out}")
    return 0 if result["status"] == "SCOPED PASS" else 2 if result["status"] in ("NOT RUN", "HOLD") else 1


if __name__ == "__main__":
    sys.exit(main())
