"""The coverage model: elements, evidence flags and conservative statuses."""

from __future__ import annotations

import enum
from dataclasses import dataclass, field, asdict
from typing import Any

# Categories in report order. "enum" covers every extracted enum; ItemType, RoleTypeId and
# ItemCategory additionally appear as item_type / role_type rows with per-value coverage.
CATEGORIES = [
    "message",
    "command",
    "client_rpc",
    "target_rpc",
    "behaviour",
    "syncvar",
    "syncobject",
    "serializer",
    "item_type",
    "status_effect",
    "damage_handler",
    "role_type",
    "subroutine",
    "prefab",
    "scene_object",
    "room",
    "enum",
]


class Status(str, enum.Enum):
    IMPLEMENTED = "IMPLEMENTED"
    PARTIAL = "PARTIAL"
    NOT_IMPLEMENTED = "NOT_IMPLEMENTED"
    UNKNOWN = "UNKNOWN"
    CLIENT_VERIFIED = "CLIENT_VERIFIED"


@dataclass
class Evidence:
    """What the scanner could actually prove, kept apart on purpose.

    serializer   a Rust codec exists (encode/decode or a schema-driven writer)
    handler      an incoming message/command has a dispatch site
    logic        game logic exists (writes state, sends the RPC, applies the effect...)
    wire_test    an integration/wire test references the element (bytes, server, oracle)
    unit_test    a unit test references the element
    verified     the owner confirmed it in the real client (client_verified.json only)
    """

    serializer: bool = False
    handler: bool = False
    logic: bool = False
    wire_test: bool = False
    unit_test: bool = False
    verified: bool = False


@dataclass
class Ref:
    file: str
    line: int
    symbol: str = ""


@dataclass
class Element:
    key: str
    name: str
    category: str
    subsystem: str
    source: str  # where the original data comes from
    id: int | str | None = None  # message id, RPC hash, dirty bit, asset id...
    fmt: dict[str, Any] = field(default_factory=dict)
    evidence: Evidence = field(default_factory=Evidence)
    rust_refs: list[Ref] = field(default_factory=list)
    tests: list[str] = field(default_factory=list)
    limitations: list[str] = field(default_factory=list)
    notes: list[str] = field(default_factory=list)
    status: Status = Status.UNKNOWN

    def to_dict(self) -> dict:
        d = asdict(self)
        d["status"] = self.status.value
        return d


def decide_status(ev: Evidence, mapped: bool, category: str) -> tuple[Status, list[str]]:
    """The single status rule set. `mapped` means the scanner found a Rust counterpart at all.

    CLIENT_VERIFIED requires the owner record *and* at least logic evidence; it is never set
    from tests. Elements needing no game logic of their own (passive serializers, enums) count
    as IMPLEMENTED on serializer evidence alone.
    """
    limitations: list[str] = []
    if ev.verified and (ev.logic or ev.serializer):
        return Status.CLIENT_VERIFIED, limitations
    if ev.verified:
        limitations.append("client_verified record without code evidence; kept UNKNOWN")
        return Status.UNKNOWN, limitations
    if not mapped:
        return Status.NOT_IMPLEMENTED, limitations
    passive = category in ("serializer", "enum")
    if passive:
        if ev.serializer:
            return Status.IMPLEMENTED, limitations
        return Status.PARTIAL, ["mapped by name only; no codec evidence"]
    if ev.logic and (ev.serializer or ev.handler):
        return Status.IMPLEMENTED, limitations
    if ev.logic:
        limitations.append("game logic found but no codec/dispatch evidence")
        return Status.PARTIAL, limitations
    if ev.serializer or ev.handler:
        limitations.append("codec/handler exists but no game logic found")
        return Status.PARTIAL, limitations
    limitations.append("name appears in Rust sources but no codec, handler or logic matched")
    return Status.UNKNOWN, limitations


def counts(elements: list[Element]) -> dict:
    by_category: dict[str, dict[str, int]] = {}
    totals: dict[str, int] = {s.value: 0 for s in Status}
    for e in elements:
        row = by_category.setdefault(e.category, {s.value: 0 for s in Status})
        row[e.status.value] += 1
        totals[e.status.value] += 1
    return {"total": len(elements), "by_status": totals, "by_category": by_category}