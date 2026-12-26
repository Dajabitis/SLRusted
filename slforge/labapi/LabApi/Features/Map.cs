extern alias sdk;
using Interactables.Interobjects.DoorUtils;
using InventorySystem.Items;
using InventorySystem.Items.Usables.Scp330;
using MapGeneration;
using MapGeneration.Distributors;
using PlayerRoles;
using UnityEngine;
using SdkDecisions = sdk::SLForge.SDK.World.Decisions;
using SdkMap = sdk::SLForge.SDK.World.Map;
using SdkRoom = sdk::SLForge.SDK.World.Room;

namespace LabApi.Features.Wrappers;

public static class Map
{
    public static IReadOnlyCollection<Room> Rooms => [.. SdkMap.Rooms.Select(Room.Of)];

    public static void TurnOffLights(float duration)
    {
        foreach (SdkRoom room in SdkMap.Rooms)
            if (room.HasLight)
                room.TryBlackout(duration, out _);
    }

    public static void TurnOffLights(float duration, FacilityZone zone)
    {
        foreach (SdkRoom room in SdkMap.Rooms)
            if (room.HasLight && room.ZoneId == (int)zone)
                room.TryBlackout(duration, out _);
    }
}

public class Generator
{
    internal Generator(GeneratorBase generator) => Base = generator;
    public GeneratorBase Base { get; }
}

/// <summary>Only what an event is about; the bridge knows no list of them.</summary>
public class Tesla
{
    internal Tesla(Vector3 position) => Position = position;
    public Vector3 Position { get; }
}

/// <summary>Only what an event is about; the bridge knows no list of them.</summary>
public class Camera
{
    internal Camera(Vector3 position, Room? room) => (Position, Room) = (position, room);
    public Vector3 Position { get; }
    public Room? Room { get; }
}

public class Elevator { internal Elevator() { } }

public abstract class RespawnWave
{
    private protected RespawnWave(Faction faction) => Faction = faction;

    internal static RespawnWave Of(int kind) => kind switch
    {
        0 => new MtfWave(),
        1 => new ChaosWave(),
        2 => new MiniMtfWave(),
        _ => new MiniChaosWave(),
    };

    public Faction Faction { get; }
}

public class MtfWave : RespawnWave { internal MtfWave() : base(Faction.FoundationStaff) { } }
public class ChaosWave : RespawnWave { internal ChaosWave() : base(Faction.FoundationEnemy) { } }
public abstract class MiniRespawnWave : RespawnWave { private protected MiniRespawnWave(Faction faction) : base(faction) { } }
public class MiniMtfWave : MiniRespawnWave { internal MiniMtfWave() : base(Faction.FoundationStaff) { } }
public class MiniChaosWave : MiniRespawnWave { internal MiniChaosWave() : base(Faction.FoundationEnemy) { } }

public class Locker { internal Locker() { } }

/// <summary>One of the pedestals that hold SCP items.</summary>
public class PedestalLocker : Locker { internal PedestalLocker() { } }

public class LockerChamber
{
    internal LockerChamber(MapGeneration.Distributors.LockerChamber chamber, byte id) => (Base, Id) = (chamber, id);
    public MapGeneration.Distributors.LockerChamber Base { get; }
    public byte Id { get; }
    public bool IsOpen => Base.IsOpen;
}

public class Room
{
    private static readonly Dictionary<(ulong World, uint Index), Room> Known = [];

    private readonly SdkRoom _room;

    private Room(SdkRoom room)
    {
        _room = room;
        GameObject = new GameObject(SdkDecisions.TryGetRoomPrefab(room, out string prefab) ? $"{prefab}(Clone)" : string.Empty);
        room.TryGetRotation(out var turned);
        Rotation = new(turned.X, turned.Y, turned.Z, turned.W);
        GameObject.transform.Real = new FixedPlace(0, GameObject.name, Position, Rotation, () => true);
    }

    public static IReadOnlyCollection<Room> List => Map.Rooms;

    internal static Room Of(SdkRoom room)
    {
        if (Known.TryGetValue((room.WorldId, room.Index), out Room? known))
            return known;
        // A new map replaces the rooms of the old one.
        if (Known.Keys.Any(key => key.World != room.WorldId))
            Known.Clear();
        return Known[(room.WorldId, room.Index)] = new Room(room);
    }

    /// <summary>While the server waits for an answer, only the rooms from the last <see cref="Remember"/> are known.</summary>
    internal static Room? At(int index)
    {
        if (ServerTurn.IsOpen)
            Remember();
        return Known.FirstOrDefault(known => known.Key.Index == index).Value;
    }

    internal static void Remember()
    {
        foreach (SdkRoom room in SdkMap.Rooms)
            Of(room);
    }

    internal static void ForgetAll() => Known.Clear();

    public RoomName Name => (RoomName)_room.RoomNameId;
    public FacilityZone Zone => (FacilityZone)_room.ZoneId;
    public IEnumerable<Door> Doors => _room.TryGetDoors(out var doors) ? doors.Select(door => new Door(door)) : [];
    public Vector3 Position => new(_room.Position.X, _room.Position.Y, _room.Position.Z);

    public Quaternion Rotation { get; }

    /// <summary>It has the name of the room's prefab and its place, but none of its parts.</summary>
    public GameObject GameObject { get; }
    public Transform Transform => GameObject.transform;
}
