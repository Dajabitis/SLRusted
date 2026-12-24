"""Regression tests for the managed tool publish SDK selection (no .NET build)."""

from __future__ import annotations

import subprocess
import sys
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import package_slforge  # noqa: E402


class ManagedToolSdkTests(unittest.TestCase):
    def test_both_tool_publishes_use_pinned_slforge_sdk(self) -> None:
        root = package_slforge.ROOT
        pinned = root / "slforge"
        self.assertTrue((pinned / "global.json").is_file())
        for relative in (
            "slforge/SLForge.ManifestTool/SLForge.ManifestTool.csproj",
            "tools/slforge-inventory/SLForge.Inventory.csproj",
        ):
            with self.subTest(project=relative), patch.object(
                package_slforge.subprocess, "run"
            ) as run:
                project = root / relative
                output = root / "unused-test-output"
                run.return_value = subprocess.CompletedProcess([], 0, "", "")
                package_slforge.build_dotnet_tool(project, output, "dotnet")
                command = run.call_args.args[0]
                self.assertEqual(run.call_args.kwargs["cwd"], str(pinned))
                self.assertEqual(command[:3], ["dotnet", "publish", str(project)])
                self.assertEqual(command[-2:], ["-o", str(output)])


if __name__ == "__main__":
    unittest.main()
