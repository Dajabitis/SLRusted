"""Score real PlayerArrivalWitness stdout, not synthetic dispatch receipts."""
import argparse
import re
from pathlib import Path

TAGS = re.compile(r"ARRIVAL:(enabled|disabled|(?:added|joined):(?:typed|virtual):-?\d+:\d+:-?\d+:\d+)(?![\w:])")
NATIVE_JOIN = re.compile(r"\bplayer (-?\d+) joined on connection (-?\d+) \(net id (\d+)\)")
NATIVE_DUPLICATE = re.compile(r"\bconnection (-?\d+) asked for a second player\b")
ORDER = ["added:typed", "added:virtual", "joined:typed", "joined:virtual"]

def need(ok, detail):
    if not ok:
        raise ValueError(detail)

def read(path):
    text = path.read_text(encoding="utf-8-sig")
    rows = [match.group(1) for match in TAGS.finditer(text)]
    need(text.count("ARRIVAL:") == len(rows), f"{path}: malformed arrival marker")
    joins = list(NATIVE_JOIN.finditer(text))
    duplicates = list(NATIVE_DUPLICATE.finditer(text))
    need(len(joins) == 2 and len(duplicates) == 1, f"{path}: missing/extra native admission or refusal")
    duplicate = duplicates[0]
    need(joins[0].start() < duplicate.start() < joins[1].start(),
         f"{path}: duplicate was not refused between real admissions")
    need(duplicate.group(1) == joins[0].group(2), f"{path}: wrong duplicate peer")
    return rows, [(int(conn), int(net), int(player)) for player, conn, net in
                  (m.groups() for m in joins)]

def active(rows, native_ids):
    need(len(rows) == 10 and rows[0] == "enabled" and rows[-1] == "disabled",
         "expected two complete real player arrivals between enable and disable")
    epochs = []
    for start in (1, 5):
        fields = [line.split(":") for line in rows[start:start+4]]
        need([":".join(row[:2]) for row in fields] == ORDER, "wrong or duplicate callback order")
        ids = [tuple(map(int, row[2:])) for row in fields]
        need(len(set(ids)) == 1, "identity changed between facts or callbacks")
        conn, net, player, epoch = ids[0]
        need((conn, net, player) == native_ids[(start - 1) // 4], "managed/native identity mismatch")
        need(conn >= 0 and net > 0 and epoch > 0, "missing real player identity")
        epochs.append(epoch)
    need(epochs[0] != epochs[1], "reconnect reused a player incarnation")

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("named", "green", "off", "no_probe"):
        parser.add_argument(key, type=Path)
    args = parser.parse_args()
    active(*read(args.named))
    active(*read(args.green))
    need(read(args.off)[0] == ["enabled", "disabled"], "off route delivered or fixture did not boot")
    need(not read(args.no_probe)[0], "unsubscribed arm loaded a probe")
    print("PASS arrival callbacks: Named, Greenfield, off, no probe; native admissions and duplicate refusal matched; cost/old-provider receipts separate")

if __name__ == "__main__":
    main()
