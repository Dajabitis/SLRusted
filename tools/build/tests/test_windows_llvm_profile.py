"""Pure filesystem and environment controls; no tool/restore/job execution."""
from __future__ import annotations

import hashlib
import json
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import windows_llvm_profile as profile  # noqa: E402


@unittest.skipUnless(os.name == "nt", "Windows experimental profile only")
class ExperimentalProfileTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="slrusted-llvm-profile-test-")
        self.addCleanup(self.temp.cleanup)
        self.base = Path(self.temp.name).resolve()
        b = self.base
        self.roots = {
            "llvm_bin": b / "llvm" / "bin",
            "rustup_home": b / "rustup",
            "cargo_home": b / "cargo",
            "msvc_root": b / "VS" / "VC" / "Tools" / "MSVC" / profile.VERSIONS["msvc"],
            "windows_sdk": b / "kits",
            "dotnet_root": b / "dotnet",
            "git_bin": b / "git",
            "python_bin": b / "python",
            "windows_root": b / "windows",
            "program_files": b / "program-files",
            "program_files_x86": b / "program-files-x86",
            "program_data": b / "program-data",
            "public": b / "public",
            "nuget_cache": b / "nuget",
        }
        for directory in self.roots.values():
            directory.mkdir(parents=True, exist_ok=True)
        self.source = b / "source"
        self.source.mkdir()
        (self.source / "slforge").mkdir()
        (self.source / "rust-toolchain.toml").write_text(
            '[toolchain]\nchannel = "1.99.1"\n', encoding="utf-8")
        (self.source / "slforge" / "global.json").write_text(
            json.dumps({"sdk": {"version": "8.0.428", "rollForward": "disable",
                                "allowPrerelease": False}}), encoding="utf-8")
        self.target = b / "target"
        self.private = b / "private"
        self.user = b / "real-user"
        for p in (self.target, self.private, self.user):
            p.mkdir()
        self.files = profile.expected_files(self.roots)
        for name, path in self.files.items():
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(("synthetic-" + name).encode())
        (self.roots["windows_sdk"] / "Include" / profile.VERSIONS["windows_sdk"] / "shared").mkdir()
        cmd = self.roots["windows_root"] / "System32" / "cmd.exe"
        cmd.parent.mkdir()
        cmd.write_bytes(b"synthetic cmd")
        self.nuget_rel = "sample/1.0.0/sample.1.0.0.nupkg"
        package = self.roots["nuget_cache"].joinpath(*self.nuget_rel.split("/"))
        package.parent.mkdir(parents=True)
        package.write_bytes(b"synthetic local package")
        self.data = {
            "schema": profile.SCHEMA, "target": profile.TARGET,
            "versions": dict(profile.VERSIONS),
            "roots": {name: str(path) for name, path in self.roots.items()},
            "files": {name: {"path": str(path), "sha256": profile.hash_file(path)}
                      for name, path in self.files.items()},
            "nuget_files": {self.nuget_rel: profile.hash_file(package)},
        }
        self.manifest = b / "profile.json"
        # Test fixture binaries are text, never installed or executed. The
        # reviewed official pin check remains strict against fixture values.
        reviewed = {name: self.data["files"][name]["sha256"]
                    for name in profile.REVIEWED_LLVM_SHA256}
        self.patcher = patch.object(profile, "REVIEWED_LLVM_SHA256", reviewed)
        self.patcher.start()
        self.addCleanup(self.patcher.stop)
        folders = {guid: self.roots[name] for name, guid in profile.MACHINE_FOLDERS.items()}
        folders[profile.USER_PROFILE] = self.user
        self.folder_patcher = patch.object(profile, "known_folder", side_effect=folders.__getitem__)
        self.folder_patcher.start()
        self.addCleanup(self.folder_patcher.stop)

    def write(self, data=None):
        raw = json.dumps(self.data if data is None else data, sort_keys=True).encode()
        self.manifest.write_bytes(raw)
        return hashlib.sha256(raw).hexdigest()

    def load(self):
        return profile.load_profile(self.manifest, self.write())

    def environment(self):
        return profile.build_environment(self.load(), source=self.source,
                                         target_dir=self.target, private_root=self.private)

    def test_exact_profile_and_all_file_pins(self):
        value = self.load()
        self.assertEqual(value.tool("lld-link"), self.files["lld-link"])
        self.assertEqual(value.versions, profile.VERSIONS)
        value.verify_files()
        with self.assertRaises(TypeError):
            value.roots["llvm_bin"] = self.base

    def test_manifest_digest_and_duplicate_keys(self):
        digest = self.write()
        with self.assertRaises(profile.ProfileError):
            profile.load_profile(self.manifest, "0" * 64)
        raw = b'{"schema":"one","schema":"two"}'
        self.manifest.write_bytes(raw)
        with self.assertRaisesRegex(profile.ProfileError, "duplicate JSON key"):
            profile.load_profile(self.manifest, hashlib.sha256(raw).hexdigest())
        self.assertEqual(len(digest), 64)

    def test_target_and_version_are_fixed(self):
        self.data["target"] = "x86_64-pc-windows-gnu"
        with self.assertRaises(profile.ProfileError):
            self.load()
        self.data["target"] = profile.TARGET
        self.data["versions"]["llvm"] = "23.1.8"
        with self.assertRaises(profile.ProfileError):
            self.load()

    def test_tool_path_substitution_same_bytes_rejected(self):
        other = self.base / "lld-link.exe"
        other.write_bytes(self.files["lld-link"].read_bytes())
        self.data["files"]["lld-link"]["path"] = str(other)
        with self.assertRaisesRegex(profile.ProfileError, "unexpected tool"):
            self.load()

    def test_reviewed_llvm_digest_is_not_self_approved(self):
        file = self.files["clang-cl"]
        file.write_bytes(b"changed")
        self.data["files"]["clang-cl"]["sha256"] = profile.hash_file(file)
        with self.assertRaisesRegex(profile.ProfileError, "unqualified LLVM"):
            self.load()

    def test_file_tamper_after_admission_rejected(self):
        value = self.load()
        self.files["cargo"].write_bytes(b"changed")
        with self.assertRaisesRegex(profile.ProfileError, "SHA-256 mismatch"):
            value.verify_files()

    def test_local_nuget_pins_reject_path_escape_alias_and_tamper(self):
        self.data["nuget_files"]["../escape.nupkg"] = "0" * 64
        with self.assertRaises(profile.ProfileError):
            self.load()
        del self.data["nuget_files"]["../escape.nupkg"]
        self.data["nuget_files"][self.nuget_rel.upper()] = "0" * 64
        with self.assertRaisesRegex(profile.ProfileError, "duplicate case"):
            self.load()
        del self.data["nuget_files"][self.nuget_rel.upper()]
        self.data["nuget_files"][self.nuget_rel] = "0" * 64
        with self.assertRaisesRegex(profile.ProfileError, "SHA-256 mismatch"):
            self.load()

    def test_local_absolute_paths_required(self):
        self.data["roots"]["llvm_bin"] = "relative"
        with self.assertRaisesRegex(profile.ProfileError, "canonical"):
            self.load()

    def test_environment_uses_only_exact_tools_and_local_restore(self):
        ambient = {"PATH": r"Q:\ambient", "CC": "cl.exe", "CFLAGS": "-malicious",
                   "RUSTFLAGS": "-C linker=link.exe", "NUGET_AUTH_TOKEN": "synthetic",
                   "CARGO_PROFILE_RELEASE_DEBUG": "2", "CARGO_BUILD_TARGET": "wrong"}
        with patch.dict(os.environ, ambient, clear=False):
            before = dict(os.environ)
            e = self.environment()
            self.assertEqual(dict(os.environ), before)
        self.assertNotIn("ambient", e["PATH"].lower())
        for key in ("CC", "CFLAGS", "RUSTFLAGS", "NUGET_AUTH_TOKEN",
                    "CARGO_PROFILE_RELEASE_DEBUG", "CARGO_BUILD_TARGET"):
            self.assertNotIn(key, e)
        for suffix in (profile.TARGET, profile.TARGET.replace("-", "_")):
            self.assertEqual(e[f"CC_{suffix}"], str(self.files["clang-cl"]))
            self.assertEqual(e[f"CXX_{suffix}"], str(self.files["clang-cl"]))
            self.assertEqual(e[f"AR_{suffix}"], str(self.files["llvm-lib"]))
        self.assertEqual(e[f"CFLAGS_{profile.TARGET}"], "--no-default-config")
        self.assertNotIn(f"CFLAGS_{profile.TARGET.replace('-', '_')}", e)
        self.assertEqual(e["CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER"],
                         str(self.files["lld-link"]))
        self.assertEqual(e["CARGO_NET_OFFLINE"], "true")
        self.assertEqual(e["CARGO_BUILD_JOBS"], "2")
        self.assertEqual(e["RestoreSources"], str(self.roots["nuget_cache"]))
        self.assertEqual(e["NUGET_PACKAGES"], e["RestorePackagesPath"])
        self.assertEqual(e["RestoreFallbackFolders"], "")
        self.assertEqual(e["RestoreIgnoreFailedSources"], "false")
        cfg = Path(e["RestoreConfigFile"]).read_text(encoding="utf-8")
        self.assertIn("<clear/>", cfg)
        self.assertNotIn("http://", cfg)
        self.assertNotIn("https://", cfg)
        home = Path(e["USERPROFILE"])
        self.assertEqual(Path(e["LOCALAPPDATA"]), home / "AppData" / "Local")
        self.assertEqual(Path(e["APPDATA"]), home / "AppData" / "Roaming")
        self.assertTrue(Path(e["LOCALAPPDATA"]).is_dir())
        self.assertEqual(e["ProgramFiles"], str(self.roots["program_files"]))

    def test_knownfolder_command_is_exact_and_no_process_spawn(self):
        value = self.load()
        e = profile.build_environment(value, source=self.source, target_dir=self.target,
                                      private_root=self.private)
        argv = profile.known_folder_command(value, e)
        self.assertEqual(argv[:4], [str(self.files["python"]), "-I", "-B", "-c"])
        self.assertEqual(argv[-2:], [e["LOCALAPPDATA"], e["APPDATA"]])
        self.assertIn("SHGetKnownFolderPath", argv[4])
        e["LOCALAPPDATA"] = str(self.roots["program_data"])
        with self.assertRaisesRegex(profile.ProfileError, "Known Folder environment mismatch"):
            profile.known_folder_command(value, e)

    def test_wrong_machine_folder_rejected_before_private_write(self):
        with patch.object(profile, "known_folder", return_value=self.user):
            with self.assertRaisesRegex(profile.ProfileError, "standard Windows directory"):
                self.environment()
        self.assertFalse(any(self.private.iterdir()))

    def test_forbidden_path_fallback_rejected_before_private_write(self):
        (self.roots["git_bin"] / "link.exe").write_bytes(b"synthetic forbidden fallback")
        with self.assertRaisesRegex(profile.ProfileError, "MSVC fallback"):
            self.environment()
        self.assertFalse(any(self.private.iterdir()))

    def test_ambient_ancestor_cargo_config_rejected(self):
        cargo = self.source / ".cargo"
        cargo.mkdir()
        (cargo / "config.toml").write_text('[build]\n', encoding="utf-8")
        with self.assertRaisesRegex(profile.ProfileError, "ancestor Cargo"):
            self.environment()

    def test_source_pins_and_output_overlap_rejected(self):
        (self.source / "rust-toolchain.toml").write_text(
            '[toolchain]\nchannel = "other"\n', encoding="utf-8")
        with self.assertRaisesRegex(profile.ProfileError, "source Rust/.NET"):
            self.environment()
        (self.source / "rust-toolchain.toml").write_text(
            '[toolchain]\nchannel = "1.99.1"\n', encoding="utf-8")
        value = self.load()
        with self.assertRaisesRegex(profile.ProfileError, "overlaps"):
            profile.build_environment(value, source=self.source, target_dir=self.source,
                                      private_root=self.private)

    def test_private_root_must_be_fresh(self):
        (self.private / "prior.txt").write_text("do not overwrite", encoding="utf-8")
        with self.assertRaisesRegex(profile.ProfileError, "fresh and empty"):
            self.environment()
        self.assertEqual((self.private / "prior.txt").read_text(), "do not overwrite")


if __name__ == "__main__":
    unittest.main()
