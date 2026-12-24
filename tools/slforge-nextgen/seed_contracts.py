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

# Stage 2 dry-fire collision resolution, with the Stage 3 D-016 neutral label.
# Both Phase 3 target IDs and all source aliases/kinds/routes/methods are
# preserved; only the duplicate's provisional public name and its derived payload
# proposal are replaced with a non-jurisdiction-neutral spelling.
DRY_FIRE_CANONICAL_ID = "SLF3.INVENTORY.DRY_FIRE_WEAPON.PRE"
DRY_FIRE_DUPLICATE_ID = "SLF3.INVENTORY.DRYFIR_WEAPON.PRE"
DRY_FIRE_CANONICAL_PUBLIC_NAME = "InventoryDryFiringWeapon"
DRY_FIRE_DUPLICATE_PUBLIC_NAME = "InventoryDryFireWeapon"
DRY_FIRE_DUPLICATE_PAYLOAD_TYPE = "InventoryDryFireWeaponArgs"

# Identity baseline captured from commit f826636f before the Stage 2 edit.
# These hashes cover only the fields that must not move: ids, aliases, EventKind
# allocation, routes and public methods. Public names are deliberately excluded
# because the dry-fire duplicate's provisional name was resolved in Stage 2 and
# its neutral spelling was fixed by Stage 3 D-016.
STAGE2_BASELINE_COMMIT = "f826636f2fafcb237035905b9840e8243fa89d52"
STAGE2_BASELINE = {
    "targetIdsSha256": "33aed448da57b5b61b1402b3d641879fb5eb50c4f43fe3a117d63605ddc3c176",
    "aliasesSha256": "f6ec6917bba28bcf69312b0128f1e7f132a8b85fe6482ac3eace55de411692e5",
    "eventKindAllocationSha256": "ba2fa11f4a0bbaf679b24ce05d2f69c533a528e11f3bda794c444981466a8699",
    "routesSha256": "117276b1de0f85aa2c2a4268ffd9f8e6c1e424c0e0c641ae58b8834da47bd143",
    "publicMethodsSha256": "3e1e462b327efce3e3c2b16cfa630b68058f24cc095078ec587376498f5768ed",
    "eventCount": 682,
    "allocatedEventKindCount": 78,
    "aliasCount": 806,
}

EVENT_KIND_RE = re.compile(r"^\s*([A-Za-z_][A-Za-z0-9_]*)\s*=\s*(\d+)\s*,", re.MULTILINE)


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_text(text: str) -> str:
    return sha256_bytes(text.encode("utf-8"))


def sha256_lines(values: list[str]) -> str:
    return sha256_text("\n".join(values) + "\n")


def identity_hashes(events: list[dict]) -> dict[str, object]:
    """Canonical hashes for the Stage 2 no-drift identity baseline.

    Public names are intentionally not hashed here; the dry-fire collision
    resolution changes exactly one provisional public name. Ids, aliases,
    EventKind allocation, routes and public methods must remain byte-for-byte
    addressed by the same order-preserving canonical lines.
    """
    return {
        "targetIdsSha256": sha256_lines([e["id"] for e in events]),
        "aliasesSha256": sha256_lines(
            [f"{e['id']}=" + ",".join(e["aliases"]) for e in events]
        ),
        "eventKindAllocationSha256": sha256_lines(
            [f"{e['id']}={e['eventKind']}" for e in events if e["eventKind"] is not None]
        ),
        "routesSha256": sha256_lines(
            [f"{e['id']}={e['route']}" for e in events if e["route"] is not None]
        ),
        "publicMethodsSha256": sha256_lines(
            [f"{e['id']}={e['publicMethod']}" for e in events if e["publicMethod"] is not None]
        ),
        "eventCount": len(events),
        "allocatedEventKindCount": sum(1 for e in events if e["eventKind"] is not None),
        "aliasCount": sum(len(e["aliases"]) for e in events),
    }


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
        public_name_source = raw["public_name_source"]
        legacy_events = list(raw.get("current_slforge_events", []))
        legacy_routes = list(raw.get("current_slforge_routes", []))

        # Explicit damage contract: the post damage target id is fixed to the
        # public name AfterDamage. Its research name PlayerHurt becomes an alias.
        if target_id == DAMAGE_POST_ID:
            public_name = "AfterDamage"
        elif target_id == DAMAGE_PRE_ID:
            public_name = "BeforeDamage"
        elif target_id == DRY_FIRE_DUPLICATE_ID:
            # EXILED Player.DryfiringWeapon and LabAPI PlayerEvents.DryFiringWeapon
            # describe the same pre-commit dry-fire operation. The source-confirmed
            # LabAPI target keeps the canonical public name; the EXILED duplicate
            # retains its target ID, source alias and raw catalog provenance but
            # gets the neutral, non-jurisdiction D-016 public name to end the
            # case-insensitive collision without embedding a source label.
            public_name = DRY_FIRE_DUPLICATE_PUBLIC_NAME
            public_name_source = (
                "stage3-d016-neutral-name: non-jurisdiction neutral spelling; "
                "raw catalog name is source.catalogPublicName; source identity "
                "is preserved by the target id, aliases and sourceContracts"
            )
        if target_id == DRY_FIRE_CANONICAL_ID:
            assert public_name == DRY_FIRE_CANONICAL_PUBLIC_NAME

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
        elif target_id == DRY_FIRE_DUPLICATE_ID:
            payload_type = DRY_FIRE_DUPLICATE_PAYLOAD_TYPE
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
                    "publicNameSource": public_name_source,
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

    baseline_now = identity_hashes(events)
    for key, expected in STAGE2_BASELINE.items():
        if baseline_now[key] != expected:
            raise SystemExit(
                "Stage 2 identity baseline changed for "
                f"{key}: {baseline_now[key]!r} != {expected!r}"
            )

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
                "public names. Stage 2 resolved the dry-fire collision: the source-confirmed LabAPI target "
                "SLF3.INVENTORY.DRY_FIRE_WEAPON.PRE owns the operation's canonical public name "
                "InventoryDryFiringWeapon; the deprecated duplicate SLF3.INVENTORY.DRYFIR_WEAPON.PRE keeps "
                "its target id, aliases and raw catalog provenance but uses the neutral, non-jurisdiction "
                "public name InventoryDryFireWeapon (Stage 3 D-016). All other public names are the "
                "provisional Phase 3 research names and require an ADR before being treated as published ABI."
            ),
            "aliasPolicy": (
                "Aliases include old SLForge public methods/routes, renamed research public names, and "
                "handler-qualified EXILED/LabAPI/SLForge source names (sdk:Handler.Name). Aliases must be "
                "globally unique (case-insensitive) and must not shadow any publicName. The retired dry-fire "
                "research name InventoryDryfiringWeapon is not retained as an alias because it folds to the "
                "same case-insensitive key as canonical public name InventoryDryFiringWeapon; the EXILED "
                "source alias exiled:Player.DryfiringWeapon remains on the duplicate target."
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
            "stage2IdentityBaseline": {
                "referenceCommit": STAGE2_BASELINE_COMMIT,
                **STAGE2_BASELINE,
                "scope": (
                    "target ids, ordered aliases, EventKind allocation, routes and public methods; "
                    "public names are excluded because the dry-fire duplicate is deliberately renamed"
                ),
                "publicNameChanges": [
                    {
                        "targetId": DRY_FIRE_DUPLICATE_ID,
                        "from": "InventoryDryfiringWeapon",
                        "to": DRY_FIRE_DUPLICATE_PUBLIC_NAME,
                    }
                ],
                "validatedBy": "tools/slforge-nextgen/validate_contracts.py",
            },
            "knownSourceConflicts": [
                {
                    "kind": "case-insensitive-public-name-collision",
                    "field": "publicName",
                    "targetIds": [
                        DRY_FIRE_CANONICAL_ID,
                        DRY_FIRE_DUPLICATE_ID,
                    ],
                    "publicNames": [
                        "InventoryDryFiringWeapon",
                        "InventoryDryfiringWeapon",
                    ],
                    "origin": "Phase 3 research target-catalog.json",
                    "resolutionStatus": "resolved-in-stage-3",
                    "nameDecision": "D-016",
                    "canonicalTargetId": DRY_FIRE_CANONICAL_ID,
                    "canonicalPublicName": DRY_FIRE_CANONICAL_PUBLIC_NAME,
                    "deprecatedTargetId": DRY_FIRE_DUPLICATE_ID,
                    "deprecatedPublicName": DRY_FIRE_DUPLICATE_PUBLIC_NAME,
                    "retiredPublicName": "InventoryDryfiringWeapon",
                    "evidence": {
                        "canonical": (
                            "LabAPI PlayerEvents.DryFiringWeapon (Pre, PlayerDryFiringWeaponEventArgs, "
                            "cancellable, status FULL, confidence source-confirmed) is the source-confirmed "
                            "pre-commit form of the same operation as EXILED Player.DryfiringWeapon."
                        ),
                        "deprecatedDuplicate": (
                            "EXILED Player.DryfiringWeapon (Pre, DryfiringWeaponEventArgs, IDeniableEvent, "
                            "status INVENTORY, confidence inferred) is the same pre-commit dry-fire operation "
                            "at the same native firearm dry-fire sites (AutomaticActionModule.UpdateServer, "
                            "DoubleActionModule.FireDry; EXILED additionally patches PumpActionModule)."
                        ),
                        "canonicalResearchNote": (
                            "docs/SLFORGE.md lists DryFiringWeapon/DryFiredWeapon as the current LabAPI "
                            "PlayerEvents pair and DryfiringWeapon (L491) as the legacy EXILED Player event."
                        ),
                        "namingBasis": (
                            "The catalog operation is 'dry fire weapon' and the source-confirmed LabAPI event "
                            "spells it DryFiringWeapon, so DryFiring is the canonical word segmentation; "
                            "EXILED's DryfiringWeapon is retained only through its source alias. Stage 3 "
                            "D-016 replaces the source-qualified duplicate public label with the neutral "
                            "non-jurisdiction name InventoryDryFireWeapon and payload InventoryDryFireWeaponArgs; "
                            "source identity remains in the target id, aliases, sourceContracts and "
                            "source.catalogPublicName."
                        ),
                    },
                    "aliasPolicy": (
                        "Both targets keep their own source alias: labapi:PlayerEvents.DryFiringWeapon on the "
                        "canonical target and exiled:Player.DryfiringWeapon on the duplicate. The retired "
                        "research public name InventoryDryfiringWeapon cannot be retained as an alias because "
                        "it folds to the same case-insensitive key as InventoryDryFiringWeapon; it remains "
                        "available as source.catalogPublicName. Cross-SDK callers of the duplicate should "
                        "migrate to SLF3.INVENTORY.DRY_FIRE_WEAPON.PRE."
                    ),
                    "deprecation": (
                        "SLF3.INVENTORY.DRYFIR_WEAPON.PRE is kept for target-ID provenance and is marked a "
                        "deprecated duplicate in documentation; its public name is the neutral D-016 spelling "
                        "and its source identity remains in source.catalogPublicName and aliases. No EventKind, "
                        "route, public method or implemented flag was allocated to either target, and no "
                        "generated public type exists for either."
                    ),
                    "validator": (
                        "The strict validator now enforces case-insensitive public-name uniqueness over all "
                        "682 records and asserts both resolved names, both target IDs and both source aliases."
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
