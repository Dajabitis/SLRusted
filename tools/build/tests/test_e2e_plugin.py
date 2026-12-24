"""Tests for E2E plugin-root resolution (no server or dotnet required)."""

from __future__ import annotations

import sys
import tempfile
import unittest
from unittest.mock import patch
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import e2e_plugin  # noqa: E402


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

    def test_shipped_legacy_plugins_scope_is_single_flat_root(self) -> None:
        self.write_legacy('[slforge]\nenabled = true\nplugins = "slforge/plugins"\n')
        self.assertEqual(self.resolve(), (self.install / "slforge" / "plugins").resolve())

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
        self.scope = self.install / "slforge" / "plugins"
        self.scope.mkdir(parents=True)
        self.marker = self.scope / "README.md"
        # Literal package.py output, not copied from the tested constant.
        self.marker.write_bytes(
            b"# SLForge plugins\n\n"
            b"Install plugin packages (plugin.json + assemblies) in this directory.\n"
            b"This directory is empty in a fresh server kit.\n"
        )

    def test_exact_packaged_marker_does_not_make_install_dirty(self) -> None:
        self.assertEqual(e2e_plugin.unexpected_plugin_files(self.install, self.scope), [])

    def test_modified_marker_is_not_an_exception(self) -> None:
        self.marker.write_bytes(b"not the shipped marker")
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
        default_scope = self.install / "AppData" / "SLForge" / "plugins" / "7777"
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

    def test_info_requires_generation_and_its_dependency_line(self) -> None:
        generation = self.timestamp + "SLForge: e2e.hello generation=8\r\n"
        self.assertEqual(e2e_plugin.roster_generation(generation + self.timestamp + "SLForge: dependencies=\r\n", "e2e.hello", []), 8)
        self.assertIsNone(e2e_plugin.roster_generation(generation, "e2e.hello", []))
        self.assertIsNone(e2e_plugin.roster_generation(generation + "SLForge: dependencies=unexpected\n", "e2e.hello", []))
        self.assertIsNone(e2e_plugin.roster_generation("SLForge: dependencies=\n" + generation, "e2e.hello", []))

    def test_public_reply_must_be_exact_message(self) -> None:
        self.assertTrue(e2e_plugin.has_message(self.timestamp + "Hello, e2e!\n", "Hello, e2e!"))
        self.assertFalse(e2e_plugin.has_message("Command failed: expected Hello, e2e!\n", "Hello, e2e!"))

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
                "listed", "info", "hello_reply", "unloaded", "empty_roster", "quit_sent", "clean_shutdown")
        accepted = dict.fromkeys(keys, True)
        accepted.update(exit_code=0, forced_kill=False, command_error=None, startup_state="started", startup_error=None)
        self.assertTrue(e2e_plugin.e2e_passed(accepted))
        for key in keys:
            with self.subTest(key=key):
                self.assertFalse(e2e_plugin.e2e_passed(dict(accepted, **{key: False})))
                missing = dict(accepted)
                del missing[key]
                self.assertFalse(e2e_plugin.e2e_passed(missing))
        for invalid in (dict(exit_code=1), dict(forced_kill=True), dict(command_error="broken pipe"),
                        dict(startup_state="disabled"), dict(startup_error="host disabled")):
            with self.subTest(invalid=invalid):
                self.assertFalse(e2e_plugin.e2e_passed(dict(accepted, **invalid)))
        for key in ("exit_code", "forced_kill", "command_error", "startup_state", "startup_error"):
            missing = dict(accepted)
            del missing[key]
            self.assertFalse(e2e_plugin.e2e_passed(missing))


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


if __name__ == "__main__":
    unittest.main()
