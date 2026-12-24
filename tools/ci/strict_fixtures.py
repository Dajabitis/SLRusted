#!/usr/bin/env python3
"""Strict fixture gate: no fixture, no PASS.

Validates the trusted fixture inputs, runs the workspace tests with
`SLRUSTED_STRICT_FIXTURES=1`, and then classifies every result:
  * BLOCKED (exit 2) - a required fixture input is missing. Test execution is
    not attempted and cannot be reported as PASS.
  * FAIL (exit 1)    - the test command failed, or an explicit `skipped:`
    marker was emitted while strict mode was active.
  * PASS (exit 0)    - zero failures and zero skip markers. `ignored` tests are
    listed separately and are never counted as executed.
Runtime evidence is written through tools/ci/evidence_run.py and therefore
records commit SHA/tree, command, environment markers and log hashes.

Usage:
  python -I -B tools/ci/strict_fixtures.py --out-dir target/ci/strict -- \
      cargo test --locked --workspace --jobs 2 --no-fail-fast -- --test-threads=2 --nocapture
"""
from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent

SUMMARY = re.compile(
    r"test result: (ok|FAILED)\. (\d+) passed; (\d+) failed; (\d+) ignored; (\d+) measured; (\d+) filtered out"
)
PASS_LINE = re.compile(r"^test (.+?) \.\.\. ok$", re.M)
FAIL_LINE = re.compile(r"^test (.+?) \.\.\. FAILED$", re.M)
IGNORED_LINE = re.compile(r"^test (.+?) \.\.\. ignored", re.M)
SKIP_MARKER = re.compile(r"^.*skipped: .*$", re.M)

REQUIRED_FILES = {
    "SLRUSTED_TEST_DATA": ["schema/schema.json", "world/identities.json"],
    "SL_MANAGED": [],
}


def validate_inputs(root: Path) -> list[dict]:
    checks: list[dict] = []
    for var, relatives in REQUIRED_FILES.items():
        raw = os.environ.get(var)
        if not raw:
            checks.append({"check": var, "status": "MISSING", "detail": "environment variable unset"})
            continue
        path = Path(raw)
        if not path.is_dir():
            checks.append({"check": var, "status": "MISSING", "detail": f"not a directory: {path}"})
            continue
        missing = [rel for rel in relatives if not (path / rel).is_file()]
        checks.append({
            "check": var, "status": "MISSING" if missing else "OK",
            "detail": f"missing {missing}" if missing else str(path),
        })
    for var in ("SLFORGE_NETHOST", "SLFORGE_GAMEPLAY_HOST"):
        raw = os.environ.get(var)
        if not raw or not Path(raw).is_file():
            checks.append({"check": var, "status": "MISSING", "detail": raw or "environment variable unset"})
        else:
            checks.append({"check": var, "status": "OK", "detail": raw})
    if not os.environ.get("SLFORGE_TEST_LOG"):
        checks.append({"check": "SLFORGE_TEST_LOG", "status": "MISSING", "detail": "environment variable unset"})
    else:
        checks.append({"check": "SLFORGE_TEST_LOG", "status": "OK", "detail": "set"})
    workspace_data = root / "data"
    checks.append({
        "check": "workspace/data", "status": "OK" if workspace_data.is_dir() else "MISSING",
        "detail": str(workspace_data),
    })
    replay = root / "target/sl-bot-reports/local-session.json"
    checks.append({
        "check": "target/sl-bot-reports/local-session.json",
        "status": "OK" if replay.is_file() else "MISSING", "detail": str(replay),
    })
    return checks


def parse_logs(stdout: str, stderr: str) -> dict:
    combined = stdout + "\n" + stderr
    passed = PASS_LINE.findall(combined)
    failed = FAIL_LINE.findall(combined)
    ignored = IGNORED_LINE.findall(combined)
    skipped = SKIP_MARKER.findall(combined)
    results = []
    for m in SUMMARY.finditer(combined):
        results.append({
            "result": m.group(1), "passed": int(m.group(2)), "failed": int(m.group(3)),
            "ignored": int(m.group(4)), "measured": int(m.group(5)), "filtered": int(m.group(6)),
        })
    return {
        "summary_lines": results,
        "passed": len(passed),
        "failed": len(failed),
        "ignored": len(ignored),
        "skip_markers": skipped,
        "passed_names": passed,
        "failed_names": failed,
        "ignored_names": ignored,
    }


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--out-dir", type=Path, default=Path("target/ci/strict"))
    ap.add_argument("--label", default="strict-fixtures")
    ap.add_argument("--validate-only", action="store_true")
    ap.add_argument("--allow-missing-inputs", action="store_true",
                    help="diagnostics only: report BLOCKED instead of aborting")
    ap.add_argument("command", nargs=argparse.REMAINDER)
    args = ap.parse_args()

    command = args.command
    if command and command[0] == "--":
        command = command[1:]
    if not command:
        command = [
            "cargo", "test", "--locked", "--workspace", "--jobs", "2",
            "--no-fail-fast", "--", "--test-threads=2", "--nocapture",
        ]

    out_dir = (Path.cwd() / args.out_dir).resolve() if not args.out_dir.is_absolute() else args.out_dir
    out_dir.mkdir(parents=True, exist_ok=True)
    checks = validate_inputs(ROOT)
    missing = [c for c in checks if c["status"] != "OK"]

    report: dict = {
        "gate": "strict-fixtures",
        "project": "SLRusted",
        "inputs": checks,
        "required_inputs": "all present" if not missing else f"{len(missing)} missing",
        "command": command,
    }

    exit_code = 0
    if missing:
        report["status"] = "BLOCKED"
        report["reason"] = "required fixture input(s) missing; tests were not run"
        exit_code = 2
        print(f"[strict-fixtures] BLOCKED: {report['reason']}")
        for c in missing:
            print(f"  {c['check']}: {c['detail']}")
    elif args.validate_only:
        report["status"] = "OK-VALIDATED"
        report["reason"] = "all required fixture inputs present; tests not run in validate-only mode"
        print("[strict-fixtures] inputs OK (validate-only; no tests run)")
    else:
        evidence = [sys.executable, "-I", "-B", str(HERE / "evidence_run.py"),
                    "--label", args.label, "--out-dir", str(out_dir),
                    "--cwd", str(ROOT), "--env", "SLRUSTED_STRICT_FIXTURES=1",
                    "--", *command]
        env = dict(os.environ, SLRUSTED_STRICT_FIXTURES="1")
        proc = subprocess.run(evidence, env=env, check=False)
        meta_path = out_dir / f"{args.label}.meta.json"
        meta = json.loads(meta_path.read_text(encoding="utf-8")) if meta_path.is_file() else {}
        stdout = Path(meta["stdout_log"]).read_text(encoding="utf-8", errors="replace") if meta.get("stdout_log") else ""
        stderr = Path(meta["stderr_log"]).read_text(encoding="utf-8", errors="replace") if meta.get("stderr_log") else ""
        parsed = parse_logs(stdout, stderr)
        report.update({"meta": meta, "parsed": parsed, "exit_code": proc.returncode})
        if proc.returncode != 0:
            report["status"] = "FAIL"
            report["reason"] = f"test command exited {proc.returncode}"
            exit_code = 1
        elif parsed["skip_markers"]:
            report["status"] = "FAIL"
            report["reason"] = f"{len(parsed['skip_markers'])} skip marker(s) emitted in strict mode"
            exit_code = 1
        else:
            report["status"] = "PASS"
            report["reason"] = "zero failures and zero skip markers in strict mode"
            exit_code = 0

    (out_dir / "strict-fixtures-report.json").write_text(
        json.dumps(report, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"[strict-fixtures] status={report['status']}: {report.get('reason', '')}")
    return exit_code


if __name__ == "__main__":
    raise SystemExit(main())
