"""Loading the locally extracted data. Missing or corrupt files degrade to warnings.

Nothing here writes to the data directories; the audit is strictly read-only.
"""

from __future__ import annotations

import json
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any


@dataclass
class Data:
    schema: dict | None = None
    identities: dict | None = None
    items: dict | None = None
    roles: list | None = None
    mapgen: dict | None = None
    colliders: dict | None = None
    manifest: dict | None = None
    elevators: dict | None = None
    warnings: list[str] = field(default_factory=list)
    loaded: list[str] = field(default_factory=list)
    missing: list[str] = field(default_factory=list)

    @property
    def game_version(self) -> str:
        if self.schema:
            return str(self.schema.get("game_version", "?"))
        return "?"


def _load_json(path: Path, warnings: list[str]) -> Any | None:
    if not path.is_file():
        return None
    try:
        text = path.read_text(encoding="utf-8-sig")
        return json.loads(text)
    except (json.JSONDecodeError, UnicodeDecodeError, OSError) as e:
        warnings.append(f"{path}: unreadable ({e.__class__.__name__}: {str(e)[:160]})")
        return None


def load(data_dir: Path) -> Data:
    """data_dir is the local `data/` root (schema/schema.json, world/*.json)."""
    d = Data()
    schema_path = data_dir / "schema" / "schema.json"
    d.schema = _load_json(schema_path, d.warnings)
    if d.schema is None:
        d.missing.append("schema/schema.json")
        d.warnings.append(
            "schema/schema.json missing: message/RPC/enum coverage cannot be computed. "
            "Generate it with tools/schema-extract (see README.md)."
        )
    elif not isinstance(d.schema, dict):
        d.warnings.append("schema/schema.json: unexpected top-level shape; ignored")
        d.schema = None
        d.missing.append("schema/schema.json")
    else:
        d.loaded.append("schema/schema.json")
        if "central_master_key_pem" in d.schema:
            # Never carry the key into any report.
            d.schema = dict(d.schema)
            d.schema.pop("central_master_key_pem")

    world = data_dir / "world"
    for attr, name, expect in (
        ("identities", "identities.json", dict),
        ("items", "items.json", dict),
        ("roles", "roles.json", list),
        ("mapgen", "mapgen.json", dict),
        ("colliders", "colliders.json", dict),
        ("manifest", "world_manifest.json", dict),
        ("elevators", "elevators.json", dict),
    ):
        value = _load_json(world / name, d.warnings)
        if value is None:
            d.missing.append(f"world/{name}")
            continue
        if not isinstance(value, expect):
            d.warnings.append(f"world/{name}: unexpected top-level shape; ignored")
            d.missing.append(f"world/{name}")
            continue
        setattr(d, attr, value)
        d.loaded.append(f"world/{name}")
    return d


def behaviours_by_name(schema: dict) -> dict[str, dict]:
    return {b["name"]: b for b in schema.get("behaviours", []) if isinstance(b, dict) and "name" in b}


def hierarchy(schema: dict, name: str) -> list[dict]:
    """The class chain, base first, up to (excluding) Mirror.NetworkBehaviour."""
    by_name = behaviours_by_name(schema)
    chain: list[dict] = []
    current = by_name.get(name)
    seen: set[str] = set()
    while current is not None and current.get("name") != "Mirror.NetworkBehaviour":
        n = current["name"]
        if n in seen:  # cyclic base chain in a corrupt schema
            break
        seen.add(n)
        chain.append(current)
        current = by_name.get(current.get("base") or "")
    chain.reverse()
    return chain


def enums_by_name(schema: dict) -> dict[str, dict]:
    out = {}
    for e in schema.get("enums", []):
        if isinstance(e, dict) and "name" in e:
            out[e["name"]] = e
            out[e["name"].rsplit(".", 1)[-1]] = e
    return out