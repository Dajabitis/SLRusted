"""Report-view tests driven by the synthetic fixtures."""

import sys
import tempfile
import unittest
from pathlib import Path

TOOL_DIR = Path(__file__).resolve().parent.parent
if str(TOOL_DIR) not in sys.path:
    sys.path.insert(0, str(TOOL_DIR))

from slforge_inspector.aggregate import BOUNDARY_NOTE, build_report  # noqa: E402
from slforge_inspector.loader import load_inputs  # noqa: E402
from slforge_inspector.validate import collect_records  # noqa: E402

FIXTURES = TOOL_DIR / "fixtures"


def _report(*names, title="SLForge Inspector Report"):
    documents, problems, _ = load_inputs([FIXTURES / name for name in names], [])
    record_set = collect_records(documents, problems)
    return build_report(record_set, title=title)


def _by_plugin(items):
    return {item["pluginId"]: item for item in items}


class SessionFixtureTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.report = _report("synthetic-session.ndjson")

    def test_summary_and_boundary(self):
        summary = self.report["summary"]
        self.assertEqual(summary["records"], 52)
        self.assertEqual(summary["problems"], 0)
        self.assertEqual(summary["unknownRecords"], 0)
        self.assertEqual(summary["plugins"], 2)
        self.assertEqual(summary["generations"], 3)
        self.assertEqual(summary["recordTypes"]["call.executed"], 7)
        self.assertEqual(self.report["boundary"], BOUNDARY_NOTE)
        self.assertIn("never connects to the SLForge runtime", self.report["boundary"])
        self.assertEqual(self.report["reportVersion"], 1)
        self.assertEqual(self.report["tool"]["name"], "slforge-inspector")

    def test_plugin_states(self):
        view = self.report["plugins"]
        self.assertTrue(view["available"])
        items = _by_plugin(view["items"])
        self.assertEqual(
            items["alpha.plugin"],
            {
                "pluginId": "alpha.plugin",
                "state": "reloaded",
                "stateTick": 16,
                "generationId": "gen-a2",
                "activeSubscriptions": 2,
            },
        )
        self.assertEqual(items["beta.plugin"]["state"], "unloaded")
        self.assertEqual(items["beta.plugin"]["stateTick"], 23)
        self.assertEqual(view["byState"], {"reloaded": 1, "unloaded": 1})

    def test_generations(self):
        view = self.report["generations"]
        self.assertTrue(view["available"])
        self.assertEqual([item["generationId"] for item in view["items"]], ["gen-a1", "gen-a2", "gen-b1"])
        items = {item["generationId"]: item for item in view["items"]}
        self.assertEqual(items["gen-a1"]["state"], "unloaded")
        self.assertEqual(items["gen-a1"]["loadedAtTick"], 10)
        self.assertEqual(items["gen-a1"]["unloadedAtTick"], 14)
        self.assertEqual(items["gen-a1"]["events"], 2)
        self.assertEqual(items["gen-a2"]["state"], "loaded")
        self.assertIsNone(items["gen-a2"]["unloadedAtTick"])
        self.assertEqual(items["gen-b1"]["unloadedAtTick"], 23)
        self.assertEqual(view["byState"], {"loaded": 1, "unloaded": 2})

    def test_unload_reload_view(self):
        view = self.report["unloadReload"]
        self.assertTrue(view["available"])
        self.assertEqual(view["unloadEvents"], 2)
        self.assertEqual(view["reloadEvents"], 0)
        self.assertEqual(view["unloadedGenerations"], ["gen-a1", "gen-b1"])
        self.assertEqual(
            view["byPlugin"],
            [
                {"pluginId": "alpha.plugin", "unloadEvents": 1, "reloadEvents": 0},
                {"pluginId": "beta.plugin", "unloadEvents": 1, "reloadEvents": 0},
            ],
        )

    def test_subscriptions(self):
        view = self.report["subscriptions"]
        self.assertTrue(view["available"])
        self.assertEqual(view["active"], 2)
        self.assertEqual(view["inactive"], 2)
        items = {item["subscriptionId"]: item for item in view["items"]}
        self.assertEqual(items["sub-1"]["state"], "active")
        self.assertEqual(items["sub-1"]["eventType"], "PlayerDamaged")
        self.assertEqual(items["sub-2"]["state"], "inactive")
        self.assertEqual(items["sub-2"]["eventType"], "PlayerDied")
        self.assertEqual(items["sub-2"]["unregisteredAtTick"], 14)
        self.assertEqual(items["sub-2"]["reason"], "plugin reload")
        # Event type is retained from the register record when the unregister
        # record omits it.
        self.assertEqual(items["sub-3"]["eventType"], "PlayerDamaged")
        self.assertEqual(items["sub-4"]["registeredAtTick"], 16)
        self.assertEqual(
            view["byPlugin"],
            [
                {"pluginId": "alpha.plugin", "active": 2, "inactive": 1},
                {"pluginId": "beta.plugin", "active": 0, "inactive": 1},
            ],
        )

    def test_call_totals_and_ordering(self):
        view = self.report["calls"]
        self.assertTrue(view["available"])
        self.assertEqual(
            view["totals"],
            {
                "scheduled": 5,
                "executed": 7,
                "succeeded": 3,
                "failed": 1,
                "completed": 4,
                "exceptions": 2,
            },
        )
        self.assertEqual(
            [(item["pluginId"], item["callback"]) for item in view["byCallback"]],
            [
                ("alpha.plugin", "OnPlayerDamaged"),
                ("beta.plugin", "OnChat"),
                ("alpha.plugin", "OnTick"),
                ("beta.plugin", "BetaTick"),
            ],
        )
        self.assertEqual(
            view["byPlugin"],
            [
                {
                    "pluginId": "alpha.plugin",
                    "scheduled": 3,
                    "executed": 4,
                    "succeeded": 2,
                    "failed": 1,
                    "completed": 3,
                    "exceptions": 1,
                },
                {
                    "pluginId": "beta.plugin",
                    "scheduled": 2,
                    "executed": 3,
                    "succeeded": 1,
                    "failed": 0,
                    "completed": 1,
                    "exceptions": 1,
                },
            ],
        )

    def test_durations_use_nearest_rank(self):
        view = self.report["calls"]
        self.assertEqual(
            view["durationMs"],
            {
                "method": "nearest-rank",
                "count": 3,
                "p50": 2.4,
                "p95": 5.5,
                "p99": 5.5,
                "missing": 1,
            },
        )
        callbacks = {(item["pluginId"], item["callback"]): item for item in view["byCallback"]}
        damaged = callbacks[("alpha.plugin", "OnPlayerDamaged")]
        self.assertEqual(damaged["durationMs"]["p50"], 2.4)
        self.assertEqual(damaged["durationMs"]["p95"], 5.5)
        self.assertEqual(damaged["durationMs"]["p99"], 5.5)
        self.assertEqual(damaged["durationMs"]["missing"], 0)

        # A callback with completed records but no durations is unavailable,
        # not zero, and reports how many samples were missing.
        beta = callbacks[("beta.plugin", "BetaTick")]
        self.assertEqual(beta["durationMs"]["count"], 0)
        self.assertIsNone(beta["durationMs"]["p50"])
        self.assertEqual(beta["durationMs"]["missing"], 1)

        # A callback with no completed records is also unavailable.
        chat = callbacks[("beta.plugin", "OnChat")]
        self.assertIsNone(chat["durationMs"]["p95"])
        self.assertEqual(chat["durationMs"]["count"], 0)

    def test_exceptions(self):
        view = self.report["exceptions"]
        self.assertTrue(view["available"])
        self.assertEqual(view["total"], 2)
        self.assertEqual(
            view["items"],
            [
                {
                    "pluginId": "alpha.plugin",
                    "callback": "OnPlayerDamaged",
                    "exceptionType": "InvalidOperationException",
                    "message": "config missing",
                    "count": 1,
                    "firstSeq": 20,
                    "lastSeq": 20,
                },
                {
                    "pluginId": "beta.plugin",
                    "callback": "OnChat",
                    "exceptionType": "UnauthorizedAccessException",
                    "message": "stale token",
                    "count": 1,
                    "firstSeq": 47,
                    "lastSeq": 47,
                },
            ],
        )

    def test_command_queues(self):
        view = self.report["commandQueues"]
        self.assertTrue(view["available"])
        self.assertEqual(len(view["items"]), 1)
        item = view["items"][0]
        self.assertEqual(item["pluginId"], "alpha.plugin")
        self.assertEqual(
            {key: item[key] for key in ("enqueued", "completed", "failed", "cancelled", "skipped")},
            {"enqueued": 3, "completed": 1, "failed": 1, "cancelled": 0, "skipped": 1},
        )
        self.assertEqual(item["maxQueueDepth"], 1)
        self.assertEqual(item["lastQueueDepth"], 1)
        self.assertEqual(
            item["byCommand"],
            [
                {
                    "command": "/heal",
                    "enqueued": 3,
                    "completed": 1,
                    "failed": 1,
                    "cancelled": 0,
                    "skipped": 1,
                }
            ],
        )
        self.assertEqual(
            item["failures"],
            [{"command": "/heal", "reason": "permission denied", "count": 1}],
        )

    def test_active_timers(self):
        view = self.report["timers"]
        self.assertTrue(view["available"])
        self.assertEqual(view["byState"], {"registered": 1, "cancelled": 2})
        self.assertEqual([item["timerId"] for item in view["activeTimers"]], ["t-1"])
        active = view["activeTimers"][0]
        self.assertEqual(active["callback"], "OnTimer")
        self.assertEqual(active["dueAtTick"], 25)
        self.assertEqual(active["intervalTicks"], 10)
        self.assertEqual(active["scope"], "generation")
        self.assertEqual(active["token"], "alpha.timer")
        self.assertEqual(active["label"], "autosave")
        items = {item["timerId"]: item for item in view["items"]}
        self.assertEqual(items["t-2"]["state"], "cancelled")
        self.assertEqual(items["t-2"]["stateTick"], 20)
        self.assertEqual(items["t-2"]["reason"], "cancelled by plugin")
        self.assertEqual(items["t-3"]["dueAtTick"], 32)
        self.assertEqual(items["t-3"]["reason"], "plugin unloaded")

    def test_stale_handles(self):
        view = self.report["staleHandles"]
        self.assertTrue(view["available"])
        self.assertEqual(
            view["items"],
            [
                {
                    "pluginId": "alpha.plugin",
                    "handleId": "h-cmd-1",
                    "kind": "command",
                    "generationId": "gen-a1",
                    "reason": "staleGeneration",
                    "tick": 14,
                    "seq": 24,
                },
                {
                    "pluginId": "beta.plugin",
                    "handleId": "h-sub-2",
                    "kind": "subscription",
                    "generationId": "gen-b1",
                    "reason": "staleEpoch",
                    "tick": 22,
                    "seq": 48,
                },
            ],
        )
        self.assertEqual(
            view["references"], {"callSkippedStale": 1, "commandQueueSkipped": 1}
        )

    def test_failure_reasons(self):
        view = self.report["failures"]
        self.assertTrue(view["available"])
        self.assertEqual(view["total"], 3)
        self.assertEqual(
            [(item["operation"], item["target"], item["reason"]) for item in view["items"]],
            [
                ("callback", "OnPlayerDamaged", "config missing"),
                ("command", "/heal", "permission denied"),
                ("config reload", "alpha.plugin", "invalid JSON"),
            ],
        )
        self.assertEqual(view["byOperation"], {"callback": 1, "command": 1, "config reload": 1})
        self.assertTrue(all(item["count"] == 1 for item in view["items"]))

    def test_record_problem_list_is_empty(self):
        self.assertEqual(self.report["problems"], [])


class ReloadFixtureTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.report = _report("synthetic-reload.ndjson")

    def test_generation_reload_state(self):
        items = {item["generationId"]: item for item in self.report["generations"]["items"]}
        self.assertEqual(items["gen-g1"]["state"], "reloaded")
        self.assertEqual(items["gen-g1"]["reloadCount"], 1)
        self.assertEqual(items["gen-g1"]["loadedAtTick"], 60)
        self.assertIsNone(items["gen-g1"]["unloadedAtTick"])
        self.assertEqual(items["gen-g1"]["events"], 2)
        self.assertEqual(items["gen-g2"]["state"], "unloaded")
        self.assertEqual(items["gen-g2"]["reloadCount"], 0)
        self.assertEqual(items["gen-g1"]["pluginId"], "gamma.plugin")

    def test_unload_and_reload_counts(self):
        view = self.report["unloadReload"]
        self.assertEqual(view["unloadEvents"], 1)
        self.assertEqual(view["reloadEvents"], 1)
        self.assertEqual(view["unloadedGenerations"], ["gen-g2"])
        self.assertEqual(
            view["byPlugin"],
            [{"pluginId": "gamma.plugin", "unloadEvents": 1, "reloadEvents": 1}],
        )

    def test_plugin_and_subscription_state_after_reload(self):
        plugin = self.report["plugins"]["items"][0]
        self.assertEqual(plugin["state"], "unloaded")
        self.assertEqual(plugin["stateTick"], 70)
        self.assertEqual(plugin["generationId"], "gen-g2")
        self.assertEqual(plugin["activeSubscriptions"], 0)
        subs = self.report["subscriptions"]
        self.assertEqual(subs["active"], 0)
        self.assertEqual(subs["inactive"], 2)
        items = {item["subscriptionId"]: item for item in subs["items"]}
        self.assertEqual(items["sub-g1"]["state"], "inactive")
        self.assertEqual(items["sub-g1"]["unregisteredAtTick"], 60)
        self.assertEqual(items["sub-g2"]["state"], "inactive")
        self.assertEqual(items["sub-g2"]["eventType"], "PlayerDamaged")


class SparseFixtureTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.report = _report("synthetic-sparse.ndjson")

    def test_plugin_view_is_available_but_other_views_are_not(self):
        report = self.report
        self.assertEqual(report["summary"]["records"], 1)
        self.assertTrue(report["plugins"]["available"])
        self.assertEqual(report["plugins"]["byState"], {"loaded": 1})
        item = report["plugins"]["items"][0]
        self.assertEqual(item["pluginId"], "solo.plugin")
        self.assertEqual(item["state"], "loaded")
        self.assertIsNone(item["generationId"])
        self.assertIsNone(item["activeSubscriptions"])
        for name in (
            "generations",
            "unloadReload",
            "subscriptions",
            "calls",
            "exceptions",
            "commandQueues",
            "timers",
            "staleHandles",
            "failures",
        ):
            with self.subTest(view=name):
                self.assertFalse(report[name]["available"])
                self.assertEqual(report[name]["records"], 0)

    def test_unavailable_views_report_null_not_zero(self):
        report = self.report
        self.assertIsNone(report["generations"]["byState"])
        self.assertIsNone(report["unloadReload"]["unloadEvents"])
        self.assertIsNone(report["unloadReload"]["reloadEvents"])
        self.assertIsNone(report["subscriptions"]["active"])
        self.assertIsNone(report["subscriptions"]["inactive"])
        self.assertIsNone(report["calls"]["totals"])
        self.assertIsNone(report["calls"]["durationMs"]["p50"])
        self.assertIsNone(report["calls"]["durationMs"]["p95"])
        self.assertIsNone(report["calls"]["durationMs"]["p99"])
        self.assertEqual(report["calls"]["durationMs"]["count"], 0)
        self.assertIsNone(report["exceptions"]["total"])
        self.assertIsNone(report["timers"]["byState"])
        self.assertIsNone(report["failures"]["total"])
        self.assertEqual(
            report["staleHandles"]["references"],
            {"callSkippedStale": None, "commandQueueSkipped": None},
        )
        for name in ("generations", "subscriptions", "exceptions", "commandQueues", "timers", "staleHandles", "failures"):
            self.assertIn("items", report[name])
            self.assertEqual(report[name]["items"], [])
        self.assertEqual(report["calls"]["byCallback"], [])
        self.assertEqual(report["calls"]["byPlugin"], [])


class CombinedInputTests(unittest.TestCase):
    def test_inputs_are_processed_in_file_order(self):
        report = _report(
            "synthetic-session.ndjson", "synthetic-reload.ndjson", "synthetic-sparse.ndjson"
        )
        self.assertEqual(report["summary"]["records"], 64)
        self.assertEqual(report["summary"]["problems"], 0)
        self.assertEqual(
            [item["pluginId"] for item in report["plugins"]["items"]],
            ["alpha.plugin", "beta.plugin", "gamma.plugin", "solo.plugin"],
        )
        self.assertEqual(report["unloadReload"]["unloadEvents"], 3)
        self.assertEqual(report["unloadReload"]["reloadEvents"], 1)
        self.assertEqual(report["subscriptions"]["active"], 2)
        self.assertEqual(report["subscriptions"]["inactive"], 4)
        self.assertEqual(report["failures"]["total"], 3)


class TolerantInputTests(unittest.TestCase):
    def test_bad_lines_are_reported_but_valid_records_still_reported(self):
        text = "\n".join(
            [
                '{"schemaVersion":1,"seq":1,"record":"plugin.registered","pluginId":"a","tick":1}',
                "{broken json",
                '{"schemaVersion":1,"seq":2,"record":"future.metric","pluginId":"a"}',
                '{"schemaVersion":1,"seq":3,"record":"generation","generationId":"g","pluginId":"a"}',
                '{"schemaVersion":1,"seq":4,"record":"plugin.registered","pluginId":"b","tick":2}',
            ]
        ) + "\n"
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "mixed.ndjson"
            path.write_text(text, encoding="utf-8")
            documents, problems, _ = load_inputs([path], [])
            record_set = collect_records(documents, problems)
            report = build_report(record_set)

        self.assertEqual([problem.code for problem in record_set.problems], ["invalid-json", "unknown-record", "invalid-field"])
        self.assertTrue(all(problem.message.startswith("mixed.ndjson: ") for problem in record_set.problems))
        self.assertEqual(report["summary"]["records"], 2)
        self.assertEqual(report["summary"]["problems"], 3)
        self.assertEqual(report["summary"]["unknownRecords"], 1)
        self.assertEqual([item["pluginId"] for item in report["plugins"]["items"]], ["a", "b"])
        self.assertFalse(report["generations"]["available"])
        self.assertEqual(len(report["problems"]), 3)
        self.assertEqual(report["problems"][0]["code"], "invalid-json")


if __name__ == "__main__":
    unittest.main()
