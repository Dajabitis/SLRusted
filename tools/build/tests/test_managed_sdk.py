"""Synthetic controls for the repository-wide exact SDK pin."""
from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import managed_sdk
import slforge_build


class ManagedSdkTests(unittest.TestCase):
    def test_exact_repository_pin(self):
        self.assertEqual(managed_sdk.expected_version(slforge_build.DOTNET_WORKDIR), "8.0.428")
        for wrong in ("", "8.0.419", "8.0.429", "10.0.405", "8.0.428-preview"):
            with self.subTest(wrong=wrong), self.assertRaises(managed_sdk.ManagedSdkError):
                managed_sdk.validate_version(slforge_build.DOTNET_WORKDIR, wrong)

    def test_rejects_non_strict_global_json(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            pin = root / "global.json"
            for sdk in ({"version": "8.0.428", "rollForward": "latestPatch", "allowPrerelease": False},
                        {"version": "8.0.428", "rollForward": "disable", "allowPrerelease": True},
                        {"version": "8.0.428-preview", "rollForward": "disable", "allowPrerelease": False},
                        {"version": "8.0.428"}):
                pin.write_text(json.dumps({"sdk": sdk}), encoding="utf-8")
                with self.subTest(sdk=sdk), self.assertRaises(managed_sdk.ManagedSdkError):
                    managed_sdk.expected_version(root)

    def test_probe_uses_pinned_cwd_and_requires_success(self):
        with patch.object(managed_sdk.subprocess, "run") as run:
            run.return_value = subprocess.CompletedProcess([], 0, "8.0.428\n", "")
            env = {"PATH": "selected-dotnet"}
            self.assertEqual(managed_sdk.probe_version("dotnet", slforge_build.DOTNET_WORKDIR, env), "8.0.428")
            run.assert_called_once_with(["dotnet", "--version"], cwd=slforge_build.DOTNET_WORKDIR,
                                        env=env, text=True, capture_output=True)
            run.return_value = subprocess.CompletedProcess([], 1, "", "SDK missing")
            with self.assertRaises(managed_sdk.ManagedSdkError):
                managed_sdk.probe_version("dotnet", slforge_build.DOTNET_WORKDIR, env)

    def test_build_env_does_not_shadow_selected_dotnet(self):
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            (home / ".dotnet").mkdir()
            with patch.dict(os.environ, {"PATH": "explicit-dotnet"}, clear=True), patch.object(
                slforge_build.Path, "home", return_value=home
            ), patch.object(slforge_build.shutil, "which", return_value="explicit-dotnet/dotnet"):
                self.assertEqual(slforge_build.build_env()["PATH"], "explicit-dotnet")


if __name__ == "__main__":
    unittest.main()
