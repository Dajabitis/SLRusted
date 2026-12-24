"""Physical-resource guard for explicitly approved no-socket witness runs.

Windows keeps the original C/D and psutil checks. WSL must report the same
Windows volumes and host RAM, not substitute a guest filesystem or guest RAM
for the host budget. WSL interop is required; any uncertainty fails closed.
"""

import csv
import math
import os
from pathlib import Path
import platform
import re
import shutil
import subprocess
import time

from boot_provenance import read_object

_GIB = 2 ** 30
_WSL_VOLUMES = {"/mnt/c": "c:", "/mnt/d": "d:"}
_POWERSHELL = Path("/mnt/c/Windows/System32/WindowsPowerShell/v1.0/powershell.exe")
_HOST_QUERY = r"""
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$c = [System.IO.DriveInfo]::new('C:\')
$d = [System.IO.DriveInfo]::new('D:\')
$os = Get-CimInstance Win32_OperatingSystem
@{ c_free = $c.AvailableFreeSpace; d_free = $d.AvailableFreeSpace;
   ram_free_kib = [long]$os.FreePhysicalMemory;
   ram_total_kib = [long]$os.TotalVisibleMemorySize } | ConvertTo-Json -Compress
"""


def need(value, message):
    if not value:
        raise ValueError(message)


def _unescape_mount(value):
    return re.sub(r"\\([0-7]{3})", lambda match: chr(int(match.group(1), 8)), value)


def _verify_mounts(mountinfo):
    """Reject absent, bind-shadowed or unrelated guest root mounts."""
    found = {name: [] for name in _WSL_VOLUMES}
    for line in mountinfo.splitlines():
        left, separator, right = line.partition(" - ")
        if not separator:
            continue
        fields, fs = left.split(), right.split()
        if len(fields) < 6 or len(fs) < 3:
            continue
        path = _unescape_mount(fields[4])
        if path in found:
            found[path].append((_unescape_mount(fields[3]), fs[0],
                                _unescape_mount(fs[1]).rstrip("\\/").casefold()))
    for path, drive in _WSL_VOLUMES.items():
        rows = found[path]
        need(len(rows) == 1 and rows[0][0] == "/" and rows[0][1] in ("9p", "drvfs")
             and rows[0][2] == drive, f"WSL physical guard requires the actual {drive} volume at {path}")


def _host_sample(raw):
    value = read_object(raw)
    keys = {"c_free", "d_free", "ram_free_kib", "ram_total_kib"}
    need(isinstance(value, dict) and set(value) == keys
         and all(type(value[key]) is int and value[key] >= 0 for key in keys),
         "invalid WSL Windows-host resource sample")
    free, total = value["ram_free_kib"], value["ram_total_kib"]
    need(total > 0 and free <= total, "invalid WSL Windows-host memory sample")
    return value["c_free"] / _GIB, value["d_free"] / _GIB, 100.0 * (total - free) / total


def _wsl_snapshot():
    need(platform.system() == "Linux" and "microsoft" in platform.release().casefold(),
         "physical witness guard supports only Windows and WSL")
    _verify_mounts(Path("/proc/self/mountinfo").read_text(encoding="utf-8"))
    for name in _WSL_VOLUMES:
        path = Path(name)
        need(path.resolve(strict=True) == path and path.is_dir(),
             f"WSL physical guard requires a canonical volume: {path}")
    need(_POWERSHELL.resolve(strict=True) == _POWERSHELL and _POWERSHELL.is_file(),
         "WSL physical guard requires canonical Windows PowerShell interop")
    # Fixed local read-only command: don't interpolate caller paths or data.
    raw = subprocess.run([str(_POWERSHELL), "-NoProfile", "-NonInteractive", "-Command", _HOST_QUERY],
                         check=True, capture_output=True, timeout=5).stdout.decode("utf-8-sig")
    c, d, host_ram = _host_sample(raw)
    import psutil
    # A guest can exhaust RAM before the Windows host. Never substitute guest
    # RAM for the host sample, but apply the original threshold to both.
    guest_ram = psutil.virtual_memory().percent
    need(math.isfinite(guest_ram) and 0 <= guest_ram <= 100, "invalid WSL guest memory sample")
    return c, d, max(host_ram, guest_ram)


def physical_snapshot():
    if os.name == "nt":
        import psutil
        c, d = (shutil.disk_usage(x).free / _GIB for x in ("C:/", "D:/"))
        return c, d, psutil.virtual_memory().percent
    return _wsl_snapshot()


def guarded_run(argv, root, env):
    with (root / "stdout.log").open("xb") as stdout, (root / "stderr.log").open("xb") as stderr, \
         (root / "resources.csv").open("x", encoding="utf-8", newline="") as q:
        w = csv.writer(q)
        w.writerow(["time", "C_GiB", "D_GiB", "RAM_percent", "owned_pid"])

        def guard(pid):
            c, d, ram = physical_snapshot()
            w.writerow([time.time(), c, d, ram, pid])
            q.flush()
            need(all(math.isfinite(x) for x in (c, d, ram)) and c >= 25 and d >= 50 and 0 <= ram <= 90,
                 f"physical guard C={c} D={d} RAM={ram}")

        guard("")
        run = subprocess.Popen(argv, cwd=root, env=env, stdout=stdout, stderr=stderr)
        try:
            end = time.monotonic() + 120
            while run.poll() is None:
                guard(run.pid)
                need(time.monotonic() < end, "one-process installed fixture exceeded 120 s")
                time.sleep(.25)
        finally:
            if run.poll() is None:
                run.kill()
                run.wait(8)
        return run.returncode