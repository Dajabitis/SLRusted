#!/usr/bin/env python3
"""Operator-console driver for the Stage 6 plugin laboratory.

This is a console command driver, not a full game client harness. It starts a
local server, waits, types the scenario's console steps into the server console,
and records the combined server output. Client-dependent steps require a stock
client on loopback; their console steps still run, but their observable result is
not asserted by this script.

Heavy run policy: every real invocation requires --authorize-heavy-run. Static
inspection is available with --dry-run and needs neither a server nor a slot.
"""
from __future__ import annotations

import argparse
import json
import re
import shutil
import subprocess
import sys
import threading
import time
from pathlib import Path

LAB_ROOT = Path(__file__).resolve().parent.parent
SCENARIO_FILE = LAB_ROOT / "scenarios" / "lab-scenarios.json"
DEFAULT_ARGS = [
    "--offline",
    "--bind",
    "127.0.0.1",
    "--port",
    "7777",
    "--tickrate",
    "120",
    "--config",
    "slrusted.toml",
    "--data",
    "data",
    "-appdatapath",
    "AppData",
]
LOAD_ORDER = [
    "WelcomePlugin",
    "AdminTools",
    "CustomItems",
    "DamageController",
    "RoundManager",
    "CustomRoles",
    "WorldController",
    "PluginCommunication",
    "PluginCommunicationConsumer",
    "LifecycleStress",
    "FaultInjection",
]
LOOPBACK = re.compile(r"^(127\.0\.0\.1|::1|\[::1\])$")


def require_loopback(args: list[str]) -> None:
    try:
        index = args.index("--bind")
    except ValueError as exc:
        raise SystemExit("refusing to start: --bind is required and must be loopback") from exc
    if index + 1 >= len(args) or not LOOPBACK.match(args[index + 1]):
        raise SystemExit("refusing to start: --bind must be 127.0.0.1, ::1 or [::1]")


def load_scenarios() -> dict:
    with SCENARIO_FILE.open("r", encoding="utf-8") as handle:
        return json.load(handle)


def select_scenarios(doc: dict, requested: str | None) -> list[dict]:
    scenarios = doc["scenarios"]
    if requested is None:
        return scenarios
    matches = [scenario for scenario in scenarios if scenario["id"].lower() == requested.lower()]
    if not matches:
        raise SystemExit("unknown scenario: %s" % requested)
    return matches


class ServerConsole:
    def __init__(self, argv: list[str], cwd: Path, log_path: Path):
        self.lines: list[str] = []
        self.log_path = log_path
        self.handle = log_path.open("w", encoding="utf-8")
        self.process = subprocess.Popen(
            argv,
            cwd=str(cwd),
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            encoding="utf-8",
            errors="replace",
            bufsize=1,
        )
        self.reader = threading.Thread(target=self._read, daemon=True)
        self.reader.start()

    def _read(self) -> None:
        assert self.process.stdout is not None
        for line in self.process.stdout:
            text = line.rstrip("\r\n")
            self.lines.append(text)
            self.handle.write(text + "\n")
            self.handle.flush()

    def send(self, command: str, echo: bool = True) -> None:
        if self.process.poll() is not None:
            raise RuntimeError("server exited before command: %s" % command)
        assert self.process.stdin is not None
        self.process.stdin.write(command + "\n")
        self.process.stdin.flush()
        if echo:
            print("console> " + command)

    def stop(self, timeout: float) -> None:
        try:
            if self.process.poll() is None:
                self.send("quit", echo=True)
                self.process.wait(timeout=timeout)
        except Exception:
            if self.process.poll() is None:
                self.process.terminate()
                try:
                    self.process.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    self.process.kill()
        finally:
            self.reader.join(timeout=2)
            self.handle.close()


def bootstrap_commands(scenario_id: str) -> list[str]:
    if scenario_id == "LAB-LOAD-01":
        return []
    return ["slforge load " + folder for folder in LOAD_ORDER]


def print_dry_run(scenarios: list[dict], bootstrap_all: bool) -> None:
    for scenario in scenarios:
        print("=" * 72)
        print("%s  %s" % (scenario["id"], scenario["title"]))
        print("requiresClient=%s" % scenario.get("requiresClient", False))
        if bootstrap_all and scenario["id"] != "LAB-LOAD-01":
            print("-- bootstrap (not shown as scenario steps) --")
            for command in bootstrap_commands(scenario["id"]):
                print("  console: " + command)
        for step in scenario["steps"]:
            if "console" in step:
                print("  console: " + step["console"])
                print("    expect: " + step.get("expect", "(unspecified)"))
            elif "client" in step:
                print("  client:  " + step["client"])
                print("    expect: " + step.get("expect", "(unspecified)"))
        print()


def run(args: argparse.Namespace) -> int:
    doc = load_scenarios()
    scenarios = select_scenarios(doc, args.scenario)
    if args.dry_run:
        print_dry_run(scenarios, args.bootstrap == "all")
        return 0

    if not args.authorize_heavy_run:
        raise SystemExit(
            "refused: a real lab run starts a server. Pass --authorize-heavy-run only after "
            "the Lead records a released Sem slot."
        )

    server = Path(args.server).resolve()
    if not server.is_file():
        raise SystemExit("server executable not found: %s" % server)
    workdir = Path(args.workdir).resolve() if args.workdir else server.parent
    if not workdir.is_dir():
        raise SystemExit("working directory not found: %s" % workdir)

    server_args = args.arg if args.arg else DEFAULT_ARGS
    require_loopback(server_args)
    log_path = Path(args.log).resolve() if args.log else (LAB_ROOT / "harness" / "last-run.log")
    log_path.parent.mkdir(parents=True, exist_ok=True)

    for scenario in scenarios:
        argv = [str(server)] + list(server_args)
        print("=" * 72)
        print("scenario %s: %s" % (scenario["id"], scenario["title"]))
        print("log: %s" % log_path)
        console = ServerConsole(argv, workdir, log_path)
        console_steps = 0
        skipped_client = 0
        try:
            time.sleep(args.startup_wait)
            if console.process.poll() is not None:
                raise RuntimeError("server exited during startup; see log")

            if args.bootstrap == "all":
                for command in bootstrap_commands(scenario["id"]):
                    console.send(command)
                    time.sleep(args.command_delay)

            for step in scenario["steps"]:
                if "console" in step:
                    console.send(step["console"])
                    console_steps += 1
                    time.sleep(args.command_delay)
                elif "client" in step:
                    if args.skip_client:
                        skipped_client += 1
                        console.send("say [lab-harness] SKIPPED client step: " + step["client"], echo=False)
                    else:
                        print("CLIENT STEP (perform in the stock client): " + step["client"])
                        print("expected: " + step.get("expect", "(unspecified)"))
                        input("Press Enter after completing the client step: ")
                    time.sleep(args.command_delay)
            time.sleep(args.settle)
        finally:
            console.stop(args.shutdown_wait)

        print("scenario %s: ran %d console steps, skipped %d client steps" % (scenario["id"], console_steps, skipped_client))
        print("The log is evidence of the console exchange, not automatic acceptance of every expected line.")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--server", help="path to slrusted.exe / slrusted")
    parser.add_argument("--workdir", help="server working directory (default: directory of --server)")
    parser.add_argument("--arg", action="append", help="one server argument; repeatable; defaults to a loopback configuration")
    parser.add_argument("--scenario", help="scenario id, e.g. LAB-BUS-01 (default: all)")
    parser.add_argument("--bootstrap", choices=("all", "none"), default="all",
                        help="load all lab packages before the scenario; LAB-LOAD-01 never bootstraps")
    parser.add_argument("--skip-client", action="store_true", help="do not pause for client steps; mark them SKIPPED")
    parser.add_argument("--startup-wait", type=float, default=15.0)
    parser.add_argument("--command-delay", type=float, default=0.8)
    parser.add_argument("--settle", type=float, default=2.0)
    parser.add_argument("--shutdown-wait", type=float, default=10.0)
    parser.add_argument("--log", help="combined server log path (default: harness/last-run.log)")
    parser.add_argument("--dry-run", action="store_true", help="print the scenario steps; start nothing")
    parser.add_argument("--authorize-heavy-run", action="store_true", help="required for a real server run")
    args = parser.parse_args()
    if args.dry_run:
        return run(args)
    if not args.server:
        parser.error("--server is required for a real run")
    return run(args)


if __name__ == "__main__":
    sys.exit(main())
