#!/usr/bin/env python3
"""Bootstrap slforge/nextgen/contracts/events.v3.json from vendored research inputs.

This script is the one-time seeding tool for the contract. It is NOT part of the
generation chain: after seeding, events.v3.json is the single hand-edited source
of truth and generate_contracts.py emits C#/Rust from it. Re-running this script
recreates the initial seed deterministically and will discard manual contract
edits.

Inputs (vendored, byte-identical to the research/SDK originals):
  slforge/nextgen/contracts/source/target-catalog.json
  slforge/nextgen/contracts/source/EventKind.cs

Output:
  slforge/nextgen/contracts/events.v3.json

Stdlib only. UTF-8, LF.
"""

from __future__ import annotations

import hashlib
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CONTRACTS = ROOT / "slforge" / "nextgen" / "contracts"
CATALOG_PATH = CONTRACTS / "source" / "target-catalog.json"
EVENTKIND_PATH = CONTRACTS / "source" / "EventKind.cs"
OUT_PATH = CONTRACTS / "events.v3.json"

DAMAGE_PRE_ID = "SLF3.PLAYER.DAMAGE.PRE"
DAMAGE_POST_ID = "SLF3.PLAYER.DAMAGE.POST"
AFTER_DAMAGE_KIND = 78

EVENT_KIND_RE = re.compile(r"^\s*([A-Za-z_][A-Za-z0-9_]*)\s*=\s*(\d+)\s*,", re.MULTILINE)


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_text(text: str) -> str:
    return sha256_bytes(text.encode("utf-8"))


def sha256_lines(values: list[str]) -> str:
    return sha256_text("\n".join(values) + "\n")


def load_event_kinds() -> list[tuple[str, int]]:
    text = EVENTKIND_PATH.read_text(encoding="utf-8")
    # Restrict to the enum body so XML comments cannot accidentally match.
    body = text[text.index("public enum EventKind") :]
    body = body[: body.index("}") + 1]
    return [(m.group(1), int(m.group(2))) for m in EVENT_KIND_RE.finditer(body)]


def catalog_contracts(raw: dict) -> list[dict]:
    """Normalise the research source-contract objects without losing identity."""
    out = []
    for c in raw.get("source_contracts", []):
        out.append(
            {
                "sdk": c["sdk"],
                "handler": c["handler"],
                "name": c["name"],
                "argsType": c.get("args_type"),
                "phase": c.get("phase"),
                "cancellable": bool(c.get("cancellable", False)),
                "status": c.get("status"),
            }
        )
    return out


def build_contract() -> dict:
    catalog_bytes = CATALOG_PATH.read_bytes()
    catalog = json.loads(catalog_bytes.decode("utf-8"))
    eventkind_bytes = EVENTKIND_PATH.read_bytes()
    kinds = load_event_kinds()
    kind_by_name = {name: number for name, number in kinds}
    if len(kinds) != 77 or [n for _, n in kinds] != list(range(1, 78)):
        raise SystemExit("EventKind snapshot is not the expected contiguous 1..77 range")

    raw_events = catalog["events"]
    if len(raw_events) != 682:
        raise SystemExit(f"expected 682 catalog events, found {len(raw_events)}")

    events: list[dict] = []
    for raw in raw_events:
        target_id = raw["target_id"]
        catalog_public_name = raw["public_name"]
        public_name = catalog_public_name
        legacy_events = list(raw.get("current_slforge_events", []))
        legacy_routes = list(raw.get("current_slforge_routes", []))

        # Explicit damage contract: the post damage target id is fixed to the
        # public name AfterDamage. Its research name PlayerHurt becomes an alias.
        if target_id == DAMAGE_POST_ID:
            public_name = "AfterDamage"
        elif target_id == DAMAGE_PRE_ID:
            public_name = "BeforeDamage"

        route: str | None = legacy_routes[0] if legacy_routes else None
        public_method: str | None = legacy_events[0] if legacy_events else None
        if target_id == DAMAGE_POST_ID:
            route = "AfterDamage"
            public_method = "AfterDamage"

        kind: int | None = kind_by_name.get(public_name)
        if target_id == DAMAGE_POST_ID:
            kind = AFTER_DAMAGE_KIND

        aliases: list[str] = []
        seen_aliases: set[str] = set()

        def add_alias(value: str | None) -> None:
            if value is None:
                return
            if value == public_name or value == target_id:
                return
            folded = value.casefold()
            if folded in seen_aliases:
                return
            seen_aliases.add(folded)
            aliases.append(value)

        # 1. Old SLForge public method names / routes (e.g. Hurting, Died).
        for value in legacy_events:
            add_alias(value)
        for value in legacy_routes:
            add_alias(value)

        # 2. Renamed research public names and explicit compatibility aliases.
        if target_id == DAMAGE_POST_ID:
            add_alias(catalog_public_name)  # PlayerHurt (prior catalog name)
            add_alias("PlayerDamaged")  # documented compatibility alias
            add_alias("Hurt")  # bare EXILED/LabAPI source name, globally unique

        # 3. EXILED/LabAPI/SLForge source names, handler-qualified for global
        #    uniqueness. The qualification is derived from real catalog data.
        for c in catalog_contracts(raw):
            add_alias(f'{c["sdk"]}:{c["handler"]}.{c["name"]}')

        implemented = target_id in (DAMAGE_PRE_ID, DAMAGE_POST_ID)
        if target_id == DAMAGE_PRE_ID:
            payload_type = "BeforeDamageArgs"
        elif target_id == DAMAGE_POST_ID:
            payload_type = "AfterDamageArgs"
        else:
            payload_type = raw["payload_type_proposal"]

        events.append(
            {
                "id": target_id,
                "targetId": target_id,
                "publicName": public_name,
                "aliases": aliases,
                "route": route,
                "eventKind": kind,
                "publicMethod": public_method,
                "domain": raw["domain"],
                "phase": raw["phase"],
                "cancellable": bool(raw["cancellation_supported"]),
                "payloadType": payload_type,
                "implemented": implemented,
                "source": {
                    "catalog": "phase-3-target-catalog",
                    "catalogPublicName": catalog_public_name,
                    "publicNameSource": raw["public_name_source"],
                    "sourceContracts": catalog_contracts(raw),
                    "legacy": {
                        "events": legacy_events,
                        "routes": legacy_routes,
                    },
                },
            }
        )

    ids = [e["id"] for e in events]
    public_names = [e["publicName"] for e in events]
    allocated = sorted(e["eventKind"] for e in events if e["eventKind"] is not None)
    if allocated != list(range(1, 79)):
        raise SystemExit(f"allocated EventKinds are not contiguous 1..78: {allocated}")

    return {
        "schemaVersion": 3,
        "contractVersion": "3.0.0",
        "sourceOfTruth": "slforge/nextgen/contracts/events.v3.json",
        "generatedBy": "tools/slforge-nextgen/generate_contracts.py",
        "eventCount": len(events),
        "allocationPolicy": {
            "eventKindAllocation": (
                "1..77 are frozen from slforge/SLForge.SDK/Events/EventKind.cs. "
                "New values are allocated append-only starting at 78. Never renumber or reuse a value."
            ),
            "nextEventKind": 79,
            "initialNewAllocation": {"AfterDamage": AFTER_DAMAGE_KIND},
            "implementedEvents": ["BeforeDamage", "AfterDamage"],
            "catalogOnlyPolicy": (
                "Events without an allocated EventKind keep eventKind=null and route=null. "
                "They exist for identity only and are not executable in this increment."
            ),
            "legacyWithoutKindPolicy": (
                "Six existing SLForge subscription routes have no EventKind in the frozen SDK. "
                "Their route and publicMethod are preserved with eventKind=null; no number is invented."
            ),
            "routePolicy": (
                "A route is the stable dispatch name. Existing routes and public methods are preserved; "
                "AfterDamage allocates the new route/public method AfterDamage. New routes are allocated "
                "only together with an EventKind and only for events implemented in that increment."
            ),
            "namePolicy": (
                "Existing EventKind names are frozen. BeforeDamage and AfterDamage are the explicit damage "
                "public names. All other public names are the provisional Phase 3 research names and "
                "require an ADR before being treated as published ABI."
            ),
            "aliasPolicy": (
                "Aliases include old SLForge public methods/routes, renamed research public names, and "
                "handler-qualified EXILED/LabAPI/SLForge source names (sdk:Handler.Name). Aliases must be "
                "globally unique (case-insensitive) and must not shadow any publicName."
            ),
            "conflictPrecedence": [
                "Frozen SLForge EventKind 1..77 names, numbers, routes and public methods",
                "Explicit damage contract (BeforeDamage=5, AfterDamage=78, canonical names/routes)",
                "Other existing SLForge routes/public methods preserved without an EventKind",
                "Phase 3 target IDs (all 682 preserved verbatim, in catalog order)",
                "Phase 3 provisional public names, payload proposals and aliases",
            ],
        },
        "provenance": {
            "sourceCommit": "21c7007893e9b33ed832d0405c1264f962757b06",
            "researchBaseCommit": "0ec0ca93e071311803cf750ba1f230bd3febbe85",
            "catalog": {
                "file": "target-catalog.json",
                "schema": catalog.get("schema"),
                "sha256": sha256_bytes(catalog_bytes),
                "targetCount": len(raw_events),
                "vendoredPath": "slforge/nextgen/contracts/source/target-catalog.json",
                "targetIdsSha256": sha256_lines(ids),
                "publicNamesSha256": sha256_lines(public_names),
                "orderPreserved": True,
            },
            "eventKind": {
                "file": "EventKind.cs",
                "sha256": sha256_bytes(eventkind_bytes),
                "count": len(kinds),
                "range": "1..77",
                "vendoredPath": "slforge/nextgen/contracts/source/EventKind.cs",
                "sdkPath": "slforge/SLForge.SDK/Events/EventKind.cs",
                "sdkUnchanged": True,
                "note": "The existing C# SDK EventKind 1..77 values are unchanged; AfterDamage=78 is additive NextGen only.",
            },
            "generated": {
                "csharp": "slforge/nextgen/SLForge.NextGen.Contracts/Generated/GeneratedEventContracts.g.cs",
                "rust": "crates/slforge-nextgen-contracts/src/generated.rs",
                "rustLib": "crates/slforge-nextgen-contracts/src/lib.rs",
                "golden": "slforge/nextgen/contracts/event-identity.golden.json",
            },
            "knownSourceConflicts": [
                {
                    "kind": "case-insensitive-public-name-collision",
                    "field": "publicName",
                    "targetIds": [
                        "SLF3.INVENTORY.DRY_FIRE_WEAPON.PRE",
                        "SLF3.INVENTORY.DRYFIR_WEAPON.PRE",
                    ],
                    "publicNames": [
                        "InventoryDryFiringWeapon",
                        "InventoryDryfiringWeapon",
                    ],
                    "origin": "Phase 3 research target-catalog.json",
                    "resolution": (
                        "Both targets are preserved verbatim (catalog-only, eventKind=null). "
                        "They are not renamed or merged. Public-name and alias resolution is exact "
                        "case-sensitive (C# StringComparer.Ordinal; Rust str equality), so the two "
                        "identities remain distinct at runtime."
                    ),
                    "validator": (
                        "Reported as a documented non-failing WARN; case-insensitive uniqueness is "
                        "enforced only for the implemented/exposed damage slice."
                    ),
                    "documentedIn": "docs/NEXTGEN-CONTRACTS.md",
                }
            ],
        },
        "events": events,
    }


def main() -> int:
    contract = build_contract()
    text = json.dumps(contract, ensure_ascii=False, indent=2) + "\n"
    OUT_PATH.write_text(text, encoding="utf-8", newline="\n")
    print(f"wrote {OUT_PATH.relative_to(ROOT)} ({len(contract['events'])} events, {len(text)} chars)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
