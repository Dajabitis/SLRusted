"""Admission controls for passive candidate discovery, including platform differences."""
import importlib.util
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location("source_plan", Path(__file__).with_name("source_plan.py"))
plan = importlib.util.module_from_spec(spec)
spec.loader.exec_module(plan)


def listing(*names):
    return "".join(n + ": test\n" for n in names) + f"\n{len(names)} tests, 0 benchmarks\n"


class DiscoveryTests(unittest.TestCase):
    def setUp(self):
        self.cases = [{"name": "a", "category": "core", "platforms": ["linux", "windows"]},
                      {"name": "win", "category": "core", "platforms": ["windows"]},
                      {"name": "isolated", "category": "requires_isolated_loopback", "platforms": ["linux", "windows"],
                       "source_ignored": True}]

    def test_listing_does_not_execute_or_guess_unknown_cases(self):
        r = plan.compare_cases(self.cases, listing("a", "isolated", "mystery"), listing("isolated"), "linux")
        self.assertEqual(r["core_candidates_listed_not_run"], ["a"])
        self.assertEqual(r["unknown_hold"], ["mystery"])
        self.assertEqual(r["test_execution"], "NOT RUN")

    def test_discovery_rejects_platform_or_ignore_drift(self):
        for os_name, actual, ignored in [
            ("windows", ["a", "isolated"], ["isolated"]),
            ("linux", ["a", "win", "isolated"], ["isolated"]),
            ("linux", ["a", "isolated"], []),
            ("linux", ["a", "isolated"], ["a", "isolated"]),
        ]:
            with self.subTest(os=os_name, actual=actual, ignored=ignored), self.assertRaises(ValueError):
                plan.compare_cases(self.cases, listing(*actual), listing(*ignored), os_name)

    def test_later_release_discovery_and_current_debug_gate_share_selector_rules(self):
        rows = [{"package": "p", "kind": "lib", "name": "p"}, {"package": "q", "kind": "test", "name": "a"},
                {"package": "q", "kind": "bin", "name": "b"}]
        debug = plan.core.test_build_args(rows)
        release = plan.core.test_build_args(rows, release=True)
        self.assertEqual([x for x in release if x != "--release"], debug)
        self.assertEqual(release[release.index("--jobs") + 1], "2")
        self.assertEqual(release[-5:], ["--lib", "--bin", "b", "--test", "a"])
        self.assertIn("--no-run", release)


if __name__ == "__main__":
    unittest.main()
