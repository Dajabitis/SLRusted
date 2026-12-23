"""Deterministic JSON rendering of the inspector report."""

import json


def render_json(report):
    """Serialize a report dict to pretty JSON with a trailing newline.

    Insertion order is preserved (the report builder inserts keys in a fixed
    order and sorts every list). Non-finite floats are rejected so a report is
    always standard JSON.
    """
    return json.dumps(report, indent=2, ensure_ascii=True, allow_nan=False) + "\n"
