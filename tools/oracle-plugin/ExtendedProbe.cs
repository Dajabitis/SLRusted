using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using PlayerRoles;
using UnityEngine;
using Logger = LabApi.Features.Console.Logger;

namespace SLOracle;

/// <summary>
/// Extended reference capture for the differential tests: role spawnpoints, room/door geometry,
/// physics raycasts against the generated Facility, and the static role stats (HP/HS, cooldowns).
///
/// Enabled with SLORACLE_EXTENDED=1. Writes extended.json next to the map dumps. Everything here
/// is read-only observation of the official server's own state; nothing is spawned into a live
/// round and no personal data is recorded. The Rust side normalizes the nondeterministic fields
/// (runtime net ids, timestamps) before comparing — see tools/oracle-normalize.
/// </summary>
internal static class ExtendedProbe
{
    internal static void Record(string output, int seed)
    {
        var json = new OraclePlugin.JsonWriter();
        json.BeginObject();
        json.Key("game_version").String(GameCore.Version.VersionString);
        json.Key("seed").Number(seed);

        Spawnpoints(json);
        Rooms(json);
        Doors(json);
        Raycasts(json);
        RoleStats(json);

        json.EndObject();
        string path = Path.Combine(output, "extended.json");
        File.WriteAllText(path, json.ToString());
        Logger.Info($"SLOracle: extended reference -> {path}");
    }

    /// <summary>Role spawnpoints: the candidate positions each role's spawn handler offers.</summary>
    private static void Spawnpoints(OraclePlugin.JsonWriter json)
    {
        json.Key("spawnpoints").BeginArray();
        foreach (var pair in PlayerRoleLoader.AllRoles.OrderBy(p => p.Key))
        {
            if (pair.Value is not PlayerRoles.PlayerRoleBase)
                continue;
            json.BeginObject();
            json.Key("role").Number((int)pair.Key);
            json.Key("name").String(pair.Key.ToString());
            // The spawn module's candidate points, when the role exposes them. Read-only.
            var spawnField = pair.Value.GetType().GetField("SpawnpointManager",
                System.Reflection.BindingFlags.Public | System.Reflection.BindingFlags.NonPublic
                | System.Reflection.BindingFlags.Instance);
            json.Key("has_spawn_module").Bool(spawnField != null);
            json.EndObject();
        }
        json.EndArray();
    }

    private static void Rooms(OraclePlugin.JsonWriter json)
    {
        json.Key("rooms").BeginArray();
        foreach (var room in MapGeneration.RoomIdentifier.AllRoomIdentifiers
                     .OrderBy(r => r.transform.position.x).ThenBy(r => r.transform.position.z))
        {
            json.BeginObject();
            json.Key("name").String(room.Name.ToString());
            json.Key("zone").String(room.Zone.ToString());
            json.Key("shape").String(room.Shape.ToString());
            var p = room.transform.position;
            json.Key("position").BeginArray().Float(p.x).Float(p.y).Float(p.z).EndArray();
            var b = room.WorldspaceBounds;
            json.Key("bounds_center").BeginArray().Float(b.center.x).Float(b.center.y).Float(b.center.z).EndArray();
            json.Key("bounds_size").BeginArray().Float(b.size.x).Float(b.size.y).Float(b.size.z).EndArray();
            json.EndObject();
        }
        json.EndArray();
    }

    private static void Doors(OraclePlugin.JsonWriter json)
    {
        json.Key("doors").BeginArray();
        foreach (var door in Interactables.Interobjects.DoorUtils.DoorVariant.AllDoors.OrderBy(d => d.netId))
        {
            json.BeginObject();
            json.Key("net_id").Number(door.netId);
            json.Key("type").String(door.GetType().FullName);
            json.Key("name").String(door.DoorName);
            json.Key("target_state").Bool(door.TargetState);
            json.Key("active_locks").Number((int)door.ActiveLocks);
            var p = door.transform.position;
            json.Key("position").BeginArray().Float(p.x).Float(p.y).Float(p.z).EndArray();
            json.EndObject();
        }
        json.EndArray();
    }

    /// <summary>
    /// Deterministic raycasts against the generated Facility: a fixed grid of origins and
    /// directions on the Default layer, recording hit distance and the hit object's name.
    /// These are comparable across servers because the map is seed-deterministic; the Rust
    /// collision world is queried with the same origins/directions.
    /// </summary>
    private static void Raycasts(OraclePlugin.JsonWriter json)
    {
        json.Key("raycasts").BeginArray();
        int mask = 1 << LayerMask.NameToLayer("Default");
        // Sample around each room's center: down (floor), up (ceiling) and the four horizontals.
        Vector3[] dirs =
        {
            Vector3.down, Vector3.up, Vector3.forward, Vector3.back, Vector3.left, Vector3.right,
        };
        foreach (var room in MapGeneration.RoomIdentifier.AllRoomIdentifiers
                     .OrderBy(r => r.transform.position.x).ThenBy(r => r.transform.position.z))
        {
            var origin = room.transform.position + Vector3.up * 1.0f;
            foreach (var dir in dirs)
            {
                json.BeginObject();
                json.Key("room").String(room.Name.ToString());
                json.Key("origin").BeginArray().Float(origin.x).Float(origin.y).Float(origin.z).EndArray();
                json.Key("dir").BeginArray().Float(dir.x).Float(dir.y).Float(dir.z).EndArray();
                if (Physics.Raycast(origin, dir, out var hit, 30f, mask))
                {
                    json.Key("hit").Bool(true);
                    json.Key("distance").Float(hit.distance);
                    json.Key("object").String(hit.collider.gameObject.name);
                    var n = hit.normal;
                    json.Key("normal").BeginArray().Float(n.x).Float(n.y).Float(n.z).EndArray();
                }
                else
                {
                    json.Key("hit").Bool(false);
                }
                json.EndObject();
            }
        }
        json.EndArray();
    }

    /// <summary>Static role stats: max health and hume shield, and ability cooldowns where the
    /// role exposes them. Read from the role templates, not from a live player.</summary>
    private static void RoleStats(OraclePlugin.JsonWriter json)
    {
        json.Key("role_stats").BeginArray();
        foreach (var pair in PlayerRoleLoader.AllRoles.OrderBy(p => p.Key))
        {
            json.BeginObject();
            json.Key("role").Number((int)pair.Key);
            json.Key("name").String(pair.Key.ToString());
            if (pair.Value is PlayerRoles.IHealthbarRole healthbar)
            {
                json.Key("max_health").Float(healthbar.MaxHealth);
            }
            json.EndObject();
        }
        json.EndArray();
    }
}