"""Tests for the nearest-rank percentile definition."""

import sys
import unittest
from pathlib import Path

TOOL_DIR = Path(__file__).resolve().parent.parent
if str(TOOL_DIR) not in sys.path:
    sys.path.insert(0, str(TOOL_DIR))

from slforge_inspector.percentiles import (  # noqa: E402
    PERCENTILE_METHOD,
    duration_summary,
    is_finite_number,
    nearest_rank,
)


class NearestRankTests(unittest.TestCase):
    def test_method_name(self):
        self.assertEqual(PERCENTILE_METHOD, "nearest-rank")

    def test_empty_returns_none(self):
        self.assertIsNone(nearest_rank([], 50))
        self.assertIsNone(nearest_rank([], 95))
        self.assertIsNone(nearest_rank([], 99))

    def test_single_sample(self):
        for percentile in (0, 50, 95, 99, 100):
            self.assertEqual(nearest_rank([7.5], percentile), 7.5)

    def test_rank_formula_rounds_up(self):
        values = [1, 2, 3, 4]
        expected = {
            0: 1,
            1: 1,
            25: 1,
            26: 2,
            50: 2,
            51: 3,
            75: 3,
            76: 4,
            99: 4,
            100: 4,
        }
        for percentile, value in expected.items():
            with self.subTest(percentile=percentile):
                self.assertEqual(nearest_rank(values, percentile), value)

    def test_rejects_out_of_range_percentile(self):
        with self.assertRaises(ValueError):
            nearest_rank([1], -1)
        with self.assertRaises(ValueError):
            nearest_rank([1], 101)

    def test_duration_summary_empty_is_unavailable_not_zero(self):
        summary = duration_summary([])
        self.assertEqual(
            summary,
            {
                "method": "nearest-rank",
                "count": 0,
                "p50": None,
                "p95": None,
                "p99": None,
            },
        )

    def test_duration_summary_sorts_input(self):
        summary = duration_summary([5.5, 1.2, 2.4])
        self.assertEqual(summary["count"], 3)
        self.assertEqual(summary["p50"], 2.4)
        self.assertEqual(summary["p95"], 5.5)
        self.assertEqual(summary["p99"], 5.5)

    def test_hundred_samples(self):
        summary = duration_summary([float(value) for value in range(1, 101)])
        self.assertEqual(summary["count"], 100)
        self.assertEqual(summary["p50"], 50.0)
        self.assertEqual(summary["p95"], 95.0)
        self.assertEqual(summary["p99"], 99.0)

    def test_finite_number_helper(self):
        self.assertTrue(is_finite_number(0))
        self.assertTrue(is_finite_number(1.5))
        self.assertFalse(is_finite_number(True))
        self.assertFalse(is_finite_number(float("nan")))
        self.assertFalse(is_finite_number(float("inf")))
        self.assertFalse(is_finite_number("1.5"))
        self.assertFalse(is_finite_number(None))


if __name__ == "__main__":
    unittest.main()
