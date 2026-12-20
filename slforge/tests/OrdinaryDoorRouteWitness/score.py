"""Score existing exact installed ordinary-door fixture artifacts without rerunning anything."""
import argparse
import json
from pathlib import Path
import re


def require(result, why):
    if not result:
        raise ValueError(why)


def score(report, bot_exit, bot_stderr, server_out):
    require(bot_exit == 0 and report["ok"] is True and report["failure"] is None,
            "bot or graceful server stop did not succeed")
    require(report["name"] == "ordinary-door-abi-witness" and report["seed"] == 12345,
            "wrong exact scenario")
    expected = ["join", "console", "wait_role", "ordinary_door_witness"]
    steps = report["steps"]
    require([step["action"] for step in steps] == expected
            and all(step["ok"] is True and step["attempts"] == 1 for step in steps),
            "missing, unsuccessful, repeated or unexpected steps")
    client = re.findall(
        r"^DOOR_ROUTE_CLIENT target=(\d+) collider=(\d+) actor_net=(\d+) actor_id=(-?\d+) before=0 after=1$",
        bot_stderr, re.M)
    require(len(client) == 1, "expected exactly one client-observed closed-to-open edge")
    target, collider, player_net, player_id = map(int, client[0])
    require(target > 0 and player_net > 0 and player_id > 0 and 0 <= collider <= 255,
            "invalid captured player identity or collider")
    lines = re.sub(r"\x1b\[[0-9;]*m", "", server_out).splitlines()
    markers = [(i, line.removeprefix("DOOR_ROUTE_WITNESS ")) for i, line in enumerate(lines)
               if line.startswith("DOOR_ROUTE_WITNESS ")]
    require(len(markers) == 4 and markers[0][1] == "enable" and markers[-1][1] == "disable",
            "expected one enable, one typed/virtual pair, and one disable")
    typed, virtual = (markers[i][1].split(";") for i in [1, 2])
    require(len(typed) == 8 and typed[0] == "typed" and virtual == ["virtual", *typed[1:]],
            "unexpected or conflicting typed/virtual record")
    door, panel, conn, net, ra_id, incarnation, opened = map(int, typed[1:])
    require((door, panel, net, ra_id, opened) == (target, collider, player_net, player_id, 1)
            and conn >= 0 and incarnation > 0, "client or managed payload mismatch")
    ordinary = [(i, int(match[1]), match[2]) for i, line in enumerate(lines)
                if (match := re.search(r"connection (\d+): door interaction ([A-Za-z]+(?:\(\d+\))?)\s*$", line))]
    require(len(ordinary) == 2, "expected two real ordinary command outcomes")
    require([(c, action) for _, c, action in ordinary] == [(conn, "Ignored"), (conn, f"Opened({target})")],
            "expected same player's distant no-op then exact successful door")
    require(markers[0][0] < ordinary[0][0] < markers[1][0] < markers[2][0] <
            ordinary[1][0] < markers[3][0], "callback did not run inline before the native success echo")
    return {"ok": True, "door": door, "collider": panel, "connection": conn,
            "actor_net_id": net, "actor_id": ra_id, "incarnation": incarnation,
            "ordinary_outcomes": ["Ignored", "Opened"], "typed": 1, "virtual": 1,
            "phase": "before ordinary native command echo"}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--report", type=Path, required=True)
    parser.add_argument("--bot-exit", type=Path, required=True)
    parser.add_argument("--bot-stderr", type=Path, required=True)
    parser.add_argument("--server-stdout", type=Path, required=True)
    args = parser.parse_args()
    def read(path):
        return path.read_text(encoding="utf-8-sig")
    print(json.dumps(score(json.loads(read(args.report)), int(read(args.bot_exit)),
                           read(args.bot_stderr), read(args.server_stdout)), indent=2))


if __name__ == "__main__":
    main()
