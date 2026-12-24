#!/usr/bin/env python3
"""End-to-end plugin test for the packaged SLForge SDK and Developer Tools kits.

Steps (no server build, no repo SDK):
  1. Extract both kits to a temporary directory.
  2. Use the DevTools CLI and the exported SLForge.SDK.dll to scaffold a plugin.
  3. Build the plugin, then pack and validate its flat manifest/DLL distribution.
  4. Install the verified archive contents into a *copy* of a clean server install.
  5. Start the server loopback-only, wait for the SLForge startup line, issue
     `slforge list`, `slforge info <id>` and the template's public `slforge-sdk-hello`
     command on stdin, unload, explicitly load, reload, and unload again.
  6. Assert each generation is listed, answers, retires, and is replaced by a
     newer generation where applicable; require an empty list before `quit`.

The clean server install layout:
    <dir>/slrusted[.exe]
    <dir>/slrusted.toml      (slforge.enabled = true; host + nethost; optional plugins)
    <dir>/AppData/           (empty SLForge plugin roots)
    <dir>/data/              (optional world data; otherwise pass --data-dir)

The plugin is installed into the default AppData/SLForge/plugins/<port> scope,
or a relocatable AppData slforge.toml relative override. A legacy [slforge]
relative plugins override is not a valid native host scope. Absolute overrides
are not accepted by this copy-based E2E because they would retain the source
install's root; the shipped kit uses the default scopes instead.
"""

from __future__ import annotations

import argparse
import hashlib
import io
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
import tomllib
import zipfile
from pathlib import Path
from typing import Callable

# Python -I intentionally excludes the script directory; this is our own E2E helper.
sys.path.insert(0, str(Path(__file__).resolve().parent))
import private_e2e_runtime
from managed_sdk import ManagedSdkError, probe_version

BUILD_SDK_PIN = Path(__file__).resolve().parents[2] / "slforge" / "global.json"

HELLO_COMMAND = "slforge-sdk-hello"


def fail(message: str) -> None:
    raise SystemExit(f"FAIL: {message}")


def run(command: list[str], cwd: Path | None = None, log_path: Path | None = None,
        timeout: int | None = None, env: dict[str, str] | None = None) -> subprocess.CompletedProcess[str]:
    completed = subprocess.run(
        command, cwd=str(cwd) if cwd else None, env=env, text=True,
        capture_output=True, timeout=timeout,
    )
    if log_path is not None:
        log_path.parent.mkdir(parents=True, exist_ok=True)
        log_path.write_text(
            f"$ {' '.join(command)}\n--- exit {completed.returncode} ---\n"
            f"--- stdout ---\n{completed.stdout}\n--- stderr ---\n{completed.stderr}\n",
            encoding="utf-8",
        )
    return completed


def pin_test_plugin_sdk(plugin: Path, dotnet: str, env: dict[str, str]) -> str:
    # Only the temporary E2E scaffold receives the repository build pin.
    # Shipped templates, CLI and user plugin projects remain independent.
    try:
        with (plugin / "global.json").open("xb") as pin:
            pin.write(BUILD_SDK_PIN.read_bytes())
        return probe_version(dotnet, plugin, env)
    except (OSError, ManagedSdkError) as error:
        fail(f"E2E plugin SDK pin: {error}")


def extract(archive: Path, destination: Path) -> Path:
    with zipfile.ZipFile(archive) as bundle:
        bundle.extractall(destination)
    roots = [item for item in destination.iterdir() if item.is_dir()]
    if len(roots) != 1:
        fail(f"expected one top-level directory in {archive}, found {[item.name for item in roots]}")
    return roots[0]


def find_file(root: Path, name: str) -> Path:
    matches = sorted(root.rglob(name))
    if not matches:
        fail(f"{name} was not found under {root}")
    return matches[0]


def server_binary(install: Path) -> Path:
    for name in ("slrusted.exe", "slrusted"):
        candidate = install / name
        if candidate.is_file():
            return candidate
    fail(f"no slrusted binary in {install}")


def plugin_root_from_config(install: Path, port: int) -> tuple[Path, str]:
    """Resolve the effective managed plugin root for a clean install.

    The packaged default uses global+port scopes. An AppData/SLForge/slforge.toml
    relative plugins key remains relocatable inside the clean copy. Native legacy
    overrides must be absolute, but an absolute path would point outside the copy
    after relocation; reject those instead of accidentally exercising source files.
    """
    config = install / "slrusted.toml"
    slforge_config = install / "AppData" / "SLForge" / "slforge.toml"
    if slforge_config.is_file():
        app = tomllib.loads(slforge_config.read_text(encoding="utf-8"))
        if app.get("enabled") is not True:
            fail(f"{slforge_config} does not enable SLForge")
        if "plugins" in app:
            root_relative = Path(app["plugins"])
            if root_relative.is_absolute():
                fail("absolute AppData plugins override is not relocatable for the clean-copy E2E; use default scopes")
            plugin_root = install / "AppData" / "SLForge" / root_relative
        else:
            plugin_root = install / "AppData" / "SLForge" / "plugins" / str(port)
        source = f"{slforge_config} plugins={app.get('plugins')!r}"
    else:
        legacy = tomllib.loads(config.read_text(encoding="utf-8")).get("slforge") or {}
        if legacy.get("enabled") is not True:
            fail("server install neither has AppData/SLForge/slforge.toml nor an enabled [slforge] in slrusted.toml")
        if "plugins" in legacy:
            legacy_root = Path(legacy["plugins"])
            if not legacy_root.is_absolute():
                fail("relative legacy [slforge] plugins override is unsupported by the native host; use default scopes")
            fail("absolute legacy [slforge] plugins override is not relocatable for the clean-copy E2E; use default scopes")
        else:
            plugin_root = install / "AppData" / "SLForge" / "plugins" / str(port)
        source = f"{config} slforge.plugins={legacy.get('plugins')!r}"
    if not plugin_root.resolve().is_relative_to(install.resolve()):
        fail(f"plugin root escapes the server install: {plugin_root}")
    return plugin_root, source


# tools/release/package.py ships one documentation-only marker, not a plugin scope.
SHIPPED_PLUGIN_README = (
    b"# SLForge plugins\n\n"
    b"This directory is documentation only, not a managed plugin scope.\n"
    b"For the default launcher, install plugin packages (plugin.json + assemblies)\n"
    b"in AppData/SLForge/plugins/global or AppData/SLForge/plugins/<port>.\n"
    b"With a custom app data directory, use its SLForge/plugins scopes instead.\n"
    b"No plugins are shipped in a fresh server kit.\n"
)


def unexpected_plugin_files(install: Path, plugin_root: Path) -> list[Path]:
    documentation = install / "slforge" / "plugins"
    roots = (plugin_root, install / "AppData" / "SLForge" / "plugins", documentation)
    marker = documentation / "README.md"
    existing = set()
    for root in roots:
        if root.is_dir():
            for path in root.rglob("*"):
                if path == marker and path.is_file() and not path.is_symlink():
                    if path.read_bytes() == SHIPPED_PLUGIN_README:
                        continue
                if path.is_file() or path.is_symlink():
                    existing.add(path)
    return sorted(existing)


def log_messages(text: str) -> list[str]:
    """The native console emits plain or timestamp-prefixed messages."""
    return [re.sub(r"^\[\d{4}-\d{2}-\d{2} [^\]\r\n]+\] ", "", line)
            for line in text.splitlines()]


def has_message(text: str, message: str) -> bool:
    return message in log_messages(text)


def roster_generation(text: str, plugin_id: str, dependencies: list[str] | None = None) -> int | None:
    """Require the real DescribeGamePlugins row; info also emits dependencies."""
    messages = log_messages(text)
    expression = re.compile(rf"SLForge: {re.escape(plugin_id)} generation=(\d+)")
    for index, message in enumerate(messages):
        match = expression.fullmatch(message)
        if not match or int(match.group(1)) <= 0:
            continue
        if dependencies is not None:
            expected = "SLForge: dependencies=" + ",".join(dependencies)
            if index + 1 >= len(messages) or messages[index + 1] != expected:
                continue
        return int(match.group(1))
    return None


def single_plugin_generation(text: str, plugin_id: str) -> int | None:
    rows = [message for message in log_messages(text)
            if re.fullmatch(r"SLForge: .+ generation=\d+", message)]
    return roster_generation(text, plugin_id) if len(rows) == 1 else None


def unload_confirmed(text: str, plugin_id: str) -> bool:
    messages = log_messages(text)
    goodbye = f"[SLForge:{plugin_id}] INFO: Goodbye from {plugin_id}."
    retired = f"SLForge: Greenfield plugin '{plugin_id}' retired"
    return (messages.count(goodbye) == 1 and messages.count(retired) == 1
            and messages.index(goodbye) < messages.index(retired)
            and not any(message.startswith("SLForge: unload ") for message in messages))


def empty_plugin_roster(text: str) -> bool:
    messages = log_messages(text)
    return ("SLForge: No active plugins." in messages
            and not any(re.fullmatch(r"SLForge: .+ generation=\d+", message) for message in messages))


def verify_unload(observe: Callable[[str, Callable[[str], bool]], str | None],
                  plugin_id: str) -> tuple[bool, bool]:
    """The clean one-plugin install must become empty before quit is sent."""
    retirement = observe(f"slforge unload {plugin_id}", lambda text: unload_confirmed(text, plugin_id))
    if retirement is None:
        return False, False
    fresh_list = observe("slforge list", empty_plugin_roster)
    return True, fresh_list is not None


def lifecycle_transition(text: str, plugin_id: str, action: str) -> bool:
    messages = log_messages(text)
    enabled = f"[SLForge:{plugin_id}] INFO: Hello from {plugin_id}!"
    disabled = f"[SLForge:{plugin_id}] INFO: Goodbye from {plugin_id}."
    acknowledgement = f"SLForge: Greenfield plugin '{plugin_id}' {action}"
    command = {"loaded": "load", "reloaded": "reload"}[action]
    expected = [enabled, acknowledgement] if action == "loaded" else [disabled, enabled, acknowledgement]
    return (all(messages.count(message) == 1 for message in expected)
            and [messages.index(message) for message in expected] == sorted(messages.index(message) for message in expected)
            and not any(message.startswith(f"SLForge: {command} ") for message in messages))


def install_plugin_archive(archive: Path, staged: Path, target: Path, manifest: dict,
                           packed: dict, validated: dict) -> str:
    """Install the documented flat .sfpkg payload, after exported CLI validation."""
    if (packed.get("ok") is not True or packed.get("format") != "sfpkg"
            or packed.get("pluginId") != manifest["id"] or packed.get("entryAssembly") != manifest["entryAssembly"]):
        fail("pack receipt does not identify the staged plugin")
    if (validated.get("ok") is not True or validated.get("valid") is not True
            or validated.get("kind") != "sfpkg-archive" or validated.get("checks") != "manifest+payload"
            or (validated.get("manifest") or {}).get("id") != manifest["id"]
            or (validated.get("manifest") or {}).get("entryAssembly") != manifest["entryAssembly"]):
        fail("archive validation did not accept the staged plugin payload")
    if target.exists() or target.is_symlink():
        fail(f"plugin install target already exists: {target}")
    inputs = list(staged.iterdir())
    if any(not item.is_file() or item.is_symlink() or
           (item.name != "plugin.json" and item.suffix.lower() != ".dll") for item in inputs):
        fail("staged E2E plugin must contain only regular manifest and DLL files")
    expected = {item.name: item.read_bytes() for item in inputs}
    if "plugin.json" not in expected or manifest["entryAssembly"] not in expected:
        fail("staged E2E plugin is incomplete")
    entries = packed.get("entries", [])
    expected_entries = {name: (len(data), hashlib.sha256(data).hexdigest()) for name, data in expected.items()}
    actual_entries = {entry["name"]: (entry["size"], entry["sha256"]) for entry in entries}
    if len(actual_entries) != len(entries) or actual_entries != expected_entries:
        fail("pack receipt member list/size/SHA-256 does not match staged plugin")
    raw = archive.read_bytes()
    digest = hashlib.sha256(raw).hexdigest()
    if digest != packed.get("archiveSha256"):
        fail("plugin archive SHA-256 does not match pack receipt")
    # The CLI validated path safety; install only the exact expected flat names
    # from the pinned archive, never extract unknown entries or copy from stage.
    with zipfile.ZipFile(io.BytesIO(raw)) as bundle:
        entries = bundle.namelist()
        if len(entries) != len(expected) or set(entries) != set(expected):
            fail("plugin archive files differ from staged plugin")
        payload = {name: bundle.read(name) for name in expected}
    if payload != expected:
        fail("plugin archive member bytes differ from staged plugin")
    target.mkdir(parents=True)
    for name, data in payload.items():
        with (target / name).open("xb") as stream:
            stream.write(data)
    return digest


def verify_operator_cycle(observe: Callable[[str, Callable[[str], bool]], str | None],
                          plugin_id: str, dependencies: list[str], previous_generation: int) -> dict:
    """After the original unload, prove explicit load and reload, each with a fresh generation."""
    results = {
        "explicit_load": False, "loaded_generation": None, "loaded_info": False, "loaded_hello": False,
        "explicit_reload": False, "reloaded_generation": None, "reloaded_info": False, "reloaded_hello": False,
        "final_unloaded": False, "final_empty_roster": False,
    }
    for command, action in (("load", "loaded"), ("reload", "reloaded")):
        acknowledgement = observe(f"slforge {command} {plugin_id}",
                                  lambda text: lifecycle_transition(text, plugin_id, action))
        results[f"explicit_{command}"] = acknowledgement is not None
        if acknowledgement is None:
            return results
        listed = observe("slforge list", lambda text: (
            (single_plugin_generation(text, plugin_id) or 0) > previous_generation
        ))
        generation = single_plugin_generation(listed or "", plugin_id)
        if generation is None or generation <= previous_generation:
            return results
        results[f"{action}_generation"] = generation
        info = observe(f"slforge info {plugin_id}", lambda text: (
            roster_generation(text, plugin_id, dependencies) == generation
        ))
        results[f"{action}_info"] = info is not None
        if info is None:
            return results
        reply = observe(f"{HELLO_COMMAND} e2e", lambda text: has_message(text, "Hello, e2e!"))
        results[f"{action}_hello"] = reply is not None
        if reply is None:
            return results
        previous_generation = generation
    results["final_unloaded"], results["final_empty_roster"] = verify_unload(observe, plugin_id)
    return results


def wait_for_output(path: Path, offset: int, predicate: Callable[[str], bool],
                    timeout: float, process: subprocess.Popen[bytes]) -> str | None:
    """Observe only complete lines appended after the command was issued."""
    deadline = time.monotonic() + timeout
    while True:
        try:
            with path.open("rb") as stream:
                stream.seek(offset)
                data = stream.read()
            if b"\n" in data:
                complete = data[:data.rindex(b"\n") + 1].decode("utf-8", errors="replace")
                if predicate(complete):
                    return complete
        except OSError:
            pass
        if process.poll() is not None or time.monotonic() >= deadline:
            return None
        time.sleep(0.1)


def lifecycle_passed(results: dict) -> bool:
    return (all(results.get(key) is True for key in (
        "started", "plugin_load_line", "plugin_enabled_log", "greenfield_start_complete",
        "listed", "info", "hello_reply", "unloaded", "empty_roster", "quit_sent", "clean_shutdown",
        "explicit_load", "loaded_info", "loaded_hello", "explicit_reload", "reloaded_info", "reloaded_hello",
        "final_unloaded", "final_empty_roster", "package_validated", "plugin_installed_from_archive",
    )) and isinstance(results.get("listed_generation"), int)
        and isinstance(results.get("loaded_generation"), int)
        and isinstance(results.get("reloaded_generation"), int)
        and 0 < results["listed_generation"] < results["loaded_generation"] < results["reloaded_generation"]
        and results.get("exit_code") == 0 and results.get("forced_kill") is False
        and "command_error" in results and results["command_error"] is None
        and results.get("startup_state") == "started"
        and "startup_error" in results and results["startup_error"] is None)


def e2e_passed(results: dict) -> bool:
    if not lifecycle_passed(results):
        return False
    if results.get("private_runtime_required") is False:
        return True
    if results.get("private_runtime_required") is not True:
        return False
    expected = results.get("private_runtime_expected")
    actual = results.get("private_runtime_modules")
    negative = results.get("private_runtime_missing_root")
    rid = results.get("rid")
    if (rid not in ("win-x64", "linux-x64") or not isinstance(expected, dict)
            or not isinstance(actual, dict) or not isinstance(negative, dict)
            or expected.keys() != set(private_e2e_runtime.module_names(rid))
            or not all(isinstance(value, str) and Path(value).is_absolute() for value in expected.values())
            or not all(isinstance(value, list) and all(isinstance(path, str) for path in value)
                       for value in actual.values())):
        return False
    return (results.get("private_runtime_modules_verified") is True
            and "private_runtime_module_error" in results and results["private_runtime_module_error"] is None
            and private_e2e_runtime.matches_private_paths(actual, {k: Path(v) for k, v in expected.items()})
            and private_e2e_runtime.missing_root_passed(negative, rid))


def startup_output(text: str) -> tuple[str, str | None] | None:
    messages = log_messages(text)
    # All three SLForge::start_with_modules disabled branches log this exact
    # prefix and return None. Ordinary warnings and plugin messages do not.
    for message in messages:
        if message.startswith("SLForge disabled: ") and message[len("SLForge disabled: "):].strip():
            return "disabled", message
    if any(message.startswith("SLForge: greenfield startup complete; managed routes: ")
           for message in messages):
        return "started", None
    return None


def wait_for_startup(path: Path, timeout: float,
                     process: subprocess.Popen[bytes]) -> tuple[str, str | None]:
    text = wait_for_output(path, 0, lambda output: startup_output(output) is not None, timeout, process)
    if text is not None:
        outcome = startup_output(text)
        assert outcome is not None
        return outcome
    exit_code = process.poll()
    if exit_code is not None:
        return "exited", f"server exited before Greenfield startup; exit {exit_code}"
    return "timeout", "Greenfield startup marker not observed before timeout"


def should_request_quit(startup_state: str, exit_code: int | None) -> bool:
    # A disabled host still leaves the owned server process running. Let its
    # ordinary console quit cleanly; do not turn failed startup into success.
    return exit_code is None and startup_state in ("started", "disabled")


def server_command(copy: Path, binary_name: str, port: int, data_dir: Path) -> list[str]:
    return [
        str(copy / binary_name), "--offline", "--bind", "127.0.0.1",
        "--port", str(port), "--tickrate", "120", "--config", "slrusted.toml",
        "--data", str(data_dir), "-appdatapath", str(copy / "AppData"),
    ]


def private_missing_root_control(install: Path, out: Path, binary_name: str,
                                 port: int, data_dir: Path, environment: dict[str, str],
                                 startup_timeout: float, rid: str) -> dict:
    """One fresh owned server with the identical binary/config but no private framework."""
    negative = out / "private-missing-root-install"

    def omit_runtime(directory: str, names: list[str]) -> set[str]:
        return {"dotnet"} if Path(directory).resolve() == (install / "slforge").resolve() else set()

    shutil.copytree(install, negative, ignore=omit_runtime)
    missing_runtime = negative / "slforge" / "dotnet"
    if missing_runtime.exists() or missing_runtime.is_symlink():
        fail("private missing-root negative unexpectedly retained the runtime")
    settings = tomllib.loads((negative / "slrusted.toml").read_text(encoding="utf-8"))["slforge"]
    if settings.get("dotnet_root") != "slforge/dotnet":
        fail("private missing-root negative lost the explicit runtime configuration")
    digests = {}
    for name in (binary_name, "slrusted.toml", "release-manifest.json", "slforge/dotnet-manifest.json"):
        with (install / name).open("rb") as source, (negative / name).open("rb") as copy:
            digest = hashlib.file_digest(source, "sha256").hexdigest()
            if hashlib.file_digest(copy, "sha256").hexdigest() != digest:
                fail("private missing-root negative changed the binary or configuration")
            digests[name] = digest

    command = server_command(negative, binary_name, port, data_dir)
    log = out / "private-missing-root.log"
    result = {"missing_root": True, "command": command, "sha256": digests,
              "modules": None, "module_error": None, "quit_sent": False,
              "forced_kill": False, "command_error": None}
    with log.open("xb") as handle:
        process = subprocess.Popen(command, cwd=str(negative), env=environment, stdin=subprocess.PIPE,
                                   stdout=handle, stderr=subprocess.STDOUT)
        try:
            state, error = wait_for_startup(log, startup_timeout, process)
            result.update(startup_state=state, startup_error=error, pid=process.pid)
            if state in ("disabled", "started"):
                try:
                    result["modules"] = private_e2e_runtime.observe_modules(process, rid)
                except OSError as exc:
                    result["module_error"] = str(exc)
            if should_request_quit(state, process.poll()):
                try:
                    if process.stdin is None:
                        raise OSError("owned negative server stdin unavailable")
                    process.stdin.write(b"quit\n")
                    process.stdin.flush()
                    result["quit_sent"] = True
                except OSError as exc:
                    result["command_error"] = str(exc)
            try:
                process.wait(timeout=60 if result["quit_sent"] else 5)
            except subprocess.TimeoutExpired:
                result["forced_kill"] = True
                process.kill()
                process.wait(timeout=10)
            result["exit_code"] = process.returncode
        finally:
            if process.poll() is None:
                process.kill()
                process.wait(timeout=10)
    messages = log_messages(log.read_text(encoding="utf-8", errors="replace"))
    result["greenfield_started"] = any(
        message.startswith("SLForge: greenfield startup complete; managed routes: ") for message in messages)
    return result


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Run the packaged SDK/DevTools plugin E2E.")
    parser.add_argument("--sdk-archive", type=Path, required=True)
    parser.add_argument("--devtools-archive", type=Path, required=True)
    parser.add_argument("--rid", choices=("win-x64", "linux-x64"), required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--server-install", type=Path, required=True)
    parser.add_argument("--data-dir", type=Path, help="World data used for --data (default: <install>/data).")
    parser.add_argument("--port", type=int, default=7777)
    parser.add_argument("--plugin-id", default="e2e.hello")
    parser.add_argument("--template", default="hello-world")
    parser.add_argument("--dotnet", help="dotnet executable (default: discover on PATH).")
    parser.add_argument("--startup-timeout", type=float, default=240.0)
    parser.add_argument("--command-timeout", type=float, default=30.0)
    parser.add_argument("--http-timeout", type=float, default=30.0)
    args = parser.parse_args(argv)

    if sys.platform.startswith("win") and args.rid != "win-x64":
        fail(f"--rid {args.rid} cannot be executed on {sys.platform}")
    if sys.platform.startswith("linux") and args.rid != "linux-x64":
        fail(f"--rid {args.rid} cannot be executed on {sys.platform}")

    out = args.out.resolve()
    if out.exists():
        fail(f"output directory already exists: {out}")
    out.mkdir(parents=True)
    install = args.server_install.resolve()
    if not install.is_dir():
        fail(f"--server-install is not a directory: {install}")
    server = server_binary(install)
    config = install / "slrusted.toml"
    if not config.is_file():
        fail(f"missing slrusted.toml in server install: {install}")
    if not (install / "AppData").is_dir():
        fail(f"missing AppData directory in server install: {install}")
    plugin_root, config_source = plugin_root_from_config(install, args.port)
    if args.data_dir:
        data_dir = args.data_dir.resolve()
    elif (install / "data").is_dir():
        data_dir = install / "data"
    else:
        match = re.search(r'^data\s*=\s*"([^"]+)"', config.read_text(encoding="utf-8"), re.MULTILINE)
        if not match:
            fail("world data directory not found; pass --data-dir")
        data_dir = Path(match.group(1))
    if not data_dir.is_dir():
        fail(f"world data directory not found; pass --data-dir: {data_dir}")

    dotnet = shutil.which(args.dotnet or "dotnet")
    if not dotnet:
        fail("dotnet was not found on PATH; pass --dotnet")
    environment = dict(os.environ)
    dotnet_dir = str(Path(dotnet).resolve().parent)
    environment["DOTNET_ROOT"] = environment.get("DOTNET_ROOT") or dotnet_dir
    environment["PATH"] = dotnet_dir + os.pathsep + environment.get("PATH", "")
    environment["DOTNET_CLI_TELEMETRY_OPTOUT"] = "1"
    environment["DOTNET_NOLOGO"] = "1"

    sdk_root = extract(args.sdk_archive.resolve(), out / "kit-sdk")
    tools_root = extract(args.devtools_archive.resolve(), out / "kit-devtools")
    sdk_dll = sdk_root / "csharp" / "SLForge.SDK.dll"
    if not sdk_dll.is_file():
        fail(f"exported SDK assembly not found: {sdk_dll}")
    cli = tools_root / "tools" / "slforge-cli" / "slforge.py"
    if not cli.is_file():
        fail(f"CLI not found in DevTools kit: {cli}")

    plugin = out / "plugin"
    new = run(
        [sys.executable, "-I", str(cli), "new", args.plugin_id, "--template", args.template,
         "--sdk", str(sdk_dll), "--out", str(plugin), "--templates-root", str(tools_root / "templates" / "plugins")],
        cwd=out, env=environment, log_path=out / "new.log", timeout=120,
    )
    if new.returncode != 0:
        fail(f"slforge new failed; see {out / 'new.log'}")
    sdk_compiler_version = pin_test_plugin_sdk(plugin, dotnet, environment)
    (out / "plugin-sdk-version.txt").write_text(sdk_compiler_version + "\n", encoding="utf-8")
    manifest = json.loads((plugin / "plugin.json").read_text(encoding="utf-8"))
    entry_assembly = manifest["entryAssembly"]

    build = run(
        [sys.executable, "-I", str(cli), "build", "--project", str(plugin), "--configuration", "Release"],
        cwd=out, env=environment, log_path=out / "build.log", timeout=600,
    )
    if build.returncode != 0:
        fail(f"slforge build failed; see {out / 'build.log'}")
    built = find_file(plugin, entry_assembly)

    # The CLI packs an already-built flat manifest/DLL directory, not the dev project.
    staged = out / "plugin-package-input"
    staged.mkdir()
    for item in sorted(built.parent.glob("*.dll")):
        if item.name.casefold() == "slforge.sdk.dll":
            continue
        shutil.copyfile(item, staged / item.name)
    shutil.copyfile(plugin / "plugin.json", staged / "plugin.json")
    plugin_archive = out / "plugin.sfpkg"
    packed = run([sys.executable, "-I", str(cli), "pack", str(staged), "--out", str(plugin_archive), "--json"],
                 cwd=out, env=environment, log_path=out / "pack.log", timeout=120)
    if packed.returncode != 0:
        fail(f"slforge pack failed; see {out / 'pack.log'}")
    validated = run([sys.executable, "-I", str(cli), "validate", str(plugin_archive), "--json"],
                    cwd=out, env=environment, log_path=out / "validate-package.log", timeout=120)
    if validated.returncode != 0:
        fail(f"slforge validate failed; see {out / 'validate-package.log'}")

    # Clean-copy the server install, verify the plugin roots are empty, then install the archive.
    server_copy = out / "server-install"
    shutil.copytree(install, server_copy)
    private_expected = private_e2e_runtime.expected_modules(server_copy, args.rid)
    copy_plugin_root = server_copy / plugin_root.resolve().relative_to(install.resolve())
    existing = unexpected_plugin_files(server_copy, copy_plugin_root)
    if existing:
        fail(f"server install is not clean: plugin files already present: {existing[:3]}")
    target_dir = copy_plugin_root / args.plugin_id
    plugin_archive_sha = install_plugin_archive(plugin_archive, staged, target_dir, manifest,
                                                json.loads(packed.stdout), json.loads(validated.stdout))

    host_log = out / "host.log"
    manual = out / "console-sent.txt"
    command = server_command(server_copy, server.name, args.port, data_dir)
    manual.write_text(" ".join(command) + "\n", encoding="utf-8")
    with host_log.open("wb") as log_handle:
        process = subprocess.Popen(
            command, cwd=str(server_copy), env=environment, stdin=subprocess.PIPE,
            stdout=log_handle, stderr=subprocess.STDOUT,
        )
        try:
            startup_state, startup_error = wait_for_startup(host_log, args.startup_timeout, process)
            started = startup_state == "started"
            results = {
                "startup_state": startup_state, "startup_error": startup_error,
                "package_validated": True, "plugin_installed_from_archive": True,
                "sdk_compiler_version": sdk_compiler_version,
                "plugin_archive": str(plugin_archive), "plugin_archive_sha256": plugin_archive_sha,
                "started": started, "listed": False, "info": False, "hello_reply": False,
                "unloaded": False, "empty_roster": False,
                "explicit_load": False, "loaded_generation": None, "loaded_info": False, "loaded_hello": False,
                "explicit_reload": False, "reloaded_generation": None, "reloaded_info": False, "reloaded_hello": False,
                "final_unloaded": False, "final_empty_roster": False,
                "quit_sent": False, "forced_kill": False, "command_error": None,
                "listed_generation": None, "command_offsets": [],
                "private_runtime_required": private_expected is not None,
                "private_runtime_expected": ({name: str(path) for name, path in private_expected.items()}
                                             if private_expected is not None else None),
                "private_runtime_modules": None, "private_runtime_modules_verified": False,
                "private_runtime_module_error": None, "private_runtime_missing_root": None,
                "server_pid": process.pid,
            }
            if started and private_expected is not None:
                try:
                    modules = private_e2e_runtime.observe_modules(process, args.rid)
                    results["private_runtime_modules"] = modules
                    results["private_runtime_modules_verified"] = (
                        private_e2e_runtime.matches_private_paths(modules, private_expected))
                except OSError as error:
                    results["private_runtime_module_error"] = str(error)
            transcript = [" ".join(command)]

            def send(item: str) -> None:
                if process.stdin is None:
                    raise OSError("server stdin unavailable")
                process.stdin.write((item + "\n").encode("utf-8"))
                process.stdin.flush()
                transcript.append(item)
                manual.write_text("\n".join(transcript) + "\n", encoding="utf-8")

            def observe(item: str, predicate: Callable[[str], bool]) -> str | None:
                offset = host_log.stat().st_size
                send(item)
                results["command_offsets"].append({"command": item, "offset": offset})
                return wait_for_output(host_log, offset, predicate, args.command_timeout, process)

            if started and (private_expected is None or results["private_runtime_modules_verified"]):
                try:
                    listed = observe("slforge list", lambda text: single_plugin_generation(text, args.plugin_id) is not None)
                    generation = single_plugin_generation(listed or "", args.plugin_id)
                    results["listed"] = generation is not None
                    results["listed_generation"] = generation
                    if generation is not None:
                        info = observe(f"slforge info {args.plugin_id}", lambda text: (
                            roster_generation(text, args.plugin_id, manifest.get("dependencies", [])) == generation
                        ))
                        results["info"] = info is not None
                    if results["info"]:
                        reply = observe(f"{HELLO_COMMAND} e2e", lambda text: has_message(text, "Hello, e2e!"))
                        results["hello_reply"] = reply is not None
                    if results["hello_reply"]:
                        results["unloaded"], results["empty_roster"] = verify_unload(observe, args.plugin_id)
                    if results["empty_roster"] and generation is not None:
                        results.update(verify_operator_cycle(observe, args.plugin_id, manifest.get("dependencies", []), generation))
                except OSError as error:
                    results["command_error"] = str(error)
            if should_request_quit(startup_state, process.poll()):
                try:
                    send("quit")
                    results["quit_sent"] = True
                except OSError as error:
                    results["command_error"] = str(error)
            try:
                process.wait(timeout=60 if results["quit_sent"] else 5)
            except subprocess.TimeoutExpired:
                results["forced_kill"] = True
                process.kill()
                process.wait(timeout=10)
            results["exit_code"] = process.returncode
        finally:
            if process.poll() is None:
                process.kill()
                process.wait(timeout=10)

    text = host_log.read_text(encoding="utf-8", errors="replace")
    results.update(
        {
            "rid": args.rid,
            "plugin_id": args.plugin_id,
            "template": args.template,
            "plugin_root": str(copy_plugin_root),
            "config_source": config_source,
            "sdk_dll": str(sdk_dll),
            "server_binary": str(server),
            "built_entry": str(built),
            "plugin_load_line": has_message(text, "SLForge: started: 1 active, 0 refused."),
            "plugin_enabled_log": has_message(text, f"[SLForge:{args.plugin_id}] INFO: Hello from {args.plugin_id}!"),
            "greenfield_start_complete": startup_output(text) == ("started", None),
            "clean_shutdown": any(has_message(text, f"SLForge: {name} shutdown acknowledged")
                                  for name in ("Greenfield", "greenfield")),
        }
    )
    if private_expected is not None and lifecycle_passed(results) and results["private_runtime_modules_verified"]:
        try:
            results["private_runtime_missing_root"] = private_missing_root_control(
                install, out, server.name, args.port, data_dir, environment, args.startup_timeout, args.rid)
        except (OSError, SystemExit, subprocess.SubprocessError) as error:
            results["private_runtime_missing_root"] = {"setup_error": str(error)}
    (out / "results.json").write_text(json.dumps(results, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    print(json.dumps(results, indent=2, sort_keys=True))
    if not e2e_passed(results):
        fail(f"E2E assertions failed; see {host_log} and {out / 'results.json'}")
    print(f"E2E PASS: {args.plugin_id} autoloaded, explicitly loaded, reloaded, answered, and unloaded on {args.rid}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
