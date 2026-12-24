#!/usr/bin/env python3
"""Run one command and bind its raw output to the exact source revision.

Every record written by this tool carries:
  * commit SHA (`git rev-parse HEAD`) and tree SHA (`HEAD^{tree}`)
  * branch, dirty flag and `git status --porcelain` digest
  * the exact argv, cwd, platform and toolchain versions
  * start/end UTC timestamps and resource snapshot at start
  * SHA-256 + byte size of the saved stdout and stderr logs
  * the child exit code

Usage:
  python tools/ci/evidence_run.py --label sl-game-lib --out-dir <dir> -- \
      cargo test -p sl-game --lib

The helper is intentionally dependency-free (stdlib only). It never interprets
the result: an exit code other than zero is recorded as-is and returned to the
caller. `--allow-dirty` records a dirty tree explicitly; by default a dirty
tree is recorded and marked `"dirty": true` so reports cannot silently claim a
clean checkout.
"""
from __future__ import annotations

import argparse
import csv
import datetime as _dt
import hashlib
import json
import os
import platform
import shutil
import subprocess
import sys
from pathlib import Path


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def run_text(argv: list[str], cwd: Path) -> str:
    try:
        proc = subprocess.run(
            argv, cwd=str(cwd), text=True, encoding="utf-8", errors="replace",
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, check=False,
        )
        return proc.stdout.strip()
    except OSError as error:
        return f"<unavailable: {error}>"


def git(cwd: Path, *args: str) -> str:
    return run_text(["git", *args], cwd)


def resource_snapshot() -> dict:
    snap: dict = {}
    if sys.platform.startswith("win"):
        try:
            snap["disk"] = {
                "C_free_gib": round(shutil.disk_usage("C:/").free / (1024 ** 3), 2),
                "D_free_gib": round(shutil.disk_usage("D:/").free / (1024 ** 3), 2),
            }
        except OSError:
            pass
        try:
            import ctypes

            class MEMORYSTATUSEX(ctypes.Structure):
                _fields_ = [
                    ("dwLength", ctypes.c_ulong),
                    ("dwMemoryLoad", ctypes.c_ulong),
                    ("ullTotalPhys", ctypes.c_ulonglong),
                    ("ullAvailPhys", ctypes.c_ulonglong),
                    ("ullTotalPageFile", ctypes.c_ulonglong),
                    ("ullAvailPageFile", ctypes.c_ulonglong),
                    ("ullTotalVirtual", ctypes.c_ulonglong),
                    ("ullAvailVirtual", ctypes.c_ulonglong),
                    ("ullAvailExtendedVirtual", ctypes.c_ulonglong),
                ]

            stat = MEMORYSTATUSEX()
            stat.dwLength = ctypes.sizeof(MEMORYSTATUSEX)
            if ctypes.windll.kernel32.GlobalMemoryStatusEx(ctypes.byref(stat)):
                snap["ram_free_gib"] = round(stat.ullAvailPhys / (1024 ** 3), 2)
        except Exception:  # noqa: BLE001 - snapshot is diagnostics only
            pass
    else:
        try:
            usage = shutil.disk_usage("/")
            snap["disk"] = {"root_free_gib": round(usage.free / (1024 ** 3), 2)}
        except OSError:
            pass
        try:
            snap["ram_free_gib"] = round(
                sum(
                    int(line.split()[1]) * 1024
                    for line in Path("/proc/meminfo").read_text().splitlines()
                    if line.startswith("MemAvailable:")
                ) / (1024 ** 3), 2
            )
        except Exception:  # noqa: BLE001
            pass
    return snap


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--label", required=True)
    ap.add_argument("--out-dir", required=True, type=Path)
    ap.add_argument("--cwd", default=".")
    ap.add_argument("--commit", default=None, help="commit the run is intended to qualify (default: HEAD)")
    ap.add_argument("--allow-dirty", action="store_true",
                    help="keep the record but do not fail when the tree is dirty")
    ap.add_argument("--summary", type=Path, default=None)
    ap.add_argument("--env", action="append", default=[],
                    help="extra env marker to record, e.g. SLRUSTED_STRICT_FIXTURES=1")
    ap.add_argument("command", nargs=argparse.REMAINDER)
    args = ap.parse_args()

    command = args.command
    if command and command[0] == "--":
        command = command[1:]
    if not command:
        ap.error("a command is required after --")

    cwd = Path(args.cwd).resolve()
    out_dir: Path = args.out_dir.resolve()
    out_dir.mkdir(parents=True, exist_ok=True)

    head = git(cwd, "rev-parse", "HEAD")
    tree = git(cwd, "rev-parse", "HEAD^{tree}")
    branch = git(cwd, "rev-parse", "--abbrev-ref", "HEAD")
    status = git(cwd, "status", "--porcelain")
    dirty = bool(status)
    intended = args.commit or head

    started = _dt.datetime.now(_dt.timezone.utc)
    stdout_path = out_dir / f"{args.label}.stdout.log"
    stderr_path = out_dir / f"{args.label}.stderr.log"

    env_markers = {}
    for item in args.env:
        key, _, value = item.partition("=")
        env_markers[key] = {"value": value, "present": key in os.environ}

    proc = subprocess.run(
        command, cwd=str(cwd), stdout=subprocess.PIPE, stderr=subprocess.PIPE,
        check=False,
    )
    finished = _dt.datetime.now(_dt.timezone.utc)
    stdout_path.write_bytes(proc.stdout)
    stderr_path.write_bytes(proc.stderr)

    meta = {
        "label": args.label,
        "project": "SLRusted",
        "commit_sha": head,
        "tree_sha": tree,
        "intended_commit": intended,
        "head_matches_intended": head == intended,
        "branch": branch,
        "dirty": dirty,
        "git_status_porcelain_sha256": hashlib.sha256(status.encode()).hexdigest(),
        "git_status_porcelain_lines": len(status.splitlines()),
        "command": command,
        "command_display": " ".join(
            f'"{c}"' if any(ch.isspace() for ch in c) else c for c in command
        ),
        "cwd": str(cwd),
        "platform": platform.platform(),
        "python": sys.version.split()[0],
        "cargo": run_text(["cargo", "--version"], cwd),
        "rustc": run_text(["rustc", "--version"], cwd),
        "started_utc": started.isoformat(),
        "finished_utc": finished.isoformat(),
        "duration_seconds": round((finished - started).total_seconds(), 3),
        "exit_code": proc.returncode,
        "resources": resource_snapshot(),
        "env_markers": env_markers,
        "stdout_log": str(stdout_path),
        "stderr_log": str(stderr_path),
        "stdout_sha256": sha256_file(stdout_path),
        "stderr_sha256": sha256_file(stderr_path),
        "stdout_bytes": stdout_path.stat().st_size,
        "stderr_bytes": stderr_path.stat().st_size,
    }
    meta_path = out_dir / f"{args.label}.meta.json"
    meta_path.write_text(json.dumps(meta, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")

    summary = args.summary or out_dir / "summary.csv"
    new_file = not summary.exists()
    with summary.open("a", newline="", encoding="utf-8") as f:
        writer = csv.writer(f)
        if new_file:
            writer.writerow([
                "label", "commit_sha", "tree_sha", "branch", "dirty", "exit_code",
                "duration_seconds", "started_utc", "command", "stdout_sha256",
                "stderr_sha256", "stdout_log", "stderr_log", "meta",
            ])
        writer.writerow([
            meta["label"], head, tree, branch, dirty, proc.returncode,
            meta["duration_seconds"], meta["started_utc"], meta["command_display"],
            meta["stdout_sha256"], meta["stderr_sha256"], meta["stdout_log"],
            meta["stderr_log"], str(meta_path),
        ])
    print(f"[evidence] {meta_path} exit={proc.returncode} sha={head[:12]} tree={tree[:12]} dirty={dirty}")
    if dirty and not args.allow_dirty:
        print("[evidence] WARNING: run used a dirty working tree; record marks dirty=true")
    return proc.returncode


if __name__ == "__main__":
    raise SystemExit(main())
