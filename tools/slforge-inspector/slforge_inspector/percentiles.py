"""Percentile definitions used by the inspector (stdlib only).

Method: **nearest-rank** (the NIST/ISO 1995 recommended definition).

For ``N`` samples sorted ascending as ``x[0..N-1]`` and percentile ``p`` in
``[0, 100]``::

    k = ceil(p / 100 * N)
    rank = min(max(k, 1), N)      # 1-based
    percentile = x[rank - 1]

The result is therefore always one of the observed samples (no interpolation).
This is chosen over linear interpolation because it is simple, exactly
reproducible across Python versions and unambiguous for the small sample counts
that development fixtures have. A percentile is only reported when at least one
sample exists: no samples means the value is unavailable (``None`` in JSON),
never zero.
"""

import math

PERCENTILE_METHOD = "nearest-rank"


def nearest_rank(sorted_values, percentile):
    """Return the nearest-rank percentile from an ascending list (or ``None``)."""
    if not sorted_values:
        return None
    if percentile < 0 or percentile > 100:
        raise ValueError("percentile must be between 0 and 100")
    n = len(sorted_values)
    # Use integer arithmetic on the percentile so p=95 is exactly 95, not a
    # binary float approximation that could round a rank up incorrectly.
    rank = (percentile * n + 99) // 100
    if rank < 1:
        rank = 1
    if rank > n:
        rank = n
    return sorted_values[rank - 1]


def duration_summary(values):
    """Summarize callback durations (milliseconds) with nearest-rank p50/p95/p99.

    ``values`` is an iterable of finite, non-negative numbers. ``None`` values
    must already have been excluded by the caller. Returns a dict with the
    method name, sample count and the three percentiles; each percentile is
    ``None`` when there are no samples. Never reports zero for missing data.
    """
    samples = sorted(float(value) for value in values)
    return {
        "method": PERCENTILE_METHOD,
        "count": len(samples),
        "p50": nearest_rank(samples, 50),
        "p95": nearest_rank(samples, 95),
        "p99": nearest_rank(samples, 99),
    }


def is_finite_number(value):
    """True for an int/float that is not a bool and is finite."""
    return (
        isinstance(value, (int, float))
        and not isinstance(value, bool)
        and math.isfinite(value)
    )
