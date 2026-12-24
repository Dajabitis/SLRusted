extern alias sdk;
using Interactables.Interobjects.DoorUtils;
using InventorySystem.Items;
using MapGeneration;
using MapGeneration.Distributors;
using UnityEngine;
using SdkDecisions = sdk::SLForge.SDK.World.Decisions;
using SdkMap = sdk::SLForge.SDK.World.Map;
using SdkRoom = sdk::SLForge.SDK.World.Room;

namespace LabApi.Features.Wrappers;

/// <summary>An item in a player's inventory.</summary>
public class Item
{
    internal Item(ItemBase item) => Base = item;
    public ItemBase Base { get; }
    public ItemType Type => Base.ItemTypeId;
    public ushort Serial => Base.ItemSerial;
}

/// <summary>A door that a player uses. It knows the door as it was then.</summary>
public class Door
{
    internal Door(DoorVariant door, bool isLocked) => (Base, IsLocked) = (door, isLocked);
    public DoorVariant Base { get; }
    public bool IsLocked { get; }
    public DoorPermissionFlags Permissions => Base.RequiredPermissions.RequiredPermissions;
}

public class Generator
{
    internal Generator(GeneratorBase generator) => Base = generator;
    public GeneratorBase Base { get; }
}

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
    private GameObject? _object;

    private Room(SdkRoom room) => _room = room;

    internal static Room Of(SdkRoom room)
    {
        if (Known.TryGetValue((room.WorldId, room.Index), out Room? known))
            return known;
        // A new map replaces the rooms of the old one.
        if (Known.Keys.Any(key => key.World != room.WorldId))
            Known.Clear();
        return Known[(room.WorldId, room.Index)] = new Room(room);
    }

    internal static Room? At(int index)
    {
        foreach (SdkRoom room in SdkMap.Rooms)
            if (room.Index == index)
                return Of(room);
        return null;
    }

    internal static void ForgetAll() => Known.Clear();

    public RoomName Name => (RoomName)_room.RoomNameId;
    public FacilityZone Zone => (FacilityZone)_room.ZoneId;
    public Vector3 Position => new(_room.Position.X, _room.Position.Y, _room.Position.Z);

    /// <summary>Only its name is there, which the server takes from the room's prefab.</summary>
    public GameObject GameObject => _object ??= new GameObject(
        SdkDecisions.TryGetRoomPrefab(_room, out string prefab) ? $"{prefab}(Clone)" : string.Empty);
}
