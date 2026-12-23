"""Produce a scoped discovery plan; --capture builds once and lists default native tests, never runs cases."""
import argparse
import hashlib
import importlib.util
import os
import subprocess
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent


def module(name):
    spec = importlib.util.spec_from_file_location(name, HERE / (name + ".py"))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


core = module("core")
workspace = module("workspace_inventory")


def compare_cases(cases, listing, ignored_listing, platform):
    actual, ignored = core.declarations(listing), core.declarations(ignored_listing)
    expected = {c["name"] for c in cases if platform in c["platforms"]}
    other = {c["name"] for c in cases} - expected
    core.require(ignored <= actual and expected <= actual and not actual & other,
                 f"source vs listing drift: missing={sorted(expected-actual)}, wrong platform={sorted(actual & other)}")
    core_names = {c["name"] for c in cases if platform in c["platforms"] and c["category"] == "core"}
    must_ignore = {c["name"] for c in cases if platform in c["platforms"] and c.get("source_ignored")}
    core.require(not ignored & core_names and must_ignore <= ignored, "ignore disposition changed")
    return {"core_candidates_listed_not_run": sorted(core_names), "listed": len(actual),
            "ignored": sorted(ignored), "unknown_hold": sorted(actual - expected), "test_execution": "NOT RUN"}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--checkout", type=Path, default=core.ROOT)
    parser.add_argument("--harness", required=True, action="append", help="repeat package/kind/name")
    parser.add_argument("--platform", required=True, choices=["linux", "windows"])
    parser.add_argument("--capture", action="store_true", help="explicit heavy slot: release build + unfiltered listings")
    args = parser.parse_args()
    root = args.checkout.resolve()
    result = {"status": "NOT RUN", "platform": args.platform, "test_execution": "NOT RUN", "full_parity": "NOT RUN"}
    try:
        queue = core.load(HERE / "source-candidates.json")["targets"]
        core.require(len(set(args.harness)) == len(args.harness) and set(args.harness) <= set(queue), "unknown/duplicate harness")
        graph = {r.split("\t")[0]: r for r in workspace.BASELINE.read_text().splitlines()}
        staged = {k: queue[k] for k in sorted(args.harness)}
        paths = {case["source"] for cases in staged.values() for case in cases}
        status = workspace.stage_outside(graph, set(), staged, workspace.committed_blobs(root, paths))
        rows = {}
        for k, cases in staged.items():
            pkg, kind, name = k.split("/")
            core.require(status["by_target"][k]["coverage"] == "SOURCE REVIEW ONLY", f"stale source for {k}")
            rows[k] = {"package": pkg, "kind": kind, "name": name, "source": graph[k].split("\t")[1]}
        result["source_revision"] = core.run(["git", "rev-parse", "HEAD"], root, os.environ, 30).stdout.strip()
        result["cargo_argv"] = core.test_build_args(rows.values(), release=True)
        result["after_binding_each_executable"] = [["--list"], ["--ignored", "--list"]]
        result["harnesses"] = {k: {"source_review_only": sum(args.platform in case["platforms"] for case in cases)}
                               for k, cases in staged.items()}
        if args.capture:
            core.require(args.platform == ("windows" if os.name == "nt" else sys.platform),
                         "cannot attribute discovery to another platform")
            clean = core.run(["git", "status", "--porcelain"], root, os.environ, 60).stdout
            core.require(not clean, "physical discovery requires a clean source checkout")
            env = dict(os.environ, CARGO_NET_OFFLINE="true")
            binaries = core.cargo_graph(rows, env, root, release=True)
            for k, (exe, cwd) in sorted(binaries.items()):
                raw = {}
                for label, flags in (("list", ["--list"]), ("ignored", ["--ignored", "--list"])):
                    proc = core.run([exe, *flags], cwd, env, 90)
                    core.require(not proc.stderr.strip(), f"{k}: unexpected listing diagnostics")
                    raw[label] = proc.stdout
                result["harnesses"][k].update(raw_listings=raw,
                    executable_sha256=hashlib.sha256(exe.read_bytes()).hexdigest(),
                    **compare_cases(staged[k], raw["list"], raw["ignored"], args.platform))
            result["status"] = "CURRENT LISTINGS VERIFIED"
        else:
            result["status"] = "PLAN ONLY"
    except (OSError, KeyError, ValueError, TypeError, subprocess.SubprocessError) as err:
        result.update(status="FAIL", reason=str(err))
    core.store(args.out, result)
    print(f"{result['status']}: {args.out}")
    return int(result["status"] == "FAIL")


if __name__ == "__main__":
    sys.exit(main())
