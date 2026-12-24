#!/usr/bin/env python3
"""Synthetic, no-server tests of explicit smoke inputs and expectations."""

import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from package import sha256
from smoke_profile import check_facility, copy_data, inventory, load_profile
import verify


class SmokeProfileTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.data = self.root / "data"
        for name in ("schema/schema.json", "world/identities.json", "world/mapgen.json", "world/extra.json"):
            path = self.data / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text("{}", encoding="utf-8")
        self.receipt = self.data / "local-receipt.json"
        files = inventory(self.data)
        self.receipt.write_text(json.dumps({"build": 1234, "independent_pair_admission": False,
                                          "files": {key: value for key, value in files.items() if key != "world/extra.json"}}), encoding="utf-8")
        self.profile_path = self.root / "profile.json"
        self.profile = {"game_version": "test fixture", "game_build": 1234, "seed": 56,
                        "rooms": 42, "map_objects": 8, "data_receipt_sha256": sha256(self.receipt),
                        "files": files}
        self.write_profile()

    def write_profile(self):
        self.profile_path.write_text(json.dumps(self.profile), encoding="utf-8")

    def load(self):
        return load_profile(self.profile_path, self.data)

    def test_explicit_world_and_receipt(self):
        profile = self.load()
        self.assertFalse(profile.independent_pair_admission)
        self.assertEqual(profile.game_build, 1234)
        stage = self.root / "stage"
        copy_data(self.data, stage, profile)
        self.assertEqual(inventory(stage), self.profile["files"])
        check_facility(["[timestamp] map seed 56\n", "[timestamp] generated 42 rooms, spawned 8 map objects\n"], profile)

    def test_no_profile_rejects_data(self):
        with mock.patch.object(verify.subprocess, "check_output") as identity:
            with self.assertRaisesRegex(SystemExit, "requires both"):
                verify.smoke(self.root, {}, self.data, "quit")
            identity.assert_not_called()

    def test_no_data_reports_identity_only(self):
        manifest = {"binary": {"name": "ignored"}, "version": "test", "git_commit": "pinned"}
        with mock.patch.object(verify.subprocess, "check_output", return_value="slrusted test (pinned)"), \
                mock.patch.object(verify.subprocess, "Popen") as launch, mock.patch("builtins.print") as output:
            verify.smoke(self.root, manifest, None, "quit")
            launch.assert_not_called()
            output.assert_any_call("Binary identity verified; data-backed runtime smoke NOT RUN")

    def test_receipt_digest_mismatch(self):
        self.profile["data_receipt_sha256"] = "0" * 64
        self.write_profile()
        with self.assertRaisesRegex(SystemExit, "receipt digest differs"):
            self.load()

    def test_build_mismatch(self):
        self.profile["game_build"] = 4321
        self.write_profile()
        with self.assertRaisesRegex(SystemExit, "receipt build differs"):
            self.load()

    def test_unpinned_extra_file(self):
        self.profile["files"].pop("world/extra.json")
        self.write_profile()
        with self.assertRaisesRegex(SystemExit, "inventory differs"):
            self.load()

    def test_pinned_extra_file_changed(self):
        (self.data / "world/extra.json").write_text("changed", encoding="utf-8")
        with self.assertRaisesRegex(SystemExit, "inventory differs"):
            self.load()

    def test_required_file_absent(self):
        (self.data / "world/mapgen.json").unlink()
        with self.assertRaisesRegex(SystemExit, "inventory differs"):
            self.load()

    def test_receipt_entry_conflicts(self):
        self.profile["files"]["world/mapgen.json"]["sha256"] = "0" * 64
        self.write_profile()
        with self.assertRaisesRegex(SystemExit, "conflicts with pinned receipt"):
            self.load()

    def test_seed_must_be_explicit_and_deterministic(self):
        for bad in (0, -1, True, 2 ** 31):
            with self.subTest(seed=bad):
                self.profile["seed"] = bad
                self.write_profile()
                with self.assertRaisesRegex(SystemExit, "positive deterministic"):
                    self.load()

    def test_legacy_or_incomplete_room_marker_rejected(self):
        profile = self.load()
        for rooms, objects in ((101, 8), (42, 0), (0, 0)):
            with self.subTest(counts=(rooms, objects)):
                with self.assertRaisesRegex(SystemExit, "expected facility counts"):
                    check_facility(["map seed 56", f"generated {rooms} rooms, spawned {objects} map objects"], profile)
        with self.assertRaisesRegex(SystemExit, "expected deterministic seed"):
            check_facility(["map seed 12345", "generated 42 rooms, spawned 8 map objects"], profile)

    def test_unsafe_relative_path_rejected(self):
        self.profile["files"]["world/../outside"] = {"size": 1, "sha256": "0" * 64}
        self.write_profile()
        with self.assertRaisesRegex(SystemExit, "invalid profile files path"):
            self.load()

    def test_post_copy_changed_file_is_not_accepted(self):
        profile = self.load()
        (self.data / "world/extra.json").write_text("different", encoding="utf-8")
        with self.assertRaisesRegex(SystemExit, "staged world/schema inventory differs"):
            copy_data(self.data, self.root / "stage", profile)


if __name__ == "__main__":
    unittest.main()
