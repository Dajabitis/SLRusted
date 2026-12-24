"""Tests for E2E plugin-root resolution (no server or dotnet required)."""

from __future__ import annotations

import sys
import tempfile
import unittest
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


if __name__ == "__main__":
    unittest.main()
