"""Score real PlayerArrivalWitness stdout, not synthetic dispatch receipts."""
import argparse
import re
from pathlib import Path

TAGS = re.compile(r"ARRIVAL:(enabled|disabled|(?:added|joined):(?:typed|virtual):-?\d+:\d+:-?\d+:\d+)(?![\w:])")
NATIVE_JOIN = re.compile(r"\bplayer (-?\d+) joined on connection (-?\d+) \(net id (\d+)\)")
NATIVE_DUPLICATE = re.compile(r"\bconnection (-?\d+) asked for a second player\b")
COST = re.compile(r"SLForge cost ([^/\s]+)/(player_added|player_joined): "
                  r"calls=(\d+) total_ns=\d+ max_ns=\d+ rejected=(\d+) dropped=(\d+)")
ANY_COST = re.compile(r"SLForge cost (?:[^/\s]+/[^:\s]+: calls=|attribution is empty or unavailable)")
ARRIVAL_COST_LINE = re.compile(r"SLForge cost [^/\s]+/(?:player_added|player_joined):")
OLD_REFUSAL = "private Greenfield player arrival requested but its full event prefix is unsupported"
GREEN_READY = "SLForge: greenfield startup complete;"
OWNER = "witness.local.player-arrival"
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
    return text, rows, [(int(conn), int(net), int(player)) for player, conn, net in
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

def costs(text, delivered):
    second_join = list(NATIVE_JOIN.finditer(text))[-1].end()
    need(ANY_COST.search(text, second_join), "owner-thread cost command produced no observed receipt")
    values = COST.findall(text, second_join)
    need(len(values) == len(ARRIVAL_COST_LINE.findall(text)),
         "arrival cost was malformed or preceded the controlled snapshot")
    expected = [(OWNER, fact, "2", "0", "0") for fact in ("player_added", "player_joined")]
    need(sorted(values) == (expected if delivered else []), "wrong per-route cost rows")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("named", "green", "off", "no_probe", "old_off", "old_request"):
        parser.add_argument(key, type=Path)
    args = parser.parse_args()
    for path in (args.named, args.green):
        text, markers, native = read(path)
        active(markers, native)
        costs(text, delivered=True)
    for path, enabled in ((args.off, True), (args.no_probe, False), (args.old_off, True)):
        text, markers, _ = read(path)
        need(GREEN_READY in text and OLD_REFUSAL not in text, f"{path}: Greenfield did not start")
        need(markers == (["enabled", "disabled"] if enabled else []), f"{path}: unexpected callback or roster")
        costs(text, delivered=False)
    text, markers, _ = read(args.old_request)
    need(text.count(OLD_REFUSAL) == 1 and GREEN_READY not in text,
         "old producer did not produce the precise capability refusal")
    # Refusal precedes a real client trajectory. Startup may construct and clean up
    # a plugin, but no arrival callback or registered Greenfield route can run.
    need(text.index(OLD_REFUSAL) < NATIVE_JOIN.search(text).start() and
         markers in ([], ["enabled", "disabled"]) and not ARRIVAL_COST_LINE.search(text),
         "old producer delivered, charged, or left the witness enabled")
    print("PASS arrival callbacks, native negative, observed per-route costs, off/no-probe, and old producer")


if __name__ == "__main__":
    main()
