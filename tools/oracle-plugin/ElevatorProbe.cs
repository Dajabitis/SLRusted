using System.IO;
using Interactables;
using Interactables.Interobjects;
using Mirror;
using UnityEngine;
using Logger = LabApi.Features.Console.Logger;

namespace SLOracle;

/// Local oracle dump of runtime-assigned panels and chamber SyncVar inputs.
internal static class ElevatorProbe
{
    internal static void Record(string output, int seed)
    {
        var json = new OraclePlugin.JsonWriter();
        json.BeginObject();
        json.Key("format").String("sloracle-elevators-v1");
        json.Key("game_version").String(GameCore.Version.VersionString);
        json.Key("seed").Number((long)seed);
        json.Key("chambers").BeginArray();
        foreach (var chamber in ElevatorChamber.AllChambers)
        {
            if (chamber == null) continue;
            json.BeginObject();
            json.Key("net_id").Number((ulong)chamber.netId);
            json.Key("asset_id").Number((ulong)chamber.netIdentity.assetId);
            json.Key("group").Number((long)chamber.AssignedGroup);
            json.Key("destination").Number((long)chamber.DestinationLevel);
            json.Key("sequence").String(chamber.CurSequence.ToString());
            json.Key("ready").Bool(chamber.IsReadyForUserInput);
            json.Key("door_count").Number((long)chamber.FloorDoors.Count);
            json.EndObject();
        }
        json.EndArray();
        json.Key("panels").BeginArray();
        foreach (var panel in ElevatorPanel.AllPanels)
        {
            if (panel == null) continue;
            var chamber = panel.AssignedChamber;
            var target = panel.Target as NetworkBehaviour;
            var door = panel.Target as ElevatorDoor;
            var owner = panel.GetComponentInParent<NetworkIdentity>();
            Vector3 point = panel.transform.position + panel.transform.TransformDirection(panel.VerificationOffset);
            json.BeginObject();
            json.Key("object").String(panel.gameObject.name);
            json.Key("collider_id").Number((long)panel.ColliderId);
            json.Key("target_net_id").Number((ulong)(target == null ? 0u : target.netId));
            json.Key("target_type").String(target == null ? null : target.GetType().FullName);
            json.Key("owner_net_id").Number((ulong)(owner == null ? 0u : owner.netId));
            json.Key("chamber_net_id").Number((ulong)(chamber == null ? 0u : chamber.netId));
            json.Key("group").Number((long)(chamber == null ? -1 : (int)chamber.AssignedGroup));
            json.Key("locks").Number((long)(door == null ? -1 : door.ActiveLocks));
            json.Key("position"); Vector(json, panel.transform.position);
            json.Key("verification_point"); Vector(json, point);
            json.Key("chamber_local_point");
            if (chamber == null) json.Raw("null");
            else Vector(json, chamber.transform.InverseTransformPoint(point));
            bool registered = panel.Target is IInteractable interactable
                && InteractableCollider.TryGetCollider(interactable, panel.ColliderId, out var found)
                && found == panel;
            json.Key("registered").Bool(registered);
            json.EndObject();
        }
        json.EndArray().EndObject();
        string path = Path.Combine(output, "elevators-v1.json");
        File.WriteAllText(path, json.ToString());
        Logger.Info($"SLOracle: wrote elevator panel snapshot to {path}");
    }

    private static void Vector(OraclePlugin.JsonWriter json, Vector3 value)
    {
        json.BeginArray().Float(value.x).Float(value.y).Float(value.z).EndArray();
    }
}
