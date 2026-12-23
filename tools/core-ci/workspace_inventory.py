"""Check workspace target coverage before Core compiles anything. No tests run here."""
import argparse
import json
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


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    result = {"status": "FAIL", "test_execution": "NOT RUN", "full_parity": "NOT RUN"}
    try:
        meta = json.loads(subprocess.run(["cargo", "metadata", "--locked", "--offline", "--no-deps",
                                          "--format-version", "1"], cwd=ROOT, timeout=60, check=True,
                                         capture_output=True, text=True, encoding="utf-8").stdout)
        r = target_rows(meta, ROOT)
        catalog = json.loads((HERE / "catalog.json").read_text(encoding="utf-8"))
        enrolled = {"/".join((x["package"], x["kind"], x["name"])) for x in catalog["targets"]}
        result = compare(r, BASELINE.read_text(encoding="utf-8"), enrolled)
    except (ValueError, KeyError, TypeError, OSError, subprocess.SubprocessError) as err:
        result["error"] = str(err)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_bytes((json.dumps(result, indent=2, sort_keys=True) + "\n").encode())
    print(f"{result['status']}: {args.out}")
    return 0 if result["status"] == "TARGETS VERIFIED" else 1


if __name__ == "__main__":
    sys.exit(main())
