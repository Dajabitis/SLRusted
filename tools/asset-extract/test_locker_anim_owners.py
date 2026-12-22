"""Pure regression coverage for split locker animation ownership."""
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from locker_anim import _split_animation  # noqa: E402


def entry(value):
    return {"object": "Rack", "file": "fixture", "chambers": [{"value": value}]}


class LockerAnimationOwnersTest(unittest.TestCase):
    def test_only_different_room_gets_override(self):
        result = _split_animation([
            (entry(1), ("room:base", "Base/Rack")),
            (entry(2), ("room:new", "New/Rack")),
            (entry(1), ("structure:Rack", "Rack")),
        ])
        self.assertEqual(result["chambers"], entry(1)["chambers"])
        self.assertEqual(result["base_owners"], [
            {"owner_key": "room:base", "locker_path": "Base/Rack"},
            {"owner_key": "structure:Rack", "locker_path": "Rack"},
        ])
        self.assertEqual(result["owner_overrides"], [{
            "owner_key": "room:new", "locker_path": "New/Rack", "chambers": entry(2)["chambers"],
        }])

    def test_unresolved_base_or_duplicate_owner_is_rejected(self):
        for candidates in (
            [(entry(1), ("room:base", "Base/Rack")), (entry(2), ("room:new", "New/Rack"))],
            [(entry(1), ("structure:Rack", "Rack")), (entry(2), ("structure:Other", "Rack"))],
            [(entry(1), ("structure:Rack", "Rack")), (entry(2), ("structure:Rack", "Rack"))],
        ):
            with self.assertRaises(ValueError):
                _split_animation(candidates)


if __name__ == "__main__":
    unittest.main()
