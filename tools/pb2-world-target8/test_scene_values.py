"""Acceptance checks on private scene evidence."""
import json
import sys
from pathlib import Path


def check(data):
    assert not data["complete_runtime"] and data["build"] == 27538155
    rows = data["scene"]
    assert len(rows) == len({row["authored_scene_id_hex"] for row in rows}) == 8
    assert [row["object"] for row in rows if not row["known_slots"]] == ["RespawnManager"]
    slots = [slot for row in rows for slot in row["known_slots"]]
    assert len(slots) == 7
    assert [s["script"] for s in slots if s["registry_excluded"]] == ["AlphaWarheadController"]
    assert sum(len(s["authored"]) for s in slots) == 9
    assert sum(len(s["absent"]) for s in slots) == 6
    for s in slots:
        assert set(s["authored"]).isdisjoint(s["absent"])
        if s["script"] == "GameCore.RoundStart":
            assert set(s["authored"]) == {"Timer", "RoundStartTimestamp"}


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Run with assertions enabled")
    check(json.loads(Path(sys.argv[1]).read_bytes()))
    if len(sys.argv) > 2:
        resources = json.loads(Path(sys.argv[2]).read_bytes())
        assert not resources["complete_runtime"]
        rows = resources["resources"]
        assert len(rows) == 176 and sum(bool(r["known_slots"]) for r in rows) == 167
        slots = {}
        for row in rows:
            for slot in row["known_slots"]:
                assert not slot["registry_excluded"]
                assert slots.setdefault(slot["component"], slot["authored"]) == slot["authored"]
                assert set(slot["authored"]).isdisjoint(slot["absent"])
        assert len(slots) == 177 and sum(map(len, slots.values())) == 332
        assert all(r["object"] == "Player" or r["object"].endswith("Shoes") for r in rows if not r["known_slots"])
    print("Checks passed")
