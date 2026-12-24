"""Conservative source-only candidate hints for every enrolled native harness.

This scanner never grants admission: Rust cfg, macro expansion, module resolution and
same-leaf test names require physical default-feature unfiltered/ignored libtest lists.
"""
import argparse
import collections
import importlib.util
import json
from pathlib import Path, PurePosixPath
import re
import subprocess
import sys


HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("core", HERE / "core.py")
core = importlib.util.module_from_spec(spec)
spec.loader.exec_module(core)
ATTRIBUTE = r"(?:test|[A-Za-z_][A-Za-z0-9_]*(?:::[A-Za-z_][A-Za-z0-9_]*)*::test(?:\([^\n]*\))?|cfg_attr\([^\n]*,\s*test(?:\s*,[^\n]*)?\))"
TEST_ATTRIBUTE = re.compile(r"(?m)^[ \t]*#\[(" + ATTRIBUTE + r")\][ \t]*$")
TEST_DECLARATION = re.compile(
    r"(?m)^[ \t]*#\[(?P<attribute>" + ATTRIBUTE + r")\][ \t]*\n"
    r"(?:[ \t]*#\[[^\]]*\][ \t]*\n|[ \t]*//[^\n]*\n|[ \t]*\n)*"
    r"[ \t]*(?:pub(?:\([^\n]*\))?[ \t]+)?(?:async[ \t]+)?fn[ \t]+(?P<name>[A-Za-z_][A-Za-z0-9_]*)[ \t]*\(")
PATH_ATTRIBUTE = re.compile(r'(?m)^\s*#\[path\s*=\s*"([^"\n]+)"\s*\]')
MODULE = re.compile(r"(?m)^[ \t]*(?:pub(?:\([^\n]*\))?[ \t]+)?mod[ \t]+([A-Za-z_][A-Za-z0-9_]*)[ \t]*;")


def tracked_rust(root):
    out = {}
    raw = subprocess.check_output(["git", "ls-tree", "-r", "-z", "HEAD"], cwd=root, timeout=60)
    for item in raw.split(b"\0"):
        if item:
            head, path = item.decode("utf-8").split("\t", 1)
            mode, kind, blob = head.split()
            if kind == "blob" and mode in ("100644", "100755") and path.endswith(".rs"):
                out[path] = blob
    return out


def source_text(root, path):
    file = (root / path).resolve(strict=True)
    if not file.is_relative_to(root):
        raise ValueError(f"tracked Rust source outside checkout: {path}")
    return file.read_text(encoding="utf-8")


def scoped_files(root, row, tracked):
    """Overapproximate ordinary source scope, with explicit path/module hints, not Rust resolution."""
    source = PurePosixPath(row["source"])
    if source.as_posix() not in tracked:
        raise ValueError(f"untracked target source: {source}")
    files = {source.as_posix()}
    if row["kind"] == "lib":
        prefix = source.parent.as_posix() + "/"
        candidates = [p for p in tracked if p.startswith(prefix)]
        files.update(p for p in candidates if not p.startswith(prefix + "bin/") and p != prefix + "main.rs")
    elif source.name in ("main.rs", "mod.rs"):
        files.update(p for p in tracked if p.startswith(source.parent.as_posix() + "/"))
    else:
        files.update(p for p in tracked if p.startswith(source.with_suffix("").as_posix() + "/"))
    unresolved = set()
    scanned = set()
    while pending := files - scanned:
        for path in sorted(pending):
            scanned.add(path)
            text = source_text(root, path)
            parent = (root / path).parent
            for attr in PATH_ATTRIBUTE.findall(text):
                candidate = (parent / attr).resolve()
                if candidate.is_relative_to(root) and candidate.relative_to(root).as_posix() in tracked:
                    files.add(candidate.relative_to(root).as_posix())
                else:
                    # No path contents or external access for unverified references.
                    unresolved.add(path)
            source_path = PurePosixPath(path)
            dirs = (source_path.parent, source_path.with_suffix(""))
            for name in MODULE.findall(text):
                for directory in dirs:
                    for candidate in (directory / (name + ".rs"), directory / name / "mod.rs"):
                        if candidate.as_posix() in tracked:
                            files.add(candidate.as_posix())
    return files, unresolved


def declarations(text):
    """Direct attribute/function hints only; no cfg evaluation or macro expansion."""
    matches = list(TEST_DECLARATION.finditer(text))
    mapped = {m.start() for m in matches}
    found = [{"leaf": m["name"], "attribute": m["attribute"],
              "line": text.count("\n", 0, m.start("name")) + 1} for m in matches]
    unmatched = [text.count("\n", 0, m.start()) + 1 for m in TEST_ATTRIBUTE.finditer(text) if m.start() not in mapped]
    return found, unmatched


def audit_target(root, row, tracked, cache):
    files, unresolved = scoped_files(root, row, tracked)
    seen = collections.defaultdict(list)
    unmatched_attributes = {}
    for path in sorted(files):
        if path not in cache:
            cache[path] = declarations(source_text(root, path))
        found, unmatched = cache[path]
        if unmatched:
            unmatched_attributes[path] = unmatched
        for case in found:
            seen[case["leaf"]].append({**case, "source": path, "blob": tracked[path]})
    known = collections.defaultdict(list)
    selectors = [selector for kind in core.CLASSES for selector in row.get(kind, [])]
    selectors.extend(core.platform_core_names(row))
    for selector in selectors:
        known[selector.rsplit("::", 1)[-1]].append(selector)
    unmatched = [case for leaf, cases in sorted(seen.items()) if leaf not in known for case in cases]
    ambiguous = {leaf: {"source_cases": cases, "catalog_selectors": sorted(known[leaf])}
                 for leaf, cases in sorted(seen.items()) if leaf in known and (len(cases) != 1 or len(known[leaf]) != 1)}
    return {"source_files_scanned": len(files), "direct_declaration_hints": sum(map(len, seen.values())),
            "catalog_selectors": sum(map(len, known.values())), "unmatched_source_leaves": unmatched,
            "ambiguous_leaves": ambiguous, "catalog_selectors_without_direct_leaf_hint":
            sorted(selector for leaf, names in known.items() if leaf not in seen for selector in names),
            "unmatched_test_attributes": unmatched_attributes, "unresolved_path_source_files": sorted(unresolved),
            "test_execution": "NOT RUN", "admission": "NOT GRANTED"}


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--checkout", type=Path, default=core.ROOT)
    ap.add_argument("--out", type=Path, required=True)
    args = ap.parse_args(argv)
    root = args.checkout.resolve()
    report = {"status": "FAIL", "scope": "source-only leaf comparison for all enrolled native targets",
              "limitations": "overapproximate source scope, direct attributes only; no exact module resolution, cfg, macros, ignored disposition or execution proof",
              "test_execution": "NOT RUN", "full_parity": "NOT RUN", "targets": {}}
    try:
        report["source_revision"] = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=root, text=True, timeout=30).strip()
        core.require(not subprocess.check_output(["git", "status", "--porcelain"], cwd=root, text=True, timeout=60).strip(),
                     "source audit requires a clean checkout")
        targets = core.policy(root / "tools/core-ci/catalog.json")
        tracked = tracked_rust(root)
        cache = {}
        report["targets"] = {key: audit_target(root, row, tracked, cache) for key, row in sorted(targets.items())}
        report["status"] = "SOURCE HINTS ONLY"
    except (ValueError, KeyError, TypeError, OSError, subprocess.SubprocessError) as err:
        report["error"] = str(err)
    core.store(args.out, report)
    print(f"{report['status']}: {args.out}")
    return int(report["status"] == "FAIL")


if __name__ == "__main__":
    sys.exit(main())
