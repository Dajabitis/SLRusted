#!/usr/bin/env python3
"""Reproducible SCP:SL update workflow.

From a locally installed game build this script:
  1. checks the game files are present,
  2. extracts the schema into an isolated export directory and reads the game version,
  3. runs the asset extractor into the same directory,
  4. records a manifest with SHA-256 hashes of inputs and outputs,
  5. diffs the new export against the previous local export (default: data/),
  6. writes a compatibility report and lists potentially broken Rust handlers,
  7. optionally runs the test suites the diff recommends.

It never modifies gameplay code, never overwrites an existing export without --force,
and never touches the current schema/world: the new export lands in a separate directory.
Extracted output is private and must not be committed.

Usage:
  python -I tools/version-diff/update.py --game "C:/Program Files (x86)/Steam/steamapps/common/SCP Secret Laboratory Dedicated Server"
  python -I tools/version-diff/update.py --game <dir> --previous data --run-tests
  python -I tools/version-diff/update.py --self-test   # synthetic fixtures, no game needed

Requires: dotnet (schema-extract), the asset-extract venv (see README.md).
"""

from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from vdiff.engine import diff_exports, summarize  # noqa: E402
from vdiff.load import load_export  # noqa: E402

TOOLS = Path(__file__).resolve().parent.parent  # tools/
WORKSPACE = TOOLS.parent


def sha256(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def check_game(game: Path) -> list[str]:
    problems = []
    managed = game / "SCPSL_Data" / "Managed"
    for dll in ("Assembly-CSharp.dll", "Mirror.dll", "Mirror.Components.dll"):
        if not (managed / dll).is_file():
            problems.append(f"missing {managed / dll}")
    if not (game / "SCPSL_Data" / "globalgamemanagers").is_file():
        problems.append("missing SCPSL_Data/globalgamemanagers (not a Unity build?)")
    return problems


def run(cmd: list[str], cwd: Path | None = None) -> subprocess.CompletedProcess:
    print("+ " + " ".join(str(c) for c in cmd))
    return subprocess.run([str(c) for c in cmd], cwd=cwd, capture_output=True, text=True, encoding="utf-8", errors="replace")


def extract(game: Path, export: Path, force: bool) -> int:
    if export.exists() and any(export.iterdir()):
        if not force:
            print(f"error: {export} already exists; pass --force to overwrite it", file=sys.stderr)
            return 2
    export.mkdir(parents=True, exist_ok=True)
    schema_out = export / "schema" / "schema.json"
    r = run(["dotnet", "run", "-c", "Release", "--project", TOOLS / "schema-extract", "--",
             game / "SCPSL_Data" / "Managed", schema_out])
    print(r.stdout)
    if r.returncode != 0:
        print(r.stderr, file=sys.stderr)
        print("error: schema-extract failed", file=sys.stderr)
        return 2
    version = json.loads(schema_out.read_text(encoding="utf-8")).get("game_version", "unknown")
    print(f"game version: {version}")

    python = TOOLS / "asset-extract" / ".venv" / "Scripts" / "python.exe"
    if not python.is_file():
        python = TOOLS / "asset-extract" / ".venv" / "bin" / "python"
    if not python.is_file():
        print("error: asset-extract venv missing; create it (see README.md 'Generating local data')", file=sys.stderr)
        return 2
    r = run([python, "-I", TOOLS / "asset-extract" / "extract.py", game / "SCPSL_Data", export / "world"])
    print(r.stdout)
    if r.returncode != 0:
        print(r.stderr, file=sys.stderr)
        print("error: asset-extract failed", file=sys.stderr)
        return 2

    # manifest with hashes of the inputs we read and the outputs we produced
    managed = game / "SCPSL_Data" / "Managed"
    manifest = {
        "game_version": version,
        "created_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "game_dir": str(game),
        "input_hashes": {
            dll: sha256(managed / dll)
            for dll in ("Assembly-CSharp.dll", "Mirror.dll", "Mirror.Components.dll")
        },
        "output_hashes": {
            str(p.relative_to(export)).replace("\\", "/"): sha256(p)
            for p in sorted(export.rglob("*.json"))
        },
    }
    (export / "export_manifest.json").write_text(json.dumps(manifest, indent=1), encoding="utf-8")
    print(f"manifest written to {export / 'export_manifest.json'}")
    return 0


def report(export: Path, previous: Path, run_tests: bool) -> int:
    if export.resolve() == previous.resolve():
        print("error: the new export and previous export must be different directories", file=sys.stderr)
        return 2
    old = load_export(previous, "previous")
    new = load_export(export, "new")
    if old.schema is None or new.schema is None:
        print("error: both exports need a readable schema/schema.json", file=sys.stderr)
        return 2
    changes = diff_exports(old, new)
    summary = summarize(changes)
    doc = {
        "old_version": old.game_version,
        "new_version": new.game_version,
        "warnings": [f"[{e.label}] {w}" for e in (old, new) for w in e.warnings]
        + [f"[{e.label}] missing {m}" for e in (old, new) for m in e.missing],
        **summary,
    }
    out = export / "compatibility_report.json"
    out.write_text(json.dumps(doc, indent=1, ensure_ascii=False), encoding="utf-8")
    print(f"compatibility report: {out}")
    print(f"{old.game_version} -> {new.game_version}: "
          + ", ".join(f"{s}={n}" for s, n in summary["counts"].items()))

    if summary["breaking"]:
        print("\nPotentially broken Rust handlers/modules:")
        seen = set()
        for c in summary["breaking"]:
            for m in c["rust_modules"]:
                if m not in seen:
                    seen.add(m)
                    print(f"  {m}")
        print("\nBreaking changes:")
        for c in summary["breaking"][:40]:
            print(f"  {c['kind']} {c['area']}: {c['name']} - {c['detail']}")

    # coverage audit against the new export (read-only; the workspace code is unchanged)
    audit = TOOLS / "protocol-audit" / "audit.py"
    audit_failed = False
    if audit.is_file():
        r = run([sys.executable, "-I", audit, "scan", "--data", export,
                 "--workspace", WORKSPACE, "--out", export / "audit" / "coverage.json"])
        print(r.stdout)
        if r.returncode != 0:
            audit_failed = True
            print(r.stderr, file=sys.stderr)

    rc = 2 if audit_failed else (1 if summary["breaking"] else 0)
    if run_tests:
        suites: list[str] = []
        for c in summary["breaking"] + summary["behavior"]:
            for t in c["retest"]:
                if t not in suites:
                    suites.append(t)
        if not suites:
            suites = ["cargo test --workspace --no-fail-fast"]
        print("\nRunning recommended test suites (against the CURRENT data/, not the new export):")
        print("Use a separate workspace with the intended local data to test a new export.")
        failed = []
        for t in suites:
            r = run(t.split(), cwd=WORKSPACE)
            tail = (r.stdout or "")[-2000:] + (r.stderr or "")[-2000:]
            print(tail)
            if r.returncode != 0:
                failed.append(t)
        if failed:
            print("FAILED suites: " + ", ".join(failed))
            rc = max(rc, 1)
        else:
            print("all recommended suites passed")
    return rc


def self_test() -> int:
    """Runs the diff/report path on the committed synthetic fixtures (no game needed)."""
    fixtures = Path(__file__).resolve().parent / "tests" / "fixtures"
    old, new = fixtures / "old", fixtures / "new"
    if not old.is_dir() or not new.is_dir():
        print(f"error: synthetic fixtures missing under {fixtures}", file=sys.stderr)
        return 2
    import tempfile

    with tempfile.TemporaryDirectory() as tmp:
        export = Path(tmp) / "export"
        export.mkdir()
        # copy the synthetic "new" export into the isolated directory
        import shutil

        shutil.copytree(new, export, dirs_exist_ok=True)
        return report(export, old, run_tests=False)


def export_path(exports: Path, label: str, previous: Path) -> Path:
    """Keep extraction in a named child and away from the previous schema/world."""
    if label in ("", ".", "..") or "/" in label or "\\" in label or Path(label).name != label:
        raise ValueError("export label must be a single directory name")
    root = exports.resolve()
    output = (root / label).resolve()
    if output.parent != root:
        raise ValueError("export directory escapes the exports root")
    prior = previous.resolve()
    if output == prior or output in prior.parents:
        raise ValueError("export must not overwrite the previous data directory")
    for protected in (prior / "world", prior / "schema"):
        if output == protected or protected in output.parents:
            raise ValueError("export must not overwrite the previous schema or world")
    # Also protect a conventional data root even when --previous names another export.
    for part in (output, *output.parents):
        if part.name in ("world", "schema") and (part.parent / "schema").exists() and (part.parent / "world").exists():
            raise ValueError("export must not overwrite a data schema or world directory")
    return output


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--game", help="game installation directory (contains SCPSL_Data)")
    parser.add_argument("--previous", default=str(WORKSPACE / "data"), help="previous export to diff against")
    parser.add_argument("--exports", default=str(WORKSPACE / "data" / "exports"), help="isolated exports root")
    parser.add_argument("--label", help="export directory name (default: <version>-<timestamp>)")
    parser.add_argument("--force", action="store_true", help="allow overwriting an existing export directory")
    parser.add_argument("--run-tests", action="store_true", help="run the test suites the diff recommends")
    parser.add_argument("--report-only", help="skip extraction; report on an existing export directory")
    parser.add_argument("--self-test", action="store_true", help="run on synthetic fixtures; no game required")
    args = parser.parse_args(argv)

    if args.self_test:
        return self_test()
    if args.report_only:
        return report(Path(args.report_only), Path(args.previous), args.run_tests)
    if not args.game:
        print("error: --game is required (or use --self-test / --report-only).\n"
              "If the game build is not installed, run --self-test to exercise the tool on synthetic data.",
              file=sys.stderr)
        return 2
    game = Path(args.game)
    problems = check_game(game)
    if problems:
        for p in problems:
            print(f"error: {p}", file=sys.stderr)
        print("The game build is missing or incomplete. Install the Dedicated Server, "
              "or run --self-test to exercise the workflow on synthetic fixtures.", file=sys.stderr)
        return 2
    label = args.label or time.strftime("%Y%m%d-%H%M%S")
    try:
        export = export_path(Path(args.exports), label, Path(args.previous))
    except ValueError as error:
        print(f"error: {error}", file=sys.stderr)
        return 2
    rc = extract(game, export, args.force)
    if rc != 0:
        return rc
    return report(export, Path(args.previous), args.run_tests)


if __name__ == "__main__":
    sys.exit(main())
