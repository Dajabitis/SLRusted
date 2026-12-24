#!/usr/bin/env python3
"""Inventory fixture-gated test functions and whether they are strict-aware.

This is the tool behind REV-0601's skip accounting. A fixture-gated test is a
`#[test]` function that can return before its assertions because an external
fixture (game data, managed assemblies, ...) is absent. In a plain
`cargo test --workspace` run those tests print `ok` and are counted as passed
even though no assertion executed. This tool makes that set explicit and lists
which files already route the skip through `SLRUSTED_STRICT_FIXTURES` /
`fixture_guard::missing` (strict mode then fails instead of passing).

Usage:
  python tools/ci/fixture_gate_inventory.py --out target/ci/fixture-gates.json
  python tools/ci/fixture_gate_inventory.py --check-strict

`--check-strict` exits non-zero when a fixture-gated file has no strict guard.
It is a static review aid, not proof that the strict run executes the tests.
"""
from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

ROOTS = [Path("crates/sl-game/tests"), Path("crates/slrusted/tests")]

# `let Some(<binding>) = <expr> else { return ... };` where <expr> names a
# fixture. Both `return;` and `return` (no semicolon) occur in the tree.
LET_ELSE = re.compile(
    r"let\s+Some\(([^)]*)\)\s*=\s*(.*?)\s*else\s*\{\s*"
    r"(?:(?:strict_fixture_missing!|fixture_guard::missing|scp_fixtures::missing)[^;]*;\s*)?"
    r"return\s*;?\s*\};",
    re.S,
)
# `if <fixture missing check> { [marker;] return; }`
IF_GUARD = re.compile(
    r"if\s+([^{}]*?(?:fixture|SLRUSTED_|\.exists\(\))[^{}]*)\{\s*"
    r"(?:(?:strict_fixture_missing!|fixture_guard::missing|scp_fixtures::missing)[^;]*;\s*)?"
    r"return\s*;?\s*\}",
    re.S,
)
# Any explicit strict/skip marker inside a test body.
STRICT_CALL = re.compile(
    r"(?:strict_fixture_missing!|fixture_guard::missing|scp_fixtures::missing)"
)


def strip_code(src: str) -> str:
    """Remove comments and string/char literals so braces can be matched."""
    out = []
    i, n = 0, len(src)
    state = None
    while i < n:
        c = src[i]
        nxt = src[i + 1] if i + 1 < n else ""
        if state is None:
            if c == "/" and nxt == "/":
                state = "line"; i += 2; continue
            if c == "/" and nxt == "*":
                state = "block"; i += 2; continue
            if c == '"':
                state = "str"; i += 1; continue
            if c == "'":
                m = re.match(r"'(?:\\.|[^\\'])'", src[i:])
                if m:
                    i += m.end(); continue
                out.append(c); i += 1; continue
            out.append(c); i += 1
        elif state == "line":
            if c == "\n":
                state = None; out.append("\n")
            i += 1
        elif state == "block":
            if c == "*" and nxt == "/":
                state = None; i += 2; continue
            if c == "\n":
                out.append("\n")
            i += 1
        elif state == "str":
            if c == "\\":
                i += 2; continue
            if c == '"':
                state = None
            out.append("\n" if c == "\n" else " ")
            i += 1
    return "".join(out)


def test_bodies(src: str):
    clean = strip_code(src)
    for m in re.finditer(r"#\[test\]", clean):
        fm = re.search(r"\bfn\s+([A-Za-z0-9_]+)\s*\(", clean[m.end():])
        if not fm:
            continue
        ob = clean.find("{", m.end() + fm.end())
        if ob < 0:
            continue
        depth, i = 0, ob
        while i < len(clean):
            if clean[i] == "{":
                depth += 1
            elif clean[i] == "}":
                depth -= 1
                if depth == 0:
                    break
            i += 1
        yield fm.group(1), clean[ob:i + 1]


def is_fixture_gated(body: str) -> tuple[bool, str | None]:
    for m in LET_ELSE.finditer(body):
        rhs = m.group(2)
        if "fixture" in rhs.lower():
            return True, f"let-else: {m.group(1).strip()} = {rhs.strip()[:80]}"
    for m in IF_GUARD.finditer(body):
        return True, f"if-guard: {m.group(1).strip()[:80]}"
    if STRICT_CALL.search(body):
        return True, "explicit strict/skip guard"
    return False, None


def scan(root: Path) -> dict:
    files = []
    total_tests = 0
    total_gated = 0
    for base in ROOTS:
        base = root / base
        if not base.exists():
            continue
        for path in sorted(base.rglob("*.rs")):
            src = path.read_text(encoding="utf-8", errors="replace")
            if "#[test]" not in src:
                continue
            strict = (
                ("SLRUSTED_STRICT_FIXTURES" in src)
                or ("fixture_guard::" in src)
                or ("scp_fixtures::" in src)
                or ("strict_fixture_missing!" in src)
            )
            gated = []
            n = 0
            for name, body in test_bodies(src):
                n += 1
                hit, why = is_fixture_gated(body)
                if hit:
                    gated.append({"test": name, "gate": why})
            total_tests += n
            if gated:
                total_gated += len(gated)
                files.append({
                    "file": path.relative_to(root).as_posix(),
                    "tests": n,
                    "gate_count": len(gated),
                    "strict": strict,
                    "gated": gated,
                })
    return {
        "roots": [str(r) for r in ROOTS],
        "test_functions": total_tests,
        "gated_test_functions": total_gated,
        "gated_files": len(files),
        "strict_unaware_files": sum(1 for f in files if not f["strict"]),
        "files": files,
    }


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--checkout", type=Path, default=Path("."))
    ap.add_argument("--out", type=Path)
    ap.add_argument("--check-strict", action="store_true")
    args = ap.parse_args()
    report = scan(args.checkout.resolve())
    text = json.dumps(report, indent=2, ensure_ascii=False)
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(text + "\n", encoding="utf-8")
    print(
        f"test_functions={report['test_functions']} "
        f"gated_test_functions={report['gated_test_functions']} "
        f"gated_files={report['gated_files']} "
        f"strict_unaware_files={report['strict_unaware_files']}"
    )
    for f in report["files"]:
        if not f["strict"]:
            print(f"  NO-STRICT {f['file']}: {f['gate_count']} gated tests")
    if args.check_strict and report["strict_unaware_files"]:
        print("FAIL: fixture-gated files without a strict guard", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
