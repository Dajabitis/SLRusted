"""Release packaging tests with synthetic files only.

Run: python -I tools/release/tests/test_package.py
"""

from __future__ import annotations

import importlib.util
import io
import json
import os
import tarfile
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

SCRIPT = Path(__file__).resolve().parents[1] / "package.py"
SPEC = importlib.util.spec_from_file_location("release_package", SCRIPT)
package = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(package)

sys.path.insert(0, str(SCRIPT.parent))
from verify import RELEASE_DOCS as VERIFIED_DOCS, unpack, verify


class PackageTests(unittest.TestCase):
    def test_release_documents_exist_and_verifier_uses_same_list(self):
        self.assertEqual(package.RELEASE_DOCS, ("INSTALLATION.md",))
        self.assertEqual(package.RELEASE_DOCS, VERIFIED_DOCS)
        for name in package.RELEASE_DOCS:
            self.assertTrue((package.DIST_FILES / name).is_file())

    def test_release_preflight_requires_explicit_mode(self):
        with mock.patch.dict(os.environ, {}, clear=False):
            os.environ.pop("SLRUSTED_RELEASE_FIXTURE_PREFLIGHT", None)
            with self.assertRaises(SystemExit):
                package.require_release_fixtures()

    def test_release_preflight_strict_forces_strict_mode_and_propagates_failure(self):
        with mock.patch.dict(os.environ, {"SLRUSTED_RELEASE_FIXTURE_PREFLIGHT": "strict"}), \
                mock.patch.object(package.subprocess, "check_call", side_effect=RuntimeError("failure")) as call:
            with self.assertRaises(RuntimeError):
                package.require_release_fixtures()
        self.assertEqual(call.call_args.kwargs["env"]["SLRUSTED_STRICT_FIXTURES"], "1")
        self.assertIn("release_fixture_preflight", call.call_args.args[0])

    def test_release_preflight_hosted_mode_never_claims_strict_pass(self):
        with mock.patch.dict(os.environ, {"SLRUSTED_RELEASE_FIXTURE_PREFLIGHT": "hosted-data-free"}), \
                mock.patch.object(package.subprocess, "check_call") as call:
            result = package.require_release_fixtures()
        call.assert_not_called()
        self.assertEqual(result, "hosted-data-free-strict-preflight-not-run")
        self.assertIn("strict-preflight-not-run", result)

    def test_skip_build_does_not_skip_release_preflight(self):
        with (mock.patch.object(sys, "argv", ["package.py", "--skip-build"]),
              mock.patch.object(package, "git_head", return_value="head"),
              mock.patch.object(package, "require_clean_source"),
              mock.patch.object(package, "source_epoch", return_value=0),
              mock.patch.object(package, "validate_output", return_value=Path("dist")),
              mock.patch.object(package.platform, "system", return_value="Linux"),
              mock.patch.object(package.platform, "machine", return_value="x86_64"),
              mock.patch.object(package, "run", return_value="host: x86_64-unknown-linux-gnu"),
              mock.patch.object(package, "require_release_fixtures", side_effect=RuntimeError("blocked")) as preflight):
            with self.assertRaisesRegex(RuntimeError, "blocked"):
                package.main()
        preflight.assert_called_once_with()

    def test_archive_is_independent_of_source_file_mtimes(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            stage = root / "release"
            stage.mkdir()
            (stage / "slrusted").write_bytes(b"synthetic binary")
            (stage / "README.md").write_bytes(b"synthetic documentation\n")
            first, second = root / "first.zip", root / "second.zip"
            package.write_archive(stage, first, 1_700_000_000)
            os.utime(stage / "README.md", (1_600_000_000, 1_600_000_000))
            package.write_archive(stage, second, 1_700_000_000)
            self.assertEqual(first.read_bytes(), second.read_bytes())

    def test_existing_archive_cannot_be_overwritten_with_different_bytes(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            stage = root / "release"
            stage.mkdir()
            (stage / "README.md").write_text("synthetic", encoding="utf-8")
            archive = root / "release.zip"
            archive.write_bytes(b"existing artifact")
            with self.assertRaises(SystemExit):
                package.write_archive(stage, archive, 1_700_000_000)
            self.assertEqual(archive.read_bytes(), b"existing artifact")

    def test_interrupted_archive_keeps_final_name_free_and_allows_retry(self):
        for suffix, writer, method in ((".zip", package.zipfile.ZipFile, "writestr"),
                                       (".tar.gz", package.tarfile.TarFile, "addfile")):
            with self.subTest(suffix=suffix), tempfile.TemporaryDirectory() as tmp:
                root = Path(tmp)
                stage = root / "release"
                stage.mkdir()
                (stage / "notes.txt").write_text("ordinary fixture", encoding="utf-8")
                archive = root / ("sample" + suffix)
                with mock.patch.object(writer, method, side_effect=OSError("synthetic write failure")):
                    with self.assertRaises(OSError):
                        package.write_archive(stage, archive, 1_700_000_000)
                self.assertFalse(archive.exists())
                self.assertEqual(list(root.glob(".release-*")), [])
                package.write_archive(stage, archive, 1_700_000_000)
                self.assertTrue(archive.is_file())

    def test_final_archive_is_not_overwritten_if_another_writer_finishes_first(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            stage = root / "release"
            stage.mkdir()
            (stage / "notes.txt").write_text("ordinary fixture", encoding="utf-8")
            archive = root / "sample.zip"
            real_link = os.link
            def publish_after_other_writer(source, destination):
                archive.write_bytes(b"other completed artifact")
                return real_link(source, destination)
            with mock.patch.object(package.os, "link", side_effect=publish_after_other_writer):
                with self.assertRaisesRegex(SystemExit, "refusing to overwrite"):
                    package.write_archive(stage, archive, 1_700_000_000)
            self.assertEqual(archive.read_bytes(), b"other completed artifact")
            self.assertEqual(list(root.glob(".release-*")), [])

    def test_linux_archive_has_stable_bytes_and_executable_launch_files(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            stage = root / "release"
            stage.mkdir()
            binary = stage / "slrusted"
            binary.write_bytes(b"synthetic ELF")
            (stage / "start-server.sh").write_bytes(b"#!/bin/sh\n")
            (stage / "slrusted.service").write_bytes(b"[Service]\n")
            first, second = root / "first.tar.gz", root / "second.tar.gz"
            package.write_archive(stage, first, 1_700_000_000)
            os.utime(binary, (1_600_000_000, 1_600_000_000))
            package.write_archive(stage, second, 1_700_000_000)
            self.assertEqual(first.read_bytes(), second.read_bytes())
            with tarfile.open(first) as archive:
                self.assertEqual(archive.getmember("release/slrusted").mode, 0o755)
                self.assertEqual(archive.getmember("release/start-server.sh").mode, 0o755)
                self.assertEqual(archive.getmember("release/slrusted.service").mode, 0o644)

    def test_linux_unpack_requires_executable_tar_members(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            archive = root / "release.tar.gz"
            with tarfile.open(archive, "w:gz") as writer:
                for name, mode in (("slrusted", 0o755), ("start-server.sh", 0o644)):
                    member = tarfile.TarInfo(f"release/{name}")
                    member.mode = mode
                    member.size = 1
                    writer.addfile(member, io.BytesIO(b"x"))
            with self.assertRaisesRegex(SystemExit, "executable archive permissions"):
                unpack(archive, root / "unpacked", "release")

    def test_archive_inside_stage_is_rejected(self):
        with tempfile.TemporaryDirectory() as tmp:
            stage = Path(tmp) / "release"
            stage.mkdir()
            with self.assertRaises(SystemExit):
                package.write_archive(stage, stage / "release.zip", 1_700_000_000)

    def test_uncommitted_files_are_rejected(self):
        with mock.patch.object(package, "git_dirty", return_value=True):
            with self.assertRaises(SystemExit):
                package.require_clean_source("synthetic-head")

    def test_source_head_must_not_change_during_packaging(self):
        with mock.patch.object(package, "git_dirty", return_value=False), mock.patch.object(
            package, "git_head", return_value="another-head"
        ):
            with self.assertRaises(SystemExit):
                package.require_clean_source("synthetic-head")

    def test_output_in_data_world_is_rejected(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self.assertRaises(SystemExit):
                package.validate_output(Path(tmp) / "data" / "world" / "releases")

    def test_forbidden_file_is_rejected(self):
        with tempfile.TemporaryDirectory() as tmp:
            stage = Path(tmp)
            (stage / "schema.json").write_text("{}", encoding="utf-8")
            with self.assertRaises(SystemExit):
                package.check_no_forbidden(stage)

    def test_forbidden_file_check_is_case_insensitive(self):
        with tempfile.TemporaryDirectory() as tmp:
            stage = Path(tmp)
            (stage / "SCHEMA.JSON").write_text("{}", encoding="utf-8")
            with self.assertRaises(SystemExit):
                package.check_no_forbidden(stage)

    def test_invalid_source_epoch_is_rejected(self):
        with mock.patch.dict(os.environ, {"SOURCE_DATE_EPOCH": "not-a-timestamp"}):
            with self.assertRaises(SystemExit):
                package.source_epoch()

    def test_source_epoch_override_is_used(self):
        with mock.patch.dict(os.environ, {"SOURCE_DATE_EPOCH": "1700000000"}):
            self.assertEqual(package.source_epoch(), 1_700_000_000)

    def write_fdd_runtimeconfig(self, host):
        config = {"runtimeOptions": {"tfm": "net10.0", "framework": {
            "name": "Microsoft.NETCore.App", "version": "10.0.0"}}}
        (host / "SLForge.Host.Game.runtimeconfig.json").write_text(json.dumps(config))
        return package.read_component_runtime(host)

    def make_slforge_payload(self, root, *, commit="head", version="1.0.0",
                             target="win-x64"):
        payload = root / "payload"
        host = payload / "host"
        host.mkdir(parents=True)
        for name in package.SLFORGE_REQUIRED_HOST_FILES:
            (host / name).write_bytes(b"synthetic host " + name.encode())
        component_runtime = self.write_fdd_runtimeconfig(host)
        (payload / "nethost").mkdir()
        (payload / "nethost" / "nethost.dll").write_bytes(b"synthetic nethost")
        manifest = {
            "product_version": version,
            "git_commit": commit,
            "target": target,
            "abi": {"contract_generation": 2, "fingerprint": "synthetic"},
            "host_entry": "host/SLForge.Host.Game.dll",
            "nethost": {"win-x64": "nethost/nethost.dll"},
            "runtime": component_runtime,
        }
        (payload / "manifest.json").write_text(json.dumps(manifest), encoding="utf-8")
        return payload

    def test_native_component_rejects_self_contained_runtimeconfig(self):
        with tempfile.TemporaryDirectory() as tmp:
            payload = self.make_slforge_payload(Path(tmp))
            config = payload / "host/SLForge.Host.Game.runtimeconfig.json"
            config.write_text(json.dumps({"runtimeOptions": {"tfm": "net10.0", "includedFrameworks": [
                {"name": "Microsoft.NETCore.App", "version": "10.0.1"}]}}))
            with self.assertRaisesRegex(SystemExit, "framework-dependent"):
                package.load_slforge_payload(payload, "head", "1.0.0", "x86_64-pc-windows-msvc", "windows")

    def test_native_component_requires_runtime_manifest_matching_config(self):
        with tempfile.TemporaryDirectory() as tmp:
            payload = self.make_slforge_payload(Path(tmp))
            manifest_path = payload / "manifest.json"
            manifest = json.loads(manifest_path.read_text())
            manifest["runtime"]["required_runtime"]["version"] = "10.0.1"
            manifest_path.write_text(json.dumps(manifest))
            with self.assertRaisesRegex(SystemExit, "runtime manifest differs"):
                package.load_slforge_payload(payload, "head", "1.0.0", "x86_64-pc-windows-msvc", "windows")

    def test_native_component_publish_only_framework_dependent(self):
        spec = importlib.util.spec_from_file_location("slforge_build", SCRIPT.parents[1] / "build/slforge_build.py")
        staging = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(staging)
        for rid in ("win-x64", "linux-x64"):
            with self.subTest(rid=rid), mock.patch.object(staging, "run") as run:
                staging.publish_host(Path("stage"), rid, {})
                args = run.call_args.args[0]
                self.assertEqual(args[args.index("--self-contained") + 1], "false")
        with tempfile.TemporaryDirectory() as tmp, mock.patch.object(staging, "build") as build:
            options = ["--rid", "win-x64", "--out", str(Path(tmp) / "stage")]
            with self.assertRaises(SystemExit) as error:
                staging.main(options + ["--self-contained", "true"])
            self.assertEqual(error.exception.code, 2)
            build.assert_not_called()
            with (mock.patch.object(staging, "build_env", return_value={}),
                  mock.patch.object(staging, "read_version", return_value="1.0.0"),
                  mock.patch.object(staging, "git_state", return_value=("head", False)),
                  mock.patch.object(staging, "target_framework", return_value="net10.0")):
                for compatibility in ([], ["--self-contained", "auto"],
                                      ["--self-contained", "false"], ["--force-framework-dependent"]):
                    self.assertEqual(staging.main(options + compatibility), 0)
                    self.assertEqual(build.call_args.args[5:], ("net10.0", None))

    def test_slforge_payload_is_accepted_for_the_matching_revision(self):
        with tempfile.TemporaryDirectory() as tmp:
            payload = self.make_slforge_payload(Path(tmp))
            metadata, host, nethost = package.load_slforge_payload(
                payload, "head", "1.0.0", "x86_64-pc-windows-msvc", "windows")
        self.assertEqual(metadata["git_commit"], "head")
        self.assertEqual(metadata["abi"]["contract_generation"], 2)
        self.assertEqual(host, payload / "host")
        self.assertEqual(nethost.name, "nethost.dll")

    def test_slforge_payload_from_another_revision_is_rejected(self):
        with tempfile.TemporaryDirectory() as tmp:
            payload = self.make_slforge_payload(Path(tmp), commit="other")
            with self.assertRaisesRegex(SystemExit, "different Git revision"):
                package.load_slforge_payload(
                    payload, "head", "1.0.0", "x86_64-pc-windows-msvc", "windows")

    def test_slforge_payload_with_another_version_is_rejected(self):
        with tempfile.TemporaryDirectory() as tmp:
            payload = self.make_slforge_payload(Path(tmp), version="9.9.9")
            with self.assertRaisesRegex(SystemExit, "product version"):
                package.load_slforge_payload(
                    payload, "head", "1.0.0", "x86_64-pc-windows-msvc", "windows")

    def test_incomplete_slforge_host_is_rejected(self):
        with tempfile.TemporaryDirectory() as tmp:
            payload = self.make_slforge_payload(Path(tmp))
            (payload / "host" / "SLForge.Host.Packages.dll").unlink()
            with self.assertRaisesRegex(SystemExit, "incomplete"):
                package.load_slforge_payload(
                    payload, "head", "1.0.0", "x86_64-pc-windows-msvc", "windows")


    def make_runtime_kit(self, root, os_name):
        rid = package.RIDS[os_name]
        nethost = package.NETHOST[os_name]
        stage = root / "stage"
        slforge = stage / "slforge"
        host = slforge / "host"
        host.mkdir(parents=True)
        for name in package.SLFORGE_REQUIRED_HOST_FILES:
            (host / name).write_bytes(b"synthetic host " + name.encode())
        component_runtime = self.write_fdd_runtimeconfig(host)
        (slforge / nethost).write_bytes(b"synthetic nethost")
        rows = package.runtime_files(slforge, os_name)
        for row in rows:
            if row["path"] == nethost:
                row["path"] = f"nethost/{nethost}"
        rows += [{"path": f"sdk/{name}", "size": 1, "sha256": "0" * 64}
                 for name in ("SLForge.SDK.dll", "SLForge.SDK.xml", "SLForge.Counter.dll",
                              "analyzers/SLForge.Analyzers.dll")]
        metadata = {"schema": "slforge-runtime-manifest-1", "product_version": "1.0.0",
                    "git_commit": "head", "target": rid, "abi": {"contract_generation": 2},
                    "host_entry": "host/SLForge.Host.Game.dll", "nethost": {rid: f"nethost/{nethost}"},
                    "runtime": component_runtime, "files": rows}
        return stage, metadata

    def write_embedded_runtime(self, stage, metadata, os_name):
        slforge = stage / "slforge"
        payload = package.project_runtime_manifest(metadata, slforge, os_name, "a" * 64)
        package.write_json(slforge / "payload-manifest.json", payload)
        (slforge / "plugins").mkdir()
        (slforge / "plugins" / "README.md").write_text("synthetic marker")
        runtime = {"included": True, "git_commit": "head", "product_version": "1.0.0",
                   "host_entry": "slforge/host/SLForge.Host.Game.dll",
                   "nethost": f"slforge/{package.NETHOST[os_name]}", "abi": metadata["abi"],
                   "payload_manifest": "slforge/payload-manifest.json",
                   "payload_manifest_sha256": package.sha256(slforge / "payload-manifest.json"),
                   "source_build_manifest_sha256": payload["source_build_manifest_sha256"],
                   "host_file_count": len(package.SLFORGE_REQUIRED_HOST_FILES),
                   "runtime": metadata["runtime"]}
        return {"git_commit": "head", "product_version": "1.0.0", "slforge": runtime}

    def test_embedded_self_contained_config_rejected_even_with_matching_digests(self):
        with tempfile.TemporaryDirectory() as tmp:
            stage, metadata = self.make_runtime_kit(Path(tmp), "windows")
            manifest = self.write_embedded_runtime(stage, metadata, "windows")
            slforge = stage / "slforge"
            path = "host/SLForge.Host.Game.runtimeconfig.json"
            config = slforge / path
            config.write_text(json.dumps({"runtimeOptions": {"tfm": "net10.0", "includedFrameworks": [
                {"name": "Microsoft.NETCore.App", "version": "10.0.1"}]}}))
            payload_path = slforge / "payload-manifest.json"
            payload = json.loads(payload_path.read_text())
            for row in payload["files"]:
                if row["path"] == path:
                    row.update(size=config.stat().st_size, sha256=package.sha256(config))
            payload["runtime"] = {"self_contained": True, "framework": "net10.0"}
            manifest["slforge"]["runtime"] = payload["runtime"]
            payload_path.write_text(json.dumps(payload))
            manifest["slforge"]["payload_manifest_sha256"] = package.sha256(payload_path)
            with self.assertRaisesRegex(SystemExit, "framework-dependent"):
                package.verify_embedded_runtime(stage, manifest, "windows")

    def test_project_runtime_manifest_excludes_exports_and_flattens_nethost(self):
        for os_name in ("windows", "linux"):
            with self.subTest(os_name=os_name), tempfile.TemporaryDirectory() as tmp:
                stage, metadata = self.make_runtime_kit(Path(tmp), os_name)
                original = json.dumps(metadata, sort_keys=True)
                manifest = self.write_embedded_runtime(stage, metadata, os_name)
                self.assertEqual(json.dumps(metadata, sort_keys=True), original)
                payload = json.loads((stage / "slforge/payload-manifest.json").read_text())
                self.assertEqual(payload["schema"], "slforge-server-runtime-manifest-1")
                self.assertEqual(payload["nethost"], {package.RIDS[os_name]: package.NETHOST[os_name]})
                self.assertEqual(len(payload["files"]), len(metadata["files"]) - 4)
                self.assertEqual(payload["source_build_manifest_sha256"], "a" * 64)
                self.assertFalse(any(row["path"].startswith("sdk/") for row in payload["files"]))
                package.verify_embedded_runtime(stage, manifest, os_name)

    def test_project_runtime_manifest_rejects_missing_duplicate_or_changed_source_row(self):
        for fault in ("missing", "duplicate", "digest", "unexpected"):
            with self.subTest(fault=fault), tempfile.TemporaryDirectory() as tmp:
                stage, metadata = self.make_runtime_kit(Path(tmp), "windows")
                rows = metadata["files"]
                if fault == "missing":
                    rows.pop(0)
                elif fault == "duplicate":
                    rows.append(rows[0].copy())
                elif fault == "digest":
                    rows[0]["sha256"] = "0" * 64
                else:
                    rows.append({**rows[0], "path": "elsewhere/file.dll"})
                with self.assertRaisesRegex(SystemExit, "files or digests differ"):
                    package.project_runtime_manifest(metadata, stage / "slforge", "windows", "a" * 64)

    def test_embedded_runtime_verifier_rejects_changed_missing_or_unlisted_file(self):
        for fault in ("changed", "missing", "unlisted", "plugin"):
            with self.subTest(fault=fault), tempfile.TemporaryDirectory() as tmp:
                stage, metadata = self.make_runtime_kit(Path(tmp), "windows")
                manifest = self.write_embedded_runtime(stage, metadata, "windows")
                slforge = stage / "slforge"
                if fault == "changed":
                    (slforge / "host/SLForge.SDK.dll").write_bytes(b"changed")
                elif fault == "missing":
                    (slforge / "nethost.dll").unlink()
                elif fault == "unlisted":
                    (slforge / "host/extra.dll").write_bytes(b"synthetic extra")
                else:
                    (slforge / "plugins/extra.dll").write_bytes(b"synthetic extra")
                with self.assertRaises(SystemExit):
                    package.verify_embedded_runtime(stage, manifest, "windows")

    def test_required_host_files_match_staging_contract(self):
        spec = importlib.util.spec_from_file_location("slforge_build", SCRIPT.parents[1] / "build/slforge_build.py")
        staging = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(staging)
        self.assertEqual(package.SLFORGE_REQUIRED_HOST_FILES, staging.REQUIRED_HOST_FILES)
        self.assertEqual(len(package.SLFORGE_REQUIRED_HOST_FILES), 8)

    def test_runtime_requires_mandatory_file_even_if_manifest_omits_its_row(self):
        for name in package.SLFORGE_REQUIRED_HOST_FILES:
            with self.subTest(name=name), tempfile.TemporaryDirectory() as tmp:
                stage, metadata = self.make_runtime_kit(Path(tmp), "windows")
                manifest = self.write_embedded_runtime(stage, metadata, "windows")
                slforge = stage / "slforge"
                (slforge / "host" / name).unlink()
                path = f"host/{name}"
                metadata["files"] = [row for row in metadata["files"] if row["path"] != path]
                with self.assertRaisesRegex(SystemExit, "host payload is incomplete"):
                    package.project_runtime_manifest(metadata, slforge, "windows", "a" * 64)
                payload_path = slforge / "payload-manifest.json"
                payload = json.loads(payload_path.read_text())
                payload["files"] = [row for row in payload["files"] if row["path"] != path]
                payload_path.write_text(json.dumps(payload))
                manifest["slforge"]["payload_manifest_sha256"] = package.sha256(payload_path)
                manifest["slforge"]["host_file_count"] -= 1
                with self.assertRaisesRegex(SystemExit, "host payload is incomplete"):
                    package.verify_embedded_runtime(stage, manifest, "windows")

    def test_runtime_source_build_manifest_digest_is_well_formed_and_bound(self):
        with tempfile.TemporaryDirectory() as tmp:
            stage, metadata = self.make_runtime_kit(Path(tmp), "windows")
            slforge = stage / "slforge"
            for invalid in (None, "not-a-hash", "g" * 64):
                with self.subTest(invalid=invalid), self.assertRaisesRegex(SystemExit, "invalid SLForge source build manifest"):
                    package.project_runtime_manifest(metadata, slforge, "windows", invalid)
            manifest = self.write_embedded_runtime(stage, metadata, "windows")
            manifest["slforge"]["source_build_manifest_sha256"] = "b" * 64
            with self.assertRaisesRegex(SystemExit, "source build manifest digest differs"):
                package.verify_embedded_runtime(stage, manifest, "windows")
            payload_path = slforge / "payload-manifest.json"
            payload = json.loads(payload_path.read_text())
            payload["source_build_manifest_sha256"] = "g" * 64
            payload_path.write_text(json.dumps(payload))
            manifest["slforge"]["source_build_manifest_sha256"] = "g" * 64
            manifest["slforge"]["payload_manifest_sha256"] = package.sha256(payload_path)
            with self.assertRaisesRegex(SystemExit, "source build manifest digest differs"):
                package.verify_embedded_runtime(stage, manifest, "windows")

    def test_combined_manifest_labels_partial_and_complete_structural_sets(self):
        spec = importlib.util.spec_from_file_location("combined_verify", SCRIPT.parents[1] / "build/verify_release.py")
        combined = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(combined)
        kits = [{"name": name} for name in ("SLRusted-v1.0.0-windows-x86_64.zip",
                                            "SLForge-SDK-v1.0.0.zip",
                                            "SLForge-DeveloperTools-v1.0.0.zip")]
        partial = combined.combined_manifest("1.0.0", "head", kits)
        self.assertEqual(partial["kit_set_status"], "INCOMPLETE")
        self.assertEqual(partial["missing_kits"], ["server-linux"])
        kits.append({"name": "SLRusted-v1.0.0-linux-x86_64.tar.gz"})
        complete = combined.combined_manifest("1.0.0", "head", kits)
        self.assertEqual(complete["kit_set_status"], "COMPLETE_STRUCTURAL")
        self.assertEqual(complete["missing_kits"], [])

    def test_packaged_slforge_default_scope_and_absolute_launcher_appdata(self):
        template = (package.DIST_FILES / "slrusted.example.toml").read_text(encoding="utf-8")
        for os_name in ("windows", "linux"):
            with self.subTest(os_name=os_name), tempfile.TemporaryDirectory() as tmp:
                stage = Path(tmp)
                config = template.replace("@NETHOST@", package.NETHOST[os_name])
                path = stage / "slrusted.example.toml"
                path.write_text(config, encoding="utf-8")
                package.verify_packaged_slforge_config(stage, os_name)
                for override in ('plugins = "slforge/plugins"', 'plugins = "/absolute/plugin/path"'):
                    path.write_text(config + "\n" + override + "\n", encoding="utf-8")
                    with self.assertRaisesRegex(SystemExit, "default AppData plugin scopes"):
                        package.verify_packaged_slforge_config(stage, os_name)
        windows = (package.DIST_FILES / "start-server.cmd").read_text(encoding="utf-8")
        self.assertIn('pushd "%~dp0"', windows)
        self.assertIn('-appdatapath "%CD%\\AppData" %*', windows)
        self.assertNotIn('-appdatapath AppData ', windows)
        linux = (package.DIST_FILES / "start-server.sh").read_text(encoding="utf-8")
        self.assertIn('cd -- "$(dirname -- "$0")"', linux)
        self.assertIn('-appdatapath "$(pwd -P)/AppData" "$@"', linux)
        self.assertNotIn('-appdatapath AppData ', linux)

    def test_single_and_combined_verifier_accept_runtime_only_kit(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            stage, metadata = self.make_runtime_kit(root, "windows")
            manifest = self.write_embedded_runtime(stage, metadata, "windows")
            name = "SLRusted-v1.0.0-windows-x86_64"
            renamed = stage.with_name(name)
            stage.rename(renamed)
            stage = renamed
            for file in ("slrusted.exe", "CHANGELOG.md", "LICENSE-NOTICE.txt",
                         "REQUIRED-LOCAL-FILES.txt", "start-server.cmd", "INSTALLATION.md"):
                (stage / file).write_bytes(b"synthetic file")
            (stage / "THIRD-PARTY-NOTICES").mkdir()
            (stage / "THIRD-PARTY-NOTICES/INDEX.txt").write_text("synthetic notices")
            example = (package.DIST_FILES / "slrusted.example.toml").read_text(encoding="utf-8")
            (stage / "slrusted.example.toml").write_text(
                example.replace("@NETHOST@", "nethost.dll"), encoding="utf-8")
            manifest.update(version="1.0.0", target="x86_64-pc-windows-msvc",
                            build_method="cargo_build_locked", binary={
                                "name": "slrusted.exe", "size": (stage / "slrusted.exe").stat().st_size,
                                "sha256": package.sha256(stage / "slrusted.exe")})
            package.write_json(stage / "release-manifest.json", manifest)
            archive = root / (name + ".zip")
            package.write_archive(stage, archive, 1_700_000_000)
            manifest["archive"] = {"name": archive.name, "size": archive.stat().st_size,
                                   "sha256": package.sha256(archive)}
            manifest_path = root / (name + ".json")
            package.write_json(manifest_path, manifest)
            self.assertEqual(verify(archive, manifest_path, root / "single")[0], manifest)
            spec = importlib.util.spec_from_file_location("combined_verify", SCRIPT.parents[1] / "build/verify_release.py")
            combined = importlib.util.module_from_spec(spec)
            spec.loader.exec_module(combined)
            self.assertEqual(combined.verify_server(archive, manifest, "1.0.0", "head", root / "combined")["kind"], "server")

if __name__ == "__main__":
    unittest.main(verbosity=2)
