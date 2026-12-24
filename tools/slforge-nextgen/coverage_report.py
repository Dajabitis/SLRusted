#!/usr/bin/env python3
"""Emit the SDK contract coverage CSV from the two repository catalogues.

This is a report-only script. It never treats a generated class as an
implementation: the `implemented` flag comes from the contract source of truth
and the runtime evidence column stays `NOT RUN` for this night's snapshot.

Usage (from the repository root):
    python -I -B tools/slforge-nextgen/coverage_report.py --out coverage.csv
"""
from __future__ import annotations

import argparse
import csv
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
EVENTS = ROOT / "slforge/nextgen/contracts/events.v3.json"
TARGETS = ROOT / "slforge/nextgen/contracts/source/target-catalog.json"
GENERATED = ROOT / "slforge/nextgen/SLForge.NextGen.Contracts/Generated/GeneratedEventContracts.g.cs"


def generated_args_types() -> set[str]:
    """Names of args classes that actually exist in the generated C# output."""
    import re

    text = GENERATED.read_text(encoding="utf-8")
    return set(re.findall(r"public sealed class (\w+Args)\b", text))


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", required=True, help="output CSV path")
    args = parser.parse_args()

    events_doc = json.loads(EVENTS.read_text(encoding="utf-8"))
    targets_doc = json.loads(TARGETS.read_text(encoding="utf-8"))
    events = events_doc["events"]
    targets = {row["target_id"]: row for row in targets_doc["events"]}
    generated = generated_args_types()

    if len(events) != 682:
        raise SystemExit(f"expected 682 event contracts, found {len(events)}")
    missing = [e["targetId"] for e in events if e["targetId"] not in targets]
    if missing:
        raise SystemExit(f"events missing from target catalogue: {missing[:5]}")

    rows = []
    for event in events:
        target = targets[event["targetId"]]
        implemented = bool(event.get("implemented"))
        rows.append(
            {
                "target_id": event["targetId"],
                "public_name": event["publicName"],
                "domain": event.get("domain", ""),
                "phase": event.get("phase", ""),
                "delivery_phase": target.get("delivery_phase", ""),
                "event_kind": "" if event.get("eventKind") is None else event["eventKind"],
                "route": event.get("route") or "",
                "public_method": event.get("publicMethod") or "",
                "cancellable": str(bool(event.get("cancellable"))).lower(),
                "mutability": target.get("mutability", ""),
                "payload_type": event.get("payloadType", ""),
                "payload_class_generated": str(event.get("payloadType") in generated).lower(),
                "implemented": str(implemented).lower(),
                "status": "IMPLEMENTED" if implemented else "PLANNED",
                "runtime_evidence_this_shift": "NOT RUN",
                "notes": (
                    "Stage 3 damage slice; not Stage 5 acceptance"
                    if implemented
                    else "no real NextGen execution path in this snapshot"
                ),
            }
        )

    rows.sort(key=lambda row: (row["delivery_phase"], row["domain"], row["target_id"]))
    fields = list(rows[0].keys())
    out = Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    with out.open("w", encoding="utf-8", newline="") as handle:
        writer = csv.DictWriter(handle, fieldnames=fields)
        writer.writeheader()
        writer.writerows(rows)

    counts = {
        "total": len(rows),
        "implemented": sum(row["implemented"] == "true" for row in rows),
        "with_event_kind": sum(bool(row["event_kind"]) for row in rows),
        "with_route": sum(bool(row["route"]) for row in rows),
        "payload_classes": sum(row["payload_class_generated"] == "true" for row in rows),
        "mvp": sum(row["delivery_phase"] == "P3-MVP" for row in rows),
    }
    print(json.dumps(counts, indent=2))
    print(f"wrote {out} ({len(rows)} rows, {len(fields)} columns)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
