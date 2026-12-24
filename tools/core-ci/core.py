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
PLATFORMS = ("windows", "linux")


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


def platform_core_names(row):
    if "platform_core" not in row:
        return []
    mapping = row["platform_core"]
    require(isinstance(mapping, dict) and bool(mapping) and set(mapping) <= set(PLATFORMS),
            f"{target_key(row)}: invalid or empty platform_core mapping")
    for names in mapping.values():
        require(isinstance(names, list) and bool(names) and
                all(isinstance(n, str) and IDENT.fullmatch(n) for n in names),
                f"{target_key(row)}: invalid platform_core selectors")
    return [name for names in mapping.values() for name in names]


def native_platform():
    platform = "windows" if sys.platform == "win32" else sys.platform
    require(platform in PLATFORMS, "unsupported native Core platform")
    return platform


def resolved_classes(row, platform):
    classes = {kind: sorted(row.get(kind, [])) for kind in CLASSES}
    inactive = []
    if "platform_core" in row:
        require(platform in PLATFORMS, "platform_core requires explicit supported platform")
        mapping = row["platform_core"]
        classes["core"] = sorted(classes["core"] + mapping.get(platform, []))
        inactive = sorted(name for other, names in mapping.items() if other != platform for name in names)
    return classes, inactive


def policy(path):
    obj = load(path)
    require(obj["version"] == 1 and obj["targets"], "unsupported or empty policy")
    targets = {}
    for row in obj["targets"]:
        key = target_key(row)
        require(key not in targets and row["kind"] in {"lib", "bin", "test"}, f"bad target {key}")
        require(bool(row["review"].strip()) and bool(row["core"]), f"unreviewed or empty {key}")
        names = [name for kind in CLASSES for name in row.get(kind, [])] + platform_core_names(row)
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
    require(re.fullmatch(r"(?:[ -~\t]|\r?\n)*", output),
            "listing contains invalid characters or line endings")
    names = []
    summaries = []
    for line in output.splitlines():
        if line.endswith(": test"):
            name = line[:-6]
            require(IDENT.fullmatch(name), "invalid test declaration name")
            names.append(name)
        elif (summary := re.fullmatch(r"(\d+) tests?, (\d+) benchmarks?", line)):
            summaries.append(tuple(map(int, summary.groups())))
        else:
            require(not line.strip(), "unrecognized listing output")
    require(summaries == [(len(names), 0)] and len(set(names)) == len(names),
            "missing/mismatched summary, benchmark or duplicate test declaration")
    return set(names)


def membership(names):
    ordered = sorted(names)
    return {"count": len(ordered), "sha256": hashlib.sha256("\n".join(ordered).encode()).hexdigest()}


def classify(row, listing, ignored, platform=None):
    found, ignored_names = declarations(listing), declarations(ignored)
    classes, inactive = resolved_classes(row, platform)
    expected = {name for names in classes.values() for name in names}
    key = target_key(row)
    require(not set(inactive) & (found | ignored_names),
            f"{key}: unexpected platform selectors={sorted(set(inactive) & (found | ignored_names))}")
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
    if inactive:
        classes["not_compiled_on_platform"] = inactive
    return classes



def run_listing(argv, cwd, env, timeout):
    """Keep the exact native listing bytes, including line endings, for inventory evidence."""
    return subprocess.run(argv, cwd=cwd, env=env, capture_output=True, timeout=timeout, check=False)


def byte_receipt(raw):
    return {"bytes": len(raw), "sha256": hashlib.sha256(raw).hexdigest()}


def capture_listing(key, label, snapshot, binary, env):
    """Capture safe validated listing text; malformed output/stderr remains digest-only."""
    evidence = {"source": "snapshot UTF-8 text" if snapshot is not None else "native bytes", "status": "FAIL"}
    try:
        if snapshot is not None:
            raw = snapshot[key][label].encode("utf-8")
            stderr = b""
            rc = 0
        else:
            exe, cwd = binary
            flags = ["--list"] if label == "list" else ["--list", "--ignored"]
            proc = run_listing([exe, *flags], cwd, env, 60)
            raw, stderr, rc = proc.stdout, proc.stderr, proc.returncode
        evidence.update(stdout=byte_receipt(raw), stderr=byte_receipt(stderr), exit=rc)
        text = raw.decode("utf-8")
        names = declarations(text)
        # Only valid ASCII test identifiers, summary and whitespace passed the parser.
        # JSON preserves line endings; encode as UTF-8 to recover the exact captured bytes.
        evidence.update(text=text, membership=membership(names))
        require(rc == 0, f"listing process exit {rc}")
        require(not stderr.strip(), "unexpected listing stderr (digest only)")
        evidence["status"] = "CAPTURED"
        return text, names, evidence
    except subprocess.TimeoutExpired as err:
        evidence["error"] = "listing process timed out"
        for field in ("stdout", "stderr"):
            partial = getattr(err, field, None)
            if isinstance(partial, bytes):
                evidence[field] = byte_receipt(partial)
    except UnicodeError:
        evidence["error"] = "listing is not valid UTF-8"
    except ValueError as err:
        evidence["error"] = str(err)
    except (AttributeError, KeyError, TypeError, OSError, subprocess.SubprocessError) as err:
        evidence["error"] = f"listing unavailable ({type(err).__name__})"
    return None, None, evidence


def inventory_diagnostics(row, found, ignored_names, platform=None):
    classes, inactive = resolved_classes(row, platform)
    expected = {name for names in classes.values() for name in names}
    expected_ignored = set(row.get("ignored", []))
    result = {"missing_reviewed": sorted(expected - found),
            "unclassified_names": sorted(found - expected),
            "ignored_not_in_listing": sorted(ignored_names - found),
            "unexpected_reviewed_ignored": sorted((ignored_names & expected) - expected_ignored),
            "missing_reviewed_ignored": sorted(expected_ignored - ignored_names),
            "actual_held": {"declarations": membership(found - expected),
                            "ignored": membership((found - expected) & ignored_names)},
            "expected_hold": row.get("hold")}
    if inactive:
        result["not_compiled_on_platform"] = inactive
        result["unexpected_platform_selectors"] = sorted(set(inactive) & (found | ignored_names))
    return result


def collect_inventory(targets, binaries, snapshot, env, report, platform=None):
    """Try both listings for every bound target, then fail atomically before test execution."""
    failed = []
    for key, row in sorted(targets.items()):
        entry = {"test_execution": "NOT RUN", "inventory_status": "FAIL", "listings": {}, "errors": []}
        report["targets"][key] = entry
        binary = binaries.get(key)
        if snapshot is None:
            try:
                require(binary is not None, "no bound executable")
                entry["executable_sha256"] = hashlib.sha256(binary[0].read_bytes()).hexdigest()
            except (ValueError, TypeError, OSError) as err:
                entry["errors"].append(f"executable inventory unavailable ({type(err).__name__})")
        captured = {}
        for label in ("list", "ignored"):
            text, names, receipt = capture_listing(key, label, snapshot, binary, env)
            entry["listings"][label] = receipt
            if receipt["status"] == "CAPTURED":
                captured[label] = (text, names)
            else:
                entry["errors"].append(f"{label}: {receipt['error']}")
        if len(captured) == 2:
            normal, found = captured["list"]
            ignored, ignored_names = captured["ignored"]
            entry["inventory_diagnostics"] = inventory_diagnostics(row, found, ignored_names, platform)
            try:
                entry["classes"] = classify(row, normal, ignored, platform)
            except (ValueError, KeyError, TypeError) as err:
                entry["errors"].append(f"classification: {err}")
        if entry["errors"]:
            failed.append(key)
        else:
            entry["inventory_status"] = "VERIFIED"
    report["pretest_inventory"] = {"attempted_targets": len(targets),
                                   "verified_targets": len(targets) - len(failed),
                                   "failed_targets": failed}
    require(not failed, f"pretest inventory failed for {len(failed)} target(s): {', '.join(failed)}")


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
    ap.add_argument("--snapshot-platform", choices=PLATFORMS,
                    help="platform of saved declarations; required for platform-specific policy rows")
    args = ap.parse_args(argv)
    report = {"scope": "enrolled native targets only", "status": "RUNNING",
              "mode": args.mode, "full_parity": "NOT RUN", "targets": {}}
    try:
        report["catalog_sha256"] = hashlib.sha256(POLICY.read_bytes()).hexdigest()
        targets = policy(POLICY)
        require(args.mode != "classify" or args.snapshot is not None, "classify requires --snapshot")
        require(args.mode in {"classify", "audit"} or args.snapshot is None, "--snapshot is read-only")
        require(args.snapshot_platform is None or args.snapshot is not None,
                "--snapshot-platform cannot override native discovery")
        if args.snapshot:
            platform = args.snapshot_platform
            require(platform is not None or not any("platform_core" in row for row in targets.values()),
                    "platform-specific policy requires --snapshot-platform")
            snapshot = load(args.snapshot)
            require(set(snapshot) == set(targets), "snapshot has unknown/missing target")
        else:
            platform = native_platform()
            report["source_revision"] = run(["git", "rev-parse", "HEAD"], ROOT, os.environ, 30).stdout.strip()
        if platform is not None:
            report["platform"] = platform
        with tempfile.TemporaryDirectory() as empty_world:
            env = dict(os.environ, SLRUSTED_STRICT_FIXTURES="1", SLRUSTED_TEST_DATA=empty_world)
            for k in ("SLBOT_TEST_QUIT_MARKER", "SLBOT_KEEP_SERVER_DIR"):
                env.pop(k, None)
            binaries = {} if args.snapshot else cargo_graph(targets, env, ROOT)
            collect_inventory(targets, binaries, snapshot if args.snapshot else None, env, report, platform)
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
                    require(hashlib.sha256(exe.read_bytes()).hexdigest() == result["executable_sha256"],
                            f"{key}: executable changed after inventory")
                    per_target = dict(env, PROPTEST_CASES="64" if row["name"] == "loopback" else "256")
                    for batch in selector_batches(selectors):
                        tested = run([exe, "--exact", *batch, "--test-threads=1", "--show-output"],
                                     cwd, per_target, 600)
                        verify_run(tested.stdout, tested.stderr, batch)
                    require(hashlib.sha256(exe.read_bytes()).hexdigest() == result["executable_sha256"],
                            f"{key}: executable changed during execution")
                    result.update(test_execution="PASS", passed=len(selectors))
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
