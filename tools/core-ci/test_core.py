"""Black-box and parser checks for the Core tier; require only the standard library."""
import hashlib
import importlib.util
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("core", HERE / "core.py")
core = importlib.util.module_from_spec(spec)
spec.loader.exec_module(core)


def listing(names):
    return "".join(f"{n}: test\n" for n in names) + f"\n{len(names)} tests, 0 benchmarks\n"


class CoreTests(unittest.TestCase):
    def setUp(self):
        self.row = {"package": "example", "kind": "lib", "name": "example", "core": ["abc"],
                    "requires_game_data": ["world"], "helper_only": ["child"]}
        self.all = listing(["abc", "world", "child"])

    def test_exact_classes(self):
        self.assertEqual(core.classify(self.row, self.all, listing([]))["core"], ["abc"])

    def test_unreviewed(self):
        with self.assertRaisesRegex(ValueError, "unreviewed"):
            core.classify(self.row, listing(["abc", "world", "child", "new"]), listing([]))

    def test_missing(self):
        with self.assertRaisesRegex(ValueError, "missing"):
            core.classify(self.row, listing(["abc", "world"]), listing([]))

    def test_ignored_cannot_satisfy_core(self):
        with self.assertRaisesRegex(ValueError, "ignored"):
            core.classify(self.row, self.all, listing(["abc"]))

    def test_platform_core_exact_membership_and_disposition(self):
        row = self.row | {"platform_core": {"linux": ["unix_case"], "windows": ["win_case"]}}
        for platform, current, other in (("windows", "win_case", "unix_case"),
                                         ("linux", "unix_case", "win_case")):
            with self.subTest(platform=platform):
                names = ["abc", "world", "child", current]
                cls = core.classify(row, listing(names), listing([]), platform)
                self.assertEqual(cls["core"], sorted(["abc", current]))
                self.assertEqual(cls["not_compiled_on_platform"], [other])
                diag = core.inventory_diagnostics(row, set(names), set(), platform)
                self.assertEqual(diag["not_compiled_on_platform"], [other])
                self.assertEqual(diag["unexpected_platform_selectors"], [])
                self.assertEqual(diag["missing_reviewed"], [])
                with self.assertRaisesRegex(ValueError, "missing"):
                    core.classify(row, self.all, listing([]), platform)
                with self.assertRaisesRegex(ValueError, "ignored"):
                    core.classify(row, listing(names), listing([current]), platform)
                with self.assertRaisesRegex(ValueError, "unexpected platform"):
                    core.classify(row, listing(names + [other]), listing([]), platform)
                diag = core.inventory_diagnostics(row, set(names), {other}, platform)
                self.assertEqual(diag["unexpected_platform_selectors"], [other])
                with self.assertRaisesRegex(ValueError, "unexpected platform"):
                    core.classify(row, listing(names), listing([other]), platform)
                # The exact mixed HOLD membership cannot authorize an inactive selector.
                held = row | {"hold": {"declarations": core.membership([other]),
                                       "ignored": core.membership([])}}
                with self.assertRaisesRegex(ValueError, "unexpected platform"):
                    core.classify(held, listing(names + [other]), listing([]), platform)

    def test_platform_core_rejects_malformed_and_overlapping_policy(self):
        row = self.row | {"source": "src/lib.rs", "review": "unit-test fixture"}
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / "policy.json"
            def write(mapping, **extra):
                path.write_text(json.dumps({"version": 1, "targets": [
                    row | {"platform_core": mapping} | extra]}), encoding="utf-8")
            write({"linux": ["unix_case"]})
            core.policy(path)
            for mapping in (None, {}, [], {"darwin": ["case"]}, {"linux": []},
                            {"linux": "case"}, {"linux": [None]}, {"linux": ["bad case"]},
                            {"linux": ["same", "same"]}, {"linux": ["same"], "windows": ["same"]},
                            {"linux": ["abc"]}, {"windows": ["world"]}, {"linux": ["child"]}):
                with self.subTest(mapping=mapping):
                    write(mapping)
                    with self.assertRaises(ValueError):
                        core.policy(path)
            write({"linux": ["unix_case"]}, ignored=["unix_case"])
            with self.assertRaisesRegex(ValueError, "ignored"):
                core.policy(path)

    def test_platform_snapshot_explicit_and_native_cannot_override(self):
        row = self.row | {"platform_core": {"linux": ["unix_case"]}}
        key = core.target_key(row)
        with tempfile.TemporaryDirectory() as d:
            path, out = Path(d) / "snapshot.json", Path(d) / "report.json"
            path.write_text(json.dumps({key: {"list": listing(["abc", "world", "child", "unix_case"]),
                                              "ignored": listing([])}}), encoding="utf-8")
            args = ["classify", "--snapshot", str(path), "--out", str(out)]
            with patch.object(core, "policy", return_value={key: row}), \
                 patch.object(core, "run", side_effect=AssertionError("snapshot must not execute")), \
                 patch.object(core, "cargo_graph", side_effect=AssertionError("unexpected build")):
                self.assertEqual(core.root_main(args), 1)
                self.assertIn("requires --snapshot-platform", core.load(out)["error"])
                self.assertEqual(core.root_main(args + ["--snapshot-platform", "windows"]), 1)
                self.assertEqual(core.root_main(args + ["--snapshot-platform", "linux"]), 0)
                self.assertEqual(core.load(out)["platform"], "linux")
                self.assertEqual(core.load(out)["targets"][key]["test_execution"], "NOT RUN")
                self.assertEqual(core.root_main(["inventory", "--out", str(out),
                                                "--snapshot-platform", "linux"]), 1)
                self.assertIn("cannot override native", core.load(out)["error"])
                with patch.object(core.sys, "platform", "darwin"):
                    self.assertEqual(core.root_main(["inventory", "--out", str(out)]), 1)
                    self.assertIn("unsupported native", core.load(out)["error"])

    def test_duplicate_rows(self):
        with self.assertRaises(ValueError):
            core.declarations(listing(["abc", "abc"]))

    def test_listing_summary_required(self):
        with self.assertRaises(ValueError):
            core.declarations("abc: test\n")

    def test_count_mismatch(self):
        with self.assertRaises(ValueError):
            core.declarations("abc: test\n2 tests, 0 benchmarks\n")

    def test_benchmark_or_unknown_output_fails(self):
        for text in ["thing: benchmark\n0 tests, 1 benchmark\n", "unexpected output\n0 tests, 0 benchmarks\n", "private path: test\n1 test, 0 benchmarks\n"]:
            with self.assertRaises(ValueError):
                core.declarations(text)

    def test_listing_capture_rejects_non_ascii_and_control_characters(self):
        for malformed in ("\u0660 tests, 0 benchmarks\n", "\x0c0 tests, 0 benchmarks\n",
                          "\u00a00 tests, 0 benchmarks\n", "0 tests, 0 benchmarks\r"):
            with self.subTest(malformed=repr(malformed)):
                raw = malformed.encode("utf-8")
                stderr = b"private diagnostic"
                with patch.object(core, "run_listing", return_value=subprocess.CompletedProcess(
                        [], 0, stdout=raw, stderr=stderr)):
                    text, names, evidence = core.capture_listing("key", "list", None, ("exe", "."), {})
                self.assertIsNone(text)
                self.assertIsNone(names)
                self.assertEqual(evidence["status"], "FAIL")
                self.assertEqual(evidence["stdout"], core.byte_receipt(raw))
                self.assertEqual(evidence["stderr"], core.byte_receipt(stderr))
                self.assertNotIn("text", evidence)
                self.assertNotIn("membership", evidence)
                self.assertNotIn("private diagnostic", json.dumps(evidence))

    def test_listing_capture_preserves_valid_crlf(self):
        raw = b"abc: test\r\n\t \r\n1 test, 0 benchmarks\r\n"
        with patch.object(core, "run_listing", return_value=subprocess.CompletedProcess(
                [], 0, stdout=raw, stderr=b"")):
            text, names, evidence = core.capture_listing("key", "list", None, ("exe", "."), {})
        self.assertEqual(text.encode("utf-8"), raw)
        self.assertEqual(names, {"abc"})
        self.assertEqual(evidence["status"], "CAPTURED")
        self.assertEqual(evidence["stdout"], core.byte_receipt(raw))

    def test_same_test_double_or_false_green(self):
        good = "test abc ... ok\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out\n"
        core.verify_run(good, "", ["abc"])
        for bad, err in [(good, "skipped: missing data"), (good, ""), (good + good, "")]:
            expected = ["other"] if not err and bad == good else ["abc"]
            with self.assertRaises(ValueError):
                core.verify_run(bad, err, expected)

    def test_duplicate_json_key(self):
        with self.assertRaises(ValueError):
            json.loads('{"x":1,"x":2}', object_pairs_hook=core.strict_object)

    def test_classify_entrypoint_and_no_runtime_claim(self):
        with tempfile.TemporaryDirectory() as d:
            d = Path(d)
            key = core.target_key(self.row)
            fixture = {key: {"list": self.all, "ignored": listing([])}}
            path, result = d / "input.json", d / "out.json"
            args = ["classify", "--snapshot", str(path), "--out", str(result)]
            path.write_text(json.dumps(fixture), encoding="utf-8")
            with patch.object(core, "policy", return_value={key: self.row}):
                self.assertEqual(core.root_main(args), 0)
            report = core.load(result)
            self.assertEqual(report["status"], "INVENTORY VERIFIED")
            self.assertEqual(report["full_parity"], "NOT RUN")
            self.assertTrue(all(v["test_execution"] == "NOT RUN" for v in report["targets"].values()))
            # The real CLI does not accept a replacement policy or a truncated catalog.
            self.assertNotEqual(subprocess.run([sys.executable, "-I", "-B", HERE / "core.py", *args],
                                              capture_output=True).returncode, 0)
            self.assertEqual(core.load(result)["status"], "FAIL")

    def test_invalid_policy_yields_failure_receipt(self):
        with tempfile.TemporaryDirectory() as d:
            output = Path(d) / "report.json"
            with patch.object(core, "policy", side_effect=ValueError("broken policy")):
                self.assertEqual(core.root_main(["inventory", "--out", str(output)]), 1)
            self.assertEqual(core.load(output)["error"], "broken policy")

    def test_late_target_drift_blocks_all_execution(self):
        with tempfile.TemporaryDirectory() as d:
            row1 = self.row | {"source": "src/lib.rs"}
            row2 = row1 | {"package": "second"}
            targets = {core.target_key(row): row for row in (row1, row2)}
            binaries = {key: (Path(d) / key.split("/")[0], Path(d)) for key in targets}
            for exe, _ in binaries.values():
                exe.write_bytes(b"synthetic artifact")
            calls = []
            def invoke(args, *_):
                if str(args[0]) != "git":
                    self.fail("no product tests should have run")
                return subprocess.CompletedProcess(args, 0, stdout="synthetic-commit")
            def invoke_listing(args, *_):
                calls.append(args)
                value = listing([]) if "--ignored" in args else (
                    self.all if Path(args[0]).name == "example" else listing(["new"]))
                return subprocess.CompletedProcess(args, 0, stdout=value.encode(), stderr=b"")
            with patch.object(core, "policy", return_value=targets), \
                 patch.object(core, "cargo_graph", return_value=binaries), \
                 patch.object(core, "run", side_effect=invoke), \
                 patch.object(core, "run_listing", side_effect=invoke_listing):
                output = Path(d) / "out.json"
                self.assertEqual(core.root_main(["run", "--out", str(output)]), 1)
                result = core.load(output)
                self.assertEqual(result["status"], "FAIL")
                self.assertEqual(len(calls), 4)
                self.assertEqual(result["pretest_inventory"]["failed_targets"], ["second/lib/example"])
                self.assertTrue(all(v["test_execution"] == "NOT RUN" for v in result["targets"].values()))

    def test_all_rosters_and_each_failure_are_captured_before_atomic_rejection(self):
        with tempfile.TemporaryDirectory() as d:
            rows = [self.row | {"package": package, "source": "src/lib.rs"}
                    for package in ("a", "b", "c", "d")]
            targets = {core.target_key(row): row for row in rows}
            binaries = {key: (Path(d) / key.split("/")[0], Path(d)) for key in targets}
            for exe, _ in binaries.values():
                exe.write_bytes(b"synthetic artifact")
            calls = []
            raw_bad = b"malformed private diagnostic text\n"
            def ordinary(args, *_):
                self.assertEqual(args[0], "git", "no test execution permitted after any roster drift")
                return subprocess.CompletedProcess(args, 0, stdout="synthetic-commit")
            def discover(args, *_):
                name = Path(args[0]).name
                ignored = "--ignored" in args
                calls.append((name, ignored))
                if name == "b" and not ignored:
                    return subprocess.CompletedProcess(args, 7, stdout=raw_bad, stderr=b"private error text")
                names = (["abc"] if name == "c" else []) if ignored else (
                    ["abc", "world", "child", "new_a"] if name == "a" else
                    ["abc", "world", "child", "new_c"] if name == "c" else ["abc", "world", "child"])
                return subprocess.CompletedProcess(args, 0, stdout=listing(names).replace("\n", "\r\n").encode(), stderr=b"")
            with patch.object(core, "policy", return_value=targets), \
                 patch.object(core, "cargo_graph", return_value=binaries), \
                 patch.object(core, "run", side_effect=ordinary), \
                 patch.object(core, "run_listing", side_effect=discover):
                out = Path(d) / "report.json"
                self.assertEqual(core.root_main(["run", "--out", str(out)]), 1)
            result = core.load(out)
            self.assertEqual(calls, [(n, ignored) for n in "abcd" for ignored in (False, True)])
            self.assertEqual(result["pretest_inventory"], {"attempted_targets": 4, "verified_targets": 1,
                             "failed_targets": [f"{n}/lib/example" for n in "abc"]})
            entries = result["targets"]
            self.assertTrue(all(v["test_execution"] == "NOT RUN" for v in entries.values()))
            self.assertEqual(entries["a/lib/example"]["inventory_diagnostics"]["unclassified_names"], ["new_a"])
            self.assertEqual(entries["c/lib/example"]["inventory_diagnostics"]["unclassified_names"], ["new_c"])
            self.assertEqual(entries["c/lib/example"]["inventory_diagnostics"]["unexpected_reviewed_ignored"], ["abc"])
            bad = entries["b/lib/example"]["listings"]["list"]
            self.assertEqual(bad["exit"], 7)
            self.assertEqual(bad["stdout"]["sha256"], hashlib.sha256(raw_bad).hexdigest())
            self.assertNotIn("text", bad)
            self.assertNotIn("private diagnostic text", out.read_text())
            self.assertNotIn("private error text", out.read_text())
            self.assertEqual(entries["b/lib/example"]["listings"]["ignored"]["status"], "CAPTURED")
            good = entries["d/lib/example"]["listings"]["list"]
            expected = self.all.replace("\n", "\r\n").encode()
            self.assertEqual(good["text"].encode(), expected)
            self.assertEqual(good["stdout"]["sha256"], hashlib.sha256(expected).hexdigest())

    def test_snapshot_classification_preserves_all_issues_and_never_executes(self):
        with tempfile.TemporaryDirectory() as d:
            rows = [self.row | {"package": n} for n in ("a", "b")]
            targets = {core.target_key(row): row for row in rows}
            path, out = Path(d) / "snapshot.json", Path(d) / "report.json"
            path.write_text(json.dumps({"a/lib/example": {"list": listing(["abc", "new"]), "ignored": listing([])},
                                        "b/lib/example": {"list": self.all, "ignored": listing(["abc"])}}), encoding="utf-8")
            with patch.object(core, "policy", return_value=targets), \
                 patch.object(core, "run", side_effect=AssertionError("snapshot must not execute")), \
                 patch.object(core, "run_listing", side_effect=AssertionError("snapshot must not list")):
                self.assertEqual(core.root_main(["classify", "--snapshot", str(path), "--out", str(out)]), 1)
            result = core.load(out)
            self.assertEqual(result["pretest_inventory"]["failed_targets"], ["a/lib/example", "b/lib/example"])
            self.assertEqual(result["targets"]["a/lib/example"]["inventory_diagnostics"]["missing_reviewed"], ["child", "world"])
            self.assertEqual(result["targets"]["a/lib/example"]["listings"]["list"]["source"], "snapshot UTF-8 text")
            self.assertTrue(all(row["test_execution"] == "NOT RUN" for row in result["targets"].values()))

    def test_explicit_mixed_hold_is_not_a_fixture_class(self):
        row = dict(self.row, hold={"declarations": core.membership(["unknown"]),
                                  "ignored": core.membership(["unknown"])})
        mixed = listing(["abc", "world", "child", "unknown"])
        cls = core.classify(row, mixed, listing(["unknown"]))
        self.assertNotIn("unknown", cls["requires_game_data"])
        self.assertEqual(cls["unreviewed_hold"]["declarations"]["count"], 1)
        with self.assertRaisesRegex(ValueError, "drift"):
            core.classify(row, listing(["abc", "world", "child", "renamed"]), listing(["renamed"]))
        with self.assertRaisesRegex(ValueError, "drift"):
            core.classify(row, mixed, listing([]))

    def test_enrollment_audit_exits_hold_without_execution(self):
        with tempfile.TemporaryDirectory() as d:
            row = self.row | {"source": "src/lib.rs", "hold": {
                "declarations": core.membership(["unknown"]), "ignored": core.membership([])}}
            key = core.target_key(row)
            out = Path(d) / "out.json"
            snap = Path(d) / "snapshot.json"
            snap.write_text(json.dumps({key: {"list": listing(["abc","world","child","unknown"]),
                                              "ignored": listing([])}}), encoding="utf-8")
            with patch.object(core, "policy", return_value={key: row}):
                self.assertEqual(core.root_main(["audit", "--snapshot", str(snap), "--out", str(out)]), 2)
            result = core.load(out)
            self.assertEqual(result["targets"][key]["test_execution"], "NOT RUN")
            self.assertEqual(result["unreviewed_declarations"], 1)

    def test_batched_windows_selectors_keep_exact_membership(self):
        names = ["a", "bc", "d", "efg"]
        batches = list(core.selector_batches(names, budget=5))
        self.assertEqual(batches, [["a", "bc"], ["d"], ["efg"]])
        self.assertEqual(sum(batches, []), names)
        with self.assertRaisesRegex(ValueError, "overlong"):
            list(core.selector_batches(["longname"], budget=5))

    def test_bin_graph_requests_named_test_harness(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d).resolve()
            executable = root / "target/debug/deps/server"
            executable.parent.mkdir(parents=True)
            executable.write_bytes(b"fixture")
            row = self.row | {"kind": "bin", "name": "server", "source": "src/main.rs"}
            target = {"kind": ["bin"], "name": "server", "src_path": str(root / "src/main.rs")}
            pkg = {"id": "workspace-pkg", "name": row["package"], "manifest_path": str(root / "Cargo.toml"),
                   "targets": [target]}
            meta = {"workspace_members": [pkg["id"]], "packages": [pkg], "target_directory": str(root / "target")}
            result = {"reason": "compiler-artifact", "profile": {"test": True}, "executable": str(executable),
                      "package_id": pkg["id"], "target": target}
            def invoke(cmd, cwd, env, timeout):
                if "metadata" in cmd:
                    return subprocess.CompletedProcess(cmd, 0, stdout=json.dumps(meta))
                self.assertEqual(cmd[cmd.index("--bin") + 1], "server")
                return subprocess.CompletedProcess(cmd, 0, stdout="\n".join(map(json.dumps, [
                    result, {"reason": "build-finished", "success": True}])))
            key = core.target_key(row)
            with patch.object(core, "run", side_effect=invoke):
                self.assertEqual(core.cargo_graph({key: row}, {}, root)[key], (executable, root))

    def test_manual_benchmark_cannot_be_an_ordinary_or_unignored_case(self):
        row = self.row | {"source": "src/lib.rs", "review": "unit-test fixture", "manual_benchmark": ["timer"]}
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / "policy.json"
            def write(r):
                path.write_text(json.dumps({"version": 1, "targets": [r]}), encoding="utf-8")
            write(row)
            with self.assertRaisesRegex(ValueError, "benchmark"):
                core.policy(path)
            row["ignored"] = ["timer"]
            write(row)
            core.policy(path)
            classes = core.classify(row, listing(["abc", "world", "child", "timer"]), listing(["timer"]))
            self.assertNotIn("timer", classes["core"])
            write(row | {"core": ["abc", "timer"]})
            with self.assertRaisesRegex(ValueError, "overlap"):
                core.policy(path)

    def test_libtest_should_panic_display_preserves_exact_selector_and_count(self):
        label = "admin::command::tests::duplicate_alias_panics"
        summary = "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured;\n"
        line = f"test {label} - should panic ... ok\n"
        core.verify_run(line + summary, "", [label])
        for bad in (line + line + summary, line.replace("should panic", "should panic later") + summary,
                    line.replace(label, "other") + summary, line.replace("... ok", "... FAILED") + summary):
            with self.assertRaises(ValueError):
                core.verify_run(bad, "", [label])

    def test_nested_libtest_output_cannot_supply_or_duplicate_an_outer_pass(self):
        footer = "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured;"
        inner = "\nsuccesses:\n\n---- nested stdout ----\nrunning 1 test\ntest nested ... ok\n" + footer
        good = "test nested ... ok" + inner + "\nsuccesses:\n    nested\n\n" + footer + "\n"
        core.verify_run(good, "", ["nested"])
        for bad in (good.replace("test nested ... ok", "", 1), good + footer.replace("1 passed", "2 passed"),
                    good.replace("test nested ... ok", "test nested ... ok\ntest nested ... ok", 1),
                    good.replace("---- nested stdout ----", "skipped: failed precondition")):
            with self.assertRaises(ValueError):
                core.verify_run(bad, "", ["nested"])

    def test_truncated_output_cannot_steal_a_child_footer_or_its_roster(self):
        footer = "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured;"
        prefix = "running 1 test\ntest n ... ok\n\nsuccesses:\n\n---- n stdout ----\nrunning 1 test\ntest n ... ok\n"
        child_roster = "\nsuccesses:\n    n\n\n"
        for text in (prefix + footer, prefix + child_roster + footer):
            with self.assertRaises(ValueError):
                core.verify_run(text, "", ["n"])
        core.verify_run(prefix + child_roster + footer + child_roster + footer, "", ["n"])

    def test_graph_binds_package_kind_source_and_a_successful_cargo_end(self):
        with tempfile.TemporaryDirectory() as d:
            repo = Path(d).resolve()
            exe = repo / "target/debug/deps/sample"
            exe.parent.mkdir(parents=True)
            exe.write_bytes(b"synthetic compiler artifact")
            row = self.row | {"source": "src/lib.rs"}
            key = core.target_key(row)
            target = {"kind": ["lib"], "name": "example", "src_path": str(repo / "src/lib.rs")}
            pkg = {"id": "workspace-pkg", "name": "example", "manifest_path": str(repo / "Cargo.toml"),
                   "targets": [target]}
            metadata = {"workspace_members": ["workspace-pkg"], "packages": [pkg],
                        "target_directory": str(repo / "target")}
            art = {"reason": "compiler-artifact", "profile": {"test": True}, "executable": str(exe),
                   "package_id": pkg["id"], "target": target}
            end = {"reason": "build-finished", "success": True}
            for graph, valid in [([art, end], True), ([art | {"package_id": "wrong"}, end], False),
                                 ([art, art, end], False), ([art, end | {"success": False}], False)]:
                outputs = [json.dumps(metadata), "\n".join(map(json.dumps, graph))]
                def invoke(cmd, cwd, env, timeout):
                    self.assertIn("--locked", cmd)
                    self.assertEqual(cwd, repo)
                    return subprocess.CompletedProcess(cmd, 0, stdout=outputs.pop(0))
                with patch.object(core, "run", side_effect=invoke):
                    if valid:
                        self.assertEqual(core.cargo_graph({key: row}, {}, repo)[key], (exe, repo))
                    else:
                        with self.assertRaises(ValueError):
                            core.cargo_graph({key: row}, {}, repo)


    def test_actual_execution_entrypoint_via_synthetic_child(self):
        """Use an ordinary child process in place of Cargo, checking selection vs non-core names."""
        with tempfile.TemporaryDirectory() as d:
            d = Path(d)
            result = d / "out.json"
            row = self.row | {"source": "src/lib.rs", "isolated_measurement": ["timed"],
                              "excluded_by_project_scope": ["external"], "manual_benchmark": ["manual"],
                              "ignored": ["manual"]}
            key = core.target_key(row)
            snapshots = []

            def stub(argv, cwd, env, timeout):
                if str(argv[0]) == "git":
                    output = "test-source\n"
                elif "--list" in argv:
                    output = listing(["manual"]) if "--ignored" in argv else listing(
                        ["abc", "world", "child", "timed", "external", "manual"])
                else:
                    self.assertIn("--exact", argv)
                    self.assertNotIn("world", argv)
                    self.assertNotIn("child", argv)
                    self.assertTrue({"timed", "external", "manual"}.isdisjoint(argv))
                    self.assertEqual(env["SLRUSTED_STRICT_FIXTURES"], "1")
                    self.assertEqual(list(Path(env["SLRUSTED_TEST_DATA"]).iterdir()), [])
                    output = "test abc ... ok\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured;\n"
                snapshots.append(argv)
                return subprocess.run([sys.executable, "-I", "-c", "import sys; sys.stdout.write(sys.argv[1])",
                                       output], capture_output=True, text=True, check=True)

            def stub_listing(argv, cwd, env, timeout):
                result = stub(argv, cwd, env, timeout)
                return subprocess.CompletedProcess(argv, result.returncode, result.stdout.encode(), result.stderr.encode())

            with patch.object(core, "policy", return_value={key: row}), \
                 patch.object(core, "cargo_graph", return_value={key: (Path(sys.executable), d)}), \
                 patch.object(core, "run", side_effect=stub), \
                 patch.object(core, "run_listing", side_effect=stub_listing):
                self.assertEqual(core.root_main(["run", "--out", str(result)]), 0)
            report = core.load(result)
            self.assertEqual(report["targets"][key]["passed"], 1)
            self.assertEqual(report["targets"][key]["classes"]["excluded_by_project_scope"], ["external"])
            self.assertEqual(len(snapshots), 4)


if __name__ == "__main__":
    unittest.main()
