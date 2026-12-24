#!/usr/bin/env python3
"""Strict generated C# <-> Rust event-identity gate.

This module is intentionally static. It parses every EventKind variant and every
EventDescriptor emitted into the generated C# and Rust files and compares, field
by field and in order:

  id, publicName, aliases (including alias order), route, EventKind, publicMethod,
  domain, phase, cancellable, payloadType, implemented

It also checks the enum maps, declared/parsed counts and each generated view
against events.v3.json. The validator consumes evaluate(); the negative-drift
self-test mutates generated inputs in memory and proves each mutation is
rejected. No build, compiler or runtime is involved.

CLI (optional):
  python tools/slforge-nextgen/contract_identity_gate.py [--self-test]
"""

from __future__ import annotations

import json
import re
import sys
from pathlib import Path

sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parents[2]
CONTRACT_PATH = ROOT / "slforge" / "nextgen" / "contracts" / "events.v3.json"
CSHARP_PATH = ROOT / "slforge" / "nextgen" / "SLForge.NextGen.Contracts" / "Generated" / "GeneratedEventContracts.g.cs"
RUST_GENERATED_PATH = ROOT / "crates" / "slforge-nextgen-contracts" / "src" / "generated.rs"

FIELDS = (
    "id",
    "publicName",
    "aliases",
    "route",
    "eventKind",
    "publicMethod",
    "domain",
    "phase",
    "cancellable",
    "payloadType",
    "implemented",
)

DRY_FIRE_CANONICAL_ID = "SLF3.INVENTORY.DRY_FIRE_WEAPON.PRE"
DRY_FIRE_DUPLICATE_ID = "SLF3.INVENTORY.DRYFIR_WEAPON.PRE"
DRY_FIRE_CANONICAL_PUBLIC_NAME = "InventoryDryFiringWeapon"
DRY_FIRE_DUPLICATE_PUBLIC_NAME = "InventoryDryFireWeapon"
DRY_FIRE_RETIRED_PUBLIC_NAME = "InventoryDryfiringWeapon"
STAGE3_NAME_PROVENANCE_PREFIX = "stage3-d016-neutral-name:"

_QUOTED = r'"(?:[^"\\]|\\.)*"'
_CS_DESCRIPTOR_RE = re.compile(
    r"^        new\("
    rf"(?P<id>{_QUOTED}), "
    rf"(?P<publicName>{_QUOTED}), "
    r"(?P<aliases>(?:new string\[\] \{.*?\}|Array\.Empty<string>\(\))), "
    rf"(?P<route>null|{_QUOTED}), "
    r"(?P<eventKind>null|EventKind\.[A-Za-z_][A-Za-z0-9_]*), "
    rf"(?P<publicMethod>null|{_QUOTED}), "
    rf"(?P<domain>{_QUOTED}), "
    rf"(?P<phase>{_QUOTED}), "
    r"(?P<cancellable>true|false), "
    rf"(?P<payloadType>{_QUOTED}), "
    r"(?P<implemented>true|false)\),$"
)
# Match one complete Rust descriptor, regardless of rustfmt line wrapping.
# Only whitespace and Rust's optional trailing commas may vary; fields and
# their order remain exact, and quoted literals are never whitespace-normalized.
_RS_DESCRIPTOR_RE = re.compile(
    r"\s*EventDescriptor \{\s*"
    rf"id: (?P<id>{_QUOTED}),\s*"
    rf"public_name: (?P<publicName>{_QUOTED}),\s*"
    rf"aliases: &\[\s*(?P<aliases>(?:{_QUOTED}(?:\s*,\s*{_QUOTED})*\s*,?)?)\s*\],\s*"
    rf"route: (?P<route>None|Some\({_QUOTED}\)),\s*"
    r"event_kind: (?P<eventKind>None|Some\(EventKind::[A-Za-z_][A-Za-z0-9_]*\)),\s*"
    rf"public_method: (?P<publicMethod>None|Some\({_QUOTED}\)),\s*"
    rf"domain: (?P<domain>{_QUOTED}),\s*"
    rf"phase: (?P<phase>{_QUOTED}),\s*"
    r"cancellable: (?P<cancellable>true|false),\s*"
    rf"payload_type: (?P<payloadType>{_QUOTED}),\s*"
    r"implemented: (?P<implemented>true|false)\s*,?\s*\},"
)
_CS_ENUM_VARIANT_RE = re.compile(r"^\s*([A-Za-z_][A-Za-z0-9_]*)\s*=\s*(\d+),\s*$")
_CS_COUNT_RE = re.compile(r"^    public const int Count = (\d+);$", re.MULTILINE)
_RS_COUNT_RE = re.compile(r"^pub const EVENT_COUNT: usize = (\d+);$", re.MULTILINE)


class GateError(ValueError):
    """The generated text could not be parsed strictly."""


def _decode_cs_string(literal: str) -> str:
    body = literal[1:-1]
    out: list[str] = []
    i = 0
    simple = {"\\": "\\", '"': '"', "n": "\n", "r": "\r", "t": "\t"}
    while i < len(body):
        ch = body[i]
        if ch != "\\":
            out.append(ch)
            i += 1
            continue
        if i + 1 >= len(body):
            raise GateError(f"truncated escape in C# literal {literal!r}")
        esc = body[i + 1]
        if esc in simple:
            out.append(simple[esc])
            i += 2
        elif esc in ("u", "U"):
            width = 4 if esc == "u" else 8
            digits = body[i + 2 : i + 2 + width]
            if len(digits) != width or not re.fullmatch(r"[0-9A-Fa-f]+", digits):
                raise GateError(f"bad unicode escape in C# literal {literal!r}")
            out.append(chr(int(digits, 16)))
            i += 2 + width
        else:
            raise GateError(f"unsupported escape \\{esc} in C# literal {literal!r}")
    return "".join(out)


def _decode_rust_string(literal: str) -> str:
    body = literal[1:-1]
    out: list[str] = []
    i = 0
    simple = {"\\": "\\", '"': '"', "n": "\n", "r": "\r", "t": "\t", "'": "'"}
    while i < len(body):
        ch = body[i]
        if ch != "\\":
            out.append(ch)
            i += 1
            continue
        if i + 1 >= len(body):
            raise GateError(f"truncated escape in Rust literal {literal!r}")
        esc = body[i + 1]
        if esc in simple:
            out.append(simple[esc])
            i += 2
        elif esc == "u":
            match = re.match(r"\{([0-9A-Fa-f]+)\}", body[i + 2 :])
            if not match:
                raise GateError(f"bad unicode escape in Rust literal {literal!r}")
            out.append(chr(int(match.group(1), 16)))
            i += 2 + match.end()
        else:
            raise GateError(f"unsupported escape \\{esc} in Rust literal {literal!r}")
    return "".join(out)


def _parse_string_list(inner: str, decode) -> list[str]:
    text = inner.strip()
    if not text:
        return []
    values: list[str] = []
    pos = 0
    while pos < len(text):
        match = re.match(_QUOTED, text[pos:])
        if not match:
            raise GateError(f"expected quoted string in list at {text[pos:]!r}")
        values.append(decode(match.group(0)))
        pos += match.end()
        if pos == len(text):
            break
        if text[pos] != ",":
            raise GateError(f"expected ',' in list at {text[pos:]!r}")
        pos += 1
        while pos < len(text) and text[pos] in " \t":
            pos += 1
        if pos == len(text):
            raise GateError("trailing comma in list")
    return values


def _parse_enum(lines: list[str], label: str) -> list[tuple[str, int]]:
    variants: list[tuple[str, int]] = []
    for line_no, line in enumerate(lines, 1):
        if not line.strip():
            continue
        if line.strip().startswith("//"):
            continue
        match = _CS_ENUM_VARIANT_RE.match(line)
        if not match:
            raise GateError(f"{label}: unexpected enum line {line_no}: {line!r}")
        variants.append((match.group(1), int(match.group(2))))
    if not variants:
        raise GateError(f"{label}: no enum variants parsed")
    names = [name for name, _ in variants]
    if len(set(names)) != len(names):
        raise GateError(f"{label}: duplicate enum variant names")
    return variants


def _enum_lines(text: str, start: str, end: str, label: str) -> list[str]:
    start_at = text.find(start)
    if start_at < 0:
        raise GateError(f"{label}: enum start not found")
    brace_at = text.find("{", start_at)
    if brace_at < 0:
        raise GateError(f"{label}: enum opening brace not found")
    if text[start_at + len(start) : brace_at].strip():
        raise GateError(f"{label}: unexpected tokens before enum opening brace")
    line_start = text.find("\n", brace_at)
    if line_start < 0:
        raise GateError(f"{label}: malformed enum start")
    end_at = text.find("\n" + end, line_start)
    if end_at < 0:
        raise GateError(f"{label}: enum end not found")
    return text[line_start + 1 : end_at].splitlines()


def _block_lines(text: str, start_marker: str, end_line: str, label: str) -> list[str]:
    start_at = text.find(start_marker)
    if start_at < 0:
        raise GateError(f"{label}: descriptor block start not found")
    lines = text[start_at + len(start_marker) :].splitlines()
    block: list[str] = []
    for line in lines:
        if line == end_line:
            return block
        block.append(line)
    raise GateError(f"{label}: descriptor block end not found")


def _cs_aliases(expr: str) -> list[str]:
    if expr == "Array.Empty<string>()":
        return []
    if not (expr.startswith("new string[] {") and expr.endswith("}")):
        raise GateError(f"C# aliases: unexpected expression {expr!r}")
    return _parse_string_list(expr[len("new string[] {") : -1], _decode_cs_string)


def _rs_aliases(inner: str) -> list[str]:
    # The complete alias expression is validated by _RS_DESCRIPTOR_RE.
    return [_decode_rust_string(literal) for literal in re.findall(_QUOTED, inner)]


def _rs_descriptor_matches(text: str) -> list[re.Match[str]]:
    marker = "pub static EVENTS: [EventDescriptor; EVENT_COUNT] = [\n"
    start = text.find(marker)
    if start < 0:
        raise GateError("Rust descriptors: descriptor block start not found")
    pos = start + len(marker)
    end = text.find("\n];", pos)
    if end < 0:
        raise GateError("Rust descriptors: descriptor block end not found")
    matches: list[re.Match[str]] = []
    while pos < end:
        match = _RS_DESCRIPTOR_RE.match(text, pos, end)
        if match is None:
            if not text[pos:end].strip():
                break
            raise GateError(f"Rust descriptors: unparseable text at descriptor {len(matches) + 1}: {text[pos:pos + 120]!r}")
        matches.append(match)
        pos = match.end()
    return matches


def _cs_model(text: str) -> dict:
    enum_lines = _enum_lines(text, "public enum EventKind", "}", "C# EventKind")
    kinds = _parse_enum(enum_lines, "C# EventKind")
    count_matches = _CS_COUNT_RE.findall(text)
    if len(count_matches) != 1:
        raise GateError(f"C# declared Count not found exactly once (found {len(count_matches)})")

    block = _block_lines(
        text,
        "public static IReadOnlyList<EventDescriptor> All { get; } = Array.AsReadOnly(new EventDescriptor[]\n    {\n",
        "    });",
        "C# descriptors",
    )
    events: list[dict] = []
    for line_no, line in enumerate(block, 1):
        if not line.strip():
            raise GateError(f"C# descriptors: blank line {line_no} inside descriptor block")
        match = _CS_DESCRIPTOR_RE.match(line)
        if not match:
            raise GateError(f"C# descriptors: unparseable line {line_no}: {line!r}")
        kinds_expr = match.group("eventKind")
        events.append(
            {
                "id": _decode_cs_string(match.group("id")),
                "publicName": _decode_cs_string(match.group("publicName")),
                "aliases": _cs_aliases(match.group("aliases")),
                "route": None if match.group("route") == "null" else _decode_cs_string(match.group("route")),
                "eventKind": None
                if kinds_expr == "null"
                else kinds_expr.split(".", 1)[1],
                "publicMethod": None
                if match.group("publicMethod") == "null"
                else _decode_cs_string(match.group("publicMethod")),
                "domain": _decode_cs_string(match.group("domain")),
                "phase": _decode_cs_string(match.group("phase")),
                "cancellable": match.group("cancellable") == "true",
                "payloadType": _decode_cs_string(match.group("payloadType")),
                "implemented": match.group("implemented") == "true",
            }
        )
    return {"kinds": kinds, "events": events, "declaredCount": int(count_matches[0])}


def _rs_model(text: str) -> dict:
    enum_lines = _enum_lines(text, "pub enum EventKind", "}", "Rust EventKind")
    kinds = _parse_enum(enum_lines, "Rust EventKind")
    count_matches = _RS_COUNT_RE.findall(text)
    if len(count_matches) != 1:
        raise GateError(f"Rust EVENT_COUNT not found exactly once (found {len(count_matches)})")

    events: list[dict] = []
    for match in _rs_descriptor_matches(text):
        kind_expr = match.group("eventKind")
        route_expr = match.group("route")
        method_expr = match.group("publicMethod")
        events.append(
            {
                "id": _decode_rust_string(match.group("id")),
                "publicName": _decode_rust_string(match.group("publicName")),
                "aliases": _rs_aliases(match.group("aliases")),
                "route": None
                if route_expr == "None"
                else _decode_rust_string(route_expr[len("Some(") : -1]),
                "eventKind": None
                if kind_expr == "None"
                else kind_expr[len("Some(EventKind::") : -1],
                "publicMethod": None
                if method_expr == "None"
                else _decode_rust_string(method_expr[len("Some(") : -1]),
                "domain": _decode_rust_string(match.group("domain")),
                "phase": _decode_rust_string(match.group("phase")),
                "cancellable": match.group("cancellable") == "true",
                "payloadType": _decode_rust_string(match.group("payloadType")),
                "implemented": match.group("implemented") == "true",
            }
        )
    return {"kinds": kinds, "events": events, "declaredCount": int(count_matches[0])}


def _expected_events(contract: dict) -> tuple[list[dict], dict[str, int]]:
    events = contract.get("events", [])
    kinds = {
        event["publicName"]: event["eventKind"]
        for event in events
        if event.get("eventKind") is not None
    }
    kind_names = {value: name for name, value in kinds.items()}
    expected: list[dict] = []
    for event in events:
        expected.append(
            {
                "id": event["id"],
                "publicName": event["publicName"],
                "aliases": list(event["aliases"]),
                "route": event["route"],
                "eventKind": None
                if event.get("eventKind") is None
                else kind_names.get(event["eventKind"]),
                "publicMethod": event["publicMethod"],
                "domain": event["domain"],
                "phase": event["phase"],
                "cancellable": bool(event["cancellable"]),
                "payloadType": event["payloadType"],
                "implemented": bool(event["implemented"]),
            }
        )
    return expected, kinds


def _dry_fire_provenance_errors(contract: dict) -> list[str]:
    """Check the approved public-name rename and its raw-catalog provenance.

    The generated descriptors already carry the resolved public name through the
    C#/Rust field comparison. This adds the contract-only provenance that must
    travel with that name so the collision can never be silently re-created.
    """
    events = contract.get("events", [])
    by_id = {event.get("id"): event for event in events}
    errors: list[str] = []
    for target_id in (DRY_FIRE_CANONICAL_ID, DRY_FIRE_DUPLICATE_ID):
        if len([event for event in events if event.get("id") == target_id]) != 1:
            errors.append(f"dry-fire target {target_id} must exist exactly once")
    canonical = by_id.get(DRY_FIRE_CANONICAL_ID)
    duplicate = by_id.get(DRY_FIRE_DUPLICATE_ID)
    if canonical is not None:
        if canonical.get("publicName") != DRY_FIRE_CANONICAL_PUBLIC_NAME:
            errors.append(f"canonical dry-fire publicName is {canonical.get('publicName')!r}")
        if canonical.get("source", {}).get("catalogPublicName") != DRY_FIRE_CANONICAL_PUBLIC_NAME:
            errors.append("canonical dry-fire source.catalogPublicName changed")
    if duplicate is not None:
        if duplicate.get("publicName") != DRY_FIRE_DUPLICATE_PUBLIC_NAME:
            errors.append(f"duplicate dry-fire publicName is {duplicate.get('publicName')!r}")
        if duplicate.get("source", {}).get("catalogPublicName") != DRY_FIRE_RETIRED_PUBLIC_NAME:
            errors.append(
                "duplicate dry-fire source.catalogPublicName must retain the raw catalog spelling "
                f"{DRY_FIRE_RETIRED_PUBLIC_NAME!r}"
            )
        if not str(duplicate.get("source", {}).get("publicNameSource", "")).startswith(STAGE3_NAME_PROVENANCE_PREFIX):
            errors.append("duplicate dry-fire source.publicNameSource does not record the Stage 3 D-016 neutral name")
    if duplicate is not None:
        for event in events:
            if event.get("id") == DRY_FIRE_DUPLICATE_ID:
                continue
            if event.get("publicName") == DRY_FIRE_RETIRED_PUBLIC_NAME:
                errors.append(f"retired dry-fire publicName is still live on {event.get('id')}")
            if DRY_FIRE_RETIRED_PUBLIC_NAME in event.get("aliases", []):
                errors.append(f"retired dry-fire publicName is still an alias on {event.get('id')}")
    return errors


def evaluate(csharp_text: str, rust_text: str, contract: dict) -> list[str]:
    """Return every strict parity error; empty means all parsed fields agree."""
    try:
        csharp = _cs_model(csharp_text)
        rust = _rs_model(rust_text)
    except GateError as error:
        return [f"parse: {error}"]

    errors: list[str] = _dry_fire_provenance_errors(contract)
    expected, expected_kinds = _expected_events(contract)
    declared_total = contract.get("eventCount")

    def expect(condition: bool, message: str) -> None:
        if not condition:
            errors.append(message)

    expected_kind_values = sorted(expected_kinds.values())
    expect(
        len(csharp["kinds"]) == len(expected_kind_values),
        f"C# enum count is {len(csharp['kinds'])}, expected {len(expected_kind_values)}",
    )
    expect(
        len(rust["kinds"]) == len(expected_kind_values),
        f"Rust enum count is {len(rust['kinds'])}, expected {len(expected_kind_values)}",
    )
    expect(
        sorted(value for _, value in csharp["kinds"]) == expected_kind_values,
        f"C# EventKind values are not exactly {expected_kind_values[0]}..{expected_kind_values[-1]}",
    )
    expect(
        sorted(value for _, value in rust["kinds"]) == expected_kind_values,
        f"Rust EventKind values are not exactly {expected_kind_values[0]}..{expected_kind_values[-1]}",
    )
    expect(
        dict(csharp["kinds"]) == dict(rust["kinds"]),
        "C# and Rust EventKind maps differ",
    )
    expect(
        dict(csharp["kinds"]) == expected_kinds,
        "C# EventKind map differs from the contract allocation",
    )
    expect(
        dict(rust["kinds"]) == expected_kinds,
        "Rust EventKind map differs from the contract allocation",
    )

    expect(
        len(csharp["events"]) == len(expected),
        f"C# descriptor count is {len(csharp['events'])}, expected {len(expected)}",
    )
    expect(
        len(rust["events"]) == len(expected),
        f"Rust descriptor count is {len(rust['events'])}, expected {len(expected)}",
    )
    expect(
        len(csharp["events"]) == len(rust["events"]),
        f"C# descriptor count {len(csharp['events'])} != Rust descriptor count {len(rust['events'])}",
    )
    expect(csharp["declaredCount"] == len(csharp["events"]), "C# declared Count != parsed descriptor count")
    expect(rust["declaredCount"] == len(rust["events"]), "Rust EVENT_COUNT != parsed descriptor count")
    expect(csharp["declaredCount"] == declared_total, f"C# declared Count != contract eventCount {declared_total}")
    expect(rust["declaredCount"] == declared_total, f"Rust EVENT_COUNT != contract eventCount {declared_total}")

    for label, model in (("C#", csharp), ("Rust", rust)):
        expect(
            len(model["events"]) == len(expected),
            f"{label} event order cannot be fully compared: count mismatch",
        )

    limit = min(len(csharp["events"]), len(rust["events"]), len(expected))
    for index in range(limit):
        cs_event = csharp["events"][index]
        rs_event = rust["events"][index]
        expected_event = expected[index]
        for field in FIELDS:
            cs_value = cs_event[field]
            rs_value = rs_event[field]
            expected_value = expected_event[field]
            if cs_value != rs_value:
                errors.append(
                    f"[{index}] {cs_event['id']} {field}: C# {cs_value!r} != Rust {rs_value!r}"
                )
            if cs_value != expected_value:
                errors.append(
                    f"[{index}] {cs_event['id']} {field}: C# {cs_value!r} != contract {expected_value!r}"
                )
            if rs_value != expected_value:
                errors.append(
                    f"[{index}] {rs_event['id']} {field}: Rust {rs_value!r} != contract {expected_value!r}"
                )

    if len(csharp["events"]) != len(rust["events"]):
        errors.append(
            f"C#/{len(csharp['events'])} and Rust/{len(rust['events'])} descriptor lists are not order-identical"
        )
    return errors


def _event_line_index(lines: list[str], event_id: str) -> int:
    needle = f'new("{event_id}"'
    matches = [index for index, line in enumerate(lines) if needle in line]
    if len(matches) != 1:
        raise GateError(f"expected one generated line for {event_id}, found {len(matches)}")
    return matches[0]


def _event_line(text: str, event_id: str) -> tuple[list[str], int, str]:
    lines = text.splitlines(keepends=True)
    index = _event_line_index(lines, event_id)
    return lines, index, lines[index]


def _swap_aliases_cs(line: str) -> str:
    match = re.search(r"new string\[\] \{(.*?)\}", line)
    if not match:
        raise GateError("C# alias-array expression not found")
    inner = match.group(1)
    items = re.findall(_QUOTED, inner)
    if len(items) < 2:
        raise GateError("C# alias array needs two aliases for the order-drift test")
    first_at = inner.index(items[0])
    second_at = inner.index(items[1])
    swapped = inner[:first_at] + items[1] + inner[first_at + len(items[0]) : second_at] + items[0] + inner[second_at + len(items[1]) :]
    return line[: match.start(1)] + swapped + line[match.end(1) :]


def _replace_line_at(text: str, index: int, line: str) -> str:
    lines = text.splitlines(keepends=True)
    lines[index] = line
    return "".join(lines)


def _rust_event_span(text: str, event_id: str) -> tuple[int, int]:
    matches = [match for match in _rs_descriptor_matches(text)
               if _decode_rust_string(match.group("id")) == event_id]
    if len(matches) != 1:
        raise GateError(f"expected one Rust descriptor for {event_id}, found {len(matches)}")
    return matches[0].span()


def _swap_rust_descriptors(text: str, event_a: str, event_b: str) -> str:
    a, b = sorted((_rust_event_span(text, event_a), _rust_event_span(text, event_b)))
    return text[:a[0]] + text[b[0]:b[1]] + text[a[1]:b[0]] + text[a[0]:a[1]] + text[b[1]:]


def negative_drift_tests(csharp_text: str, rust_text: str, contract: dict) -> tuple[int, list[str]]:
    """Mutate one identity property at a time and require the gate to reject it.

    Returns (number_of_mutations, failure_messages). A failure message means the
    mutated input was not rejected, which is a validator defect.
    """
    failures: list[str] = []
    total = 0

    def mutate_cs(event_id: str, transform) -> str:
        lines, index, line = _event_line(csharp_text, event_id)
        changed = transform(line)
        if changed == line:
            raise GateError(f"C# mutation for {event_id} did not change the line")
        return _replace_line_at(csharp_text, index, changed)

    def mutate_rs(event_id: str, transform) -> str:
        start, end = _rust_event_span(rust_text, event_id)
        descriptor = rust_text[start:end]
        changed = transform(descriptor)
        if changed == descriptor:
            raise GateError(f"Rust mutation for {event_id} did not change the descriptor")
        return rust_text[:start] + changed + rust_text[end:]

    mutations: list[tuple[str, str, str]] = []

    # 1. Field drift on the C# side.
    mutations.append(
        (
            "C# public-name drift",
            mutate_cs("SLF3.INVENTORY.DROP_ITEM.POST", lambda line: line.replace('"ItemDropped"', '"ItemDroppedDrift"', 1)),
            rust_text,
        )
    )
    # 2. Field drift on the Rust side.
    mutations.append(
        (
            "Rust public-name drift",
            csharp_text,
            mutate_rs("SLF3.INVENTORY.DRY_FIRE.POST", lambda line: line.replace('public_name: "DryFired"', 'public_name: "DryFiredDrift"', 1)),
        )
    )
    # 3. Alias order drift only.
    mutations.append(
        (
            "C# alias-order drift",
            mutate_cs("SLF3.INVENTORY.DROP_ITEM.POST", _swap_aliases_cs),
            rust_text,
        )
    )
    # 4. Descriptor order drift only.
    mutations.append(
        (
            "Rust descriptor-order drift",
            csharp_text,
            _swap_rust_descriptors(rust_text, "SLF3.INVENTORY.DROP_ITEM.POST", "SLF3.INVENTORY.DROP_ITEM.PRE"),
        )
    )
    # 5. EventKind drift.
    mutations.append(
        (
            "C# EventKind drift",
            mutate_cs(
                "SLF3.INVENTORY.DRY_FIRE.POST",
                lambda line: line.replace("EventKind.DryFired", "EventKind.MicroHidExploded", 1),
            ),
            rust_text,
        )
    )
    # 6. Route drift.
    mutations.append(
        (
            "Rust route drift",
            csharp_text,
            mutate_rs(
                "SLF3.INVENTORY.DOWN_HID_MICRO_WIND.POST",
                lambda line: line.replace('route: Some("MicroHidWindDown")', "route: None", 1),
            ),
        )
    )
    # 7. Public-method drift.
    mutations.append(
        (
            "C# public-method drift",
            mutate_cs(
                "SLF3.INVENTORY.DRY_FIRE.POST",
                lambda line: line.replace('"DryFired", "inventory", "post", false', '"DryFiredDrift", "inventory", "post", false', 1),
            ),
            rust_text,
        )
    )
    # 8. Rust declared event count drift.
    mutations.append(
        (
            "Rust EVENT_COUNT drift",
            csharp_text,
            rust_text.replace("pub const EVENT_COUNT: usize = 682;", "pub const EVENT_COUNT: usize = 681;", 1),
        )
    )
    # 9. C# declared event count drift.
    mutations.append(
        (
            "C# declared Count drift",
            csharp_text.replace("public const int Count = 682;", "public const int Count = 681;", 1),
            rust_text,
        )
    )
    # 10. A whole descriptor missing.
    mutations.append(
        (
            "C# descriptor-count drift (last descriptor removed)",
            _drop_last_cs_descriptor(csharp_text),
            rust_text,
        )
    )
    # 11. A single EventKind numeric value drift.
    mutations.append(
        (
            "Rust EventKind numeric drift",
            csharp_text,
            rust_text.replace("    AfterDamage = 78,", "    AfterDamage = 79,", 1),
        )
    )
    # 12. Contract-side drift while both generated views stay unchanged.
    contract_drift = json.loads(json.dumps(contract))
    for event in contract_drift.get("events", []):
        if event["id"] == "SLF3.INVENTORY.DRY_FIRE.POST":
            event["publicName"] = "DryFiredContractDrift"
            break
    mutations.append(("contract public-name drift", csharp_text, rust_text, contract_drift))
    # 13. Contract-only provenance drift for the approved rename.
    contract_provenance_drift = json.loads(json.dumps(contract))
    for event in contract_provenance_drift.get("events", []):
        if event["id"] == DRY_FIRE_DUPLICATE_ID:
            event["source"]["catalogPublicName"] = "InventoryDryfiringWeaponDrift"
            break
    mutations.append(
        ("contract source.catalogPublicName drift", csharp_text, rust_text, contract_provenance_drift)
    )
    # 14. C# drift back to the prior source-qualified neutral-collision name.
    mutations.append(
        (
            "C# duplicate D-016 neutral-name drift",
            mutate_cs(
                DRY_FIRE_DUPLICATE_ID,
                lambda line: line.replace('"InventoryDryFireWeapon"', '"ExiledInventoryDryFiringWeapon"', 1),
            ),
            rust_text,
        )
    )
    # 15. Rust drift back to the prior source-qualified neutral-collision name.
    mutations.append(
        (
            "Rust duplicate D-016 neutral-name drift",
            csharp_text,
            mutate_rs(
                DRY_FIRE_DUPLICATE_ID,
                lambda line: line.replace('public_name: "InventoryDryFireWeapon"', 'public_name: "ExiledInventoryDryFiringWeapon"', 1),
            ),
        )
    )
    # 16. Contract provenance drift back to the prior Stage 2 prefix.
    contract_provenance_prefix_drift = json.loads(json.dumps(contract))
    for event in contract_provenance_prefix_drift.get("events", []):
        if event["id"] == DRY_FIRE_DUPLICATE_ID:
            event["source"]["publicNameSource"] = "stage2-dryfire-resolution: drift"
            break
    mutations.append(
        (
            "contract duplicate publicNameSource prefix drift",
            csharp_text,
            rust_text,
            contract_provenance_prefix_drift,
        )
    )

    for item in mutations:
        total += 1
        name = item[0]
        if len(item) == 3:
            mutated_cs, mutated_rs, mutated_contract = item[1], item[2], contract
        else:
            mutated_cs, mutated_rs, mutated_contract = item[1], item[2], item[3]
        if mutated_cs == csharp_text and mutated_rs == rust_text and mutated_contract is contract:
            failures.append(f"{name}: mutation was a no-op")
            continue
        if not evaluate(mutated_cs, mutated_rs, mutated_contract):
            failures.append(f"{name}: gate accepted drifting input")

    return total, failures


def _drop_last_cs_descriptor(text: str) -> str:
    lines = text.splitlines(keepends=True)
    start = None
    for index, line in enumerate(lines):
        if "Array.AsReadOnly(new EventDescriptor[]" in line:
            start = index
            break
    if start is None:
        raise GateError("C# descriptor block start not found for count-drift test")
    last_descriptor = None
    for index in range(start + 1, len(lines)):
        if lines[index].startswith("        new("):
            last_descriptor = index
    if last_descriptor is None:
        raise GateError("no C# descriptor found for count-drift test")
    lines.pop(last_descriptor)
    return "".join(lines)


def main(argv: list[str] | None = None) -> int:
    args = sys.argv[1:] if argv is None else argv
    contract = json.loads(CONTRACT_PATH.read_text(encoding="utf-8"))
    csharp_text = CSHARP_PATH.read_text(encoding="utf-8")
    rust_text = RUST_GENERATED_PATH.read_text(encoding="utf-8")
    errors = evaluate(csharp_text, rust_text, contract)
    if errors:
        print(f"strict generated identity: FAIL ({len(errors)} errors)")
        for error in errors[:20]:
            print(f"  - {error}")
        return 1
    print("strict generated identity: PASS")
    if "--self-test" in args:
        total, failures = negative_drift_tests(csharp_text, rust_text, contract)
        if failures:
            print(f"negative drift self-test: FAIL ({len(failures)}/{total} not rejected)")
            for failure in failures:
                print(f"  - {failure}")
            return 1
        print(f"negative drift self-test: PASS ({total}/{total} mutations rejected)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
