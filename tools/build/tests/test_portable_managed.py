"""Fixture-only source/provenance controls; no dotnet or server execution."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import portable_managed as portable


class PortableInputsTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.repo = self.root / "repo"
        self.repo.mkdir()
        self.git("init", "-q")
        self.git("config", "core.autocrlf", "false")
        for path in (*portable.PROJECTS, portable.TARGETS, portable.SCRIPT, "slforge/global.json",
                     "slforge/SLForge.SDK/Existing.cs", "slforge/ManifestFormat/Shared.cs"):
            self.write(path, b"canonical\n")
        self.git("add", ".")
        self.git("-c", "user.name=Portable Test", "-c", "user.email=test@example.invalid",
                 "-c", "commit.gpgsign=false", "commit", "-qm", "portable fixture")
        self.commit = self.git("rev-parse", "HEAD").decode().strip()

    def git(self, *args):
        return subprocess.check_output(["git", *args], cwd=self.repo)

    def write(self, name, data):
        path = self.repo / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
        return path

    def snapshot(self):
        return portable.canonical_snapshot(self.repo, self.root / "snapshot", self.commit)

    def test_exact_git_blobs_not_checkout_bytes(self):
        source = self.write("slforge/SLForge.SDK/Existing.cs", b"canonical\r\n")
        snapshot = self.snapshot()
        self.assertEqual(source.read_bytes(), b"canonical\r\n")
        self.assertEqual((snapshot / "slforge/SLForge.SDK/Existing.cs").read_bytes(), b"canonical\n")
        with self.assertRaisesRegex(portable.PortableBuildError, "must be fresh"):
            portable.canonical_snapshot(self.repo, snapshot, self.commit)

    def test_new_tracked_source_included_without_historical_roster(self):
        self.write("slforge/SLForge.SDK/New.cs", b"new\n")
        self.git("add", ".")
        self.git("-c", "user.name=Portable Test", "-c", "user.email=test@example.invalid",
                 "-c", "commit.gpgsign=false", "commit", "-qm", "additional source")
        self.commit = self.git("rev-parse", "HEAD").decode().strip()
        self.assertEqual((self.snapshot() / "slforge/SLForge.SDK/New.cs").read_bytes(), b"new\n")

    def test_nonportable_project_rejected(self):
        snapshot = self.snapshot()
        with self.assertRaisesRegex(portable.PortableBuildError, "non-portable"):
            portable.portable_arguments(snapshot, "slforge/greenfield/Host.csproj", self.commit,
                                        self.root / "receipts")

    def test_revision_and_pathmap_pins(self):
        snapshot = self.snapshot()
        arguments = portable.portable_arguments(snapshot, "slforge/SLForge.SDK/SLForge.SDK.csproj",
                                                self.commit, self.root / "receipts")
        self.assertIn(f"-p:SourceRevisionId={self.commit}", arguments)
        self.assertIn(f"-p:PathMap={snapshot}=/_/src", arguments)
        self.assertEqual(portable.portable_environment({"PATH": "x"})["DOTNET_CLI_UI_LANGUAGE"], "en-US")

    def test_dynamic_generated_and_compile_receipt(self):
        snapshot = self.snapshot()
        project = "slforge/SLForge.SDK/SLForge.SDK.csproj"
        project_dir = (snapshot / project).parent
        obj = project_dir / "obj/Release/net8.0"
        obj.mkdir(parents=True)
        receipts = self.root / "receipts"
        receipts.mkdir()
        generated = obj / "AssemblyInfo.cs"
        generated.write_bytes(b"\xef\xbb\xbf// English\r\n[assembly: A]\r\n")
        optional = obj / "GlobalUsings.g.cs"
        portable.normalize_generated(snapshot, project_dir, obj, receipts,
                                     [(generated, True), (optional, False)])
        self.assertEqual(generated.read_bytes(), b"\xef\xbb\xbf// English\n[assembly: A]\n")
        tracked = project_dir / "Existing.cs"
        (receipts / "SLForge.SDK.compile.txt").write_text(f"{tracked}\n{generated}\n", encoding="utf-8")
        order_file = receipts / "SLForge.SDK.compile.txt"
        order_file.write_text(f"{generated}\n{tracked}\n", encoding="utf-8")
        with self.assertRaisesRegex(portable.PortableBuildError, "unique ordinal"):
            portable.portable_receipt(self.repo, snapshot, self.commit, receipts, project)
        order_file.write_text(f"{tracked}\n{generated}\n", encoding="utf-8")
        result = portable.portable_receipt(self.repo, snapshot, self.commit, receipts, project)
        self.assertEqual(len(result["compile"]), 2)
        tracked.write_bytes(b"changed")
        with self.assertRaisesRegex(portable.PortableBuildError, "tracked source drift"):
            portable.portable_receipt(self.repo, snapshot, self.commit, receipts, project)

    def test_invalid_generated_no_partial_modification(self):
        snapshot = self.snapshot()
        project_dir = snapshot / "slforge/SLForge.SDK"
        obj = project_dir / "obj/Release/net8.0"
        obj.mkdir(parents=True)
        receipt = self.root / "receipts"
        receipt.mkdir()
        a, b = obj / "a.cs", obj / "b.cs"
        a.write_bytes(b"a\r\n")
        b.write_bytes(b"b\r")
        with self.assertRaisesRegex(portable.PortableBuildError, "bare CR"):
            portable.normalize_generated(snapshot, project_dir, obj, receipt, [(a, True), (b, True)])
        self.assertEqual(a.read_bytes(), b"a\r\n")
        b.write_bytes(b"\xff")
        with self.assertRaises(UnicodeDecodeError):
            portable.normalize_generated(snapshot, project_dir, obj, receipt, [(a, True), (b, True)])
        self.assertEqual(a.read_bytes(), b"a\r\n")

    def test_generated_path_hardlink_and_missing_rejected(self):
        snapshot = self.snapshot()
        project_dir = snapshot / "slforge/SLForge.SDK"
        obj = project_dir / "obj/Release/net8.0"
        obj.mkdir(parents=True)
        receipt = self.root / "receipts"
        receipt.mkdir()
        a = obj / "a.cs"
        with self.assertRaisesRegex(portable.PortableBuildError, "missing required"):
            portable.normalize_generated(snapshot, project_dir, obj, receipt, [(a, True)])
        a.write_bytes(b"a\r\n")
        os.link(a, self.root / "hardlink.cs")
        with self.assertRaisesRegex(portable.PortableBuildError, "unsafe generated source"):
            portable.normalize_generated(snapshot, project_dir, obj, receipt, [(a, True)])
        self.assertEqual(a.read_bytes(), b"a\r\n")
        with self.assertRaisesRegex(portable.PortableBuildError, "unsafe generated source"):
            portable.normalize_generated(snapshot, project_dir, obj, receipt,
                                         [(project_dir / "Existing.cs", True)])

    def test_only_allowlisted_generated_text_is_normalized(self):
        a = self.root / "SLForge.SDK.xml"
        b = self.root / "staged.xml"
        a.write_bytes(b"<doc>\r\n</doc>\r\n")
        receipt = portable.canonical_text(a, b)
        self.assertEqual(a.read_bytes(), b"<doc>\r\n</doc>\r\n")
        self.assertEqual(b.read_bytes(), b"<doc>\n</doc>\n")
        self.assertEqual(receipt["canonical_sha256"], hashlib.sha256(b.read_bytes()).hexdigest())
        with self.assertRaisesRegex(portable.PortableBuildError, "not a supported"):
            portable.canonical_text(self.root / "SLForge.SDK.dll", b)


if __name__ == "__main__":
    unittest.main()
