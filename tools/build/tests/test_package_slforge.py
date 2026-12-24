"""Regression tests for toolkit packaging (no .NET build)."""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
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


class ToolkitSidecarTests(unittest.TestCase):
    def test_exact_archive_size_and_identical_repeat_for_both_kits(self) -> None:
        epoch = 1700000000
        for kit, label, manifest_name in (
            ("sdk", "SLForge-SDK", "sdk-manifest.json"),
            ("devtools", "SLForge-DeveloperTools", "devtools-manifest.json"),
        ):
            with self.subTest(kit=kit), tempfile.TemporaryDirectory() as tmp, patch.object(
                package_slforge, "source_epoch", return_value=epoch
            ):
                out = Path(tmp)
                version = "0.1.0-test"
                head = "synthetic-head"
                name = f"{label}-v{version}"

                def populate(stage: Path, dirty: bool) -> None:
                    (stage / "README.md").write_text("synthetic kit\n", encoding="utf-8")
                    package_slforge.finalize_manifest(
                        stage, kit, manifest_name, version, head, dirty, epoch
                    )

                first = package_slforge.package_one(
                    kit, name, out, "win-x64", version, head, False, populate
                )
                archive = out / f"{name}.zip"
                sidecar = out / f"{name}.json"
                original = archive.read_bytes()
                first_size = len(original)
                self.assertGreater(first_size, 0)
                self.assertEqual(first["size"], first_size)
                self.assertEqual(json.loads(sidecar.read_text(encoding="utf-8"))["size"], first_size)

                repeated = package_slforge.package_one(
                    kit, name, out, "linux-x64", version, head, False, populate
                )
                self.assertEqual(archive.read_bytes(), original)
                self.assertEqual(repeated["sha256"], first["sha256"])
                self.assertEqual(repeated["size"], first_size)
                recorded = json.loads(sidecar.read_text(encoding="utf-8"))
                self.assertEqual(recorded["size"], archive.stat().st_size)
                self.assertEqual(recorded["targets"], ["linux-x64", "win-x64"])

if __name__ == "__main__":
    unittest.main()
