"""Build the offline PB2 candidate from qualified contracts and exact local assets."""
import json
import sys
from pathlib import Path

import UnityPy
from UnityPy.helpers.Tpk import get_typetree_node

HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE), str(HERE.parent / "asset-extract"), str(HERE.parent / "schema-extract")]
from extract import Extractor, PREFAB_FILES
from identities import extract_identities
import authored_mirror_five as e
import room_values
import check_ordinary_candidate as verify

WINDOWS = "6afa95ac25e899a9d96bb01fbd30ab585ae33ccdc423a5753a751bc65e36f4ba"
LINUX = "015806729f5e3dfed8c963c0b36ecb1187ff192f2e9ae8c212815babcd8b3f52"
REVIEW = "5e6dd674b4b1f210c8a767a989a482bfa551c8e542e63b181115bf9072675b37"


def schema(base):
    run = base / "PB2-Ordinary-Contracts-Run16"
    win, linux = [json.loads(e.pinned(run / os / "ordinary-contracts.json", pin))
                  for os, pin in (("windows", WINDOWS), ("linux", LINUX))]
    for key in win.keys() - {"platform", "inputs"}:
        e.guard(win[key] == linux[key], "Contract mismatch")
    fragment = verify.checked_json(base / "PB2-Ordinary-Schema-Observed-20261223-01" /
                                   "pb2-ordinary-schema-fragment-v2.json", verify.FRAGMENT)
    body = win["contracts"]
    body.update(fragment["sections"])
    body["game_version"] = verify.observed_game_version(fragment)
    body["messages"] = win["message_catalog"]
    for msg in body["messages"]:
        e.guard(body["writers"].setdefault(msg["name"], msg["writer"]) == msg["writer"], "Writer mismatch")
    verify.check(body, fragment["sections"], body["game_version"])
    shapes = verify.checked_json(base / "PB2-Room-Shape-Readback-20261223-01" /
                                 "pb2-public-room-shapes.json",
                                 "10b760b7c101c33e802531d26befbd1b7f8dd73e83f7f9d4ae4788ade1b19839")
    shape = shapes["enum"]
    e.guard(shapes["steam_build_id"] == 27538155 and shape["name"] == "MapGeneration.RoomShape"
            and all(x["name"] != shape["name"] for x in body["enums"]), "Unexpected RoomShape")
    body["enums"].append(shape)
    body["enums"].sort(key=lambda x: x["name"])
    return body


class Dedicated(Extractor):
    def __init__(self, ref, player):
        super().__init__(ref / "SCPSL_Data")
        self.player = player
        self.generator = room_values.generator(ref, "6000.4.11f1",
            ("Assembly-CSharp.dll", "Pooling.dll", "Unity.RenderPipelines.HighDefinition.Runtime.dll",
             "Unity.RenderPipelines.Core.Runtime.dll"))
        self.unity_version = "6000.4.11f1"
        self.nodes = {}
        self.registries = set()

    def player_effects(self, root):
        e.guard(root.object_reader.path_id == 18870, "Unexpected effects owner")
        return self.player["all_slots"][2]["effects"]

    def typetree(self, obj, script):
        if callable(getattr(obj, "deref", None)):
            obj = obj.deref()
        if obj.type.name != "MonoBehaviour":
            return obj.read_typetree()
        if script not in self.nodes:
            cls = obj.parse_monobehaviour_head().m_Script.read()
            dll = cls.m_AssemblyName.removesuffix(".dll") + ".dll"
            node = self.generator.get_nodes_up(dll, script)
            header = get_typetree_node(obj.class_id, obj.version)
            node.m_Children = list(header.m_Children) + list(node.m_Children[4:])
            if node.m_Children[-1].m_Type == "ManagedReferencesRegistry":
                self.registries.add(script)
                node.m_Children = list(node.m_Children[:-1])
            self.nodes[script] = node
        return obj.read_typetree(nodes=self.nodes[script], check_read=script not in self.registries)


def dump(path, body):
    raw = json.dumps(body, allow_nan=False, ensure_ascii=False, separators=(",", ":"))
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("x", encoding="utf8") as f:
        f.write(raw)


def main(ref, base, out):
    review = json.loads(e.pinned(base / "PB2-Ordinary-Mirror-Five/review15/ordinary-joined15.json", REVIEW))
    player = review["owners"]["resources.assets:78142"]
    body = schema(base)
    out.mkdir()
    path = out / "schema/schema.json"
    dump(path, body)
    ex = Dedicated(ref, player)
    world = extract_identities(ex, "level2", PREFAB_FILES, path)
    prefab, = [x for x in world["prefabs"] if x["object"] == "Player"]
    e.guard([x["script"] for x in prefab["behaviours"]] == [x["script"] for x in player["all_slots"]], "Player order")
    for slot, binding in zip(prefab["behaviours"], player["all_slots"]):
        for key in ("sync_mode", "sync_direction", "sync_interval", "enabled"):
            e.guard(slot[key] == binding[key], "Player header mismatch")
        if binding["scope"] != "gameplay":
            e.guard(all(v in (None, "", 0, False) for v in slot["sync_vars"].values()), "Nonempty service state requires review")
    counts = {k: len(v) for k, v in world.items()}
    print(counts, sorted(ex.registries))
    dump(out / "world/identities.json", world)


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
