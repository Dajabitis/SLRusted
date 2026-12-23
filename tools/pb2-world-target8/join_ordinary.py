"""Join exact PB2 evidence for review. Never write runtime filenames."""
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import authored_mirror_five as e
import room_values
import room_sync

from catalog_scripts import CATALOG
from scene_values import SCRIPTS


PINS = {
    "catalog02": CATALOG, "player-mirror14": "b8f2c8de7f8224cd5e065cfead69a9a0c91fd90d5a161866e469b34f218b3f7d",
    "player-effects14": "2e168adaa3ab6618cad0a55c1f6f35db15099cca2adb208d84a0800be4f78ed5",
    "scene08": "a4d35cee6ca43820c72a3e1981c5279c60bfe7a36cd141cae6913bbb6a23eaf0",
    "resources11": "cdfe6a1176987dd7e3335ce7c86afa3f730f72fb30bbdef29b4c4443a26cdb8b",
    "sync13": room_values.SYNC,
    "values13": "a52ac2e5234dbf2478d638b2fb9c62258b831ce1b83479091067e18892881dcc",
    "scene-resources01": SCRIPTS,
}
WINDOWS = "e716ab64116358bc7615b609547a9cddc6a9024e83fa5a77c33fd8af6b20ad08"
LINUX = "69fba3f73546a26ea186e0ac4d0a912e5bdf8e3c716fd083501a58e1f7fda56d"
FRAGMENT = "1c602818de724aaf9ef012f6fdfebaef9a3b47d6cd2ebb43c28c095906d411a2"


def validate_slot(types, slot):
    name = slot["script"]
    e.guard(types[name]["assembly"] == slot["assembly"], "Wrong module")
    declared = room_values.declared(types, name)
    present, missing = set(slot["authored"]), set(slot["absent"])
    e.guard(not present & missing and present | missing == set(declared), "SyncVar coverage mismatch")
    e.guard(type(slot["enabled"]) is bool, "Invalid enabled flag")
    room_sync.settings(dict(syncDirection=slot["sync_direction"], syncMode=slot["sync_mode"],
                            syncInterval=slot["sync_interval"]))


def join(base):
    folder = base / "PB2-Ordinary-Mirror-Five"
    inputs = {k: json.loads(e.pinned(folder / (k + ".json"), pin)) for k, pin in PINS.items()}
    run = base / "PB2-Ordinary-Contracts-Run15"
    win, linux = [json.loads(e.pinned(run / os / "ordinary-contracts.json", pin))
                  for os, pin in (("windows", WINDOWS), ("linux", LINUX))]
    for key in win.keys() - {"platform", "inputs"}:
        e.guard(win[key] == linux[key], "Platform contract divergence")
    section = base / "PB2-Ordinary-Schema-Observed-20261223-01" / "pb2-ordinary-schema-fragment-v2.json"
    fragment = json.loads(e.pinned(section, FRAGMENT))
    types = {x["name"]: x for x in win["contracts"]["behaviours"]}
    rpc = [r["hash"] for x in types.values() for r in x["remote_calls"]]
    e.guard(len(set(rpc)) == len(rpc) == 70, "RPC collision")
    writers = dict(win["contracts"]["writers"])
    for message in win["message_catalog"]:
        e.guard(writers.setdefault(message["name"], message["writer"]) == message["writer"],
                "Conflicting message writer")
    owners = {r["source_key"]: r for r in inputs["catalog02"]["rows"]}
    joined = {}
    values = inputs["values13"]["components"]
    used = set()
    for row in inputs["sync13"]["rows"]:
        key = row["source_key"]
        owner = owners[key]
        for field in ("object", "local_scale", "local_rotation", "local_position", "authored_asset_id"):
            e.guard(owner[field] == row[field], "Room envelope mismatch")
        slots = []
        for slot in row["ordered_components"]:
            name = slot["type"]
            entry = dict(slot, script=name)
            if room_values.declared(types, name):
                component = str(slot["component"])
                record = values[component]
                e.guard(record["type"] == name, "Slot type mismatch")
                entry.update(record)
                used.add(component)
            else:
                entry.update(authored={}, absent=[])
            validate_slot(types, entry)
            slots.append(entry)
        joined[key] = dict(**owner, known_slots=slots, issues=row["issues"],
                           reserved_candidates=row["reserved_candidates"],
                           subtree_has_waypoint=row["subtree_has_waypoint"])
    e.guard(used == set(values), "Unconsumed room state")
    for row in inputs["scene08"]["scene"] + inputs["resources11"]["resources"]:
        key = row["source_key"]
        e.guard(key not in joined and all(row[k] == v for k, v in owners[key].items()), "Conflicting owner")
        order = inputs["scene-resources01"]["rows"][key]
        player = inputs["player-mirror14"]
        if key == player["source_key"]:
            e.guard(player["owner"] == owners[key], "Player envelope mismatch")
            row["all_slots"] = player["slots"]
            missing = [s["index"] for s in player["slots"] if s["script"] not in types]
            e.guard(missing == [7, 8, 15], "Unexpected Player boundary")
            row["unresolved_indices"] = missing
            e.guard([x["index"] for x in player["slots"]] == list(range(24)), "Player order")
            e.guard(len({x["component"] for x in player["slots"]}) == 24, "Duplicate component")
            row["known_slots"] = [s for s in player["slots"] if s["scope"] == "gameplay"]
            effects, = [s for s in row["known_slots"] if s["script"] == "PlayerEffectsController"]
            effects["effects"] = inputs["player-effects14"]["effects"]
        actual = [x["component"] for x in row.get("all_slots", row["known_slots"]) if x["script"] in types]
        expected = [x["component"] for x in order if x["script"] in types and
                    types[x["script"]]["assembly"] == x["assembly"]]
        e.guard(actual == expected, "Slot order mismatch")
        for slot in row["known_slots"]:
            validate_slot(types, slot)
        joined[key] = row
    e.guard(len(joined) == 580, "Unexpected cohort size")
    return dict(build=27538155, complete_runtime=False, format="pb2-ordinary-review-v1",
                evidence=dict(**PINS, windows=WINDOWS, linux=LINUX, fragment=FRAGMENT),
                version=fragment["stock_observations"]["game_version"], sections=fragment["sections"],
                message_catalog=win["message_catalog"], registered_writers=writers,
                contracts=win["contracts"], owners=joined,
                unresolved=["Player component contracts", "runtime initialization",
                            "effective asset selection", "custom payloads and object settings"])


if __name__ == "__main__":
    base, out = map(Path, sys.argv[1:])
    e.guard(out.name == "ordinary-joined15.json", "Review output only")
    report = join(base)
    raw = json.dumps(report, indent=2, allow_nan=False)
    with out.open("x", encoding="utf8") as file:
        file.write(raw)
    print(len(report["owners"]), len(report["registered_writers"]))
