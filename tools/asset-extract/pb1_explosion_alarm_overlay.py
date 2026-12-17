"""Proof-only overlay for the 14 authored PB1 gameplay explosion alarms.

Pairs the exact stock Dedicated prefab with the released map identity by hierarchy
path, asset ID and local position; Unity path IDs differ across builds. No sound
assets are copied. Default is check-only; --out creates a new identities JSON.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))  # Also works with python -I.

from extract import Extractor
from identities import _path_from_root, _transform

NAMESPACE = "MapGeneration.Decoration."
SYNC = NAMESPACE + "EnvironmentalAlarmSync"
ALARM = NAMESPACE + "EnvironmentalAlarm"
TRIGGER = NAMESPACE + "ExplosionAlarmTrigger"
MARKER = "explosion_alarm_trigger"
DEATH_TRIGGER = NAMESPACE + "DeathAlarmTrigger"
DEATH_MARKER = "death_alarm_trigger"
FILE = "sharedassets2.assets"
SOURCE_SHA = "ad5031c1bac055b8a87f4c1d67cc2124426d524aa4038ccd559a5fc79f75ebaf"
DLL_SHA = "0a27e90cc12c3c1545eb43e5eaaa4fea746791bb412c89290ebc88587247f3aa"
MAP_SHA = "5b6255059c6a55543cbc0c998d59f87cc70ab76efa454c91daaf61fb1022673f"
IDENTITIES_SHA = "146194428ddbc86e8a389feaa05ca839a248d91976ec871415011ee3db367a49"
QA_IDENTITIES_SHA = "ef34c73af81dd5215dc2b7d05cdf5f559769d005d6706e7247388490c75f5e1b"


def digest(path: Path) -> str:
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def require(ok: bool, reason: str) -> None:
    if not ok:
        raise ValueError(reason)


def active(go) -> bool:
    while True:
        if not go.m_IsActive:
            return False
        transform = _transform(go)
        if transform is None or not transform.m_Father.m_PathID:
            return True
        go = transform.m_Father.read().m_GameObject.read()


def build(data: Path, game: Path) -> tuple[dict, list[dict]]:
    identities = data / "world" / "identities.json"
    mapgen = data / "world" / "mapgen.json"
    for path, sha in ((game / FILE, SOURCE_SHA), (game / "Managed" / "Northwood.SCPSL.dll", DLL_SHA),
                      (mapgen, MAP_SHA)):
        require(digest(path) == sha, f"input pin mismatch: {path}")
    require(digest(identities) in (IDENTITIES_SHA, QA_IDENTITIES_SHA),
            f"input pin mismatch: {identities}")
    staged = json.loads(identities.read_text(encoding="utf-8"))
    room_entries: dict[tuple[str, str], set[str]] = {}
    for room in json.loads(mapgen.read_text(encoding="utf-8"))["rooms"].values():
        for node in room["identities"]:
            if node["active"] and node.get("source_key"):
                room_entries.setdefault((room["prefab"], node["path"]), set()).add(node["source_key"])

    rows: dict[tuple[str, str, str], list[dict]] = {}
    for row in staged["nested"]:
        rows.setdefault((row["root"], row["path"], row["source_key"]), []).append(row)

    ex = Extractor(game)
    observations = []
    seen = set()
    for _, trigger, _ in ex.monobehaviours(ex.load(FILE), {TRIGGER}):
        obj = ex.game_object(trigger)
        require(obj is not None and active(obj) and trigger.get_raw_data()[12] == 1,
                f"unresolved or inactive stock trigger {trigger.path_id}")
        root, path = _path_from_root(obj)
        candidates = room_entries.get((root, path), set())
        require(len(candidates) == 1, f"no unique active Facility identity for {path}")
        key = next(iter(candidates))
        matches = rows.get((root, path, key), [])
        require(len(matches) == 1 and key not in seen, f"ambiguous package row for {path}")
        row = matches[0]
        components = {}
        for member in obj.m_Component:
            component = member.component.deref()
            if component.type.name == "MonoBehaviour":
                script = ex.script_name(component)
                if script in (TRIGGER, DEATH_TRIGGER, ALARM, SYNC, "Mirror.NetworkIdentity"):
                    require(script not in components and component.get_raw_data()[12] == 1,
                            f"ambiguous or disabled {script} at {path}")
                    components[script] = component
        require(set(components) == {TRIGGER, DEATH_TRIGGER, ALARM, SYNC, "Mirror.NetworkIdentity"},
                f"incomplete native same-object binding at {path}")
        require(components[TRIGGER].path_id == trigger.path_id, f"trigger identity mismatch at {path}")
        native = ex.typetree(components["Mirror.NetworkIdentity"], "Mirror.NetworkIdentity")
        require(native is not None and native["_assetId"] == row["asset_id"] and not native["sceneId"]
                and not native["serverOnly"] and not row["server_only"], f"asset/visibility mismatch at {path}")
        transform = _transform(obj).m_LocalPosition
        position = [transform.x, transform.y, transform.z]
        require(len(row["local_position"]) == 3 and all(
            abs(a - b) <= 1e-6 for a, b in zip(row["local_position"], position)
        ), f"stock/package position mismatch at {path}")
        bindings = [b for b in row["behaviours"] if b["script"] == SYNC]
        require(len(bindings) == 1, f"ambiguous packaged sync component at {path}")
        binding = bindings[0]
        require(binding["path"] == obj.m_Name == row["object"] and binding["enabled"]
                and binding["sync_vars"] == {"IsEnabled": 0}
                and binding["settings"].get(MARKER) in (None, True)
                and DEATH_MARKER not in binding["settings"],
                f"unexpected existing SyncVar or marker at {path}")
        binding["settings"][MARKER] = True
        binding["settings"][DEATH_MARKER] = True
        seen.add(key)
        observations.append({
            "path": path,
            "packed_source_key": key,
            "asset_id": row["asset_id"],
            "dedicated_identity_path_id": components["Mirror.NetworkIdentity"].path_id,
            "dedicated_alarm_sync_path_id": components[SYNC].path_id,
            "dedicated_trigger_path_id": trigger.path_id,
        })

    require(len(seen) == 14, f"expected 14 exact authored gameplay alarms, found {len(seen)}")
    return staged, sorted(observations, key=lambda row: row["path"])


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("packaged_data", type=Path)
    parser.add_argument("dedicated_game_data", type=Path)
    parser.add_argument("--out", type=Path, help="create a separate overlay JSON, never overwrite")
    args = parser.parse_args()
    ident, receipt = build(args.packaged_data, args.dedicated_game_data)
    if args.out is not None:
        require(not args.out.resolve().is_relative_to(args.packaged_data.resolve()),
                "overlay must not be written into packaged data")
        with args.out.open("x", encoding="utf-8", newline="\n") as stream:
            json.dump(ident, stream, indent=1)
        print(f"overlay_sha256={digest(args.out)}")
    print(json.dumps(receipt, indent=1))
    print(f"PB1_EXPLOSION_ALARM_AUTHORED_ROWS={len(receipt)}")


if __name__ == "__main__":
    main()
