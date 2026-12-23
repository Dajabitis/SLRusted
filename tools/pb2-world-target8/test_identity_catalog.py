"""Regression checks on the real PB2 envelope inventory."""
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import authored_mirror_five as e
from room_script_order import ROOM


def verify(catalog, rooms):
    assert catalog["build"] == 27538155 and not catalog["complete_runtime"]
    by_key = {r["source_key"]: r for r in catalog["rows"]}
    assert len(by_key) == len(catalog["rows"]) == 1237
    scenes = catalog["scene_keys"]
    assert len(scenes) == len({by_key[k]["authored_scene_id_hex"] for k in scenes}) == 8
    assert all(int(by_key[k]["authored_scene_id_hex"], 16) for k in scenes)
    nested = set(catalog["nested_keys"])
    assert len(nested) == 1056
    menu = {k for k in nested if k.startswith("sharedassets5.assets:")}
    assert len(menu) == 220 and all("MenuBackground" in by_key[k]["root"] for k in menu)
    assert len(catalog["asset_groups"]) == 340
    remaining = set(by_key).difference(scenes)
    for asset, group in catalog["asset_groups"].items():
        assert len(group["roots"]) <= 1
        for kind in ("roots", "copies"):
            for key in group[kind]:
                remaining.remove(key)
                assert by_key[key]["authored_asset_id"] == int(asset) != 0
                assert (key in nested) == (kind == "copies")
    assert not remaining
    for room in rooms["rows"]:
        row = by_key[room["source_key"]]
        for key in ("path", "root", "authored_asset_id", "authored_scene_id_hex",
                    "game_object_key", "authored_enabled", "authored_server_only"):
            assert row[key] == room[key], (key, room["source_key"])


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Run with assertions enabled")
    verify(json.loads(Path(sys.argv[1]).read_bytes()), json.loads(e.pinned(Path(sys.argv[2]), ROOM)))
    print("Verified PB2 catalog and 396 prior room joins")
