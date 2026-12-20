"""Score real PlayerArrivalWitness stdout, not synthetic dispatch receipts."""
import argparse
import re
from pathlib import Path

TAGS = re.compile(r"ARRIVAL:(enabled|disabled|(?:added|joined):(?:typed|virtual):-?\d+:\d+:-?\d+:\d+)(?![\w:])")
ORDER = ["added:typed", "added:virtual", "joined:typed", "joined:virtual"]

def need(ok, detail):
    if not ok:
        raise ValueError(detail)

def read(path):
    return [match.group(1) for match in TAGS.finditer(path.read_text(encoding="utf-8-sig"))]

def active(rows):
    need(len(rows) == 10 and rows[0] == "enabled" and rows[-1] == "disabled",
         "expected two complete real player arrivals between enable and disable")
    epochs = []
    for start in (1, 5):
        fields = [line.split(":") for line in rows[start:start+4]]
        need([":".join(row[:2]) for row in fields] == ORDER, "wrong or duplicate callback order")
        ids = [tuple(map(int, row[2:])) for row in fields]
        need(len(set(ids)) == 1, "identity changed between facts or callbacks")
        conn, net, _, epoch = ids[0]
        need(conn >= 0 and net > 0 and epoch > 0, "missing real player identity")
        epochs.append(epoch)
    need(epochs[0] != epochs[1], "reconnect reused a player incarnation")

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("named", "green", "off", "no_probe"):
        parser.add_argument(key, type=Path)
    args = parser.parse_args()
    active(read(args.named))
    active(read(args.green))
    need(read(args.off) == ["enabled", "disabled"], "off route delivered or fixture did not boot")
    need(not read(args.no_probe), "unsubscribed arm loaded a probe")
    print("PASS arrival callbacks: Named, Greenfield, off, no probe; inspect independent bot/native/cost receipts")

if __name__ == "__main__":
    main()
