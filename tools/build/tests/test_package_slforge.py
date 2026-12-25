"""Regression tests for toolkit packaging (no .NET build)."""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import package_slforge  # noqa: E402


class DeveloperReadmeTests(unittest.TestCase):
    def test_quickstart_validates_the_flat_built_plugin_not_the_project(self) -> None:
        readme = package_slforge.devtools_readme("test", "commit")
        build = readme.index("build --project ./example.hello --configuration Release")
        stage = readme.index("./example.hello/bin/Release/net8.0/ExampleHelloPlugin.dll")
        validate = readme.index("validate ./example.hello-package")
        pack = readme.index("pack ./example.hello-package --out ./example.hello.sfpkg")
        verify = readme.index("validate ./example.hello.sfpkg")
        self.assertLess(build, stage)
        self.assertLess(stage, validate)
        self.assertLess(validate, pack)
        self.assertLess(pack, verify)
        self.assertNotIn("validate ./example.hello\n", readme)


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
                run.side_effect = [subprocess.CompletedProcess([], 0, "8.0.428\n", ""),
                                   subprocess.CompletedProcess([], 0, "", "")]
                package_slforge.build_dotnet_tool(project, output, "dotnet")
                self.assertEqual(run.call_args_list[0].args[0], ["dotnet", "--version"])
                self.assertEqual(run.call_args_list[0].kwargs["cwd"], pinned)
                command = run.call_args.args[0]
                self.assertEqual(run.call_args.kwargs["cwd"], pinned)
                self.assertEqual(command[:3], ["dotnet", "publish", str(project)])
                self.assertEqual(command[-2:], ["-o", str(output)])


    def test_wrong_sdk_patch_rejected_before_tool_publish(self) -> None:
        with patch.object(package_slforge.subprocess, "run") as run:
            run.return_value = subprocess.CompletedProcess([], 0, "8.0.419\n", "")
            with self.assertRaises(SystemExit):
                package_slforge.build_dotnet_tool(package_slforge.ROOT / "tool.csproj",
                                                 package_slforge.ROOT / "unused", "dotnet")
            self.assertEqual(run.call_count, 1)


class CanonicalSourceTests(unittest.TestCase):
    def setUp(self) -> None:
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.base = Path(tmp.name)
        self.root = self.base / "repository"
        self.root.mkdir()
        root_patch = patch.object(package_slforge, "ROOT", self.root)
        root_patch.start()
        self.addCleanup(root_patch.stop)
        self.git("init", "-q")
        self.git("config", "core.autocrlf", "false")
        self.git("config", "core.eol", "lf")
        self.write(".gitattributes", b"*.md text\n*.rs text\n*.bin -text\n")
        self.write("docs/SLFORGE-SDK-UPPER.md", b"upper\n")
        self.write("docs/slforge-sdk-lower.md", b"lower\n")
        self.write("docs/other.md", b"other\n")
        self.write("docs/nested/SLFORGE-SDK-nested.md", b"nested\n")
        self.write("sources/library.rs", b"// canonical source\n")
        self.write("sources/binary.bin", b"a\r\nb\x00\r\n")
        self.git("add", ".")
        self.git("-c", "user.name=Toolkit Test", "-c", "user.email=test@example.invalid",
                 "-c", "commit.gpgsign=false", "commit", "-qm", "Synthetic tracked payload")
        self.head = self.git("rev-parse", "HEAD").decode().strip()

    def git(self, *args: str) -> bytes:
        return subprocess.check_output(["git", *args], cwd=self.root)

    def write(self, relative: str, data: bytes) -> Path:
        path = self.root / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
        return path

    def test_selects_only_tracked_direct_docs_regardless_of_case(self) -> None:
        self.write("docs/SLFORGE-SDK-untracked.md", b"not tracked\n")
        self.assertEqual([path.name for path in package_slforge.sdk_document_files()],
                         ["SLFORGE-SDK-UPPER.md", "slforge-sdk-lower.md"])

    def test_case_colliding_document_names_are_rejected(self) -> None:
        docs = self.root / "docs"
        with patch.object(package_slforge, "tracked_files", return_value=[
            docs / "SLFORGE-SDK-colliding.md", docs / "slforge-sdk-COLLIDING.md",
        ]), self.assertRaisesRegex(SystemExit, "filename collisions"):
            package_slforge.sdk_document_files()

    def test_clean_source_payload_uses_git_bytes_and_preserves_binary(self) -> None:
        checkout = self.base / "crlf-checkout"
        subprocess.check_output(["git", "clone", "-q", "--no-hardlinks", "--config", "core.autocrlf=true",
                                 "--config", "core.eol=crlf", str(self.root), str(checkout)])
        self.assertEqual((checkout / "sources/library.rs").read_bytes(), b"// canonical source\r\n")
        self.assertEqual(subprocess.check_output(["git", "status", "--porcelain"], cwd=checkout), b"")
        destination = self.base / "clean"
        with patch.object(package_slforge, "ROOT", checkout):
            self.assertEqual(package_slforge.copy_tracked("sources", destination,
                                                          clean_commit=self.head), 2)
        self.assertEqual((destination / "library.rs").read_bytes(), b"// canonical source\n")
        self.assertEqual((destination / "binary.bin").read_bytes(), b"a\r\nb\x00\r\n")

    def test_sdk_stage_preserves_receipted_export_bytes_and_includes_lowercase_doc(self) -> None:
        sdk_dir = self.base / "export"
        files = {}
        for name in package_slforge.REQUIRED_SDK_FILES:
            path = sdk_dir / name
            path.parent.mkdir(parents=True, exist_ok=True)
            data = name.encode() + b"\r\n"
            path.write_bytes(data)
            files[name] = {"size": len(data), "sha256": package_slforge.sha256_bytes(data)}
        stage = self.base / "sdk-stage"
        stage.mkdir()
        with patch.object(package_slforge, "source_epoch", return_value=1700000000):
            package_slforge.stage_sdk(stage, sdk_dir, "test", self.head, False, files)
        self.assertEqual((stage / "docs/slforge-sdk-lower.md").read_bytes(), b"lower\n")
        for name in files:
            self.assertEqual((stage / "csharp" / name).read_bytes(), (sdk_dir / name).read_bytes())
    def test_dirty_development_source_is_not_silently_replaced(self) -> None:
        self.write("sources/library.rs", b"// modified source\r\n")
        destination = self.base / "dirty"
        package_slforge.copy_tracked("sources", destination, clean_commit=None)
        self.assertEqual((destination / "library.rs").read_bytes(), b"// modified source\r\n")

    def test_missing_tracked_file_fails_instead_of_silently_omitting(self) -> None:
        (self.root / "sources/library.rs").unlink()
        with self.assertRaisesRegex(SystemExit, "non-regular file"):
            package_slforge.copy_tracked("sources", self.base / "missing", clean_commit=self.head)


class OrdinalArchiveTests(unittest.TestCase):
    def test_manifest_checksums_and_zip_share_ordinal_posix_path_order(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            stage = root / "kit"
            stage.mkdir()
            for name in ("a.txt", "Z.txt", "Mixed.md"):
                (stage / name).write_bytes(name.encode())
            manifest = package_slforge.finalize_manifest(stage, "sdk", "sdk-manifest.json",
                                                          "test", "head", False, 1700000000)
            self.assertEqual([row["path"] for row in manifest["files"]],
                             ["Mixed.md", "Z.txt", "a.txt"])
            checksum_paths = [line.split("  ", 1)[1] for line in
                              (stage / "SHA256SUMS.txt").read_text(encoding="utf-8").splitlines()]
            self.assertEqual(checksum_paths, sorted(checksum_paths))
            archive = root / "kit.zip"
            package_slforge.write_archive(stage, archive, 1700000000)
            with zipfile.ZipFile(archive) as bundle:
                self.assertEqual(bundle.namelist(), sorted(bundle.namelist()))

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
                self.assertEqual(recorded["target"], "linux-x64")

                reverse = out / "reverse"
                reverse.mkdir()
                package_slforge.package_one(
                    kit, name, reverse, "linux-x64", version, head, False, populate,
                    source_build={"manifest_sha256": "second-source-digest"},
                )
                package_slforge.package_one(
                    kit, name, reverse, "win-x64", version, head, False, populate,
                    source_build={"manifest_sha256": "first-source-digest"},
                )
                self.assertEqual((reverse / archive.name).read_bytes(), original)
                self.assertEqual((reverse / sidecar.name).read_bytes(), sidecar.read_bytes())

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
