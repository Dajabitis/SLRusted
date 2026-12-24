#!/usr/bin/env python3
"""Static identity validator for SLForge NextGen event contracts.

This is a STATIC check. It does not build, run, or test C#, Rust, the game or a
server. It proves identity/uniqueness/provenance and that the checked-in
generated outputs match the single source of truth.

Usage:
  python tools/slforge-nextgen/validate_contracts.py

Exit code 0 = all checks passed; 1 = at least one check failed.
Stdlib only.
"""

from __future__ import annotations

import hashlib
import importlib.util
import json
import re
import sys
from pathlib import Path

# Importing the generator for freshness checks must not leave __pycache__ in the tree.
sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parents[2]
CONTRACTS = ROOT / "slforge" / "nextgen" / "contracts"
CONTRACT_PATH = CONTRACTS / "events.v3.json"
CATALOG_PATH = CONTRACTS / "source" / "target-catalog.json"
EVENTKIND_SNAPSHOT_PATH = CONTRACTS / "source" / "EventKind.cs"
SDK_EVENTKIND_PATH = ROOT / "slforge" / "SLForge.SDK" / "Events" / "EventKind.cs"
GOLDEN_PATH = CONTRACTS / "event-identity.golden.json"
GENERATOR_PATH = ROOT / "tools" / "slforge-nextgen" / "generate_contracts.py"

CSHARP_PATH = ROOT / "slforge" / "nextgen" / "SLForge.NextGen.Contracts" / "Generated" / "GeneratedEventContracts.g.cs"
RUST_GENERATED_PATH = ROOT / "crates" / "slforge-nextgen-contracts" / "src" / "generated.rs"
RUST_LIB_PATH = ROOT / "crates" / "slforge-nextgen-contracts" / "src" / "lib.rs"

EVENTKIND_RE = re.compile(r"^\s*([A-Za-z_][A-Za-z0-9_]*)\s*=\s*(\d+)\s*,", re.MULTILINE)

DAMAGE_PRE_ID = "SLF3.PLAYER.DAMAGE.PRE"
DAMAGE_POST_ID = "SLF3.PLAYER.DAMAGE.POST"
IDENTITY_GATE_PATH = ROOT / "tools" / "slforge-nextgen" / "contract_identity_gate.py"

DRY_FIRE_CANONICAL_ID = "SLF3.INVENTORY.DRY_FIRE_WEAPON.PRE"
DRY_FIRE_DUPLICATE_ID = "SLF3.INVENTORY.DRYFIR_WEAPON.PRE"
DRY_FIRE_CANONICAL_PUBLIC_NAME = "InventoryDryFiringWeapon"
DRY_FIRE_DUPLICATE_PUBLIC_NAME = "InventoryDryFireWeapon"
DRY_FIRE_DUPLICATE_PAYLOAD_TYPE = "InventoryDryFireWeaponArgs"
DRY_FIRE_RETIRED_PUBLIC_NAME = "InventoryDryfiringWeapon"

# Stage 2 identity baseline from f826636f (see seed_contracts.py). These values
# are duplicated here so the validator can detect a baseline-and-contract edit
# that agrees with itself. Public names are excluded because the dry-fire
# duplicate's provisional name was resolved in Stage 2 and fixed to the neutral
# Stage 3 D-016 spelling.
STAGE2_BASELINE = {
    "targetIdsSha256": "33aed448da57b5b61b1402b3d641879fb5eb50c4f43fe3a117d63605ddc3c176",
    "aliasesSha256": "f6ec6917bba28bcf69312b0128f1e7f132a8b85fe6482ac3eace55de411692e5",
    "eventKindAllocationSha256": "ba2fa11f4a0bbaf679b24ce05d2f69c533a528e11f3bda794c444981466a8699",
    "routesSha256": "117276b1de0f85aa2c2a4268ffd9f8e6c1e424c0e0c641ae58b8834da47bd143",
    "publicMethodsSha256": "3e1e462b327efce3e3c2b16cfa630b68058f24cc095078ec587376498f5768ed",
}

failures: list[str] = []
warnings: list[str] = []
checks = 0


def check(name: str, condition: bool, detail: str = "") -> bool:
    global checks
    checks += 1
    if not condition:
        failures.append(f"{name}: {detail}" if detail else name)
        print(f"FAIL  {name}" + (f" — {detail}" if detail else ""))
    return condition


def warn(name: str, detail: str = "") -> None:
    warnings.append(f"{name}: {detail}" if detail else name)
    print(f"WARN  {name}" + (f" — {detail}" if detail else ""))


def section(title: str) -> None:
    print()
    print(f"== {title} ==")


def sha256_text(text: str) -> str:
    return hashlib.sha256(text.encode("utf-8")).hexdigest()


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_lines(values: list[str]) -> str:
    return sha256_text("\n".join(values) + "\n")


def baseline_hashes(events: list[dict]) -> dict[str, object]:
    """Order-preserving identity hashes; public names are excluded by design."""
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


def parse_event_kinds(text: str) -> list[tuple[str, int]]:
    body = text[text.index("public enum EventKind") :]
    body = body[: body.index("}") + 1]
    return [(m.group(1), int(m.group(2))) for m in EVENTKIND_RE.finditer(body)]


def load_generator():
    spec = importlib.util.spec_from_file_location("slforge_nextgen_generate_contracts", GENERATOR_PATH)
    module = importlib.util.module_from_spec(spec)
    assert spec.loader is not None
    spec.loader.exec_module(module)
    return module


def load_identity_gate():
    spec = importlib.util.spec_from_file_location("slforge_nextgen_contract_identity_gate", IDENTITY_GATE_PATH)
    module = importlib.util.module_from_spec(spec)
    assert spec.loader is not None
    spec.loader.exec_module(module)
    return module


def main() -> int:
    print("SLForge NextGen contract static validator")
    print(f"repository: {ROOT}")
    print("scope: static identity/uniqueness/provenance/generation checks only; no build or test is run")

    for path in (CONTRACT_PATH, CATALOG_PATH, EVENTKIND_SNAPSHOT_PATH, GOLDEN_PATH, GENERATOR_PATH, IDENTITY_GATE_PATH, SDK_EVENTKIND_PATH):
        if not path.exists():
            print(f"FAIL  required input missing: {path}")
            return 1

    contract = json.loads(CONTRACT_PATH.read_text(encoding="utf-8"))
    catalog = json.loads(CATALOG_PATH.read_text(encoding="utf-8"))
    catalog_bytes = CATALOG_PATH.read_bytes()
    eventkind_snapshot_bytes = EVENTKIND_SNAPSHOT_PATH.read_bytes()
    eventkind_snapshot_text = eventkind_snapshot_bytes.decode("utf-8")
    snapshot_kinds = parse_event_kinds(eventkind_snapshot_text)
    raw_events = catalog["events"]
    events = contract["events"]

    section("Schema and count")
    check("schemaVersion is 3", contract.get("schemaVersion") == 3, repr(contract.get("schemaVersion")))
    check("contractVersion is 3.0.0", contract.get("contractVersion") == "3.0.0", repr(contract.get("contractVersion")))
    check("eventCount field equals 682", contract.get("eventCount") == 682, repr(contract.get("eventCount")))
    check("events length is 682", len(events) == 682, str(len(events)))
    check("catalog target_count is 682", catalog.get("target_count") == 682, repr(catalog.get("target_count")))
    check("research catalog has 682 events", len(raw_events) == 682, str(len(raw_events)))

    section("Target identity (all 682, exact order)")
    catalog_ids = [e["target_id"] for e in raw_events]
    contract_ids = [e["id"] for e in events]
    check("682 target IDs match the research catalog exactly, in order", contract_ids == catalog_ids)
    check("every record has id == targetId", all(e.get("id") == e.get("targetId") for e in events))
    check("no missing/extra target IDs", set(contract_ids) == set(catalog_ids))
    check("unique event IDs", len(set(contract_ids)) == 682, f"{len(set(contract_ids))} unique")
    check("unique public names (case-sensitive)", len({e["publicName"] for e in events}) == 682)
    folded_names: dict[str, list[str]] = {}
    for event in events:
        folded_names.setdefault(event["publicName"].casefold(), []).append(event["id"])
    case_collisions = {name: ids for name, ids in folded_names.items() if len(ids) > 1}
    check(
        "public names are unique case-insensitively (dry-fire collision resolved)",
        not case_collisions,
        "; ".join(f"{name}: {', '.join(ids)}" for name, ids in sorted(case_collisions.items())),
    )
    exposed = [e for e in events if e.get("implemented")]
    check(
        "implemented/exposed public names are unique case-insensitively",
        len({e["publicName"].casefold() for e in exposed}) == len(exposed),
    )

    section("EventKind preservation (1..77) and additive 78")
    check("eventkind snapshot is 1..77 contiguous", len(snapshot_kinds) == 77 and [n for _, n in snapshot_kinds] == list(range(1, 78)))
    for name, number in snapshot_kinds:
        matches = [e for e in events if e["publicName"] == name]
        if len(matches) != 1:
            check(f"EventKind {number} {name} exists once", False, f"{len(matches)} records")
            continue
        event = matches[0]
        check(f"EventKind {number} {name} preserved", event["eventKind"] == number, repr(event["eventKind"]))
        check(f"EventKind {number} {name} route preserved", event["route"] == name, repr(event["route"]))
        legacy = event.get("source", {}).get("legacy", {})
        legacy_method = legacy.get("events", [None])[0] if legacy.get("events") else None
        check(
            f"EventKind {number} {name} publicMethod preserved",
            event["publicMethod"] == legacy_method,
            f"{event['publicMethod']!r} vs {legacy_method!r}",
        )
    allocated = [e["eventKind"] for e in events if e.get("eventKind") is not None]
    check("allocated EventKinds are exactly 1..78, each once", sorted(allocated) == list(range(1, 79)))
    after_rows = [e for e in events if e.get("publicName") == "AfterDamage"]
    check("AfterDamage exists exactly once", len(after_rows) == 1)
    if len(after_rows) == 1:
        after = after_rows[0]
        check("AfterDamage eventKind is 78", after["eventKind"] == 78, repr(after["eventKind"]))
        check("AfterDamage id is SLF3.PLAYER.DAMAGE.POST", after["id"] == DAMAGE_POST_ID, after["id"])
        check("AfterDamage route is AfterDamage", after["route"] == "AfterDamage", repr(after["route"]))
        check("AfterDamage publicMethod is AfterDamage", after["publicMethod"] == "AfterDamage", repr(after["publicMethod"]))
    before_rows = [e for e in events if e.get("publicName") == "BeforeDamage"]
    check("BeforeDamage exists exactly once", len(before_rows) == 1)
    if len(before_rows) == 1:
        before = before_rows[0]
        check("BeforeDamage eventKind is 5", before["eventKind"] == 5, repr(before["eventKind"]))
        check("BeforeDamage id is SLF3.PLAYER.DAMAGE.PRE", before["id"] == DAMAGE_PRE_ID, before["id"])
        check("BeforeDamage route is BeforeDamage", before["route"] == "BeforeDamage", repr(before["route"]))
        check("BeforeDamage publicMethod is Hurting", before["publicMethod"] == "Hurting", repr(before["publicMethod"]))
        check("BeforeDamage alias Hurting present", "Hurting" in before["aliases"])
    # D-017 (authorized additive native AfterDamage post-commit notification) adds
    # exactly AfterDamage = 78 to the live SDK enum. The vendored snapshot remains the
    # frozen 1..77 provenance baseline, so parse the live SDK in order and allow only
    # that one appended suffix member; do not byte-hash the modified live SDK.
    sdk_kinds = parse_event_kinds(SDK_EVENTKIND_PATH.read_text(encoding="utf-8"))
    check(
        "SDK EventKind preserves the frozen snapshot 1..77 in order",
        sdk_kinds[: len(snapshot_kinds)] == snapshot_kinds,
        "current SDK EventKind.cs changes a pre-existing kind",
    )
    check(
        "SDK EventKind adds exactly AfterDamage = 78 after the preserved 1..77",
        sdk_kinds[len(snapshot_kinds) :] == [("AfterDamage", 78)],
        f"additive suffix: {sdk_kinds[len(snapshot_kinds):]!r}",
    )

    section("Routes, public methods and aliases")
    routes = [e["route"] for e in events if e.get("route") is not None]
    methods = [e["publicMethod"] for e in events if e.get("publicMethod") is not None]
    check("unique routes (case-insensitive)", len({r.casefold() for r in routes}) == len(routes), f"{len(routes)} routes, {len({r.casefold() for r in routes})} unique")
    check("unique public methods (case-insensitive)", len({m.casefold() for m in methods}) == len(methods), f"{len(methods)} methods, {len({m.casefold() for m in methods})} unique")
    check("every route has a publicMethod", all(e.get("publicMethod") is not None for e in events if e.get("route") is not None))
    check("every eventKind>0 event has a route", all(e.get("route") is not None for e in events if e.get("eventKind") is not None))
    check("every eventKind>0 event has a publicMethod", all(e.get("publicMethod") is not None for e in events if e.get("eventKind") is not None))
    check("every eventKind>0 event has at least one alias", all(e.get("aliases") for e in events if e.get("eventKind") is not None))

    public_names = {e["publicName"].casefold() for e in events}
    ids = {e["id"].casefold() for e in events}
    seen_aliases: dict[str, str] = {}
    alias_errors: list[str] = []
    for event in events:
        own = event["publicName"].casefold()
        seen_here: set[str] = set()
        for alias in event["aliases"]:
            folded = alias.casefold()
            if not alias or alias != alias.strip():
                alias_errors.append(f"{event['id']}: empty or whitespace-padded alias {alias!r}")
            if folded in seen_here:
                alias_errors.append(f"{event['id']}: duplicate alias {alias!r}")
            seen_here.add(folded)
            if folded == own:
                alias_errors.append(f"{event['id']}: alias {alias!r} shadows its own publicName")
            if folded in public_names:
                alias_errors.append(f"{event['id']}: alias {alias!r} shadows publicName {alias!r}")
            if folded in ids:
                alias_errors.append(f"{event['id']}: alias {alias!r} shadows an event id")
            if folded in seen_aliases and seen_aliases[folded] != event["id"]:
                alias_errors.append(f"{event['id']}: alias {alias!r} already used by {seen_aliases[folded]}")
            seen_aliases.setdefault(folded, event["id"])
    check("aliases are globally unique and do not shadow public names/ids", not alias_errors, "; ".join(alias_errors[:8]))
    check("every record has at least one alias", all(e["aliases"] for e in events), str(sum(1 for e in events if not e["aliases"])))

    # Source-derived aliases must be present for every real source contract.
    source_alias_errors: list[str] = []
    for event in events:
        aliases = set(event["aliases"])
        for source in event.get("source", {}).get("sourceContracts", []):
            qualified = f'{source["sdk"]}:{source["handler"]}.{source["name"]}'
            if qualified not in aliases:
                source_alias_errors.append(f"{event['id']}: missing source alias {qualified}")
    check("every source contract is represented by a qualified alias", not source_alias_errors, "; ".join(source_alias_errors[:8]))

    # Existing SLForge routes/public methods and non-damage catalog names must be preserved.
    legacy_errors: list[str] = []
    by_id = {e["id"]: e for e in events}
    for raw in raw_events:
        event = by_id.get(raw["target_id"])
        if event is None:
            continue
        legacy_events = raw.get("current_slforge_events", [])
        legacy_routes = raw.get("current_slforge_routes", [])
        if raw["target_id"] == DAMAGE_POST_ID:
            # Explicitly re-contracted post-damage identity: old name becomes an alias.
            if raw["public_name"] not in event["aliases"]:
                legacy_errors.append(f"{raw['target_id']}: prior public name {raw['public_name']} missing from aliases")
            continue
        if raw["target_id"] == DRY_FIRE_DUPLICATE_ID:
            # Approved Stage 2 exception (lead decision stage2-01): only the
            # provisional public name/payload proposal may change; the raw
            # catalog name must remain recorded as provenance.
            if event["publicName"] != DRY_FIRE_DUPLICATE_PUBLIC_NAME:
                legacy_errors.append(
                    f"{raw['target_id']}: expected approved publicName {DRY_FIRE_DUPLICATE_PUBLIC_NAME}, "
                    f"found {event['publicName']}"
                )
            if event.get("source", {}).get("catalogPublicName") != raw["public_name"]:
                legacy_errors.append(
                    f"{raw['target_id']}: source.catalogPublicName changed from {raw['public_name']} "
                    f"to {event.get('source', {}).get('catalogPublicName')!r}"
                )
        elif event["publicName"] != raw["public_name"]:
            legacy_errors.append(f"{raw['target_id']}: publicName changed {raw['public_name']} -> {event['publicName']}")
        if legacy_events and event["publicMethod"] != legacy_events[0]:
            legacy_errors.append(f"{raw['target_id']}: publicMethod lost {legacy_events[0]} -> {event['publicMethod']}")
        if legacy_routes and event["route"] != legacy_routes[0]:
            legacy_errors.append(f"{raw['target_id']}: route lost {legacy_routes[0]} -> {event['route']}")
    check("existing routes/public methods/names preserved (one approved dry-fire publicName exception)", not legacy_errors, "; ".join(legacy_errors[:8]))

    section("Dry-fire collision resolution (stage2-01, Stage 3 D-016 neutral name)")
    canonical = by_id.get(DRY_FIRE_CANONICAL_ID)
    duplicate = by_id.get(DRY_FIRE_DUPLICATE_ID)
    canonical_source = (canonical or {}).get("source", {})
    duplicate_source = (duplicate or {}).get("source", {})
    check("canonical dry-fire target SLF3.INVENTORY.DRY_FIRE_WEAPON.PRE exists once", canonical is not None)
    check("duplicate dry-fire target SLF3.INVENTORY.DRYFIR_WEAPON.PRE exists once", duplicate is not None)
    check("canonical dry-fire target owns InventoryDryFiringWeapon", (canonical or {}).get("publicName") == DRY_FIRE_CANONICAL_PUBLIC_NAME)
    check("duplicate dry-fire target owns the neutral D-016 name InventoryDryFireWeapon", (duplicate or {}).get("publicName") == DRY_FIRE_DUPLICATE_PUBLIC_NAME)
    check("canonical dry-fire payload type preserved", (canonical or {}).get("payloadType") == "InventoryDryFiringWeaponArgs")
    check("duplicate dry-fire payload type is the neutral D-016 type", (duplicate or {}).get("payloadType") == DRY_FIRE_DUPLICATE_PAYLOAD_TYPE)
    check(
        "neutral duplicate name does not collide case-insensitively with the canonical name",
        DRY_FIRE_DUPLICATE_PUBLIC_NAME.casefold() != DRY_FIRE_CANONICAL_PUBLIC_NAME.casefold(),
    )
    check(
        "dry-fire resolution changed no EventKind, route, publicMethod or implemented flag",
        all(
            (event or {}).get("eventKind") is None
            and (event or {}).get("route") is None
            and (event or {}).get("publicMethod") is None
            and (event or {}).get("implemented") is False
            for event in (canonical, duplicate)
        ),
    )
    check(
        "canonical and duplicate keep their own source aliases",
        (canonical or {}).get("aliases") == ["labapi:PlayerEvents.DryFiringWeapon"]
        and (duplicate or {}).get("aliases") == ["exiled:Player.DryfiringWeapon"],
    )
    check("canonical source.catalogPublicName is InventoryDryFiringWeapon", canonical_source.get("catalogPublicName") == DRY_FIRE_CANONICAL_PUBLIC_NAME)
    check(
        "duplicate source.catalogPublicName retains the raw catalog spelling InventoryDryfiringWeapon",
        duplicate_source.get("catalogPublicName") == DRY_FIRE_RETIRED_PUBLIC_NAME,
    )
    check(
        "duplicate source.publicNameSource records the Stage 3 D-016 neutral name",
        str(duplicate_source.get("publicNameSource", "")).startswith("stage3-d016-neutral-name:"),
        repr(duplicate_source.get("publicNameSource")),
    )
    canonical_contracts = canonical_source.get("sourceContracts", [])
    duplicate_contracts = duplicate_source.get("sourceContracts", [])
    check(
        "canonical evidence is the source-confirmed LabAPI PlayerEvents.DryFiringWeapon pre event",
        len(canonical_contracts) == 1
        and canonical_contracts[0].get("sdk") == "labapi"
        and canonical_contracts[0].get("name") == "DryFiringWeapon"
        and canonical_contracts[0].get("phase") == "pre"
        and canonical_contracts[0].get("status") == "FULL",
    )
    check(
        "duplicate evidence is the inferred EXILED Player.DryfiringWeapon pre event",
        len(duplicate_contracts) == 1
        and duplicate_contracts[0].get("sdk") == "exiled"
        and duplicate_contracts[0].get("name") == "DryfiringWeapon"
        and duplicate_contracts[0].get("phase") == "pre"
        and duplicate_contracts[0].get("status") == "INVENTORY",
    )
    retired_uses = [
        event["id"]
        for event in events
        if event["publicName"] == DRY_FIRE_RETIRED_PUBLIC_NAME or DRY_FIRE_RETIRED_PUBLIC_NAME in event["aliases"]
    ]
    check("retired InventoryDryfiringWeapon is not a live publicName or alias", not retired_uses, ", ".join(retired_uses))
    conflict = next(
        (
            c
            for c in contract.get("provenance", {}).get("knownSourceConflicts", [])
            if c.get("kind") == "case-insensitive-public-name-collision"
        ),
        None,
    )
    check(
        "knownSourceConflicts records the dry-fire resolution and evidence",
        conflict is not None
        and conflict.get("resolutionStatus") == "resolved-in-stage-3"
        and conflict.get("nameDecision") == "D-016"
        and conflict.get("deprecatedPublicName") == DRY_FIRE_DUPLICATE_PUBLIC_NAME
        and conflict.get("canonicalTargetId") == DRY_FIRE_CANONICAL_ID
        and conflict.get("deprecatedTargetId") == DRY_FIRE_DUPLICATE_ID
        and bool(conflict.get("evidence"))
        and bool(conflict.get("aliasPolicy")),
    )

    section("Stage 2 no-drift baseline (reference f826636f)")
    baseline_actual = baseline_hashes(events)
    for key, expected in STAGE2_BASELINE.items():
        check(f"{key} unchanged since f826636f", baseline_actual[key] == expected, f"{baseline_actual[key]} != {expected}")
    check("eventCount unchanged since f826636f", baseline_actual["eventCount"] == 682, repr(baseline_actual["eventCount"]))
    check("allocatedEventKindCount unchanged since f826636f", baseline_actual["allocatedEventKindCount"] == 78, repr(baseline_actual["allocatedEventKindCount"]))
    check("aliasCount unchanged since f826636f", baseline_actual["aliasCount"] == 806, repr(baseline_actual["aliasCount"]))
    baseline_provenance = contract.get("provenance", {}).get("stage2IdentityBaseline", {})
    for key, expected in STAGE2_BASELINE.items():
        check(
            f"provenance.stage2IdentityBaseline.{key} matches the fixed reference",
            baseline_provenance.get(key) == expected,
            f"{baseline_provenance.get(key)} != {expected}",
        )
    check(
        "provenance baseline reference commit is f826636f",
        baseline_provenance.get("referenceCommit") == "f826636f2fafcb237035905b9840e8243fa89d52",
        repr(baseline_provenance.get("referenceCommit")),
    )
    public_name_changes = baseline_provenance.get("publicNameChanges", [])
    check(
        "publicNameChanges allowlist contains exactly the approved dry-fire rename",
        public_name_changes
        == [
            {
                "targetId": DRY_FIRE_DUPLICATE_ID,
                "from": DRY_FIRE_RETIRED_PUBLIC_NAME,
                "to": DRY_FIRE_DUPLICATE_PUBLIC_NAME,
            }
        ],
        repr(public_name_changes),
    )

    # Cross-check the 83 legacy subscription methods against the live SDK sources,
    # not against EventKind names (e.g. Hurting -> BeforeDamage=5 is expected).
    subscription_methods: set[str] = set()
    for source_file in sorted((ROOT / "slforge" / "SLForge.SDK" / "Events" / "Subscriptions").glob("*.cs")):
        source_text = source_file.read_text(encoding="utf-8")
        subscription_methods.update(
            re.findall(r"public\s+IDisposable\s+([A-Za-z_][A-Za-z0-9_]*)\s*\(\s*Action<", source_text)
        )
    contract_legacy_methods = {e["publicMethod"] for e in events if e.get("publicMethod") and e["publicMethod"] != "AfterDamage"}
    check(
        "contract's 83 legacy public methods match the live SDK subscription methods exactly",
        contract_legacy_methods == subscription_methods,
        f"missing from SDK: {sorted(contract_legacy_methods - subscription_methods)}; not in contract: {sorted(subscription_methods - contract_legacy_methods)}",
    )

    # Six existing SLForge subscription methods have no SDK EventKind. They must keep
    # eventKind=null; no number may be invented for them in this increment.
    legacy_without_kind = {
        "AudioLogPlaybackStarted",
        "FirearmAdsChanged",
        "JoinedSnapshot",
        "WaitingForPlayersEntered",
        "Scp049ResurrectionCompleted",
        "Scp914ItemOutcome",
    }
    non_kind_errors: list[str] = []
    found_legacy_without_kind: set[str] = set()
    for event in events:
        if event.get("publicMethod") in legacy_without_kind or event.get("publicName") in legacy_without_kind:
            found_legacy_without_kind.add(event.get("publicMethod") or event.get("publicName"))
            if event.get("eventKind") is not None:
                non_kind_errors.append(
                    f"{event['id']}: legacy non-kind method {event.get('publicMethod')} was given EventKind {event.get('eventKind')}"
                )
    check("all six legacy non-kind SLForge routes are present", found_legacy_without_kind == legacy_without_kind, f"missing: {sorted(legacy_without_kind - found_legacy_without_kind)}")
    check("legacy routes without an SDK EventKind keep eventKind=null", not non_kind_errors, "; ".join(non_kind_errors))

    section("Implemented damage slice")
    implemented = [e for e in events if e.get("implemented")]
    check("exactly two events are implemented", len(implemented) == 2, ", ".join(e["publicName"] for e in implemented))
    check("implemented set is BeforeDamage + AfterDamage", {e["publicName"] for e in implemented} == {"BeforeDamage", "AfterDamage"})
    check("BeforeDamage is implemented", any(e["publicName"] == "BeforeDamage" and e["implemented"] for e in events))
    check("AfterDamage is implemented", any(e["publicName"] == "AfterDamage" and e["implemented"] for e in events))
    if len(before_rows) == 1:
        before = before_rows[0]
        check("BeforeDamage payloadType", before["payloadType"] == "BeforeDamageArgs", before["payloadType"])
        check("BeforeDamage cancellable", before["cancellable"] is True)
    if len(after_rows) == 1:
        after = after_rows[0]
        check("AfterDamage payloadType", after["payloadType"] == "AfterDamageArgs", after["payloadType"])
        check("AfterDamage payload is read-only (not cancellable)", after["cancellable"] is False)
        check("AfterDamage aliases include PlayerHurt and PlayerDamaged", {"PlayerHurt", "PlayerDamaged"} <= set(after["aliases"]), ", ".join(after["aliases"]))
        check("AfterDamage alias Hurt present", "Hurt" in after["aliases"])

    section("Four identity terms coverage")
    route_events = [e for e in events if e.get("route") is not None]
    kind_events = [e for e in events if e.get("eventKind") is not None]
    method_events = [e for e in events if e.get("publicMethod") is not None]
    alias_events = [e for e in events if e.get("aliases")]
    print(f"  route:       {len(route_events)} events")
    print(f"  EventKind:   {len(kind_events)} events")
    print(f"  publicMethod:{len(method_events)} events")
    print(f"  aliases:     {len(alias_events)} events")
    all_four = [e for e in events if e.get("route") is not None and e.get("eventKind") is not None and e.get("publicMethod") is not None and e.get("aliases")]
    check("all four terms are covered", bool(route_events and kind_events and method_events and alias_events))
    check("all 78 allocated events carry route + EventKind + publicMethod + aliases", len(all_four) == 78, f"{len(all_four)} complete")

    section("Provenance hashes")
    provenance = contract.get("provenance", {})
    check("catalog sha256 matches vendored research catalog", provenance.get("catalog", {}).get("sha256") == sha256_bytes(catalog_bytes))
    check("EventKind snapshot sha256 matches vendored snapshot", provenance.get("eventKind", {}).get("sha256") == sha256_bytes(eventkind_snapshot_bytes))
    check("target IDs hash matches", provenance.get("catalog", {}).get("targetIdsSha256") == sha256_lines(contract_ids))
    check("public names hash matches", provenance.get("catalog", {}).get("publicNamesSha256") == sha256_lines([e["publicName"] for e in events]))
    check("catalog targetCount provenance", provenance.get("catalog", {}).get("targetCount") == 682)
    check("eventKind count provenance", provenance.get("eventKind", {}).get("count") == 77)
    check("allocationPolicy present", isinstance(contract.get("allocationPolicy"), dict) and bool(contract.get("allocationPolicy")))
    check("nextEventKind is 79", contract.get("allocationPolicy", {}).get("nextEventKind") == 79)
    conflicts = provenance.get("knownSourceConflicts", [])
    check(
        "known source conflict is recorded with both target IDs",
        any(
            set(c.get("targetIds", [])) == {"SLF3.INVENTORY.DRY_FIRE_WEAPON.PRE", "SLF3.INVENTORY.DRYFIR_WEAPON.PRE"}
            and c.get("kind") == "case-insensitive-public-name-collision"
            for c in conflicts
        ),
    )

    section("Generated outputs are deterministic and up-to-date")
    generator = load_generator()
    outputs = generator.render_all(contract)
    targets = {
        "csharp": CSHARP_PATH,
        "rustGenerated": RUST_GENERATED_PATH,
        "rustLib": RUST_LIB_PATH,
        "golden": GOLDEN_PATH,
    }
    for key, path in targets.items():
        if not path.exists():
            check(f"generated {key} exists", False, str(path))
            continue
        actual = generator.normalize_newlines(path.read_bytes().decode("utf-8"))
        expected = generator.normalize_newlines(outputs[key])
        check(f"{path.relative_to(ROOT)} matches generator output", actual == expected, "stale; run generate_contracts.py")

    section("C#/Rust strict generated identity gate")
    csharp_text = CSHARP_PATH.read_text(encoding="utf-8") if CSHARP_PATH.exists() else ""
    rust_text = RUST_GENERATED_PATH.read_text(encoding="utf-8") if RUST_GENERATED_PATH.exists() else ""
    gate = load_identity_gate()
    gate_errors = gate.evaluate(csharp_text, rust_text, contract)
    check(
        "strict generated C# <-> Rust identity gate (682 ids, kinds, public names, ordered aliases, routes, public methods, payloads, flags, order and counts)",
        not gate_errors,
        "; ".join(gate_errors[:8]),
    )
    drift_total, drift_failures = gate.negative_drift_tests(csharp_text, rust_text, contract)
    check(
        f"negative drift test rejects all {drift_total} mutations",
        not drift_failures,
        "; ".join(drift_failures),
    )

    section("Golden snapshot")
    golden = json.loads(GOLDEN_PATH.read_text(encoding="utf-8")) if GOLDEN_PATH.exists() else {}
    check("golden event count", golden.get("eventCount") == 682)
    check("golden implemented count", golden.get("counts", {}).get("implemented") == 2)
    check("golden contract hash", golden.get("hashes", {}).get("contract") == sha256_text(CONTRACT_PATH.read_text(encoding="utf-8")))
    check("golden csharp hash", golden.get("hashes", {}).get("csharp") == sha256_text(csharp_text))
    check("golden rust hash", golden.get("hashes", {}).get("rustGenerated") == sha256_text(rust_text))
    check("golden implemented identities", {e.get("publicName") for e in golden.get("implemented", [])} == {"BeforeDamage", "AfterDamage"})

    print()
    print(f"checks: {checks}, failures: {len(failures)}, warnings: {len(warnings)}")
    if failures:
        print("RESULT: FAIL")
        for failure in failures:
            print(f"  - {failure}")
        return 1
    print("RESULT: PASS (static identity validation only; no build or runtime test was executed)")
    if warnings:
        print("Warnings (non-failing, recorded):")
        for warning in warnings:
            print(f"  - {warning}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
