"""Run selected-stock acceptance. No server, original game execution, or global configuration."""
import argparse
import hashlib
import json
import pathlib
import subprocess
import tempfile


def must(condition, why):
    if not condition:
        raise AssertionError(why)


def main():
    parser = argparse.ArgumentParser()
    for arg in ("extractor", "linux-managed", "windows-managed", "scratch-root"):
        parser.add_argument("--" + arg, required=True, type=pathlib.Path)
    parser.add_argument("--retained-output-root", type=pathlib.Path)
    o = parser.parse_args()
    retain = o.retained_output_root
    if retain is not None:
        must(retain.is_absolute() and not str(retain).startswith(("\\\\", "//")) and not retain.exists()
             and retain.parent.resolve(strict=True) == retain.parent, "fresh absolute local retention root required")
    positives = []
    records = []

    def invoke(source, out, code):
        command = ["dotnet", str(o.extractor), "--ordinary-contracts", str(source), str(out)]
        run = subprocess.run(command, capture_output=True, text=True, timeout=30, check=False)
        must(run.returncode == code, (run.returncode, run.stdout, run.stderr))
        records.append(dict(exit_code=code, stdout=run.stdout.strip(), stderr=run.stderr.strip()))

    with tempfile.TemporaryDirectory(dir=o.scratch_root) as tmp:
        target = pathlib.Path(tmp)
        bodies = []
        for label, src in [("linux-x64", o.linux_managed), ("windows-x64", o.windows_managed)]:
            folder = target / label
            folder.mkdir()
            out = folder / "ordinary-contracts.json"
            invoke(src, out, 0)
            raw = out.read_bytes()
            positives.append((label.split("-")[0], raw))
            p = json.loads(raw)
            must(p["build_id"] == 27538155 and p["platform"] == label and p["complete_runtime"] is False, "scope")
            must(set(p["contracts"]) == {"messages", "behaviours", "writers", "generated_writers"}, "family shape")
            must(set(i["name"] for i in p["inputs"]) == {"Assembly-CSharp.dll", "Northwood.SCPSL.dll", "Mirror.dll", "UnityEngine.CoreModule.dll"}, "sources")
            for i in p["inputs"]:
                must(i["sha256"].lower() == hashlib.sha256((src / i["name"]).read_bytes()).hexdigest(), "input hash")
            body = p["contracts"]
            catalog = p["message_catalog"]
            must(len(catalog) == len({x["id"] for x in catalog}) == 112, "message ID uniqueness")
            must(sum(x["assembly"] == "Mirror" for x in catalog) == 16, "Mirror message count")
            by_name = {x["name"]: x for x in catalog}
            for msg in catalog:
                value = 23
                for c in msg["name"]:
                    value = (31 * value + ord(c)) & 65535
                must(msg["writer"] and msg["id"] == value and "/" not in msg["name"], "message linkage")
            for msg in body["messages"]:
                must(all(msg[k] == by_name[msg["name"]][k] for k in ("writer", "id", "fields")), "qualified catalog join")
            msgs = {v["name"]: v for v in body["messages"]}
            beh = {v["name"]: v for v in body["behaviours"]}
            ordinary_wave19 = {
                "DisplayKit.Messages.AddElementMessage": "Mirror.GeneratedNetworkCode::_Write_DisplayKit.Messages.AddElementMessage",
                "DisplayKit.Messages.RemoveElementMessage": "Mirror.GeneratedNetworkCode::_Write_DisplayKit.Messages.RemoveElementMessage",
                "DisplayKit.Messages.UpdateCanvasMessage": "Mirror.GeneratedNetworkCode::_Write_DisplayKit.Messages.UpdateCanvasMessage",
                "InventorySystem.Items.Usables.Scp244.Hypothermia.HumeShieldSubEffect+HumeBlockMsg": "Mirror.GeneratedNetworkCode::_Write_InventorySystem.Items.Usables.Scp244.Hypothermia.HumeShieldSubEffect/HumeBlockMsg",
                "PlayerRoles.PlayableScps.Scp049.Zombies.ZombieConfirmationBox+ScpReviveBlockMessage": "Mirror.GeneratedNetworkCode::_Write_PlayerRoles.PlayableScps.Scp049.Zombies.ZombieConfirmationBox/ScpReviveBlockMessage",
            }
            must(len(msgs) == 21 and len(beh) == 130 and len(body["writers"]) == 80 and len(body["generated_writers"]) == 46, "cardinality")
            for name, message in msgs.items():
                fields = [f["name"] for f in message["fields"]]
                steps = body["generated_writers"].get(name, p["custom_writer_evidence"].get(name))
                if name in ordinary_wave19:
                    must(message["fields"] == [] and message["write_steps"] == [] and steps == []
                         and body["generated_writers"][name] == [] and name not in p["custom_writer_evidence"]
                         and message["writer"] == ordinary_wave19[name], "exact Wave19 generated empty declaration/writer proof")
                else:
                    must(steps and fields == [s["field"] for s in steps], "field order")
                must(message["writer"] == body["writers"][name], "registered message")
            must(set(name for name, message in msgs.items() if not message["fields"]) == set(ordinary_wave19), "unlisted empty message")
            must(all(name not in msgs and name not in body["generated_writers"] for name in (
                "Dialogs.DialogStateMessage", "InventorySystem.Items.Firearms.Attachments.AttachmentCodeSync+AttachmentCodeMessage",
                "InventorySystem.Items.Firearms.Attachments.AttachmentCodeSync+AttachmentCodePackMessage",
                "InventorySystem.Items.Firearms.Attachments.AttachmentsChangeRequest", "PlayerRoles.FirstPersonControl.NetworkMessages.FpcPositionOverrideMessage",
            )), "Wave19 custom registrations remain catalog only")
            # Wave 17: these three names, fields and types were already observed
            # in the qualified PB2 catalog. The producer must now qualify each
            # actual generated writer body with the existing ordered IL checks.
            ordinary_wave17 = {
                "DisplayKit.Messages.CanvasConstructedMessage": [("Id", "System.Int32")],
                "Effects.Outlines.OutlineRemoveMessage": [("TargetNetId", "System.UInt32"), ("TargetId", "System.Int32")],
                "Escape+EscapeMessage": [("ScenarioId", "System.Byte"), ("EscapeTime", "System.UInt16")],
            }
            for name, fields in ordinary_wave17.items():
                must(msgs[name]["fields"] == [{"name": field, "type": ty} for field, ty in fields], "wave17 catalog declarations")
                must(body["generated_writers"][name] == [{"field": field, "call": body["writers"][ty]} for field, ty in fields], "wave17 generated writer closure")
            # Wave18: only the four exact declarations independently confirmed public
            # on both stock modules, with existing ordered primitive writer checks.
            ordinary_wave18 = {
                "InventorySystem.Items.Usables.Scp1576.Scp1576SpectatorWarningHandler+SpectatorWarningMessage": [("IsStop", "System.Boolean")],
                "NetworkSceneManagement.ServerSceneProgressSynchronizer+ServerSceneMessage": [("LoadProgress", "System.Byte")],
                "PlayerRoles.PlayableScps.HumeShield.DynamicHumeShieldController+ShieldBreakMessage": [("TargetNetId", "System.UInt32")],
                "PlayerRoles.Spectating.SpectatorNetworking+SpectatedNetIdSyncMessage": [("NetId", "System.UInt32")],
            }
            for name, fields in ordinary_wave18.items():
                must(msgs[name]["fields"] == [{"name": field, "type": ty} for field, ty in fields], "wave18 catalog declarations")
                must(msgs[name]["writer"].startswith("Mirror.GeneratedNetworkCode::"), "wave18 generated writer owner")
                must(body["generated_writers"][name] == [{"field": field, "call": body["writers"][ty]} for field, ty in fields], "wave18 generated writer closure")
            for name in (
                "CustomPlayerEffects.AntiScp207+BreakMessage", "CustomPlayerEffects.Prismatic+BreakMessage",
                "DeadmanSwitch+DeadMansSequenceActiveMessage",
                "PlayerRoles.PlayableScps.Scp953.Scp953GrapplePhysicsSynchronizer+SimulatorSpawnMessage",
                "RelativePositioning.LockerWaypoint+LockerWaypointAssignMessage",
            ):
                must(name in by_name and name not in msgs and name not in body["generated_writers"], "nonpublic nominations remain catalog only")
            seed = msgs["MapGeneration.SeedSynchronizer+SeedMessage"]
            must(seed["fields"] == [{"name": "Value", "type": "System.Int32"}], "qualified nested seed")
            faction = body["generated_writers"]["PlayerRoles.Faction"]
            must(faction == [{"call": "Mirror.NetworkWriterExtensions::WriteByte"}], "faction closure")
            radio = next(x for n, x in msgs.items() if n.endswith(".RadioStatusMessage"))
            must([s["call"].split("::")[-1] for s in radio["write_steps"]] == ["WriteSByte", "WriteByte", "WriteUInt"], "radio custom writer")
            must(len(p["custom_writer_evidence"]) == 3 and not (set(p["custom_writer_evidence"]) & set(body["generated_writers"])), "custom is not generated")
            door = beh["Interactables.Interobjects.DoorUtils.DoorVariant"]
            must([(v["name"], v["dirty_bit"]) for v in door["sync_vars"]] == [("TargetState", 1), ("ActiveLocks", 2), ("DoorId", 4)], "door dirty bits")
            broken = beh["Interactables.Interobjects.BreakableDoor"]
            must([(v["name"], v["dirty_bit"]) for v in broken["sync_vars"]] == [("_destroyed", 8), ("_restrict106WhileLocked", 16)], "inherited SyncVar offsets")
            must(len([r for b in beh.values() for r in b["remote_calls"]]) == 75, "registered ordinary RPCs")
            must(p["ordinary_layouts"]["UnityEngine.Color"] == [x + ":System.Single" for x in "rgba"], "room lighting layout")
            must(beh["RoomLightController"]["sync_vars"][1]["type"] == "UnityEngine.Color", "room lighting field")
            must(p["ordinary_layouts"]["UnityEngine.Vector2"] == ["x:System.Single", "y:System.Single"], "rotation shape")
            phone = beh["PlayerRoles.Voice.LandlinePhones.LandlinePhone"]
            must(phone["sync_vars"][0]["type"] == phone["name"] + "+PhoneState", "nested enum type identity")
            must(body["generated_writers"][phone["sync_vars"][0]["type"]][0]["call"].endswith("::WriteInt"), "enum writer closure")
            gen = beh["MapGeneration.Distributors.GeneratorBase"]
            must(beh["InventorySystem.Items.MicroHID.MicroHIDPedestal"]["base"] == "MapGeneration.Distributors.Locker", "pedestal hierarchy")
            must(len(beh["TeslaGate"]["remote_calls"]) == 4 and "TeslaGate+TriggerReason" in body["generated_writers"], "Tesla RPC closure")
            must([x["type"] for x in beh["GameCore.RoundStart"]["sync_vars"]] == ["System.Int16", "System.Double"], "round clock")
            must("LightContainmentZoneDecontamination.DecontaminationStatus" in body["generated_writers"], "decontamination state")
            must(beh["MapGeneration.Distributors.Scp079Generator"]["base"] == gen["name"], "SCP-079 generator")
            lists = beh["ServerConfigSynchronizer"]["sync_objects"]
            must([x["name"] for x in lists] == ["CategoryLimits", "AmmoLimitsSync", "RemoteAdminPredefinedBanTemplates"], "sync list order")
            ammo = p["custom_writer_evidence"]["ServerConfigSynchronizer+AmmoLimit"]
            must([(s["field"], s["call"].split("::")[-1]) for s in ammo] == [("AmmoType", "WriteByte"), ("Limit", "WriteUShort")], "ammo limit writer")
            must(len(gen["sync_vars"]) == 4 and gen["sync_vars"][-1]["name"] == "_syncTime" and len(gen["remote_calls"]) == 1, "generator")
            must(beh["MapGeneration.Distributors.EmergencyGenerator"]["base"] == gen["name"], "generator inheritance")
            scene = p["scene_writer_evidence"]
            must(scene["warhead_first"] == "StartTime" and scene["warhead_when_nonzero"] == ["ScenarioId", "ScenarioType"], "warhead conditional payload")
            must(scene["nullable_position"] == "WriteVector3Nullable", "last human position")
            must(len(body["generated_writers"]["RoundSummary+SumInfo_ClassList"]) == 8, "summary fields")
            must(beh["AdminToys.TextToy"]["sync_objects"][0]["type"] == "Mirror.SyncList`1<System.String>", "text arguments")
            must(beh["AdminToys.InvisibleInteractableToy"]["sync_objects"][0]["type"] == "Mirror.SyncDictionary`2<System.UInt32,System.Single>", "interaction durations")
            must(p["ordinary_layouts"]["UnityEngine.Quaternion"] == [x + ":System.Single" for x in "xyzw"], "rotation layout")
            must(beh["Interactables.Interobjects.MiniwaveElevatorChamber"]["base"].endswith(".StandardElevatorChamber"), "elevator inheritance")
            pickups = p["pickup_writer_evidence"]
            must(pickups["fields"] == ["ItemId:SByte", "Serial:UInt16", "WeightKg:Single", "_flags:Byte"], "pickup wire order")
            base = beh["InventorySystem.Items.Pickups.ItemPickupBase"]
            must(base["sync_objects"] == [{"name": "PhysicsModuleSyncData", "type": "Mirror.SyncList`1<System.Byte>"}], "pickup physics data")
            must(beh["InventorySystem.Items.Firearms.Ammo.AmmoPickup"]["sync_vars"][0]["dirty_bit"] == 2, "pickup inherited bit")
            calls = [r for b in beh.values() for r in b["remote_calls"]]
            commands = [r for r in calls if r["kind"] == "Command"]
            must(len(commands) == 10 and all(r["requires_authority"] is True for r in commands), "command authority")
            must(len({r["hash"] for r in calls}) == len(calls), "RPC collision")
            must(beh["PlayerEffectsController"]["sync_objects"][0]["name"] == "_syncEffectsIntensity", "effects list")
            must(len(beh["InventorySystem.Inventory"]["sync_vars"]) == 5, "inventory fields")
            auth = beh["CentralAuth.PlayerAuthenticationManager"]
            must(len(auth["remote_calls"]) == 5, "registered player authentication calls")
            for service, key in ((auth, "SyncedUserId"), (beh["EncryptedChannelManager"], "ServerRandom")):
                must([(v["name"], v["type"], v["dirty_bit"]) for v in service["sync_vars"]] == [(key, "System.String", 1)], "host bindings")
                must("initializer" not in service["sync_vars"][0], "no service values")
            for service in ("GameConsoleTransmission", "PlayerIpOverride"):
                must(not any(beh[service][k] for k in ("sync_vars", "sync_objects", "remote_calls")), "stateless declaration")
            must(len(beh["ServerRoles"]["sync_vars"]) == 5, "role declaration count")
            must(len(beh["RemoteAdmin.QueryProcessor"]["sync_vars"]) == 1, "operator toggle declaration")
            limiter = beh["Security.PlayerRateLimitHandler"]
            must(not any(limiter[k] for k in ("sync_vars","sync_objects","remote_calls","overrides_on_serialize")), "limiter declaration")
            mouse = beh["SqueakSpawner"]
            must(mouse["assembly"] == "Assembly-CSharp" and mouse["sync_vars"][0]["name"] == "syncSpawn", "legacy room behaviour")
            must(mouse["remote_calls"][0]["kind"] == "TargetRpc", "mouse RPC routing")
            dispatch = p["resource_writer_dispatch"]
            must(len(dispatch["PlayerRoles.Ragdolls.RagdollData"]) == 9, "ragdoll dispatch")
            must({r["kind"] for r in beh["AdminToys.ShootingTarget"]["remote_calls"]} == {"TargetRpc", "ClientRpc"}, "shooting target routing")
            must("UnityEngine.LightType" in body["generated_writers"], "Unity light type")
            bodies.append((body, catalog, scene, pickups, dispatch, p["custom_writer_evidence"], p["ordinary_layouts"]))
            invoke(src, out, 1)
            must(out.read_bytes() == raw, "overwrote prior proof")
            invoke(src, folder / "schema.json", 1)
            must(not (folder / "schema.json").exists(), "created production output")
        must(bodies[0] == bodies[1], "platform contracts differ")
        mixed = target / "mixed"
        mixed.mkdir()
        (mixed / "Northwood.SCPSL.dll").write_bytes((o.linux_managed / "Northwood.SCPSL.dll").read_bytes())
        (mixed / "UnityEngine.CoreModule.dll").write_bytes((o.linux_managed / "UnityEngine.CoreModule.dll").read_bytes())
        (mixed / "Mirror.dll").write_bytes((o.windows_managed / "Mirror.dll").read_bytes())
        out = mixed / "ordinary-contracts.json"
        invoke(mixed, out, 1)
        must(not out.exists(), "accepted mixed stock inputs")
        (mixed / "Mirror.dll").write_bytes((o.linux_managed / "Mirror.dll").read_bytes())
        (mixed / "Assembly-CSharp.dll").write_bytes((o.windows_managed / "Assembly-CSharp.dll").read_bytes())
        invoke(mixed, out, 1)
        must(not out.exists(), "accepted mixed legacy assembly")
    # Same production predicates on harmless in-memory Cecil types; no modified stock DLLs.
    selftest = subprocess.run(["dotnet", str(o.extractor), "--ordinary-empty-writers-selftest"],
                              capture_output=True, text=True, timeout=30, check=False)
    must(selftest.returncode == 0 and not selftest.stderr, (selftest.returncode, selftest.stdout, selftest.stderr))
    controls = json.loads(selftest.stdout)
    must(controls == {"result": "PASS", "positive": "synthetic sole Ret (Nop ignored)", "negative": [
        "unlisted_empty", "nonpublic_type", "additional_field", "nonpublic_writer", "additional_op", "local_variable",
        "exception_handler", "missing_registration", "duplicate_registration", "wrong_registration_module", "wrong_registered_method",
        "homonymous_external_T", "homonymous_external_NetworkWriter", "homonymous_wrong_Mirror_identity",
    ]}, "ordinary empty writer synthetic controls")
    records.append(dict(exit_code=0, stdout=selftest.stdout.strip(), stderr=selftest.stderr.strip()))
    if retain is not None:
        retain.mkdir(exist_ok=False)
        for label, raw in positives:
            folder = retain / label
            folder.mkdir()
            out = folder / "ordinary-contracts.json"
            with out.open("xb") as stream:
                stream.write(raw)
            must(out.read_bytes() == raw, "retained output byte mismatch")
    print(json.dumps({"result": "PASS", "cases": records}, indent=2))


if __name__ == "__main__":
    main()
