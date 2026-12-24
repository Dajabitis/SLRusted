"""Synthetic private-runtime packaging controls; never use real runtime binaries."""
from __future__ import annotations

import hashlib
import io
import json
import sys
import tarfile
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import package
import private_runtime as runtime

VERSION = "8.0.34"


class PrivateRuntimeTests(unittest.TestCase):
    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.stage = self.root / "stage"
        self.stage.mkdir()

    def make_archive(self, rid="win-x64", *, missing=None, extra=None, bad_mode=False, linked=False):
        name = runtime.expected_name(VERSION, rid)
        archive = self.root / name
        paths = sorted(runtime.required_paths({"rid": rid, "version": VERSION}) - {missing})
        if extra is not None:
            paths.append(extra)
        if rid == "win-x64":
            with zipfile.ZipFile(archive, "w") as bundle:
                for path in paths:
                    bundle.writestr(path, b"synthetic runtime file")
                if linked:
                    info = zipfile.ZipInfo(f"shared/Microsoft.NETCore.App/{VERSION}/bad.dll")
                    info.create_system = 3
                    info.external_attr = 0o120777 << 16
                    bundle.writestr(info, b"target")
        else:
            with tarfile.open(archive, "w:gz") as bundle:
                directory = tarfile.TarInfo(".")
                directory.type = tarfile.DIRTYPE
                directory.mode = 0o755
                bundle.addfile(directory)
                for path in paths:
                    info = tarfile.TarInfo("./" + path)
                    info.mode = 0o755 if path == "dotnet" or path.endswith(".so") else 0o644
                    if bad_mode and path == "dotnet":
                        info.mode = 0o4755
                    data = b"synthetic runtime file"
                    info.size = len(data)
                    bundle.addfile(info, io.BytesIO(data))
                if linked:
                    info = tarfile.TarInfo(f"./shared/Microsoft.NETCore.App/{VERSION}/bad.so")
                    info.type = tarfile.SYMTYPE
                    info.linkname = "elsewhere"
                    bundle.addfile(info)
        raw = archive.read_bytes()
        sha512 = hashlib.sha512(raw).hexdigest()
        receipt = self.root / (name + ".receipt.json")
        receipt.write_text(json.dumps({"source": f"{runtime.PUBLISHER}/Runtime/{VERSION}/{name}",
            "publisher_checksum": f"{runtime.PUBLISHER}/checksums/{VERSION}-sha.txt",
            "version": VERSION, "name": name, "bytes": len(raw),
            "expected_sha512": sha512, "actual_sha512": sha512,
            "sha256": hashlib.sha256(raw).hexdigest()}), encoding="utf-8")
        return archive, receipt

    def staged(self, rid="win-x64", **kwargs):
        archive, receipt = self.make_archive(rid, **kwargs)
        return runtime.stage_runtime(runtime.validate_archive_input(archive, receipt, rid), self.stage, "8.0.0")

    def test_windows_and_linux_exact_files_and_archive_modes(self):
        for rid in ("win-x64", "linux-x64"):
            with self.subTest(rid=rid), tempfile.TemporaryDirectory() as tmp:
                self.root = Path(tmp)
                self.stage = self.root / "stage"
                self.stage.mkdir()
                summary = self.staged(rid)
                self.assertEqual(summary["rid"], rid)
                self.assertEqual(summary["root"], "slforge/dotnet")
                suffix = ".zip" if rid == "win-x64" else ".tar.gz"
                result = self.root / ("server" + suffix)
                package.write_archive(self.stage, result, 1700000000)
                runtime.verify_runtime(self.stage, summary, rid, "8.0.0", result)
                self.assertEqual((self.stage / runtime.ROOT / "LICENSE.txt").read_bytes(), b"synthetic runtime file")

    def test_wrong_archive_hash_or_untrusted_url_rejected(self):
        archive, receipt = self.make_archive()
        data = json.loads(receipt.read_text())
        for key, value in (("expected_sha512", "0" * 128), ("source", "https://example.invalid/runtime")):
            with self.subTest(key=key):
                changed = {**data, key: value}
                receipt.write_text(json.dumps(changed))
                with self.assertRaises(SystemExit):
                    runtime.validate_archive_input(archive, receipt, "win-x64")
        receipt.write_text(json.dumps(data))
        with archive.open("ab") as out:
            out.write(b"tamper")
        with self.assertRaisesRegex(SystemExit, "digest or size"):
            runtime.validate_archive_input(archive, receipt, "win-x64")

    def test_archive_replacement_after_preflight_is_rejected(self):
        archive, receipt = self.make_archive()
        selected = runtime.validate_archive_input(archive, receipt, "win-x64")
        with archive.open("ab") as out:
            out.write(b"tamper")
        with self.assertRaisesRegex(SystemExit, "digest or size"):
            runtime.stage_runtime(selected, self.stage, "8.0.0")
    def test_wrong_rid_and_incompatible_framework_rejected(self):
        archive, receipt = self.make_archive()
        with self.assertRaises(SystemExit):
            runtime.validate_archive_input(archive, receipt, "linux-x64")
        with self.assertRaisesRegex(SystemExit, "framework requirement"):
            runtime.stage_runtime(runtime.validate_archive_input(archive, receipt, "win-x64"), self.stage, "9.0.0")

    def test_missing_license_rejected(self):
        with self.assertRaisesRegex(SystemExit, "missing required"):
            self.staged(missing="LICENSE.txt")

    def test_unsafe_path_and_other_version_rejected(self):
        for path in ("../escape.txt", f"shared/Microsoft.NETCore.App/{VERSION}/../../escape.txt",
                     "shared/Microsoft.NETCore.App/8.0.99/unexpected.dll", "sdk/8.0.1/extra.dll"):
            with self.subTest(path=path), tempfile.TemporaryDirectory() as tmp:
                self.root = Path(tmp)
                self.stage = self.root / "stage"
                self.stage.mkdir()
                with self.assertRaises(SystemExit):
                    self.staged(extra=path)
                self.assertFalse((self.stage / "escape.txt").exists())

    def test_linked_zip_and_tar_members_rejected(self):
        for rid in ("win-x64", "linux-x64"):
            with self.subTest(rid=rid), tempfile.TemporaryDirectory() as tmp:
                self.root = Path(tmp)
                self.stage = self.root / "stage"
                self.stage.mkdir()
                with self.assertRaisesRegex(SystemExit, "linked"):
                    self.staged(rid, linked=True)

    def test_unsafe_linux_mode_rejected(self):
        with self.assertRaisesRegex(SystemExit, "attributes"):
            self.staged("linux-x64", bad_mode=True)

    def test_runtime_tamper_missing_extra_and_receipt_rejected(self):
        for fault in ("changed", "missing", "extra", "receipt"):
            with self.subTest(fault=fault), tempfile.TemporaryDirectory() as tmp:
                self.root = Path(tmp)
                self.stage = self.root / "stage"
                self.stage.mkdir()
                summary = self.staged()
                root = self.stage / runtime.ROOT
                if fault == "changed":
                    (root / "LICENSE.txt").write_bytes(b"not publisher bytes")
                elif fault == "missing":
                    (root / "LICENSE.txt").unlink()
                elif fault == "extra":
                    (root / "unlisted.txt").write_bytes(b"extra")
                else:
                    summary["archive_sha512"] = "0" * 128
                with self.assertRaises(SystemExit):
                    runtime.verify_runtime(self.stage, summary, "win-x64", "8.0.0")

    def test_archive_mode_tamper_rejected(self):
        summary = self.staged("linux-x64")
        out = self.root / "wrong-mode.tar.gz"
        modes = runtime.archive_file_modes(self.stage)
        modes[runtime.ROOT + "/dotnet"] = 0o644
        with patch.object(runtime, "archive_file_modes", return_value=modes):
            package.write_archive(self.stage, out, 1700000000)
        with self.assertRaisesRegex(SystemExit, "archive modes differ"):
            runtime.verify_runtime(self.stage, summary, "linux-x64", "8.0.0", out)

    def test_private_receipt_extends_but_does_not_replace_host_provenance(self):
        slforge = self.stage / "slforge"
        host = slforge / "host"
        host.mkdir(parents=True)
        for name in package.SLFORGE_REQUIRED_HOST_FILES:
            (host / name).write_bytes(b"synthetic host")
        (host / "SLForge.Host.Game.runtimeconfig.json").write_text(json.dumps({
            "runtimeOptions": {"tfm": "net8.0", "framework": {
                "name": "Microsoft.NETCore.App", "version": "8.0.0"}}}))
        (slforge / "nethost.dll").write_bytes(b"synthetic native library")
        payload = {"schema": "slforge-runtime-manifest-1", "git_commit": "head",
                   "product_version": "test", "abi": {}, "target": "win-x64",
                   "host_entry": "host/SLForge.Host.Game.dll",
                   "nethost": {"win-x64": "nethost.dll"},
                   "runtime": package.read_component_runtime(host),
                   "files": package.runtime_files(slforge, "windows")}
        projected = package.project_runtime_manifest(payload, slforge, "windows", "a" * 64)
        package.write_json(slforge / "payload-manifest.json", projected)
        (slforge / "plugins").mkdir()
        (slforge / "plugins/README.md").write_text("synthetic marker")
        manifest = {"git_commit": "head", "product_version": "test", "slforge": {
            "included": True, "git_commit": "head", "product_version": "test", "abi": {},
            "host_entry": "slforge/host/SLForge.Host.Game.dll", "nethost": "slforge/nethost.dll",
            "payload_manifest": "slforge/payload-manifest.json", "source_build_manifest_sha256": "a" * 64,
            "payload_manifest_sha256": package.sha256(slforge / "payload-manifest.json"),
            "host_file_count": len(package.SLFORGE_REQUIRED_HOST_FILES), "runtime": payload["runtime"]}}
        package.verify_embedded_runtime(self.stage, manifest, "windows")
        manifest["slforge"]["private_dotnet"] = self.staged()
        package.verify_embedded_runtime(self.stage, manifest, "windows")
        self.assertEqual(package.sha256(slforge / "payload-manifest.json"),
                         manifest["slforge"]["payload_manifest_sha256"])
        del manifest["slforge"]["private_dotnet"]
        with self.assertRaisesRegex(SystemExit, "unexpected slforge payload layout"):
            package.verify_embedded_runtime(self.stage, manifest, "windows")
    def test_config_selects_bundled_root_only_when_present(self):
        example = self.stage / "slrusted.example.toml"
        base = '[slforge]\nenabled = true\nhost = "slforge/host/SLForge.Host.Game.dll"\nnethost = "slforge/nethost.dll"\n'
        example.write_text(base)
        package.verify_packaged_slforge_config(self.stage, "windows")
        example.write_text(base + 'dotnet_root = "slforge/dotnet"\n')
        with self.assertRaisesRegex(SystemExit, "must not select"):
            package.verify_packaged_slforge_config(self.stage, "windows")
        self.staged()
        package.verify_packaged_slforge_config(self.stage, "windows")
        example.write_text(base)
        with self.assertRaisesRegex(SystemExit, "must explicitly select"):
            package.verify_packaged_slforge_config(self.stage, "windows")


if __name__ == "__main__":
    unittest.main()
