"""Read and enforce the single exact managed SDK selection in slforge/global.json."""
from __future__ import annotations

import json
import re
import subprocess
import sys
from pathlib import Path


class ManagedSdkError(RuntimeError):
    pass


def expected_version(workdir: Path) -> str:
    try:
        sdk = json.loads((workdir / "global.json").read_text(encoding="utf-8"))["sdk"]
        version = sdk["version"]
        strict = sdk["rollForward"].lower() == "disable" and sdk["allowPrerelease"] is False
    except (OSError, ValueError, KeyError, TypeError, AttributeError) as error:
        raise ManagedSdkError(f"cannot read strict SDK pin from {workdir}: {error}") from error
    if not strict or not isinstance(version, str) or not re.fullmatch(r"\d+\.\d+\.\d+", version):
        raise ManagedSdkError(f"invalid exact stable SDK pin in {workdir}/global.json")
    return version


def validate_version(workdir: Path, observed: str) -> str:
    expected = expected_version(workdir)
    observed = observed.strip()
    if observed != expected:
        raise ManagedSdkError(f"SDK mismatch in {workdir}: expected {expected}, selected {observed!r}")
    return observed


def probe_version(dotnet: str, workdir: Path, env: dict[str, str] | None = None) -> str:
    completed = subprocess.run([dotnet, "--version"], cwd=workdir, env=env,
                               text=True, capture_output=True)
    if completed.returncode != 0:
        raise ManagedSdkError(f"SDK lookup failed in {workdir}: {completed.stderr.strip()}")
    return validate_version(workdir, completed.stdout)


if __name__ == "__main__":
    try:
        print(f"Pinned managed SDK: {probe_version('dotnet', Path(__file__).resolve().parents[2] / 'slforge')}")
    except (ManagedSdkError, OSError) as error:
        print(error, file=sys.stderr)
        raise SystemExit(1)
