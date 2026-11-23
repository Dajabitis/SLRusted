"""Loading and normalizing two exports for comparison."""

from __future__ import annotations

import json
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any


@dataclass
class Export:
    label: str
    root: Path
    schema: dict | None = None
    identities: dict | None = None
    items: dict | None = None
    roles: list | None = None
    mapgen: dict | None = None
    colliders: dict | None = None
    manifest: dict | None = None
    warnings: list[str] = field(default_factory=list)
    missing: list[str] = field(default_factory=list)

    @property
    def game_version(self) -> str:
        return str((self.schema or {}).get("game_version", "?"))


def _load(path: Path, warnings: list[str]) -> Any | None:
    if not path.is_file():
        return None
    try:
        return json.loads(path.read_text(encoding="utf-8-sig"))
    except (json.JSONDecodeError, UnicodeDecodeError, OSError) as e:
        warnings.append(f"{path}: unreadable ({e.__class__.__name__}: {str(e)[:160]})")
        return None


def load_export(root: Path, label: str) -> Export:
    e = Export(label=label, root=root)
    e.schema = _load(root / "schema" / "schema.json", e.warnings)
    if e.schema is None:
        e.missing.append("schema/schema.json")
    elif isinstance(e.schema, dict):
        e.schema.pop("central_master_key_pem", None)  # never carry the key into a report
    else:
        e.warnings.append("schema.json: unexpected shape")
        e.schema = None
        e.missing.append("schema/schema.json")
    for attr, name, expect in (
        ("identities", "world/identities.json", dict),
        ("items", "world/items.json", dict),
        ("roles", "world/roles.json", list),
        ("mapgen", "world/mapgen.json", dict),
        ("colliders", "world/colliders.json", dict),
        ("manifest", "world/world_manifest.json", dict),
    ):
        v = _load(root / name, e.warnings)
        if v is None:
            e.missing.append(name)
        elif not isinstance(v, expect):
            e.warnings.append(f"{name}: unexpected shape")
            e.missing.append(name)
        else:
            setattr(e, attr, v)
    return e


def behaviours_by_name(schema: dict) -> dict[str, dict]:
    return {b["name"]: b for b in schema.get("behaviours", []) if isinstance(b, dict) and "name" in b}


def hierarchy(schema: dict, name: str) -> list[dict]:
    by_name = behaviours_by_name(schema)
    chain: list[dict] = []
    current = by_name.get(name)
    seen: set[str] = set()
    while current is not None and current.get("name") != "Mirror.NetworkBehaviour":
        n = current["name"]
        if n in seen:
            break
        seen.add(n)
        chain.append(current)
        current = by_name.get(current.get("base") or "")
    chain.reverse()
    return chain


def room_key_index(mapgen: dict) -> dict[str, tuple[str, dict]]:
    """Rooms keyed by prefab name (path-id keys are extraction-run specific)."""
    out: dict[str, tuple[str, dict]] = {}
    for key, room in (mapgen.get("rooms") or {}).items():
        if isinstance(room, dict):
            name = room.get("prefab") or key
            out[name] = (key, room)
    return out


def identities_by_asset(identities: dict, section: str) -> dict[int, dict]:
    out = {}
    for obj in identities.get(section, []) or []:
        aid = obj.get("asset_id")
        if isinstance(aid, int):
            out.setdefault(aid, obj)
    return out