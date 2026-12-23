"""Check workspace target coverage before Core compiles anything. No tests run here."""
import argparse
import json
import re
from pathlib import Path
import subprocess
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
BASELINE = HERE / "workspace-targets.txt"


def target_rows(meta, root):
    root = root.resolve()
    members = set(meta["workspace_members"])
    default = set(meta["workspace_default_members"])
    if not default <= members:
        raise ValueError("invalid default workspace members")
    rows = {}
    for pkg in meta["packages"]:
        if pkg["id"] not in members:
            continue
        for t in pkg["targets"]:
            key = "/".join([pkg["name"], "+".join(t["kind"]), t["name"]])
            if key in rows or not all(type(t[f]) is bool for f in ("test", "doctest")):
                raise ValueError(f"duplicate target or invalid Cargo flags: {key}")
            source = Path(t["src_path"]).resolve().relative_to(root).as_posix()
            required = sorted(t.get("required-features", []))
            rows[key] = "\t".join((key, source, "default" if pkg["id"] in default else "optional-member",
                                   "test" if t["test"] else "-", "doc" if t["doctest"] else "-",
                                   ",".join(required) or "-"))
    if not rows:
        raise ValueError("empty workspace target catalog")
    return rows


def compare(rows, expected, enrolled):
    baseline = expected.splitlines()
    if sorted(set(baseline)) != baseline:
        raise ValueError("duplicate or unsorted baseline")
    add = sorted(set(rows.values()) - set(baseline))
    remove = sorted(set(baseline) - set(rows.values()))
    native = {k for k in rows if k.split("/")[1] in {"lib", "bin", "test"}}
    return {
        "status": "DRIFT" if add or remove or not enrolled <= native else "TARGETS VERIFIED",
        "target_rows": len(rows),
        "native_candidates": len(native),
        "enrolled_targets": len(enrolled),
        "outside_enrolled_native": sorted(native-enrolled),
        "missing_enrolled_native": sorted(enrolled-native),
        "current_doctest_targets": sorted(k for k, row in rows.items() if row.split("\t")[4] == "doc"),
        "added_or_changed": add, "removed_or_changed": remove,
        "test_execution": "NOT RUN", "full_parity": "NOT RUN",
    }


def committed_blobs(root, paths):
    if not paths:
        return {}
    raw = subprocess.check_output(["git", "ls-tree", "-r", "-z", "HEAD", "--", *sorted(paths)],
                                  cwd=root, timeout=30)
    out = {}
    for item in raw.split(b"\0"):
        if item:
            head, path = item.decode().split("\t", 1)
            _, kind, sha = head.split()
            if kind == "blob":
                out[path] = sha
    return out


def stage_outside(rows, enrolled, queue, blobs):
    native = {k for k in rows if k.split("/")[1] in {"lib", "bin", "test"}}
    if set(queue) - (native - enrolled):
        raise ValueError("staging must name only distinct, unenrolled, native workspace targets")
    per_target = {}
    categories = {"core", "requires_scoped_fixture", "requires_game_data", "requires_isolated_loopback"}
    expected = {"windows": 0, "linux": 0}
    for key in sorted(native):
        if key in enrolled:
            per_target[key] = {"coverage": "ENROLLED"}
            continue
        if key not in queue:
            per_target[key] = {"coverage": "NO CASE CLASSIFICATION"}
            continue
        cases, stale, names = queue[key], set(), set()
        counts = {}
        for case in cases:
            name, category, source, oses = case["name"], case["category"], case["source"], case["platforms"]
            if (not re.fullmatch(r"[a-zA-Z0-9_:]+", name) or name in names or category not in categories
                    or oses not in (["linux"], ["windows"], ["linux", "windows"])
                    or not case["reason"].strip() or not isinstance(case["line"], int) or case["line"] < 1
                    or not re.fullmatch(r"[0-9a-f]{40}", case["blob"])):
                raise ValueError(f"{key}: malformed/duplicate source candidate {name}")
            if category == "requires_isolated_loopback" and case.get("source_ignored") is not True:
                raise ValueError(f"{key}: isolated case is missing its source ignore disposition")
            names.add(name)
            counts[category] = counts.get(category, 0) + 1
            if blobs.get(source) != case["blob"]:
                stale.add(source)
        per_target[key] = {
            "coverage": "STALE SOURCE" if stale else "SOURCE REVIEW ONLY",
            "source_case_counts": counts, "stale_sources": sorted(stale),
            "current_declarations": "NOT VERIFIED", "test_execution": "NOT RUN",
        }
        if not stale:
            for case in cases:
                if case["category"] == "core":
                    for os_name in case["platforms"]:
                        expected[os_name] += 1
    return {"by_target": per_target, "source_only_core_candidates": expected,
            "basis": "committed Git blobs only; a matching source is not current discovery or execution"}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--checkout", type=Path, default=ROOT,
                        help="Cargo/Git checkout to inspect; defaults to the current source checkout")
    args = parser.parse_args()
    checkout = args.checkout.resolve()
    result = {"status": "FAIL", "test_execution": "NOT RUN", "full_parity": "NOT RUN"}
    try:
        meta = json.loads(subprocess.run(["cargo", "metadata", "--locked", "--offline", "--no-deps",
                                          "--format-version", "1"], cwd=checkout, timeout=60, check=True,
                                         capture_output=True, text=True, encoding="utf-8").stdout)
        r = target_rows(meta, checkout)
        catalog = json.loads((HERE / "catalog.json").read_text(encoding="utf-8"))
        enrolled = {"/".join((x["package"], x["kind"], x["name"])) for x in catalog["targets"]}
        result = compare(r, BASELINE.read_text(encoding="utf-8"), enrolled)
        source_queue = json.loads((HERE / "source-candidates.json").read_text(encoding="utf-8"))
        if source_queue["version"] != 1:
            raise ValueError("unsupported source queue")
        staged = source_queue["targets"]
        result["inspected_git_revision"] = subprocess.check_output(
            ["git", "rev-parse", "HEAD"], cwd=checkout, timeout=15, text=True).strip()
        paths = {case["source"] for cases in staged.values() for case in cases}
        result["excluded_optional_features"] = source_queue.get("excluded_optional_features", {})
        result["case_coverage"] = stage_outside(r, enrolled, staged, committed_blobs(checkout, paths))
    except (ValueError, KeyError, TypeError, OSError, subprocess.SubprocessError) as err:
        result["status"] = "FAIL"
        result["error"] = str(err)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_bytes((json.dumps(result, indent=2, sort_keys=True) + "\n").encode())
    print(f"{result['status']}: {args.out}")
    return 0 if result["status"] == "TARGETS VERIFIED" else 1


if __name__ == "__main__":
    sys.exit(main())
