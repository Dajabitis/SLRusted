"""Fixture-only source/provenance controls; no dotnet or server execution."""
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
import zipfile
from unittest.mock import patch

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
        for name in portable.ANALYZER_ADDITIONAL_FILES:
            self.write(str(Path(portable.ANALYZER_PROJECT).parent / name), b"release tracking\n")
        self.write(str(Path(portable.ANALYZER_PROJECT).parent / "Rule.cs"), b"rule\n")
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

    def test_external_portable_work_preserves_bytes_and_cleans_only_own_tree(self):
        staging = self.repo / "artifacts"
        staging.mkdir()
        sentinel = self.root / "sentinel"
        sentinel.write_bytes(b"keep")
        with patch.object(portable.tempfile, "gettempdir", return_value=str(self.root)):
            with portable.external_portable_work(self.repo, staging, "sdk-") as work:
                self.assertEqual(work.parent, self.root.resolve())
                self.assertFalse(work.is_relative_to(self.repo))
                snapshot = portable.canonical_snapshot(self.repo, work / "source", self.commit)
                self.assertEqual((snapshot / "slforge/SLForge.SDK/Existing.cs").read_bytes(), b"canonical\n")
                arguments = portable.portable_arguments(snapshot, "slforge/SLForge.SDK/SLForge.SDK.csproj",
                                                        self.commit, work / "receipts")
                self.assertIn(f"-p:PathMap={snapshot}=/_/src", arguments)
                self.assertIn(f"-p:SourceRevisionId={self.commit}", arguments)
            self.assertFalse(work.exists())
        self.assertEqual(sentinel.read_bytes(), b"keep")

    def test_external_portable_root_rejects_checkout_and_foreign_git_context(self):
        staging = self.repo / "artifacts"
        staging.mkdir()
        bare = self.root / "bare"
        subprocess.check_call(["git", "init", "--bare", "-q", str(bare)])
        bare_child = bare / "objects"
        marker = self.root / "marker"
        marker.mkdir()
        (marker / ".git").write_text("gitdir: broken", encoding="utf-8")
        for path in (self.repo, staging, marker, bare, bare_child):
            with self.subTest(path=path):
                with self.assertRaises(portable.PortableBuildError):
                    portable.external_portable_root(path, self.repo, staging)

    def test_external_portable_root_rejects_staging_outside_git_and_ambient_override(self):
        staging = self.root / "staging"
        staging.mkdir()
        with self.assertRaisesRegex(portable.PortableBuildError, "outside source and staging"):
            portable.external_portable_root(staging, self.repo, staging)
        with patch.dict(os.environ, {"GIT_CEILING_DIRECTORIES": str(self.root)}):
            with self.assertRaisesRegex(portable.PortableBuildError, "ambient Git"):
                portable.external_portable_root(self.root, self.repo, staging)

    def test_external_portable_root_rejects_unknown_discovery_error(self):
        with patch.object(portable.subprocess, "run",
                          return_value=subprocess.CompletedProcess([], 128, b"", b"fatal: unrelated error")):
            with self.assertRaisesRegex(portable.PortableBuildError, "could not be verified"):
                portable.external_portable_root(self.root, self.repo, self.repo / "artifacts")

    def test_external_portable_root_rejects_symlink_alias(self):
        target = self.root / "target"
        target.mkdir()
        link = self.root / "link"
        link.symlink_to(target, target_is_directory=True)
        with self.assertRaisesRegex(portable.PortableBuildError, "canonical directory"):
            portable.external_portable_root(link, self.repo, self.repo / "artifacts")

    def test_exact_git_blobs_not_checkout_bytes(self):
        self.git("config", "core.autocrlf", "true")
        relative = "slforge/SLForge.SDK/Existing.cs"
        source = self.write(relative, b"canonical\r\n")
        blob = self.git("cat-file", "blob", f"{self.commit}:{relative}")
        with zipfile.ZipFile(io.BytesIO(self.git("archive", "--format=zip", self.commit, "--", relative))) as archive:
            archive_data = archive.read(relative)
        self.assertEqual(blob, b"canonical\n")
        self.assertEqual(archive_data, b"canonical\r\n")
        self.assertNotEqual(blob, archive_data)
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

    def test_analyzer_experimental_source_and_additional_file_receipt(self):
        snapshot = self.snapshot()
        p = portable.ANALYZER_PROJECT
        project = (snapshot / p).parent
        obj = project / "obj/Release/netstandard2.0"
        obj.mkdir(parents=True)
        receipt = self.root / "analyzer-receipts"
        args = portable.portable_arguments(snapshot, p, self.commit, receipt)
        self.assertIn(f"-p:PathMap={snapshot}=/_/src", args)
        a, b = obj / ".NETStandard.AssemblyAttributes.cs", obj / "AssemblyInfo.cs"
        a.write_bytes(b"a\r\n")
        b.write_bytes(b"b\r\n")
        portable.normalize_generated(snapshot, project, obj, receipt,
                                     [(obj / "GlobalUsings.g.cs", False), (a, True), (b, True)])
        self.assertFalse((obj / "GlobalUsings.g.cs").exists())
        compile_file = receipt / "SLForge.Analyzers.compile.txt"
        compile_file.write_text("\n".join(str(x) for x in [project / "Rule.cs", a, b]) + "\n")
        inputs = [project / n for n in portable.ANALYZER_ADDITIONAL_FILES]
        additional = receipt / "SLForge.Analyzers.additional.txt"
        # Package target provenance is mandatory for admission. This fixture uses
        # a synthetic target digest, not a local NuGet installation.
        nuget = self.root / "nuget"
        package = nuget / portable.ANALYZER_AUTO_INCLUDE_PACKAGE.lower()
        target = package / portable.ANALYZER_AUTO_INCLUDE_TARGET
        target.parent.mkdir(parents=True)
        target.write_bytes(b"qualified fixture target")
        digest = hashlib.sha256(target.read_bytes()).hexdigest()
        assets = project / "obj/project.assets.json"
        imports = project / "obj/SLForge.Analyzers.csproj.nuget.g.targets"
        graph = {"project": {"restore": {"packagesPath": str(nuget)}}, "packageFolders": {str(nuget): {}},
                 "libraries": {portable.ANALYZER_AUTO_INCLUDE_PACKAGE: {"path": portable.ANALYZER_AUTO_INCLUDE_PACKAGE.lower(), "type": "package"}}}
        assets.write_text(json.dumps(graph), encoding="utf-8")
        imported = "$(NuGetPackageRoot)/" + portable.ANALYZER_AUTO_INCLUDE_PACKAGE.lower() + "/" + portable.ANALYZER_AUTO_INCLUDE_TARGET
        imported_xml = f'<Project><Import Project="{imported}" Condition="Exists(\'{imported}\')" /></Project>'
        imports.write_text(imported_xml, encoding="utf-8")
        with self.assertRaisesRegex(portable.PortableBuildError, "target differs"):
            portable.analyzer_package_receipt(project, package, nuget, assets, imports, receipt)
        self.enterContext(patch.object(portable, "ANALYZER_AUTO_INCLUDE_SHA256", digest))
        alternate = self.root / "alternate"
        (alternate / portable.ANALYZER_AUTO_INCLUDE_TARGET).parent.mkdir(parents=True)
        (alternate / portable.ANALYZER_AUTO_INCLUDE_TARGET).write_bytes(target.read_bytes())
        with self.assertRaisesRegex(portable.PortableBuildError, "directory override"):
            portable.analyzer_package_receipt(project, alternate, nuget, assets, imports, receipt)
        with self.assertRaisesRegex(portable.PortableBuildError, "NuGet import root"):
            portable.analyzer_package_receipt(project, package, alternate, assets, imports, receipt)
        for invalid in [imported_xml.replace("$(NuGetPackageRoot)", "$(PkgMicrosoft_CodeAnalysis_Analyzers)"),
                        imported_xml.replace("3.3.4", "3.3.5"), imported_xml.replace("Exists(", "Other("),
                        imported_xml.replace("</Project>", f'<Import Project="{imported}" /></Project>')]:
            imports.write_text(invalid, encoding="utf-8")
            with self.assertRaisesRegex(portable.PortableBuildError, "generated NuGet target import"):
                portable.analyzer_package_receipt(project, package, nuget, assets, imports, receipt)
        imports.write_text(imported_xml, encoding="utf-8")
        portable.analyzer_package_receipt(project, package, nuget, assets, imports, receipt)
        occurrences = inputs * 2
        additional.write_text("\n".join(str(x) for x in occurrences) + "\n")
        result = portable.portable_receipt(self.repo, snapshot, self.commit, receipt, p)
        self.assertEqual(len(result["generated"]), 2)
        self.assertEqual(result["additional_auto_include"]["sha256"], digest)
        self.assertNotIn("local_binding", result["additional_auto_include"])
        target.write_bytes(b"changed")
        with self.assertRaisesRegex(portable.PortableBuildError, "target differs"):
            portable.portable_receipt(self.repo, snapshot, self.commit, receipt, p)
        target.write_bytes(b"qualified fixture target")
        imports.write_text(imported_xml + " ", encoding="utf-8")
        with self.assertRaisesRegex(portable.PortableBuildError, "graph changed during build"):
            portable.portable_receipt(self.repo, snapshot, self.commit, receipt, p)
        imports.write_text(imported_xml, encoding="utf-8")
        self.assertEqual([x["path"] for x in result["additional_files"]],
                         [x.relative_to(snapshot).as_posix() for x in occurrences])
        for invalid in [inputs, occurrences[:3], occurrences + inputs[:1], occurrences[::-1],
                        [inputs[0], inputs[0], inputs[1], inputs[1]],
                        [inputs[0], inputs[1], inputs[0], inputs[0]],
                        occurrences[:-1] + [project / "Rule.cs"]]:
            additional.write_text("\n".join(str(x) for x in invalid) + "\n")
            with self.assertRaisesRegex(portable.PortableBuildError, "Analyzer AdditionalFiles"):
                portable.portable_receipt(self.repo, snapshot, self.commit, receipt, p)
        additional.write_text("\n".join(str(x) for x in occurrences) + "\n")
        inputs[0].write_bytes(b"tampered")
        with self.assertRaisesRegex(portable.PortableBuildError, "tracked source drift"):
            portable.portable_receipt(self.repo, snapshot, self.commit, receipt, p)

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



class RawGitBatchTests(unittest.TestCase):
    @staticmethod
    def record(data):
        oid = portable.blob_id(data, 40)
        return oid, f"{oid} blob {len(data)}\n".encode("ascii") + data + b"\n"

    def test_exact_raw_bytes_including_crlf_nul_and_empty(self):
        a, raw_a = self.record(b"a\r\n\x00b\n")
        b, raw_b = self.record(b"")
        self.assertEqual(portable.read_batch_blobs(raw_a + raw_b, [a, b]),
                         {a: b"a\r\n\x00b\n", b: b""})

    def test_missing_and_non_blob_headers_rejected(self):
        oid, raw = self.record(b"input")
        for malformed in (b"", f"{oid} missing\n".encode(), raw.replace(b" blob ", b" tree ", 1),
                          raw.replace(b" blob 5\n", b" blob x\n", 1)):
            with self.subTest(data=malformed), self.assertRaisesRegex(portable.PortableBuildError, "header"):
                portable.read_batch_blobs(malformed, [oid])

    def test_wrong_blob_and_duplicate_response_rejected(self):
        a, raw_a = self.record(b"alpha")
        b, raw_b = self.record(b"beta")
        with self.assertRaisesRegex(portable.PortableBuildError, "wrong or duplicate"):
            portable.read_batch_blobs(raw_b + raw_a, [a, b])
        with self.assertRaisesRegex(portable.PortableBuildError, "wrong or duplicate"):
            portable.read_batch_blobs(raw_a + raw_a, [a, b])
        with self.assertRaisesRegex(portable.PortableBuildError, "extra or duplicate"):
            portable.read_batch_blobs(raw_a + raw_a, [a])
        with self.assertRaisesRegex(portable.PortableBuildError, "duplicate requested"):
            portable.read_batch_blobs(raw_a + raw_a, [a, a])

    def test_truncated_and_tampered_content_rejected(self):
        oid, raw = self.record(b"test")
        for truncated in (raw[:-1], raw[:-2], raw.replace(b" blob 4\n", b" blob 4000\n", 1)):
            with self.subTest(data=truncated), self.assertRaisesRegex(portable.PortableBuildError, "truncated"):
                portable.read_batch_blobs(truncated, [oid])
        with self.assertRaisesRegex(portable.PortableBuildError, "Git blob mismatch"):
            portable.read_batch_blobs(raw.replace(b"test", b"evil"), [oid])

    def test_reject_unsafe_portable_paths(self):
        for name in ("", ".", "../a", "a/../b", "a//b", "a/./b", "/a", "C:/a", "a\\b", "a/", "a. ", "a\n", "NUL", "a/CON.cs", "a/b?c", "a/COM¹.txt"):
            with self.subTest(name=name), self.assertRaisesRegex(portable.PortableBuildError, "unsafe"):
                portable.portable_path(name)
        self.assertEqual(portable.portable_path("slforge/ManifestFormat/Shared.cs").as_posix(),
                         "slforge/ManifestFormat/Shared.cs")

if __name__ == "__main__":
    unittest.main()
