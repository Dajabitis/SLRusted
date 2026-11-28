#!/usr/bin/env python3
"""SLRusted protocol coverage audit CLI.

Commands:
  scan     build the machine-readable coverage table (coverage.json)
  report   render Markdown / CSV from a scan (docs/protocol-coverage.md)
  compare  diff two coverage.json documents
  check    exit non-zero when regression thresholds are violated

All input is read-only. Game-derived data stays local; only synthetic fixtures are committed.

Examples:
  python tools/protocol-audit/audit.py scan --data data --out data/audit/coverage.json
  python tools/protocol-audit/audit.py report --coverage data/audit/coverage.json \
      --markdown docs/protocol-coverage.md --csv data/audit/coverage.csv
  python tools/protocol-audit/audit.py check --coverage data/audit/coverage.json \
      --baseline target/private/coverage-before.json
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from audit import data as datalib  # noqa: E402
from audit import rustscan  # noqa: E402
from audit.elements import Builder, load_verified  # noqa: E402
from audit.report import (  # noqa: E402
    compare_coverage,
    coverage_document,
    csv_rows,
    markdown,
    problem_lists,
)


def _workspace_root(start: Path) -> Path:
    for p in [start, *start.parents]:
        if (p / "Cargo.toml").is_file() and (p / "crates").is_dir():
            return p
    return start


def cmd_scan(args: argparse.Namespace) -> int:
    root = _workspace_root(Path(args.workspace).resolve())
    data_dir = Path(args.data).resolve()
    d = datalib.load(data_dir)
    idx = rustscan.build(root)
    verified = load_verified(Path(args.verified)) if args.verified else {}
    builder = Builder(d, idx, verified)
    elements = builder.build_all()
    warnings = d.warnings + builder.notes
    doc = coverage_document(elements, d.game_version, warnings, d.loaded, d.missing)
    problems = problem_lists(doc, d.schema, idx)
    doc["problems"] = problems
    out = Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(doc, indent=1, ensure_ascii=False), encoding="utf-8")
    c = doc["counts"]
    print(f"game version   {doc['game_version']}")
    print(f"elements       {c['total']}")
    for status, n in c["by_status"].items():
        print(f"  {status:16s} {n}")
    print(f"unhandled messages   {len(problems['unhandled_messages'])}")
    print(f"orphaned tests       {len(problems['orphaned_tests'])}")
    print(f"dirty-bit mismatches {len(problems['syncvar_dirty_mismatches'])}")
    for w in warnings:
        print(f"warning: {w}")
    print(f"written to {out}")
    return 0


def cmd_report(args: argparse.Namespace) -> int:
    doc = json.loads(Path(args.coverage).read_text(encoding="utf-8-sig"))
    problems = doc.get("problems") or problem_lists(doc, None, None)
    if args.markdown:
        text = markdown(doc, problems, max_rows=args.max_rows)
        p = Path(args.markdown)
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(text, encoding="utf-8", newline="\n")
        print(f"markdown written to {p}")
    if args.csv:
        p = Path(args.csv)
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(csv_rows(doc), encoding="utf-8", newline="\n")
        print(f"csv written to {p}")
    if not args.markdown and not args.csv:
        print(markdown(doc, problems, max_rows=args.max_rows))
    return 0


def cmd_compare(args: argparse.Namespace) -> int:
    old = json.loads(Path(args.old).read_text(encoding="utf-8-sig"))
    new = json.loads(Path(args.new).read_text(encoding="utf-8-sig"))
    diff = compare_coverage(old, new)
    text = json.dumps(diff, indent=1, ensure_ascii=False)
    if args.out:
        Path(args.out).write_text(text, encoding="utf-8")
        print(f"written to {args.out}")
    else:
        print(text)
    print(f"added {len(diff['added'])}, removed {len(diff['removed'])}, changed {len(diff['changed'])}")
    return 0


def cmd_check(args: argparse.Namespace) -> int:
    doc = json.loads(Path(args.coverage).read_text(encoding="utf-8-sig"))
    failures: list[str] = []
    problems = doc.get("problems") or {}
    if "schema/schema.json" in doc.get("data_missing", []):
        failures.append("schema/schema.json is missing; protocol coverage cannot be checked")
    if problems.get("syncvar_dirty_mismatches"):
        failures.append(f"{len(problems['syncvar_dirty_mismatches'])} SyncVar dirty-bit mismatches")
    if args.max_orphaned is not None and len(problems.get("orphaned_tests", [])) > args.max_orphaned:
        failures.append(f"orphaned tests {len(problems['orphaned_tests'])} > {args.max_orphaned}")
    if args.baseline:
        base = json.loads(Path(args.baseline).read_text(encoding="utf-8-sig"))
        baseline_version = base.get("tool_version")
        if baseline_version and baseline_version != doc.get("tool_version"):
            failures.append("scanner version differs from baseline; regenerate the baseline locally")
        missing_inputs = sorted(set(base.get("data_loaded", [])) & set(doc.get("data_missing", [])))
        if missing_inputs:
            failures.append("baseline inputs missing: " + ", ".join(missing_inputs))
        if "elements" in base:
            diff = compare_coverage(base, doc)
            if diff["removed"] and not args.allow_removed:
                failures.append(f"{len(diff['removed'])} elements disappeared since the baseline")
        # counts-only baselines are committed (no game-derived names); full
        # coverage.json baselines stay local.
        base_counts = base.get("counts", {}).get("by_category", {})
        new_counts = doc.get("counts", {}).get("by_category", {})
        for cat, row in base_counts.items():
            was = row.get("IMPLEMENTED", 0) + row.get("CLIENT_VERIFIED", 0)
            now_row = new_counts.get(cat, {})
            now = now_row.get("IMPLEMENTED", 0) + now_row.get("CLIENT_VERIFIED", 0)
            if now < was:
                failures.append(f"{cat}: implemented coverage dropped {was} -> {now}")
    if failures:
        for f in failures:
            print(f"CHECK FAILED: {f}")
        return 1
    print("check passed")
    return 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)

    p = sub.add_parser("scan", help="build coverage.json from data/ and the Rust workspace")
    p.add_argument("--data", default="data", help="local data root (schema/, world/)")
    p.add_argument("--workspace", default=".", help="workspace root (defaults to cwd)")
    p.add_argument("--out", default="data/audit/coverage.json")
    p.add_argument("--verified", default=str(Path(__file__).parent / "client_verified.json"),
                   help="owner-maintained client verification records")
    p.set_defaults(fn=cmd_scan)

    p = sub.add_parser("report", help="render Markdown/CSV from coverage.json")
    p.add_argument("--coverage", default="data/audit/coverage.json")
    p.add_argument("--markdown", help="output .md path (omit to print)")
    p.add_argument("--csv", help="output .csv path")
    p.add_argument("--max-rows", type=int, default=0, help="cap long lists (0 = no cap)")
    p.set_defaults(fn=cmd_report)

    p = sub.add_parser("compare", help="diff two coverage.json documents")
    p.add_argument("old")
    p.add_argument("new")
    p.add_argument("--out")
    p.set_defaults(fn=cmd_compare)

    p = sub.add_parser("check", help="regression gate for CI / the update workflow")
    p.add_argument("--coverage", default="data/audit/coverage.json")
    p.add_argument("--baseline", help="previous coverage.json to compare against")
    p.add_argument("--allow-removed", action="store_true", help="do not fail on removed elements")
    p.add_argument("--max-orphaned", type=int, default=None)
    p.set_defaults(fn=cmd_check)

    args = parser.parse_args(argv)
    return args.fn(args)


if __name__ == "__main__":
    sys.exit(main())
