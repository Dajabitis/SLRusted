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
                    kit, name, out, "win-x64", version, head, False, populate,
                    source_build={"manifest_sha256": "first-source-digest"},
                )
                archive = out / f"{name}.zip"
                sidecar = out / f"{name}.json"
                original = archive.read_bytes()
                first_size = len(original)
                self.assertGreater(first_size, 0)
                self.assertEqual(first["size"], first_size)
                self.assertEqual(json.loads(sidecar.read_text(encoding="utf-8"))["size"], first_size)

                repeated = package_slforge.package_one(
                    kit, name, out, "linux-x64", version, head, False, populate,
                    source_build={"manifest_sha256": "second-source-digest"},
                )
                self.assertEqual(archive.read_bytes(), original)
                self.assertEqual(repeated["sha256"], first["sha256"])
                self.assertEqual(repeated["size"], first_size)
                recorded = json.loads(sidecar.read_text(encoding="utf-8"))
                self.assertEqual(recorded["size"], archive.stat().st_size)
                self.assertEqual(recorded["targets"], ["linux-x64", "win-x64"])
                self.assertEqual(recorded["source_build"], {
                    "win-x64": {"manifest_sha256": "first-source-digest"},
                    "linux-x64": {"manifest_sha256": "second-source-digest"},
                })

class SdkSourceTests(unittest.TestCase):
    def setUp(self) -> None:
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.sdk = self.root / "sdk"
        self.metadata = {
            "schema": "slforge-runtime-manifest-1", "git_commit": "head",
            "product_version": "1.0.0", "target": "win-x64", "files": [],
        }
        for path in sorted(package_slforge.REQUIRED_SDK_FILES):
            self.add_file(path)
        # Additional mapped files are legitimate and must also be verified.
        self.add_file("developer-notes.md")
        self.write_manifest()

    def add_file(self, relative: str) -> None:
        path = self.sdk / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        content = relative.encode("utf-8")
        path.write_bytes(content)
        self.metadata["files"].append({
            "path": "sdk/" + relative, "size": len(content),
            "sha256": package_slforge.sha256_bytes(content),
        })

    def write_manifest(self) -> None:
        (self.root / "manifest.json").write_text(json.dumps(self.metadata), encoding="utf-8")

    def load(self):
        return package_slforge.load_sdk_source(self.root, "1.0.0", "head", "win-x64")

    def test_exact_manifest_and_additional_mapped_file(self) -> None:
        directory, receipt, files = self.load()
        self.assertEqual(directory, self.sdk)
        self.assertEqual(receipt["manifest_sha256"], package_slforge.sha256_file(self.root / "manifest.json"))
        self.assertIn("developer-notes.md", files)

    def test_stale_identity_rejected(self) -> None:
        for field in ("git_commit", "product_version", "target", "schema"):
            with self.subTest(field=field):
                original = self.metadata[field]
                self.metadata[field] = "stale"
                self.write_manifest()
                with self.assertRaises(SystemExit):
                    self.load()
                self.metadata[field] = original

    def test_missing_manifest_rejected(self) -> None:
        (self.root / "manifest.json").unlink()
        with self.assertRaisesRegex(SystemExit, "missing source"):
            self.load()

    def test_unmapped_file_rejected(self) -> None:
        (self.sdk / "extra.txt").write_text("extra", encoding="utf-8")
        with self.assertRaisesRegex(SystemExit, "inventory differs"):
            self.load()

    def test_missing_file_rejected(self) -> None:
        (self.sdk / "SLForge.SDK.dll").unlink()
        with self.assertRaisesRegex(SystemExit, "inventory differs"):
            self.load()

    def test_missing_required_row_rejected(self) -> None:
        self.metadata["files"] = [entry for entry in self.metadata["files"]
                                  if entry["path"] != "sdk/SLForge.SDK.dll"]
        self.write_manifest()
        with self.assertRaisesRegex(SystemExit, "missing required SDK files"):
            self.load()

    def test_bad_hash_rejected(self) -> None:
        path = self.sdk / "SLForge.SDK.dll"
        path.write_bytes(b"!" * path.stat().st_size)
        with self.assertRaisesRegex(SystemExit, "digest or size differs"):
            self.load()

    def test_source_change_after_provenance_read_rejected(self) -> None:
        _, _, files = self.load()
        (self.sdk / "unexpected.pdb").write_bytes(b"unexpected debug output")
        destination = self.root / "package-stage"
        destination.mkdir()
        with self.assertRaisesRegex(SystemExit, "inventory differs"):
            package_slforge.stage_sdk(destination, self.sdk, "1.0.0", "head", False, files)

    def test_bad_size_rejected(self) -> None:
        path = self.sdk / "SLForge.SDK.dll"
        path.write_bytes(path.read_bytes() + b"!")
        with self.assertRaisesRegex(SystemExit, "digest or size differs"):
            self.load()

    def test_duplicate_row_rejected(self) -> None:
        self.metadata["files"].append(self.metadata["files"][0])
        self.write_manifest()
        with self.assertRaisesRegex(SystemExit, "duplicate SDK export path"):
            self.load()


if __name__ == "__main__":
    unittest.main()
