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

/// <summary>An item in a player's inventory.</summary>
public class Item
{
    internal Item(ItemBase item) => Base = item;

    internal static Item Of(ItemBase item) => item.ItemTypeId switch
    {
        ItemType.Coin => new CoinItem(item),
        ItemType.MicroHID => new MicroHIDItem(item),
        ItemType.SCP330 => new Scp330Item(item),
        ItemType.Medkit or ItemType.Adrenaline or ItemType.Painkillers or ItemType.SCP500 or ItemType.SCP207
            or ItemType.AntiSCP207 or ItemType.SCP268 or ItemType.SCP1853 or ItemType.SCP1576
            or ItemType.SCP244a or ItemType.SCP244b or ItemType.SCP1344 => new UsableItem(item),
        ItemType.Jailbird => new JailbirdItem(item),
        ItemType.Radio => new RadioItem(item),
        ItemType.Flashlight or ItemType.Lantern => new LightItem(item),
        ItemType.ArmorLight or ItemType.ArmorCombat or ItemType.ArmorHeavy => new BodyArmorItem(item),
        ItemType.GrenadeHE or ItemType.GrenadeFlash or ItemType.SCP018 or ItemType.SCP2176 => new ThrowableItem(item),
        >= ItemType.KeycardJanitor and <= ItemType.KeycardO5 => new KeycardItem(item),
        ItemType.GunCOM15 or ItemType.GunE11SR or ItemType.GunCrossvec or ItemType.GunFSP9 or ItemType.GunLogicer or ItemType.GunCOM18
            or ItemType.GunRevolver or ItemType.GunAK or ItemType.GunShotgun or ItemType.ParticleDisruptor or ItemType.GunCom45
            or ItemType.GunFRMG0 or ItemType.GunA7 or ItemType.GunSCP127 => new FirearmItem(item),
        _ => new Item(item),
    };

    public ItemBase Base { get; }
    public ItemType Type => Base.ItemTypeId;
    public ushort Serial => Base.ItemSerial;
    /// <summary>No longer in the inventory it was in.</summary>
    public bool IsDestroyed => !Base.Holder.Exists || !Base.Holder.Inventory.TryGetItem(Serial, out _);
}

public class JailbirdItem : Item { internal JailbirdItem(ItemBase item) : base(item) { } }
public class RadioItem : Item { internal RadioItem(ItemBase item) : base(item) { } }
public class LightItem : Item { internal LightItem(ItemBase item) : base(item) { } }
public class BodyArmorItem : Item { internal BodyArmorItem(ItemBase item) : base(item) { } }
public class ThrowableItem : Item { internal ThrowableItem(ItemBase item) : base(item) { } }
public class KeycardItem : Item { internal KeycardItem(ItemBase item) : base(item) { } }
public class FirearmItem : Item { internal FirearmItem(ItemBase item) : base(item) { } }
public class CoinItem : Item { internal CoinItem(ItemBase item) : base(item) { } }

/// <summary>An item with a use of its own, such as a medkit.</summary>
public class UsableItem : Item { internal UsableItem(ItemBase item) : base(item) { } }

/// <summary>The bag of candies.</summary>
public class Scp330Item : UsableItem
{
    internal Scp330Item(ItemBase item) : base(item) { }

    public void SetCandies(IEnumerable<CandyKindID> candies, bool sync = true) =>
        Base.Holder.Inventory.TrySetCandies(Serial, [.. candies.Select(candy => (byte)candy)]);
}

public class MicroHIDItem : Item
{
    internal MicroHIDItem(ItemBase item) : base(item) { }

    /// <summary>From 0 to 1.</summary>
    public float Energy { set => Base.Holder.Inventory.TrySetEnergy(Serial, value); }
}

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
    public IEnumerable<Door> Doors => _room.TryGetDoors(out var doors) ? doors.Select(door => new Door(door)) : [];
    public Vector3 Position => new(_room.Position.X, _room.Position.Y, _room.Position.Z);

    /// <summary>Only its name is there, which the server takes from the room's prefab.</summary>
    public GameObject GameObject { get; }
}
