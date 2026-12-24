"""Check the real PB2 room slot report against independent authored memberships."""
import json
import hashlib
import sys
from pathlib import Path


def check(report, previous):
    assert not report["complete_runtime"] and report["build"] == 27538155
    rows = {r["source_key"]: r for r in report["rows"]}
    assert len(rows) == len(report["rows"]) == 396
    assert sum(not r["issues"] for r in rows.values()) == 374
    assert sum("nested identity" in r["issues"] for r in rows.values()) == 16
    assert sum(not r["issues"] and len(r["reserved_candidates"]) == 1 for r in rows.values()) == 340
    count = 0
    for old in previous["rows"]:
        row = rows[old["source_key"]]
        assert old["path"].split("/")[-1] == row["object"]
        assert [len(row["local_" + k]) for k in ("scale", "position", "rotation")] == [3, 3, 4]
        slots = row["ordered_components"]
        assert len({s["component"] for s in slots}) == len(slots)
        for slot in slots:
            assert isinstance(slot["enabled"], bool) and slot["path"].split("/")[0] == row["object"]
        for key, info in old["known_components"].items():
            assert any(s["component"] == int(key.split(":")[1]) and s["type"] == info["exact_type"]
                       for s in slots)
            count += 1
    assert count == 297


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Run with assertions enabled")
    raw = Path(sys.argv[2]).read_bytes()
    assert hashlib.sha256(raw).hexdigest() == "cf5679e5f9bd97c82f5244fab16936b520b49172c4e7b40633a7a2b81acf3de0"
    check(json.loads(Path(sys.argv[1]).read_bytes()), json.loads(raw))
    print("396 owners, 297 prior memberships verified")
