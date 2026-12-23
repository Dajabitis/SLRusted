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
    print("Scene checks passed")
