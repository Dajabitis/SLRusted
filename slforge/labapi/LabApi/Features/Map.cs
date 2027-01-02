extern alias sdk;
using Respawning;
using Respawning.Waves;
using Interactables.Interobjects;
using Interactables.Interobjects.DoorUtils;
using InventorySystem.Items;
using InventorySystem.Items.Usables.Scp330;
using MapGeneration;
using GeneratorBase = MapGeneration.Distributors.GeneratorBase;
using PlayerRoles;
using UnityEngine;
using SdkDecisions = sdk::SLForge.SDK.World.Decisions;
using SdkMap = sdk::SLForge.SDK.World.Map;
using SdkRoom = sdk::SLForge.SDK.World.Room;

namespace LabApi.Features.Wrappers;

public partial class Elevator
{
    /// <summary>One that events do not tell more about.</summary>
    internal Elevator() : this(new UsedElevator()) { }
    private Elevator(ElevatorChamber chamber) => Base = chamber;

    public static Elevator? Get(ElevatorChamber? elevatorChamber) => elevatorChamber is null ? null : new Elevator(elevatorChamber);

    public ElevatorChamber Base { get; }
    public ElevatorGroup Group => Base.AssignedGroup;
    public bool IsReady => Base.IsReady;
    public ElevatorChamber.ElevatorSequence CurrentSequence => Base.CurSequence;
    public int CurrentDestinationLevel => Base.DestinationLevel;
    public int NextDestinationLevel => Base.NextLevel;
    public DoorLockReason AnyDoorLockedReason => Base.ActiveLocksAnyDoors;
    public DoorLockReason AllDoorsLockedReason => Base.ActiveLocksAllDoors;

    /// <param name="force">Also when it is busy. It goes there afterwards then, not at once.</param>
    public void SetDestination(int targetLevel, bool force = false) => Base.ServerSetDestination(targetLevel, force);
    public void SendToNextFloor() => SetDestination(NextDestinationLevel);

    public override bool Equals(object? obj) => obj is Elevator other && ReferenceEquals(other.Base, Base);
    public override int GetHashCode() => Base.GetHashCode();
}

public abstract partial class RespawnWave
{
    private protected RespawnWave(TimeBasedWave wave) => Base = wave;

    internal static RespawnWave Of(int kind) => kind switch
    {
        0 => RespawnWaves.PrimaryMtfWave,
        1 => RespawnWaves.PrimaryChaosWave,
        2 => RespawnWaves.MiniMtfWave,
        _ => RespawnWaves.MiniChaosWave,
    };

    public TimeBasedWave Base { get; }
    public Faction Faction => Base.TargetFaction;

    /// <summary>Seconds. Below 0 while the wave is on its way.</summary>
    public float TimeLeft { get => Base.Timer.TimeLeft; set => Set("elapsed", Details.Interval - value); }
    public int RespawnTokens { get => Base.Timer.State.Tokens; set => Set("tokens", value); }
    public float Influence { get => Base.Timer.State.Influence; set => Set("influence", value); }
    public bool IsForcefullyPaused { get => Base.Timer.IsForcefullyPaused; set => Set("paused", value ? 1 : 0); }
}

public partial class MtfWave : RespawnWave
{
    internal MtfWave(NtfSpawnWave wave) : base(wave) => Base = wave;
    public new NtfSpawnWave Base { get; }
}

public class ChaosWave : RespawnWave
{
    internal ChaosWave(ChaosSpawnWave wave) : base(wave) => Base = wave;
    public new ChaosSpawnWave Base { get; }
}

public abstract class MiniRespawnWave : RespawnWave { private protected MiniRespawnWave(TimeBasedWave wave) : base(wave) { } }

public class MiniMtfWave : MiniRespawnWave
{
    internal MiniMtfWave(NtfMiniWave wave) : base(wave) => Base = wave;
    public new NtfMiniWave Base { get; }
}

public class MiniChaosWave : MiniRespawnWave
{
    internal MiniChaosWave(ChaosMiniWave wave) : base(wave) => Base = wave;
    public new ChaosMiniWave Base { get; }
}

public static class RespawnWaves
{
    public static MtfWave PrimaryMtfWave { get; } = new(WaveManager.Waves.OfType<NtfSpawnWave>().First());
    public static ChaosWave PrimaryChaosWave { get; } = new(WaveManager.Waves.OfType<ChaosSpawnWave>().First());
    public static MiniMtfWave MiniMtfWave { get; } = new(WaveManager.Waves.OfType<NtfMiniWave>().First());
    public static MiniChaosWave MiniChaosWave { get; } = new(WaveManager.Waves.OfType<ChaosMiniWave>().First());

    public static RespawnWave? Get(SpawnableWaveBase? baseWave) => baseWave is null ? null
        : new RespawnWave[] { PrimaryMtfWave, PrimaryChaosWave, MiniMtfWave, MiniChaosWave }.FirstOrDefault(wave => wave.Base == baseWave);
}

public partial class Room
{
    private static readonly Dictionary<(ulong World, uint Index), Room> Known = [];
    private static readonly Dictionary<int, Room> ByIndex = [];
    private static int _rememberedAt = -1;

    private readonly SdkRoom _room;

    private Room(SdkRoom room)
    {
        _room = room;
        GameObject = new GameObject(SdkDecisions.TryGetRoomPrefab(room, out string prefab) ? $"{prefab}(Clone)" : string.Empty);
        room.TryGetRotation(out var turned);
        Rotation = new(turned.X, turned.Y, turned.Z, turned.W);
        GameObject.transform.Real = new FixedPlace(0, GameObject.name, Position, Rotation, () => true);
        Base = new((int)room.Index, Name, Zone);
        GameObject.Attach(Base);
    }

    public static IReadOnlyCollection<Room> List => Map.Rooms;

    internal static Room Of(SdkRoom room)
    {
        if (Known.TryGetValue((room.WorldId, room.Index), out Room? known))
            return known;
        // A new map replaces the rooms of the old one.
        if (Known.Keys.Any(key => key.World != room.WorldId))
            ForgetAll();
        return Known[(room.WorldId, room.Index)] = ByIndex[(int)room.Index] = new Room(room);
    }

    /// <summary>While the server waits for an answer, only the rooms from the last <see cref="Remember"/> are known.</summary>
    internal static Room? At(int index)
    {
        // Once a frame: events ask for the rooms of many things.
        if (ServerTurn.IsOpen && _rememberedAt != ServerTurn.Frame)
            Remember();
        return ByIndex.GetValueOrDefault(index);
    }

    internal static void Remember()
    {
        foreach (SdkRoom room in SdkMap.Rooms)
            Of(room);
        _rememberedAt = ServerTurn.Frame;
    }

    internal static void ForgetAll()
    {
        Known.Clear();
        ByIndex.Clear();
        _rememberedAt = -1;
    }

    private int Index => (int)_room.Index;

    public RoomName Name => (RoomName)_room.RoomNameId;
    public FacilityZone Zone => (FacilityZone)_room.ZoneId;
    public IEnumerable<Door> Doors => Door.List.Where(door => DoorPlace.RoomsOf(door.Base.netId).Contains(Index));
    public Vector3 Position => new(_room.Position.X, _room.Position.Y, _room.Position.Z);

    public Quaternion Rotation { get; }

    /// <summary>It has the name of the room's prefab and its place, but none of its parts.</summary>
    public GameObject GameObject { get; }
    public Transform Transform => GameObject.transform;
}
