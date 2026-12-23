"""Run a fixture-free, fully enumerated native CI tier (not FullParity)."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
POLICY = Path(__file__).with_name("catalog.json")
CLASSES = ("core", "requires_game_data", "requires_scoped_fixture", "helper_only",
           "manual_benchmark", "isolated_measurement", "excluded_by_project_scope")
IDENT = re.compile(r"[A-Za-z0-9_][A-Za-z0-9_:]*\Z")


def require(ok, message):
    if not ok:
        raise ValueError(message)


def strict_object(pairs):
    result = {}
    for key, value in pairs:
        require(key not in result, f"duplicate JSON key {key}")
        result[key] = value
    return result


def load(path):
    return json.loads(path.read_text(encoding="utf-8-sig"), object_pairs_hook=strict_object)


def target_key(row):
    return f"{row['package']}/{row['kind']}/{row['name']}"


def policy(path):
    obj = load(path)
    require(obj["version"] == 1 and obj["targets"], "unsupported or empty policy")
    targets = {}
    for row in obj["targets"]:
        key = target_key(row)
        require(key not in targets and row["kind"] in {"lib", "bin", "test"}, f"bad target {key}")
        require(bool(row["review"].strip()) and bool(row["core"]), f"unreviewed or empty {key}")
        names = [name for kind in CLASSES for name in row.get(kind, [])]
        require(len(names) == len(set(names)) and all(IDENT.fullmatch(n) for n in names),
                f"overlap, duplicate or invalid test selector in {key}")
        reviewed_ignored = row.get("ignored", [])
        require(len(reviewed_ignored) == len(set(reviewed_ignored)) and
                set(reviewed_ignored) <= set(row.get("requires_scoped_fixture", []) + row["requires_game_data"]
                                             + row.get("manual_benchmark", [])),
                f"{key}: ignored can only be an explicitly reviewed fixture or manual benchmark")
        require(set(row.get("manual_benchmark", [])) <= set(reviewed_ignored),
                f"{key}: manual benchmark must be explicitly ignored by libtest")
        targets[key] = row
    return targets


def declarations(output):
    """Parse the entire libtest --list, not a pre-filtered subset."""
    names = []
    summaries = []
    for line in output.splitlines():
        if line.endswith(": test"):
            names.append(line[:-6])
        elif (summary := re.fullmatch(r"(\d+) tests?, (\d+) benchmarks?", line)):
            summaries.append(tuple(map(int, summary.groups())))
        else:
            require(not line.strip(), f"unrecognized listing: {line[:160]}")
    require(summaries == [(len(names), 0)] and len(set(names)) == len(names),
            "missing/mismatched summary, benchmark or duplicate test declaration")
    return set(names)


def membership(names):
    ordered = sorted(names)
    return {"count": len(ordered), "sha256": hashlib.sha256("\n".join(ordered).encode()).hexdigest()}


def classify(row, listing, ignored):
    found, ignored_names = declarations(listing), declarations(ignored)
    classes = {kind: sorted(row.get(kind, [])) for kind in CLASSES}
    expected = {name for names in classes.values() for name in names}
    key = target_key(row)
    require(expected <= found and ignored_names <= found, f"{key}: missing={sorted(expected-found)}")
    if row.get("hold") is None:
        require(found == expected, f"{key}: unreviewed={sorted(found-expected)}")
    else:
        # Captured, but not classified. Pin both memberships; never guess from test names.
        held = found - expected
        held_ignored = held & ignored_names
        require(membership(held) == row["hold"]["declarations"] and
                membership(held_ignored) == row["hold"]["ignored"], f"{key}: unreviewed inventory drift")
        classes["unreviewed_hold"] = {"declarations": membership(held), "ignored": membership(held_ignored)}
    require(ignored_names & expected == set(row.get("ignored", [])), f"{key}: ignored disposition drift")
    return classes


def selector_batches(names, budget=12000):
    """Bound Windows command-line size; exact names are never truncated or repeated."""
    batch = []
    used = 0
    for name in names:
        cost = len(name) + 1  # Valid selectors contain only ASCII identifiers and ':'.
        require(cost <= budget, "overlong selector")
        if used + cost > budget:
            yield batch
            batch = []
            used = 0
        batch.append(name)
        used += cost
    if batch:
        yield batch


def verify_run(output, errors, expected):
    # --show-output prints captured output (possibly another libtest run) after all
    # outer case rows, before the final outer footer. It cannot provide an outer PASS.
    lines = output.rstrip().splitlines()
    require(bool(lines), "libtest produced no result")
    summary = re.fullmatch(r"test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored; (\d+) measured;(?: .*?)?",
                           lines[-1])
    case_lines = lines[:-1]
    if "successes:" in case_lines:
        first = case_lines.index("successes:")
        last = len(case_lines) - 1 - case_lines[::-1].index("successes:")
        roster = [line for line in case_lines[last + 1:] if line]
        require(sorted(roster) == sorted("    " + name for name in expected), "missing/mismatched final outer successes roster")
        captures = case_lines[first + 1:last]
        inner_runs = sum(re.fullmatch(r"running \d+ tests?", line) is not None for line in captures)
        inner_ends = sum(line.startswith("test result: ") for line in captures)
        require(inner_runs <= inner_ends, "unterminated captured child test result")
        case_lines = case_lines[:first]
    require(not any(line.startswith("test result:") for line in case_lines), "extra outer libtest footer")
    displayed = [m[1] for line in case_lines if (m := re.fullmatch(r"test (.+?) \.\.\. ok", line))]
    ok = [value.removesuffix(" - should panic") for value in displayed]
    require(sorted(ok) == sorted(expected) and summary and summary.groups() == (str(len(expected)), "0", "0", "0"),
            "libtest did not explicitly pass every selected test exactly once")
    require(not re.search(r"\bskipped:", output + "\n" + errors, re.I), "inner skip marker")


def run(argv, cwd, env, timeout):
    return subprocess.run(argv, cwd=cwd, env=env, text=True, encoding="utf-8", errors="strict",
                          capture_output=True, timeout=timeout, check=True)


def store(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, indent=2, sort_keys=True) + "\n", encoding="utf-8")


def test_build_args(rows, release=False):
    rows = list(rows)
    args = ["cargo", "test", "--locked", "--jobs", "2", "--no-run", "--message-format=json"]
    if release:
        args.append("--release")
    for package in sorted({row["package"] for row in rows}):
        args += ["-p", package]
    if any(row["kind"] == "lib" for row in rows):
        args.append("--lib")
    for kind in ("bin", "test"):
        for name in sorted({row["name"] for row in rows if row["kind"] == kind}):
            args += ["--" + kind, name]
    return args


def cargo_graph(targets, env, root, release=False):
    meta = json.loads(run(["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"],
                          root, env, 120).stdout)
    selected = {}
    for key, row in targets.items():
        matches = [(p, t) for p in meta["packages"] if p["id"] in meta["workspace_members"]
                   and p["name"] == row["package"] for t in p["targets"]
                   if t["name"] == row["name"] and t["kind"] == [row["kind"]]]
        require(len(matches) == 1, f"ambiguous/missing Cargo target {key}")
        pkg, target = matches[0]
        require(Path(target["src_path"]).resolve() == (root / row["source"]).resolve(),
                f"unexpected source for {key}")
        selected[key] = (pkg, target)
    args = test_build_args(targets.values(), release=release)
    built = run(args, root, env, 1800)
    msgs = list(map(json.loads, built.stdout.splitlines()))
    require([m["success"] for m in msgs if m["reason"] == "build-finished"] == [True],
            "no successful Cargo build receipt")
    out = {}
    for key, (pkg, target) in selected.items():
        found = [m for m in msgs if m["reason"] == "compiler-artifact" and m["profile"]["test"]
                 and m.get("executable") and m["package_id"] == pkg["id"]
                 and m["target"]["name"] == target["name"] and m["target"]["kind"] == target["kind"]
                 and m["target"]["src_path"] == target["src_path"]]
        require(len(found) == 1, f"ambiguous/missing built artifact for {key}")
        exe = Path(found[0]["executable"]).resolve(strict=True)
        require(exe.is_relative_to(Path(meta["target_directory"]).resolve()), f"non-Cargo executable for {key}")
        out[key] = (exe, Path(pkg["manifest_path"]).parent)
    return out


def root_main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("mode", choices=["run", "inventory", "classify", "audit"])
    ap.add_argument("--out", type=Path, required=True, help="result JSON including exclusions and status")
    ap.add_argument("--snapshot", type=Path, help="read saved declarations; cannot execute tests")
    args = ap.parse_args(argv)
    report = {"scope": "enrolled native targets only", "status": "RUNNING",
              "mode": args.mode, "full_parity": "NOT RUN", "targets": {}}
    try:
        report["catalog_sha256"] = hashlib.sha256(POLICY.read_bytes()).hexdigest()
        targets = policy(POLICY)
        require(args.mode != "classify" or args.snapshot is not None, "classify requires --snapshot")
        require(args.mode in {"classify", "audit"} or args.snapshot is None, "--snapshot is read-only")
        if args.snapshot:
            snapshot = load(args.snapshot)
            require(set(snapshot) == set(targets), "snapshot has unknown/missing target")
        else:
            report["source_revision"] = run(["git", "rev-parse", "HEAD"], ROOT, os.environ, 30).stdout.strip()
        with tempfile.TemporaryDirectory() as empty_world:
            env = dict(os.environ, SLRUSTED_STRICT_FIXTURES="1", SLRUSTED_TEST_DATA=empty_world)
            for k in ("SLBOT_TEST_QUIT_MARKER", "SLBOT_KEEP_SERVER_DIR"):
                env.pop(k, None)
            binaries = {} if args.snapshot else cargo_graph(targets, env, ROOT)
            for key, row in sorted(targets.items()):
                if args.snapshot:
                    normal = snapshot[key]["list"]
                    ignored = snapshot[key]["ignored"]
                else:
                    exe, cwd = binaries[key]
                    normal = run([exe, "--list"], cwd, env, 60).stdout
                    ignored = run([exe, "--list", "--ignored"], cwd, env, 60).stdout
                classes = classify(row, normal, ignored)
                report["targets"][key] = {"classes": classes, "test_execution": "NOT RUN"}
            held = sum(r["classes"].get("unreviewed_hold", {}).get("declarations", {}).get("count", 0)
                       for r in report["targets"].values())
            report["unreviewed_declarations"] = held
            report["enrolled_classification"] = "HOLD" if held else "COMPLETE"
            # Admission is atomic across targets: do not run early targets before drift checks finish.
            if args.mode == "run":
                for key, row in sorted(targets.items()):
                    exe, cwd = binaries[key]
                    result = report["targets"][key]
                    selectors = result["classes"]["core"]
                    per_target = dict(env, PROPTEST_CASES="64" if row["name"] == "loopback" else "256")
                    for batch in selector_batches(selectors):
                        tested = run([exe, "--exact", *batch, "--test-threads=1", "--show-output"],
                                     cwd, per_target, 600)
                        verify_run(tested.stdout, tested.stderr, batch)
                    result.update(test_execution="PASS", passed=len(selectors),
                                  executable_sha256=hashlib.sha256(exe.read_bytes()).hexdigest())
        report["status"] = "CORE PASS" if args.mode == "run" else "INVENTORY VERIFIED"
        if args.mode == "audit" and held:
            report["status"] = "HOLD"
            report["reason"] = "enrolled test declarations lack source-backed classification"
    except (ValueError, KeyError, TypeError, OSError, subprocess.SubprocessError) as err:
        report["status"] = "FAIL"
        report["error"] = str(err)
        if isinstance(err, subprocess.CalledProcessError):
            report["diagnostic"] = (err.stderr or err.stdout or "")[-4000:]
    store(args.out, report)
    print(f"{report['status']}: {args.out}")
    if report["status"] == "FAIL":
        print(report["error"], file=sys.stderr)
        return 1
    return 2 if report["status"] == "HOLD" else 0


if __name__ == "__main__":
    sys.exit(root_main())
