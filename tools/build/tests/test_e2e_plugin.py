"""Tests for E2E plugin-root resolution (no server or dotnet required)."""

from __future__ import annotations

import sys
import re
import hashlib
import io
import json
import os
import subprocess
import zipfile
import tempfile
import unittest
from unittest.mock import patch
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import e2e_plugin  # noqa: E402


class TestPluginSdkPin(unittest.TestCase):
    def test_temporary_scaffold_receives_exact_pin_and_probes_its_own_cwd(self):
        with tempfile.TemporaryDirectory() as tmp:
            plugin = Path(tmp) / "plugin"
            plugin.mkdir()
            env = {"PATH": "selected-dotnet"}
            with patch.object(e2e_plugin, "probe_version", return_value="8.0.428") as probe:
                self.assertEqual(e2e_plugin.pin_test_plugin_sdk(plugin, "dotnet", env), "8.0.428")
                probe.assert_called_once_with("dotnet", plugin, env)
            self.assertEqual((plugin / "global.json").read_bytes(), e2e_plugin.BUILD_SDK_PIN.read_bytes())

    def test_existing_temporary_pin_is_not_overwritten(self):
        with tempfile.TemporaryDirectory() as tmp:
            plugin = Path(tmp)
            pin = plugin / "global.json"
            pin.write_bytes(b"existing pin")
            with patch.object(e2e_plugin, "probe_version") as probe:
                with self.assertRaises(SystemExit):
                    e2e_plugin.pin_test_plugin_sdk(plugin, "dotnet", {})
                probe.assert_not_called()
            self.assertEqual(pin.read_bytes(), b"existing pin")


class PluginRootTests(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self._tmp.cleanup)
        self.install = Path(self._tmp.name) / "install"
        (self.install / "AppData").mkdir(parents=True)
        self.app_config = self.install / "AppData" / "SLForge" / "slforge.toml"

    def write_legacy(self, text: str) -> None:
        (self.install / "slrusted.toml").write_text(text, encoding="utf-8")

    def write_app(self, text: str) -> None:
        self.app_config.parent.mkdir(parents=True, exist_ok=True)
        self.app_config.write_text(text, encoding="utf-8")
        self.write_legacy("[slforge]\nenabled = true\n")

    def resolve(self, port: int = 7777) -> Path:
        return e2e_plugin.plugin_root_from_config(self.install, port)[0].resolve()

    def test_relative_legacy_custom_plugins_scope_is_rejected(self) -> None:
        self.write_legacy('[slforge]\nenabled = true\nplugins = "slforge/plugins"\n')
        with self.assertRaisesRegex(SystemExit, "relative legacy"):
            self.resolve()

    def test_absolute_legacy_custom_scope_is_not_relocated_silently(self) -> None:
        inside = (self.install / "slforge" / "plugins").as_posix()
        self.write_legacy(f'[slforge]\nenabled = true\nplugins = "{inside}"\n')
        with self.assertRaisesRegex(SystemExit, "not relocatable"):
            self.resolve()

    def test_absolute_app_scope_is_not_relocated_silently(self) -> None:
        inside = (self.install / "AppData" / "SLForge" / "plugins").as_posix()
        self.write_app(f'enabled = true\nplugins = "{inside}"\n')
        with self.assertRaisesRegex(SystemExit, "not relocatable"):
            self.resolve()

    def test_legacy_without_plugins_uses_port_scope(self) -> None:
        self.write_legacy("[slforge]\nenabled = true\n")
        self.assertEqual(self.resolve(7778), (self.install / "AppData" / "SLForge" / "plugins" / "7778").resolve())

    def test_app_config_without_plugins_uses_port_scope(self) -> None:
        self.write_app("enabled = true\n")
        self.assertEqual(self.resolve(7778), (self.install / "AppData" / "SLForge" / "plugins" / "7778").resolve())

    def test_app_config_plugins_is_relative_to_slforge_root(self) -> None:
        self.write_app('enabled = true\nplugins = "experimental"\n')
        self.assertEqual(self.resolve(), (self.install / "AppData" / "SLForge" / "experimental").resolve())

    def test_legacy_disabled_is_rejected(self) -> None:
        self.write_legacy("[slforge]\nenabled = false\n")
        with self.assertRaises(SystemExit):
            e2e_plugin.plugin_root_from_config(self.install, 7777)

    def test_app_disabled_is_rejected(self) -> None:
        self.write_app("enabled = false\n")
        with self.assertRaises(SystemExit):
            e2e_plugin.plugin_root_from_config(self.install, 7777)

    def test_legacy_root_must_stay_inside_install(self) -> None:
        self.write_legacy('[slforge]\nenabled = true\nplugins = "../outside"\n')
        with self.assertRaises(SystemExit):
            e2e_plugin.plugin_root_from_config(self.install, 7777)

    def test_app_root_must_stay_inside_install(self) -> None:
        self.write_app('enabled = true\nplugins = "../../../outside"\n')
        with self.assertRaises(SystemExit):
            e2e_plugin.plugin_root_from_config(self.install, 7777)

    def test_absolute_legacy_root_outside_install_is_rejected(self) -> None:
        outside = (Path(self._tmp.name) / "outside").as_posix()
        self.write_legacy(f'[slforge]\nenabled = true\nplugins = "{outside}"\n')
        with self.assertRaises(SystemExit):
            e2e_plugin.plugin_root_from_config(self.install, 7777)


class CleanPluginFilesTests(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self._tmp.cleanup)
        self.install = Path(self._tmp.name) / "install"
        self.scope = self.install / "AppData" / "SLForge" / "plugins" / "7777"
        self.scope.mkdir(parents=True)
        documentation = self.install / "slforge" / "plugins"
        documentation.mkdir(parents=True)
        self.marker = documentation / "README.md"
        # Literal package.py output, not copied from the tested constant.
        self.marker.write_bytes(
            b"# SLForge plugins\n\n"
            b"This directory is documentation only, not a managed plugin scope.\n"
            b"For the default launcher, install plugin packages (plugin.json + assemblies)\n"
            b"in AppData/SLForge/plugins/global or AppData/SLForge/plugins/<port>.\n"
            b"With a custom app data directory, use its SLForge/plugins scopes instead.\n"
            b"No plugins are shipped in a fresh server kit.\n"
        )

    def test_exact_packaged_marker_does_not_make_install_dirty(self) -> None:
        self.assertEqual(e2e_plugin.unexpected_plugin_files(self.install, self.scope), [])

    def test_modified_marker_is_not_an_exception(self) -> None:
        self.marker.write_bytes(b"not the shipped marker")
        self.assertEqual(e2e_plugin.unexpected_plugin_files(self.install, self.scope), [self.marker])

    def test_documentation_directory_is_scanned_even_with_default_scope(self) -> None:
        dirty = self.marker.parent / "unexpected.dll"
        dirty.write_bytes(b"not a marker")
        self.assertEqual(e2e_plugin.unexpected_plugin_files(self.install, self.scope), [dirty])

    def test_old_scope_marker_is_not_a_valid_documentation_marker(self) -> None:
        self.marker.write_bytes(b"# SLForge plugins\n\nInstall plugin packages (plugin.json + assemblies) in this directory.\nThis directory is empty in a fresh server kit.\n")
        self.assertEqual(e2e_plugin.unexpected_plugin_files(self.install, self.scope), [self.marker])

    def test_nested_readme_and_plugin_manifest_are_rejected(self) -> None:
        nested = self.scope / "plugin"
        nested.mkdir()
        readme = nested / "README.md"
        manifest = nested / "plugin.json"
        readme.write_bytes(self.marker.read_bytes())
        manifest.write_text("{}", encoding="utf-8")
        self.assertEqual(set(e2e_plugin.unexpected_plugin_files(self.install, self.scope)), {readme, manifest})

    def test_default_root_is_still_checked(self) -> None:
        default_scope = self.install / "AppData" / "SLForge" / "plugins" / "global"
        default_scope.mkdir(parents=True)
        entry = default_scope / "unexpected.dll"
        entry.write_bytes(b"fixture")
        self.assertEqual(e2e_plugin.unexpected_plugin_files(self.install, self.scope), [entry])


class CommandEvidenceTests(unittest.TestCase):
    timestamp = "[2026-12-24 09:21:20.241 +03:00] "

    def test_list_requires_exact_generation_row(self) -> None:
        self.assertEqual(e2e_plugin.roster_generation(self.timestamp + "SLForge: e2e.hello generation=8\n", "e2e.hello"), 8)
        for text in (
            "slforge list\n[SLForge:e2e.hello] INFO: enabled\n",
            "SLForge: e2e.hello-extra generation=8\n",
            "SLForge: e2eXhello generation=8\n",
            "SLForge: e2e.hello generation=0\n",
        ):
            with self.subTest(text=text):
                self.assertIsNone(e2e_plugin.roster_generation(text, "e2e.hello"))

    def test_single_plugin_list_rejects_duplicate_and_unexpected_generation_rows(self) -> None:
        row = "SLForge: e2e.hello generation=8\n"
        self.assertEqual(e2e_plugin.single_plugin_generation(row, "e2e.hello"), 8)
        self.assertIsNone(e2e_plugin.single_plugin_generation(row + "SLForge: e2e.hello generation=7\n", "e2e.hello"))
        self.assertIsNone(e2e_plugin.single_plugin_generation(row + "SLForge: other generation=9\n", "e2e.hello"))

    def test_info_requires_generation_and_its_dependency_line(self) -> None:
        generation = self.timestamp + "SLForge: e2e.hello generation=8\r\n"
        self.assertEqual(e2e_plugin.roster_generation(generation + self.timestamp + "SLForge: dependencies=\r\n", "e2e.hello", []), 8)
        self.assertIsNone(e2e_plugin.roster_generation(generation, "e2e.hello", []))
        self.assertIsNone(e2e_plugin.roster_generation(generation + "SLForge: dependencies=unexpected\n", "e2e.hello", []))
        self.assertIsNone(e2e_plugin.roster_generation("SLForge: dependencies=\n" + generation, "e2e.hello", []))

    def test_public_reply_must_be_exact_message(self) -> None:
        self.assertTrue(e2e_plugin.has_message(self.timestamp + "Hello, e2e!\n", "Hello, e2e!"))
        self.assertFalse(e2e_plugin.has_message("Command failed: expected Hello, e2e!\n", "Hello, e2e!"))
        self.assertFalse(e2e_plugin.has_message(self.timestamp + "Hello World!\n", "Hello, e2e!"))

    def test_native_command_observes_only_new_complete_lines(self) -> None:
        class ExitedProcess:
            @staticmethod
            def poll() -> int:
                return 0

        with tempfile.TemporaryDirectory() as directory:
            log = Path(directory) / "console.log"
            startup = b"SLForge: e2e.hello generation=1\n"
            log.write_bytes(startup + b"SLForge: e2e.hello generation=2")
            predicate = lambda text: e2e_plugin.roster_generation(text, "e2e.hello") is not None
            self.assertIsNone(e2e_plugin.wait_for_output(log, len(startup), predicate, 1, ExitedProcess()))
            log.write_bytes(startup + b"SLForge: e2e.hello generation=2\n")
            observed = e2e_plugin.wait_for_output(log, len(startup), predicate, 1, ExitedProcess())
            self.assertEqual(e2e_plugin.roster_generation(observed or "", "e2e.hello"), 2)
            self.assertNotIn("generation=1", observed or "")

    def test_final_pass_requires_every_command_and_a_normal_exit(self) -> None:
        keys = ("started", "plugin_load_line", "plugin_enabled_log", "greenfield_start_complete",
                "listed", "info", "hello_reply", "unloaded", "empty_roster", "quit_sent", "clean_shutdown",
                "explicit_load", "loaded_info", "loaded_hello", "explicit_reload", "reloaded_info", "reloaded_hello",
                "final_unloaded", "final_empty_roster", "package_validated", "plugin_installed_from_archive")
        accepted = dict.fromkeys(keys, True)
        accepted.update(exit_code=0, forced_kill=False, command_error=None, startup_state="started", startup_error=None,
                        listed_generation=1, loaded_generation=2, reloaded_generation=3,
                        private_runtime_required=False)
        self.assertTrue(e2e_plugin.e2e_passed(accepted))
        for key in keys:
            with self.subTest(key=key):
                self.assertFalse(e2e_plugin.e2e_passed(dict(accepted, **{key: False})))
                missing = dict(accepted)
                del missing[key]
                self.assertFalse(e2e_plugin.e2e_passed(missing))
        for invalid in (dict(exit_code=1), dict(forced_kill=True), dict(command_error="broken pipe"),
                        dict(startup_state="disabled"), dict(startup_error="host disabled"),
                        dict(loaded_generation=1), dict(reloaded_generation=2), dict(loaded_generation=None)):
            with self.subTest(invalid=invalid):
                self.assertFalse(e2e_plugin.e2e_passed(dict(accepted, **invalid)))
        for key in ("exit_code", "forced_kill", "command_error", "startup_state", "startup_error",
                    "listed_generation", "loaded_generation", "reloaded_generation", "private_runtime_required"):
            missing = dict(accepted)
            del missing[key]
            self.assertFalse(e2e_plugin.e2e_passed(missing))


class PrivateRuntimeEvidenceTests(unittest.TestCase):
    def setUp(self) -> None:
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name).resolve()
        self.install = self.root / "install"
        self.install.mkdir()
        self.config = self.install / "slrusted.toml"
        self.config.write_text("[slforge]\nenabled=true\n", encoding="utf-8")

    def test_installed_fdd_unchanged_and_partial_private_configuration_refused(self) -> None:
        helper = e2e_plugin.private_e2e_runtime
        self.assertIsNone(helper.expected_modules(self.install, "win-x64"))
        self.config.write_text('[slforge]\nenabled=true\ndotnet_root="slforge/dotnet"\n', encoding="utf-8")
        with self.assertRaisesRegex(SystemExit, "shipped explicit relative dotnet_root"):
            helper.expected_modules(self.install, "win-x64")
        self.config.write_text("[slforge]\nenabled=true\n", encoding="utf-8")
        (self.install / "slforge" / "dotnet").mkdir(parents=True)
        with self.assertRaisesRegex(SystemExit, "shipped explicit relative dotnet_root"):
            helper.expected_modules(self.install, "win-x64")

    def test_private_paths_bound_to_copied_kit_and_existing_verifier(self) -> None:
        helper = e2e_plugin.private_e2e_runtime
        self.config.write_text('[slforge]\nenabled=true\ndotnet_root="slforge/dotnet"\n', encoding="utf-8")
        root = self.install / "slforge" / "dotnet"
        paths = {
            "hostfxr.dll": root / "host/fxr/8.0.34/hostfxr.dll",
            "hostpolicy.dll": root / "shared/Microsoft.NETCore.App/8.0.34/hostpolicy.dll",
            "coreclr.dll": root / "shared/Microsoft.NETCore.App/8.0.34/coreclr.dll",
        }
        for path in paths.values():
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(b"synthetic path only; not executable")
        summary = {"version": "8.0.34"}
        (self.install / "release-manifest.json").write_text(json.dumps({
            "slforge": {"private_dotnet": summary, "runtime": {"required_runtime": {"version": "8.0.0"}}}}),
            encoding="utf-8")
        sys.path.insert(0, str(Path(e2e_plugin.__file__).resolve().parents[1] / "release"))
        import private_runtime
        with patch.object(private_runtime, "verify_runtime") as verify:
            self.assertEqual(helper.expected_modules(self.install, "win-x64"),
                             {name: path.resolve() for name, path in paths.items()})
            verify.assert_called_once_with(self.install, summary, "win-x64", "8.0.0")
        # A copied config with no runtime selection cannot be accepted by the E2E.
        self.config.write_text("[slforge]\nenabled=true\n", encoding="utf-8")
        with self.assertRaisesRegex(SystemExit, "shipped explicit relative dotnet_root"):
            helper.expected_modules(self.install, "win-x64")

    @unittest.skipUnless(os.name == "nt", "Windows local-drive module path identity")
    def test_windows_extended_drive_spelling_preserves_exact_module_identity(self) -> None:
        helper = e2e_plugin.private_e2e_runtime
        root = self.root / "server-install" / "slforge" / "dotnet"
        expected = {
            "hostfxr.dll": root / "host/fxr/8.0.34/hostfxr.dll",
            "hostpolicy.dll": root / "shared/Microsoft.NETCore.App/8.0.34/hostpolicy.dll",
            "coreclr.dll": root / "shared/Microsoft.NETCore.App/8.0.34/coreclr.dll",
        }
        for path in expected.values():
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(b"fixture path identity, not executable")
        expected = {name: path.resolve(strict=True) for name, path in expected.items()}
        actual = {name: ["\\\\?\\" + str(path)] for name, path in expected.items()}
        self.assertTrue(helper.matches_private_paths(actual, expected))
        first = "hostfxr.dll"
        source = expected[first]

        foreign = self.root / "foreign" / first
        foreign.parent.mkdir()
        foreign.write_bytes(source.read_bytes())
        alias = self.root / "hardlink" / first
        alias.parent.mkdir()
        os.link(source, alias)
        self.assertTrue(source.samefile(alias))
        failures = (
            str(foreign), str(alias), "\\\\?\\" + str(alias), str(source) + " (deleted)",
            "\\\\?\\" + str(source.parent / "missing.dll"),
            str(source.parent / ".." / source.parent.name / source.name),
            r"\\?\UNC\server\share\hostfxr.dll", r"\\.\D:\other\hostfxr.dll",
            r"\\server\share\hostfxr.dll", r"\??\D:\other\hostfxr.dll", "hostfxr.dll",
        )
        for path in failures:
            with self.subTest(path=path):
                self.assertFalse(helper.matches_private_paths(dict(actual, **{first: [path]}), expected))
        source.unlink()
        self.assertFalse(helper.matches_private_paths(actual, expected))

    def test_native_map_parser_deduplicates_segments_and_refuses_deleted_libraries(self) -> None:
        helper = e2e_plugin.private_e2e_runtime
        names = helper.module_names("linux-x64")
        text = ("7f-a r-xp 0000 00:01 1 /private root/host/libhostfxr.so\n"
                "7a-b r--p 0000 00:01 1 /private root/host/libhostfxr.so\n"
                "7c-d rw-p 0000 00:00 0 [heap]\n"
                "7d-e r-xp 0000 00:01 2 /private root/framework/libcoreclr.so\n")
        self.assertEqual(helper.linux_module_paths(text, names), {
            "libhostfxr.so": {"/private root/host/libhostfxr.so"},
            "libhostpolicy.so": set(),
            "libcoreclr.so": {"/private root/framework/libcoreclr.so"},
        })
        with self.assertRaisesRegex(OSError, "invalid mapped runtime library"):
            helper.linux_module_paths(text + "7e-f r-xp 0 00:01 3 /old/libhostpolicy.so (deleted)\n", names)

    def test_missing_root_control_copies_everything_except_runtime_and_owns_quit(self) -> None:
        # Plumbing control only: no server process or CLR is created here.
        self.config.write_text('[slforge]\nenabled=true\ndotnet_root="slforge/dotnet"\n', encoding="utf-8")
        (self.install / "slrusted.exe").write_bytes(b"synthetic executable bytes")
        (self.install / "release-manifest.json").write_text("{}", encoding="utf-8")
        slforge = self.install / "slforge"
        runtime = slforge / "dotnet"
        runtime.mkdir(parents=True)
        (runtime / "private-file").write_bytes(b"synthetic runtime bytes")
        (slforge / "dotnet-manifest.json").write_text("{}", encoding="utf-8")
        data = self.root / "data"
        out = self.root / "out"
        data.mkdir()
        out.mkdir()
        class OwnedProcess:
            pid = 123
            returncode = None
            def __init__(self):
                self.stdin = io.BytesIO()
            def poll(self):
                return self.returncode
            def wait(self, timeout=None):
                self.returncode = 0
            def kill(self):
                raise AssertionError("normal negative quit must not need kill")
        process = OwnedProcess()
        names = e2e_plugin.private_e2e_runtime.module_names("win-x64")
        with patch.object(e2e_plugin.subprocess, "Popen", return_value=process) as launch, \
             patch.object(e2e_plugin, "wait_for_startup",
                          return_value=("disabled", "SLForge disabled: private .NET root unavailable: missing")), \
             patch.object(e2e_plugin.private_e2e_runtime, "observe_modules",
                          return_value={name: [] for name in names}):
            result = e2e_plugin.private_missing_root_control(
                self.install, out, "slrusted.exe", 7777, data, {}, 1, "win-x64")
        self.assertTrue(e2e_plugin.private_e2e_runtime.missing_root_passed(result, "win-x64"))
        copy = out / "private-missing-root-install"
        self.assertFalse((copy / "slforge" / "dotnet").exists())
        self.assertTrue((runtime / "private-file").exists())
        self.assertEqual((copy / "slrusted.toml").read_bytes(), self.config.read_bytes())
        self.assertEqual(process.stdin.getvalue(), b"quit\n")
        launch.assert_called_once()
        command = launch.call_args.args[0]
        self.assertIn("--offline", command)
        self.assertEqual(command[command.index("--bind") + 1], "127.0.0.1")
        self.assertEqual(launch.call_args.kwargs["cwd"], str(copy))


    def test_private_gate_and_exact_path_matching_fail_closed(self) -> None:
        helper = e2e_plugin.private_e2e_runtime
        rid = "win-x64"
        expected = {name: self.root / "private" / name for name in helper.module_names(rid)}
        for path in expected.values():
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(b"synthetic module identity")
        actual = {name: [str(path)] for name, path in expected.items()}
        self.assertTrue(helper.matches_private_paths(actual, expected))
        first = next(iter(expected))
        self.assertFalse(helper.matches_private_paths(dict(actual, **{first: [str(self.root / "global" / first)]}), expected))
        self.assertFalse(helper.matches_private_paths(dict(actual, **{first: actual[first] * 2}), expected))
        self.assertFalse(helper.matches_private_paths({k: v for k, v in actual.items() if k != first}, expected))

        negative = {
            "missing_root": True, "startup_state": "disabled",
            "startup_error": "SLForge disabled: private .NET root unavailable: missing",
            "modules": {name: [] for name in expected}, "module_error": None, "command_error": None,
            "greenfield_started": False, "quit_sent": True, "forced_kill": False, "exit_code": 0,
        }
        self.assertTrue(helper.missing_root_passed(negative, rid))
        for key in negative:
            self.assertFalse(helper.missing_root_passed({k: v for k, v in negative.items() if k != key}, rid))
        self.assertFalse(helper.missing_root_passed(dict(negative, modules=actual), rid))
        self.assertFalse(helper.missing_root_passed(dict(negative, startup_error="SLForge disabled: another reason"), rid))
        self.assertFalse(helper.missing_root_passed(dict(negative, forced_kill=True), rid))
        self.assertFalse(helper.missing_root_passed(dict(negative, greenfield_started=True), rid))

        results = {
            "private_runtime_required": True, "rid": rid,
            "private_runtime_expected": {name: str(path) for name, path in expected.items()},
            "private_runtime_modules": actual, "private_runtime_modules_verified": True,
            "private_runtime_module_error": None, "private_runtime_missing_root": negative,
        }
        # The existing lifecycle test independently verifies every preexisting required marker.
        # This control isolates the new private-only acceptance conditions without running a server.
        with patch.object(e2e_plugin, "lifecycle_passed", return_value=True):
            self.assertTrue(e2e_plugin.e2e_passed(results))
            for key in ("private_runtime_expected", "private_runtime_modules", "private_runtime_modules_verified",
                        "private_runtime_module_error", "private_runtime_missing_root", "rid", "private_runtime_required"):
                with self.subTest(key=key):
                    self.assertFalse(e2e_plugin.e2e_passed({k: v for k, v in results.items() if k != key}))
            self.assertFalse(e2e_plugin.e2e_passed(dict(results, private_runtime_missing_root={"setup_error": "failed"})))
            self.assertFalse(e2e_plugin.e2e_passed(dict(results, private_runtime_modules=dict(actual, **{first: []}))))
            self.assertFalse(e2e_plugin.e2e_passed(dict(results, private_runtime_module_error="access denied")))


class UnloadEvidenceTests(unittest.TestCase):
    disabled = "[SLForge:e2e.hello] INFO: Goodbye from e2e.hello.\n"
    retired = "[2026-12-24 09:23:09.730 +03:00] SLForge: Greenfield plugin 'e2e.hello' retired\n"
    empty = "[2026-12-24 09:23:10.111 +03:00] SLForge: No active plugins.\n"
    active = "[2026-12-24 09:23:10.111 +03:00] SLForge: e2e.hello generation=8\n"
    failure = "SLForge: unload failed or retirement is incomplete; the plugin may already be inactive\n"

    def run_mock(self, outputs: list[str]) -> tuple[tuple[bool, bool], list[str]]:
        sent = []
        def observe(command, predicate):
            sent.append(command)
            output = outputs[len(sent)-1]
            return output if predicate(output) else None
        return e2e_plugin.verify_unload(observe, "e2e.hello"), sent

    def test_retirement_and_fresh_empty_list_both_required(self) -> None:
        result, sent = self.run_mock([self.disabled + self.retired, self.empty])
        self.assertEqual(result, (True, True))
        self.assertEqual(sent, ["slforge unload e2e.hello", "slforge list"])

    def test_failed_or_incomplete_retirement_never_promoted_by_empty_list(self) -> None:
        for output in (self.failure, self.disabled, self.retired,
                       self.retired + self.disabled, self.disabled + self.retired + self.failure):
            with self.subTest(output=output):
                result, sent = self.run_mock([output, self.empty])
                self.assertEqual(result, (False, False))
                self.assertEqual(sent, ["slforge unload e2e.hello"])

    def test_absence_requires_fresh_positive_empty_marker_without_active_row(self) -> None:
        for output in (self.active, "", "slforge list\n", self.active + self.empty,
                       self.empty + self.active, self.empty.replace("No active plugins.", "No active plugins?") ):
            with self.subTest(output=output):
                result, sent = self.run_mock([self.disabled + self.retired, output])
                self.assertEqual(result, (True, False))
                self.assertEqual(sent, ["slforge unload e2e.hello", "slforge list"])

    def test_stale_retirement_and_empty_list_before_offset_cannot_pass(self) -> None:
        class ExitedProcess:
            @staticmethod
            def poll() -> int:
                return 0

        with tempfile.TemporaryDirectory() as directory:
            log = Path(directory) / "console.log"
            stale = (self.disabled + self.retired + self.empty).encode("utf-8")
            log.write_bytes(stale + self.failure.encode("utf-8"))
            self.assertIsNone(e2e_plugin.wait_for_output(log, len(stale),
                lambda text: e2e_plugin.unload_confirmed(text, "e2e.hello"), 1, ExitedProcess()))
            log.write_bytes(stale + self.active.encode("utf-8"))
            self.assertIsNone(e2e_plugin.wait_for_output(log, len(stale), e2e_plugin.empty_plugin_roster,
                                                        1, ExitedProcess()))


class StartupEvidenceTests(unittest.TestCase):
    disabled = "[2026-12-24 11:05:00.001 +03:00] SLForge disabled: Arguments to hostpolicy are invalid.\n"
    started = "[2026-12-24 11:05:00.001 +03:00] SLForge: greenfield startup complete; managed routes: 82\n"

    class Running:
        @staticmethod
        def poll() -> None:
            return None

    class Exited:
        @staticmethod
        def poll() -> int:
            return 7

    def test_exact_disabled_terminates_wait_immediately_while_server_is_live(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            log = Path(directory) / "console.log"
            log.write_text(self.disabled + "listening on loopback\n", encoding="utf-8")
            with patch.object(e2e_plugin.time, "sleep", side_effect=AssertionError("unexpected wait")):
                outcome = e2e_plugin.wait_for_startup(log, 240, self.Running())
            self.assertEqual(outcome, ("disabled", "SLForge disabled: Arguments to hostpolicy are invalid."))
            self.assertTrue(e2e_plugin.should_request_quit(outcome[0], None))
            self.assertFalse(e2e_plugin.should_request_quit(outcome[0], 0))

    def test_broad_error_and_plugin_log_are_not_terminal(self) -> None:
        self.assertIsNone(e2e_plugin.startup_output("Warning: hostpolicy may be invalid\n"))
        self.assertIsNone(e2e_plugin.startup_output("[SLForge:plugin] INFO: SLForge disabled: not authoritative\n"))
        self.assertIsNone(e2e_plugin.startup_output("SLForge disabled: \n"))
        self.assertEqual(e2e_plugin.startup_output("Warning: ordinary startup warning\n" + self.started), ("started", None))
        self.assertEqual(e2e_plugin.startup_output(self.started + self.disabled)[0], "disabled")

    def test_actual_process_exit_and_timeout_remain_distinct(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            log = Path(directory) / "console.log"
            log.write_text("ordinary diagnostic\n", encoding="utf-8")
            self.assertEqual(e2e_plugin.wait_for_startup(log, 240, self.Exited()),
                             ("exited", "server exited before Greenfield startup; exit 7"))
            self.assertEqual(e2e_plugin.wait_for_startup(log, 0, self.Running())[0], "timeout")
            self.assertFalse(e2e_plugin.should_request_quit("exited", 7))
            self.assertFalse(e2e_plugin.should_request_quit("timeout", None))

    def test_incomplete_terminal_line_does_not_count_until_completed(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            log = Path(directory) / "console.log"
            log.write_bytes(self.disabled.rstrip("\n").encode("utf-8"))
            self.assertEqual(e2e_plugin.wait_for_startup(log, 0, self.Running())[0], "timeout")
            log.write_bytes(self.disabled.encode("utf-8"))
            self.assertEqual(e2e_plugin.wait_for_startup(log, 0, self.Running())[0], "disabled")
            log.write_bytes(self.started.encode("utf-8"))
            self.assertEqual(e2e_plugin.wait_for_startup(log, 0, self.Running()), ("started", None))
            self.assertTrue(e2e_plugin.should_request_quit("started", None))


class OperatorCycleTests(unittest.TestCase):
    plugin_id = "e2e.hello"
    on = "[SLForge:e2e.hello] INFO: Hello from e2e.hello!\n"
    off = "[SLForge:e2e.hello] INFO: Goodbye from e2e.hello.\n"
    ack = "SLForge: Greenfield plugin 'e2e.hello' "

    @staticmethod
    def list_row(generation):
        return f"SLForge: e2e.hello generation={generation}\n"

    def valid_outputs(self):
        return [self.on + self.ack + "loaded\n", self.list_row(2), self.list_row(2) + "SLForge: dependencies=\n",
                "Hello, e2e!\n", self.off + self.on + self.ack + "reloaded\n", self.list_row(3),
                self.list_row(3) + "SLForge: dependencies=\n", "Hello, e2e!\n", self.off + self.ack + "retired\n",
                "SLForge: No active plugins.\n"]

    def run_mock(self, outputs):
        sent = []
        def observe(command, predicate):
            sent.append(command)
            output = outputs[len(sent)-1]
            return output if predicate(output) else None
        return e2e_plugin.verify_operator_cycle(observe, self.plugin_id, [], 1), sent

    def test_explicit_load_reload_and_final_retirement_are_distinct(self):
        result, sent = self.run_mock(self.valid_outputs())
        self.assertEqual(sent, ["slforge load e2e.hello", "slforge list", "slforge info e2e.hello", "slforge-sdk-hello e2e",
                               "slforge reload e2e.hello", "slforge list", "slforge info e2e.hello", "slforge-sdk-hello e2e",
                               "slforge unload e2e.hello", "slforge list"])
        self.assertEqual((result["loaded_generation"], result["reloaded_generation"]), (2, 3))
        self.assertTrue(all(result.values()))

    def test_transition_ack_requires_correct_order_and_exact_plugin(self):
        for action, output in (("loaded", self.ack + "loaded\n"),
                               ("loaded", self.on + self.ack + "reloaded\n"),
                               ("loaded", self.on + "SLForge: load failed or retirement is incomplete\n"),
                               ("reloaded", self.on + self.off + self.ack + "reloaded\n"),
                               ("reloaded", self.off + self.on + "SLForge: Greenfield plugin 'other' reloaded\n")):
            with self.subTest(action=action, output=output):
                self.assertFalse(e2e_plugin.lifecycle_transition(output, self.plugin_id, action))

    def test_failed_or_stale_generation_stops_operator_cycle(self):
        for index, bad_output in ((0, "SLForge: load failed or retirement is incomplete\n"),
                                  (1, self.list_row(1)),
                                  (2, self.list_row(1) + "SLForge: dependencies=\n"),
                                  (3, "Command hello does not exist!\n"),
                                  (4, "SLForge: reload failed or retirement is incomplete\n"),
                                  (5, self.list_row(2)),
                                  (6, self.list_row(2) + "SLForge: dependencies=\n"),
                                  (7, "Command hello does not exist!\n"),
                                  (8, self.ack + "retired\n"),
                                  (9, self.list_row(3))):
            with self.subTest(index=index):
                outputs = self.valid_outputs()
                outputs[index] = bad_output
                result, sent = self.run_mock(outputs)
                self.assertEqual(len(sent), index+1)
                self.assertFalse(result["final_empty_roster"])


class BuiltInCommandCollisionTests(unittest.TestCase):
    def test_scaffold_command_matches_e2e_and_is_not_builtin_hello(self):
        repo = Path(__file__).resolve().parents[3]
        scaffold = (repo / "templates/plugins/hello-world/Plugin.cs").read_text(encoding="utf-8")
        builtin = (repo / "crates/sl-game/src/admin/commands/shared.rs").read_text(encoding="utf-8")
        registrations = re.findall(r'Commands\.RegisterPublic\("([^"]+)"', scaffold)
        builtins = re.findall(r'CommandDef::new\("([^"]+)"', builtin)
        # Source evidence for the actual collision, not a claim of runtime execution.
        self.assertIn("hello", builtins)
        self.assertIn('"Hello World!".to_owned()', builtin)
        self.assertEqual(registrations, [e2e_plugin.HELLO_COMMAND])
        self.assertNotIn(e2e_plugin.HELLO_COMMAND, builtins)
        self.assertEqual(e2e_plugin.HELLO_COMMAND, "slforge-sdk-hello")
        self.assertIn('return $"Hello, {target}!";', scaffold)


class PluginArchiveInstallationTests(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self._tmp.cleanup)
        self.work = Path(self._tmp.name)
        self.stage = self.work / "stage"
        self.stage.mkdir()
        self.manifest = {"id": "e2e.hello", "entryAssembly": "Example.dll", "entryType": "Example.Plugin",
                         "apiVersion": 2, "dependencies": [], "sharedAssemblies": []}
        (self.stage / "plugin.json").write_text(json.dumps(self.manifest), encoding="utf-8")
        (self.stage / "Example.dll").write_bytes(b"synthetic DLL bytes, never loaded")
        self.archive = self.work / "example.sfpkg"
        self.target = self.work / "install" / "e2e.hello"
        cli = Path(__file__).resolve().parents[3] / "tools/slforge-cli/slforge.py"
        self.packed = json.loads(subprocess.run(
            [sys.executable, "-I", str(cli), "pack", str(self.stage), "--out", str(self.archive), "--json"],
            capture_output=True, text=True, check=True).stdout)
        self.validated = json.loads(subprocess.run(
            [sys.executable, "-I", str(cli), "validate", str(self.archive), "--json"],
            capture_output=True, text=True, check=True).stdout)

    def install(self):
        return e2e_plugin.install_plugin_archive(self.archive, self.stage, self.target, self.manifest,
                                                 self.packed, self.validated)

    def test_existing_cli_pack_validate_and_fresh_archive_install(self):
        self.assertEqual(self.install(), self.packed["archiveSha256"])
        self.assertEqual({p.name: p.read_bytes() for p in self.target.iterdir()},
                         {p.name: p.read_bytes() for p in self.stage.iterdir()})
        with self.assertRaisesRegex(SystemExit, "already exists"):
            self.install()

    def test_bad_validation_is_not_installable(self):
        self.validated["valid"] = False
        with self.assertRaisesRegex(SystemExit, "archive validation"):
            self.install()
        self.assertFalse(self.target.exists())

    def test_changed_archive_after_cli_receipt_is_not_installable(self):
        self.archive.write_bytes(self.archive.read_bytes() + b"changed")
        with self.assertRaisesRegex(SystemExit, "archive SHA-256"):
            self.install()
        self.assertFalse(self.target.exists())

    def test_archive_payload_cannot_be_substituted_even_with_updated_outer_hash(self):
        with zipfile.ZipFile(self.archive, "w") as bundle:
            bundle.writestr("plugin.json", (self.stage / "plugin.json").read_bytes())
            bundle.writestr("Example.dll", b"different bytes")
        self.packed["archiveSha256"] = hashlib.sha256(self.archive.read_bytes()).hexdigest()
        with self.assertRaisesRegex(SystemExit, "member bytes"):
            self.install()
        self.assertFalse(self.target.exists())


if __name__ == "__main__":
    unittest.main()
