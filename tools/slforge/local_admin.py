#!/usr/bin/env python3
"""Local-only SLRusted operator. Uses the existing sl-console TCP wire protocol.

This is an original, dependency-free reference supervisor, not a copy of LocalAdmin-V2.
The server process is a child started by this tool. No external servers are contacted.
"""
from __future__ import annotations

import argparse
import collections
import datetime
import logging
import logging.handlers
import os
import queue
import socket
import struct
import subprocess
import sys
import threading
import time
from pathlib import Path

MAX_TEXT = 1024 * 1024
MAX_COMMAND = 24000
COLORS = (30, 34, 32, 36, 31, 35, 33, 37, 90, 94, 92, 96, 91, 95, 93, 97)
CONTROL = {16: "round restarted", 17: "idle entered", 18: "idle exited", 19: "exit action reset",
           20: "exit action shutdown", 21: "exit action silent shutdown", 22: "exit action restart",
           23: "heartbeat"}


class ProtocolError(ValueError):
    pass


class Decoder:
    def __init__(self) -> None:
        self.buffer = bytearray()

    def feed(self, data: bytes) -> list[tuple[int, str | None]]:
        self.buffer.extend(data)
        result = []
        offset = 0
        while offset < len(self.buffer):
            code = self.buffer[offset]
            if code in CONTROL:
                result.append((code, None))
                offset += 1
                continue
            if not 0 <= code <= 15:
                raise ProtocolError(f"unknown output code {code}")
            if len(self.buffer) - offset < 5:
                break
            length = struct.unpack_from("<i", self.buffer, offset + 1)[0]
            if not 0 <= length <= MAX_TEXT:
                raise ProtocolError(f"invalid text frame length {length}")
            end = offset + 5 + length
            if end > len(self.buffer):
                break
            text = bytes(self.buffer[offset + 5:end]).decode("utf-8", errors="replace")
            result.append((code, text))
            offset = end
        del self.buffer[:offset]
        if len(self.buffer) > MAX_TEXT + 5:
            raise ProtocolError("frame buffer limit exceeded")
        return result


def command_frame(command: str) -> bytes:
    if not command.strip() or any(c in command for c in "\r\n\0"):
        raise ValueError("command must be a non-empty single line")
    data = command.encode("utf-8", errors="strict")
    if len(data) > MAX_COMMAND:
        raise ValueError("command too long")
    return struct.pack("<i", len(data)) + data


class RestartBudget:
    def __init__(self, maximum: int, window: float) -> None:
        self.maximum = maximum
        self.window = window
        self.restarts: collections.deque[float] = collections.deque()

    def take(self, now: float) -> bool:
        while self.restarts and self.restarts[0] <= now - self.window:
            self.restarts.popleft()
        if len(self.restarts) >= self.maximum:
            return False
        self.restarts.append(now)
        return True


def terminal_safe(text: str) -> str:
    # Never allow untrusted server/player text to inject terminal escape sequences.
    return "".join(c if c in "\n\t" or ord(c) >= 32 and not 127 <= ord(c) <= 159 else "�" for c in text)


class Output:
    def __init__(self, log: Path | None, color: bool) -> None:
        self.color = color and sys.stdout.isatty()
        self.logger = logging.Logger("slforge-localadmin")
        self.handler = None
        if log is not None:
            log.parent.mkdir(parents=True, exist_ok=True)
            self.handler = logging.handlers.RotatingFileHandler(log, maxBytes=8*1024*1024,
                                                               backupCount=4, encoding="utf-8")
            self.handler.setFormatter(logging.Formatter("%(asctime)s %(message)s"))
            self.logger.addHandler(self.handler)
        else:
            self.logger.addHandler(logging.NullHandler())

    def write(self, text: str, color: int | None = None) -> None:
        text = terminal_safe(text)
        self.logger.info(text)
        stamp = datetime.datetime.now().astimezone().strftime("%H:%M:%S")
        line = f"[{stamp}] {text}"
        if self.color and color is not None:
            line = f"\x1b[{COLORS[color]}m{line}\x1b[0m"
        print(line, flush=True)

    def close(self) -> None:
        if self.handler is not None:
            self.handler.close()


def input_reader(commands: queue.Queue[str]) -> None:
    for line in sys.stdin:
        commands.put(line.rstrip("\r\n"))
    commands.put(":stop")


def pipe_reader(pipe, lines: queue.Queue[str]) -> None:
    # Bounded reads avoid a malformed child log line consuming unbounded memory.
    with pipe:
        while data := pipe.readline(64*1024):
            try:
                lines.put_nowait(data.decode("utf-8", errors="replace").rstrip("\r\n"))
            except queue.Full:
                # TCP protocol remains the canonical stream. Only extra stdout/stderr is dropped.
                pass


def terminate_child(child: subprocess.Popen, grace: float = 3.0) -> None:
    if child.poll() is not None:
        return
    child.terminate()
    try:
        child.wait(timeout=grace)
    except subprocess.TimeoutExpired:
        child.kill()
        child.wait(timeout=grace)


def supervise_once(argv: list[str], cwd: Path, commands: queue.Queue[str], output: Output,
                   startup_timeout: float, heartbeat_timeout: float) -> tuple[int, bool]:
    """Returns child code and whether an operator/exit-action requested restart."""
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as listener:
        listener.bind(("127.0.0.1", 0))
        listener.listen(1)
        listener.settimeout(0.1)
        port = listener.getsockname()[1]
        child = subprocess.Popen([*argv, f"-console{port}", "-heartbeat"], cwd=cwd,
                                 stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                                 stderr=subprocess.STDOUT, shell=False)
        output.write(f"Started child PID {child.pid}; console loopback port {port}")
        extra: queue.Queue[str] = queue.Queue(maxsize=512)
        thread = threading.Thread(target=pipe_reader, args=(child.stdout, extra), daemon=True)
        thread.start()
        connection = None
        restart_requested = False
        intentional_stop = False
        stop_deadline = None
        exit_action = 19
        last_heartbeat = None
        start = time.monotonic()
        decoder = Decoder()
        try:
            while True:
                for _ in range(64):
                    try:
                        output.write("[child] " + extra.get_nowait())
                    except queue.Empty:
                        break
                now = time.monotonic()
                if connection is None:
                    try:
                        connection, _ = listener.accept()
                        connection.settimeout(0.1)
                        output.write("Server console connected")
                    except socket.timeout:
                        pass
                    if connection is None and now-start>startup_timeout:
                        raise TimeoutError("server did not connect to LocalAdmin")
                if connection is not None:
                    try:
                        data = connection.recv(65536)
                        if not data:
                            # Child may be flushing and exiting. Do not reconnect to a different process.
                            connection.close()
                            connection = None
                            if child.poll() is None:
                                try:
                                    child.wait(timeout=2)
                                except subprocess.TimeoutExpired:
                                    raise ConnectionError("server closed console while still running")
                        else:
                            for code, text in decoder.feed(data):
                                if text is not None:
                                    output.write(text, code)
                                elif code == 23:
                                    last_heartbeat = time.monotonic()
                                else:
                                    output.write(CONTROL[code])
                                    if code in (19,20,21,22):
                                        exit_action = code
                    except socket.timeout:
                        pass
                for _ in range(16):
                    try:
                        command = commands.get_nowait()
                    except queue.Empty:
                        break
                    if command in (":stop", ":restart"):
                        intentional_stop = command == ":stop"
                        restart_requested = command == ":restart"
                        stop_deadline = time.monotonic() + 10
                        if connection is not None:
                            connection.sendall(command_frame("quit"))
                        else:
                            terminate_child(child)
                    elif command == ":status":
                        output.write(f"PID={child.pid}; connected={connection is not None}; heartbeat={last_heartbeat is not None}")
                    elif command == ":help":
                        output.write(":status, :stop, :restart, :help; other lines are sent to the server")
                    elif connection is not None and stop_deadline is None:
                        try:
                            connection.sendall(command_frame(command))
                        except ValueError as error:
                            output.write(str(error), 12)
                    else:
                        output.write("Command not sent: server unavailable or stopping", 14)
                code = child.poll()
                if code is not None:
                    if connection is not None:
                        # Give final frames one bounded opportunity to arrive (not an open-ended wait).
                        deadline = time.monotonic()+0.3
                        while time.monotonic()<deadline:
                            try:
                                data = connection.recv(65536)
                            except socket.timeout:
                                break
                            if not data:
                                break
                            for control, text in decoder.feed(data):
                                if text is not None:
                                    output.write(text, control)
                                elif control in (19,20,21,22):
                                    exit_action=control
                    if intentional_stop or exit_action in (20,21) and not restart_requested:
                        return 0 if intentional_stop else code, False
                    return code, restart_requested or exit_action in (19,22) or code != 0
                now=time.monotonic()
                if stop_deadline is not None and now>stop_deadline:
                    terminate_child(child)
                    return 0 if intentional_stop else 1, restart_requested
                if stop_deadline is None and connection is not None:
                    base=last_heartbeat if last_heartbeat is not None else start
                    limit=heartbeat_timeout if last_heartbeat is not None else startup_timeout
                    if now-base>limit:
                        raise TimeoutError("server heartbeat timed out")
        except (OSError,ProtocolError,TimeoutError) as error:
            output.write(f"Console failure: {error}",12)
            terminate_child(child)
            return 0 if intentional_stop else 1, not intentional_stop
        except KeyboardInterrupt:
            output.write("Operator interrupted supervisor")
            if connection is not None:
                try:
                    connection.sendall(command_frame("quit"))
                    child.wait(timeout=5)
                except (OSError,subprocess.TimeoutExpired):
                    terminate_child(child)
            return 0,False
        finally:
            if connection is not None:
                connection.close()
            terminate_child(child)
            thread.join(timeout=1)


def main() -> int:
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--server",type=Path,required=True)
    parser.add_argument("--cwd",type=Path)
    parser.add_argument("--log",type=Path,default=Path("localadmin.log"))
    parser.add_argument("--no-color",action="store_true")
    parser.add_argument("--max-restarts",type=int,default=4)
    parser.add_argument("--restart-window",type=float,default=480)
    parser.add_argument("--startup-timeout",type=float,default=90)
    parser.add_argument("--heartbeat-timeout",type=float,default=20)
    parser.add_argument("server_args",nargs=argparse.REMAINDER)
    args=parser.parse_args()
    if args.max_restarts<0 or min(args.restart_window,args.startup_timeout,args.heartbeat_timeout)<=0:
        parser.error("restart limit must be nonnegative and timeouts positive")
    extra=args.server_args[1:] if args.server_args[:1]==["--"] else args.server_args
    if any(x.startswith(("-console","-stdout","-key")) or x=="-heartbeat" for x in extra):
        parser.error("the supervisor owns server console and heartbeat arguments")
    server=args.server.resolve(strict=True)
    cwd=args.cwd.resolve(strict=True) if args.cwd else server.parent
    output=Output(args.log,not args.no_color)
    commands: queue.Queue[str]=queue.Queue(maxsize=128)
    threading.Thread(target=input_reader,args=(commands,),daemon=True).start()
    budget=RestartBudget(args.max_restarts,args.restart_window)
    try:
        while True:
            code,restart=supervise_once([str(server),*extra],cwd,commands,output,args.startup_timeout,args.heartbeat_timeout)
            if not restart:
                return code if code>=0 else 1
            if not budget.take(time.monotonic()):
                output.write("Restart budget exhausted; no new child started",12)
                return 1
            output.write("Restarting owned server process",14)
            time.sleep(1)
    finally:
        output.close()


if __name__ == "__main__":
    raise SystemExit(main())
