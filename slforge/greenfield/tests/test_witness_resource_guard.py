"""Synthetic guards only: no game data, WSL, network or child process launch."""

import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import Mock, call, patch

import witness_resource_guard as guard

_MOUNTS = (
    r"39 29 0:44 / /mnt/c rw,relatime - 9p C:\134 rw" "\n"
    r"40 29 0:45 / /mnt/d rw,relatime - drvfs D:\134 rw" "\n"
)


class GuardTests(unittest.TestCase):
    def test_exact_mounts(self):
        guard._verify_mounts(_MOUNTS)

    def test_reject_absent_duplicate_wrong_or_shadowed_mount(self):
        for bad in ("", _MOUNTS.splitlines()[0], _MOUNTS + _MOUNTS.splitlines()[0],
                    _MOUNTS.replace("9p", "ext4"), _MOUNTS.replace("/ /mnt/d", "/subdir /mnt/d"),
                    _MOUNTS.replace(r"D:\134", r"E:\134")):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                guard._verify_mounts(bad)

    def test_host_snapshot_parse(self):
        sample = dict(c_free=25 * 2**30, d_free=50 * 2**30,
                      ram_free_kib=100, ram_total_kib=1000)
        self.assertEqual(guard._host_sample(json.dumps(sample)), (25, 50, 90))
        for replacement in ({"ram_free_kib": -1}, {"ram_free_kib": 1001}, {"ram_total_kib": 0},
                            {"c_free": True}, {"d_free": 2.5}, {"unexpected": 1}):
            with self.subTest(replacement=replacement), self.assertRaises(ValueError):
                guard._host_sample(json.dumps(sample | replacement))
        with self.assertRaises(ValueError):
            guard._host_sample('{"c_free": 0, "c_free": 1, "d_free": 0, "ram_free_kib": 1, "ram_total_kib": 1}')

    def test_windows_original_physical_paths_and_ram(self):
        with patch.object(guard.os, "name", "nt"), \
             patch.object(guard.shutil, "disk_usage", side_effect=[Mock(free=25*2**30), Mock(free=50*2**30)]) as disk, \
             patch("psutil.virtual_memory", return_value=Mock(percent=90)):
            self.assertEqual(guard.physical_snapshot(), (25, 50, 90))
            self.assertEqual(disk.call_args_list, [call("C:/"), call("D:/")])

    def test_wsl_requires_host_sample_and_more_conservative_guest_ram(self):
        mountinfo = Mock()
        mountinfo.read_text.return_value = _MOUNTS
        c, d, powershell = Mock(), Mock(), Mock()
        for path in (c, d, powershell):
            path.resolve.return_value = path
            path.is_dir.return_value = True
            path.is_file.return_value = True
        raw = json.dumps(dict(c_free=25 * 2**30, d_free=50 * 2**30,
                              ram_free_kib=100, ram_total_kib=1000)).encode()
        with patch.object(guard.platform, "system", return_value="Linux"), \
             patch.object(guard.platform, "release", return_value="6.6-microsoft-standard-WSL2"), \
             patch.object(guard, "Path", side_effect=[mountinfo, c, d]), \
             patch.object(guard, "_POWERSHELL", powershell), \
             patch.object(guard.subprocess, "run", return_value=Mock(stdout=raw)) as probe, \
             patch("psutil.virtual_memory", return_value=Mock(percent=91)):
            self.assertEqual(guard._wsl_snapshot(), (25, 50, 91))
            probe.assert_called_once_with([str(powershell), "-NoProfile", "-NonInteractive", "-Command", guard._HOST_QUERY],
                                          check=True, capture_output=True, timeout=5)


    def test_non_wsl_linux_rejected_before_path_or_interop(self):
        with patch.object(guard.platform, "system", return_value="Linux"), \
             patch.object(guard.platform, "release", return_value="6.1-native"), \
             patch.object(guard.subprocess, "run") as probe:
            with self.assertRaises(ValueError):
                guard._wsl_snapshot()
            probe.assert_not_called()

    def test_low_disk_or_invalid_ram_before_launch(self):
        for sample in ((24.99, 50, 90), (25, 49.99, 90), (25, 50, 90.01),
                       (25, 50, float("nan")), (25, 50, -1)):
            with self.subTest(sample=sample), tempfile.TemporaryDirectory() as tmp, \
                 patch.object(guard, "physical_snapshot", return_value=sample), \
                 patch.object(guard.subprocess, "Popen") as launch:
                with self.assertRaises(ValueError):
                    guard.guarded_run(["dummy"], Path(tmp), {})
                launch.assert_not_called()
                self.assertTrue((Path(tmp) / "resources.csv").is_file())

    def test_interop_failure_before_launch(self):
        with tempfile.TemporaryDirectory() as tmp, \
             patch.object(guard, "physical_snapshot", side_effect=subprocess.TimeoutExpired("host probe", 5)), \
             patch.object(guard.subprocess, "Popen") as launch:
            with self.assertRaises(subprocess.TimeoutExpired):
                guard.guarded_run(["dummy"], Path(tmp), {})
            launch.assert_not_called()

    def test_runtime_threshold_failure_kills_only_owned_child(self):
        with tempfile.TemporaryDirectory() as tmp, \
             patch.object(guard, "physical_snapshot", side_effect=[(25, 50, 90), (25, 49, 90)]), \
             patch.object(guard.subprocess, "Popen") as launch:
            child = launch.return_value
            child.poll.return_value = None
            child.pid = 123
            with self.assertRaises(ValueError):
                guard.guarded_run(["dummy"], Path(tmp), {})
            child.kill.assert_called_once_with()
            child.wait.assert_called_once_with(8)
            launch.assert_called_once()
            self.assertIn("123", (Path(tmp) / "resources.csv").read_text())

    def test_timeout_kills_owned_child(self):
        with tempfile.TemporaryDirectory() as tmp, \
             patch.object(guard, "physical_snapshot", return_value=(25, 50, 90)), \
             patch.object(guard.time, "monotonic", side_effect=[0, 120]), \
             patch.object(guard.subprocess, "Popen") as launch:
            child = launch.return_value
            child.poll.return_value = None
            child.pid = 123
            with self.assertRaisesRegex(ValueError, "120 s"):
                guard.guarded_run(["dummy"], Path(tmp), {})
            child.kill.assert_called_once_with()
            child.wait.assert_called_once_with(8)

    def test_successful_child_exit_not_killed_and_logs_exclusive(self):
        with tempfile.TemporaryDirectory() as tmp, \
             patch.object(guard, "physical_snapshot", return_value=(25, 50, 90)), \
             patch.object(guard.subprocess, "Popen") as launch:
            child = launch.return_value
            child.poll.return_value = 0
            child.returncode = 0
            self.assertEqual(guard.guarded_run(["dummy"], Path(tmp), {}), 0)
            child.kill.assert_not_called()
            child.wait.assert_not_called()
            with self.assertRaises(FileExistsError):
                guard.guarded_run(["dummy"], Path(tmp), {})
            launch.assert_called_once()


if __name__ == "__main__":
    unittest.main()