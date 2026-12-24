"""Run the Q-05 native ON witness through the strict verifier on Windows or WSL/Linux.

This is a launcher and manifest builder only. It does not build the runtime, host or
witness fixture. The witness registers through the host-published
INextGenPluginRegistration service, and the strict verifier refuses a fixture that
does not emit the supported-registration marker. The launcher requires the two
host-pinned NextGen contract DLLs beside the green host; the verifier stages them
into the plugin package as manifest sharedAssemblies. The scenario manifest records
the remaining single-plugin and multi-owner Stage 4 gates.
"""
import argparse
import json
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from verify_nextgen_native_on import build_input_manifest, cli_path, sha, shared_contract_sources

HERE = Path(__file__).resolve().parent
VERIFIER = HERE / "verify_nextgen_native_on.py"
DEFAULT_REPO_ROOT = HERE.parents[2]
DEFAULT_GREEN_HOST = Path("slforge/greenfield/SLForge.Host.Game/bin/Release/net10.0/SLForge.Host.Game.dll")
DEFAULT_FIXTURE = Path("slforge/tests/NextGenNativeWitness/bin/Release/net10.0/NextGenNativeWitness.dll")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--test-bin", type=cli_path, required=True,
                        help="compiled slrusted test binary containing the Q-05 case")
    parser.add_argument("--nethost", type=cli_path, required=True,
                        help="nethost.dll on Windows or libnethost.so on Linux/WSL")
    parser.add_argument("--data", type=cli_path, required=True,
                        help="pinned game data root containing the five Q-05 provenance files")
    parser.add_argument("--output", type=cli_path, required=True,
                        help="new evidence directory; it must not already exist")
    parser.add_argument("--green-host", type=cli_path, default=None,
                        help="SLForge.Host.Game.dll (default: Release net10.0 build output)")
    parser.add_argument("--fixture", type=cli_path, default=None,
                        help="NextGenNativeWitness.dll (default: Release net10.0 build output)")
    parser.add_argument("--fixture-sha256", default=None,
                        help="optional independent fixture hash pin; defaults to the current file hash")
    parser.add_argument("--repo-root", type=cli_path, default=DEFAULT_REPO_ROOT,
                        help="repository root used only to resolve default build output paths")
    args = parser.parse_args()

    args.repo_root = cli_path(args.repo_root)
    green_host = args.green_host or args.repo_root / DEFAULT_GREEN_HOST
    fixture = args.fixture or args.repo_root / DEFAULT_FIXTURE
    if args.output.exists():
        raise ValueError(f"output directory already exists: {args.output}")

    manifest = build_input_manifest(args.test_bin, args.nethost, green_host, args.data)
    shared = shared_contract_sources(green_host)
    fixture_sha = (args.fixture_sha256 or sha(fixture)).lower()

    with tempfile.TemporaryDirectory(prefix="slforge-q05-manifest-") as temporary:
        manifest_path = Path(temporary) / "input-manifest.json"
        manifest_path.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
        print(f"Q-05 input manifest sha256: {sha(manifest_path)}")
        print(f"Q-05 fixture sha256: {fixture_sha}")
        print("Q-05 registration: supported-production "
              "(SLForge.NextGen.Runtime.Hosting.INextGenPluginRegistration)")
        print("Q-05 shared contracts: " + ", ".join(
            f"{name}={digest}" for name, digest in shared.items())
            + " (manifest sharedAssemblies -> SharedContracts.Capture)")
        print(f"Q-05 evidence output: {args.output}")
        argv = [
            sys.executable, "-I", "-B", str(VERIFIER),
            "--test-bin", str(args.test_bin),
            "--nethost", str(args.nethost),
            "--data", str(args.data),
            "--green-host", str(green_host),
            "--fixture", str(fixture),
            "--fixture-sha256", fixture_sha,
            "--manifest", str(manifest_path),
            "--output", str(args.output),
        ]
        return subprocess.run(argv).returncode


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (OSError, ValueError) as error:
        raise SystemExit(f"Q-05 runner FAIL: {error}")
